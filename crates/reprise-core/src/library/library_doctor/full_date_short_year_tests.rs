use std::path::Path;

use lofty::file::TaggedFileExt;
use lofty::prelude::*;
use lofty::tag::{ItemKey, Tag, TagType};

use super::full_date_test_support::{
    file_contains_date_text, raw_audio_bytes, raw_date_audio, raw_recording_date, YearResolver,
};
use super::*;

fn scan_and_apply(
    db: &crate::db::Db,
    dir: &Path,
    current: DoctorValue,
    proposed: DoctorValue,
) -> i64 {
    crate::online_sources::set_enabled(db, true).unwrap();
    crate::library::scanner::scan_folder(db, dir).unwrap();
    let mut resolver = YearResolver {
        current,
        proposed,
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan")
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(applied.updated_tracks, 1);
    applied.job_id
}

/// Rewrites one journaled year value into the unpadded text a released version stored.
fn set_journaled_year(db: &crate::db::Db, job_id: i64, column: &str, value: &str) {
    db.conn()
        .execute_batch("DROP TRIGGER tag_write_journal_identity_immutable;")
        .unwrap();
    let changed = db
        .conn()
        .execute(
            &format!(
                "UPDATE tag_write_journal SET {column}=?1 WHERE field='year' \
                 AND file_id IN (SELECT id FROM tag_write_job_files WHERE job_id=?2)"
            ),
            rusqlite::params![value, job_id],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

fn revert(db: &crate::db::Db) {
    let reverted = LibraryDoctor::new(db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();
    assert_eq!(reverted.reverted_tracks, 1);
}

#[test]
fn doc_5b_undo_of_a_released_short_year_keeps_it_readable_in_an_mp3() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "mp3", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    let job_id = scan_and_apply(
        &db,
        dir.path(),
        DoctorValue::Year(1999),
        DoctorValue::Year(1997),
    );
    set_journaled_year(&db, job_id, "before_value", "999");

    revert(&db);

    let tagged = lofty::read_from_path(&path).unwrap();
    assert_eq!(
        tagged
            .primary_tag()
            .and_then(Accessor::date)
            .map(|date| date.year),
        Some(999)
    );
}

#[test]
fn doc_5b_undo_keeps_a_short_year_in_an_id3v1_only_mp3() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("id3v1-only.mp3");
    std::fs::write(&path, raw_audio_bytes("mp3")).unwrap();
    let mut tag = Tag::new(TagType::Id3v1);
    tag.set_title("Track".into());
    tag.set_artist("Artist".into());
    tag.set_album("Album".into());
    tag.insert_text(ItemKey::Year, "999".into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    // The 4-byte year field sits 93 bytes into the trailing 128-byte ID3v1 block.
    let year_bytes = || {
        let bytes = std::fs::read(&path).unwrap();
        bytes[bytes.len() - 35..bytes.len() - 31].to_vec()
    };
    assert_eq!(year_bytes(), b"0999");
    assert!(lofty::read_from_path(&path)
        .unwrap()
        .primary_tag()
        .is_none());
    let db = crate::db::Db::open_in_memory().unwrap();
    scan_and_apply(&db, dir.path(), DoctorValue::Empty, DoctorValue::Year(1997));
    assert_eq!(year_bytes(), b"1997");

    revert(&db);

    assert_eq!(year_bytes(), b"0999");
    let tagged = lofty::read_from_path(&path).unwrap();
    assert!(tagged.primary_tag().is_none());
    assert_eq!(
        tagged
            .first_tag()
            .and_then(|tag| tag.get_string(ItemKey::Year)),
        Some("999")
    );
}

#[test]
fn doc_5b_undo_accepts_a_released_unpadded_after_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "ogg", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    let job_id = scan_and_apply(
        &db,
        dir.path(),
        DoctorValue::Year(1999),
        DoctorValue::Year(999),
    );
    set_journaled_year(&db, job_id, "after_value", "999");
    assert!(file_contains_date_text(&path, "0999"));

    revert(&db);

    assert_eq!(raw_recording_date(&path).as_deref(), Some("1999-05-06"));
}
