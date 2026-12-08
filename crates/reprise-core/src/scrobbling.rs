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
    quarantine_for, quarantined_count_for, submitted_count_for, ScrobbleProvider,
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
mod tests {
    use super::*;

    fn track() -> TrackMetadata {
        TrackMetadata {
            artist_name: "Massive Attack".to_string(),
            track_name: "Teardrop".to_string(),
            release_name: Some("Mezzanine".to_string()),
            duration_ms: 331_000,
        }
    }

    fn listen() -> Listen {
        Listen {
            id: None,
            listened_at: 1_700_000_000,
            track: track(),
        }
    }

    #[test]
    fn metadata_requires_non_blank_artist_and_track() {
        let mut metadata = track();
        assert!(metadata.validate().is_ok());
        metadata.artist_name = "  ".to_string();
        assert_eq!(metadata.validate(), Err(MetadataError::MissingArtist));
        metadata.artist_name = "Artist".to_string();
        metadata.track_name.clear();
        assert_eq!(metadata.validate(), Err(MetadataError::MissingTrack));
    }

    #[test]
    fn playing_now_payload_omits_listened_at() {
        let payload = build_playing_now_payload(&track()).unwrap();
        assert_eq!(payload["listen_type"], "playing_now");
        assert_eq!(payload["payload"].as_array().unwrap().len(), 1);
        assert!(payload["payload"][0].get("listened_at").is_none());
        assert_eq!(
            payload["payload"][0]["track_metadata"]["release_name"],
            "Mezzanine"
        );
    }

    #[test]
    fn single_payload_contains_playback_start_time() {
        let payload = build_listen_payload(&[listen()]).unwrap();
        assert_eq!(payload["listen_type"], "single");
        assert_eq!(payload["payload"][0]["listened_at"], 1_700_000_000);
        assert_eq!(
            payload["payload"][0]["track_metadata"]["track_name"],
            "Teardrop"
        );
    }

