use super::*;
use reprise_core::db::Db;
use reprise_core::device_sync::settings::{
    load_device_playlists, load_or_create_settings, upsert_device_file, upsert_device_playlist,
};
use reprise_core::device_sync::{
    DeviceFileRecord, DevicePlaylistRecord, MirrorBlocker, StorageProjectionState, TransferProfile,
};

struct FailingCopyBackend {
    device: DeviceDescriptor,
    failed_relative_target: String,
    playlist_writes: Rc<Cell<usize>>,
    playlist_contents: Rc<RefCell<Vec<Vec<u8>>>>,
}

impl DeviceBackend for FailingCopyBackend {
    fn devices(&self) -> Vec<DeviceDescriptor> {
        vec![self.device.clone()]
    }

    fn subscribe_devices(&self, _callback: Rc<dyn Fn(Vec<DeviceDescriptor>)>) {}

    fn inspect(
        &self,
        _root_uri: String,
        _target: reprise_core::device_sync::SyncTarget,
    ) -> TestFuture<DeviceStorageInspection> {
        Box::pin(async {
            Ok(DeviceStorageInspection {
                snapshot: DeviceStorageSnapshot {
                    free_bytes: Some(1_000_000),
                    total_bytes: Some(2_000_000),
                    ..Default::default()
                },
                managed_files: Vec::new(),
                ..DeviceStorageInspection::default()
            })
        })
    }

    fn replace_track(
        &self,
        _device_id: String,
        _root_uri: String,
        _target_path: String,
        _storage_id: Option<reprise_core::device_sync::StorageId>,
        _source_path: PathBuf,
        relative_target: String,
        _expected_size: u64,
        _cancellable: gio::Cancellable,
        _progress: Rc<dyn Fn(u64, u64)>,
    ) -> TestFuture<CopyOutcome> {
        let should_fail = relative_target == self.failed_relative_target;
        Box::pin(async move {
            if should_fail {
                Err("injected copy failure".into())
            } else {
                Ok(CopyOutcome::Copied {
                    relative_path: relative_target,
                })
            }
        })
    }

    fn replace_playlist(
        &self,
        _device_id: String,
        _root_uri: String,
        _target_path: String,
        _storage_id: Option<reprise_core::device_sync::StorageId>,
        _name: String,
        contents: Vec<u8>,
    ) -> TestFuture<()> {
        let playlist_writes = self.playlist_writes.clone();
        let playlist_contents = self.playlist_contents.clone();
        Box::pin(async move {
            playlist_writes.set(playlist_writes.get() + 1);
            playlist_contents.borrow_mut().push(contents);
            Ok(())
        })
    }
}

fn add_playlist(conn: &Rc<Db>, id: i64, name: &str, track_ids: &[i64]) {
    crate::test_db::connection(conn.as_ref())
        .execute(
            "INSERT INTO playlists (id, name, position) VALUES (?1, ?2, ?3)",
            rusqlite::params![id, name, id],
        )
        .unwrap();
    for (position, track_id) in track_ids.iter().enumerate() {
        crate::test_db::connection(conn.as_ref())
            .execute(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                rusqlite::params![id, track_id, position as i64],
            )
            .unwrap();
    }
}

fn save_sources(conn: &Rc<Db>, device_id: &str, sources: Vec<SelectionSource>) {
    save_settings(
        conn,
        &DeviceSettings {
            device_serial: device_id.into(),
            device_name: format!("Phone {device_id}"),
            selection: DeviceSelection::Sources(sources),
            profile: TransferProfile::default(),
            opus_bitrate: 0,
            remove_deleted: true,
            // `MTP-30`: these tests drive `sync_now` manually and must not
            // race an automatic start on connect.
            sync_automatically: false,
        },
    )
    .unwrap();
}

fn register_inventoried_track(conn: &Db, temp: &tempfile::TempDir, track_id: i64) {
    let source_path = temp.path().join(format!("{track_id}.flac"));
    let metadata = std::fs::metadata(&source_path).unwrap();
    let source_mtime = metadata
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    upsert_device_file(
        conn,
        &DeviceFileRecord {
            device_serial: "a".into(),
            track_id,
            source_path: source_path.to_string_lossy().into_owned(),
            source_size: metadata.len(),
            source_mtime,
            device_path: format!("Artist/Unknown Album/00 Track {track_id}.opus"),
            device_size: 100,
            profile_fingerprint: "opus-vbr-160-v1".into(),
            pinned: false,
        },
    )
    .unwrap();
}

