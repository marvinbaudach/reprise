//! Re-choosing a tree after a restore: the previous tree's rows follow the
//! files to the new tree only when the old grant is gone (#1464).

use std::fs::File;
use std::os::fd::IntoRawFd;
use std::path::PathBuf;

use super::{MusicLibrary, ScanProgressListener, ScanProgressUpdate, WindowRange};
use reprise_core::library::stats;

use crate::source::{SafSource, SafSourceError, SourceChild, SourceFacts};

const OLD_TREE: &str = "content://com.android.externalstorage.documents/tree/primary%3AMusic";
const NEW_TREE: &str = "content://com.android.externalstorage.documents/tree/1234-ABCD%3AMusic";
const FILE_SIZE: u64 = 12_066;

struct QuietProgress;

impl ScanProgressListener for QuietProgress {
    fn on_progress(&self, _progress: ScanProgressUpdate) {}
}

/// One `sine.flac` below `Artist/`, addressed the way the external storage
/// provider does under a tree of the given volume.
struct VolumeSource {
    tree: &'static str,
    volume: &'static str,
    /// The one audio file below `Artist/`.
    file_name: &'static str,
    /// The tree used before. With a grant its documents keep answering
    /// probes (a user who switches collections on purpose); without one the
    /// provider refuses, which the scanner can only read as "unknown".
    previous: Option<(&'static VolumeSource, bool)>,
}

impl VolumeSource {
    fn directory_uri(&self) -> String {
        format!("{}/document/{}%3AMusic%2FArtist", self.tree, self.volume)
    }

    fn track_uri(&self) -> String {
        format!("{}%2F{}", self.directory_uri(), self.file_name)
    }

    fn directory_facts(&self, name: &str, document_id: String) -> SourceFacts {
        SourceFacts {
            display_name: Some(name.to_owned()),
            is_file: false,
            is_directory: true,
            size_bytes: None,
            modified_unix_ms: Some(1_775_000_000_000),
            document_id,
        }
    }

    fn track_document_id(&self) -> String {
        format!("{}:Music/Artist/{}", self.volume, self.file_name)
    }
}

impl SafSource for VolumeSource {
    fn residence_token(&self, _uri: String) -> Result<Option<i64>, SafSourceError> {
        Ok(Some(41))
    }

    fn probe(
        &self,
        uri: String,
        _follow_links: bool,
    ) -> Result<Option<SourceFacts>, SafSourceError> {
        if let Some((other, granted)) = self.previous {
            if uri.starts_with(other.tree) {
                return if granted {
                    other.probe(uri, false)
                } else {
                    Err(SafSourceError::Io {
                        detail: "no persisted grant for this tree".to_owned(),
                    })
                };
            }
        }
        Ok(if uri == self.tree {
            Some(self.directory_facts("Music", format!("{}:Music", self.volume)))
        } else if uri == self.directory_uri() {
            Some(self.directory_facts("Artist", format!("{}:Music/Artist", self.volume)))
        } else if uri == self.track_uri() {
            Some(SourceFacts {
                display_name: Some(self.file_name.to_owned()),
                is_file: true,
                is_directory: false,
                size_bytes: Some(FILE_SIZE),
                modified_unix_ms: Some(1_775_000_123_456),
                document_id: self.track_document_id(),
            })
        } else {
            None
        })
    }

    fn list_children(&self, uri: String) -> Result<Vec<SourceChild>, SafSourceError> {
        Ok(if uri == self.tree {
            vec![SourceChild {
                uri: self.directory_uri(),
                display_name: Some("Artist".to_owned()),
                is_file: false,
                is_directory: true,
                size_bytes: None,
                modified_unix_ms: Some(1_775_000_000_000),
                document_id: format!("{}:Music/Artist", self.volume),
            }]
        } else if uri == self.directory_uri() {
            vec![SourceChild {
                uri: self.track_uri(),
                display_name: Some(self.file_name.to_owned()),
                is_file: true,
                is_directory: false,
                size_bytes: Some(FILE_SIZE),
                modified_unix_ms: Some(1_775_000_123_456),
                document_id: self.track_document_id(),
            }]
        } else {
            Vec::new()
        })
    }

