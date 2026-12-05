//! The remembered previous root outlives every scan that could not have
//! offered its files a chance to reattach (#1464).

use super::reroot_tests::Roots;
use super::tests::completed;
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
