//! What happens to a device-sync run that is already in flight: cancellation,
//! stale progress from a superseded run, settings changes mid-run, resuming
//! after a reconnect, and the transfer-rate baseline.
//!
//! Split out of `device_sync_planned_tests.rs` when the dev merge pushed that
//! file past the 800-line gate. Every test drives the recording
//! `FakeBackend`, so none of them needs a phone.

use super::*;

#[test]
fn cancelling_planned_sync_keeps_remaining_delta_without_failure() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1, 2]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 20));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        runtime.cancel_current("a");
        settle().await;

        let device = runtime.devices().remove(0);
        assert_eq!(device.sync_phase, PlannedSyncPhase::Idle);
        assert!(device.last_sync.is_none());
        assert!(device.sync_error.is_none());
        assert_eq!(device.page.changes.additions, 2);
        assert!(backend.state.copy_order.borrow().is_empty());
    });
}

#[test]
fn stale_progress_from_a_cancelled_run_does_not_update_its_replacement() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 40));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        backend.set_devices(&[]);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        backend.set_devices(&[descriptor("a", true)]);
        for _ in 0..100 {
            if backend.state.copy_attempts.get() == 2 {
                break;
            }
            gtk4::glib::timeout_future(Duration::from_millis(1)).await;
        }
        assert_eq!(backend.state.copy_attempts.get(), 2);
        gtk4::glib::timeout_future(Duration::from_millis(10)).await;

        assert!(
            matches!(
                runtime.devices()[0].sync_phase,
                PlannedSyncPhase::Syncing {
                    unit_bytes_done: 50,
                    unit_bytes_total: 100,
                    ..
                }
            ),
            "replacement phase: {:?}",
            runtime.devices()[0].sync_phase
        );
        settle().await;
    });
}

#[test]
fn settings_updates_are_rejected_before_persistence_while_syncing() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 40));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        runtime.sync_now("a").unwrap();

        let mut changed = runtime.devices()[0].settings.clone();
        changed.opus_bitrate = 192;
        let result = runtime.update_settings(changed);

        assert_eq!(result, Err("device synchronization is active".into()));
        assert!(matches!(
            runtime.devices()[0].sync_phase,
            PlannedSyncPhase::Syncing { .. }
        ));
        let persisted =
            reprise_core::device_sync::settings::load_or_create_settings(&conn, "a", "Phone a")
                .unwrap();
        assert_eq!(persisted.opus_bitrate, 0);
        runtime.cancel_current("a");
        settle().await;
    });
}

#[test]
fn mtp_69_the_automatic_sync_switch_is_saved_while_a_sync_is_running() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 40));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        runtime.sync_now("a").unwrap();
        let before = runtime.devices()[0].clone();
        assert!(!before.settings.sync_automatically);
        assert!(matches!(
            before.sync_phase,
            PlannedSyncPhase::Syncing { .. }
        ));

        let result = runtime.set_sync_automatically("a", true);

        assert_eq!(result, Ok(()));
        let after = runtime.devices()[0].clone();
        assert!(after.settings.sync_automatically);
        assert_eq!(after.settings.opus_bitrate, before.settings.opus_bitrate);
        assert_eq!(
            after.settings.remove_deleted,
            before.settings.remove_deleted
        );
        assert!(
            matches!(after.sync_phase, PlannedSyncPhase::Syncing { .. }),
            "the running sync must not be reset: {:?}",
            after.sync_phase
        );
        let persisted =
            reprise_core::device_sync::settings::load_or_create_settings(&conn, "a", "Phone a")
                .unwrap();
        assert!(persisted.sync_automatically);
        runtime.cancel_current("a");
        settle().await;
    });
}

#[test]
fn mtp_69_a_non_rememberable_device_updates_automatic_sync_in_memory_while_busy() {
    run(async {
        let (_temp, conn) = fixture();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", false)], 40));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        let mut settings = runtime.devices()[0].settings.clone();
        settings.selection = DeviceSelection::EntireLibrary;
        runtime.update_settings(settings).unwrap();
        runtime.sync_now("a").unwrap();

        let result = runtime.set_sync_automatically("a", true);

        assert_eq!(result, Ok(()));
        let device = runtime.devices().remove(0);
        assert!(device.settings.sync_automatically);
        assert!(matches!(
            device.sync_phase,
            PlannedSyncPhase::Syncing { .. }
        ));
        let persisted: i64 = crate::test_db::connection(&conn)
            .query_row(
                "SELECT COUNT(*) FROM device_settings WHERE device_serial = 'a'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(persisted, 0);
        runtime.cancel_current("a");
        settle().await;
    });
}

#[test]
fn mtp_69_a_failed_automatic_sync_save_notifies_the_stored_value() {
    run(async {
        let (_temp, conn) = fixture();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 0));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        let notifications = Rc::new(Cell::new(0));
        let _subscription = runtime.subscribe({
            let notifications = notifications.clone();
            Rc::new(move |_| notifications.set(notifications.get() + 1))
        });
        assert_eq!(notifications.get(), 1);
        crate::test_db::connection(&conn)
            .execute("DROP TABLE device_settings", [])
            .unwrap();

        let result = runtime.set_sync_automatically("a", true);

        assert!(result.is_err());
        assert!(!runtime.devices()[0].settings.sync_automatically);
        assert_eq!(notifications.get(), 2);
    });
}

