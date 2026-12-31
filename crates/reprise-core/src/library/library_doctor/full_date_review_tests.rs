use super::full_date_test_support::raw_date_flac;
use super::*;

#[test]
fn doc_5a_group_member_already_at_chosen_year_is_skipped() {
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

#[test]
fn doc_5a_year_group_member_current_is_refreshed_to_the_full_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = raw_date_flac(dir.path(), "group-date.flac", "1999-05-06");
    let track = DoctorTrackRef {
        track_id: 1,
        path,
        file_mtime: 1,
        file_size: 10,
        device: None,
        inode: None,
    };
    let mut groups = vec![DoctorUnresolvedGroup {
        field: DoctorField::Year,
        group_key: "year-choice".into(),
        candidates: vec![DoctorCandidate {
            value: DoctorValue::Year(1997),
            count: 1,
            evidence: Vec::new(),
        }],
        members: vec![DoctorGroupMember {
            track_id: 1,
            current: DoctorValue::Year(1999),
        }],
        local_fallback: None,
    }];

    assert!(full_date_review::refresh_year_values(
        &[&track],
        &mut Vec::new(),
        &mut groups,
        |_| true,
    ));

    assert_eq!(
        groups[0].members[0].current,
        DoctorValue::Text("1999-05-06".into())
    );
}

#[test]
fn doc_5a_cancelled_year_refresh_changes_no_values() {
    let dir = tempfile::tempdir().unwrap();
    let track = DoctorTrackRef {
        track_id: 1,
        path: raw_date_flac(dir.path(), "cancelled-date.flac", "1999-05-06"),
        file_mtime: 1,
        file_size: 10,
        device: None,
        inode: None,
    };
    let original = DoctorValue::Year(1998);
    let mut proposals = vec![DoctorProposal {
        track_id: 1,
        field: DoctorField::Year,
        current: original.clone(),
        proposed: DoctorValue::Year(1997),
        source: ProposalSource::MusicBrainz,
        confidence: 95,
        preselected: false,
        reverted: false,
        never_preselect: false,
        problem_class: ProblemClass::MissingWrongYear,
        resolved_release_mbid: None,
        evidence: Vec::new(),
        local_fallback: None,
    }];

    let completed =
        full_date_review::refresh_year_values(&[&track], &mut proposals, &mut [], |_| false);

    assert!(!completed);
    assert_eq!(proposals[0].current, original);
}

#[test]
fn doc_5a_failed_year_refresh_keeps_the_existing_value() {
    let track = DoctorTrackRef {
        track_id: 1,
        path: "/missing/full-date-track.flac".into(),
        file_mtime: 1,
        file_size: 10,
        device: None,
        inode: None,
    };
    let original = DoctorValue::Text("1999-05-06".into());
    let mut proposals = vec![DoctorProposal {
        track_id: 1,
        field: DoctorField::Year,
        current: original.clone(),
        proposed: DoctorValue::Year(1997),
        source: ProposalSource::MusicBrainz,
        confidence: 95,
        preselected: false,
        reverted: false,
        never_preselect: false,
        problem_class: ProblemClass::MissingWrongYear,
        resolved_release_mbid: None,
        evidence: Vec::new(),
        local_fallback: None,
    }];

    assert!(full_date_review::refresh_year_values(
        &[&track],
        &mut proposals,
        &mut [],
        |_| true,
    ));
    assert_eq!(proposals[0].current, original);
}
