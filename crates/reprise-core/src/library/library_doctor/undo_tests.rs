//! What an Undo leaves behind: the fixes it took back are open findings again,
//! and whatever it did not take back still counts as applied.

use std::path::{Path, PathBuf};

use lofty::prelude::*;

use super::remote::{RemoteProviderError, RemoteResolution, RemoteResolver};
use super::*;
use crate::db::Db;
use crate::fingerprint::FingerprintBackend;

const PADDED_ARTIST: &str = " Artist ";
const RECORDING_MBID: &str = "123e4567-e89b-12d3-a456-426614174000";
const FILLED_TITLE: &str = "Filled";

fn fixture(dir: &Path, name: &str, title: &str, artist: &str) -> PathBuf {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sine.flac");
    let path = dir.join(name);
    std::fs::copy(source, &path).unwrap();
    write_tags(&path, title, artist, "Rock");
    path
}

fn write_tags(path: &Path, title: &str, artist: &str, genre: &str) {
    let mut tagged = lofty::read_from_path(path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.set_title(title.to_owned());
    tag.set_artist(artist.to_owned());
    tag.set_album("Album".into());
    tag.insert_text(lofty::tag::ItemKey::AlbumArtist, artist.trim().to_owned());
    tag.set_genre(genre.to_owned());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(path, lofty::config::WriteOptions::default())
        .unwrap();
}

/// Moves the mtime on, as an edit made any later second would.
fn touch_later(path: &Path) {
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(10))
        .unwrap();
}

fn scan_library(db: &Db, resolver: Option<&mut dyn RemoteResolver>) -> DoctorScan {
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::WholeLibrary,
        options: DoctorScanOptions {
            remote_enabled: resolver.is_some(),
        },
    };
    let mut offline = remote::ProviderRemoteResolver::new(remote::NoNetworkProvider);
    let outcome = match resolver {
        Some(resolver) => {
            LibraryDoctor::new(db)
                .scan_with_resolver(&request, None, resolver, &mut |_| ScanControl::Continue)
        }
        None => {
            LibraryDoctor::new(db)
                .scan_with_resolver(&request, None, &mut offline, &mut |_| ScanControl::Continue)
        }
    }
    .unwrap();
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("scan must complete")
    };
    scan
}

fn reload(db: &Db) -> DoctorScan {
    LibraryDoctor::new(db)
        .last_complete_scan()
        .unwrap()
        .unwrap()
}

fn auto_apply(db: &Db, scan: &DoctorScan) -> DoctorWriteReport {
    LibraryDoctor::new(db)
        .apply_auto_tier(scan, |_| DoctorWriteControl::Continue)
        .unwrap()
        .unwrap()
}

fn undo(db: &Db) -> DoctorCleanupReport {
    LibraryDoctor::new(db)
        .revert_last_cleanup(|_| DoctorWriteControl::Continue)
        .unwrap()
        .expect("there is a cleanup to revert")
}

fn session(scan: &DoctorScan, filter: DoctorReviewFilter) -> DoctorReviewSession {
    DoctorReviewSession::from_scan(scan.clone(), filter)
}

/// Summary, review session and sidebar badge have to name the same number, and
/// nothing undone may sit in the tier that writes without asking.
fn assert_open_findings(db: &Db, scan: &DoctorScan, expected: usize) {
    let summary = scan_summary(scan, scan.options.remote_enabled);
    assert_eq!(summary.review_changes, expected, "summary");
    assert_eq!(
        session(scan, DoctorReviewFilter::NeedsReview).rows().len(),
        expected,
        "review session"
    );
    assert_eq!(
        crate::queries::count_pending_doctor_findings(db).unwrap(),
        u32::try_from(expected).unwrap(),
        "sidebar badge"
    );
}

/// Offers one quiet change (a recording ID) and one the user has to confirm (a
/// title for an untitled file).
#[derive(Default)]
struct TwoTierResolver;

