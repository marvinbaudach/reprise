use super::*;

use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::Instant;

const STATUS_DEADLINE: Duration = Duration::from_secs(10);
const STATUS_POLL: Duration = Duration::from_millis(5);

/// A real worker thread on a temporary database, driven through its command
/// channel and observed through its status channel.
struct WorkerHarness {
    _temp: tempfile::TempDir,
    path: PathBuf,
    commands: mpsc::Sender<WorkerCommand>,
    statuses: async_channel::Receiver<(u64, ConnectionStatus)>,
    handle: Option<JoinHandle<()>>,
    transport_submitted: Arc<Mutex<Vec<Listen>>>,
    validate_calls: Arc<AtomicUsize>,
    playing_now_calls: Arc<AtomicUsize>,
    released: Arc<Mutex<Vec<i64>>>,
}

impl WorkerHarness {
    const GENERATION: u64 = 42;

    fn spawn(transport: FakeTransport, queued: i64) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("worker.db");
        {
            let db = Db::open_migrated(Some(&path)).unwrap();
            for listened_at in 1..=queued {
                reprise_core::scrobbling::enqueue(&db, &sample_listen(listened_at)).unwrap();
            }
        }
        let (commands, command_receiver) = mpsc::channel();
        let (status_sender, statuses) = async_channel::unbounded();
        let transport_submitted = transport.submitted.clone();
        let validate_calls = transport.validate_calls.clone();
        let playing_now_calls = transport.playing_now_calls.clone();
        let worker_path = path.clone();
        let released = Arc::new(Mutex::new(Vec::new()));
        let worker_released = released.clone();
        let handle = std::thread::spawn(move || {
            run_worker(
                WorkerConfig {
                    database_path: &worker_path,
                    provider: ScrobbleProvider::ListenBrainz,
                    service: "ListenBrainz",
                    credential: "token",
                    generation: Self::GENERATION,
                },
                &command_receiver,
                &status_sender,
                &transport,
                WorkerCoordination {
                    drain_lock: &Mutex::new(()),
                    cancelled: &AtomicBool::new(false),
                    released: &worker_released,
                },
            );
        });
        Self {
            _temp: temp,
            path,
            commands,
            statuses,
            handle: Some(handle),
            transport_submitted,
            validate_calls,
            playing_now_calls,
            released,
        }
    }

    fn send(&self, command: WorkerCommand) {
        self.commands.send(command).unwrap();
    }

    fn enqueue(&self, listened_at: i64) {
        let db = Db::open_migrated(Some(&self.path)).unwrap();
        reprise_core::scrobbling::enqueue(&db, &sample_listen(listened_at)).unwrap();
    }

    fn pending(&self) -> usize {
        let db = Db::open_migrated(Some(&self.path)).unwrap();
        reprise_core::scrobbling::pending_count(&db).unwrap()
    }

    fn quarantined(&self) -> usize {
        let db = Db::open_migrated(Some(&self.path)).unwrap();
        scrobbling::quarantined_count_for(&db, ScrobbleProvider::ListenBrainz).unwrap()
    }

    fn is_running(&self) -> bool {
        self.handle
            .as_ref()
            .is_some_and(|handle| !handle.is_finished())
    }

    /// Returns the first status, from now on, that satisfies `wanted`.
    fn wait_for(&self, wanted: impl Fn(&ConnectionStatus) -> bool) -> ConnectionStatus {
        let started = Instant::now();
        let mut seen = Vec::new();
        while started.elapsed() < STATUS_DEADLINE {
            match self.statuses.try_recv() {
                Ok((generation, status)) => {
                    assert_eq!(generation, Self::GENERATION);
                    if wanted(&status) {
                        return status;
                    }
                    seen.push(status);
                }
                Err(_) => std::thread::sleep(STATUS_POLL),
            }
        }
        panic!("no matching status within the deadline; saw {seen:?}");
    }

    fn wait_until(&self, condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(started.elapsed() < STATUS_DEADLINE, "condition never held");
            std::thread::sleep(STATUS_POLL);
        }
    }

    fn stop(&mut self) {
        self.send(WorkerCommand::Stop);
        self.join();
    }

    fn join(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
    }
}

fn connected(pending: usize, submitted: usize) -> impl Fn(&ConnectionStatus) -> bool {
    move |status| {
        matches!(
            status,
            ConnectionStatus::Connected {
                user_name,
                pending: queued,
                submitted: sent,
                ..
            } if user_name == "tester" && *queued == pending && *sent == submitted
        )
    }
}

fn is_error_with_pending(pending: usize) -> impl Fn(&ConnectionStatus) -> bool {
    move |status| {
        matches!(
            status,
            ConnectionStatus::Error { pending: queued, .. } if *queued == pending
        )
    }
}

