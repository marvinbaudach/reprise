//! Unit tests for the ListenBrainz transport and the queue facade.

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
    let client =
        ListenBrainzClient::with_api_root(&serve_once("503 Service Unavailable", String::new()));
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

#[test]
fn an_https_request_fails_instead_of_panicking() {
    let client = ListenBrainzClient::with_api_root(&crate::net::fixtures::hanging_up_https_url());
    assert!(client.validate_token("token").is_err());
}
