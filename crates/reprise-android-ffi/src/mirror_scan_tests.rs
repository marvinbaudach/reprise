//! MTP-70 and MTP-72 through the Android boundary: a phone-first library whose
//! tree holds the desktop mirror, read through document URIs the way a
//! DocumentsProvider addresses them.

use std::fs::File;
use std::os::fd::IntoRawFd;
use std::path::{Path, PathBuf};

use reprise_core::device_sync::track_metadata_list::{
    TrackMetadataEntry, TrackMetadataList, FILE_NAME,
};

use crate::source::{SafSource, SafSourceError, SourceChild, SourceFacts};
use crate::{MusicLibrary, ScanProgressListener, ScanProgressUpdate, WindowRange};

const AUTHORITY: &str = "content://com.android.externalstorage.documents/tree";

struct QuietProgress;

impl ScanProgressListener for QuietProgress {
    fn on_progress(&self, _progress: ScanProgressUpdate) {}
}

/// External storage as a DocumentsProvider shows it: `storage` is the volume
/// `primary:`, a document id is the volume, a colon and a path below it, and a
/// document URI is the granted tree's URI, `/document/` and the encoded id.
struct StorageSource {
    storage: PathBuf,
    tree: String,
    /// Some providers fail on a missing document instead of saying it is
    /// absent; the scan must cope with either.
    fails_on_missing: bool,
}

fn encode(id: &str) -> String {
    id.replace(':', "%3A")
        .replace('/', "%2F")
        .replace(' ', "%20")
}

fn decode(encoded: &str) -> String {
    encoded
        .replace("%3A", ":")
        .replace("%2F", "/")
        .replace("%20", " ")
}

impl StorageSource {
    fn path_of(&self, uri: &str) -> Option<PathBuf> {
        let id = match uri.rsplit_once("/document/") {
            Some((_, encoded)) => decode(encoded),
            None => decode(uri.rsplit_once("/tree/")?.1),
        };
        Some(self.storage.join(id.strip_prefix("primary:")?))
    }

    fn uri_of(&self, path: &Path) -> String {
        let relative = path.strip_prefix(&self.storage).unwrap_or(path);
        format!(
            "{}/document/{}",
            self.tree,
            encode(&format!("primary:{}", relative.to_string_lossy()))
        )
    }

    fn facts(path: &Path, uri: &str) -> SourceFacts {
        SourceFacts {
            display_name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned()),
            is_file: path.is_file(),
            is_directory: path.is_dir(),
            size_bytes: path.metadata().ok().map(|metadata| metadata.len()),
            modified_unix_ms: Some(1_775_000_000_000),
            document_id: uri.to_owned(),
        }
    }
}

impl SafSource for StorageSource {
    fn residence_token(&self, _uri: String) -> Result<Option<i64>, SafSourceError> {
        Ok(Some(7))
    }

    fn probe(
        &self,
        uri: String,
        _follow_links: bool,
    ) -> Result<Option<SourceFacts>, SafSourceError> {
        let Some(path) = self.path_of(&uri) else {
            return Ok(None);
        };
        if !path.exists() && self.fails_on_missing {
            return Err(SafSourceError::Unknown {
                detail: "the provider returned no metadata cursor".to_owned(),
            });
        }
        Ok(path.exists().then(|| Self::facts(&path, &uri)))
    }

    fn list_children(&self, uri: String) -> Result<Vec<SourceChild>, SafSourceError> {
        let path = self.path_of(&uri).ok_or(SafSourceError::NotFound {
            detail: uri.clone(),
        })?;
        let entries = std::fs::read_dir(&path).map_err(|error| SafSourceError::Io {
            detail: error.to_string(),
        })?;
        Ok(entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let uri = self.uri_of(&path);
                let facts = Self::facts(&path, &uri);
                Some(SourceChild {
                    uri,
                    display_name: facts.display_name,
                    is_file: facts.is_file,
                    is_directory: facts.is_directory,
                    size_bytes: facts.size_bytes,
                    modified_unix_ms: facts.modified_unix_ms,
                    document_id: facts.document_id,
                })
            })
            .collect())
    }

    fn open_read_fd(&self, uri: String) -> Result<i32, SafSourceError> {
        let path = self.path_of(&uri).ok_or(SafSourceError::NotFound {
            detail: uri.clone(),
        })?;
        File::open(path)
            .map(IntoRawFd::into_raw_fd)
            .map_err(|error| SafSourceError::Io {
                detail: error.to_string(),
            })
    }
}

fn file_name(uri: &str) -> String {
    decode(uri.rsplit("%2F").next().unwrap_or(uri))
}

/// A phone: its storage on disk, the library on top of it, and the tree the
/// user granted.
struct Phone {
    storage: tempfile::TempDir,
    _app: tempfile::TempDir,
    library: MusicLibrary,
    tree: String,
    fails_on_missing: bool,
}

impl Phone {
    /// `tree_id` is the granted tree's document id, such as `primary:Music`.
    fn new(tree_id: &str) -> Self {
        let storage = tempfile::tempdir().unwrap();
        let app = tempfile::tempdir().unwrap();
        let library =
            MusicLibrary::open(app.path().to_str().unwrap(), app.path().to_str().unwrap()).unwrap();
        Self {
            storage,
            _app: app,
            library,
            tree: format!("{AUTHORITY}/{}", encode(tree_id)),
            fails_on_missing: false,
        }
    }

