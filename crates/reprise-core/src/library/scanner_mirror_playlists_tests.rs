//! MTP-72: the desktop's playlists on the phone.

use super::scan_tests::Phone;
use crate::device_sync::track_metadata_list::FILE_NAME;
use crate::library::playlists;
use crate::library::scanner::tests::completed;

fn mirrored_ids(phone: &Phone) -> Vec<(i64, String, Option<String>)> {
    phone
        .db
        .conn()
        .prepare("SELECT id, name, mirror_path FROM playlists ORDER BY position")
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn mirror_with_two_tracks() -> Phone {
    let phone = Phone::new();
    phone.mirrored("one.flac", "One");
    phone.mirrored("two.flac", "Two");
    phone.write_list(&[("one.flac", 0, 0), ("two.flac", 0, 0)]);
    phone
}

#[test]
fn mtp_72_a_mirror_playlist_appears_as_a_desktop_owned_playlist() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["two.flac", "one.flac", "two.flac"]);

    completed(phone.follow());

    let listed = mirrored_ids(&phone);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].1, "Road Mix");
    assert_eq!(listed[0].2.as_deref(), Some("Road Mix.m3u8"));
    assert_eq!(
        playlists::track_ids(&phone.db, listed[0].0).unwrap(),
        [phone.id_of("Two"), phone.id_of("One"), phone.id_of("Two")]
    );
}

#[test]
fn mtp_72_a_changed_file_replaces_the_entries_and_keeps_the_playlist() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac", "two.flac"]);
    completed(phone.follow());
    let id = mirrored_ids(&phone)[0].0;

    phone.write_playlist("Road Mix.m3u8", &["two.flac"]);
    completed(phone.follow());

    assert_eq!(mirrored_ids(&phone)[0].0, id, "a playlist keeps its id");
    assert_eq!(
        playlists::track_ids(&phone.db, id).unwrap(),
        [phone.id_of("Two")]
    );
}

#[test]
fn mtp_72_a_removed_file_removes_its_playlist() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac"]);
    phone.write_playlist("Quiet.m3u8", &["two.flac"]);
    completed(phone.follow());
    assert_eq!(mirrored_ids(&phone).len(), 2);

    std::fs::remove_file(phone.mirror_dir().join("Road Mix.m3u8")).unwrap();
    completed(phone.follow());

    let listed = mirrored_ids(&phone);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].1, "Quiet");
    let positions: Vec<i64> = phone
        .db
        .conn()
        .prepare("SELECT position FROM playlists")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(positions, [0]);
}

#[test]
fn mtp_72_an_entry_no_mirror_track_matches_is_skipped() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist(
        "Road Mix.m3u8",
        &["one.flac", "gone.flac", "../Own/mine.flac", "/abs/x.flac"],
    );

    completed(phone.follow());

    assert_eq!(
        playlists::track_ids(&phone.db, mirrored_ids(&phone)[0].0).unwrap(),
        [phone.id_of("One")]
    );
}

#[test]
fn mtp_72_a_phone_made_playlist_is_never_touched_by_the_replace() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac"]);
    let mine = playlists::create(&phone.db, "Mine").unwrap();
    completed(phone.follow());
    let own_track = phone.id_of("One");
    playlists::add_tracks(&phone.db, mine, &[own_track]).unwrap();

    std::fs::remove_file(phone.mirror_dir().join("Road Mix.m3u8")).unwrap();
    completed(phone.follow());

    let listed = mirrored_ids(&phone);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].0, mine);
    assert_eq!(listed[0].2, None);
    assert_eq!(playlists::track_ids(&phone.db, mine).unwrap(), [own_track]);
}

#[test]
fn mtp_72_a_mirror_no_longer_followed_takes_its_playlists_with_it() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac"]);
    phone.write_playlist("Quiet.m3u8", &["two.flac"]);
    let mine = playlists::create(&phone.db, "Mine").unwrap();
    completed(phone.follow());
    assert_eq!(mirrored_ids(&phone).len(), 3);

    // The mirror's list is gone, so the tree no longer holds a mirror.
    std::fs::remove_file(phone.mirror_dir().join(FILE_NAME)).unwrap();
    completed(phone.follow());

    let listed = mirrored_ids(&phone);
    assert_eq!(listed.len(), 1, "only the phone-made playlist is left");
    assert_eq!(listed[0].0, mine);
    assert_eq!(listed[0].2, None);
    assert_eq!(listed[0].1, "Mine");
    let positions: Vec<i64> = phone
        .db
        .conn()
        .prepare("SELECT position FROM playlists")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(positions, [0], "the positions close up after the delete");
}

#[test]
fn mtp_72_a_scan_that_follows_no_mirror_keeps_the_desktop_playlists() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac"]);
    completed(phone.follow());

    phone.scan_whole_tree();

    assert_eq!(mirrored_ids(&phone).len(), 1);
}

#[test]
fn mtp_72_an_unreadable_file_keeps_its_playlist_for_the_next_scan() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac"]);
    completed(phone.follow());
    let id = mirrored_ids(&phone)[0].0;

    // Listed by name, impossible to read.
    let file = phone.mirror_dir().join("Road Mix.m3u8");
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o000)).unwrap();
    completed(phone.follow());
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();

    assert_eq!(mirrored_ids(&phone)[0].0, id);
    assert_eq!(
        playlists::track_ids(&phone.db, id).unwrap(),
        [phone.id_of("One")]
    );
}

#[test]
fn mtp_72_an_unchanged_playlist_writes_no_change() {
    let phone = mirror_with_two_tracks();
    phone.write_playlist("Road Mix.m3u8", &["one.flac", "two.flac"]);
    completed(phone.follow());
    let events = |phone: &Phone| -> i64 {
        phone
            .db
            .conn()
            .query_row(
                "SELECT count(*) FROM change_log WHERE entity = 'playlist'",
                [],
                |row| row.get(0),
            )
            .unwrap()
    };
    let before = events(&phone);

    completed(phone.follow());

    assert_eq!(events(&phone), before);
}
