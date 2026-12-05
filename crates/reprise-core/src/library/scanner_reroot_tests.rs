use super::tests::{completed, fixture_copy, row_by_path, tag_file};
use super::*;

#[test]
fn reroot_reattaches_a_unique_same_key_file_and_keeps_its_rating() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let old_root = temp.path().join("old");
    let new_root = temp.path().join("new");
    std::fs::create_dir_all(old_root.join("Artist")).unwrap();
    std::fs::create_dir_all(new_root.join("Artist")).unwrap();
    let old_path = fixture_copy(&old_root.join("Artist"), "track.flac");
    let new_path = fixture_copy(&new_root.join("Artist"), "track.flac");
    tag_file(&old_path, "Same Track", "Same Artist", "Same Album");
    tag_file(&new_path, "Same Track", "Same Artist", "Same Album");

    completed(scan_folder(&db, &old_root).unwrap());
    let old_id = row_by_path(db.conn(), &old_path).0;
    db.conn()
        .execute("UPDATE tracks SET rating = 4 WHERE id = ?1", [old_id])
        .unwrap();

    let previous = PreviousRoot {
        path: old_root.clone(),
    };
    completed(
        scan_folder_with_previous_root(&UnixLibrarySource, &db, &new_root, Some(&previous))
            .unwrap(),
    );

    let (new_id, rating, _, _) = row_by_path(db.conn(), &new_path);
    assert_eq!(new_id, old_id);
    assert_eq!(rating, 4);
    assert_eq!(
        db.conn()
            .query_row("SELECT count(*) FROM tracks", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn reroot_without_a_previous_root_does_not_adopt_the_old_row() {
    let db = crate::db::Db::open_in_memory().unwrap();
    let temp = tempfile::tempdir().unwrap();
    let old_root = temp.path().join("old");
    let new_root = temp.path().join("new");
    std::fs::create_dir_all(old_root.join("Artist")).unwrap();
    std::fs::create_dir_all(new_root.join("Artist")).unwrap();
    let old_path = fixture_copy(&old_root.join("Artist"), "track.flac");
    let new_path = fixture_copy(&new_root.join("Artist"), "track.flac");
    tag_file(&old_path, "Same Track", "Same Artist", "Same Album");
    tag_file(&new_path, "Same Track", "Same Artist", "Same Album");

    completed(scan_folder(&db, &old_root).unwrap());
    completed(scan_folder(&db, &new_root).unwrap());

    assert_ne!(
        row_by_path(db.conn(), &old_path).0,
        row_by_path(db.conn(), &new_path).0
    );
    assert_eq!(
        db.conn()
            .query_row("SELECT count(*) FROM tracks", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        2
    );
}
