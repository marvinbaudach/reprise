use super::*;

#[test]
fn full_date_group_member_already_at_chosen_year_is_skipped() {
    let track = DoctorTrackRef {
        track_id: 1,
        path: "/fixture/1.flac".into(),
        file_mtime: 1,
        file_size: 10,
        device: Some(1),
        inode: Some(1),
    };
    let scan = DoctorScan {
        id: 1,
        scope_kind: "selection".into(),
        created_at: 1,
        options: DoctorScanOptions::local_only(),
        checked_tracks: 1,
        skipped_tracks: 0,
        track_ids: vec![1],
        tracks: vec![DoctorTrackSnapshot {
            reference: track,
            tags: None,
            stale: false,
        }],
        proposals: Vec::new(),
        unresolved_groups: vec![DoctorUnresolvedGroup {
            field: DoctorField::Year,
            group_key: "year-choice".into(),
            candidates: vec![DoctorCandidate {
                value: DoctorValue::Year(1999),
                count: 1,
                evidence: Vec::new(),
            }],
            members: vec![DoctorGroupMember {
                track_id: 1,
                current: DoctorValue::Text("1999-05-06".into()),
            }],
            local_fallback: None,
        }],
    };
    let mut session = DoctorReviewSession::from_scan(scan, DoctorReviewFilter::NeedsReview);
    let group_id = session.groups()[0].id;

    session
        .choose_candidate(group_id, &DoctorValue::Year(1999))
        .unwrap();

    assert!(session.rows().is_empty());
}
