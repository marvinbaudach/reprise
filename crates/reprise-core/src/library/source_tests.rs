use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use super::{
    LibraryDirectoryEntry, LibraryLinkMode, LibraryPathPresence, LibraryReadHandle, LibrarySource,
    LibraryWalkOrder, LibraryWalkVisitor, UnixLibrarySource,
};
use crate::models::MissingReason;

fn dev_of(path: &Path) -> u64 {
    std::fs::symlink_metadata(path).unwrap().dev()
}

#[test]
fn unix_source_uses_the_nearest_existing_ancestor_residence_token() {
    let dir = tempfile::tempdir().unwrap();
    let expected = dev_of(dir.path()) as i64;
    let missing_track = dir.path().join("missing/track.flac");

    assert_eq!(
        UnixLibrarySource.residence_token(&missing_track),
        Some(expected)
    );
}

#[test]
fn unix_source_adoption_key_is_the_slash_joined_relative_path() {
    let root = Path::new("/music");
    let at = Path::new("/music/Artist/album/track.flac");

    assert_eq!(
        UnixLibrarySource.adoption_key(root, at).as_deref(),
        Some("Artist/album/track.flac")
    );
}

#[test]
fn unix_source_has_no_adoption_key_outside_the_root() {
    assert_eq!(
        UnixLibrarySource.adoption_key(Path::new("/music"), Path::new("/other/track.flac")),
        None
    );
}

/// The file's real device recorded: its directory still exists and still
/// belongs to the same device, so the only honest conclusion is that the
/// file itself was deleted.
#[test]
fn unix_source_reports_deleted_when_the_device_matches() {
    let dir = tempfile::tempdir().unwrap();
    let real_dev = dev_of(dir.path());
    let gone_path = dir.path().join("gone.flac");

    assert_eq!(
        UnixLibrarySource.reachability(&gone_path, Some(real_dev as i64)),
        MissingReason::Deleted
    );
}

/// The token comparison is not dead weight behind the parent check: when
/// a whole album folder is deleted, the file's immediate parent is gone
/// too, so the parent-reachable shortcut does NOT apply and the verdict
/// falls through to the stored token. A matching token then means the
/// filesystem the track lived on is still the one mounted here — the
/// folder was deleted, not unmounted.
///
/// Every other `Deleted` case in this module keeps the immediate parent
/// alive and therefore never reaches this arm; without this test the
/// fall-through path has no coverage at all.
#[test]
fn unix_source_reports_deleted_when_the_whole_folder_is_gone_but_the_device_matches() {
    let dir = tempfile::tempdir().unwrap();
    let real_dev = dev_of(dir.path());
    // `gone-album` is never created: the track's parent is absent, its
    // grandparent (the temp dir) is present and on `real_dev`.
    let gone_path = dir.path().join("gone-album/gone.flac");
    assert!(
        !gone_path.parent().unwrap().exists(),
        "the parent must be absent, otherwise this test silently \
         re-tests the parent-reachable shortcut instead"
    );

    assert_eq!(
        UnixLibrarySource.reachability(&gone_path, Some(real_dev as i64)),
        MissingReason::Deleted
    );
}

/// A btrfs subvolume can receive a different anonymous device number after
/// a reboot. The still-existing parent is stronger evidence than that stale
/// token: the source is reachable and only the track itself is gone.
#[test]
fn unix_source_reports_deleted_when_parent_exists_but_device_differs() {
    let dir = tempfile::tempdir().unwrap();
    let real_dev = dev_of(dir.path());
    let gone_path = dir.path().join("gone.flac");

    assert_eq!(
        UnixLibrarySource.reachability(&gone_path, Some(real_dev as i64 + 99_999)),
        MissingReason::Deleted
    );
}

/// A confirmed-present parent is sufficient evidence even when the earlier
/// scan could not record a device token.
#[test]
fn unix_source_reports_deleted_when_parent_exists_without_a_stored_device() {
    let dir = tempfile::tempdir().unwrap();
    let gone_path = dir.path().join("gone.flac");

    assert_eq!(
        UnixLibrarySource.reachability(&gone_path, None),
        MissingReason::Deleted
    );
}

#[test]
fn unix_source_reports_unmounted_when_parent_is_gone_and_device_differs() {
    let dir = tempfile::tempdir().unwrap();
    let real_dev = dev_of(dir.path());
    let gone_path = dir.path().join("gone-album/gone.flac");

    assert_eq!(
        UnixLibrarySource.reachability(&gone_path, Some(real_dev as i64 + 99_999)),
        MissingReason::Unmounted
    );
}

struct NoMountUnixSource;

impl LibrarySource for NoMountUnixSource {
    fn residence_token(&self, at: &Path) -> Option<i64> {
        UnixLibrarySource.residence_token(at)
    }