    /// A song at `relative` below the storage root. All songs share the
    /// fixture's audio, so a test tells them apart by file name.
    fn song(&self, relative: &str) {
        let path = self.storage.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../android/app/src/main/assets/sine.flac");
        std::fs::copy(fixture, &path).unwrap();
    }

    fn write(&self, relative: &str, bytes: &[u8]) {
        let path = self.storage.path().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn desktop_list(&self, mirror: &str, entries: &[(&str, i32, i64)]) {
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
        self.write(&format!("{mirror}/{FILE_NAME}"), &list);
    }

    fn scan(&self) {
        let source = StorageSource {
            storage: self.storage.path().to_owned(),
            tree: self.tree.clone(),
            fails_on_missing: self.fails_on_missing,
        };
        self.library
            .set_tree_uri(self.tree.clone(), Box::new(source), true)
            .unwrap();
        self.library.scan(Box::new(QuietProgress)).unwrap();
    }

    /// The file names of the tracks in the library.
    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .library
            .list_tracks(WindowRange {
                offset: 0,
                limit: 100,
            })
            .unwrap()
            .rows
            .into_iter()
            .map(|row| file_name(&row.uri))
            .collect();
        names.sort();
        names
    }
}

#[test]
fn mtp_70_a_music_tree_with_its_own_files_and_the_mirror_ends_as_the_mirror() {
    let phone = Phone::new("primary:Music");
    phone.song("Music/Own/mine.flac");
    phone.song("Music/Reprise/one.flac");
    phone.scan();
    assert_eq!(
        phone.names(),
        ["mine.flac", "one.flac"],
        "before the desktop's list"
    );

    phone.desktop_list("Music/Reprise", &[("one.flac", 5, 3)]);
    phone.scan();

    assert_eq!(phone.names(), ["one.flac"]);
    let track = phone
        .library
        .list_tracks(WindowRange {
            offset: 0,
            limit: 10,
        })
        .unwrap()
        .rows
        .remove(0);
    assert_eq!((track.rating, track.play_count), (5, 3));
    assert_eq!(
        phone.library.mirror_root_uri().unwrap(),
        Some(format!("{}/document/primary%3AMusic%2FReprise", phone.tree))
    );
}

#[test]
fn mtp_70_a_whole_storage_tree_finds_music_reprise() {
    let phone = Phone::new("primary:");
    phone.song("Podcasts/talk.flac");
    phone.song("Music/Reprise/one.flac");
    phone.desktop_list("Music/Reprise", &[("one.flac", 4, 1)]);

    phone.scan();

    assert_eq!(phone.names(), ["one.flac"]);
}

#[test]
fn mtp_70_a_folder_named_like_the_mirror_is_not_part_of_it() {
    let phone = Phone::new("primary:Music");
    phone.song("Music/Reprise2/decoy.flac");
    phone.song("Music/Reprise/one.flac");
    phone.scan();
    phone.desktop_list("Music/Reprise", &[("one.flac", 0, 0)]);

    phone.scan();

    assert_eq!(phone.names(), ["one.flac"]);
}

#[test]
fn mtp_70_a_tree_without_a_mirror_has_no_followed_mirror() {
    let phone = Phone::new("primary:Music");
    phone.song("Music/Own/mine.flac");

    phone.scan();

    assert_eq!(phone.names(), ["mine.flac"]);
    assert_eq!(phone.library.mirror_root_uri().unwrap(), None);
}

#[test]
fn mtp_72_the_mirrors_playlists_are_listed_on_the_phone() {
    let phone = Phone::new("primary:Music");
    phone.song("Music/Own/mine.flac");
    phone.song("Music/Reprise/one.flac");
    phone.desktop_list("Music/Reprise", &[("one.flac", 0, 0)]);
    phone.write(
        "Music/Reprise/Road Mix.m3u8",
        b"#EXTM3U\n#EXTINF:1,x\none.flac\n",
    );

    phone.scan();

    let playlists = phone.library.list_playlists().unwrap();
    assert_eq!(playlists.len(), 1);
    assert_eq!(playlists[0].name, "Road Mix");
    assert_eq!(
        phone
            .library
            .playlist_tracks(playlists[0].id)
            .unwrap()
            .into_iter()
            .map(|row| file_name(&row.uri))
            .collect::<Vec<_>>(),
        ["one.flac"]
    );
}

#[test]
fn mtp_70_a_provider_that_fails_on_missing_documents_still_follows_the_mirror() {
    let mut phone = Phone::new("primary:Music");
    phone.fails_on_missing = true;
    phone.song("Music/Own/mine.flac");
    phone.song("Music/Reprise/one.flac");
    phone.scan();
    phone.desktop_list("Music/Reprise", &[("one.flac", 5, 3)]);

    phone.scan();

    assert_eq!(phone.names(), ["one.flac"]);
}

#[test]
fn mtp_70_a_provider_that_fails_on_missing_documents_still_scans_a_tree_without_a_mirror() {
    let mut phone = Phone::new("primary:Music");
    phone.fails_on_missing = true;
    phone.song("Music/Own/mine.flac");

    phone.scan();

    assert_eq!(phone.names(), ["mine.flac"]);
}
