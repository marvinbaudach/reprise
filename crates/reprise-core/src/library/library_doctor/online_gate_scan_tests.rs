//! `NET-1a` for Library Doctor: the MusicBrainz/AcoustID pass is a network
//! request, so the global online-sources gate decides it — whatever the stored
//! preference or the caller's request says.

use std::path::Path;

use super::super::remote::{
    AlbumMatch, AlbumRequest, AlbumResolution, RemoteProviderError, RemoteResolution,
    RemoteResolver,
};
use super::super::*;
use super::{fixture_copy, insert_track, write_tags};
use crate::fingerprint::FingerprintBackend;

#[derive(Default)]
struct RecordingResolver {
    album_calls: usize,
    track_calls: usize,
}

impl RemoteResolver for RecordingResolver {
    fn resolve_album(
        &mut self,
        _: &AlbumRequest,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<AlbumResolution, RemoteProviderError> {
        self.album_calls += 1;
        Ok(AlbumResolution::default())
    }

    fn resolve_track(
        &mut self,
        _: &RemoteTrackMetadata,
        _: &Path,
        _: Option<&dyn FingerprintBackend>,
        _: Option<&AlbumMatch>,
        _: &mut dyn FnMut() -> ScanControl,
    ) -> Result<RemoteResolution, RemoteProviderError> {
        self.track_calls += 1;
        Ok(RemoteResolution::default())
    }
}

struct Run {
    scan: DoctorScan,
    phases: Vec<DoctorScanPhase>,
    resolver: RecordingResolver,
}

fn remote_scan(db: &crate::db::Db) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let path = fixture_copy(dir.path(), "gated.flac");
    write_tags(&path, "  Track  ", "Artist", "Album", "Artist", "Rock");
    insert_track(db, 1, &path, "Artist");
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::Selection { track_ids: vec![1] },
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = RecordingResolver::default();
    let mut phases = Vec::new();
    let outcome = LibraryDoctor::new(db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |progress| {
            phases.push(progress.phase);
            ScanControl::Continue
        })
        .unwrap();
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("expected a completed scan, got {outcome:?}");
    };
    Run {
        scan,
        phases,
        resolver,
    }
}

#[test]
fn net_1a_a_shut_gate_keeps_the_doctor_scan_off_the_network_whatever_the_request_says() {
    let db = crate::db::Db::open_in_memory().unwrap();
    assert!(!crate::online_sources::is_enabled(&db).unwrap());

    let run = remote_scan(&db);

    assert_eq!(run.resolver.album_calls, 0);
    assert_eq!(run.resolver.track_calls, 0);
    assert!(!run.phases.contains(&DoctorScanPhase::CheckingRemote));
    // The stored scan tells the truth: no remote pass happened, so a later
    // scan with the gate open must not reuse it as one.
    assert!(!run.scan.options.remote_enabled);
}

#[test]
fn net_1a_an_open_gate_lets_the_doctor_scan_ask_the_network() {
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();

    let run = remote_scan(&db);

    assert!(run.phases.contains(&DoctorScanPhase::CheckingRemote));
    assert!(run.scan.options.remote_enabled);
    assert!(run.resolver.album_calls + run.resolver.track_calls > 0);
}

/// Two one-track albums, so the remote pass has a boundary between groups to
/// stop at. The gate is switched off from the progress callback as soon as the
/// first album has been checked — the way a Preferences toggle would land in
/// the middle of a running scan.
fn scan_while_the_gate_shuts_after_the_first_album(db: &crate::db::Db) -> Run {
    let dir = tempfile::tempdir().unwrap();
    for (id, album) in [(1, "First"), (2, "Second")] {
        let path = fixture_copy(dir.path(), &format!("gated-{id}.flac"));
        write_tags(&path, "  Track  ", "Artist", album, "Artist", "Rock");
        insert_track(db, id, &path, "Artist");
    }
    let request = DoctorScanRequest {
        scope: DoctorScopeRequest::Selection {
            track_ids: vec![1, 2],
        },
        options: DoctorScanOptions {
            remote_enabled: true,
        },
    };
    let mut resolver = RecordingResolver::default();
    let mut phases = Vec::new();
    let outcome = LibraryDoctor::new(db)
        .scan_with_resolver(&request, None, &mut resolver, &mut |progress| {
            phases.push(progress.phase);
            if progress.phase == DoctorScanPhase::CheckingRemote && progress.completed_tracks > 0 {
                crate::online_sources::set_enabled(db, false).unwrap();
            }
            ScanControl::Continue
        })
        .unwrap();
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("expected a completed scan, got {outcome:?}");
    };
    Run {
        scan,
        phases,
        resolver,
    }
}

#[test]
fn net_1a_a_gate_shut_mid_scan_stops_the_remote_pass_and_the_stored_scan_says_so() {
    let db = crate::db::Db::open_in_memory().unwrap();
    crate::online_sources::set_enabled(&db, true).unwrap();

    let run = scan_while_the_gate_shuts_after_the_first_album(&db);

    assert_eq!(
        run.resolver.album_calls, 1,
        "the second album must not reach the network once the gate is shut"
    );
    assert_eq!(run.resolver.track_calls, 1);
    // The remote pass did not finish, so the stored scan must not pose as a
    // remote one: a later scan must not reuse its half-resolved albums.
    assert!(!run.scan.options.remote_enabled);
    assert_eq!(run.scan.checked_tracks, 2);
}
