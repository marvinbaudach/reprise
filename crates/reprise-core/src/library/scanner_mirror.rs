//! Following the desktop mirror: where a phone scan walks when the granted
//! tree holds the folder the desktop syncs into.
//!
//! A phone-first library often is the whole `Music` folder (or the whole
//! storage), with the desktop's `Music/Reprise` mirror somewhere inside it.
//! Walking all of it indexes every mirrored track twice and never finds the
//! metadata list, which only the mirror root carries. A scan that follows the
//! mirror walks the mirror subtree alone, so every device path and the list
//! are relative to the mirror root, and the tracks outside it leave the
//! library (see [`purge`]).
//!
//! The mirror is found by probing the list file itself at a few places the
//! caller names, never by walking the tree to look for it. A decoy list
//! anywhere else is never looked at.

use std::path::{Path, PathBuf};

use super::{mobile_sync, LeaseMetrics, ScanError, ScanWriter};
use crate::library::source::{LibraryLinkMode, LibraryPathPresence, LibrarySource};

#[path = "scanner_mirror_purge.rs"]
pub(super) mod purge;

#[path = "scanner_mirror_playlists.rs"]
pub(super) mod playlists;

/// The settings key that remembers which directory the last scan followed.
pub(super) const MIRROR_ROOT_KEY: &str = "library_mirror_root";

/// A directory that may be the mirror root, and where its metadata list would
/// be. Both are addressed the way the source addresses documents, which a
/// source may not allow a caller to derive from the directory alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorCandidate {
    pub directory: PathBuf,
    pub metadata_list: PathBuf,
}

/// Where the mirror may be: the tree root's own list, then each subtree
/// candidate in the order of preference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirrorCandidates {
    /// The tree root, which is the mirror when `root_list` sits in it.
    pub root: PathBuf,
    pub root_list: PathBuf,
    pub subtrees: Vec<MirrorCandidate>,
}

/// What probing the candidates concluded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MirrorDetection {
    /// The list sits in the tree root: the tree is the mirror (today's walk).
    TreeRoot,
    /// The mirror is this directory inside the tree.
    Subtree(PathBuf),
    /// No candidate holds a list: an ordinary library.
    NoMirror,
    /// The place the last scan followed cannot be probed, so the scan must not
    /// guess either way.
    Unreadable,
}

/// Decides the mirror root. `previous` is the directory the last scan
/// followed: when it cannot be probed, that is an outage and not an absence.
/// A place that was never a mirror and cannot be probed is skipped, so a
/// provider that answers oddly about a folder that does not exist cannot stop
/// scans (the cost is that such a mirror is not found until the provider
/// answers).
pub fn detect_mirror_root(
    source: &dyn LibrarySource,
    candidates: &MirrorCandidates,
    previous: Option<&Path>,
) -> MirrorDetection {
    let places = std::iter::once((&candidates.root, &candidates.root_list)).chain(
        candidates
            .subtrees
            .iter()
            .map(|candidate| (&candidate.directory, &candidate.metadata_list)),
    );
    for (directory, list) in places {
        match list_presence(source, directory, list) {
            Some(true) if *directory == candidates.root => return MirrorDetection::TreeRoot,
            Some(true) => return MirrorDetection::Subtree(directory.clone()),
            Some(false) => {}
            None if previous == Some(directory.as_path()) => return MirrorDetection::Unreadable,
            None => tracing::warn!(
                directory = %directory.display(),
                "scan: could not tell whether this folder is the desktop mirror; skipping it"
            ),
        }
    }
    MirrorDetection::NoMirror
}

/// `Some(true)` when the list is a present file, `Some(false)` when the source
/// confirms it is not there, `None` when the source cannot say.
///
/// A source that cannot probe a missing document (some providers fail instead
/// of answering "absent") is asked a second way: the listing of the folder
/// that would hold the list either names it or does not.
fn list_presence(source: &dyn LibrarySource, directory: &Path, list: &Path) -> Option<bool> {
    match source.probe(list, LibraryLinkMode::Follow) {
        LibraryPathPresence::Present(metadata) => Some(metadata.is_file),
        LibraryPathPresence::Absent => Some(false),
        LibraryPathPresence::Unknown => source
            .read_directory(directory)
            .map(|entries| entries.iter().any(|entry| entry.path == list)),
    }
}

