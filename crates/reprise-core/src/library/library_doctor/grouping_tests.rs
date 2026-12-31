use super::*;
use crate::library::tag_edit::EditableTags;

fn track(track_id: i64, album: &str, artist: &str) -> DoctorTrackSnapshot {
    DoctorTrackSnapshot {
        reference: DoctorTrackRef {
            track_id,
            path: format!("/fixture/{track_id}.flac").into(),
            file_mtime: 1,
            file_size: 2,
            device: Some(3),
            inode: Some(track_id),
        },
        tags: Some(EditableTags {
            title: format!("Track {track_id}"),
            artist: artist.into(),
            album: album.into(),
            album_artist: artist.into(),
            ..EditableTags::default()
        }),
        stale: false,
    }
}

fn proposal(track_id: i64, field: DoctorField) -> DoctorProposal {
    DoctorProposal {
        track_id,
        field,
        current: DoctorValue::Text("old".into()),
        proposed: DoctorValue::Text("new".into()),
        source: ProposalSource::MusicBrainz,
        confidence: 90,
        preselected: false,
        reverted: false,
        never_preselect: false,
        problem_class: ProblemClass::CasingWhitespace,
        resolved_release_mbid: None,
        evidence: Vec::new(),
        local_fallback: None,
    }
}

fn scan(tracks: Vec<DoctorTrackSnapshot>, proposals: Vec<DoctorProposal>) -> DoctorScan {
    DoctorScan {
        id: 1,
        scope_kind: "selection".into(),
        created_at: 2,
        options: DoctorScanOptions {
            remote_enabled: true,
        },
        checked_tracks: tracks.len(),
        skipped_tracks: 0,
        track_ids: tracks
            .iter()
            .map(|track| track.reference.track_id)
            .collect(),
        tracks,
        proposals,
        unresolved_groups: Vec::new(),
    }
}

#[test]
fn doc_9b_rows_group_by_album_in_scope_order() {
    let scan = scan(
        vec![
            track(2, "Second", "Artist B"),
            track(1, "First", "Artist A"),
            track(3, "Second", "Artist B"),
        ],
        vec![
            proposal(1, DoctorField::Title),
            proposal(2, DoctorField::Title),
            proposal(3, DoctorField::Artist),
        ],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let albums = grouping::group_review_rows(&scan, &session);

    assert_eq!(
        albums
            .iter()
            .map(|album| album.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Second", "First"]
    );
    assert_eq!(albums[0].track_count, 2);
    assert_eq!(albums[1].track_count, 1);
    assert_eq!(
        albums[0]
            .rows
            .iter()
            .map(|row| match row {
                DoctorReviewDisplayRow::Track { track_id, .. } => *track_id,
                DoctorReviewDisplayRow::AllTracks { .. } => unreachable!(),
            })
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
}

#[test]
fn review_group_count_matches_materialized_interleaved_groups() {
    let scan = scan(
        vec![
            track(1, "Album B", "Artist B"),
            track(2, "Album A", "Artist A"),
            track(3, "Album B", "Artist B"),
            track(4, "", "Artist C"),
        ],
        vec![
            proposal(1, DoctorField::Title),
            proposal(2, DoctorField::Artist),
            proposal(3, DoctorField::Year),
            proposal(4, DoctorField::Genre),
        ],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    assert_eq!(
        grouping::count_review_groups(&scan, &session),
        grouping::group_review_rows(&scan, &session).len()
    );
}

#[test]
fn doc_9b_album_level_change_collapses_into_one_row_over_all_tracks() {
    let scan = scan(
        vec![track(1, "Album", "Artist"), track(2, "Album", "Artist")],
        vec![
            proposal(1, DoctorField::AlbumArtist),
            proposal(2, DoctorField::AlbumArtist),
        ],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let albums = group_review_rows(&scan, &session);

    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].rows.len(), 1);
    assert!(matches!(
        &albums[0].rows[0],
        DoctorReviewDisplayRow::AllTracks {
            row_ids,
            track_count: 2,
        } if row_ids.len() == 2
    ));
    // The collapsed row carries the ids of the rows it stands for, not just
    // their number: the lookup that finds them must return that group's rows.
    let DoctorReviewDisplayRow::AllTracks { row_ids, .. } = &albums[0].rows[0] else {
        panic!("the album-level change must collapse");
    };
    let session_ids = session.rows().iter().map(|row| row.id).collect::<Vec<_>>();
    assert_eq!(row_ids, &session_ids);
}

#[test]
fn doc_9b_tracks_without_an_album_form_one_trailing_group() {
    let scan = scan(
        vec![
            track(1, "", "Artist A"),
            track(2, "Album", "Artist B"),
            track(3, "", "Artist C"),
        ],
        vec![
            proposal(1, DoctorField::Title),
            proposal(2, DoctorField::Title),
            proposal(3, DoctorField::Artist),
        ],
    );
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let albums = group_review_rows(&scan, &session);

    assert_eq!(albums.len(), 2);
    assert_eq!(albums[0].title, "Album");
    assert_eq!(albums[1].key, "");
    assert_eq!(albums[1].title, "");
    assert_eq!(albums[1].track_count, 2);
    assert_eq!(albums[1].rows.len(), 2);
}

#[test]
fn doc_9b_group_counts_report_written_changes_not_display_rows() {
    let tracks = (1..=11)
        .map(|track_id| track(track_id, "Album", "Artist"))
        .collect::<Vec<_>>();
    let mut proposals = (1..=11)
        .map(|track_id| proposal(track_id, DoctorField::AlbumArtist))
        .collect::<Vec<_>>();
    proposals.extend((1..=3).map(|track_id| proposal(track_id, DoctorField::Title)));
    let scan = scan(tracks, proposals);
    let session = DoctorReviewSession::from_scan(scan.clone(), DoctorReviewFilter::NeedsReview);

    let albums = group_review_rows(&scan, &session);

    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].change_count, 14);
    assert_eq!(albums[0].rows.len(), 4);
}

#[path = "full_date_grouping_tests.rs"]
mod full_date_grouping_tests;