#[test]
fn worker_validates_flushes_and_stops_on_command() {
    let mut harness = WorkerHarness::spawn(FakeTransport::healthy(), 2);
    harness.wait_for(connected(0, 2));
    harness.stop();
    assert_eq!(harness.transport_submitted.lock().unwrap().len(), 2);
    assert_eq!(harness.pending(), 0);
}

fn assert_failed_playing_now_does_not_block_the_drain(error: TransportError) {
    let mut harness =
        WorkerHarness::spawn(FakeTransport::healthy().playing_now_fails_with(error), 0);
    harness.wait_for(connected(0, 0));

    harness.send(WorkerCommand::PlayingNow(sample_track()));
    harness.wait_until(|| harness.playing_now_calls.load(Ordering::SeqCst) == 1);
    harness.enqueue(1);
    harness.enqueue(2);
    harness.send(WorkerCommand::Flush);

    let last = harness.wait_for(connected(0, 2));
    assert!(matches!(last, ConnectionStatus::Connected { .. }));
    assert_eq!(harness.transport_submitted.lock().unwrap().len(), 2);
    assert!(harness.is_running());
    harness.stop();
}

#[test]
fn playing_now_rejection_keeps_the_worker_draining() {
    assert_failed_playing_now_does_not_block_the_drain(TransportError::rejected(400));
}

#[test]
fn playing_now_network_failure_does_not_block_the_drain() {
    assert_failed_playing_now_does_not_block_the_drain(TransportError::Network);
}

#[test]
fn a_refused_listen_is_quarantined_and_newer_listens_still_go_out() {
    let transport = FakeTransport::healthy().refusing(&[2]);
    let mut harness = WorkerHarness::spawn(transport, 3);

    harness.wait_for(connected(0, 2));
    assert_eq!(harness.pending(), 0);
    assert_eq!(harness.quarantined(), 1);
    assert!(harness.is_running());

    // A newer listen goes out on the next flush; the refused one stays put.
    harness.enqueue(4);
    harness.send(WorkerCommand::Flush);
    harness.wait_for(connected(0, 3));
    assert_eq!(harness.quarantined(), 1);
    let sent = harness.transport_submitted.lock().unwrap().clone();
    assert_eq!(
        sent.iter()
            .filter(|listen| listen.listened_at == 2)
            .count(),
        0
    );
    harness.stop();
}

#[test]
fn a_released_listen_is_submitted_again_and_set_aside_again_only_if_still_refused() {
    let transport = FakeTransport::healthy().refusing(&[2]);
    let mut harness = WorkerHarness::spawn(transport, 3);
    let set_aside_one = |status: &ConnectionStatus| {
        matches!(status, ConnectionStatus::Connected { set_aside: 1, .. })
    };
    harness.wait_for(set_aside_one);
    assert_eq!(harness.quarantined(), 1);

    // The user releases the set-aside listen. A newer listen joins it, so the
    // service accepts something in the same drain: that is the evidence that
    // the refused listen itself is at fault.
    {
        let db = Db::open_migrated(Some(&harness.path)).unwrap();
        let released =
            scrobbling::release_quarantined_for(&db, ScrobbleProvider::ListenBrainz).unwrap();
        assert_eq!(released.len(), 1);
        harness.released.lock().unwrap().extend(released);
    }
    assert_eq!(harness.pending(), 1);
    harness.enqueue(4);
    harness.send(WorkerCommand::Flush);

    harness.wait_for(set_aside_one);
    assert_eq!(harness.quarantined(), 1);
    assert_eq!(harness.pending(), 0);
    let sent = harness.transport_submitted.lock().unwrap().clone();
    assert!(sent.iter().any(|listen| listen.listened_at == 4));
    harness.stop();
}

#[test]
fn a_single_released_listen_the_service_still_refuses_is_set_aside_again_not_an_error() {
    let transport = FakeTransport::healthy().refusing(&[2]);
    let mut harness = WorkerHarness::spawn(transport, 2);
    harness.wait_for(|status| matches!(status, ConnectionStatus::Connected { set_aside: 1, .. }));

    // The only thing queued is the released listen, and the service refuses it
    // again. The connection is fine, so this is not an error.
    {
        let db = Db::open_migrated(Some(&harness.path)).unwrap();
        let released =
            scrobbling::release_quarantined_for(&db, ScrobbleProvider::ListenBrainz).unwrap();
        harness.released.lock().unwrap().extend(released);
    }
    harness.send(WorkerCommand::Flush);

    let status = harness.wait_for(|status| {
        matches!(
            status,
            ConnectionStatus::Connected { .. } | ConnectionStatus::Error { .. }
        )
    });
    assert!(
        matches!(
            status,
            ConnectionStatus::Connected {
                pending: 0,
                set_aside: 1,
                ..
            }
        ),
        "{status:?}"
    );
    assert_eq!(harness.quarantined(), 1);
    assert!(harness.released.lock().unwrap().is_empty());
    assert!(harness.is_running());
    harness.stop();
}