impl RemoteResolver for TwoTierResolver {
    fn resolve_track(
        &mut self,
        _: &RemoteTrackMetadata,
        _: &Path,
        _: Option<&dyn FingerprintBackend>,
        _: Option<&remote::AlbumMatch>,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<RemoteResolution, RemoteProviderError> {
        let proposal = |field, proposed: &str, problem_class| DoctorProposal {
            track_id: 0,
            field,
            current: DoctorValue::Empty,
            proposed: DoctorValue::Text(proposed.into()),
            source: ProposalSource::MusicBrainz,
            confidence: 91,
            preselected: false,
            reverted: false,
            never_preselect: false,
            problem_class,
            resolved_release_mbid: None,
            evidence: Vec::new(),
            local_fallback: None,
        };
        Ok(RemoteResolution {
            proposals: vec![
                proposal(
                    DoctorField::RecordingMbid,
                    RECORDING_MBID,
                    ProblemClass::MissingRecordingMbid,
                ),
                proposal(
                    DoctorField::Title,
                    FILLED_TITLE,
                    ProblemClass::CasingWhitespace,
                ),
            ],
            groups: Vec::new(),
        })
    }
}

/// An untitled file whose quiet and reviewed changes are both on disk.
fn written_in_both_tiers() -> (tempfile::TempDir, Db, DoctorScan) {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "both.flac", "", "Artist");
    let db = Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, Some(&mut TwoTierResolver));
    assert_eq!(auto_apply(&db, &scan).updated_tracks, 1);
    let review = session(&scan, DoctorReviewFilter::NeedsReview);
    let report = LibraryDoctor::new(&db)
        .apply_review_plan(&review.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(report.updated_tracks, 1);
    (dir, db, scan)
}

#[test]
fn doc_8b_undo_reopens_quiet_and_reviewed_writes_of_one_track_for_review() {
    let (_dir, db, scan) = written_in_both_tiers();

    assert_eq!(undo(&db).reverted_tracks, 2, "one per job");
    let reopened = reload(&db);

    assert_open_findings(&db, &reopened, 2);
    assert!(session(&reopened, DoctorReviewFilter::AutoApply)
        .rows()
        .is_empty());
    assert_eq!(scan_summary(&reopened, true).auto_applied_changes, 0);
    assert!(LibraryDoctor::new(&db)
        .fields_still_applied(scan.id)
        .unwrap()
        .is_empty());
    assert!(!LibraryDoctor::new(&db).cleanup_available().unwrap());
}

/// `DOC-9b`: the Doctor's own write refreshes the snapshot, an Undo included.
#[test]
fn doc_9b_an_undo_returns_the_snapshot_to_what_the_scan_read() {
    let (_dir, db, scan) = written_in_both_tiers();

    undo(&db);
    let reopened = reload(&db);

    assert_eq!(reopened.tracks[0].tags.as_ref().unwrap().title, "");
    assert_eq!(reopened.tracks[0].tags, scan.tracks[0].tags);
    assert!(!reopened.tracks[0].stale);
}

/// The next scan treats an undone fix like any other finding, also when it
/// reuses the previous scan's reading and remote answer.
#[test]
fn doc_8b_the_next_scan_classes_an_undone_fix_as_before_the_undo() {
    let (_dir, db, scan) = written_in_both_tiers();
    undo(&db);

    let next = scan_library(&db, Some(&mut TwoTierResolver));

    assert!(next.proposals.iter().all(|proposal| !proposal.reverted));
    assert_eq!(
        session(&next, DoctorReviewFilter::AutoApply).rows().len(),
        session(&scan, DoctorReviewFilter::AutoApply).rows().len(),
    );
    assert_open_findings(
        &db,
        &next,
        session(&scan, DoctorReviewFilter::NeedsReview).rows().len(),
    );
}

#[test]
fn doc_8a_a_cancelled_undo_keeps_the_rest_applied_and_reopens_the_undone_part() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "first.flac", "First", PADDED_ARTIST);
    fixture(dir.path(), "second.flac", "Second", PADDED_ARTIST);
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, None);
    let applied = auto_apply(&db, &scan).rows.len();

    let report = LibraryDoctor::new(&db)
        .revert_last_cleanup(|progress| {
            if progress.completed_tracks == 0 {
                DoctorWriteControl::Continue
            } else {
                DoctorWriteControl::Cancel
            }
        })
        .unwrap()
        .unwrap();
    assert!(report.cancelled);
    assert_eq!(report.reverted_tracks, 1);
    let undone = report.reports[0]
        .rows
        .iter()
        .filter(|row| row.state == DoctorWriteRowState::Reverted)
        .count();
    let remaining = applied - undone;
    assert!(undone > 0 && remaining > 0);

    let reopened = reload(&db);

    assert_open_findings(&db, &reopened, undone);
    assert_eq!(
        LibraryDoctor::new(&db)
            .fields_still_applied(scan.id)
            .unwrap()
            .len(),
        remaining
    );
}

