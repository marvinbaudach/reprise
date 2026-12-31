use super::full_date_test_support::{
    file_contains_date_text, raw_date_audio, raw_recording_date, set_raw_date, YearResolver,
};
use super::*;
use lofty::file::TaggedFileExt;

#[test]
fn doc_5b_apply_then_undo_restores_the_full_date_for_each_audio_format() {
    for extension in ["mp3", "flac", "ogg", "opus", "m4a", "aac", "wav"] {
        let dir = tempfile::tempdir().unwrap();
        let path = raw_date_audio(dir.path(), extension, "1999-05-06");
        let before = raw_recording_date(&path);
        assert_eq!(before.as_deref(), Some("1999-05-06"), "{extension} input");
        let db = crate::db::Db::open_in_memory().unwrap();
        crate::online_sources::set_enabled(&db, true).unwrap();
        crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
        let mut resolver = YearResolver {
            current: DoctorValue::Year(1999),
            proposed: DoctorValue::Year(1997),
            calls: 0,
        };
        let request = DoctorScanRequest {
            scope: DoctorScopeRequest::WholeLibrary,
            options: DoctorScanOptions {
                remote_enabled: true,
            },
        };
        let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
            .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
                ScanControl::Continue
            })
            .unwrap()
        else {
            panic!("expected scan for {extension}");
        };
        let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
        assert_eq!(session.rows().len(), 1, "{extension} review row");
        let applied = LibraryDoctor::new(&db)
            .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
            .unwrap();
        assert_eq!(applied.updated_tracks, 1, "{extension} Apply");
        assert_eq!(
            raw_recording_date(&path).as_deref(),
            Some("1997"),
            "{extension} Apply date"
        );
        let reverted = LibraryDoctor::new(&db)
            .revert_last_cleanup(|_| DoctorWriteControl::Continue)
            .unwrap();
        assert!(reverted.is_some(), "{extension} Undo");
        assert_eq!(
            raw_recording_date(&path),
            before,
            "{extension} restored raw date"
        );
    }
}

#[test]
fn doc_5b_undo_restores_an_unparsable_vorbis_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "ogg", "2007/05/12");
    let before = raw_recording_date(&path);
    assert_eq!(before.as_deref(), Some("2007/05/12"));
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Empty,
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(applied.updated_tracks, 1);
    let reverted = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap();
    assert!(reverted.is_some());
    assert_eq!(raw_recording_date(&path), before);
}

#[test]
fn doc_5b_undo_with_an_empty_vorbis_date_keeps_other_fields() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "ogg", "");
    let tagged = lofty::read_from_path(&path).unwrap();
    assert_eq!(
        tagged
            .primary_tag()
            .and_then(|tag| tag.get_string(lofty::tag::ItemKey::RecordingDate)),
        Some("")
    );
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Empty,
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let mut scan = scan;
    scan.proposals.push(DoctorProposal {
        track_id: scan.track_ids[0],
        field: DoctorField::Title,
        current: DoctorValue::Text("Track".into()),
        proposed: DoctorValue::Text("Changed".into()),
        source: ProposalSource::Local,
        confidence: 100,
        preselected: false,
        reverted: false,
        never_preselect: false,
        problem_class: ProblemClass::CasingWhitespace,
        resolved_release_mbid: None,
        evidence: Vec::new(),
        local_fallback: None,
    });
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(applied.updated_tracks, 1);
    assert_eq!(
        crate::library::tag_edit::read_editable_tags(&path)
            .unwrap()
            .title,
        "Changed"
    );
    let reverted = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(reverted.unwrap().reverted_tracks, 1);
    assert_eq!(raw_recording_date(&path), None);
    let tags = crate::library::tag_edit::read_editable_tags(&path).unwrap();
    assert_eq!(
        (
            tags.title.as_str(),
            tags.artist.as_str(),
            tags.album.as_str()
        ),
        ("Track", "Artist", "Album")
    );
}

#[test]
fn doc_5a_apply_from_a_stored_year_scan_accepts_the_same_full_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    set_raw_date(&path, "1999-05-06");

    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();

    assert_eq!(applied.updated_tracks, 1);
    assert_eq!(applied.conflict_tracks, 0);
}

