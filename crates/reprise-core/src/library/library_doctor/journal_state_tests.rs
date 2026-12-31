use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use super::LibraryDoctor;
use crate::db::Db;

/// A refused Undo must be selected from its conflict journal rows in one
/// pass, rather than searching all revert rows once for every applied field.
#[test]
fn doc_8a_refused_fields_query_scales_with_conflict_rows() {
    const FILES: i64 = 2_000;
    const MAX_SQLITE_OPS: usize = 2_000_000;
    let mut db = Db::open_in_memory().unwrap();
    let scan_id = db
        .conn()
        .query_row(
            "INSERT INTO library_doctor_scans \
             (scope_kind, created_at, remote_enabled, checked_tracks, skipped_tracks) \
             VALUES ('whole_library', 1, 0, 0, 0) RETURNING id",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();

    {
        let conn = db.conn();
        conn.execute(
            "INSERT INTO tag_write_jobs (kind, source_job_id, scan_id, state, created_at, \
             finished_at, total_tracks) \
             VALUES ('doctor_apply', NULL, ?1, 'completed', 1, 2, ?2)",
            rusqlite::params![scan_id, FILES],
        )
        .unwrap();
        let apply_job_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO tag_write_jobs (kind, source_job_id, scan_id, state, created_at, \
             finished_at, total_tracks) \
             VALUES ('doctor_revert', ?1, NULL, 'completed', 3, 4, ?2)",
            rusqlite::params![apply_job_id, FILES],
        )
        .unwrap();
        let revert_job_id = conn.last_insert_rowid();
        let transaction = conn.unchecked_transaction().unwrap();
        for position in 0..FILES {
            let track_id = position + 10_000;
            transaction
                .execute(
                    "INSERT INTO tag_write_job_files \
                     (job_id, position, track_id, path, state, file_written) \
                     VALUES (?1, ?2, ?3, 'applied.flac', 'complete', 1)",
                    rusqlite::params![apply_job_id, position, track_id],
                )
                .unwrap();
            let apply_file_id = transaction.last_insert_rowid();
            transaction
                .execute(
                    "INSERT INTO tag_write_journal \
                     (file_id, position, field, guard_is_set, expected_value, \
                      expected_is_null, before_value, before_is_null, after_value, \
                      after_is_null, outcome) \
                     VALUES (?1, 0, 'artist', 1, 'Artist', 0, 'Artist', 0, 'Artist', 0, 'applied')",
                    [apply_file_id],
                )
                .unwrap();
            transaction
                .execute(
                    "INSERT INTO tag_write_job_files \
                     (job_id, position, track_id, path, state, file_written) \
                     VALUES (?1, ?2, ?3, 'applied.flac', 'complete', 1)",
                    rusqlite::params![revert_job_id, position, track_id],
                )
                .unwrap();
            let revert_file_id = transaction.last_insert_rowid();
            transaction
                .execute(
                    "INSERT INTO tag_write_journal \
                     (file_id, position, field, guard_is_set, expected_value, \
                      expected_is_null, before_value, before_is_null, after_value, \
                      after_is_null, outcome) \
                     VALUES (?1, 0, 'artist', 1, 'Artist', 0, 'Artist', 0, 'Artist', 0, 'conflict')",
                    [revert_file_id],
                )
                .unwrap();
        }
        transaction.commit().unwrap();
    }

    let operations = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&operations);
    db.conn_mut()
        .progress_handler(
            100,
            Some(move || {
                counted.fetch_add(100, Ordering::Relaxed);
                false
            }),
        )
        .unwrap();
    let fields = LibraryDoctor::new(&db)
        .fields_still_applied(scan_id)
        .unwrap();

    assert!(fields.is_empty());
    assert!(
        operations.load(Ordering::Relaxed) < MAX_SQLITE_OPS,
        "refused-field query used {} SQLite operations",
        operations.load(Ordering::Relaxed)
    );
}
