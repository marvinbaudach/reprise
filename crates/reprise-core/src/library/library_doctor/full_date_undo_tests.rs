use super::full_date_test_support::{raw_date_flac, YearResolver};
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
