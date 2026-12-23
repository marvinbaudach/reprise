//! Platform-neutral scrobbling contracts and the ListenBrainz HTTP backend.
//!
//! This module contains no credential storage and never initiates work on its
//! own. A frontend must explicitly enable the integration, retrieve a token
//! from its platform credential store, and call the transport from an
//! off-main worker. Tokens are used only to construct the Authorization header
//! and are deliberately absent from every error value.

use std::time::Duration;
use std::{io::Read, io::Take};

use rusqlite::params;
use serde::Serialize;

mod eligibility;
pub use eligibility::{should_scrobble, should_scrobble_for};
mod queue;
pub use queue::{
    acknowledge_for, clear_pending_for, enqueue_for, pending_count_for, pending_for,
    quarantine_for, quarantined_count_for, release_quarantined_for, submitted_count_for,
    ScrobbleProvider,
};

const LISTENBRAINZ_API_ROOT: &str = "https://api.listenbrainz.org";
const MAX_LISTENS_PER_REQUEST: usize = 1_000;
const HTTP_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RESPONSE_BYTES: u64 = 64 * 1024;
/// How much of an error response body is read to learn why a request was refused.
const MAX_ERROR_BODY_BYTES: u64 = 1024;
const MAX_REJECTION_REASON_CHARS: usize = 200;
const USER_AGENT: &str = concat!("Reprise/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackMetadata {
    pub artist_name: String,
    pub track_name: String,
    pub release_name: Option<String>,
    pub duration_ms: i64,
}

