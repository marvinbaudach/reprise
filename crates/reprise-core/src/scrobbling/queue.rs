//! Provider-specific durable scrobble queues.

use rusqlite::params;

use super::{Listen, QueueError};

const LISTENBRAINZ_BATCH_LIMIT: usize = 1_000;

/// Retired with Last.fm support (2026-12). The table and the counter key stay
/// in every installed database, because rows a Last.fm outbox still held cannot
/// be rebuilt from `listen_events`; nothing reads or writes them any more.
/// Only the guard test below reads them; production code must not.
#[cfg(test)]
const RETIRED_LASTFM_QUEUE_TABLE: &str = "lastfm_queue";
#[cfg(test)]
const RETIRED_LASTFM_SUBMITTED_KEY: &str = "scrobble.submitted.lastfm";

/// The scrobbling services Reprise can queue for. Kept as an enum so the
/// queue functions name their destination explicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrobbleProvider {
    ListenBrainz,
}

impl ScrobbleProvider {
    fn table(self) -> &'static str {
        match self {
            Self::ListenBrainz => "listenbrainz_queue",
        }
    }

    fn batch_limit(self) -> usize {
        match self {
            Self::ListenBrainz => LISTENBRAINZ_BATCH_LIMIT,
        }
    }

    fn submitted_key(self) -> &'static str {
        match self {
            Self::ListenBrainz => "scrobble.submitted.listenbrainz",
        }
    }
}