    fn open_read_fd(&self, uri: String) -> Result<i32, SafSourceError> {
        if uri != self.track_uri() {
            return Err(SafSourceError::Io {
                detail: format!("unexpected document: {uri}"),
            });
        }
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/assets/sine.flac");
        File::open(fixture)
            .map(IntoRawFd::into_raw_fd)
            .map_err(|error| SafSourceError::Io {
                detail: error.to_string(),
            })
    }
}

const OLD_SOURCE: VolumeSource = VolumeSource {
    tree: OLD_TREE,
    volume: "primary",
    file_name: "sine.flac",
    previous: None,
};
const NEW_SOURCE: VolumeSource = VolumeSource {
    tree: NEW_TREE,
    volume: "1234-ABCD",
    file_name: "sine.flac",
    previous: Some((&OLD_SOURCE, false)),
};
const NEW_SOURCE_WITH_OLD_GRANT: VolumeSource = VolumeSource {
    tree: NEW_TREE,
    volume: "1234-ABCD",
    file_name: "sine.flac",
    previous: Some((&OLD_SOURCE, true)),
};

fn library_scanned_under_the_old_tree() -> (tempfile::TempDir, MusicLibrary, i64) {
    let directory = tempfile::tempdir().unwrap();
    let library = MusicLibrary::open(
        directory.path().to_str().unwrap(),
        directory.path().join("cache").to_str().unwrap(),
    )
    .unwrap();
    library
        .set_tree_uri(OLD_TREE.to_owned(), Box::new(OLD_SOURCE), true)
        .unwrap();
    library.scan(Box::new(QuietProgress)).unwrap();
    let track_id = library.list_tracks(full_window()).unwrap().rows[0].id;
    stats::set_rating(&library.writer.lock().unwrap(), track_id, 4).unwrap();
    (directory, library, track_id)
}

fn full_window() -> WindowRange {
    WindowRange {
        offset: 0,
        limit: 500,
    }
}

fn track_rows(library: &MusicLibrary) -> Vec<(i64, String, i32)> {
    let mut rows: Vec<_> = library
        .list_tracks(full_window())
        .unwrap()
        .rows
        .into_iter()
        .map(|row| (row.id, row.uri, row.rating))
        .collect();
    rows.sort();
    rows
}

#[test]
fn start_11_an_unreadable_previous_tree_hands_its_rows_to_the_same_files_under_the_new_tree() {
    let (_directory, library, track_id) = library_scanned_under_the_old_tree();

    library
        .set_tree_uri(NEW_TREE.to_owned(), Box::new(NEW_SOURCE), false)
        .unwrap();
    library.scan(Box::new(QuietProgress)).unwrap();

    assert_eq!(
        track_rows(&library),
        vec![(track_id, NEW_SOURCE.track_uri(), 4)]
    );
}

#[test]
fn start_11_the_previous_tree_survives_a_restart_between_choosing_and_scanning() {
    let (directory, library, track_id) = library_scanned_under_the_old_tree();
    library
        .set_tree_uri(NEW_TREE.to_owned(), Box::new(NEW_SOURCE), false)
        .unwrap();
    drop(library);

    let reopened = MusicLibrary::open(
        directory.path().to_str().unwrap(),
        directory.path().join("cache").to_str().unwrap(),
    )
    .unwrap();
    reopened
        .set_tree_uri(NEW_TREE.to_owned(), Box::new(NEW_SOURCE), true)
        .unwrap();
    reopened.scan(Box::new(QuietProgress)).unwrap();

    assert_eq!(
        track_rows(&reopened),
        vec![(track_id, NEW_SOURCE.track_uri(), 4)]
    );
}

#[test]
fn start_11_a_readable_previous_tree_is_a_deliberate_switch_and_keeps_its_own_rows() {
    let (_directory, library, track_id) = library_scanned_under_the_old_tree();

    library
        .set_tree_uri(
            NEW_TREE.to_owned(),
            Box::new(NEW_SOURCE_WITH_OLD_GRANT),
            true,
        )
        .unwrap();
    library.scan(Box::new(QuietProgress)).unwrap();

    let rows = track_rows(&library);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[0], (track_id, OLD_SOURCE.track_uri(), 4));
    assert_eq!(rows[1].1, NEW_SOURCE.track_uri());
    assert_ne!(rows[1].0, track_id);
    assert_eq!(rows[1].2, 0);
}