#[test]
fn doc_8a_an_undo_brings_an_acknowledged_scan_back_to_the_badge() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "done.flac", "Track", PADDED_ARTIST);
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, None);
    auto_apply(&db, &scan);
    LibraryDoctor::new(&db).set_reviewed_scan(scan.id).unwrap();

    undo(&db);

    assert_eq!(LibraryDoctor::new(&db).reviewed_scan_id().unwrap(), None);
    assert_open_findings(&db, &reload(&db), scan.proposals.len());
}

/// An Undo refreshes the snapshot only over a file that still matched it. One
/// somebody else changed in between stays excluded until the next scan.
#[test]
fn doc_9b_an_undo_does_not_adopt_a_file_somebody_else_changed() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "external.flac", "Track", PADDED_ARTIST);
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, None);
    auto_apply(&db, &scan);
    write_tags(&path, "Track", "Artist", "Somebody else's genre");
    touch_later(&path);
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();

    assert_eq!(undo(&db).reverted_tracks, 1);
    let reopened = reload(&db);

    assert!(reopened.tracks[0].stale);
    assert_open_findings(&db, &reopened, 0);
    assert_eq!(scan_summary(&reopened, false).auto_applied_changes, 0);
}

/// With online sources off, an undone remote proposal shows as its local
/// fallback. That fallback was undone with it.
#[test]
fn doc_8b_a_local_fallback_of_an_undone_proposal_is_not_quiet_again() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "fallback.flac", "Track", PADDED_ARTIST);
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let mut scan = scan_library(&db, None);
    let proposal = &mut scan.proposals[0];
    proposal.source = ProposalSource::MusicBrainz;
    proposal.local_fallback = Some(DoctorLocalFallback::Proposal {
        proposed: proposal.proposed.clone(),
        confidence: 100,
        problem_class: proposal.problem_class,
        reverted: false,
    });
    proposal.reverted = true;

    let summary = scan_summary(&scan, false);

    assert_eq!(summary.auto_applied_changes, 0);
    assert_eq!(summary.review_changes, 1);
}

/// A library of one file the quiet tier has written: the title is trimmed and
/// the missing album artist filled from the artist.
fn filled_album_artist() -> (tempfile::TempDir, Db, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "filled.flac", " Track ", "Old");
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.remove_key(lofty::tag::ItemKey::AlbumArtist);
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    auto_apply(&db, &scan_library(&db, None));
    (dir, db, path)
}

/// Another tagger changed the artist and the library has not read it yet. An
/// Undo that adopted the file would leave the next scan working from the old
/// artist, and its quiet tier would write that into the album artist.
#[test]
fn doc_9b_an_undo_does_not_adopt_an_edit_the_library_has_not_seen() {
    let (dir, db, path) = filled_album_artist();
    write_tags(&path, "Track", "New", "Rock");
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.insert_text(lofty::tag::ItemKey::AlbumArtist, "Old".into());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    touch_later(&path);

    undo(&db);
    let adopted = !reload(&db).tracks[0].stale;
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    auto_apply(&db, &scan_library(&db, None));

    let tags = crate::library::tag_edit::read_editable_tags(&path).unwrap();
    assert_eq!(tags.artist, "New");
    assert_eq!(tags.album_artist, "New");
    assert!(!adopted, "the Undo leaves the edited file stale");
}

