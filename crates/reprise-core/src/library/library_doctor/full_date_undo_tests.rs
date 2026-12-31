use super::full_date_test_support::{raw_date_flac, set_raw_date, YearResolver};
use super::*;

#[test]
fn doc_5b_undo_snapshot_parses_the_restored_vorbis_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "unparsable-date.flac", "05/06/1999");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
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
        panic!("scan must complete")
    };
    let review = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    assert_eq!(
        LibraryDoctor::new(&db)
            .apply_review_plan(&review.freeze_plan(), |_| DoctorWriteControl::Continue)
            .unwrap()
            .updated_tracks,
        1
    );
    assert_eq!(
        LibraryDoctor::new(&db)
            .revert_last_cleanup(|_| DoctorWriteControl::Continue)
            .unwrap()
            .unwrap()
            .reverted_tracks,
        1
    );

    let year: Option<i64> = db
        .conn()
        .query_row(
            "SELECT year FROM library_doctor_scan_tracks WHERE scan_id=?1 AND track_id=?2",
            rusqlite::params![scan.id, scan.tracks[0].reference.track_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(year, None);
}

#[test]
fn doc_5a_review_shows_the_fresh_raw_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "review.flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };

    let scan = match LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap()
    {
        DoctorScanOutcome::Completed(scan) => scan,
        outcome => panic!("expected a completed scan, got {outcome:?}"),
    };

    let review = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    assert_eq!(
        review.rows()[0].current,
        DoctorValue::Text("1999-05-06".into())
    );
}

#[test]
fn doc_5a_reused_proposal_with_matching_date_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "reused-date.flac", "1998");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1998),
        proposed: DoctorValue::Year(1999),
        calls: 0,
    };
    let first = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    assert!(matches!(first, DoctorScanOutcome::Completed(_)));

    set_raw_date(&path, "1999-05-06");
    let second = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();

    let DoctorScanOutcome::Completed(second) = second else {
        panic!("expected a completed second scan");
    };
    assert_eq!(
        resolver.calls, 1,
        "the second scan reuses the remote proposal"
    );
    assert!(!second
        .proposals
        .iter()
        .any(|proposal| proposal.field == DoctorField::Year));
}

#[test]
fn doc_5a_second_scan_shows_a_new_plain_year() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "date-then-year.flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1998),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };
    let first = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    assert!(matches!(first, DoctorScanOutcome::Completed(_)));

    set_raw_date(&path, "1999");
    let second = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    let DoctorScanOutcome::Completed(second) = second else {
        panic!("expected a completed second scan");
    };
    assert_eq!(
        resolver.calls, 1,
        "the second scan reuses the remote proposal"
    );

    let review = DoctorReviewSession::from_scan(second, DoctorReviewFilter::NeedsReview);
    assert_eq!(review.rows()[0].current, DoctorValue::Year(1999));
}

#[test]
fn doc_5a_cancel_during_year_date_pass_stops_the_scan() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "cancel-date.flac", "1999-05-06");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1999),
        proposed: DoctorValue::Year(1997),
        calls: 0,
    };

    let mut cancelled_during_date_pass = false;
    let outcome = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |progress| {
            if progress.phase == DoctorScanPhase::CheckingRemote
                && progress.completed_tracks == progress.total_tracks
                && !cancelled_during_date_pass
            {
                cancelled_during_date_pass = true;
                ScanControl::Cancel
            } else {
                ScanControl::Continue
            }
        })
        .unwrap();

    assert!(cancelled_during_date_pass);
    assert!(matches!(outcome, DoctorScanOutcome::Cancelled { .. }));
}

#[test]
fn doc_5a_reused_proposal_with_matching_plain_year_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "reused-plain-year.flac", "1998");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = YearResolver {
        current: DoctorValue::Year(1998),
        proposed: DoctorValue::Year(1999),
        calls: 0,
    };
    let first = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    assert!(matches!(first, DoctorScanOutcome::Completed(_)));

    set_raw_date(&path, "1999");
    let second = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    let DoctorScanOutcome::Completed(second) = second else {
        panic!("expected second scan");
    };
    assert_eq!(
        resolver.calls, 1,
        "the second scan reuses the remote proposal"
    );

    assert!(!second
        .proposals
        .iter()
        .any(|proposal| proposal.field == DoctorField::Year));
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
