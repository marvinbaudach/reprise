use super::full_date_test_support::{raw_date_flac, set_raw_date, YearResolver};
use super::*;

#[test]
fn full_date_undo_snapshot_parses_the_restored_vorbis_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "unparsable-date.flac", "05/06/1999");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let mut resolver = YearResolver {
        current: DoctorValue::Empty,
        proposed: DoctorValue::Year(1997),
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
fn full_date_review_shows_the_fresh_raw_date() {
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
fn full_date_scan_rechecks_reused_proposals_and_drops_same_year_values() {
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
    };
    let first = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    assert!(matches!(first, DoctorScanOutcome::Completed(_)));

    set_raw_date(&path, "1999-05-06");
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let second = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();

    let DoctorScanOutcome::Completed(second) = second else {
        panic!("expected a completed second scan");
    };
    assert!(!second
        .proposals
        .iter()
        .any(|proposal| proposal.field == DoctorField::Year));
}

#[test]
fn full_date_review_second_scan_shows_a_new_plain_year() {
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
    };
    let first = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    assert!(matches!(first, DoctorScanOutcome::Completed(_)));

    set_raw_date(&path, "1999");
    crate::library::scanner::scan_folder(&db, &path).unwrap();
    let second = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |_| {
            ScanControl::Continue
        })
        .unwrap();
    let DoctorScanOutcome::Completed(second) = second else {
        panic!("expected a completed second scan");
    };

    let review = DoctorReviewSession::from_scan(second, DoctorReviewFilter::NeedsReview);
    assert_eq!(review.rows()[0].current, DoctorValue::Year(1999));
}

#[test]
fn full_date_scan_can_cancel_during_the_year_date_pass() {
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
    };

    let outcome = LibraryDoctor::new(&db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |progress| {
            if progress.phase == DoctorScanPhase::CheckingRemote
                && progress.completed_tracks == progress.total_tracks
            {
                ScanControl::Cancel
            } else {
                ScanControl::Continue
            }
        })
        .unwrap();

    assert!(matches!(outcome, DoctorScanOutcome::Cancelled { .. }));
}