/// A tagger can preserve both the stored mtime and size while changing a tag.
/// The Undo must compare the read tags with the scan's stored reading too.
#[test]
fn doc_9b_an_undo_does_not_adopt_same_stamp_external_tags() {
    let (dir, db, path) = filled_album_artist();
    let stored_metadata = std::fs::metadata(&path).unwrap();
    let stored_modified = stored_metadata.modified().unwrap();
    let stored_size = stored_metadata.len();

    write_tags(&path, "Track", "New", "Rock");
    let mut tagged = lofty::read_from_path(&path).unwrap();
    let tag = tagged.primary_tag_mut().unwrap();
    tag.insert_text(lofty::tag::ItemKey::AlbumArtist, "Old".into());
    tagged
        .primary_tag()
        .unwrap()
        .save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(stored_modified)
        .unwrap();

    let changed_metadata = std::fs::metadata(&path).unwrap();
    assert_eq!(changed_metadata.len(), stored_size);
    assert_eq!(changed_metadata.modified().unwrap(), stored_modified);

    undo(&db);
    assert!(
        reload(&db).tracks[0].stale,
        "the Undo leaves changed tags stale"
    );
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    auto_apply(&db, &scan_library(&db, None));

    let tags = crate::library::tag_edit::read_editable_tags(&path).unwrap();
    assert_eq!(tags.artist, "New");
    assert_eq!(tags.album_artist, "New");
}

/// The same library without the other tagger: the Undo's own write is not a
/// foreign edit.
#[test]
fn doc_9b_an_undo_refreshes_the_snapshot_of_an_untouched_file() {
    let (_dir, db, _path) = filled_album_artist();

    undo(&db);
    let reopened = reload(&db);

    assert!(!reopened.tracks[0].stale);
    assert_eq!(reopened.tracks[0].tags.as_ref().unwrap().album_artist, "");
    assert_open_findings(&db, &reopened, 2);
}

/// An Undo refuses a field somebody else has changed since. What is on disk
/// there is not the Doctor's, so it is not reported as applied, while the
/// cleanup stays on offer (`DOC-10a`).
#[test]
fn doc_8a_a_refused_undo_reports_nothing_as_still_applied() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(dir.path(), "refused.flac", "Track", PADDED_ARTIST);
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, None);
    auto_apply(&db, &scan);
    write_tags(&path, "Track", "Somebody", "Rock");
    touch_later(&path);

    for attempt in 1..=2 {
        assert_eq!(undo(&db).conflict_tracks, 1, "attempt {attempt}");
        assert!(
            LibraryDoctor::new(&db)
                .fields_still_applied(scan.id)
                .unwrap()
                .is_empty(),
            "attempt {attempt}"
        );
        assert!(LibraryDoctor::new(&db).cleanup_available().unwrap());
    }
}

/// A conflict from an earlier Undo must not hide a field applied again later.
#[test]
fn doc_8a_a_refused_undo_does_not_hide_a_reapplied_field_from_the_next_undo() {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture(
        dir.path(),
        "refused_then_reapplied.flac",
        "Track",
        PADDED_ARTIST,
    );
    let db = Db::open_in_memory().unwrap();
    crate::library::scanner::scan_folder(&db, dir.path()).unwrap();
    let scan = scan_library(&db, None);
    auto_apply(&db, &scan);

    let written_file = std::fs::read(&path).unwrap();
    let written_mtime = std::fs::metadata(&path).unwrap().modified().unwrap();
    write_tags(&path, "Track", "Somebody", "Rock");
    assert_eq!(undo(&db).conflict_tracks, 1);

    std::fs::write(&path, written_file).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(written_mtime)
        .unwrap();
    assert_eq!(undo(&db).reverted_tracks, 1);

    let reopened = reload(&db);
    let report = LibraryDoctor::new(&db)
        .apply_review_plan(
            &session(&reopened, DoctorReviewFilter::NeedsReview).freeze_plan(),
            |_| DoctorWriteControl::Continue,
        )
        .unwrap();
    assert_eq!(report.updated_tracks, 1);

    let cancelled = LibraryDoctor::new(&db)
        .revert_last_cleanup(|_| DoctorWriteControl::Cancel)
        .unwrap()
        .unwrap();
    assert!(cancelled.cancelled);
    assert_eq!(
        LibraryDoctor::new(&db)
            .fields_still_applied(scan.id)
            .unwrap(),
        vec![DoctorField::Artist]
    );
}

/// A resolver that answers every track with the same findings.
#[derive(Default)]
struct FixedAnswer {
    proposals: Vec<DoctorProposal>,
    groups: Vec<DoctorUnresolvedGroup>,
}

