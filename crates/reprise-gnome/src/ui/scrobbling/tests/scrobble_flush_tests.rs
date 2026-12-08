use super::*;

fn queue_of(listened_at: &[i64]) -> Db {
    let db = crate::test_db::open().unwrap();
    for at in listened_at {
        reprise_core::scrobbling::enqueue(&db, &sample_listen(*at)).unwrap();
    }
    db
}

fn submitted_at(transport: &FakeTransport) -> Vec<i64> {
    transport
        .submitted
        .lock()
        .unwrap()
        .iter()
        .map(|listen| listen.listened_at)
        .collect()
}

#[test]
fn a_refused_listen_in_the_middle_is_quarantined_and_the_others_go_out() {
    let conn = queue_of(&[1, 2, 3, 4, 5]);
    let transport = FakeTransport::healthy().refusing(&[3]);
    let provider = ScrobbleProvider::ListenBrainz;

    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &[]).unwrap(),
        0
    );

    let mut sent = submitted_at(&transport);
    sent.sort_unstable();
    assert_eq!(sent, vec![1, 2, 4, 5]);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 0);

    // The next flush does not offer the quarantined listen again.
    let requests_before = transport.submit_batches.lock().unwrap().len();
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();
    assert_eq!(
        transport.submit_batches.lock().unwrap().len(),
        requests_before
    );
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
}

#[test]
fn a_listen_that_arrives_after_a_quarantine_is_submitted() {
    let conn = queue_of(&[1, 2]);
    let transport = FakeTransport::healthy().refusing(&[1]);
    let provider = ScrobbleProvider::ListenBrainz;
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();

    reprise_core::scrobbling::enqueue(&conn, &sample_listen(3)).unwrap();
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();

    assert_eq!(submitted_at(&transport), vec![2, 3]);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
}

#[test]
fn a_lone_refused_listen_is_kept_and_the_refusal_is_returned() {
    let conn = queue_of(&[1]);
    let transport = FakeTransport::healthy().refusing(&[1]);
    let provider = ScrobbleProvider::ListenBrainz;

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &[]),
        Err(FlushError::Transport(TransportError::Rejected { .. }))
    ));

    assert_eq!(transport.submit_batches.lock().unwrap().len(), 1);
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 1);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        0
    );
}

#[test]
fn a_refused_listen_is_quarantined_once_a_good_one_arrives_behind_it() {
    let conn = queue_of(&[1]);
    let transport = FakeTransport::healthy().refusing(&[1]);
    let provider = ScrobbleProvider::ListenBrainz;
    assert!(flush_pending(&conn, provider, &transport, "token", &[]).is_err());

    reprise_core::scrobbling::enqueue(&conn, &sample_listen(2)).unwrap();
    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &[]).unwrap(),
        0
    );

    assert_eq!(submitted_at(&transport), vec![2]);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
}

#[test]
fn a_batch_the_service_refuses_whole_quarantines_nothing() {
    let all = (1..=200).collect::<Vec<_>>();
    let conn = queue_of(&all);
    let transport = FakeTransport::healthy().refusing(&all);
    let provider = ScrobbleProvider::ListenBrainz;

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &[]),
        Err(FlushError::Transport(TransportError::Rejected { .. }))
    ));

    // The whole batch, then its two halves; both refused ends the search.
    assert_eq!(transport.submit_batches.lock().unwrap().len(), 3);
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 200);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        0
    );
}

#[test]
fn the_isolation_of_one_refused_listen_stays_logarithmic() {
    let conn = queue_of(&(1..=64).collect::<Vec<_>>());
    let transport = FakeTransport::healthy().refusing(&[37]);
    flush_pending(&conn, ScrobbleProvider::ListenBrainz, &transport, "token", &[]).unwrap();

    // The whole batch, then two halves per level over six levels.
    assert!(transport.submit_batches.lock().unwrap().len() <= 1 + 2 * 6);
    assert_eq!(submitted_at(&transport).len(), 63);
}

#[test]
fn a_throttle_mid_isolation_stops_it_and_keeps_every_unsent_row() {
    let conn = queue_of(&[1, 2, 3, 4]);
    let transport = FakeTransport::healthy()
        .refusing(&[3])
        .first_submit(Err(TransportError::rejected(400)))
        .first_submit(Ok(()))
        .first_submit(Err(TransportError::Retryable(429)));
    let provider = ScrobbleProvider::ListenBrainz;

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &[]),
        Err(FlushError::Transport(TransportError::Retryable(429)))
    ));

    // The accepted half is gone, the throttled half is untouched, and
    // nothing was quarantined on the strength of a 429.
    assert_eq!(submitted_at(&transport), vec![1, 2]);
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 2);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        0
    );
}