#[test]
fn mtp_69_the_remove_deleted_switch_stays_locked_while_a_sync_is_running() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 40));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        runtime.sync_now("a").unwrap();

        let before = runtime.devices()[0].settings.remove_deleted;

        let result = runtime.set_remove_deleted("a", !before);

        assert_eq!(result, Err("device synchronization is active".into()));
        assert_eq!(runtime.devices()[0].settings.remove_deleted, before);
        runtime.cancel_current("a");
        settle().await;
    });
}

#[test]
fn unrelated_presence_events_do_not_reproject_a_device_mid_transfer() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        disable_auto_start(&conn, "b");
        let backend = Rc::new(FakeBackend::new(
            vec![descriptor("a", true), descriptor("b", true)],
            0,
        ));
        let (started, releases) = backend.gate_copies(&["a"]);
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        settle().await;
        runtime.sync_now("a").unwrap();
        assert_eq!(started.recv().await.unwrap(), "a");

        let before = runtime
            .devices()
            .into_iter()
            .find(|device| device.id == "a")
            .unwrap();
        reprise_core::library::playlist_membership::add_unique_tracks(&conn, 10, &[2]).unwrap();

        backend.set_devices(&[descriptor("a", true)]);

        let after = runtime
            .devices()
            .into_iter()
            .find(|device| device.id == "a")
            .unwrap();
        assert_eq!(after.page, before.page);
        assert_eq!(after.managed_track_count, before.managed_track_count);
        assert_eq!(after.size_on_device_bytes, before.size_on_device_bytes);
        assert_eq!(
            after.verified_managed_track_count,
            before.verified_managed_track_count
        );

        runtime.cancel_current("a");
        releases["a"].send(()).await.unwrap();
        settle().await;
    });
}

#[test]
fn mtp_5_reconnect_resumes_planned_sync_from_the_remaining_delta() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        crate::test_db::connection(&conn)
            .execute(
                "UPDATE tracks SET rating = 5, play_count = 31 WHERE id = 1",
                [],
            )
            .unwrap();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 20));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;
        backend.set_devices(&[]);
        gtk4::glib::timeout_future(Duration::from_millis(30)).await;
        assert!(!runtime.devices()[0].connected);
        assert!(runtime.devices()[0].last_sync.is_none());
        assert_eq!(
            runtime.devices()[0].storage,
            DeviceStorageSnapshot::default(),
            "unplug must clear measurements without losing the resumable run"
        );

        backend.set_devices(&[descriptor("a", true)]);
        settle().await;

        let device = runtime.devices().remove(0);
        assert!(device.connected);
        assert!(device.last_sync.is_some());
        assert_eq!(device.page.changes.additions, 0);
        assert_eq!(device.page.changes.replacements, 0);
        assert_eq!(backend.state.copy_order.borrow().len(), 1);
        let metadata = backend
            .state
            .managed_copy_contents
            .borrow()
            .iter()
            .find(|(_, path, _)| path == reprise_core::device_sync::track_metadata_list::FILE_NAME)
            .map(|(_, _, bytes)| {
                reprise_core::device_sync::track_metadata_list::TrackMetadataList::decode(bytes)
                    .unwrap()
            });
        let metadata = metadata.expect("a resumed listener sync must keep its metadata cargo");
        assert_eq!(metadata.entries.len(), 1);
        assert_eq!(
            (metadata.entries[0].rating, metadata.entries[0].play_count),
            (5, 31)
        );
    });
}

#[test]
fn mtp_60_every_copy_restarts_the_transfer_rate_baseline() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1, 2]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 0));
        let (started, releases) = backend.gate_copies(&["a"]);
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();

        started.recv().await.unwrap();
        let after_first = runtime.devices()[0].bytes_per_second;
        releases["a"].send(()).await.unwrap();

        started.recv().await.unwrap();
        let after_second = runtime.devices()[0].bytes_per_second;
        releases["a"].send(()).await.unwrap();

        assert!(after_first > 0, "the first copy must produce a rate");
        // Progress counts from zero for every track. A baseline left over from
        // the previous track silently discards every smaller sample, and the
        // displayed rate then freezes for the rest of the run.
        assert_ne!(
            after_first, after_second,
            "the second copy must be measured against its own baseline"
        );
        settle().await;
    });
}