/// How a scan relates to the desktop mirror.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum MirrorScope {
    /// An ordinary scan of the whole tree: nothing special happens.
    Ignored,
    /// A scan that follows a mirror but found none in the tree.
    Absent,
    /// The tree root is the mirror.
    Whole,
    /// The mirror is a directory inside the tree; only it is walked.
    Within(PathBuf),
}

impl MirrorScope {
    pub(super) fn from_detection(detection: MirrorDetection) -> Option<Self> {
        match detection {
            MirrorDetection::TreeRoot => Some(Self::Whole),
            MirrorDetection::Subtree(directory) => Some(Self::Within(directory)),
            MirrorDetection::NoMirror => Some(Self::Absent),
            MirrorDetection::Unreadable => None,
        }
    }

    /// Where the walk starts.
    pub(super) fn walk_start<'a>(&'a self, root: &'a Path) -> &'a Path {
        match self {
            Self::Within(directory) => directory,
            Self::Ignored | Self::Absent | Self::Whole => root,
        }
    }
}

/// The directory the last scan followed, if one did.
pub(super) fn remembered_mirror(
    conn: &rusqlite::Connection,
) -> Result<Option<PathBuf>, rusqlite::Error> {
    Ok(
        crate::library::settings::get_setting_in(conn, MIRROR_ROOT_KEY)?
            .filter(|value| !value.is_empty())
            .map(PathBuf::from),
    )
}

/// The directory the last scan followed, for the surfaces that must write
/// beside the mirror's files (the listens-back report). `None` when the last
/// scan found no mirror or no scan has run.
pub fn followed_mirror_root(db: &crate::db::Db) -> Result<Option<String>, rusqlite::Error> {
    Ok(remembered_mirror(db.conn())?.map(|path| path.to_string_lossy().into_owned()))
}

/// Records the directory this scan followed, or that it followed none.
pub(super) fn remember_mirror(
    conn: &rusqlite::Connection,
    scope: &MirrorScope,
    root: &Path,
) -> Result<(), rusqlite::Error> {
    let value = match scope {
        MirrorScope::Ignored => return Ok(()),
        MirrorScope::Within(directory) => directory.to_string_lossy().into_owned(),
        MirrorScope::Whole => root.to_string_lossy().into_owned(),
        // Nothing was remembered and nothing is: not worth a setting write.
        MirrorScope::Absent if remembered_mirror(conn)?.is_none() => return Ok(()),
        MirrorScope::Absent => String::new(),
    };
    crate::library::settings::set_setting_in(conn, MIRROR_ROOT_KEY, &value)
}

/// A phone scan: [`scan_folder_with_writer_previous_root_and_progress`] that
/// follows the desktop mirror. `candidates` say where the mirror may be (see
/// [`detect_mirror_root`]). When the tree is or holds one, only the mirror is
/// walked and the tracks outside it leave the library; a source that cannot
/// say reports [`ScanOutcome::RootUnavailable`] and nothing is written.
///
/// [`scan_folder_with_writer_previous_root_and_progress`]:
///     super::scan_folder_with_writer_previous_root_and_progress
/// [`ScanOutcome::RootUnavailable`]: super::ScanOutcome::RootUnavailable
pub fn scan_folder_following_mirror(
    source: &dyn LibrarySource,
    writer: &dyn ScanWriter,
    root: &Path,
    candidates: &MirrorCandidates,
    previous_root: Option<&super::PreviousRoot>,
    mut on_progress: impl FnMut(super::ScanProgress),
) -> Result<super::ScanOutcome, ScanError> {
    on_progress(super::ScanProgress::Discovering);
    let mut progress = super::BatchProgress::new(Some(&mut on_progress));
    super::run_tracked_scan(
        source,
        writer,
        root,
        previous_root,
        Some(candidates),
        &mut progress,
    )
}

