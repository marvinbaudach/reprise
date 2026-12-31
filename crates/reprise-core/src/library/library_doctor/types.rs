use std::path::PathBuf;

use crate::queries::BrowseFilter;
use crate::view_source::ViewSource;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorViewSnapshot {
    pub source: ViewSource,
    pub sort_field: String,
    pub sort_dir: String,
    pub filter: String,
    pub browse: BrowseFilter,
    pub queue_ids: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoctorScopeRequest {
    WholeLibrary,
    CurrentView(Box<DoctorViewSnapshot>),
    Selection { track_ids: Vec<i64> },
}

impl DoctorScopeRequest {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::WholeLibrary => "whole_library",
            Self::CurrentView(_) => "current_view",
            Self::Selection { .. } => "selection",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorTrackRef {
    pub track_id: i64,
    pub path: PathBuf,
    pub file_mtime: i64,
    pub file_size: i64,
    pub device: Option<i64>,
    pub inode: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorTrackSnapshot {
    pub reference: DoctorTrackRef,
    pub tags: Option<crate::library::tag_edit::EditableTags>,
    pub stale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoctorScanOptions {
    pub remote_enabled: bool,
}

impl DoctorScanOptions {
    pub const fn local_only() -> Self {
        Self {
            remote_enabled: false,
        }
    }

    /// `NET-1a`: the MusicBrainz/AcoustID pass is a network request, so the
    /// global online-sources gate decides it whatever the stored preference or
    /// the caller asked for. A shut gate — or one that cannot be read — turns
    /// the remote pass off in the options themselves, so the persisted scan
    /// records what actually ran and a later scan never reuses it as a remote
    /// one.
    pub(super) fn gated_by_online_sources(self, db: &crate::db::Db) -> Self {
        if !self.remote_enabled {
            return self;
        }
        Self {
            remote_enabled: online_gate_open(db),
        }
    }
}

/// The gate as the scan reads it, at its start and again between albums: a
/// shut gate — or one that cannot be read — means no network.
pub(super) fn online_gate_open(db: &crate::db::Db) -> bool {
    crate::online_sources::is_enabled(db).unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read the online-sources gate; scanning local-only");
        false
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrozenScope {
    Tracks(Vec<DoctorTrackRef>),
    FallbackRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctorField {
    Title,
    Artist,
    Album,
    AlbumArtist,
    Year,
    Genre,
    RecordingMbid,
}

impl DoctorField {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::AlbumArtist => "album_artist",
            Self::Year => "year",
            Self::Genre => "genre",
            Self::RecordingMbid => "recording_mbid",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "title" => Some(Self::Title),
            "artist" => Some(Self::Artist),
            "album" => Some(Self::Album),
            "album_artist" => Some(Self::AlbumArtist),
            "year" => Some(Self::Year),
            "genre" => Some(Self::Genre),
            "recording_mbid" => Some(Self::RecordingMbid),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum DoctorValue {
    Empty,
    Text(String),
    Year(u32),
}

impl DoctorValue {
    pub(crate) fn from_text(value: &str) -> Self {
        if value.is_empty() {
            Self::Empty
        } else {
            Self::Text(value.to_owned())
        }
    }

    pub(crate) fn encode(&self) -> Option<String> {
        match self {
            Self::Empty => None,
            Self::Text(value) => Some(value.clone()),
            Self::Year(value) => Some(value.to_string()),
        }
    }

    pub(crate) fn decode(field: DoctorField, value: Option<String>) -> Self {
        match (field, value) {
            (_, None) => Self::Empty,
            (DoctorField::Year, Some(value)) => value
                .parse::<u16>()
                .ok()
                .filter(|year| year.to_string() == value)
                .map_or(Self::Text(value), |year| Self::Year(u32::from(year))),
            (_, Some(value)) => Self::Text(value),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProposalSource {
    Local,
    MusicBrainz,
    AcoustId,
}

impl ProposalSource {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::MusicBrainz => "musicbrainz",
            Self::AcoustId => "acoustid",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "local" => Some(Self::Local),
            "musicbrainz" => Some(Self::MusicBrainz),
            "acoustid" => Some(Self::AcoustId),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemClass {
    CasingWhitespace,
    MissingAlbumArtist,
    GenreVariant,
    MissingWrongYear,
    MissingRecordingMbid,
}

impl ProblemClass {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::CasingWhitespace => "casing_whitespace",
            Self::MissingAlbumArtist => "missing_album_artist",
            Self::GenreVariant => "genre_variant",
            Self::MissingWrongYear => "missing_wrong_year",
            Self::MissingRecordingMbid => "missing_recording_mbid",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value {
            "casing_whitespace" => Some(Self::CasingWhitespace),
            "missing_album_artist" => Some(Self::MissingAlbumArtist),
            "genre_variant" => Some(Self::GenreVariant),
            "missing_wrong_year" => Some(Self::MissingWrongYear),
            "missing_recording_mbid" => Some(Self::MissingRecordingMbid),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorProposal {
    pub track_id: i64,
    pub field: DoctorField,
    pub current: DoctorValue,
    pub proposed: DoctorValue,
    pub source: ProposalSource,
    pub confidence: u8,
    pub preselected: bool,
    /// This scan's Doctor write of this field was undone, so the finding is
    /// open again. Read from the tag-write journal, never persisted.
    pub reverted: bool,
    pub never_preselect: bool,
    pub problem_class: ProblemClass,
    /// The single album release that justified an album-wide remote value.
    pub resolved_release_mbid: Option<String>,
    /// Ordered, source-native evidence. Local rows deliberately keep this empty.
    pub evidence: Vec<super::remote::RemoteEvidence>,
    /// A local result displaced by stronger remote evidence, retained so hiding
    /// remote rows can restore the deterministic local review row.
    pub local_fallback: Option<DoctorLocalFallback>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DoctorLocalFallback {
    Proposal {
        proposed: DoctorValue,
        confidence: u8,
        problem_class: ProblemClass,
        /// Not stored: the journal says whether an Undo took this change back.
        #[serde(skip)]
        reverted: bool,
    },
    Manual {
        group_key: String,
        candidates: Vec<DoctorCandidate>,
        members: Vec<DoctorGroupMember>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorCandidate {
    pub value: DoctorValue,
    pub count: usize,
    pub evidence: Vec<super::remote::RemoteEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorGroupMember {
    pub track_id: i64,
    pub current: DoctorValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorUnresolvedGroup {
    pub field: DoctorField,
    pub group_key: String,
    pub candidates: Vec<DoctorCandidate>,
    pub members: Vec<DoctorGroupMember>,
    pub local_fallback: Option<DoctorLocalFallback>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorScan {
    pub id: i64,
    pub scope_kind: String,
    pub created_at: i64,
    pub options: DoctorScanOptions,
    pub checked_tracks: usize,
    pub skipped_tracks: usize,
    pub track_ids: Vec<i64>,
    pub tracks: Vec<DoctorTrackSnapshot>,
    pub proposals: Vec<DoctorProposal>,
    pub unresolved_groups: Vec<DoctorUnresolvedGroup>,
}

impl DoctorScan {
    pub fn stale_track_ids(&self) -> Vec<i64> {
        self.tracks
            .iter()
            .filter(|track| track.stale)
            .map(|track| track.reference.track_id)
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalScanRequest {
    pub scope: DoctorScopeRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorScanRequest {
    pub scope: DoctorScopeRequest,
    pub options: DoctorScanOptions,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanControl {
    Continue,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoctorScanPhase {
    ReadingTags,
    CheckingRemote,
    /// Part of the network pass, and the one step of it that decodes audio.
    /// A single track can hold the counter for a minute, so it is reported on
    /// its own rather than looking like a stalled remote lookup.
    Fingerprinting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DoctorScanProgress {
    pub phase: DoctorScanPhase,
    pub completed_tracks: usize,
    pub total_tracks: usize,
    pub summary: super::DoctorScanSummary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoctorScanOutcome {
    Completed(DoctorScan),
    Cancelled { previous_scan_id: Option<i64> },
    ScopeFallbackRequired,
}

#[derive(Debug, thiserror::Error)]
pub enum DoctorError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("stored Library Doctor data is invalid: {0}")]
    InvalidStoredData(String),
    #[error(transparent)]
    TagWriteBusy(#[from] crate::library::TagWriteBusy),
    #[error("Library Doctor cleanup stopped after partially completing: {source}")]
    CleanupPartiallyCompleted {
        report: super::DoctorCleanupReport,
        source: Box<DoctorError>,
    },
}