#[test]
fn doc_5b_undo_conflicts_when_only_the_applied_dates_month_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(applied.updated_tracks, 1);
    set_raw_date(&path, "1997-06");

    let reverted = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();

    assert_eq!(reverted.conflict_tracks, 1);
    assert_eq!(
        crate::library::tag_mutation::read_tag_field_values(
            &path,
            &[crate::library::tag_mutation::GuardedTagField::Year],
        )
        .unwrap()[0]
            .1
            .as_deref(),
        Some("1997-06")
    );
}

#[test]
fn doc_5a_tag_editor_year_edit_drops_the_old_month_and_day() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999-05-06");

    crate::library::tag_edit::apply_patch_to_file(
        &path,
        &crate::library::tag_edit::TagPatch {
            year: Some(Some(1997)),
            ..crate::library::tag_edit::TagPatch::default()
        },
    )
    .unwrap();

    assert_eq!(
        crate::library::tag_edit::read_editable_tags(&path)
            .unwrap()
            .year,
        Some(1997)
    );
    assert_eq!(raw_recording_date(&path).as_deref(), Some("1997"));
}

#[test]
fn doc_5b_recovery_accepts_the_exact_full_date_after_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let track_id = db
        .conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    let track = DoctorTrackRef {
        track_id,
        path: path.clone(),
        file_mtime: 0,
        file_size: 0,
        device: None,
        inode: None,
    };
    write::prepare_job(
        db.conn(),
        "doctor_revert",
        Some(applied.job_id),
        None,
        &[write::InputChange {
            row_id: None,
            track,
            field: DoctorField::Year,
            expected: DoctorValue::Year(1997),
            proposed: DoctorValue::Text("1999-05-06".into()),
        }],
    )
    .unwrap();
    let (job_id, file_id): (i64, i64) = db
        .conn()
        .query_row(
            "SELECT j.id, f.id FROM tag_write_jobs j JOIN tag_write_job_files f ON f.job_id=j.id              WHERE j.kind='doctor_revert' ORDER BY j.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_jobs SET state='running' WHERE id=?1",
            [job_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_job_files SET state='running' WHERE id=?1",
            [file_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_journal SET outcome='prepared' WHERE file_id=?1",
            [file_id],
        )
        .unwrap();
    set_raw_date(&path, "1999-05-06");

    let recovered = crate::library::tag_write_job::recover_incomplete_tag_write_jobs(&db).unwrap();

    assert!(recovered.iter().any(|job| job.job_id == job_id
        && job.state == crate::library::tag_write_job::RecoveryState::Applied));
}

#[test]
fn doc_5b_recovery_accepts_the_tag_editor_year_after_value() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let track_id = db
        .conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();
    let track = DoctorTrackRef {
        track_id,
        path: path.clone(),
        file_mtime: 0,
        file_size: 0,
        device: None,
        inode: None,
    };
    write::prepare_job(
        db.conn(),
        "tag_editor",
        None,
        None,
        &[write::InputChange {
            row_id: None,
            track,
            field: DoctorField::Year,
            expected: DoctorValue::Year(1999),
            proposed: DoctorValue::Year(999),
        }],
    )
    .unwrap();
    db.conn()
        .execute_batch("DROP TRIGGER tag_write_journal_identity_immutable;")
        .unwrap();
    let (job_id, file_id): (i64, i64) = db
        .conn()
        .query_row(
            "SELECT j.id, f.id FROM tag_write_jobs j JOIN tag_write_job_files f ON f.job_id=j.id ORDER BY j.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_jobs SET state='running' WHERE id=?1",
            [job_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_job_files SET state='running' WHERE id=?1",
            [file_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_journal SET after_value='999', outcome='prepared' WHERE file_id=?1",
            [file_id],
        )
        .unwrap();
    set_raw_date(&path, "0999");

    let recovered = crate::library::tag_write_job::recover_incomplete_tag_write_jobs(&db).unwrap();

    assert!(recovered.iter().any(|job| job.job_id == job_id
        && job.state == crate::library::tag_write_job::RecoveryState::Applied));
}

#[test]
fn doc_5b_recovery_rejects_a_date_matching_only_the_after_year() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1998");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let track_id = db
        .conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get::<_, i64>(0),
        )
        .unwrap();
    write::prepare_job(
        db.conn(),
        "tag_editor",
        None,
        None,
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
            expected: DoctorValue::Year(1998),
            proposed: DoctorValue::Year(1999),
        }],
    )
    .unwrap();
    db.conn()
        .execute_batch("DROP TRIGGER tag_write_journal_identity_immutable;")
        .unwrap();
    let (job_id, file_id): (i64, i64) = db
        .conn()
        .query_row(
            "SELECT j.id, f.id FROM tag_write_jobs j JOIN tag_write_job_files f ON f.job_id=j.id ORDER BY j.id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_jobs SET state='running' WHERE id=?1",
            [job_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_job_files SET state='running' WHERE id=?1",
            [file_id],
        )
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_journal SET outcome='prepared' WHERE file_id=?1",
            [file_id],
        )
        .unwrap();
    set_raw_date(&path, "1999-05-06");

    let recovered = crate::library::tag_write_job::recover_incomplete_tag_write_jobs(&db).unwrap();

    assert!(recovered.iter().any(|job| job.job_id == job_id
        && job.state == crate::library::tag_write_job::RecoveryState::Conflict));
}