impl TrackMetadata {
    pub fn validate(&self) -> Result<(), MetadataError> {
        if self.artist_name.trim().is_empty() {
            return Err(MetadataError::MissingArtist);
        }
        if self.track_name.trim().is_empty() {
            return Err(MetadataError::MissingTrack);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listen {
    /// Local durable-queue id. Never serialized to ListenBrainz.
    pub id: Option<i64>,
    /// Unix timestamp at which this playback session started.
    pub listened_at: i64,
    pub track: TrackMetadata,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MetadataError {
    #[error("artist is required")]
    MissingArtist,
    #[error("track title is required")]
    MissingTrack,
    #[error("at least one listen is required")]
    EmptyPayload,
    #[error("a submission may contain at most 1000 listens")]
    TooManyListens,
    #[error("listen metadata could not be serialized")]
    Serialization,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransportError {
    #[error("scrobbling service rejected the credential")]
    Unauthorized,
    #[error("scrobbling service request failed temporarily with code {0}")]
    Retryable(u16),
    /// The service refused the request. `reason` is the service's own
    /// explanation, bounded and stripped of the credential; empty when the
    /// service gave none.
    #[error("scrobbling service rejected the request with code {status}: {reason}")]
    Rejected { status: u16, reason: String },
    #[error("scrobbling service is unreachable")]
    Network,
    #[error("scrobbling service returned an invalid response")]
    InvalidResponse,
    #[error("invalid listen metadata: {0}")]
    InvalidMetadata(#[from] MetadataError),
}

impl TransportError {
    /// A rejection without a service-supplied reason.
    pub fn rejected(status: u16) -> Self {
        Self::Rejected {
            status,
            reason: String::new(),
        }
    }

    /// The HTTP status the service answered with, when it answered with one
    /// that is not folded into another class.
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Retryable(status) | Self::Rejected { status, .. } => Some(*status),
            Self::Unauthorized
            | Self::Network
            | Self::InvalidResponse
            | Self::InvalidMetadata(_) => None,
        }
    }

    /// A fixed identifier for the failure class, safe to log: unlike the
    /// `Display` text it never carries a service-supplied reason.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::Retryable(_) => "retryable",
            Self::Rejected { .. } => "rejected",
            Self::Network => "network",
            Self::InvalidResponse => "invalid_response",
            Self::InvalidMetadata(_) => "invalid_metadata",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("invalid listen metadata: {0}")]
    InvalidMetadata(#[from] MetadataError),
    #[error("database returned an invalid pending-listen count")]
    InvalidCount,
}

pub trait ScrobblerTransport: Send + 'static {
    fn validate_token(&self, token: &str) -> Result<String, TransportError>;
    fn playing_now(&self, token: &str, track: &TrackMetadata) -> Result<(), TransportError>;
    fn submit(&self, token: &str, listens: &[Listen]) -> Result<(), TransportError>;
}

/// Adds one completed playback session to the durable FIFO. The caller may
/// safely request a worker flush only after this transaction has returned.
pub fn enqueue(db: &crate::db::Db, listen: &Listen) -> Result<i64, QueueError> {
    let conn = db.conn();
    listen.track.validate()?;
    let release_name = listen
        .track
        .release_name
        .as_deref()
        .map(str::trim)
        .filter(|release| !release.is_empty());
    conn.execute(
        "INSERT INTO listenbrainz_queue \
         (listened_at, artist_name, track_name, release_name, duration_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            listen.listened_at,
            listen.track.artist_name.trim(),
            listen.track.track_name.trim(),
            release_name,
            listen.track.duration_ms.max(0),
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Returns at most one ListenBrainz API batch in stable FIFO order.
pub fn pending(db: &crate::db::Db, limit: usize) -> Result<Vec<Listen>, QueueError> {
    let conn = db.conn();
    let limit = limit.min(MAX_LISTENS_PER_REQUEST);
    if limit == 0 {
        return Ok(Vec::new());
    }
    let mut statement = conn.prepare(
        "SELECT id, listened_at, artist_name, track_name, release_name, duration_ms \
         FROM listenbrainz_queue WHERE quarantined_at IS NULL ORDER BY id ASC LIMIT ?1",
    )?;
    let rows = statement.query_map(params![limit as i64], |row| {
        Ok(Listen {
            id: Some(row.get(0)?),
            listened_at: row.get(1)?,
            track: TrackMetadata {
                artist_name: row.get(2)?,
                track_name: row.get(3)?,
                release_name: row.get(4)?,
                duration_ms: row.get(5)?,
            },
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(QueueError::from)
}

/// Atomically removes only rows included in a confirmed API submission.
pub fn acknowledge(db: &crate::db::Db, ids: &[i64]) -> Result<(), QueueError> {
    let conn = db.conn();
    if ids.is_empty() {
        return Ok(());
    }
    let transaction = conn.unchecked_transaction()?;
    for id in ids {
        transaction.execute("DELETE FROM listenbrainz_queue WHERE id = ?1", params![id])?;
    }
    transaction.commit()?;
    Ok(())
}

pub fn clear_pending(db: &crate::db::Db) -> Result<usize, QueueError> {
    let conn = db.conn();
    conn.execute("DELETE FROM listenbrainz_queue", [])
        .map_err(QueueError::from)
}

pub fn pending_count(db: &crate::db::Db) -> Result<usize, QueueError> {
    let conn = db.conn();
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM listenbrainz_queue WHERE quarantined_at IS NULL",
        [],
        |row| row.get(0),
    )?;
    usize::try_from(count).map_err(|_| QueueError::InvalidCount)
}

#[derive(Serialize)]
struct Submission<'a> {
    listen_type: &'static str,
    payload: Vec<ListenPayload<'a>>,
}

#[derive(Serialize)]
struct ListenPayload<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    listened_at: Option<i64>,
    track_metadata: ApiTrackMetadata<'a>,
}

#[derive(Serialize)]
struct ApiTrackMetadata<'a> {
    artist_name: &'a str,
    track_name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    release_name: Option<&'a str>,
    additional_info: AdditionalInfo,
}

#[derive(Serialize)]
struct AdditionalInfo {
    duration_ms: i64,
    media_player: &'static str,
    submission_client: &'static str,
    submission_client_version: &'static str,
}

fn api_track(track: &TrackMetadata) -> ApiTrackMetadata<'_> {
    ApiTrackMetadata {
        artist_name: track.artist_name.trim(),
        track_name: track.track_name.trim(),
        release_name: track
            .release_name
            .as_deref()
            .map(str::trim)
            .filter(|release| !release.is_empty()),
        additional_info: AdditionalInfo {
            duration_ms: track.duration_ms.max(0),
            media_player: "Reprise",
            submission_client: "Reprise",
            submission_client_version: env!("CARGO_PKG_VERSION"),
        },
    }
}

fn build_playing_now_payload(track: &TrackMetadata) -> Result<serde_json::Value, MetadataError> {
    track.validate()?;
    serde_json::to_value(Submission {
        listen_type: "playing_now",
        payload: vec![ListenPayload {
            listened_at: None,
            track_metadata: api_track(track),
        }],
    })
    .map_err(|_| MetadataError::Serialization)
}

fn build_listen_payload(listens: &[Listen]) -> Result<serde_json::Value, MetadataError> {
    if listens.is_empty() {
        return Err(MetadataError::EmptyPayload);
    }
    if listens.len() > MAX_LISTENS_PER_REQUEST {
        return Err(MetadataError::TooManyListens);
    }
    for listen in listens {
        listen.track.validate()?;
    }
    let payload = listens
        .iter()
        .map(|listen| ListenPayload {
            listened_at: Some(listen.listened_at),
            track_metadata: api_track(&listen.track),
        })
        .collect();
    let listen_type = if listens.len() == 1 {
        "single"
    } else {
        "import"
    };
    serde_json::to_value(Submission {
        listen_type,
        payload,
    })
    .map_err(|_| MetadataError::Serialization)
}

pub struct ListenBrainzClient {
    base_url: String,
    agent: ureq::Agent,
}

impl Default for ListenBrainzClient {
    fn default() -> Self {
        Self::new()
    }
}

impl ListenBrainzClient {
    pub fn new() -> Self {
        Self::with_api_root(LISTENBRAINZ_API_ROOT)
    }

    /// Builds a client for an explicitly supplied API root. Production code
    /// should use [`Self::new`]; this seam exists for isolated local smoke
    /// servers and downstream test transports.
    #[doc(hidden)]
    pub fn with_api_root(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            agent: ureq::Agent::config_builder()
                .tls_config(crate::net::client::tls_config())
                .timeout_global(Some(HTTP_TIMEOUT))
                .user_agent(USER_AGENT)
                // A refusal carries its reason in the body; read it ourselves.
                .http_status_as_error(false)
                .build()
                .new_agent(),
        }
    }

    fn authorization(token: &str) -> String {
        format!("Token {token}")
    }

    fn validation_url(&self) -> String {
        format!("{}/1/validate-token", self.base_url)
    }

    fn submission_url(&self) -> String {
        format!("{}/1/submit-listens", self.base_url)
    }

    fn classify_status(status: u16) -> TransportError {
        match status {
            401 => TransportError::Unauthorized,
            408 | 429 | 500..=599 => TransportError::Retryable(status),
            _ => TransportError::rejected(status),
        }
    }

    fn classify(error: &ureq::Error) -> TransportError {
        match error {
            ureq::Error::StatusCode(status) => Self::classify_status(*status),
            _ => TransportError::Network,
        }
    }

    /// Turns a non-2xx response into a classified error. Only a refusal reads
    /// the body: its `error` text is what tells us which payload was refused.
    fn check_status(
        response: ureq::http::Response<ureq::Body>,
        token: &str,
    ) -> Result<ureq::http::Response<ureq::Body>, TransportError> {
        let status = response.status().as_u16();
        if response.status().is_success() {
            return Ok(response);
        }
        match Self::classify_status(status) {
            TransportError::Rejected { .. } => {
                let mut bytes = Vec::new();
                let mut reader: Take<_> = response
                    .into_body()
                    .into_reader()
                    .take(MAX_ERROR_BODY_BYTES);
                // A body that cannot be read only costs the reason.
                let _ = reader.read_to_end(&mut bytes);
                Err(TransportError::Rejected {
                    status,
                    reason: rejection_reason(&String::from_utf8_lossy(&bytes), token),
                })
            }
            other => Err(other),
        }
    }

    fn post(&self, token: &str, body: &serde_json::Value) -> Result<(), TransportError> {
        let body = serde_json::to_string(body).map_err(|_| TransportError::InvalidResponse)?;
        let response = self
            .agent
            .post(&self.submission_url())
            .header("Authorization", &Self::authorization(token))
            .header("Content-Type", "application/json")
            .send(&body)
            .map_err(|error| Self::classify(&error))?;
        Self::check_status(response, token)?;
        Ok(())
    }
}

/// The `error` text of a ListenBrainz error body, cut to a short single line
/// with the credential removed. Empty when the body is not that JSON.
fn rejection_reason(body: &str, token: &str) -> String {
    #[derive(serde::Deserialize)]
    struct ErrorBody {
        error: Option<String>,
    }

    let Ok(ErrorBody { error: Some(error) }) = serde_json::from_str(body) else {
        return String::new();
    };
    let error = if token.is_empty() {
        error
    } else {
        error.replace(token, "[token]")
    };
    error
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_REJECTION_REASON_CHARS)
        .collect::<String>()
        .trim()
        .to_string()
}

impl ScrobblerTransport for ListenBrainzClient {
    fn validate_token(&self, token: &str) -> Result<String, TransportError> {
        let response = self
            .agent
            .get(&self.validation_url())
            .header("Authorization", &Self::authorization(token))
            .call()
            .map_err(|error| Self::classify(&error))?;
        let response = Self::check_status(response, token)?;
        let mut body = String::new();
        let reader = response.into_body().into_reader();
        let mut reader: Take<_> = reader.take(MAX_RESPONSE_BYTES + 1);
        reader
            .read_to_string(&mut body)
            .map_err(|_| TransportError::InvalidResponse)?;
        if body.len() as u64 > MAX_RESPONSE_BYTES {
            return Err(TransportError::InvalidResponse);
        }
        parse_validation_response(&body)
    }

    fn playing_now(&self, token: &str, track: &TrackMetadata) -> Result<(), TransportError> {
        let body = build_playing_now_payload(track)?;
        self.post(token, &body)
    }

    fn submit(&self, token: &str, listens: &[Listen]) -> Result<(), TransportError> {
        let body = build_listen_payload(listens)?;
        self.post(token, &body)
    }
}

fn parse_validation_response(body: &str) -> Result<String, TransportError> {
    #[derive(serde::Deserialize)]
    struct ValidationResponse {
        valid: bool,
        user_name: Option<String>,
    }

    let response: ValidationResponse =
        serde_json::from_str(body).map_err(|_| TransportError::InvalidResponse)?;
    if !response.valid {
        return Err(TransportError::Unauthorized);
    }
    response
        .user_name
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .ok_or(TransportError::InvalidResponse)
}

#[cfg(test)]
mod tests;