    #[test]
    fn multiple_listens_use_import_payload_type() {
        let payload = build_listen_payload(&[listen(), listen()]).unwrap();
        assert_eq!(payload["listen_type"], "import");
        assert_eq!(payload["payload"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn validation_contract_uses_authorization_header_and_returns_user() {
        let client = ListenBrainzClient::with_api_root("http://example.test");
        assert_eq!(
            parse_validation_response(
                r#"{"code":200,"message":"Token valid.","valid":true,"user_name":" marvin "}"#,
            )
            .unwrap(),
            "marvin"
        );
        assert_eq!(
            client.validation_url(),
            "http://example.test/1/validate-token"
        );
        assert_eq!(
            ListenBrainzClient::authorization("super-secret"),
            "Token super-secret"
        );
    }

    #[test]
    fn playing_now_request_targets_submit_endpoint_with_json() {
        let client = ListenBrainzClient::with_api_root("http://example.test/");
        let body = serde_json::to_string(&build_playing_now_payload(&track()).unwrap()).unwrap();
        assert_eq!(
            client.submission_url(),
            "http://example.test/1/submit-listens"
        );
        assert!(body.contains("\"listen_type\":\"playing_now\""));
        assert!(!body.contains("listened_at"));
    }

    #[test]
    fn unauthorized_status_is_classified_without_echoing_token() {
        let error = ListenBrainzClient::classify_status(401);
        assert_eq!(error, TransportError::Unauthorized);
        assert!(!error.to_string().contains("must-not-leak"));
        assert_eq!(
            parse_validation_response(r#"{"valid":false}"#),
            Err(TransportError::Unauthorized)
        );
    }

    #[test]
    fn server_failure_is_retryable_and_bad_payload_is_rejected() {
        assert_eq!(
            ListenBrainzClient::classify_status(503),
            TransportError::Retryable(503)
        );
        assert_eq!(
            ListenBrainzClient::classify_status(400),
            TransportError::rejected(400)
        );
    }

    /// Serves one canned response on a loopback port and returns its API root.
    fn serve_once(status_line: &'static str, body: String) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let root = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0_u8; 4096];
                let _ = stream.read(&mut request);
                let response = format!(
                    "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        root
    }

    #[test]
    fn rejected_status_carries_a_bounded_reason_without_the_token() {
        let long_reason = format!("bad payload secret-token {}", "x".repeat(900));
        let body = serde_json::json!({ "code": 400, "error": long_reason }).to_string();
        let client = ListenBrainzClient::with_api_root(&serve_once("400 Bad Request", body));
        let Err(TransportError::Rejected { status, reason }) =
            client.submit("secret-token", &[listen()])
        else {
            panic!("a 400 must be a rejection");
        };
        assert_eq!(status, 400);
        assert!(reason.starts_with("bad payload"));
        assert!(reason.chars().count() <= MAX_REJECTION_REASON_CHARS);
        assert!(!reason.contains("secret-token"));

        let client = ListenBrainzClient::with_api_root(&serve_once(
            "400 Bad Request",
            "<html>not json</html>".to_string(),
        ));
        assert_eq!(
            client.playing_now("secret-token", &track()),
            Err(TransportError::rejected(400))
        );
    }

    #[test]
    fn an_oversized_error_body_is_cut_and_leaves_no_reason() {
        // The cap cuts the JSON mid-string, so it no longer parses.
        let long_reason = "x".repeat(2 * MAX_ERROR_BODY_BYTES as usize);
        let body = serde_json::json!({ "code": 400, "error": long_reason }).to_string();
        assert!(body.len() as u64 > MAX_ERROR_BODY_BYTES);
        let client = ListenBrainzClient::with_api_root(&serve_once("400 Bad Request", body));
        let Err(TransportError::Rejected { status, reason }) =
            client.submit("secret-token", &[listen()])
        else {
            panic!("a 400 must be a rejection");
        };
        assert_eq!(status, 400);
        assert!(reason.is_empty());
    }

    #[test]
    fn errors_name_their_status_and_class_for_the_log() {
        let metadata = TransportError::InvalidMetadata(MetadataError::MissingArtist);
        let cases = [
            (TransportError::Unauthorized, None, "unauthorized"),
            (TransportError::Retryable(503), Some(503), "retryable"),
            (TransportError::rejected(400), Some(400), "rejected"),
            (TransportError::Network, None, "network"),
            (TransportError::InvalidResponse, None, "invalid_response"),
            (metadata, None, "invalid_metadata"),
        ];
        for (error, status, kind) in cases {
            assert_eq!(error.status(), status, "{error:?}");
            assert_eq!(error.kind(), kind, "{error:?}");
        }
    }

    #[test]
    fn unauthorized_and_retryable_statuses_keep_their_class_over_http() {
        let client = ListenBrainzClient::with_api_root(&serve_once(
            "401 Unauthorized",
            r#"{"code":401,"error":"Invalid authorization token."}"#.to_string(),
        ));
        assert_eq!(
            client.validate_token("secret-token"),
            Err(TransportError::Unauthorized)
        );
        let client = ListenBrainzClient::with_api_root(&serve_once(
            "503 Service Unavailable",
            String::new(),
        ));
        assert_eq!(
            client.submit("secret-token", &[listen()]),
            Err(TransportError::Retryable(503))
        );
    }

    fn migrated_conn() -> crate::db::Db {
        crate::db::Db::open_in_memory().unwrap()
    }

    #[test]
    fn enqueue_rejects_missing_required_metadata() {
        let conn = migrated_conn();
        let mut invalid = listen();
        invalid.track.artist_name.clear();
        assert!(matches!(
            enqueue(&conn, &invalid),
            Err(QueueError::InvalidMetadata(MetadataError::MissingArtist))
        ));
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn pending_returns_fifo_order_with_local_ids() {
        let conn = migrated_conn();
        let mut first = listen();
        first.listened_at = 10;
        first.track.track_name = "First".to_string();
        let mut second = listen();
        second.listened_at = 20;
        second.track.track_name = "Second".to_string();
        let first_id = enqueue(&conn, &first).unwrap();
        let second_id = enqueue(&conn, &second).unwrap();

        let queued = pending(&conn, 100).unwrap();
        assert_eq!(
            queued.iter().map(|listen| listen.id).collect::<Vec<_>>(),
            vec![Some(first_id), Some(second_id)]
        );
        assert_eq!(queued[0].track.track_name, "First");
        assert_eq!(queued[1].track.track_name, "Second");
    }

    #[test]
    fn pending_clamps_batch_to_listenbrainz_maximum() {
        let conn = migrated_conn();
        for timestamp in 0..1_005 {
            let mut item = listen();
            item.listened_at = timestamp;
            enqueue(&conn, &item).unwrap();
        }
        assert_eq!(pending(&conn, usize::MAX).unwrap().len(), 1_000);
        assert!(pending(&conn, 0).unwrap().is_empty());
    }

    #[test]
    fn acknowledge_deletes_only_confirmed_ids() {
        let conn = migrated_conn();
        let first = enqueue(&conn, &listen()).unwrap();
        let second = enqueue(&conn, &listen()).unwrap();
        let third = enqueue(&conn, &listen()).unwrap();

        acknowledge(&conn, &[first, third]).unwrap();

        let queued = pending(&conn, 100).unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].id, Some(second));
    }

    #[test]
    fn queue_survives_database_reopen() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("library.db");
        {
            let conn = crate::db::Db::open_migrated(Some(&path)).unwrap();
            enqueue(&conn, &listen()).unwrap();
        }
        let conn = crate::db::Db::open_migrated(Some(&path)).unwrap();
        assert_eq!(pending(&conn, 100).unwrap(), vec![listen_with_id(1)]);
    }

    #[test]
    fn clear_pending_returns_deleted_count() {
        let conn = migrated_conn();
        enqueue(&conn, &listen()).unwrap();
        enqueue(&conn, &listen()).unwrap();
        assert_eq!(clear_pending(&conn).unwrap(), 2);
        assert_eq!(clear_pending(&conn).unwrap(), 0);
        assert_eq!(pending_count(&conn).unwrap(), 0);
    }

    fn listen_with_id(id: i64) -> Listen {
        let mut item = listen();
        item.id = Some(id);
        item
    }
}