/// Decides, before anything is walked, how this scan relates to the mirror.
/// `None` means the source could not say, and the scan must report the root
/// unavailable instead of walking on a guess. A scan that does not follow a
/// mirror (`follow` is `None`) ignores them.
pub(super) fn resolve(
    source: &dyn LibrarySource,
    writer: &dyn ScanWriter,
    follow: Option<&MirrorCandidates>,
    leases: &mut LeaseMetrics,
) -> Result<Option<MirrorScope>, ScanError> {
    let Some(candidates) = follow else {
        return Ok(Some(MirrorScope::Ignored));
    };
    let mut previous = None;
    leases.run(writer, &mut |conn| {
        previous = remembered_mirror(conn)?;
        Ok(())
    })?;
    let detection = detect_mirror_root(source, candidates, previous.as_deref());
    if detection == MirrorDetection::Unreadable {
        tracing::warn!(
            "scan: could not tell where the desktop mirror is; reporting RootUnavailable"
        );
    }
    Ok(MirrorScope::from_detection(detection))
}

/// Everything a mirror asks for between the walk and the tail: removes the
/// tracks outside a followed mirror (D3) and reads the desktop's playlists.
///
/// Deleting is irreversible, so it needs proof that the mirror was read in
/// full: its metadata list was decoded, no part of the walk failed, and the
/// walk saw audio. A scan that fell short removes nothing and says so. The
/// playlists are read, and returned, only for such a walk too: after a failed
/// one a playlist would be cut short or removed for tracks merely unlisted. A
/// clean walk that follows no mirror any more returns an empty set, which
/// removes the desktop-owned playlists.
pub(super) fn after_walk(
    source: &dyn LibrarySource,
    writer: &dyn ScanWriter,
    leases: &mut LeaseMetrics,
    scope: &MirrorScope,
    state: &mut super::WalkState,
    discovery: &mobile_sync::MobileSyncDiscovery,
    metadata_read: bool,
) -> Result<Option<playlists::MirrorPlaylists>, ScanError> {
    let trace = &state.trace;
    let walk_clean = trace.failed.is_empty() && trace.audio_files_seen > 0;
    if let MirrorScope::Within(directory) = scope {
        if metadata_read && walk_clean {
            let mut removed = 0;
            leases.run(writer, &mut |conn| {
                let tx = crate::events::immediate_transaction(conn)?;
                removed = purge::purge_outside(&tx, directory, &trace.observed_paths)?;
                if removed > 0 {
                    crate::events::record(&tx, "library", "", "scan")?;
                    crate::library::startup_tasks::advance_library_signature_in(&tx)?;
                }
                tx.commit()?;
                Ok(())
            })?;
            state.report.vanished = state.report.vanished.saturating_add(removed);
        } else {
            tracing::warn!(
                "scan: the desktop mirror was not read in full; keeping the tracks outside it"
            );
        }
    }
    if !walk_clean {
        return Ok(None);
    }
    Ok(match scope {
        MirrorScope::Whole | MirrorScope::Within(_) => Some(discovery.read_playlists(source)),
        // The mirror is no longer followed: the empty set removes the
        // desktop-owned playlists, which would stay behind as empty ones.
        MirrorScope::Absent => Some(playlists::MirrorPlaylists::default()),
        MirrorScope::Ignored => None,
    })
}

/// What the scan's tail adds for a mirror: the remembered directory and the
/// desktop's playlists. `playlists` is `Some` only for a walk that completed.
pub(super) fn apply_in_tail(
    tx: &rusqlite::Transaction,
    scope: &MirrorScope,
    root: &Path,
    playlists: Option<&playlists::MirrorPlaylists>,
    discovery: &mobile_sync::MobileSyncDiscovery,
) -> Result<(), ScanError> {
    remember_mirror(tx, scope, root)?;
    if let Some(playlists) = playlists {
        playlists::apply(tx, playlists, discovery.track_paths())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "scanner_mirror_detect_tests.rs"]
mod detect_tests;

#[cfg(test)]
#[path = "scanner_mirror_scan_tests.rs"]
mod scan_tests;

#[cfg(test)]
#[path = "scanner_mirror_playlists_tests.rs"]
mod playlist_tests;
