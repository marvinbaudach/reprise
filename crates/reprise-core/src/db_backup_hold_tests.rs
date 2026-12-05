use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rusqlite::Connection;

use super::BackupHold;
use crate::db::DbError;

const WAIT: Duration = Duration::from_millis(200);
const ROW_BYTES: usize = 2000;
const ROWS_PER_COMMIT: usize = 12;

fn wal_of(main: &Path) -> PathBuf {
    let mut name = main.as_os_str().to_owned();
    name.push("-wal");
    PathBuf::from(name)
}

/// A writer the way core opens one (WAL), but checkpointing after every commit,
/// so a handful of commits is enough to checkpoint and restart the WAL.
fn writer(path: &Path, busy_timeout_ms: i64) -> Connection {
    let conn = crate::db::open_with_options(Some(path), busy_timeout_ms).unwrap();
    conn.pragma_update(None, "wal_autocheckpoint", 1).unwrap();
    conn
}

fn commit_batch(conn: &Connection) -> rusqlite::Result<()> {
    let payload = vec![7_u8; ROW_BYTES];
    conn.execute_batch("BEGIN IMMEDIATE")?;
    for _ in 0..ROWS_PER_COMMIT {
        conn.execute("INSERT INTO rows (payload) VALUES (?1)", [&payload])?;
    }
    conn.execute_batch("COMMIT")
}

fn seeded(directory: &Path) -> (PathBuf, Connection) {
    let path = directory.join("reprise.db");
    let conn = writer(&path, 0);
    conn.execute_batch("CREATE TABLE rows (id INTEGER PRIMARY KEY, payload BLOB NOT NULL)")
        .unwrap();
    commit_batch(&conn).unwrap();
    (path, conn)
}

/// Copies the pair into a fresh directory the way a backup stores it: one file
/// after the other, the main file first.
struct Copier {
    target: tempfile::TempDir,
}

impl Copier {
    fn new() -> Self {
        Self {
            target: tempfile::tempdir().unwrap(),
        }
    }

    fn copy_main(&self, source: &Path) {
        fs::copy(source, self.target.path().join("reprise.db")).unwrap();
    }

    fn copy_wal(&self, source: &Path) {
        let wal = wal_of(source);
        if wal.exists() {
            fs::copy(&wal, wal_of(&self.target.path().join("reprise.db"))).unwrap();
        }
    }

    /// `(integrity_check result, row count)` of the copied pair.
    fn open(&self) -> (String, Option<i64>) {
        let conn = Connection::open(self.target.path().join("reprise.db")).unwrap();
        let integrity = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0))
            .unwrap_or_else(|error| format!("error: {error}"));
        let rows = conn
            .query_row("SELECT COUNT(*) FROM rows", [], |row| row.get(0))
            .ok();
        (integrity, rows)
    }
}

fn row_count(path: &Path) -> i64 {
    Connection::open(path)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM rows", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn without_a_hold_a_checkpoint_between_the_two_copies_tears_the_pair() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    let committed_states = [
        ROWS_PER_COMMIT as i64,
        2 * ROWS_PER_COMMIT as i64,
        3 * ROWS_PER_COMMIT as i64,
    ];

    let copier = Copier::new();
    copier.copy_main(&path);
    // Two more commits: the first checkpoints, the second restarts the WAL.
    commit_batch(&conn).unwrap();
    commit_batch(&conn).unwrap();
    copier.copy_wal(&path);

    let (integrity, rows) = copier.open();
    let is_a_committed_state =
        integrity == "ok" && rows.is_some_and(|n| committed_states.contains(&n));
    assert!(
        !is_a_committed_state,
        "the torn pair unexpectedly opened to a committed state: {integrity}, {rows:?}"
    );
}

#[test]
fn with_a_hold_the_pair_is_the_rows_committed_before_it() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    let blocked = writer(&path, 0);

    let hold = BackupHold::acquire(&path, WAIT).unwrap().unwrap();
    let copier = Copier::new();
    copier.copy_main(&path);
    assert!(
        commit_batch(&conn).is_err(),
        "a commit must be refused while the hold is up"
    );
    assert!(commit_batch(&blocked).is_err());
    copier.copy_wal(&path);

    let (integrity, rows) = copier.open();
    assert_eq!(integrity, "ok");
    assert_eq!(rows, Some(ROWS_PER_COMMIT as i64));
    hold.release().unwrap();
}

#[test]
fn a_successful_acquire_leaves_the_wal_empty() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    // Defeat the auto-checkpoint so the WAL really holds frames beforehand.
    conn.pragma_update(None, "wal_autocheckpoint", 0).unwrap();
    commit_batch(&conn).unwrap();
    assert!(fs::metadata(wal_of(&path)).unwrap().len() > 0);

    let hold = BackupHold::acquire(&path, WAIT).unwrap().unwrap();

    assert_eq!(fs::metadata(wal_of(&path)).unwrap().len(), 0);
    hold.release().unwrap();
}

#[test]
fn a_missing_database_means_nothing_to_hold_and_creates_nothing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("reprise.db");

    let outcome = BackupHold::acquire(&path, WAIT).unwrap();

    assert!(outcome.is_none());
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn another_write_transaction_makes_acquire_fail_after_the_wait() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    conn.execute_batch("BEGIN IMMEDIATE").unwrap();

    let started = Instant::now();
    let outcome = BackupHold::acquire(&path, WAIT);

    assert!(matches!(outcome, Err(DbError::Sqlite(_))));
    // The truncating checkpoint is blocked by the same foreign write lock and
    // waits WAIT first; BEGIN IMMEDIATE then waits its own WAIT. A lower bound,
    // so a slow machine cannot fail it.
    assert!(started.elapsed() >= 2 * WAIT);
    conn.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn an_unbounded_wait_is_clamped_instead_of_panicking() {
    let directory = tempfile::tempdir().unwrap();
    let (path, _conn) = seeded(directory.path());

    let hold = BackupHold::acquire(&path, Duration::from_millis(u64::MAX))
        .unwrap()
        .unwrap();

    hold.release().unwrap();
}

#[test]
fn release_lets_a_writer_commit_again() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    let hold = BackupHold::acquire(&path, WAIT).unwrap().unwrap();
    assert!(commit_batch(&conn).is_err());

    hold.release().unwrap();

    commit_batch(&conn).unwrap();
    assert_eq!(row_count(&path), 2 * ROWS_PER_COMMIT as i64);
}

#[test]
fn dropping_the_hold_lets_a_writer_commit_again() {
    let directory = tempfile::tempdir().unwrap();
    let (path, conn) = seeded(directory.path());
    let hold = BackupHold::acquire(&path, WAIT).unwrap().unwrap();
    assert!(commit_batch(&conn).is_err());

    drop(hold);

    commit_batch(&conn).unwrap();
    assert_eq!(row_count(&path), 2 * ROWS_PER_COMMIT as i64);
}
