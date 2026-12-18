//! Persistence for lazily imported desktop analysis sidecars.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};

use crate::db::{Db, DbError};
use crate::spectrogram::TrackSourceFingerprint;

const SCHEMA_V61: &str = r#"
CREATE TABLE IF NOT EXISTS track_analysis_sidecars (
  track_id                 INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
  sidecar_path             TEXT NOT NULL,
  imported_source_mtime    INTEGER,
  imported_source_size     INTEGER,
  imported_source_device   INTEGER,
  imported_source_inode    INTEGER,
  CHECK (
    (imported_source_mtime IS NULL AND imported_source_size IS NULL
      AND imported_source_device IS NULL AND imported_source_inode IS NULL)
    OR (imported_source_mtime IS NOT NULL AND imported_source_size IS NOT NULL)
  )
);
"#;

const SCHEMA_V64: &str = r#"
CREATE TABLE IF NOT EXISTS track_mobile_sync_paths (
  track_id     INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
  device_path TEXT NOT NULL
);
"#;

pub(crate) fn migrate_v61(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= 61 {
        return Ok(());
    }
    let transaction = crate::db_migrations::begin_step(conn)?;
    transaction.execute_batch(SCHEMA_V61)?;
    transaction.pragma_update(None, "user_version", 61)?;
    transaction.commit()
}

pub(crate) fn migrate_v64(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= 64 {
        return Ok(());
    }
    let transaction = crate::db_migrations::begin_step(conn)?;
    transaction.execute_batch(SCHEMA_V64)?;
    transaction.pragma_update(None, "user_version", 64)?;
    transaction.commit()
}

/// Schema v93: `playlists.mirror_path` names the desktop M3U file a playlist
/// was read from, relative to the mirror root. `NULL` is a playlist somebody
/// made on this database, which is every row that exists before the column.
/// The unique index lets a scan replace a mirrored playlist in place by file.
pub(crate) fn migrate_v93(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= 93 {
        return Ok(());
    }
    let transaction = crate::db_migrations::begin_step(conn)?;
    // A version wound back over this schema already has the column, and
    // SQLite has no `ADD COLUMN IF NOT EXISTS`.
    let has_column: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('playlists') WHERE name = 'mirror_path')",
        [],
        |row| row.get(0),
    )?;
    if !has_column {
        transaction.execute_batch("ALTER TABLE playlists ADD COLUMN mirror_path TEXT;")?;
    }
    transaction.execute_batch(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_playlists_mirror_path
         ON playlists(mirror_path) WHERE mirror_path IS NOT NULL;",
    )?;
    transaction.pragma_update(None, "user_version", 93)?;
    transaction.commit()
}

pub(crate) fn register_device_path(
    conn: &Connection,
    track_path: &str,
    device_path: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO track_mobile_sync_paths (track_id, device_path) \
         SELECT id, ?2 FROM tracks WHERE path = ?1 \
         ON CONFLICT(track_id) DO UPDATE SET device_path = excluded.device_path",
        rusqlite::params![track_path, device_path],
    )?;
    Ok(())
}

pub(crate) fn device_path_for_track(db: &Db, track_id: i64) -> Result<Option<String>, DbError> {
    Ok(db
        .conn()
        .query_row(
            "SELECT device_path FROM track_mobile_sync_paths WHERE track_id = ?1",
            [track_id],
            |row| row.get(0),
        )
        .optional()?)
}

/// The device path a track was synced to and, for a track a CUE sheet cut
/// from that file, where it starts in it: what the phone reports a listen or
/// rating of it as (CUE-17).
pub(crate) fn report_identity_for_track(
    db: &Db,
    track_id: i64,
) -> Result<Option<(String, Option<i64>)>, DbError> {
    Ok(db
        .conn()
        .query_row(
            "SELECT paths.device_path,
                    CASE WHEN tracks.segment_index > 0 THEN tracks.segment_start_ms END
               FROM track_mobile_sync_paths AS paths
               JOIN tracks ON tracks.id = paths.track_id
              WHERE paths.track_id = ?1",
            [track_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?)
}

pub(crate) fn register_sidecar(
    conn: &Connection,
    track_path: &str,
    sidecar_path: &Path,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "INSERT INTO track_analysis_sidecars (track_id, sidecar_path) \
         SELECT id, ?2 FROM tracks WHERE path = ?1 AND segment_index = 0 \
         ON CONFLICT(track_id) DO UPDATE SET sidecar_path = excluded.sidecar_path",
        rusqlite::params![track_path, sidecar_path.to_string_lossy()],
    )?;
    Ok(())
}

pub(crate) fn unregister_sidecar(
    conn: &Connection,
    track_path: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "DELETE FROM track_analysis_sidecars WHERE track_id IN \
         (SELECT id FROM tracks WHERE path = ?1)",
        [track_path],
    )?;
    Ok(())
}

pub(crate) struct AnalysisSidecarState {
    pub path: String,
    pub imported_source: Option<TrackSourceFingerprint>,
}

pub(crate) fn analysis_sidecar_state(
    db: &Db,
    track_id: i64,
) -> Result<Option<AnalysisSidecarState>, DbError> {
    Ok(db
        .conn()
        .query_row(
            "SELECT sidecar_path, imported_source_mtime, imported_source_size, \
                    imported_source_device, imported_source_inode \
             FROM track_analysis_sidecars WHERE track_id = ?1",
            [track_id],
            |row| {
                let mtime = row.get::<_, Option<i64>>(1)?;
                let size = row.get::<_, Option<i64>>(2)?;
                let device = row.get(3)?;
                let inode = row.get(4)?;
                Ok(AnalysisSidecarState {
                    path: row.get(0)?,
                    imported_source: mtime.zip(size).map(|(mtime_seconds, size_bytes)| {
                        TrackSourceFingerprint {
                            mtime_seconds,
                            size_bytes,
                            device,
                            inode,
                        }
                    }),
                })
            },
        )
        .optional()?)
}

pub(crate) fn record_imported_source(
    db: &Db,
    track_id: i64,
    sidecar_path: &str,
    source: TrackSourceFingerprint,
) -> Result<(), DbError> {
    db.conn().execute(
        "UPDATE track_analysis_sidecars SET imported_source_mtime = ?1, \
         imported_source_size = ?2, imported_source_device = ?3, imported_source_inode = ?4 \
         WHERE track_id = ?5 AND sidecar_path = ?6",
        rusqlite::params![
            source.mtime_seconds,
            source.size_bytes,
            source.device,
            source.inode,
            track_id,
            sidecar_path,
        ],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "db_mobile_sync_migration_tests.rs"]
mod migration_tests;
