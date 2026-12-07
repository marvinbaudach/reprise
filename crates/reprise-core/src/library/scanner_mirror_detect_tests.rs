//! Which directory a phone scan follows: the tree itself, the mirror inside it,
//! or none.

use std::path::{Path, PathBuf};

use super::*;
use crate::device_sync::track_metadata_list::FILE_NAME;
use crate::library::source::{
    LibraryDirectoryEntry, LibraryReadHandle, LibraryWalkOrder, LibraryWalkVisitor,
    UnixLibrarySource,
};

/// The places the phone looks, for a filesystem-shaped tree: the Android
/// adapter derives the same two subtree candidates from the tree's document id.
pub(super) fn filesystem_candidates(root: &Path) -> MirrorCandidates {
    let at = |directory: PathBuf| MirrorCandidate {
        metadata_list: directory.join(FILE_NAME),
        directory,
    };
    MirrorCandidates {
        root: root.to_owned(),
        root_list: root.join(FILE_NAME),
        subtrees: vec![
            at(root.join("Reprise")),
            at(root.join("Music").join("Reprise")),
        ],
    }
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn detect(root: &Path, previous: Option<&Path>) -> MirrorDetection {
    detect_mirror_root(&UnixLibrarySource, &filesystem_candidates(root), previous)
}

#[test]
fn mtp_70_a_list_at_the_tree_root_makes_the_tree_the_mirror() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join(FILE_NAME));
    touch(&tmp.path().join("Reprise").join(FILE_NAME));

    assert_eq!(detect(tmp.path(), None), MirrorDetection::TreeRoot);
}

#[test]
fn mtp_70_a_mirror_folder_inside_the_tree_is_followed() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Own").join("song.flac"));
    touch(&tmp.path().join("Reprise").join(FILE_NAME));

    assert_eq!(
        detect(tmp.path(), None),
        MirrorDetection::Subtree(tmp.path().join("Reprise"))
    );
}

#[test]
fn mtp_70_a_storage_root_tree_finds_music_reprise() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Music").join("Reprise").join(FILE_NAME));

    assert_eq!(
        detect(tmp.path(), None),
        MirrorDetection::Subtree(tmp.path().join("Music").join("Reprise"))
    );
}

#[test]
fn mtp_70_no_list_anywhere_is_an_ordinary_library() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Own").join("song.flac"));
    std::fs::create_dir_all(tmp.path().join("Reprise")).unwrap();

    assert_eq!(detect(tmp.path(), None), MirrorDetection::NoMirror);
}

#[test]
fn mtp_70_a_decoy_list_elsewhere_is_never_looked_at() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Own").join("Reprise").join(FILE_NAME));
    touch(&tmp.path().join("Elsewhere").join(FILE_NAME));
    touch(&tmp.path().join("Reprise2").join(FILE_NAME));

    assert_eq!(detect(tmp.path(), None), MirrorDetection::NoMirror);
}

/// A filesystem source whose probe cannot answer for everything under the
/// listed paths, as a provider that errors on a document it has none of, and
/// whose listings fail under others.
struct Flaky {
    unprobeable_under: Vec<PathBuf>,
    unlistable_under: Vec<PathBuf>,
}

impl Flaky {
    fn failing_at(prefix: &Path, probe: bool, list: bool) -> Self {
        Self {
            unprobeable_under: if probe {
                vec![prefix.to_owned()]
            } else {
                Vec::new()
            },
            unlistable_under: if list {
                vec![prefix.to_owned()]
            } else {
                Vec::new()
            },
        }
    }
}

impl LibrarySource for Flaky {
    fn probe(&self, at: &Path, links: LibraryLinkMode) -> LibraryPathPresence {
        if self
            .unprobeable_under
            .iter()
            .any(|prefix| at.starts_with(prefix))
        {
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
    fn open_read(&self, at: &Path) -> std::io::Result<LibraryReadHandle> {
        UnixLibrarySource.open_read(at)
    }
    fn read_directory(&self, directory: &Path) -> Option<Vec<LibraryDirectoryEntry>> {
        if self
            .unlistable_under
            .iter()
            .any(|prefix| directory.starts_with(prefix))
        {
            return None;
        }
        UnixLibrarySource.read_directory(directory)
    }
    fn walk(&self, root: &Path, order: LibraryWalkOrder, visitor: &mut dyn LibraryWalkVisitor) {
        UnixLibrarySource.walk(root, order, visitor);
    }
}

#[test]
fn mtp_70_a_provider_that_fails_on_missing_documents_is_asked_by_listing() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Reprise").join(FILE_NAME));
    let source = Flaky::failing_at(tmp.path(), true, false);

    let detection = detect_mirror_root(&source, &filesystem_candidates(tmp.path()), None);

    assert_eq!(
        detection,
        MirrorDetection::Subtree(tmp.path().join("Reprise"))
    );
}

#[test]
fn mtp_70_a_provider_that_fails_on_missing_documents_still_scans_a_tree_without_a_mirror() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("Own").join("song.flac"));
    let source = Flaky::failing_at(tmp.path(), true, false);

    let detection = detect_mirror_root(&source, &filesystem_candidates(tmp.path()), None);

    assert_eq!(detection, MirrorDetection::NoMirror);
}

#[test]
fn mtp_70_a_place_that_cannot_be_probed_or_listed_is_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    let source = Flaky::failing_at(tmp.path(), true, true);

    let detection = detect_mirror_root(&source, &filesystem_candidates(tmp.path()), None);

    assert_eq!(detection, MirrorDetection::NoMirror);
}

#[test]
fn mtp_70_the_mirror_the_last_scan_followed_is_never_skipped_when_it_cannot_be_read() {
    let tmp = tempfile::tempdir().unwrap();
    let source = Flaky::failing_at(tmp.path(), true, true);
    let candidates = filesystem_candidates(tmp.path());

    let in_subtree = detect_mirror_root(&source, &candidates, Some(&tmp.path().join("Reprise")));
    let whole_tree = detect_mirror_root(&source, &candidates, Some(tmp.path()));

    assert_eq!(in_subtree, MirrorDetection::Unreadable);
    assert_eq!(whole_tree, MirrorDetection::Unreadable);
}
