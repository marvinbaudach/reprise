//! MTP-70: a phone scan whose tree holds the desktop mirror follows the mirror.
//!
//! Every test builds the tree a phone-first user has: `Music/Own` with music of
//! their own, and `Music/Reprise`, the mirror the desktop synced.

use std::path::{Path, PathBuf};

use super::detect_tests::filesystem_candidates;
use crate::db::Db;
use crate::device_sync::track_metadata_list::{TrackMetadataEntry, TrackMetadataList, FILE_NAME};
use crate::library::playlists;
use crate::library::scanner::tests::{completed, fixture_copy, tag_file};
use crate::library::scanner::{scan_folder, scan_folder_following_mirror, ScanOutcome, ScanReport};
use crate::library::source::{
    self, LibraryLinkMode, LibraryPathPresence, LibrarySource, UnixLibrarySource,
};

pub(super) struct Phone {
    pub(super) root: tempfile::TempDir,
    pub(super) db: Db,
}

impl Phone {
    pub(super) fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let phone = Self {
            root,
            db: Db::open_in_memory().unwrap(),
        };
        std::fs::create_dir_all(phone.own_dir()).unwrap();
        std::fs::create_dir_all(phone.mirror_dir()).unwrap();
        phone
    }

    pub(super) fn own_dir(&self) -> PathBuf {
        self.root.path().join("Own")
    }

    pub(super) fn mirror_dir(&self) -> PathBuf {
        self.root.path().join("Reprise")
    }

    pub(super) fn track(&self, dir: &Path, file: &str, title: &str) -> PathBuf {
        let path = fixture_copy(dir, file);
        tag_file(&path, title, "Artist", title);
        path
    }

    pub(super) fn own(&self, file: &str, title: &str) -> PathBuf {
        self.track(&self.own_dir(), file, title)
    }

    pub(super) fn mirrored(&self, file: &str, title: &str) -> PathBuf {
        self.track(&self.mirror_dir(), file, title)
    }

    pub(super) fn write_list(&self, entries: &[(&str, i32, i64)]) {
        let list = TrackMetadataList::new(
            entries
                .iter()
                .map(|(path, rating, play_count)| TrackMetadataEntry {
                    device_path: (*path).into(),
                    rating: *rating,
                    play_count: *play_count,
                })
                .collect(),
        )
        .encode()
        .unwrap();
        std::fs::write(self.mirror_dir().join(FILE_NAME), list).unwrap();
    }

    pub(super) fn write_playlist(&self, file: &str, entries: &[&str]) {
        let mut text = String::from("#EXTM3U\n");
        for entry in entries {
            text.push_str(&format!("#EXTINF:1,x\n{entry}\n"));
        }
        std::fs::write(self.mirror_dir().join(file), text).unwrap();
    }

    /// The scan before the desktop ever synced: the whole tree.
    pub(super) fn scan_whole_tree(&self) -> ScanReport {
        completed(scan_folder(&self.db, self.root.path()).unwrap())
    }

    pub(super) fn follow(&self) -> ScanOutcome {
        scan_folder_following_mirror(
            &UnixLibrarySource,
            &self.db,
            self.root.path(),
            &filesystem_candidates(self.root.path()),
            None,
            |_| {},
        )
        .unwrap()
    }

    pub(super) fn titles(&self) -> Vec<String> {
        self.db
            .conn()
            .prepare("SELECT title FROM tracks ORDER BY title")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    pub(super) fn id_of(&self, title: &str) -> i64 {
        self.db
            .conn()
            .query_row("SELECT id FROM tracks WHERE title = ?1", [title], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

#[test]
fn mtp_70_the_phone_indexes_the_mirror_once_with_the_desktops_ratings() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 5, 7)]);
    phone.scan_whole_tree();

    completed(phone.follow());

    assert_eq!(phone.titles(), ["One"]);
    let (rating, plays): (i64, i64) = phone
        .db
        .conn()
        .query_row("SELECT rating, play_count FROM tracks", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!((rating, plays), (5, 7));
    assert_eq!(
        crate::device_sync::mobile_import::device_path_for_track(&phone.db, phone.id_of("One"))
            .unwrap(),
        Some("one.flac".to_owned()),
        "the device path is relative to the mirror, not to the tree"
    );
}

