use super::{write, DoctorField, DoctorTrackRef, DoctorValue};
use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use std::path::Path;

#[test]
fn full_date_year_values_decode_only_as_canonical_u16_years() {
    assert_eq!(
        DoctorValue::decode(DoctorField::Year, Some("1999".into())),
        DoctorValue::Year(1999)
    );
    assert_eq!(
        DoctorValue::decode(DoctorField::Year, Some("19990506".into())),
        DoctorValue::Text("19990506".into())
    );
    assert_eq!(
        DoctorValue::decode(DoctorField::Year, Some("0999".into())),
        DoctorValue::Text("0999".into())
    );
    assert_eq!(
        DoctorValue::decode(DoctorField::Year, Some("65536".into())),
        DoctorValue::Text("65536".into())
    );
}

#[test]
fn full_date_apply_accepts_a_legacy_plain_year_guard() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy-year.flac");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac");
    std::fs::copy(source, &path).unwrap();
    let mut tagged = lofty::read_from_path(&path).unwrap();
    tagged
        .primary_tag_mut()
        .unwrap()
        .set_date(lofty::tag::items::Timestamp {
            year: 1999,
            month: Some(5),
            day: Some(6),
            ..lofty::tag::items::Timestamp::default()
        });
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let track_id = db
        .conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get(0),
        )
        .unwrap();
    db.conn()
        .execute(
            "INSERT INTO library_doctor_scans (id, scope_kind, created_at, remote_enabled, checked_tracks, skipped_tracks) \
             VALUES (1, 'selection', 0, 0, 1, 0)",
            [],
        )
        .unwrap();

    write::prepare_job(
        db.conn(),
        "doctor_apply",
        None,
        Some(1),
        &[write::InputChange {
            row_id: None,
            track: DoctorTrackRef {
                track_id,
                path: path.clone(),
                file_mtime: 0,
                file_size: 0,
                device: None,
                inode: None,
            },
            field: DoctorField::Year,
            expected: DoctorValue::Year(1999),
            proposed: DoctorValue::Year(1997),
        }],
    )
    .unwrap();

    let row = db
        .conn()
        .query_row(
            "SELECT before_value, outcome FROM tag_write_journal ORDER BY rowid DESC LIMIT 1",
            [],
            |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, String>(1)?)),
        )
        .unwrap();
    assert_eq!(row, (Some("1999-05-06".into()), "pending".into()));
}
