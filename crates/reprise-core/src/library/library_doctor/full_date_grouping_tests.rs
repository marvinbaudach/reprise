use super::*;

#[test]
fn full_date_rows_collapse_only_when_current_dates_match() {
    let mut first = proposal(1, DoctorField::Year);
    first.current = DoctorValue::Text("1999-05-06".into());
    first.proposed = DoctorValue::Year(1997);
    let mut second = proposal(2, DoctorField::Year);
    second.current = DoctorValue::Text("1999-06-05".into());
    second.proposed = DoctorValue::Year(1997);
    let scan = scan(
        vec![track(1, "Album", "Artist"), track(2, "Album", "Artist")],
        vec![first, second],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let rows = group_review_rows(&scan, &session);

    assert_eq!(rows[0].rows.len(), 2);
    assert!(rows[0]
        .rows
        .iter()
        .all(|row| matches!(row, DoctorReviewDisplayRow::Track { .. })));
}

#[test]
fn equal_full_date_rows_collapse_into_one_album_row() {
    let mut first = proposal(1, DoctorField::Year);
    first.current = DoctorValue::Text("1999-05-06".into());
    first.proposed = DoctorValue::Year(1997);
    let mut second = proposal(2, DoctorField::Year);
    second.current = first.current.clone();
    second.proposed = first.proposed.clone();
    let scan = scan(
        vec![track(1, "Album", "Artist"), track(2, "Album", "Artist")],
        vec![first, second],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let rows = group_review_rows(&scan, &session);

    assert_eq!(rows[0].rows.len(), 1);
    assert!(matches!(
        rows[0].rows[0],
        DoctorReviewDisplayRow::AllTracks { track_count: 2, .. }
    ));
}
