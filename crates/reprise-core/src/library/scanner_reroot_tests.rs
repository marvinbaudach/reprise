use super::tests::{completed, fixture_copy, row_by_path, tag_file};
use super::*;

/// Two sibling roots, each with an `Artist` folder, for a library that was
/// scanned under `old` and is now chosen again as `new`.
pub(super) struct Roots {
    _temp: tempfile::TempDir,
    pub(super) db: crate::db::Db,
    pub(super) old: std::path::PathBuf,
    pub(super) new: std::path::PathBuf,
}

impl Roots {
    pub(super) fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let old = temp.path().join("old");
        let new = temp.path().join("new");
        std::fs::create_dir_all(old.join("Artist")).unwrap();
        std::fs::create_dir_all(new.join("Artist")).unwrap();
        Self {
            _temp: temp,
            db: crate::db::Db::open_in_memory().unwrap(),
            old,
            new,
        }
    }

    /// A tagged copy of the fixture below `root/Artist`. Two copies with the
    /// same title carry the same bytes, so their size and duration agree.
    pub(super) fn track(
        root: &std::path::Path,
        folder: &str,
        name: &str,
        title: &str,
    ) -> std::path::PathBuf {
        let directory = root.join(folder);
        std::fs::create_dir_all(&directory).unwrap();
        let path = fixture_copy(&directory, name);
        tag_file(&path, title, "Same Artist", "Same Album");
        path
    }

    pub(super) fn previous(&self) -> PreviousRoot {
        PreviousRoot {
            path: self.old.clone(),
        }
    }

    pub(super) fn scan_old(&self) {
        completed(scan_folder(&self.db, &self.old).unwrap());
    }

    pub(super) fn reattach_with(&self, source: &dyn crate::library::source::LibrarySource) {
        completed(
            scan_folder_with_previous_root(source, &self.db, &self.new, Some(&self.previous()))
                .unwrap(),
        );
    }

    pub(super) fn reattach(&self) {
        self.reattach_with(&UnixLibrarySource);
    }

    pub(super) fn track_count(&self) -> i64 {
        super::tests::row_count(self.db.conn())
    }
}

#[test]
fn reroot_reattaches_a_unique_same_key_file_and_keeps_its_rating() {
    let roots = Roots::new();
    let old_path = Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    let new_path = Roots::track(&roots.new, "Artist", "track.flac", "Same Track");
    roots.scan_old();
    let old_id = row_by_path(roots.db.conn(), &old_path).0;
    roots
        .db
        .conn()
        .execute(
            "UPDATE tracks SET rating = 4, play_count = 7 WHERE id = ?1",
            [old_id],
        )
        .unwrap();
    let playlist =
        crate::library::playlists::create_with_tracks(&roots.db, "Keepers", &[old_id]).unwrap();

    roots.reattach();

    let (new_id, rating, play_count, _) = row_by_path(roots.db.conn(), &new_path);
    assert_eq!(new_id, old_id);
    assert_eq!(rating, 4);
    assert_eq!(play_count, 7);
    assert_eq!(
        crate::library::playlists::track_ids(&roots.db, playlist).unwrap(),
        vec![old_id]
    );
    assert_eq!(roots.track_count(), 1);
}

#[test]
fn reroot_without_a_previous_root_does_not_adopt_the_old_row() {
    let roots = Roots::new();
    let old_path = Roots::track(&roots.old, "Artist", "track.flac", "Same Track");
    let new_path = Roots::track(&roots.new, "Artist", "track.flac", "Same Track");

    roots.scan_old();
    completed(scan_folder(&roots.db, &roots.new).unwrap());

    assert_ne!(
        row_by_path(roots.db.conn(), &old_path).0,
        row_by_path(roots.db.conn(), &new_path).0
    );
    assert_eq!(roots.track_count(), 2);
}