    fn mount_point(&self, _at: &Path) -> Option<std::path::PathBuf> {
        None
    }

    fn display_name(&self, at: &Path) -> Option<String> {
        UnixLibrarySource.display_name(at)
    }

    fn container_name(&self, at: &Path) -> Option<String> {
        UnixLibrarySource.container_name(at)
    }

    fn relative_path(&self, root: &Path, at: &Path) -> Option<std::path::PathBuf> {
        UnixLibrarySource.relative_path(root, at)
    }

    fn open_read(&self, at: &Path) -> std::io::Result<LibraryReadHandle> {
        UnixLibrarySource.open_read(at)
    }

    fn probe(&self, at: &Path, links: LibraryLinkMode) -> LibraryPathPresence {
        UnixLibrarySource.probe(at, links)
    }

    fn read_directory(&self, directory: &Path) -> Option<Vec<LibraryDirectoryEntry>> {
        UnixLibrarySource.read_directory(directory)
    }

    fn walk(&self, root: &Path, order: LibraryWalkOrder, visitor: &mut dyn LibraryWalkVisitor) {
        UnixLibrarySource.walk(root, order, visitor);
    }
}

#[test]
fn path_source_without_a_mount_boundary_never_claims_unmounted() {
    let dir = tempfile::tempdir().unwrap();
    let real_dev = dev_of(dir.path());
    let gone_path = dir.path().join("gone-album/gone.flac");

    assert_eq!(
        NoMountUnixSource.reachability(&gone_path, Some(real_dev as i64 + 99_999)),
        MissingReason::Unknown
    );
}

#[test]
fn unix_source_opens_library_content_as_a_seekable_reader() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("track.flac");
    std::fs::write(&path, b"library bytes").unwrap();

    let mut handle = UnixLibrarySource.open_read(&path).unwrap();
    let mut content = String::new();
    handle.read_to_string(&mut content).unwrap();
    assert_eq!(content, "library bytes");

    handle.seek(SeekFrom::Start(8)).unwrap();
    let mut tail = String::new();
    handle.read_to_string(&mut tail).unwrap();
    assert_eq!(tail, "bytes");
}

/// A source whose residence token is a DocumentsProvider tree id rather
/// than an `st_dev`, touching no filesystem at all. It exists to prove the
/// classification in [`LibrarySource::reachability`] is a comparison of
/// opaque tokens and carries no POSIX assumption — the property the
/// Android SAF source will depend on.
struct DocumentTreeSource {
    provider_tree_id: Option<&'static str>,
}

impl LibrarySource for DocumentTreeSource {
    fn residence_token(&self, _at: &Path) -> Option<i64> {
        self.provider_tree_id?.strip_prefix("tree-")?.parse().ok()
    }

    fn mount_point(&self, _at: &Path) -> Option<std::path::PathBuf> {
        None
    }

    fn display_name(&self, _at: &Path) -> Option<String> {
        None
    }

    fn container_name(&self, _at: &Path) -> Option<String> {
        None
    }

    fn relative_path(&self, root: &Path, at: &Path) -> Option<std::path::PathBuf> {
        at.strip_prefix(root).ok().map(Path::to_path_buf)
    }

    fn open_read(&self, _at: &Path) -> std::io::Result<LibraryReadHandle> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "residence-only test source has no content tree",
        ))
    }

    /// Unused by this double's tests. Made explicit rather than inherited:
    /// the trait has no defaults precisely so a source cannot answer
    /// "absent" for a question it was never taught to answer.
    fn probe(&self, _at: &Path, _links: LibraryLinkMode) -> LibraryPathPresence {
        LibraryPathPresence::Unknown
    }

    fn read_directory(&self, _directory: &Path) -> Option<Vec<LibraryDirectoryEntry>> {
        None
    }

    /// This double exists to exercise residence classification only, and
    /// the tests below never walk it. An empty walk is the honest answer
    /// for a source with no tree at all — not a stub standing in for one.
    fn walk(&self, _root: &Path, _order: LibraryWalkOrder, _visitor: &mut dyn LibraryWalkVisitor) {}
}

#[test]
fn a_non_posix_token_yields_the_same_triad() {
    let at = Path::new("content:/music/album/track.flac");
    let under = |tree| DocumentTreeSource {
        provider_tree_id: tree,
    };

    assert_eq!(
        under(Some("tree-41")).reachability(at, Some(41)),
        MissingReason::Deleted
    );
    assert_eq!(
        under(Some("tree-73")).reachability(at, Some(41)),
        MissingReason::Unmounted
    );
    assert_eq!(
        under(None).reachability(at, Some(41)),
        MissingReason::Unknown
    );
}