pub fn enqueue_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
    listen: &Listen,
) -> Result<i64, QueueError> {
    let conn = db.conn();
    listen.track.validate()?;
    let release_name = listen
        .track
        .release_name
        .as_deref()
        .map(str::trim)
        .filter(|release| !release.is_empty());
    let sql = format!(
        "INSERT INTO {} \
         (listened_at, artist_name, track_name, release_name, duration_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        provider.table()
    );
    conn.execute(
        &sql,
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

pub fn pending_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
    limit: usize,
) -> Result<Vec<Listen>, QueueError> {
    let conn = db.conn();
    let limit = limit.min(provider.batch_limit());
    if limit == 0 {
        return Ok(Vec::new());
    }
    let sql = format!(
        "SELECT id, listened_at, artist_name, track_name, release_name, duration_ms \
         FROM {} WHERE quarantined_at IS NULL ORDER BY id ASC LIMIT ?1",
        provider.table()
    );
    let mut statement = conn.prepare(&sql)?;
    let rows = statement.query_map(params![limit as i64], |row| {
        Ok(Listen {
            id: Some(row.get(0)?),
            listened_at: row.get(1)?,
            track: super::TrackMetadata {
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

/// Sets a listen the service refused aside. The row stays in the table, so
/// nothing is lost, but [`pending_for`] no longer returns it and
/// [`pending_count_for`] no longer counts it. Quarantining twice keeps the
/// first time.
pub fn quarantine_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
    id: i64,
) -> Result<(), QueueError> {
    let sql = format!(
        "UPDATE {} SET quarantined_at = CAST(strftime('%s', 'now') AS INTEGER) \
         WHERE id = ?1 AND quarantined_at IS NULL",
        provider.table()
    );
    db.conn().execute(&sql, params![id])?;
    Ok(())
}

/// Returns how many listens are set aside because the service refused them.
pub fn quarantined_count_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
) -> Result<usize, QueueError> {
    let sql = format!(
        "SELECT COUNT(*) FROM {} WHERE quarantined_at IS NOT NULL",
        provider.table()
    );
    let count: i64 = db.conn().query_row(&sql, [], |row| row.get(0))?;
    usize::try_from(count).map_err(|_| QueueError::InvalidCount)
}

/// Puts every listen that was set aside back into the queue for one more
/// attempt, and returns their ids, oldest first. The order is unchanged, so the
/// next drain submits them oldest first; whether the service refuses any of
/// them again is for that drain to decide, which is why the caller needs the
/// ids.
pub fn release_quarantined_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
) -> Result<Vec<i64>, QueueError> {
    let table = provider.table();
    let transaction = db.conn().unchecked_transaction()?;
    let ids = {
        let sql = format!("SELECT id FROM {table} WHERE quarantined_at IS NOT NULL ORDER BY id");
        let mut statement = transaction.prepare(&sql)?;
        let rows = statement.query_map([], |row| row.get::<_, i64>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    let sql = format!("UPDATE {table} SET quarantined_at = NULL WHERE quarantined_at IS NOT NULL");
    transaction.execute(&sql, [])?;
    transaction.commit()?;
    Ok(ids)
}

pub fn acknowledge_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
    ids: &[i64],
) -> Result<(), QueueError> {
    let conn = db.conn();
    if ids.is_empty() {
        return Ok(());
    }
    let sql = format!("DELETE FROM {} WHERE id = ?1", provider.table());
    let transaction = conn.unchecked_transaction()?;
    for id in ids {
        transaction.execute(&sql, params![id])?;
    }
    // Increment the cumulative submitted counter inside the same transaction
    // so a crash between DELETE and increment cannot produce a miscount.
    let key = provider.submitted_key();
    let current: i64 = transaction
        .query_row(
            "SELECT COALESCE((SELECT CAST(value AS INTEGER) FROM settings WHERE key = ?1), 0)",
            params![key],
            |row| row.get(0),
        )
        .unwrap_or(0);
    let new_total = current.saturating_add(ids.len() as i64);
    transaction.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, new_total.to_string()],
    )?;
    transaction.commit()?;
    Ok(())
}

/// Returns the cumulative number of listens submitted to the provider.
/// Starts at 0 for fresh installs and survives disconnects.
pub fn submitted_count_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
) -> Result<usize, QueueError> {
    let conn = db.conn();
    let key = provider.submitted_key();
    let count: i64 = conn
        .query_row(
            "SELECT COALESCE((SELECT CAST(value AS INTEGER) FROM settings WHERE key = ?1), 0)",
            params![key],
            |row| row.get(0),
        )
        .map_err(QueueError::from)?;
    usize::try_from(count).map_err(|_| QueueError::InvalidCount)
}

pub fn clear_pending_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
) -> Result<usize, QueueError> {
    let conn = db.conn();
    let sql = format!("DELETE FROM {}", provider.table());
    conn.execute(&sql, []).map_err(QueueError::from)
}

pub fn pending_count_for(
    db: &crate::db::Db,
    provider: ScrobbleProvider,
) -> Result<usize, QueueError> {
    let conn = db.conn();
    let sql = format!(
        "SELECT COUNT(*) FROM {} WHERE quarantined_at IS NULL",
        provider.table()
    );
    let count: i64 = conn.query_row(&sql, [], |row| row.get(0))?;
    usize::try_from(count).map_err(|_| QueueError::InvalidCount)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scrobbling::{Listen, TrackMetadata};

    fn conn() -> crate::db::Db {
        crate::db::Db::open_in_memory().unwrap()
    }

    fn listen(timestamp: i64) -> Listen {
        Listen {
            id: None,
            listened_at: timestamp,
            track: TrackMetadata {
                artist_name: "Portishead".to_string(),
                track_name: format!("Roads {timestamp}"),
                release_name: Some("Dummy".to_string()),
                duration_ms: 307_000,
            },
        }
    }

    #[test]
    fn the_retired_lastfm_outbox_stays_in_the_schema_untouched() {
        let conn = conn();
        let inner = conn.conn();
        let table_exists: bool = inner
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
                params![RETIRED_LASTFM_QUEUE_TABLE],
                |row| row.get(0),
            )
            .unwrap();
        assert!(table_exists, "dropping it would lose undeliverable rows");

        // Queueing, draining and clearing never touch it or its counter.
        let id = enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(1)).unwrap();
        acknowledge_for(&conn, ScrobbleProvider::ListenBrainz, &[id]).unwrap();
        clear_pending_for(&conn, ScrobbleProvider::ListenBrainz).unwrap();
        let retired_rows: i64 = inner
            .query_row(
                &format!("SELECT COUNT(*) FROM {RETIRED_LASTFM_QUEUE_TABLE}"),
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(retired_rows, 0);
        assert_eq!(
            crate::library::settings::get_setting(&conn, RETIRED_LASTFM_SUBMITTED_KEY).unwrap(),
            None
        );
    }

    #[test]
    fn zero_pending_limit_returns_no_rows_without_deleting_them() {
        let conn = conn();
        enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(1)).unwrap();
        assert!(pending_for(&conn, ScrobbleProvider::ListenBrainz, 0)
            .unwrap()
            .is_empty());
        assert_eq!(
            pending_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            1
        );
    }

    #[test]
    fn acknowledge_increments_submitted_counter_atomically() {
        let conn = conn();
        assert_eq!(
            submitted_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            0
        );
        let id1 = enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(1)).unwrap();
        let id2 = enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(2)).unwrap();
        acknowledge_for(&conn, ScrobbleProvider::ListenBrainz, &[id1, id2]).unwrap();
        assert_eq!(
            submitted_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            2
        );
        // Counter is cumulative: a second acknowledge adds to the total.
        let id3 = enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(3)).unwrap();
        acknowledge_for(&conn, ScrobbleProvider::ListenBrainz, &[id3]).unwrap();
        assert_eq!(
            submitted_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            3
        );
    }

    #[test]
    fn a_quarantined_listen_is_kept_but_neither_pending_nor_counted() {
        let conn = conn();
        let provider = ScrobbleProvider::ListenBrainz;
        let first = enqueue_for(&conn, provider, &listen(1)).unwrap();
        let refused = enqueue_for(&conn, provider, &listen(2)).unwrap();
        let third = enqueue_for(&conn, provider, &listen(3)).unwrap();

        quarantine_for(&conn, provider, refused).unwrap();

        let pending_ids = pending_for(&conn, provider, 10)
            .unwrap()
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>();
        assert_eq!(pending_ids, vec![Some(first), Some(third)]);
        assert_eq!(pending_count_for(&conn, provider).unwrap(), 2);
        assert_eq!(quarantined_count_for(&conn, provider).unwrap(), 1);
        let kept: i64 = conn
            .conn()
            .query_row("SELECT COUNT(*) FROM listenbrainz_queue", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(kept, 3);
    }

    #[test]
    fn quarantining_twice_keeps_the_first_time() {
        let conn = conn();
        let provider = ScrobbleProvider::ListenBrainz;
        let id = enqueue_for(&conn, provider, &listen(1)).unwrap();
        quarantine_for(&conn, provider, id).unwrap();
        conn.conn()
            .execute("UPDATE listenbrainz_queue SET quarantined_at = 7", [])
            .unwrap();

        quarantine_for(&conn, provider, id).unwrap();

        let at: i64 = conn
            .conn()
            .query_row("SELECT quarantined_at FROM listenbrainz_queue", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(at, 7);
    }

    #[test]
    fn releasing_set_aside_listens_returns_them_to_the_queue_in_order() {
        let conn = conn();
        let provider = ScrobbleProvider::ListenBrainz;
        let first = enqueue_for(&conn, provider, &listen(1)).unwrap();
        let second = enqueue_for(&conn, provider, &listen(2)).unwrap();
        let third = enqueue_for(&conn, provider, &listen(3)).unwrap();
        quarantine_for(&conn, provider, first).unwrap();
        quarantine_for(&conn, provider, third).unwrap();

        assert_eq!(
            release_quarantined_for(&conn, provider).unwrap(),
            vec![first, third]
        );

        assert_eq!(quarantined_count_for(&conn, provider).unwrap(), 0);
        assert_eq!(pending_count_for(&conn, provider).unwrap(), 3);
        let pending_ids = pending_for(&conn, provider, 10)
            .unwrap()
            .iter()
            .map(|item| item.id)
            .collect::<Vec<_>>();
        assert_eq!(pending_ids, vec![Some(first), Some(second), Some(third)]);
        assert!(release_quarantined_for(&conn, provider).unwrap().is_empty());
    }

    #[test]
    fn disconnect_clears_quarantined_listens_with_the_rest() {
        let conn = conn();
        let provider = ScrobbleProvider::ListenBrainz;
        enqueue_for(&conn, provider, &listen(1)).unwrap();
        let refused = enqueue_for(&conn, provider, &listen(2)).unwrap();
        quarantine_for(&conn, provider, refused).unwrap();

        assert_eq!(clear_pending_for(&conn, provider).unwrap(), 2);
        assert_eq!(quarantined_count_for(&conn, provider).unwrap(), 0);
    }

    #[test]
    fn submitted_counter_survives_disconnect_clear() {
        let conn = conn();
        let id = enqueue_for(&conn, ScrobbleProvider::ListenBrainz, &listen(1)).unwrap();
        acknowledge_for(&conn, ScrobbleProvider::ListenBrainz, &[id]).unwrap();
        assert_eq!(
            submitted_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            1
        );
        clear_pending_for(&conn, ScrobbleProvider::ListenBrainz).unwrap();
        assert_eq!(
            submitted_count_for(&conn, ScrobbleProvider::ListenBrainz).unwrap(),
            1
        );
    }
}