#[test]
fn a_last_step_failure_keeps_each_successful_playlists_verified_timestamp() {
    run(async {
        let (_temp, conn) = fixture();
        select_road_playlist(&conn, &[1]);
        crate::test_db::connection(&conn)
            .execute_batch(
                "INSERT INTO playlists (id, name, position) VALUES (11, 'Night', 1);
                 INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (11, 2, 0);",
            )
            .unwrap();
        let mut settings =
            reprise_core::device_sync::settings::load_or_create_settings(&conn, "a", "Phone a")
                .unwrap();
        settings.selection = DeviceSelection::Sources(vec![
            SelectionSource::Playlist(10),
            SelectionSource::Playlist(11),
        ]);
        save_settings(&conn, &settings).unwrap();
        let backend = Rc::new(
            FakeBackend::new(vec![descriptor("a", true)], 1)
                .with_track_metadata_replace_error("injected final-step failure"),
        );
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;

        runtime.sync_now("a").unwrap();
        settle().await;

        assert!(runtime.devices()[0]
            .sync_error
            .as_ref()
            .is_some_and(|error| error.message.contains("injected final-step failure")));
        let playlists =
            reprise_core::device_sync::settings::load_device_playlists(&conn, "a").unwrap();
        assert_eq!(playlists.len(), 2);
        assert!(playlists
            .iter()
            .all(|playlist| playlist.last_synced_at.is_some()));
    });
}

fn save_selection(conn: &Rc<Db>, selection: DeviceSelection) {
    let mut settings =
        reprise_core::device_sync::settings::load_or_create_settings(conn, "a", "Phone a").unwrap();
    settings.selection = selection;
    save_settings(conn, &settings).unwrap();
}

#[test]
fn syncing_everything_to_a_remembered_device_records_its_playlist() {
    run(async {
        let (_temp, conn) = fixture();
        save_selection(&conn, DeviceSelection::EntireLibrary);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        settle().await;

        runtime.sync_now("a").unwrap();
        settle().await;

        let sync_error = runtime.devices()[0].sync_error.clone();
        assert!(sync_error.is_none(), "{sync_error:?}");
        let playlists =
            reprise_core::device_sync::settings::load_device_playlists(&conn, "a").unwrap();
        assert_eq!(playlists.len(), 1);
        assert_eq!(
            playlists[0].source,
            reprise_core::device_sync::EVERYTHING_SOURCE
        );
        assert!(playlists[0].device_path.ends_with("Everything.m3u8"));
        assert!(playlists[0].last_synced_at.is_some());
        assert_eq!(backend.state.playlists.borrow().len(), 1);
    });
}

#[test]
fn deselecting_everything_deletes_its_playlist_file_and_forgets_its_row() {
    run(async {
        let (_temp, conn) = fixture();
        crate::test_db::connection(&conn)
            .execute_batch(
                "INSERT INTO playlists (id, name, position) VALUES (10, 'Road', 0);
                 INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (10, 1, 0);",
            )
            .unwrap();
        save_selection(&conn, DeviceSelection::EntireLibrary);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        settle().await;
        runtime.sync_now("a").unwrap();
        settle().await;
        let first_error = runtime.devices()[0].sync_error.clone();
        assert!(first_error.is_none(), "{first_error:?}");
        let recorded =
            reprise_core::device_sync::settings::load_device_playlists(&conn, "a").unwrap();
        assert!(recorded
            .iter()
            .any(|playlist| playlist.source == reprise_core::device_sync::EVERYTHING_SOURCE));

        // The runtime plans from the settings it holds, so the change goes through it.
        let mut settings =
            reprise_core::device_sync::settings::load_or_create_settings(&conn, "a", "Phone a")
                .unwrap();
        settings.selection = DeviceSelection::Sources(vec![SelectionSource::Playlist(10)]);
        runtime.update_settings(settings).unwrap();
        settle().await;
        runtime.sync_now("a").unwrap();
        settle().await;

        let sync_error = runtime.devices()[0].sync_error.clone();
        assert!(sync_error.is_none(), "{sync_error:?}");
        let playlists =
            reprise_core::device_sync::settings::load_device_playlists(&conn, "a").unwrap();
        assert!(playlists
            .iter()
            .all(|playlist| playlist.source != reprise_core::device_sync::EVERYTHING_SOURCE));
        assert!(playlists
            .iter()
            .any(|playlist| playlist.source == SelectionSource::Playlist(10)));
        assert!(backend
            .state
            .deleted
            .borrow()
            .iter()
            .any(|path| path.ends_with("Everything.m3u8")));
    });
}
