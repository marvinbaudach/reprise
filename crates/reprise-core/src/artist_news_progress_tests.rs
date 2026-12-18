//! Progress-contract tests for the New Releases refresh pipeline.

use crate::artist_news::{
    refresh_while_allowed_at, refresh_with_progress_at, FetchScope, RefreshHooks, RefreshProgress,
};

#[test]
fn nr_41_a_failed_artist_is_due_again_at_the_next_check() {
    fn seeded_db(outcome: crate::artist_news_ledger::FetchOutcome) -> crate::db::Db {
        let db = crate::db::Db::open_in_memory().unwrap();
        db.conn()
            .execute(
                "INSERT INTO tracks (path, title, artist, artist_mbid, play_count, added_at) \
                 VALUES ('/music/artist.flac', 'Track', 'Due Artist', \
                 '11111111-1111-1111-1111-111111111111', 20, 0)",
                [],
            )
            .unwrap();
        crate::artist_news_ledger::record_attempt(
            db.conn(),
            "due artist",
            Some("11111111-1111-1111-1111-111111111111"),
            996_400,
            outcome,
            0,
        )
        .unwrap();
        db
    }

    fn fetch_calls(db: &crate::db::Db) -> usize {
        let mut calls = 0;
        let mut fetch = |_url: &str| {
            calls += 1;
            Ok(r#"{"release-groups":[]}"#.to_string())
        };
        let mut on_progress = |_| {};
        let mut completion_time = || 1_000_001;
        refresh_with_progress_at(
            db,
            crate::time::ymd(2026, 7, 13),
            1_000_000,
            FetchScope::TopArtists,
            false,
            &mut RefreshHooks {
                fetch: &mut fetch,
                on_progress: &mut on_progress,
                completion_time: &mut completion_time,
            },
        )
        .unwrap();
        calls
    }

    assert!(
        fetch_calls(&seeded_db(crate::artist_news_ledger::FetchOutcome::Failed)) >= 1,
        "a failed artist must be fetched again at the next check"
    );
    assert_eq!(
        fetch_calls(&seeded_db(crate::artist_news_ledger::FetchOutcome::Ok)),
        0,
        "a successful artist inside the cache window must stay fresh"
    );
}

#[test]
fn nr_41_a_partially_failed_check_still_advances_the_checked_timestamp() {
    let db = crate::db::Db::open_in_memory().unwrap();
    for (path, artist, mbid, plays) in [
        (
            "/music/failure.flac",
            "Failure Artist",
            "11111111-1111-1111-1111-111111111111",
            20,
        ),
        (
            "/music/success.flac",
            "Success Artist",
            "22222222-2222-2222-2222-222222222222",
            10,
        ),
    ] {
        db.conn()
            .execute(
                "INSERT INTO tracks (path, title, artist, artist_mbid, play_count, added_at) \
                 VALUES (?1, 'Track', ?2, ?3, ?4, 0)",
                rusqlite::params![path, artist, mbid, plays],
            )
            .unwrap();
    }
    let mut fetch = |url: &str| {
        if url.contains("11111111-1111-1111-1111-111111111111") {
            Err(crate::musicbrainz::FetchError::HttpStatus(503))
        } else {
            Ok(r#"{"release-groups":[]}"#.to_string())
        }
    };
    let mut on_progress = |_| {};
    let mut completion_time = || 1_000_360;

    let report = refresh_with_progress_at(
        &db,
        crate::time::ymd(2026, 7, 13),
        1_000_000,
        FetchScope::TopArtists,
        true,
        &mut RefreshHooks {
            fetch: &mut fetch,
            on_progress: &mut on_progress,
            completion_time: &mut completion_time,
        },
    )
    .unwrap();

    assert_eq!(report.failed, 1);
    assert_eq!(
        crate::artist_news::latest_fetched_at(&db).unwrap(),
        Some(1_000_360),
        "a finished check with at least one success must advance the checked timestamp"
    );
}

#[test]
fn nr_37_refresh_reports_determinate_progress_for_every_queued_artist() {
    let db = crate::db::Db::open_in_memory().unwrap();
    for (path, artist, mbid, plays) in [
        (
            "/music/one.flac",
            "First Artist",
            "11111111-1111-1111-1111-111111111111",
            20,
        ),
        (
            "/music/two.flac",
            "Second Artist",
            "22222222-2222-2222-2222-222222222222",
            10,
        ),
    ] {
        db.conn()
            .execute(
                "INSERT INTO tracks (path, title, artist, artist_mbid, play_count, added_at) \
                 VALUES (?1, 'Track', ?2, ?3, ?4, 0)",
                rusqlite::params![path, artist, mbid, plays],
            )
            .unwrap();
    }
    let mut fetch = |_url: &str| Ok(r#"{"release-groups":[]}"#.to_string());
    let mut progress = Vec::new();
    let mut completion_time = || 1_000_360;

    let report = refresh_with_progress_at(
        &db,
        crate::time::ymd(2026, 7, 13),
        1_000_000,
        FetchScope::TopArtists,
        true,
        &mut RefreshHooks {
            fetch: &mut fetch,
            on_progress: &mut |update| progress.push(update),
            completion_time: &mut completion_time,
        },
    )
    .unwrap();

    assert_eq!(report.artists_queued, 2);
    assert_eq!(report.artists_fetched, 2);
    assert_eq!(
        progress,
        vec![
            RefreshProgress {
                checked: 0,
                total: 2,
            },
            RefreshProgress {
                checked: 1,
                total: 2,
            },
            RefreshProgress {
                checked: 2,
                total: 2,
            },
        ]
    );
    assert_eq!(
        crate::artist_news::latest_fetched_at(&db).unwrap(),
        Some(1_000_360),
        "the displayed age must start when the run finishes, not when it starts"
    );
}

#[test]
fn nr_37_successful_empty_refresh_still_records_its_completion_time() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let mut fetch = |_url: &str| -> Result<String, crate::musicbrainz::FetchError> {
        panic!("an empty refresh must not issue a request")
    };
    let mut progress = Vec::new();
    let mut completion_time = || 1_000_360;

    let report = refresh_with_progress_at(
        &db,
        crate::time::ymd(2026, 7, 13),
        1_000_000,
        FetchScope::TopArtists,
        true,
        &mut RefreshHooks {
            fetch: &mut fetch,
            on_progress: &mut |update| progress.push(update),
            completion_time: &mut completion_time,
        },
    )
    .unwrap();

    assert_eq!(report.artists_queued, 0);
    assert_eq!(
        progress,
        vec![RefreshProgress {
            checked: 0,
            total: 0
        }]
    );
    assert_eq!(
        crate::artist_news::latest_fetched_at(&db).unwrap(),
        Some(1_000_360)
    );
}

#[test]
fn nr_37_failed_refresh_preserves_the_previous_successful_age() {
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::artist_news_ledger::record_attempt(
        db.conn(),
        "previous artist",
        None,
        640,
        crate::artist_news_ledger::FetchOutcome::Ok,
        0,
    )
    .unwrap();
    db.conn()
        .execute(
            "INSERT INTO tracks (path, title, artist, artist_mbid, play_count, added_at) \
             VALUES ('/music/failure.flac', 'Track', 'Failure Artist', \
             '11111111-1111-1111-1111-111111111111', 20, 0)",
            [],
        )
        .unwrap();
    let mut fetch = |_url: &str| Err(crate::musicbrainz::FetchError::Transport);
    let mut progress = Vec::new();
    let mut completion_time = || panic!("a failed run has no completion timestamp");

    let report = refresh_with_progress_at(
        &db,
        crate::time::ymd(2026, 7, 13),
        1_000,
        FetchScope::TopArtists,
        true,
        &mut RefreshHooks {
            fetch: &mut fetch,
            on_progress: &mut |update| progress.push(update),
            completion_time: &mut completion_time,
        },
    )
    .unwrap();

    assert_eq!(report.failed, 1);
    assert_eq!(
        progress.last(),
        Some(&RefreshProgress {
            checked: 1,
            total: 1
        })
    );
    assert_eq!(
        crate::artist_news::latest_fetched_at(&db).unwrap(),
        Some(640),
        "a failed attempt must not make stale cached data look newly updated"
    );
}

#[test]
fn net_1a_a_new_releases_refresh_stops_requesting_once_the_gate_is_shut() {
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::modules::set_enabled(&db, &crate::modules::NEW_RELEASES_MODULE, true).unwrap();
    for index in 0..3 {
        db.conn()
            .execute(
                "INSERT INTO tracks (path, title, artist, artist_mbid, play_count, added_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                rusqlite::params![
                    format!("/music/artist-{index}.flac"),
                    format!("Track {index}"),
                    format!("Artist {index}"),
                    format!("mbid-{index}"),
                    (3 - index) * 10,
                ],
            )
            .unwrap();
    }
    let calls = std::cell::Cell::new(0);
    // The way a Preferences toggle lands mid-run: the first request is the
    // last one the user allowed.
    let mut fetch = |_url: &str| {
        calls.set(calls.get() + 1);
        crate::online_sources::set_enabled(&db, false).unwrap();
        Ok(r#"{"release-groups":[]}"#.to_string())
    };
    let mut progress = Vec::new();
    let mut completion_time = || panic!("a run the gate cut short is not a completed check");

    let report = refresh_while_allowed_at(
        &db,
        crate::time::ymd(2026, 7, 13),
        1_000,
        FetchScope::TopArtists,
        false,
        &mut RefreshHooks {
            fetch: &mut fetch,
            on_progress: &mut |update| progress.push(update),
            completion_time: &mut completion_time,
        },
        &mut || {
            crate::online_sources::network_allowed_or_off(&db, &crate::modules::NEW_RELEASES_MODULE)
        },
    )
    .unwrap();

    assert_eq!(calls.get(), 1, "no request after the gate was shut");
    assert_eq!(report.artists_queued, 3);
    assert_eq!(report.artists_fetched, 1);
    assert_eq!(report.artists_skipped, 2);
    assert!(report.failures.is_empty(), "a shut gate is not a failure");
    assert_eq!(
        progress.last(),
        Some(&RefreshProgress {
            checked: 1,
            total: 3
        })
    );
    assert_eq!(
        crate::library::settings::get_new_releases_last_completed_at(&db).unwrap(),
        None,
        "a check the gate cut short must not look complete"
    );
}