#[test]
fn an_exhausted_isolation_budget_ends_the_drain_but_keeps_its_progress() {
    let all = (1..=200).collect::<Vec<_>>();
    // The first half goes through, so refusals in the second are the
    // listens' own; there are too many of them to isolate in one drain.
    let refused = all
        .iter()
        .copied()
        .filter(|at| *at > 100 && at % 2 == 0)
        .collect::<Vec<_>>();
    let conn = queue_of(&all);
    let transport = FakeTransport::healthy().refusing(&refused);
    let provider = ScrobbleProvider::ListenBrainz;

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &[]),
        Err(FlushError::Transport(TransportError::Rejected { .. }))
    ));

    assert_eq!(
        transport.submit_batches.lock().unwrap().len(),
        1 + MAX_ISOLATION_REQUESTS
    );
    // Accepted listens prove the refused ones are at fault: they are set
    // aside, and what the budget did not reach stays queued.
    assert!(scrobbling::quarantined_count_for(&conn, provider).unwrap() > 0);
    assert!(scrobbling::pending_count_for(&conn, provider).unwrap() > 0);
    assert!(submitted_at(&transport)
        .iter()
        .all(|at| *at <= 100 || at % 2 == 1));
}

#[test]
fn a_queued_listen_with_invalid_metadata_is_quarantined_without_a_request() {
    let conn = queue_of(&[1, 2]);
    crate::test_db::connection(&conn)
        .execute(
            "UPDATE listenbrainz_queue SET artist_name = ' ' WHERE id = 1",
            [],
        )
        .unwrap();
    let transport = FakeTransport::healthy();
    let provider = ScrobbleProvider::ListenBrainz;

    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &[]).unwrap(),
        0
    );

    assert_eq!(submitted_at(&transport), vec![2]);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
}

#[test]
fn a_lone_listen_the_transport_calls_invalid_is_kept() {
    let conn = queue_of(&[1]);
    let transport = FakeTransport::healthy().first_submit(Err(
        TransportError::InvalidMetadata(scrobbling::MetadataError::Serialization),
    ));
    let provider = ScrobbleProvider::ListenBrainz;

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &[]),
        Err(FlushError::Transport(TransportError::InvalidMetadata(_)))
    ));

    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 1);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        0
    );
}

#[test]
fn a_listen_the_transport_calls_invalid_is_quarantined_beside_an_accepted_one() {
    let conn = queue_of(&[1, 2]);
    let transport = FakeTransport::healthy()
        .first_submit(Err(TransportError::rejected(400)))
        .first_submit(Err(TransportError::InvalidMetadata(
            scrobbling::MetadataError::Serialization,
        )));
    let provider = ScrobbleProvider::ListenBrainz;

    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &[]).unwrap(),
        0
    );

    assert_eq!(submitted_at(&transport), vec![2]);
    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
}

fn release_all(conn: &Db) -> Vec<i64> {
    scrobbling::release_quarantined_for(conn, ScrobbleProvider::ListenBrainz).unwrap()
}

#[test]
fn a_released_listen_the_service_still_refuses_is_set_aside_again() {
    let conn = queue_of(&[1, 2]);
    let transport = FakeTransport::healthy().refusing(&[1]);
    let provider = ScrobbleProvider::ListenBrainz;
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();
    let released = release_all(&conn);
    assert_eq!(released.len(), 1);

    // Nothing else is queued, so nothing is accepted beside it; the user's
    // retry is the evidence this time.
    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &released).unwrap(),
        0
    );

    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        1
    );
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 0);
}

#[test]
fn a_batch_of_only_released_listens_is_set_aside_again_whole() {
    let conn = queue_of(&[1, 2, 3, 4]);
    let transport = FakeTransport::healthy().refusing(&[1, 2]);
    let provider = ScrobbleProvider::ListenBrainz;
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();
    let released = release_all(&conn);
    assert_eq!(released.len(), 2);

    assert_eq!(
        flush_pending(&conn, provider, &transport, "token", &released).unwrap(),
        0
    );

    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        2
    );
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 0);
}

#[test]
fn a_fresh_listen_refused_beside_released_ones_is_still_an_error() {
    let conn = queue_of(&[1, 2]);
    let transport = FakeTransport::healthy().refusing(&[1, 3]);
    let provider = ScrobbleProvider::ListenBrainz;
    flush_pending(&conn, provider, &transport, "token", &[]).unwrap();
    reprise_core::scrobbling::enqueue(&conn, &sample_listen(3)).unwrap();
    let released = release_all(&conn);

    assert!(matches!(
        flush_pending(&conn, provider, &transport, "token", &released),
        Err(FlushError::Transport(TransportError::Rejected { .. }))
    ));

    assert_eq!(
        scrobbling::quarantined_count_for(&conn, provider).unwrap(),
        0
    );
    assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 2);
}
