use std::path::{Path, PathBuf};

use lofty::prelude::*;
use lofty::tag::ItemKey;

use super::*;

fn fixture(dir: &Path, name: &str, artist: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac");
    let path = dir.join(name);
    std::fs::copy(source, &path).unwrap();
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.set_title("Track".into());
    tag.set_artist(artist.to_owned());
    tag.set_album("Album".into());
    tag.insert_text(ItemKey::AlbumArtist, artist.trim().to_owned());
    tag.set_genre("Rock".into());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    path
}

fn scan_file(db: &crate::db::Db, path: &Path) -> DoctorScan {
    crate::library::scanner::scan_folder(db, path).unwrap();
    let track_id = db
        .conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get(0),
        )
        .unwrap();
    let outcome = LibraryDoctor::new(db)
        .scan_local(
            &LocalScanRequest {
                scope: DoctorScopeRequest::Selection {
                    track_ids: vec![track_id],
                },
            },
            |_| ScanControl::Continue,
        )
        .unwrap();
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("scan must complete")
    };
    scan
}

#[test]
fn doc_8b_scan_completion_enqueues_the_auto_applied_job_before_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "auto.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);

    let report = LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();

    let applied_changes = report
        .rows
        .iter()
        .filter(|row| row.state == DoctorWriteRowState::Applied)
        .count();
    assert_eq!(
        applied_changes,
        scan_summary(&scan, scan.options.remote_enabled).auto_applied_changes
    );
    assert_eq!(
        db.conn()
            .query_row(
                "SELECT COUNT(*) FROM tag_write_jobs WHERE kind='doctor_apply' AND scan_id=?1",
                [scan.id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        1
    );
}

fn scan_selection(db: &crate::db::Db, track_ids: Vec<i64>) -> (DoctorScan, Vec<DoctorScanSummary>) {
    let mut published = Vec::new();
    let outcome = LibraryDoctor::new(db)
        .scan_local(
            &LocalScanRequest {
                scope: DoctorScopeRequest::Selection { track_ids },
            },
            |progress| {
                published.push(progress.summary);
                ScanControl::Continue
            },
        )
        .unwrap();
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("scan must complete")
    };
    (scan, published)
}

fn track_id(db: &crate::db::Db, path: &Path) -> i64 {
    db.conn()
        .query_row(
            "SELECT id FROM tracks WHERE path=?1",
            [path.to_string_lossy().as_ref()],
            |row| row.get(0),
        )
        .unwrap()
}

/// Every number on the result page describes the scan that produced it.
///
/// Three tracks share one normalised artist key: two spell it "Artist One",
/// one "artist one". Across all three the majority settles it and there is no
/// conflict at all. Across only the first two it is a tie, and the conflict is
/// real — with exactly the two scanned tracks as its members. Widening or
/// narrowing the scope therefore has to change the count, which is the whole
/// claim: the number is not a property of the library, it is a property of the
/// scan.
#[test]
fn doc_9a_the_conflict_count_is_a_property_of_the_scanned_scope() {
    let dir = tempfile::tempdir().unwrap();
    let first = fixture(dir.path(), "one.flac", "Artist One");
    let second = fixture(dir.path(), "two.flac", "artist one");
    let third = fixture(dir.path(), "three.flac", "Artist One");
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let (first, second, third) = (
        track_id(&db, &first),
        track_id(&db, &second),
        track_id(&db, &third),
    );

    let (tied, published) = scan_selection(&db, vec![first, second]);
    // The fixture writes the same text to artist and album artist, so the tie
    // shows up once per field. Pin the artist one and read its membership.
    let artist_groups = tied
        .unresolved_groups
        .iter()
        .filter(|group| group.field == DoctorField::Artist)
        .collect::<Vec<_>>();
    assert_eq!(
        artist_groups.len(),
        1,
        "two spellings, one each — nothing decides between them"
    );
    let members = &artist_groups[0].members;
    assert_eq!(members.len(), 2, "only the scanned tracks may be counted");
    let mut counted = members
        .iter()
        .map(|member| member.track_id)
        .collect::<Vec<_>>();
    counted.sort_unstable();
    assert_eq!(counted, vec![first.min(second), first.max(second)]);
    assert_eq!(
        scan_summary(&tied, tied.options.remote_enabled).unresolved_groups,
        tied.unresolved_groups.len(),
        "the summary reports the scan's own groups, not a library-wide count"
    );

    let (decided, _) = scan_selection(&db, vec![first, second, third]);
    assert_eq!(
        decided.unresolved_groups.len(),
        0,
        "with the third track in scope the majority spelling wins outright"
    );

    // While the scan runs the answer is not knowable yet — no track on its own
    // can disagree with another — so the live summary reports none rather than
    // a number that contradicts the tracks-checked count beside it.
    assert!(
        published
            .iter()
            .all(|summary| summary.unresolved_groups == 0),
        "a running scan must not publish a conflict count"
    );
}

#[test]
fn doc_8b_a_scan_with_no_auto_rows_creates_no_job() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "clean.flac", "Artist");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);

    let report = LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap();

    assert!(report.is_none());
    assert_eq!(
        db.conn()
            .query_row("SELECT COUNT(*) FROM tag_write_jobs", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
        0
    );
}