/// The new tree holds a different file, so the old tree's row has no partner.
const NEW_SOURCE_WITHOUT_THE_OLD_FILE: VolumeSource = VolumeSource {
    tree: NEW_TREE,
    volume: "1234-ABCD",
    file_name: "other.flac",
    previous: Some((&OLD_SOURCE, false)),
};

#[test]
fn start_11_a_previous_row_with_no_partner_is_reported_missing_after_the_scan() {
    let (_directory, library, track_id) = library_scanned_under_the_old_tree();

    library
        .set_tree_uri(
            NEW_TREE.to_owned(),
            Box::new(NEW_SOURCE_WITHOUT_THE_OLD_FILE),
            false,
        )
        .unwrap();
    library.scan(Box::new(QuietProgress)).unwrap();

    let rows = track_rows(&library);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].1, NEW_SOURCE_WITHOUT_THE_OLD_FILE.track_uri());
    assert_ne!(rows[0].0, track_id);
    let reader = library.reader().unwrap();
    assert_eq!(reprise_core::queries::count_missing(&reader).unwrap(), 1);
}

const MUSIC_TREE: &str = OLD_TREE;
const MUSIC_ROCK_TREE: &str =
    "content://com.android.externalstorage.documents/tree/primary%3AMusic%2FRock";
const MUSIC_UNESCAPED_TREE: &str =
    "content://com.android.externalstorage.documents/tree/primary:Music";
const MUSIC_TWO_TREE: &str =
    "content://com.android.externalstorage.documents/tree/primary%3AMusic2";

/// The previous root the next scan would use after choosing `old` and then,
/// with the old grant gone, `new`.
fn previous_root_after_choosing(
    old: &str,
    new: &str,
) -> Option<reprise_core::library::scanner::PreviousRoot> {
    let directory = tempfile::tempdir().unwrap();
    let library = MusicLibrary::open(
        directory.path().to_str().unwrap(),
        directory.path().join("cache").to_str().unwrap(),
    )
    .unwrap();
    library
        .set_tree_uri(old.to_owned(), Box::new(OLD_SOURCE), true)
        .unwrap();
    library
        .set_tree_uri(new.to_owned(), Box::new(OLD_SOURCE), false)
        .unwrap();
    library.previous_root(std::path::Path::new(new)).unwrap()
}

#[test]
fn start_11_a_new_tree_inside_the_previous_one_never_reattaches() {
    assert_eq!(
        previous_root_after_choosing(MUSIC_TREE, MUSIC_ROCK_TREE),
        None
    );
}

#[test]
fn start_11_a_new_tree_around_the_previous_one_never_reattaches() {
    assert_eq!(
        previous_root_after_choosing(MUSIC_ROCK_TREE, MUSIC_TREE),
        None
    );
}

#[test]
fn start_11_the_same_tree_spelled_differently_never_reattaches() {
    assert_eq!(
        previous_root_after_choosing(MUSIC_TREE, MUSIC_UNESCAPED_TREE),
        None
    );
}

#[test]
fn start_11_a_sibling_folder_sharing_a_name_prefix_still_reattaches() {
    let previous = previous_root_after_choosing(MUSIC_TREE, MUSIC_TWO_TREE).unwrap();
    assert_eq!(previous.path, std::path::PathBuf::from(MUSIC_TREE));
}
