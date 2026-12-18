//! Schema v94: `listenbrainz_queue.quarantined_at`.

use rusqlite::Connection;

/// The schema as it was at v93: baseline plus every migration before this one.
fn at_v93() -> Connection {
    let conn = crate::db::open(None).unwrap();
    crate::db_schema_baseline::migrate_baseline(
        &conn,
        false,
        std::path::Path::new("."),
        std::path::Path::new("."),
    )
    .unwrap();
    crate::db_migrations::run_migrations_through(&conn, 93).unwrap();
    conn
}

fn queue_row(conn: &Connection, id: i64) {
    conn.execute(
        "INSERT INTO listenbrainz_queue
           (id, listened_at, artist_name, track_name, release_name, duration_ms)
         VALUES (?1, ?1, 'Artist', 'Track', NULL, 1000)",
        [id],
    )
    .unwrap();
}

fn quarantined_at(conn: &Connection, id: i64) -> Option<i64> {
    conn.query_row(
        "SELECT quarantined_at FROM listenbrainz_queue WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .unwrap()
}

fn queue_ids(conn: &Connection) -> Vec<i64> {
    let mut statement = conn
        .prepare("SELECT id FROM listenbrainz_queue ORDER BY id")
        .unwrap();
    let rows = statement.query_map([], |row| row.get(0)).unwrap();
    rows.collect::<Result<_, _>>().unwrap()
}

#[test]
fn v94_keeps_every_queued_listen_and_starts_them_all_unquarantined() {
    let conn = at_v93();
    queue_row(&conn, 1);
    queue_row(&conn, 2);

    crate::db::migrate_connection(&conn).unwrap();

    assert_eq!(queue_ids(&conn), vec![1, 2]);
    assert_eq!(quarantined_at(&conn, 1), None);
    assert_eq!(quarantined_at(&conn, 2), None);
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, crate::db::SUPPORTED_SCHEMA_VERSION);
}

#[test]
fn v94_is_a_no_op_on_a_database_that_already_has_the_column() {
    let conn = at_v93();
    crate::db::migrate_connection(&conn).unwrap();
    queue_row(&conn, 1);
    conn.execute(
        "UPDATE listenbrainz_queue SET quarantined_at = 5 WHERE id = 1",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 93).unwrap();

    crate::db::migrate_connection(&conn).unwrap();

    assert_eq!(queue_ids(&conn), vec![1]);
    assert_eq!(quarantined_at(&conn, 1), Some(5));
}
