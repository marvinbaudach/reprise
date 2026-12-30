use super::*;

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_edited_metadata_ignores_an_unedited_bar_track() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let test_root = tempfile::tempdir().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    crate::test_db::connection(&conn)
        .execute(
            "INSERT INTO tracks (id, path, title, artist, duration_ms, added_at) \
             VALUES (7, '/music/restored.flac', 'Restored', 'Artist', 120000, 0)",
            [],
        )
        .unwrap();
    let controller = controller_with_db(test_root.path(), conn, Box::new(SilentPlayback));
    controller.set_random_start_chooser_for_test(|_| Err(rusqlite::Error::InvalidQuery));
    controller.restore_session_queue(
        QueueSnapshot {
            ids: vec![7],
            order: vec![0],
            position: Some(0),
            repeat: Repeat::Off,
            shuffled: false,
        },
        UpNextQueue::default(),
        None,
        Some(crate::ui::playback::play_origin::PlayOrigin::library()),
    );

    crate::test_db::connection(&controller.conn)
        .execute(
            "UPDATE tracks SET title = 'Edited elsewhere' WHERE id = 7",
            [],
        )
        .unwrap();

    controller.refresh_edited_metadata(&[99]);

    assert_eq!(controller.bar.title_label.text(), "Restored");
}
