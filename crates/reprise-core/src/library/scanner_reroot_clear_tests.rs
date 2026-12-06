//! The remembered previous root outlives every scan that could not have
//! offered its files a chance to reattach (#1464).

use super::reroot_tests::Roots;
use super::tests::{completed, row_by_path};
use super::*;

fn remember_previous_root(roots: &Roots) {
    crate::library::settings::set_library_root_previous(&roots.db, &roots.old.to_string_lossy())
        .unwrap();
}

fn remembered(roots: &Roots) -> Option<String> {
    crate::library::settings::get_library_root_previous(&roots.db).unwrap()
}

#[test]
fn start_11_a_clean_scan_of_the_new_root_forgets_the_previous_root() {
    let roots = Roots::new();
    Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    Roots::track(&roots.new, "Artist", "track.flac", "Same Track");
    roots.scan_old();
    remember_previous_root(&roots);

    roots.reattach();

    assert_eq!(remembered(&roots), None);
}

#[test]
fn start_11_a_scan_that_met_a_walk_error_keeps_the_previous_root() {
    let roots = Roots::new();
    Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    Roots::track(&roots.new, "Artist", "track.flac", "Same Track");
    let locked = roots.new.join("Locked");
    Roots::track(&roots.new, "Locked", "hidden.flac", "Hidden Track");
    roots.scan_old();
    remember_previous_root(&roots);

    completed(
        scan_folder_with_previous_root(
            &super::unreadable_dir_tests::UnreadableDirectorySource::new(&locked),
            &roots.db,
            &roots.new,
            Some(&roots.previous()),
        )
        .unwrap(),
    );

    assert_eq!(
        remembered(&roots),
        Some(roots.old.to_string_lossy().into_owned())
    );
}

#[test]
fn start_11_a_scan_that_saw_no_audio_keeps_the_previous_root() {
    let roots = Roots::new();
    Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    roots.scan_old();
    remember_previous_root(&roots);

    roots.reattach();

    assert_eq!(
        remembered(&roots),
        Some(roots.old.to_string_lossy().into_owned())
    );
}

#[test]
fn start_11_a_scan_that_reports_the_root_unavailable_keeps_the_previous_root() {
    use std::os::unix::fs::MetadataExt;
    let roots = Roots::new();
    Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    roots.scan_old();
    remember_previous_root(&roots);
    // A row under the new root whose device is not the root's: the guard
    // cannot tell the root is reachable and withholds every verdict.
    let device = std::fs::symlink_metadata(&roots.new).unwrap().dev() as i64;
    roots
        .db
        .conn()
        .execute(
            "INSERT INTO tracks (path, added_at, device) VALUES (?1, 0, ?2)",
            rusqlite::params![
                roots.new.join("phantom.flac").to_string_lossy(),
                device + 99_999
            ],
        )
        .unwrap();

    let outcome = scan_folder_with_previous_root(
        &UnixLibrarySource,
        &roots.db,
        &roots.new,
        Some(&roots.previous()),
    )
    .unwrap();

    assert!(matches!(outcome, ScanOutcome::RootUnavailable { .. }));
    assert_eq!(
        remembered(&roots),
        Some(roots.old.to_string_lossy().into_owned())
    );
}

/// `(missing_since, missing_reason)` of the row at `path`.
fn missing_state(roots: &Roots, path: &std::path::Path) -> (Option<i64>, Option<String>) {
    roots
        .db
        .conn()
        .query_row(
            "SELECT missing_since, missing_reason FROM tracks WHERE path = ?1",
            [path.to_string_lossy().to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

/// The previous tree held `track.flac` and `gone.flac`; the new tree is
/// chosen with `track.flac` alone, so `gone.flac` finds no partner (#1467).
fn previous_tree_with_one_unmatched_row(roots: &Roots) -> (std::path::PathBuf, std::path::PathBuf) {
    let matched = Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    let unmatched = Roots::track(&roots.old, "Artist", "gone.flac", "Gone Track");
    Roots::track(&roots.new, "Artist", "track.flac", "Same Track");
    roots.scan_old();
    remember_previous_root(roots);
    (matched, unmatched)
}

#[test]
fn start_11_a_clean_scan_marks_unmatched_previous_rows_missing_as_unknown() {
    let roots = Roots::new();
    let (matched, unmatched) = previous_tree_with_one_unmatched_row(&roots);
    let matched_id = row_by_path(roots.db.conn(), &matched).0;

    let report = completed(
        scan_folder_with_previous_root(
            &UnixLibrarySource,
            &roots.db,
            &roots.new,
            Some(&roots.previous()),
        )
        .unwrap(),
    );

    assert_eq!(report.vanished, 1, "the marked row must be reported");
    let adopted = row_by_path(roots.db.conn(), &roots.new.join("Artist/track.flac")).0;
    assert_eq!(adopted, matched_id);
    let (since, reason) = missing_state(&roots, &unmatched);
    assert!(since.is_some(), "the unmatched row must be marked missing");
    assert_eq!(
        reason.as_deref(),
        Some(crate::models::MissingReason::Unknown.as_str())
    );
    assert_eq!(
        missing_state(&roots, &roots.new.join("Artist/track.flac")).0,
        None
    );
    assert_eq!(remembered(&roots), None);
}

#[test]
fn start_11_a_walk_error_leaves_unmatched_previous_rows_present() {
    let roots = Roots::new();
    let (_, unmatched) = previous_tree_with_one_unmatched_row(&roots);
    let locked = roots.new.join("Locked");
    Roots::track(&roots.new, "Locked", "hidden.flac", "Hidden Track");

    completed(
        scan_folder_with_previous_root(
            &super::unreadable_dir_tests::UnreadableDirectorySource::new(&locked),
            &roots.db,
            &roots.new,
            Some(&roots.previous()),
        )
        .unwrap(),
    );

    assert_eq!(missing_state(&roots, &unmatched), (None, None));
}

#[test]
fn start_11_a_marked_previous_row_is_adopted_by_a_later_scan_that_finds_the_file() {
    let roots = Roots::new();
    let (_, unmatched) = previous_tree_with_one_unmatched_row(&roots);
    let (id, ..) = row_by_path(roots.db.conn(), &unmatched);
    roots
        .db
        .conn()
        .execute(
            "UPDATE tracks SET rating = 5, play_count = 9 WHERE id = ?1",
            [id],
        )
        .unwrap();
    roots.reattach();
    assert!(missing_state(&roots, &unmatched).0.is_some());

    let found = Roots::track(&roots.new, "Artist", "gone.flac", "Gone Track");
    completed(scan_folder(&roots.db, &roots.new).unwrap());

    let (healed_id, rating, play_count, _) = row_by_path(roots.db.conn(), &found);
    assert_eq!(healed_id, id);
    assert_eq!((rating, play_count), (5, 9));
    assert_eq!(missing_state(&roots, &found), (None, None));
}

#[test]
fn start_11_a_row_outside_the_previous_root_is_not_marked() {
    let roots = Roots::new();
    let (_, unmatched) = previous_tree_with_one_unmatched_row(&roots);
    // Shares the string prefix `<temp>/old` without being under it.
    let sibling = roots.old.with_file_name("old2");
    let outside = Roots::track(&sibling, "Artist", "other.flac", "Other Track");
    completed(scan_folder(&roots.db, &sibling).unwrap());

    roots.reattach();

    assert!(missing_state(&roots, &unmatched).0.is_some());
    assert_eq!(missing_state(&roots, &outside), (None, None));
}