impl RemoteResolver for FixedAnswer {
    fn resolve_track(
        &mut self,
        _: &RemoteTrackMetadata,
        _: &Path,
        _: Option<&dyn FingerprintBackend>,
        _: Option<&remote::AlbumMatch>,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<RemoteResolution, RemoteProviderError> {
        Ok(RemoteResolution {
            proposals: self.proposals.clone(),
            groups: self.groups.clone(),
        })
    }
}

fn online_library(dir: &Path) -> Db {
    let db = Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();
    crate::library::scanner::scan_folder(&db, dir).unwrap();
    db
}

/// With online sources off, an unresolved remote group shows as the local
/// proposal it displaced. A choice the user undid is not "applied" through it.
#[test]
fn doc_8b_an_undone_conflict_choice_is_not_counted_as_applied() {
    let dir = tempfile::tempdir().unwrap();
    fixture(dir.path(), "choice.flac", "Track", " Old ");
    let db = online_library(dir.path());
    let candidate = |value: &str| DoctorCandidate {
        value: DoctorValue::Text(value.into()),
        count: 1,
        evidence: Vec::new(),
    };
    let scan = scan_library(
        &db,
        Some(&mut FixedAnswer {
            groups: vec![DoctorUnresolvedGroup {
                field: DoctorField::Artist,
                group_key: "artist".into(),
                candidates: vec![candidate("One"), candidate("Two")],
                members: vec![DoctorGroupMember {
                    track_id: 0,
                    current: DoctorValue::Text(" Old ".into()),
                }],
                local_fallback: None,
            }],
            ..FixedAnswer::default()
        }),
    );
    let mut review = session(&scan, DoctorReviewFilter::NeedsReview);
    let group = review.groups()[0].id;
    review
        .choose_candidate(group, &DoctorValue::Text("One".into()))
        .unwrap();
    for row in review.rows().iter().map(|row| row.id).collect::<Vec<_>>() {
        review.set_selected(row, true).unwrap();
    }
    let report = LibraryDoctor::new(&db)
        .apply_review_plan(&review.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(report.updated_tracks, 1);

    undo(&db);
    let summary = scan_summary(&reload(&db), false);

    assert_eq!(summary.auto_applied_changes, 0);
    assert_eq!(summary.review_changes, 1);
}

/// An MPEG file of silent frames, long enough for the tag reader to accept.
fn write_silent_mp3(path: &Path) {
    let mut frame = vec![0xFF, 0xFB, 0x90, 0x00];
    frame.resize(417, 0);
    std::fs::write(path, frame.repeat(40)).unwrap();
}

/// The scanner falls back to a date in a second tag, the Doctor's reading does
/// not. Undoing a filled year has to return the reading, not the fallback.
#[test]
fn doc_1h_an_undone_year_stays_empty_beside_a_second_tag() {
    use lofty::tag::{Tag, TagType};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two-tags.mp3");
    write_silent_mp3(&path);
    let mut id3 = Tag::new(TagType::Id3v2);
    id3.set_title("Track".into());
    id3.set_artist("Artist".into());
    id3.set_album("Album".into());
    id3.insert_text(lofty::tag::ItemKey::AlbumArtist, "Artist".into());
    id3.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    let mut ape = Tag::new(TagType::Ape);
    ape.set_date("1985".parse().unwrap());
    ape.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    let db = online_library(dir.path());
    let scan = scan_library(
        &db,
        Some(&mut FixedAnswer {
            proposals: vec![DoctorProposal {
                track_id: 0,
                field: DoctorField::Year,
                current: DoctorValue::Empty,
                proposed: DoctorValue::Year(2001),
                source: ProposalSource::MusicBrainz,
                confidence: 95,
                preselected: false,
                reverted: false,
                never_preselect: false,
                problem_class: ProblemClass::MissingWrongYear,
                resolved_release_mbid: None,
                evidence: Vec::new(),
                local_fallback: None,
            }],
            ..FixedAnswer::default()
        }),
    );
    assert_eq!(scan.tracks[0].tags.as_ref().unwrap().year, None);
    let review = session(&scan, DoctorReviewFilter::NeedsReview);
    let report = LibraryDoctor::new(&db)
        .apply_review_plan(&review.freeze_plan(), |_| DoctorWriteControl::Continue)
        .unwrap();
    assert_eq!(report.updated_tracks, 1);

    undo(&db);
    let reopened = reload(&db);

    assert_eq!(reopened.tracks[0].tags.as_ref().unwrap().year, None);
}
