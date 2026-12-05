//! When a file under a re-chosen root must not take over a previous row, and
//! the cases where it must (#1464).

use std::io;
use std::path::{Path, PathBuf};

use super::reroot_tests::Roots;
use super::tests::{row_by_path, row_count};
use super::*;
use crate::library::source::{
    LibraryDirectoryEntry, LibraryLinkMode, LibraryPathPresence, LibraryReadHandle, LibrarySource,
    LibraryWalkControl, LibraryWalkItem, LibraryWalkOrder, LibraryWalkVisitor,
};

/// The Unix source with the three behaviours the refusal cases need turned on.
#[derive(Default)]
struct TunedSource {
    /// Keys are the bare file name, so files in different folders collide.
    flat_keys: bool,
    /// Paths below this one have no adoption key.
    keyless_under: Option<PathBuf>,
    /// Files below this one report no size, as a provider that cannot stat.
    sizeless_under: Option<PathBuf>,
}

impl TunedSource {
    fn hides_size(&self, at: &Path) -> bool {
        self.sizeless_under
            .as_deref()
            .is_some_and(|prefix| at.starts_with(prefix))
    }
}

struct SizeHidingVisitor<'a> {
    source: &'a TunedSource,
    inner: &'a mut dyn LibraryWalkVisitor,
}

impl LibraryWalkVisitor for SizeHidingVisitor<'_> {
    fn visit(&mut self, mut item: LibraryWalkItem) -> LibraryWalkControl {
        if let LibraryWalkItem::Entry(entry) = &mut item {
            if self.source.hides_size(&entry.path) {
                if let Some(metadata) = &mut entry.metadata {
                    metadata.size = None;
                }
            }
        }
        self.inner.visit(item)
    }
}

impl LibrarySource for TunedSource {
    fn residence_token(&self, at: &Path) -> Option<i64> {
        UnixLibrarySource.residence_token(at)
    }
    fn mount_point(&self, at: &Path) -> Option<PathBuf> {
        UnixLibrarySource.mount_point(at)
    }
    fn display_name(&self, at: &Path) -> Option<String> {
        UnixLibrarySource.display_name(at)
    }
    fn container_name(&self, at: &Path) -> Option<String> {
        UnixLibrarySource.container_name(at)
    }
    fn relative_path(&self, root: &Path, at: &Path) -> Option<PathBuf> {
        UnixLibrarySource.relative_path(root, at)
    }
    fn adoption_key(&self, root: &Path, at: &Path) -> Option<String> {
        if self
            .keyless_under
            .as_deref()
            .is_some_and(|prefix| at.starts_with(prefix))
        {
            return None;
        }
        if self.flat_keys {
            return at.file_name()?.to_str().map(str::to_owned);
        }
        UnixLibrarySource.adoption_key(root, at)
    }
    fn open_read(&self, at: &Path) -> io::Result<LibraryReadHandle> {
        UnixLibrarySource.open_read(at)
    }
    fn probe(&self, at: &Path, links: LibraryLinkMode) -> LibraryPathPresence {
        match UnixLibrarySource.probe(at, links) {
            LibraryPathPresence::Present(mut metadata) if self.hides_size(at) => {
                metadata.size = None;
                LibraryPathPresence::Present(metadata)
            }
            other => other,
        }
    }
    fn read_directory(&self, directory: &Path) -> Option<Vec<LibraryDirectoryEntry>> {
        UnixLibrarySource.read_directory(directory)
    }
    fn walk(&self, root: &Path, order: LibraryWalkOrder, visitor: &mut dyn LibraryWalkVisitor) {
        UnixLibrarySource.walk(
            root,
            order,
            &mut SizeHidingVisitor {
                source: self,
                inner: visitor,
            },
        );
    }
}

const TITLE: &str = "Same Track";

fn old_and_new_track(roots: &Roots) -> (PathBuf, PathBuf) {
    (
        Roots::track(&roots.old, "Artist", "track.flac", TITLE),
        Roots::track(&roots.new, "Artist", "track.flac", TITLE),
    )
}

fn id_at(roots: &Roots, path: &Path) -> i64 {
    row_by_path(roots.db.conn(), path).0
}

#[test]
fn reroot_refuses_a_file_whose_size_differs_from_the_old_row() {
    let roots = Roots::new();
    let old_path = Roots::track(&roots.old, "Artist", "track.flac", TITLE);
    let new_path = Roots::track(&roots.new, "Artist", "track.flac", "A much longer title");
    roots.scan_old();

    roots.reattach();

    assert_ne!(id_at(&roots, &new_path), id_at(&roots, &old_path));
    assert_eq!(roots.track_count(), 2);
}

#[test]
fn reroot_refuses_when_two_old_rows_qualify() {
    let roots = Roots::new();
    let first = Roots::track(&roots.old, "Artist", "track.flac", TITLE);
    let second = Roots::track(&roots.old, "Other", "track.flac", TITLE);
    let new_path = Roots::track(&roots.new, "Artist", "track.flac", TITLE);
    roots.scan_old();
    let old_ids = [id_at(&roots, &first), id_at(&roots, &second)];

    roots.reattach_with(&TunedSource {
        flat_keys: true,
        ..TunedSource::default()
    });

    assert!(!old_ids.contains(&id_at(&roots, &new_path)));
    assert_eq!(roots.track_count(), 3);
}

