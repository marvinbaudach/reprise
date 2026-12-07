//! Migration v95: `device_playlists` accepts the Everything source (#1540).
//!
//! The Everything selection is stored as `('library', 0)` (see
//! `device_sync::settings::source_columns`), but the v36 table only allowed
//! `('playlist' | 'smart', id > 0)`, so recording `Everything.m3u8` on a remembered
//! device failed its CHECK and every sync of that selection ended in an error. SQLite
//! cannot alter a CHECK, so the table is rebuilt with a constraint that mirrors
//! `decode_source_columns` exactly: the database refuses what the decoder refuses.

use rusqlite::Connection;

/// The CHECK is paired, like `decode_source_columns`: a named playlist needs a positive
/// id and the Everything selection is `('library', 0)`. A single row the decoder
/// rejects would make `load_device_playlists` fail for the whole device.
const REBUILD_DEVICE_PLAYLISTS: &str = r#"
CREATE TABLE device_playlists_v95 (
  device_serial  TEXT NOT NULL,
  source_kind    TEXT NOT NULL,
  source_id      INTEGER NOT NULL,
  source_name    TEXT NOT NULL,
  device_path    TEXT NOT NULL,
  last_synced_at INTEGER CHECK (last_synced_at IS NULL OR last_synced_at >= 0),
  CHECK (
    (source_kind IN ('playlist', 'smart') AND source_id > 0)
    OR (source_kind = 'library' AND source_id = 0)
  ),
  PRIMARY KEY (device_serial, source_kind, source_id),
  UNIQUE (device_serial, device_path)
);
INSERT INTO device_playlists_v95 (
  device_serial, source_kind, source_id, source_name, device_path, last_synced_at
)
SELECT device_serial, source_kind, source_id, source_name, device_path, last_synced_at
FROM device_playlists;
DROP TABLE device_playlists;
ALTER TABLE device_playlists_v95 RENAME TO device_playlists;
CREATE INDEX idx_device_playlists_serial ON device_playlists(device_serial);
"#;

/// Rebuilds `device_playlists` so that `('library', 0)` is a valid source, copying
/// every row. The rebuild is unconditional under the version guard: running it over
/// an already-widened table loses nothing.
pub(crate) fn migrate_v95(conn: &Connection) -> Result<(), rusqlite::Error> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version >= 95 {
        return Ok(());
    }
    let transaction = crate::db_migrations::begin_step(conn)?;
    transaction.execute_batch(REBUILD_DEVICE_PLAYLISTS)?;
    transaction.pragma_update(None, "user_version", 95)?;
    transaction.commit()
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::migrate_v95;
    use crate::db::{Db, SUPPORTED_SCHEMA_VERSION};
    use crate::device_sync::settings::{load_device_playlists, upsert_device_playlist};
    use crate::device_sync::{DevicePlaylistRecord, EVERYTHING_SOURCE};

    type Row = (String, String, i64, String, String, Option<i64>);

    /// The exact v94 shape: the v36 table, the v38 `last_synced_at` column and the index.
    fn open_v94_shape() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE device_playlists (
               device_serial TEXT NOT NULL,
               source_kind   TEXT NOT NULL CHECK (source_kind IN ('playlist', 'smart')),
               source_id     INTEGER NOT NULL CHECK (source_id > 0),
               source_name   TEXT NOT NULL,
               device_path   TEXT NOT NULL,
               last_synced_at INTEGER CHECK (last_synced_at IS NULL OR last_synced_at >= 0),
               PRIMARY KEY (device_serial, source_kind, source_id),
               UNIQUE (device_serial, device_path)
             );
             CREATE INDEX idx_device_playlists_serial ON device_playlists(device_serial);
             PRAGMA user_version = 94;",
        )
        .unwrap();
        conn
    }

    fn user_version(conn: &Connection) -> i64 {
        conn.query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap()
    }

    fn rows(conn: &Connection) -> Vec<Row> {
        let mut statement = conn
            .prepare(
                "SELECT device_serial, source_kind, source_id, source_name, device_path, \
                        last_synced_at \
                 FROM device_playlists ORDER BY device_serial, source_kind, source_id",
            )
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn insert(
        conn: &Connection,
        kind: &str,
        id: i64,
        last_synced_at: Option<i64>,
    ) -> Result<usize, rusqlite::Error> {
        conn.execute(
            "INSERT INTO device_playlists \
             (device_serial, source_kind, source_id, source_name, device_path, last_synced_at) \
             VALUES ('x', ?1, ?2, 'Name', ?3, ?4)",
            rusqlite::params![kind, id, format!("Music/{kind}-{id}.m3u8"), last_synced_at],
        )
    }

    fn assert_check_failure(result: Result<usize, rusqlite::Error>) {
        let message = result.unwrap_err().to_string();
        assert!(message.contains("CHECK constraint failed"), "{message}");
    }

    #[test]
    fn the_rebuild_keeps_every_row_and_the_serial_index() {
        let conn = open_v94_shape();
        conn.execute_batch(
            "INSERT INTO device_playlists VALUES
               ('a', 'playlist', 7, 'Road', 'Music/Road.m3u8', 1700000000),
               ('a', 'smart', 3, 'Fresh', 'Music/Fresh.m3u8', NULL),
               ('b', 'playlist', 7, 'Road', 'Music/Road.m3u8', 0);",
        )
        .unwrap();
        let before = rows(&conn);

        migrate_v95(&conn).unwrap();

        assert_eq!(rows(&conn), before);
        assert_eq!(before.len(), 3);
        assert_eq!(user_version(&conn), 95);
        let indexed: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_index_list('device_playlists') \
                 WHERE name = 'idx_device_playlists_serial')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(indexed);
    }

    #[test]
    fn the_everything_pair_is_accepted_after_the_rebuild() {
        let conn = open_v94_shape();
        migrate_v95(&conn).unwrap();

        assert_eq!(insert(&conn, "library", 0, Some(5)).unwrap(), 1);
    }

    #[test]
    fn every_pair_the_decoder_rejects_stays_rejected() {
        let conn = open_v94_shape();
        migrate_v95(&conn).unwrap();

        assert_check_failure(insert(&conn, "playlist", 0, None));
        assert_check_failure(insert(&conn, "smart", 0, None));
        assert_check_failure(insert(&conn, "library", 1, None));
        assert_check_failure(insert(&conn, "other", 1, None));
        assert_check_failure(insert(&conn, "playlist", 1, Some(-1)));
        assert!(rows(&conn).is_empty());
    }

    #[test]
    fn running_the_migration_again_changes_nothing() {
        let conn = open_v94_shape();
        insert(&conn, "playlist", 7, Some(9)).unwrap();
        migrate_v95(&conn).unwrap();
        insert(&conn, "library", 0, None).unwrap();
        let after_first = rows(&conn);

        migrate_v95(&conn).unwrap();

        assert_eq!(rows(&conn), after_first);
        assert_eq!(user_version(&conn), 95);
    }

    #[test]
    fn the_full_chain_stores_and_reads_back_the_everything_source() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(SUPPORTED_SCHEMA_VERSION, 95);
        let record = DevicePlaylistRecord {
            device_serial: "a".to_string(),
            source: EVERYTHING_SOURCE,
            source_name: "Everything".to_string(),
            device_path: "Music/Everything.m3u8".to_string(),
            last_synced_at: Some(1_700_000_000),
        };

        upsert_device_playlist(&db, &record).unwrap();

        assert_eq!(load_device_playlists(&db, "a").unwrap(), vec![record]);
    }
}