#[test]
fn mtp_52_successful_runtime_scan_marks_missing_inventoried_track_for_copy() {
    run(async {
        let (temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        register_inventoried_track(&conn, &temp, 1);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));

        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;

        assert_eq!(runtime.devices()[0].page.changes.additions, 1);
    });
}

#[test]
fn compact_page_projects_profile_playlist_sizes_deduplicated_delta_and_storage() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1, 2, 1]);
        add_playlist(&conn, 11, "Mix", &[2, 3]);
        save_sources(
            &conn,
            "a",
            vec![SelectionSource::Playlist(10), SelectionSource::Playlist(11)],
        );
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        let page = runtime.devices().remove(0).page;
        assert_eq!(page.profile_options, TransferProfile::ALL);
        assert_eq!(page.profile, TransferProfile::Opus160);
        assert_eq!(page.unique_track_count, 3);
        assert_eq!(page.target_bytes, 256_908);
        assert_eq!(page.changes.additions, 3);
        assert_eq!(page.changes.replacements, 0);
        assert_eq!(page.changes.removals, 0);
        assert_eq!(page.changes.transfer_bytes, 256_908);
        assert_eq!(page.storage.state, StorageProjectionState::Fits);
        assert_eq!(
            page.storage
                .after_sync
                .as_ref()
                .and_then(|composition| composition.free_bytes),
            Some(743_092)
        );
        assert_eq!(
            page.playlists
                .iter()
                .filter(|row| row.selected)
                .map(|row| (
                    row.name.as_deref(),
                    row.selected,
                    row.entry_count,
                    row.unique_track_count,
                    row.target_bytes,
                ))
                .collect::<Vec<_>>(),
            [
                (Some("Mix"), true, 2, 2, 171_272),
                (Some("Road"), true, 3, 2, 171_272),
            ]
        );
        assert!(page
            .playlists
            .iter()
            .any(|row| row.smart && row.name.as_deref() == Some("Recently Added")));
        assert!(page.controls.editable);
        assert!(page.controls.can_start);
        assert!(!page.controls.can_cancel);
    });
}

#[test]
fn mtp_14_playlists_are_selectable_while_device_storage_is_still_being_checked() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1, 2]);
        save_sources(&conn, "a", Vec::new());
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let (inspection_started, release_inspection) = backend.gate_next_inspection();

        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        inspection_started.recv().await.unwrap();

        let device = runtime.devices().remove(0);
        assert_eq!(device.sync_phase, PlannedSyncPhase::ComputingDelta);
        assert_eq!(
            device
                .page
                .playlists
                .iter()
                .map(|row| row.name.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("Recently Added"),
                Some("Recently Played"),
                Some("Road"),
                Some("Top Rated")
            ]
        );
        assert!(device.page.controls.editable);
        assert!(!device.page.controls.can_start);

        release_inspection.send(()).await.unwrap();
    });
}

#[test]
fn library_playlist_deletion_refreshes_the_connected_device_projection() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1, 2]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;

        assert!(runtime.devices()[0]
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));
        assert!(reprise_core::library::playlists::delete(&conn, 10, "Road").unwrap());

        runtime.library_playlists_changed();

        assert!(!runtime.devices()[0]
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));
        assert_eq!(
            load_or_create_settings(&conn, "a", "Phone a")
                .unwrap()
                .selection,
            DeviceSelection::Sources(Vec::new())
        );
    });
}

#[test]
fn nav_24_a_deleted_smart_playlist_leaves_an_idle_devices_selection() {
    run(async {
        let (_temp, conn) = fixture();
        let id = reprise_core::library::playlists::create_smart(
            &conn, "Mine", "[]", "title", "asc", None,
        )
        .unwrap();
        save_sources(&conn, "a", vec![SelectionSource::Smart(id)]);
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;
        assert!(reprise_core::library::playlists::delete_smart(&conn, id, "Mine").unwrap());

        runtime.library_playlists_changed();

        assert_eq!(
            load_or_create_settings(&conn, "a", "Phone a")
                .unwrap()
                .selection,
            DeviceSelection::Sources(Vec::new())
        );
    });
}

#[test]
fn library_playlist_deletion_prunes_an_unplugged_devices_saved_selection() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1, 2]);
        save_sources(&conn, "remembered", vec![SelectionSource::Playlist(10)]);
        let runtime =
            DeviceSyncRuntime::with_backend(&conn, Rc::new(FakeBackend::new(Vec::new(), 1)));

        assert!(runtime.devices()[0]
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));
        assert!(reprise_core::library::playlists::delete(&conn, 10, "Road").unwrap());

        runtime.library_playlists_changed();

        assert!(!runtime.devices()[0]
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));
        assert_eq!(
            load_or_create_settings(&conn, "remembered", "Remembered phone")
                .unwrap()
                .selection,
            DeviceSelection::Sources(Vec::new())
        );
    });
}