/// The fix that is already on disk is not a finding any more.
///
/// Writing a tag moves the file's mtime, and a moved mtime is exactly how the
/// scan detects "changed under us" — so on the next load every track the quiet
/// job touched read as stale, stale rows fall out of the quiet tier, and the
/// result page offered the very changes it had just applied. The review list
/// showed them with identical current and proposed values, and the sidebar
/// count (which did exclude them) disagreed with the page.
#[test]
fn doc_9a_a_written_fix_does_not_come_back_as_a_finding_after_a_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "written.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);
    assert!(
        !scan.proposals.is_empty(),
        "the fixture has stray spaces to fix"
    );

    let report = LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();
    assert!(report
        .rows
        .iter()
        .any(|row| row.state == DoctorWriteRowState::Applied));

    let reloaded = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .expect("the scan is still the last complete one");
    assert!(
        reloaded.proposals.is_empty(),
        "a written proposal is finished, not pending: {:?}",
        reloaded.proposals
    );
    let summary = scan_summary(&reloaded, reloaded.options.remote_enabled);
    assert_eq!(summary.review_changes, 0, "nothing is waiting for the user");
    assert_eq!(summary.auto_applied_changes, 0);
    assert_eq!(
        crate::queries::count_pending_doctor_findings(&db).unwrap(),
        0,
        "the sidebar count and the page it badges have to agree"
    );
}

/// …and it is a finding again the moment it is undone.
#[test]
fn doc_9a_an_undone_fix_is_a_finding_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "undone.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);
    let written = scan.proposals.len();
    LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();
    assert!(LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap()
        .proposals
        .is_empty());

    LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .expect("there is a cleanup to revert");

    let reloaded = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();
    assert_eq!(
        reloaded.proposals.len(),
        written,
        "the revert put the tags back, so the proposals are open again"
    );
}

/// The two counts the result page announces, next to the rows a review session
/// can actually show for the same scan.
#[derive(Debug, PartialEq, Eq)]
struct AnnouncedCounts {
    review: usize,
    auto_applied: usize,
}

fn announced(scan: &DoctorScan) -> AnnouncedCounts {
    let summary = scan_summary(scan, scan.options.remote_enabled);
    AnnouncedCounts {
        review: summary.review_changes,
        auto_applied: summary.auto_applied_changes,
    }
}

fn listed(scan: &DoctorScan) -> AnnouncedCounts {
    let rows = |filter| {
        DoctorReviewSession::from_scan(scan.clone(), filter)
            .rows()
            .len()
    };
    AnnouncedCounts {
        review: rows(DoctorReviewFilter::NeedsReview),
        auto_applied: rows(DoctorReviewFilter::AutoApply),
    }
}

/// Control for the undo case below: the same reload without a write or an undo.
#[test]
fn doc_9b_a_reloaded_scan_announces_exactly_the_rows_the_review_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "untouched.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);

    let reloaded = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();

    assert_eq!(announced(&reloaded).auto_applied, scan.proposals.len());
    assert_ne!(scan.proposals.len(), 0, "the fixture has spaces to fix");
    assert_eq!(announced(&reloaded), listed(&reloaded));
}

/// `DOC-9b`: a fingerprint-stale track has no row and no badge count. The undo
/// moves the file away from the stored snapshot, so whatever the page announces
/// afterwards has to be what the review can list.
#[test]
fn doc_9b_after_an_undo_the_summary_announces_exactly_the_rows_the_review_lists() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "undone.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);
    LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();
    LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .expect("there is a cleanup to revert");

    let reloaded = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();

    assert_eq!(
        announced(&reloaded),
        listed(&reloaded),
        "summary (left) and review session (right) disagree; stale tracks {:?}, \
         sidebar count {:?}",
        reloaded.stale_track_ids(),
        crate::queries::count_pending_doctor_findings(&db)
    );
}

/// `DOC-8a` and `DOC-9b`: Undo reopens a quiet finding for review, where it
/// can be applied again explicitly. The sidebar, summary and both review tiers
/// stay in agreement across the second write.
#[test]
fn doc_8a_an_undone_quiet_finding_is_reviewable_and_can_be_applied_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "undone-again.flac", " Artist ");
    let db = crate::db::Db::open_in_memory().unwrap();
    let scan = scan_file(&db, &path);
    let finding_count = scan.proposals.len();
    assert_eq!(finding_count, 1, "one padded artist on one track");
    LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap();
    LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .expect("there is a cleanup to revert");

    let reopened = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();
    let review = DoctorReviewSession::from_scan(reopened.clone(), DoctorReviewFilter::NeedsReview);
    let auto_apply =
        DoctorReviewSession::from_scan(reopened.clone(), DoctorReviewFilter::AutoApply);
    assert_eq!(scan_summary(&reopened, false).review_changes, finding_count);
    assert_eq!(review.rows().len(), finding_count);
    assert!(
        auto_apply.rows().is_empty(),
        "Undo must not apply the fix again"
    );
    assert_eq!(
        crate::queries::count_pending_doctor_findings(&db).unwrap(),
        u32::try_from(finding_count).unwrap()
    );

    let report = LibraryDoctor::new(&db)
        .apply_review_plan(&review.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(report.updated_tracks, 1);
    let applied = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();
    assert_eq!(
        scan_summary(&applied, false).auto_applied_changes,
        0,
        "what is on disk again is no finding"
    );
    assert!(
        DoctorReviewSession::from_scan(applied, DoctorReviewFilter::NeedsReview)
            .rows()
            .is_empty()
    );
    assert_eq!(
        crate::queries::count_pending_doctor_findings(&db).unwrap(),
        0
    );

    LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .expect("the reviewed write can be undone too");
    let open_again = LibraryDoctor::new(&db)
        .last_complete_scan()
        .unwrap()
        .unwrap();
    assert_eq!(announced(&open_again).review, finding_count);
    assert_eq!(announced(&open_again), listed(&open_again));
    assert_eq!(
        crate::queries::count_pending_doctor_findings(&db).unwrap(),
        1
    );
}
