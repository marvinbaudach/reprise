use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use super::connection::open_with_options;
use super::DbError;

/// The longest the best-effort checkpoint waits for readers, whatever the
/// caller's overall wait is: it is a bonus, not the guarantee.
const CHECKPOINT_WAIT: Duration = Duration::from_secs(5);

/// The longest busy timeout SQLite takes (an `i32` of milliseconds); rusqlite
/// panics above it, and the caller's wait is unbounded.
const MAX_WAIT: Duration = Duration::from_millis(i32::MAX as u64);

/// Keeps the database file pair still while someone copies it.
///
/// The hold owns its own connection and keeps `BEGIN IMMEDIATE` open on it, so
/// it owns the write lock. Only the writer appends to or resets the WAL, and a
/// WAL-truncating checkpoint or the last connection's close needs what the hold
/// prevents, so the WAL does not change. The main file can still receive a
/// passive backfill from a checkpoint another connection began just before the
/// hold took the lock (the auto-checkpoint runs after the commit released the
/// write lock and needs only the checkpoint lock). That only copies frames that
/// stay in the WAL, so the pair on disk is at worst what a crash mid-checkpoint
/// leaves, a state SQLite recovers by design.
///
/// Dropping the hold rolls the empty transaction back and closes the
/// connection, the same as [`BackupHold::release`].
#[derive(Debug)]
pub struct BackupHold {
    conn: Connection,
}

impl BackupHold {
    /// Takes the write lock of the database at `path`, waiting up to `wait`.
    ///
    /// Returns `Ok(None)` when there is no database file at `path` (and creates
    /// none). Before locking it tries a truncating checkpoint, best effort: on
    /// success the WAL is usually empty, but a commit between checkpoint and
    /// lock, or a busy or failed checkpoint (logged and ignored), leaves frames
    /// in it. The total wait is up to `wait` for the lock after a checkpoint
    /// that may add up to 5 s. Failing to take the write lock is the error
    /// result.
    pub fn acquire(path: &Path, wait: Duration) -> Result<Option<Self>, DbError> {
        let wait = wait.min(MAX_WAIT);
        if !path.is_file() {
            return Ok(None);
        }
        let conn = open_with_options(Some(path), millis(wait))?;
        conn.busy_timeout(wait.min(CHECKPOINT_WAIT))?;
        truncate_wal_best_effort(&conn);
        conn.busy_timeout(wait)?;
        conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Some(Self { conn }))
    }

    /// Rolls the empty transaction back and closes the connection.
    pub fn release(self) -> Result<(), DbError> {
        self.conn.execute_batch("ROLLBACK")?;
        self.conn.close().map_err(|(_, error)| error)?;
        Ok(())
    }
}

fn millis(wait: Duration) -> i64 {
    i64::try_from(wait.as_millis()).unwrap_or(i64::MAX)
}

fn truncate_wal_best_effort(conn: &Connection) {
    let outcome = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
        row.get::<_, i64>(0)
    });
    match outcome {
        Ok(0) => {}
        Ok(_) => tracing::warn!("backup hold: the WAL checkpoint was busy and was skipped"),
        Err(error) => tracing::warn!(%error, "backup hold: the WAL checkpoint failed"),
    }
}

#[cfg(test)]
#[path = "db_backup_hold_tests.rs"]
mod tests;