#[test]
fn every_library_playlist_mutation_reprojects_connected_device_rows() {
    run(async {
        let (_temp, conn) = fixture();
        save_sources(&conn, "a", Vec::new());
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;

        let playlist_id = reprise_core::library::playlists::create(&conn, "Road").unwrap();
        runtime.library_playlists_changed();
        assert_eq!(
            runtime.devices()[0]
                .page
                .playlists
                .iter()
                .find(|row| row.source == SelectionSource::Playlist(playlist_id))
                .and_then(|row| row.name.as_deref()),
            Some("Road")
        );

        reprise_core::library::playlists::rename(&conn, playlist_id, "Travel").unwrap();
        runtime.library_playlists_changed();
        assert_eq!(
            runtime.devices()[0]
                .page
                .playlists
                .iter()
                .find(|row| row.source == SelectionSource::Playlist(playlist_id))
                .and_then(|row| row.name.as_deref()),
            Some("Travel")
        );

        reprise_core::library::playlist_membership::add_unique_tracks(&conn, playlist_id, &[1, 2])
            .unwrap();
        runtime.library_playlists_changed();
        assert_eq!(
            runtime.devices()[0]
                .page
                .playlists
                .iter()
                .find(|row| row.source == SelectionSource::Playlist(playlist_id))
                .map(|row| row.entry_count),
            Some(2)
        );

        assert!(reprise_core::library::playlists::delete(&conn, playlist_id, "Travel").unwrap());
        runtime.library_playlists_changed();
        assert!(!runtime.devices()[0]
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(playlist_id)));
    });
}

#[test]
fn library_playlist_changes_refresh_idle_devices_without_disturbing_an_active_sync() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        save_sources(&conn, "b", vec![SelectionSource::Playlist(10)]);
        let backend = Rc::new(FakeBackend::new(
            vec![descriptor("a", true), descriptor("b", true)],
            1,
        ));
        let (started, releases) = backend.gate_copies(&["a"]);
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        settle().await;
        runtime.sync_now("a").unwrap();
        assert_eq!(started.recv().await.unwrap(), "a");

        assert!(reprise_core::library::playlists::delete(&conn, 10, "Road").unwrap());
        runtime.library_playlists_changed();

        let devices = runtime.devices();
        let active = devices.iter().find(|device| device.id == "a").unwrap();
        let idle = devices.iter().find(|device| device.id == "b").unwrap();
        assert!(active
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));
        assert!(!idle
            .page
            .playlists
            .iter()
            .any(|row| row.source == SelectionSource::Playlist(10)));

        runtime.cancel_current("a");
        releases["a"].send(()).await.unwrap();
        settle().await;
    });
}

#[test]
fn profile_and_playlist_changes_persist_and_recompute_the_page_immediately() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1, 2]);
        add_playlist(&conn, 11, "Mix", &[2, 3]);
        save_sources(
            &conn,
            "a",
            vec![SelectionSource::Playlist(10), SelectionSource::Playlist(11)],
        );
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime
            .set_transfer_profile("a", TransferProfile::Original)
            .unwrap();
        let page = runtime.devices().remove(0).page;
        assert_eq!(page.profile, TransferProfile::Original);
        assert_eq!(page.target_bytes, 300);

        runtime
            .set_playlist_selected("a", SelectionSource::Playlist(11), false)
            .unwrap();
        let page = runtime.devices().remove(0).page;
        assert_eq!(page.unique_track_count, 2);
        assert_eq!(page.target_bytes, 200);
        assert!(
            !page
                .playlists
                .iter()
                .find(|row| row.source == SelectionSource::Playlist(11))
                .unwrap()
                .selected
        );

        let persisted = load_or_create_settings(&conn, "a", "Phone a").unwrap();
        assert_eq!(persisted.profile, TransferProfile::Original);
        assert_eq!(
            persisted.selection,
            DeviceSelection::Sources(vec![SelectionSource::Playlist(10)])
        );
    });
}

