//! The stored `date_key` text and how today's key is compared against it,
//! pinned as the chrono-based code behaves so the move to jiff for #1385 can
//! prove it changed none.
//!
//! The format is inline at four call sites, so each is pinned by what its
//! comparison decides. The rows sit around a date whose month and day are
//! single digits: an unpadded key (`2026-3-5`) sorts above every `2026-03-..`
//! row and would flip each outcome.

use chrono::NaiveDate;
use rusqlite::params;

use super::{delete_past_events, reconcile_artist, refresh, LedgerArtist, ResolvedIdentity};
use crate::concerts::{
    query_events, ArtistRef, ConcertError, ConcertFilter, EventProvider, ProviderError,
    ProviderEvent, ProviderKind, Resolution, TicketAvailability,
};

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn event_on(date_key: &str) -> ProviderEvent {
    ProviderEvent {
        provider: ProviderKind::Ticketmaster,
        availability: TicketAvailability::Unknown,
        starts_at: format!("{date_key}T19:00:00"),
        date_key: date_key.into(),
        venue: format!("Hall {date_key}"),
        city: "Munich".into(),
        region: None,
        country: Some("DE".into()),
        latitude: None,
        longitude: None,
        ticket_url: None,
        ticket_source: None,
        event_url: None,
    }
}

fn artist() -> LedgerArtist<'static> {
    LedgerArtist {
        key: "artist",
        name: "Artist",
        mbid: None,
        is_similar: false,
        similar_to: None,
    }
}

fn identity() -> ResolvedIdentity<'static> {
    ResolvedIdentity {
        provider: ProviderKind::Ticketmaster,
        provider_id: "provider-id",
        mbid_verified: false,
    }
}

fn stored_keys(db: &crate::db::Db) -> Vec<String> {
    let mut statement = db
        .conn()
        .prepare("SELECT date_key FROM concert_events ORDER BY date_key")
        .unwrap();
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

/// Three rows around 2026-03-05, stored on an earlier "today" so none is
/// filtered out on the way in.
fn seeded_around_march_fifth() -> crate::db::Db {
    let db = crate::db::Db::open_in_memory().unwrap();
    let events = ["2026-03-04", "2026-03-05", "2026-03-10"].map(event_on);
    reconcile_artist(
        db.conn(),
        &artist(),
        &identity(),
        &events,
        day(2026, 2, 1),
        1_000,
    )
    .unwrap();
    db
}

struct ListedEvents(Vec<ProviderEvent>);

impl EventProvider for ListedEvents {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Ticketmaster
    }

    fn resolve(&self, _artist: &ArtistRef<'_>) -> Result<Resolution, ProviderError> {
        Ok(Resolution::Resolved {
            provider_id: "provider-id".into(),
            mbid_verified: false,
        })
    }

    fn events(&self, _provider_id: &str) -> Result<Vec<ProviderEvent>, ProviderError> {
        Ok(self.0.clone())
    }
}

/// Pinned for #1385: the refresh drops a fetched event dated before today and
/// keeps today and later (the filter on today's key).
#[test]
fn pinned_1385_a_refresh_drops_fetched_events_dated_before_today() {
    let db = crate::db::Db::open_in_memory().unwrap();
    db.conn()
        .execute(
            "INSERT INTO listen_events (track_id, played_at, ms_played, artist)
             VALUES (1, 1000, 1, 'Artist')",
            params![],
        )
        .unwrap();
    let provider = ListedEvents(
        ["2026-03-04", "2026-03-05", "2026-03-10"]
            .map(event_on)
            .to_vec(),
    );

    let summary: Result<_, ConcertError> =
        refresh(&db, &[Box::new(provider)], day(2026, 3, 5), 1_000, false);

    assert_eq!(summary.unwrap().events_upserted, 2);
    assert_eq!(stored_keys(&db), ["2026-03-05", "2026-03-10"]);
}

/// Pinned for #1385: reconciling an artist removes the stored rows from today
/// on that the fetch no longer lists, and leaves the earlier ones to the
/// sweep of past events.
#[test]
fn pinned_1385_reconcile_prunes_unlisted_rows_from_today_on() {
    let db = seeded_around_march_fifth();
    assert_eq!(stored_keys(&db), ["2026-03-04", "2026-03-05", "2026-03-10"]);

    let remaining = [event_on("2026-03-10")];
    reconcile_artist(
        db.conn(),
        &artist(),
        &identity(),
        &remaining,
        day(2026, 3, 5),
        2_000,
    )
    .unwrap();

    assert_eq!(stored_keys(&db), ["2026-03-04", "2026-03-10"]);
}

/// Pinned for #1385: the sweep deletes the rows dated before today, and
/// today's own row stays.
#[test]
fn pinned_1385_the_sweep_deletes_rows_dated_before_today_only() {
    let db = seeded_around_march_fifth();

    let deleted = delete_past_events(db.conn(), day(2026, 3, 5)).unwrap();

    assert_eq!(deleted, 1);
    assert_eq!(stored_keys(&db), ["2026-03-05", "2026-03-10"]);
}

/// Pinned for #1385: the upcoming list starts at today's key and is ordered
/// by the stored key text.
#[test]
fn pinned_1385_the_upcoming_query_starts_at_todays_key() {
    let db = seeded_around_march_fifth();
    let keys = |today| {
        query_events(&db, &ConcertFilter::default(), None, today)
            .unwrap()
            .into_iter()
            .map(|row| row.date_key)
            .collect::<Vec<_>>()
    };

    assert_eq!(keys(day(2026, 3, 5)), ["2026-03-05", "2026-03-10"]);
    assert_eq!(keys(day(2026, 3, 6)), ["2026-03-10"]);
    assert_eq!(keys(day(2026, 3, 10)), ["2026-03-10"]);
    assert!(keys(day(2026, 3, 11)).is_empty());
    assert_eq!(keys(day(2026, 3, 4)).len(), 3);
}
