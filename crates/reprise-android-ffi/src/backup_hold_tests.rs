use reprise_core::db::Db;
use reprise_core::library::settings::set_setting;

use super::acquire_database_backup_hold;
use crate::library_types::DATABASE_FILE_NAME;

const WAIT_MILLIS: u64 = 200;

fn directory_str(directory: &tempfile::TempDir) -> &str {
    directory.path().to_str().unwrap()
}

#[test]
fn the_hold_blocks_a_writer_until_it_is_released() {
    let directory = tempfile::tempdir().unwrap();
    let writer = Db::open_migrated(Some(&directory.path().join(DATABASE_FILE_NAME))).unwrap();
    set_setting(&writer, "probe", "before").unwrap();

    let hold = acquire_database_backup_hold(directory_str(&directory), WAIT_MILLIS)
        .unwrap()
        .unwrap();
    let blocked = set_setting(&writer, "probe", "during");
    assert!(blocked.is_err(), "a write must wait out the hold and fail");

    hold.release().unwrap();
    hold.release().unwrap();
    set_setting(&writer, "probe", "after").unwrap();
}

#[test]
fn a_directory_without_a_database_yields_no_object() {
    let directory = tempfile::tempdir().unwrap();

    let outcome = acquire_database_backup_hold(directory_str(&directory), WAIT_MILLIS).unwrap();

    assert!(outcome.is_none());
}