#[test]
fn mtp_16_transfer_profile_survives_runtime_recreation_for_the_same_device() {
    run(async {
        let temp = tempfile::tempdir().unwrap();
        let database = temp.path().join("reprise.db");
        {
            let conn = Rc::new(Db::open_migrated(Some(&database)).unwrap());
            let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
            let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
            gtk4::glib::timeout_future(Duration::from_millis(2)).await;

            runtime
                .set_transfer_profile("a", TransferProfile::Original)
                .unwrap();
            assert_eq!(runtime.devices()[0].page.profile, TransferProfile::Original);
        }

        let conn = Rc::new(Db::open_migrated(Some(&database)).unwrap());
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        let restored = runtime.devices().remove(0);
        assert_eq!(restored.settings.profile, TransferProfile::Original);
        assert_eq!(restored.page.profile, TransferProfile::Original);
    });
}

#[test]
fn missing_or_empty_selected_playlists_block_start_without_planning_deletions() {
    run(async {
        let (_temp, conn) = fixture();
        save_sources(&conn, "a", vec![SelectionSource::Playlist(99)]);
        upsert_device_file(
            &conn,
            &DeviceFileRecord {
                device_serial: "a".into(),
                track_id: 1,
                source_path: "/old/one.flac".into(),
                source_size: 100,
                source_mtime: 1,
                device_path: "Old/One.mp3".into(),
                device_size: 100,
                profile_fingerprint: "legacy-v1".into(),
                pinned: true,
            },
        )
        .unwrap();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        let page = runtime.devices().remove(0).page;
        assert_eq!(
            page.blockers,
            [MirrorBlocker::MissingPlaylist(SelectionSource::Playlist(
                99
            ))]
        );
        assert_eq!(page.changes.removals, 0);
        assert!(!page.controls.can_start);
        assert!(matches!(
            runtime.sync_now("a"),
            Err(SyncStartError::Planning(_))
        ));
        assert!(backend.state.deleted.borrow().is_empty());

        runtime
            .set_playlist_selected("a", SelectionSource::Playlist(99), false)
            .unwrap();
        let page = runtime.devices().remove(0).page;
        assert_eq!(page.blockers, [MirrorBlocker::NoPlaylistsSelected]);
        assert_eq!(page.changes.removals, 0);
        assert!(!page.controls.can_start);
    });
}

#[test]
fn unavailable_selected_tracks_are_retained_and_written_to_the_playlist() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Offline", &[1]);
        crate::test_db::connection(&conn)
            .execute(
                "UPDATE tracks SET missing_since = 1, missing_reason = 'unmounted' WHERE id = 1",
                [],
            )
            .unwrap();
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        upsert_device_file(
            &conn,
            &DeviceFileRecord {
                device_serial: "a".into(),
                track_id: 1,
                source_path: "/library/one.flac".into(),
                source_size: 100,
                source_mtime: 1,
                device_path: "Artist/Album/01 Track 1.mp3".into(),
                device_size: 100,
                profile_fingerprint: "mp3-cbr-256-v1".into(),
                pinned: false,
            },
        )
        .unwrap();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        let page = runtime.devices().remove(0).page;
        assert_eq!(page.playlists[0].unavailable_count, 1);
        assert_eq!(page.changes.retained_unavailable, 1);
        assert_eq!(page.changes.removals, 0);
        assert_eq!(page.target_bytes, 100);
        assert!(page.controls.can_start);

        runtime.sync_now("a").unwrap();
        settle().await;

        assert!(backend.state.deleted.borrow().is_empty());
        assert!(backend.state.copy_order.borrow().is_empty());
        let playlists = backend.state.playlists.borrow();
        assert_eq!(playlists.len(), 1);
        assert!(String::from_utf8_lossy(&playlists[0].2).contains("Artist/Album/01 Track 1.mp3"));
    });
}

#[test]
fn deleted_library_rows_are_removed_instead_of_being_retained_as_unavailable() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1]);
        crate::test_db::connection(&conn)
            .execute("UPDATE tracks SET removed_at = 1 WHERE id = 1", [])
            .unwrap();
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        upsert_device_file(
            &conn,
            &DeviceFileRecord {
                device_serial: "a".into(),
                track_id: 1,
                source_path: "/library/one.flac".into(),
                source_size: 100,
                source_mtime: 1,
                device_path: "Artist/Album/01 Track 1.mp3".into(),
                device_size: 100,
                profile_fingerprint: "mp3-cbr-256-v1".into(),
                pinned: false,
            },
        )
        .unwrap();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        let page = runtime.devices().remove(0).page;
        assert_eq!(page.changes.retained_unavailable, 0);
        assert_eq!(page.changes.removals, 1);

        runtime.sync_now("a").unwrap();
        settle().await;

        // No `.lrc` alongside: `LYR-7` leaves it alone. The analysis extension
        // is Reprise-owned, so it follows the removed audio unconditionally.
        assert_eq!(
            backend.state.deleted.borrow().as_slice(),
            [
                "Artist/Album/01 Track 1.mp3",
                "Artist/Album/01 Track 1.reprise-analysis"
            ]
        );
    });
}