#[test]
fn a_refusal_of_every_listen_reports_an_error_and_quarantines_nothing() {
    let transport = FakeTransport::healthy().refusing(&[1, 2, 3]);
    let mut harness = WorkerHarness::spawn(transport, 3);

    harness.wait_for(is_error_with_pending(3));
    assert_eq!(harness.pending(), 3);
    assert_eq!(harness.quarantined(), 0);
    assert!(harness.is_running());
    harness.stop();
}

#[test]
fn a_throttle_in_the_middle_of_isolation_goes_offline_and_quarantines_nothing() {
    let transport = FakeTransport::healthy()
        .first_submit(Err(TransportError::rejected(400)))
        .first_submit(Ok(()))
        .first_submit(Err(TransportError::Retryable(429)));
    let mut harness = WorkerHarness::spawn(transport, 4);

    harness.wait_for(|status| {
        matches!(status, ConnectionStatus::Offline { pending: 2, submitted: 2, .. })
    });
    assert_eq!(harness.pending(), 2);
    assert_eq!(harness.quarantined(), 0);
    assert!(harness.is_running());

    harness.send(WorkerCommand::Flush);
    harness.wait_for(connected(0, 4));
    harness.stop();
}

#[test]
fn unauthorized_worker_parks_without_deleting_offline_queue() {
    let transport = FakeTransport::healthy().first_validation(Err(TransportError::Unauthorized));
    let mut harness = WorkerHarness::spawn(transport, 2);

    harness.wait_for(|status| *status == ConnectionStatus::Unauthorized);
    assert_eq!(harness.pending(), 2);
    assert!(harness.is_running());
    assert_eq!(harness.validate_calls.load(Ordering::SeqCst), 1);

    harness.send(WorkerCommand::Flush);
    harness.wait_for(connected(0, 2));
    assert_eq!(harness.validate_calls.load(Ordering::SeqCst), 2);
    harness.stop();
}

#[test]
fn playing_now_unauthorized_parks_and_revalidates_on_the_next_flush() {
    let mut harness = WorkerHarness::spawn(
        FakeTransport::healthy().playing_now_fails_with(TransportError::Unauthorized),
        0,
    );
    harness.wait_for(connected(0, 0));
    assert_eq!(harness.validate_calls.load(Ordering::SeqCst), 1);

    harness.send(WorkerCommand::PlayingNow(sample_track()));
    harness.wait_for(|status| *status == ConnectionStatus::Unauthorized);
    assert!(harness.is_running());

    harness.send(WorkerCommand::Flush);
    harness.wait_for(connected(0, 0));
    assert_eq!(harness.validate_calls.load(Ordering::SeqCst), 2);
    harness.stop();
}

#[test]
fn validation_rejection_parks_instead_of_exiting() {
    let transport =
        FakeTransport::healthy().first_validation(Err(TransportError::rejected(403)));
    let mut harness = WorkerHarness::spawn(transport, 2);

    harness.wait_for(is_error_with_pending(2));
    assert!(harness.is_running());
    assert_eq!(harness.pending(), 2);

    harness.send(WorkerCommand::PlayingNow(sample_track()));
    harness.wait_for(connected(0, 2));
    assert_eq!(harness.playing_now_calls.load(Ordering::SeqCst), 1);
    harness.stop();
}

#[test]
fn parked_worker_ends_when_the_command_channel_closes() {
    let transport = FakeTransport::healthy().first_validation(Err(TransportError::Unauthorized));
    let mut harness = WorkerHarness::spawn(transport, 0);
    harness.wait_for(|status| *status == ConnectionStatus::Unauthorized);

    let (closed, _) = mpsc::channel();
    harness.commands = closed;
    harness.join();
    assert!(!harness.is_running());
}

#[test]
fn cancelled_worker_performs_no_network_or_status_work() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("cancelled.db");
    drop(Db::open_migrated(Some(&path)).unwrap());
    let (_command_sender, command_receiver) = mpsc::channel();
    let (status_sender, status_receiver) = async_channel::unbounded();
    let cancelled = AtomicBool::new(true);
    let transport = FakeTransport::new(Err(TransportError::Unauthorized), Ok(()));
    run_worker(
        WorkerConfig {
            database_path: &path,
            provider: ScrobbleProvider::ListenBrainz,
            service: "ListenBrainz",
            credential: "unused-token",
            generation: 10,
        },
        &command_receiver,
        &status_sender,
        &transport,
        WorkerCoordination {
            drain_lock: &Mutex::new(()),
            cancelled: &cancelled,
            released: &Mutex::new(Vec::new()),
        },
    );
    assert!(status_receiver.try_recv().is_err());
    assert_eq!(transport.validate_calls.load(Ordering::SeqCst), 0);
}
