//! Schema v94: a ListenBrainz listen the service refused can be parked.
//!
//! `quarantined_at` is NULL for a listen that waits to be submitted and holds the
//! Unix time at which the worker set a refused listen aside. A quarantined row is
//! kept, never resubmitted automatically and not counted as queued. Every row
//! that exists before the column is a listen nobody refused, so each starts NULL.

use rusqlite::Connection;

const VERSION: i64 = 94;

pub(crate) fn migrate_v94(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= VERSION {
        return Ok(());
    }
    let transaction = crate::db_migrations::begin_step(conn)?;
    // A version wound back over this schema already has the column, and SQLite
    // has no `ADD COLUMN IF NOT EXISTS`.
    if !has_column(&transaction)? {
        transaction
            .execute_batch("ALTER TABLE listenbrainz_queue ADD COLUMN quarantined_at INTEGER;")?;
    }
    transaction.pragma_update(None, "user_version", VERSION)?;
    transaction.commit()
}

fn has_column(conn: &Connection) -> Result<bool, rusqlite::Error> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('listenbrainz_queue')
                       WHERE name = 'quarantined_at')",
        [],
        |row| row.get(0),
    )
}

#[cfg(test)]
#[path = "db_scrobble_quarantine_migration_tests.rs"]
mod tests;
