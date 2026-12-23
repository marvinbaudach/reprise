use super::*;
use crate::library::playlists::{create_smart, list_smart, RECENTLY_ADDED_ROLE};

const ROCK: &str = r#"[{"field":"genre","op":"=","value":"Rock"}]"#;

fn row(db: &Db, id: i64) -> Option<SmartPlaylist> {
    list_smart(db).unwrap().into_iter().find(|row| row.id == id)
}

fn events(db: &Db, id: i64) -> Vec<String> {
    let mut statement = db
        .conn()
        .prepare(
            "SELECT op FROM change_log WHERE entity = 'smart_playlist' AND entity_id = ?1 \
             ORDER BY rowid",
        )
        .unwrap();
    statement
        .query_map([id.to_string()], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn rock(db: &Db) -> SmartPlaylist {
    let id = create_smart(db, "Rock", ROCK, "title", "asc", None).unwrap();
    row(db, id).unwrap()
}

#[test]
fn update_replaces_name_rules_order_and_limit_and_logs_once() {
    let db = Db::open_in_memory().unwrap();
    let original = rock(&db);
    let definition = SmartDefinition::from_stored(
        r#"[{"field":"rating","op":">=","value":5}]"#,
        "rating",
        "desc",
        Some(10),
    )
    .unwrap();

    assert!(update_smart(&db, &original, "Best", Some(&definition)).unwrap());

    let changed = row(&db, original.id).unwrap();
    assert_eq!(changed.name, "Best");
    assert_eq!(changed.rules_json, definition.rules_json());
    assert_eq!(
        (changed.sort_field.as_str(), changed.sort_dir.as_str()),
        ("rating", "desc")
    );
    assert_eq!(changed.limit_count, Some(10));
    assert_eq!(events(&db, original.id), ["create", "update"]);
}

#[test]
fn nav_23_rename_alone_keeps_an_unknown_rule_byte_for_byte() {
    let db = Db::open_in_memory().unwrap();
    let odd = r#"[ {"field":"title", "op":"=", "value":"x", "note":"keep me"} ]"#;
    let id = create_smart(&db, "Odd", odd, "track_no", "asc", Some(0)).unwrap();
    let original = row(&db, id).unwrap();

    assert!(update_smart(&db, &original, "Renamed", None).unwrap());

    let changed = row(&db, id).unwrap();
    assert_eq!(changed.name, "Renamed");
    assert_eq!(changed.rules_json, odd);
    assert_eq!(changed.sort_field, "track_no");
    assert_eq!(changed.limit_count, Some(0));
}

#[test]
fn saving_nothing_new_logs_nothing() {
    let db = Db::open_in_memory().unwrap();
    let original = rock(&db);

    assert!(update_smart(&db, &original, "Rock", None).unwrap());

    assert_eq!(events(&db, original.id), ["create"]);
}

#[test]
fn a_stale_update_changes_nothing() {
    let db = Db::open_in_memory().unwrap();
    let original = rock(&db);
    db.conn()
        .execute(
            "UPDATE smart_playlists SET rules_json = '[]' WHERE id = ?1",
            [original.id],
        )
        .unwrap();

    assert!(!update_smart(&db, &original, "Mine", None).unwrap());

    assert_eq!(row(&db, original.id).unwrap().name, "Rock");
    assert_eq!(events(&db, original.id), ["create"]);
}

#[test]
fn nav_24_delete_removes_only_the_matching_row_and_keeps_tracks() {
    let db = Db::open_in_memory().unwrap();
    db.conn()
        .execute(
            "INSERT INTO tracks (id, path, title, artist, genre, added_at) \
             VALUES (1, '/x/a.flac', 'A', 'B', 'Rock', 1)",
            [],
        )
        .unwrap();
    let original = rock(&db);
    let before = list_smart(&db).unwrap().len();

    assert!(!delete_smart(&db, original.id, "Old name").unwrap());
    assert!(delete_smart(&db, original.id, "Rock").unwrap());
    assert!(!delete_smart(&db, original.id, "Rock").unwrap());

    assert_eq!(list_smart(&db).unwrap().len(), before - 1);
    let tracks: i64 = db
        .conn()
        .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
        .unwrap();
    assert_eq!(tracks, 1);
    assert_eq!(events(&db, original.id), ["create", "delete"]);
}

#[test]
fn nav_22_the_built_in_recently_added_scope_is_neither_changed_nor_deleted() {
    let db = Db::open_in_memory().unwrap();
    let builtin = list_smart(&db)
        .unwrap()
        .into_iter()
        .find(|row| row.role.as_deref() == Some(RECENTLY_ADDED_ROLE))
        .unwrap();

    assert!(!update_smart(&db, &builtin, "Mine", None).unwrap());
    assert!(!delete_smart(&db, builtin.id, &builtin.name).unwrap());

    assert_eq!(row(&db, builtin.id).unwrap().name, builtin.name);
}

#[test]
fn nav_24_a_deleted_smart_playlist_id_is_never_given_out_again() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("reprise.db");
    let db = Db::open_migrated(Some(&path)).unwrap();
    let kept = rock(&db);
    let newest = create_smart(&db, "Newest", "[]", "title", "asc", None).unwrap();
    assert!(delete_smart(&db, newest, "Newest").unwrap());

    let next = create_smart(&db, "Newest", "[]", "title", "asc", None).unwrap();
    assert!(next > newest, "{next} reuses {newest}");

    // Also after the highest ids are gone and the database is reopened.
    assert!(delete_smart(&db, next, "Newest").unwrap());
    assert!(delete_smart(&db, kept.id, "Rock").unwrap());
    drop(db);
    let db = Db::open_migrated(Some(&path)).unwrap();
    assert!(create_smart(&db, "Later", "[]", "title", "asc", None).unwrap() > next);
}