#[test]
fn reroot_ignores_a_same_key_row_outside_the_previous_root() {
    let roots = Roots::new();
    let elsewhere = roots.old.with_file_name("elsewhere");
    let outside = Roots::track(&elsewhere, "Artist", "track.flac", TITLE);
    let new_path = Roots::track(&roots.new, "Artist", "track.flac", TITLE);
    completed_scan(&roots, &elsewhere);

    roots.reattach();

    assert_ne!(id_at(&roots, &new_path), id_at(&roots, &outside));
    assert_eq!(roots.track_count(), 2);
}

fn completed_scan(roots: &Roots, root: &Path) {
    super::tests::completed(scan_folder(&roots.db, root).unwrap());
}

#[test]
fn reroot_does_not_adopt_a_row_that_was_removed() {
    let roots = Roots::new();
    let (old_path, new_path) = old_and_new_track(&roots);
    roots.scan_old();
    let old_id = id_at(&roots, &old_path);
    roots
        .db
        .conn()
        .execute("UPDATE tracks SET removed_at = 1 WHERE id = ?1", [old_id])
        .unwrap();

    roots.reattach();

    assert_ne!(id_at(&roots, &new_path), old_id);
}

#[test]
fn reroot_moves_every_segment_of_a_cue_file_together() {
    use super::cue_tests::{ids_of, write_wav, THREE_TRACKS};
    let roots = Roots::new();
    for root in [&roots.old, &roots.new] {
        write_wav(&root.join("album.wav"), 30);
        std::fs::write(root.join("album.cue"), THREE_TRACKS).unwrap();
    }
    roots.scan_old();
    let before = ids_of(roots.db.conn(), &roots.old.join("album.wav"));
    assert_eq!(before.len(), 3);
    roots
        .db
        .conn()
        .execute("UPDATE tracks SET rating = 5 WHERE id = ?1", [before[1]])
        .unwrap();

    roots.reattach();

    let after = ids_of(roots.db.conn(), &roots.new.join("album.wav"));
    assert_eq!(after, before);
    assert!(ids_of(roots.db.conn(), &roots.old.join("album.wav")).is_empty());
    assert_eq!(row_count(roots.db.conn()), 3);
    let rating: i64 = roots
        .db
        .conn()
        .query_row(
            "SELECT rating FROM tracks WHERE id = ?1",
            [before[1]],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(rating, 5);
}

/// Scans the old root, moves its row's duration by `offset_ms`, and reattaches.
/// Returns whether the new file took the old row over.
fn adopts_with_duration_offset(offset_ms: i64) -> bool {
    let roots = Roots::new();
    let (old_path, new_path) = old_and_new_track(&roots);
    roots.scan_old();
    let old_id = id_at(&roots, &old_path);
    roots
        .db
        .conn()
        .execute(
            "UPDATE tracks SET duration_ms = duration_ms + ?2 WHERE id = ?1",
            rusqlite::params![old_id, offset_ms],
        )
        .unwrap();

    roots.reattach();

    id_at(&roots, &new_path) == old_id
}

#[test]
fn reroot_accepts_a_duration_exactly_at_the_tolerance() {
    let tolerance = move_detect::MOVE_MATCH_TOLERANCE_MS;
    assert!(adopts_with_duration_offset(tolerance));
    assert!(adopts_with_duration_offset(-tolerance));
}

#[test]
fn reroot_refuses_a_duration_just_over_the_tolerance() {
    let over = move_detect::MOVE_MATCH_TOLERANCE_MS + 1;
    assert!(!adopts_with_duration_offset(over));
    assert!(!adopts_with_duration_offset(-over));
}

#[test]
fn reroot_needs_an_adoption_key_on_both_sides() {
    for (keyless_old, keyless_new) in [(true, false), (false, true)] {
        let roots = Roots::new();
        let (old_path, new_path) = old_and_new_track(&roots);
        roots.scan_old();
        let keyless_under = Some(if keyless_old {
            roots.old.clone()
        } else {
            roots.new.clone()
        });
        assert_ne!(keyless_old, keyless_new);

        roots.reattach_with(&TunedSource {
            keyless_under,
            ..TunedSource::default()
        });

        assert_ne!(
            id_at(&roots, &new_path),
            id_at(&roots, &old_path),
            "keyless old side: {keyless_old}"
        );
    }
}

#[test]
fn reroot_does_not_adopt_for_a_file_whose_size_the_source_cannot_tell() {
    let roots = Roots::new();
    let (old_path, new_path) = old_and_new_track(&roots);
    roots.scan_old();
    // An old row stored without a size too: the size-0 query would match it.
    let old_id = id_at(&roots, &old_path);
    roots
        .db
        .conn()
        .execute("UPDATE tracks SET file_size = 0 WHERE id = ?1", [old_id])
        .unwrap();

    roots.reattach_with(&TunedSource {
        sizeless_under: Some(roots.new.clone()),
        ..TunedSource::default()
    });

    assert_ne!(id_at(&roots, &new_path), old_id);
}