#[test]
fn mtp_70_a_first_scan_of_the_tree_never_indexes_the_mirror_twice() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 4, 2)]);

    completed(phone.follow());

    assert_eq!(phone.titles(), ["One"]);
}

#[test]
fn mtp_70_tracks_outside_the_mirror_leave_with_their_history_and_files_stay() {
    let phone = Phone::new();
    let mine = phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 1, 1)]);
    phone.scan_whole_tree();
    let doomed = phone.id_of("Mine");
    phone
        .db
        .conn()
        .execute(
            "UPDATE tracks SET rating = 3, play_count = 9 WHERE id = ?1",
            [doomed],
        )
        .unwrap();

    completed(phone.follow());

    assert_eq!(phone.titles(), ["One"]);
    assert!(mine.is_file(), "the file on disk is never touched");
    let leftovers: i64 = phone
        .db
        .conn()
        .query_row(
            "SELECT count(*) FROM track_mobile_sync_paths WHERE track_id = ?1",
            [doomed],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(leftovers, 0);
}

#[test]
fn mtp_70_the_purged_tracks_are_counted_in_the_reports_vanished() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.own("also.flac", "Also");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 0, 0)]);
    phone.scan_whole_tree();

    let report = completed(phone.follow());

    assert_eq!(phone.titles(), ["One"]);
    assert_eq!(report.vanished, 2, "the two tracks outside the mirror left");
}

#[test]
fn mtp_70_a_phone_playlist_of_only_own_tracks_is_deleted_and_a_mixed_one_keeps_the_mirror() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.own("also.flac", "Also");
    phone.mirrored("one.flac", "One");
    phone.mirrored("two.flac", "Two");
    phone.write_list(&[("one.flac", 0, 0), ("two.flac", 0, 0)]);
    phone.scan_whole_tree();
    let (mine, also, one, two) = (
        phone.id_of("Mine"),
        phone.id_of("Also"),
        phone.id_of("One"),
        phone.id_of("Two"),
    );
    let only_own = playlists::create_with_tracks(&phone.db, "Only mine", &[mine, also]).unwrap();
    let mixed = playlists::create_with_tracks(&phone.db, "Mixed", &[mine, one, also, two]).unwrap();
    let kept = playlists::create_with_tracks(&phone.db, "Kept", &[one]).unwrap();

    completed(phone.follow());

    assert_eq!(playlists::get(&phone.db, only_own).unwrap(), None);
    assert_eq!(playlists::track_ids(&phone.db, mixed).unwrap(), [one, two]);
    assert_eq!(playlists::track_ids(&phone.db, kept).unwrap(), [one]);
    let positions: Vec<i64> = phone
        .db
        .conn()
        .prepare("SELECT position FROM playlists ORDER BY position")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(positions, [0, 1], "the positions close up after the delete");
    let entry_positions: Vec<i64> = phone
        .db
        .conn()
        .prepare("SELECT position FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position")
        .unwrap()
        .query_map([mixed], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(entry_positions, [0, 1], "the entries stay gapless");
}

#[test]
fn mtp_70_an_empty_phone_playlist_that_held_nothing_removed_is_left_alone() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 0, 0)]);
    phone.scan_whole_tree();
    let empty = playlists::create(&phone.db, "Empty").unwrap();

    completed(phone.follow());

    assert!(playlists::get(&phone.db, empty).unwrap().is_some());
}

/// A source that cannot say whether a mirror's list exists, nor list its folder.
struct Unreadable(PathBuf);

impl LibrarySource for Unreadable {
    fn probe(&self, at: &Path, links: LibraryLinkMode) -> LibraryPathPresence {
        if at.file_name().is_some_and(|name| name == FILE_NAME) {
            LibraryPathPresence::Unknown
        } else {
            UnixLibrarySource.probe(at, links)
        }
    }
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
    fn open_read(&self, at: &Path) -> std::io::Result<source::LibraryReadHandle> {
        UnixLibrarySource.open_read(at)
    }
    fn read_directory(&self, directory: &Path) -> Option<Vec<source::LibraryDirectoryEntry>> {
        // Folders that may hold a list cannot be listed; the walk's own
        // listings go through `walk` and are not asked for here.
        let holds_list = directory.ends_with("Reprise") || directory == self.0;
        (!holds_list)
            .then(|| UnixLibrarySource.read_directory(directory))
            .flatten()
    }
    fn walk(
        &self,
        root: &Path,
        order: source::LibraryWalkOrder,
        visitor: &mut dyn source::LibraryWalkVisitor,
    ) {
        UnixLibrarySource.walk(root, order, visitor);
    }
}