#[test]
fn doc_5b_undo_of_a_released_plain_year_before_value_writes_that_year() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan");
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    db.conn()
        .execute_batch("DROP TRIGGER tag_write_journal_identity_immutable;")
        .unwrap();
    db.conn()
        .execute(
            "UPDATE tag_write_journal SET before_value='1999' WHERE field='year' \
             AND file_id IN (SELECT id FROM tag_write_job_files WHERE job_id=?1)",
            [applied.job_id],
        )
        .unwrap();

    let reverted = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();

    assert_eq!(reverted.reverted_tracks, 1);
    assert_eq!(
        crate::library::tag_mutation::read_tag_field_values(
            &path,
            &[crate::library::tag_mutation::GuardedTagField::Year],
        )
        .unwrap()[0]
            .1
            .as_deref(),
        Some("1999")
    );
}

#[test]
fn doc_5b_undo_restores_noncanonical_plain_year_text_exactly() {
    for before in ["999", "+1999", "01999"] {
        let dir = tempfile::tempdir().unwrap();
        let path = raw_date_audio(dir.path(), "ogg", "1999-05-06");
        let db = crate::db::Db::open_in_memory().unwrap();
        crate::online_sources::set_enabled(&db, true).unwrap();
        crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
        let mut resolver = YearResolver {
            current: DoctorValue::Year(1999),
            proposed: DoctorValue::Year(1997),
            calls: 0,
        };
        let request = DoctorScanRequest {
            scope: DoctorScopeRequest::WholeLibrary,
            options: DoctorScanOptions {
                remote_enabled: true,
            },
        };
        let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
            .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
                ScanControl::Continue
            })
            .unwrap()
        else {
            panic!("expected scan")
        };
        let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
        let applied = LibraryDoctor::new(&db)
            .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
            .unwrap();
        db.conn()
            .execute_batch("DROP TRIGGER tag_write_journal_identity_immutable;")
            .unwrap();
        db.conn()
            .execute(
                "UPDATE tag_write_journal SET before_value=?1 WHERE field='year' \
                 AND file_id IN (SELECT id FROM tag_write_job_files WHERE job_id=?2)",
                rusqlite::params![before, applied.job_id],
            )
            .unwrap();

        let reverted = LibraryDoctor::new(&db)
            .revert_last_cleanup(|_| DoctorWriteControl::Continue)
            .unwrap()
            .unwrap();

        assert_eq!(reverted.reverted_tracks, 1, "{before}");
        assert_eq!(raw_recording_date(&path).as_deref(), Some(before));
    }
}

#[test]
fn doc_5b_apply_year_999_then_undo_restores_the_full_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_audio(dir.path(), "ogg", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(999),
        calls: 0,
    };
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let DoctorScanOutcome::Completed(scan) = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    else {
        panic!("expected scan")
    };
    let session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);

    let applied = LibraryDoctor::new(&db)
        .apply_review_plan(&session.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(applied.updated_tracks, 1);
    assert!(file_contains_date_text(&path, "0999"));
    let reverted = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();

    assert_eq!(reverted.reverted_tracks, 1);
    assert_eq!(raw_recording_date(&path).as_deref(), Some("1999-05-06"));
}