#[test]
fn successful_playlist_rename_writes_inventory_before_removing_the_old_m3u() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Renamed Road", &[1]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        upsert_device_playlist(
            &conn,
            &DevicePlaylistRecord {
                device_serial: "a".into(),
                source: SelectionSource::Playlist(10),
                source_name: "Old Road".into(),
                device_path: "Old Road.m3u8".into(),
                last_synced_at: None,
            },
        )
        .unwrap();
        let backend = Rc::new(FakeBackend::new(vec![descriptor("a", true)], 1));
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend.clone());
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        settle().await;

        assert!(backend
            .state
            .playlists
            .borrow()
            .iter()
            .any(|(_, name, _)| name == "Renamed Road"));
        assert!(backend
            .state
            .deleted
            .borrow()
            .iter()
            .any(|path| path == "Old Road.m3u8"));
        let inventory = load_device_playlists(&conn, "a").unwrap();
        assert_eq!(inventory.len(), 1);
        assert_eq!(inventory[0].source_name, "Renamed Road");
        assert_eq!(inventory[0].device_path, "Renamed Road.m3u8");
    });
}

#[test]
fn a_failed_track_copy_publishes_the_playlist_without_dead_new_paths() {
    run(async {
        let (temp, conn) = fixture();
        for track_id in [1, 2] {
            let mp3 = temp.path().join(format!("copy-{track_id}.mp3"));
            std::fs::write(&mp3, vec![track_id as u8; 100]).unwrap();
            crate::test_db::connection(&conn)
                .execute(
                    "UPDATE tracks SET path = ?1, bitrate_kbps = 128 WHERE id = ?2",
                    rusqlite::params![mp3.to_string_lossy().as_ref(), track_id],
                )
                .unwrap();
        }
        add_playlist(&conn, 10, "Road", &[1, 2]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        let playlist_writes = Rc::new(Cell::new(0));
        let playlist_contents = Rc::new(RefCell::new(Vec::new()));
        let backend = Rc::new(FailingCopyBackend {
            device: descriptor("a", true),
            failed_relative_target: "Artist/Unknown Album/00 Track 1.mp3".into(),
            playlist_writes: playlist_writes.clone(),
            playlist_contents: playlist_contents.clone(),
        });
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        settle().await;

        assert_eq!(playlist_writes.get(), 1);
        let writes = playlist_contents.borrow();
        let contents = String::from_utf8(writes[0].clone()).unwrap();
        assert!(
            !contents.contains("Track 1.mp3"),
            "the published playlist must not name the track that failed to copy: {contents}"
        );
        assert!(
            contents.contains("Track 2.mp3"),
            "the successfully copied entry must survive the re-render: {contents}"
        );
        assert!(runtime.devices()[0].sync_error.is_some());
    });
}

#[test]
fn mtp_48_active_device_offers_cancel_while_the_inert_device_offers_no_sync_action() {
    run(async {
        let (_temp, conn) = fixture();
        add_playlist(&conn, 10, "Road", &[1]);
        save_sources(&conn, "a", vec![SelectionSource::Playlist(10)]);
        save_sources(&conn, "b", vec![SelectionSource::Playlist(10)]);
        let backend = Rc::new(FakeBackend::new(
            vec![descriptor("a", true), descriptor("b", true)],
            0,
        ));
        let (started, releases) = backend.gate_copies(&["a"]);
        let runtime = DeviceSyncRuntime::with_backend(&conn, backend);
        gtk4::glib::timeout_future(Duration::from_millis(2)).await;

        runtime.sync_now("a").unwrap();
        assert_eq!(started.recv().await.unwrap(), "a");
        let devices = runtime.devices();
        let a = devices.iter().find(|device| device.id == "a").unwrap();
        let b = devices.iter().find(|device| device.id == "b").unwrap();
        assert!(!a.page.controls.editable);
        assert!(!a.page.controls.can_start);
        assert!(a.page.controls.can_cancel);
        assert!(b.page.controls.editable);
        assert!(!b.page.controls.can_start);
        assert!(!b.page.controls.can_cancel);
        assert!(!b.page.controls.can_eject);

        runtime.cancel_current("a");
        releases["a"].send(()).await.unwrap();
        settle().await;
    });
}