#[test]
fn mtp_70_an_unreadable_mirror_deletes_nothing() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 5, 5)]);
    phone.scan_whole_tree();
    completed(phone.follow());
    let source = Unreadable(phone.root.path().to_owned());
    let scan = || {
        scan_folder_following_mirror(
            &source,
            &phone.db,
            phone.root.path(),
            &filesystem_candidates(phone.root.path()),
            None,
            |_| {},
        )
        .unwrap()
    };

    let outcome = scan();

    assert!(
        matches!(outcome, ScanOutcome::RootUnavailable { .. }),
        "the mirror the last scan followed cannot be read now"
    );
    assert_eq!(phone.titles(), ["One"]);
}

#[test]
fn mtp_70_a_mirror_that_cannot_be_probed_is_not_followed_blind() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 5, 5)]);
    phone.scan_whole_tree();
    let source = Unreadable(phone.root.path().to_owned());

    let outcome = scan_folder_following_mirror(
        &source,
        &phone.db,
        phone.root.path(),
        &filesystem_candidates(phone.root.path()),
        None,
        |_| {},
    )
    .unwrap();

    completed(outcome);
    assert_eq!(
        phone.titles(),
        ["Mine", "One"],
        "nothing is deleted on a guess"
    );
}

#[test]
fn mtp_70_a_mirror_whose_list_cannot_be_decoded_deletes_nothing() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 5, 5)]);
    phone.scan_whole_tree();
    std::fs::write(phone.mirror_dir().join(FILE_NAME), b"not a list").unwrap();

    completed(phone.follow());

    assert_eq!(phone.titles(), ["Mine", "One"]);
}

#[test]
fn mtp_70_a_mirror_with_no_audio_deletes_nothing() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.write_list(&[]);
    phone.scan_whole_tree();

    completed(phone.follow());

    assert_eq!(phone.titles(), ["Mine"]);
}

#[test]
fn mtp_70_a_tree_without_a_mirror_scans_as_before() {
    let phone = Phone::new();
    phone.own("mine.flac", "Mine");
    phone.mirrored("one.flac", "One");

    completed(phone.follow());

    assert_eq!(phone.titles(), ["Mine", "One"]);
    let setting_events: i64 = phone
        .db
        .conn()
        .query_row(
            "SELECT count(*) FROM change_log WHERE entity = 'settings' AND entity_id = ?1",
            [super::MIRROR_ROOT_KEY],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(setting_events, 0, "no mirror, nothing to remember");
}

#[test]
fn mtp_70_a_sibling_whose_name_starts_like_the_mirror_is_not_inside_it() {
    assert!(super::purge::is_under(
        Path::new("content://p/tree/t/document/primary%3AMusic%2FReprise"),
        "content://p/tree/t/document/primary%3AMusic%2FReprise%2Fa.flac"
    ));
    assert!(!super::purge::is_under(
        Path::new("content://p/tree/t/document/primary%3AMusic%2FReprise"),
        "content://p/tree/t/document/primary%3AMusic%2FReprise2%2Fa.flac"
    ));
    assert!(super::purge::is_under(
        Path::new("/music/Reprise"),
        "/music/Reprise/a.flac"
    ));
    assert!(!super::purge::is_under(
        Path::new("/music/Reprise"),
        "/music/Reprise2/a.flac"
    ));
}

#[test]
fn mtp_70_the_followed_mirror_is_remembered_and_forgotten_with_it() {
    let phone = Phone::new();
    phone.mirrored("one.flac", "One");
    phone.write_list(&[("one.flac", 0, 0)]);

    completed(phone.follow());
    assert_eq!(
        super::followed_mirror_root(&phone.db).unwrap(),
        Some(phone.mirror_dir().to_string_lossy().into_owned())
    );

    std::fs::remove_file(phone.mirror_dir().join(FILE_NAME)).unwrap();
    completed(phone.follow());
    assert_eq!(super::followed_mirror_root(&phone.db).unwrap(), None);
}
