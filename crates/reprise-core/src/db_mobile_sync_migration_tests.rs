//! Schema v93: `playlists.mirror_path`, the mark of a desktop-owned playlist.

use rusqlite::Connection;

/// The schema as it was at v92: baseline plus every migration before this one.
fn at_v92() -> Connection {
    let conn = crate::db::open(None).unwrap();
    crate::db_schema_baseline::migrate_baseline(
        &conn,
        false,
        std::path::Path::new("."),
        std::path::Path::new("."),
    )
    .unwrap();
    crate::db_migrations::run_migrations_through(&conn, 92).unwrap();
    conn
}

fn mirror_path(conn: &Connection, id: i64) -> Option<String> {
    conn.query_row(
        "SELECT mirror_path FROM playlists WHERE id = ?1",
        [id],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn v93_keeps_every_existing_playlist_as_not_mirrored() {
    let conn = at_v92();
    conn.execute(
        "INSERT INTO playlists (id, name, position) VALUES (1, 'Mine', 0), (2, 'Road', 1)",
        [],
    )
    .unwrap();

    crate::db::migrate_connection(&conn).unwrap();

    assert_eq!(mirror_path(&conn, 1), None);
    assert_eq!(mirror_path(&conn, 2), None);
    let names: Vec<String> = conn
        .prepare("SELECT name FROM playlists ORDER BY position")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(names, ["Mine", "Road"]);
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, crate::db::SUPPORTED_SCHEMA_VERSION);
}

#[test]
fn v93_refuses_two_playlists_for_one_mirror_file() {
    let conn = at_v92();
    crate::db::migrate_connection(&conn).unwrap();
    conn.execute(
        "INSERT INTO playlists (name, position, mirror_path) VALUES ('A', 0, 'A.m3u8')",
        [],
    )
    .unwrap();

    let second = conn.execute(
        "INSERT INTO playlists (name, position, mirror_path) VALUES ('A again', 1, 'A.m3u8')",
        [],
    );

    assert!(second.is_err());
}

#[test]
fn v93_is_a_no_op_on_a_database_that_already_has_the_column() {
    let conn = at_v92();
    crate::db::migrate_connection(&conn).unwrap();
    conn.execute(
        "INSERT INTO playlists (id, name, position, mirror_path) VALUES (1, 'A', 0, 'A.m3u8')",
        [],
    )
    .unwrap();
    conn.pragma_update(None, "user_version", 92).unwrap();

    crate::db::migrate_connection(&conn).unwrap();

    assert_eq!(mirror_path(&conn, 1).as_deref(), Some("A.m3u8"));
}
