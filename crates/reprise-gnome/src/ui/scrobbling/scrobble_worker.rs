//! The scrobbling worker loop. It runs on its own thread, talks to the
//! transport and the durable queue, and reports immutable status values.
//!
//! Liveness contract: the loop ends only on `Stop`, on cancellation, on a
//! closed command channel, or when the database cannot be opened. A failed
//! request never ends it; a failure that retrying cannot fix *parks* the
//! worker instead, so the next command tries again from a validated token.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

use reprise_core::db::Db;
use reprise_core::scrobbling::{
    self, ScrobbleProvider, ScrobblerTransport, TrackMetadata, TransportError,
};

#[cfg(test)]
use super::scrobble_flush::MAX_ISOLATION_REQUESTS;
use super::scrobble_flush::{flush_pending, FlushError};
use super::scrobble_runtime::ConnectionStatus;

const INITIAL_BACKOFF: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(5 * 60);

pub(super) enum WorkerCommand {
    PlayingNow(TrackMetadata),
    Flush,
    Stop,
}

#[derive(Clone, Copy)]
pub(super) struct WorkerConfig<'a> {
    pub(super) database_path: &'a Path,
    pub(super) provider: ScrobbleProvider,
    pub(super) service: &'a str,
    pub(super) credential: &'a str,
    pub(super) generation: u64,
}

#[derive(Clone, Copy)]
pub(super) struct WorkerCoordination<'a> {
    pub(super) drain_lock: &'a Mutex<()>,
    pub(super) cancelled: &'a AtomicBool,
}

type StatusSender = async_channel::Sender<(u64, ConnectionStatus)>;

/// Why the worker loop ended. Every one of them is logged by [`run_worker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WorkerExit {
    Stopped,
    Cancelled,
    CommandChannelClosed,
    DatabaseUnavailable,
}

fn next_backoff(current: Duration) -> Duration {
    current.saturating_mul(2).min(MAX_BACKOFF)
}

/// Waits out the retry backoff. A new command wakes it early; `PlayingNow`
/// is kept so the latest track is announced once the connection is back.
fn wait_for_retry(
    receiver: &mpsc::Receiver<WorkerCommand>,
    backoff: &mut Duration,
    deferred_playing_now: &mut Option<TrackMetadata>,
) -> Result<(), WorkerExit> {
    let result = receiver.recv_timeout(*backoff);
    *backoff = next_backoff(*backoff);
    match result {
        Ok(WorkerCommand::Stop) => Err(WorkerExit::Stopped),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(WorkerExit::CommandChannelClosed),
        Ok(WorkerCommand::PlayingNow(track)) => {
            *deferred_playing_now = Some(track);
            Ok(())
        }
        Ok(WorkerCommand::Flush) | Err(mpsc::RecvTimeoutError::Timeout) => Ok(()),
    }
}

/// Blocks until the next command. Used for failures that waiting cannot fix.
fn park(
    receiver: &mpsc::Receiver<WorkerCommand>,
    deferred_playing_now: &mut Option<TrackMetadata>,
) -> Result<(), WorkerExit> {
    match receiver.recv() {
        Ok(WorkerCommand::Stop) => Err(WorkerExit::Stopped),
        Err(mpsc::RecvError) => Err(WorkerExit::CommandChannelClosed),
        Ok(WorkerCommand::PlayingNow(track)) => {
            *deferred_playing_now = Some(track);
            Ok(())
        }
        Ok(WorkerCommand::Flush) => Ok(()),
    }
}

struct Worker<'a, T: ScrobblerTransport + ?Sized> {
    db: &'a Db,
    config: WorkerConfig<'a>,
    receiver: &'a mpsc::Receiver<WorkerCommand>,
    status_sender: &'a StatusSender,
    transport: &'a T,
    coordination: WorkerCoordination<'a>,
    user_name: Option<String>,
    backoff: Duration,
    deferred_playing_now: Option<TrackMetadata>,
}

impl<T: ScrobblerTransport + ?Sized> Worker<'_, T> {
    fn publish(&self, status: ConnectionStatus) {
        let _ = self
            .status_sender
            .try_send((self.config.generation, status));
    }

    fn pending(&self) -> usize {
        scrobbling::pending_count_for(self.db, self.config.provider).unwrap_or_else(|error| {
            tracing::warn!(%error, service = self.config.service, "could not count pending scrobbles");
            0
        })
    }

    fn submitted(&self) -> usize {
        scrobbling::submitted_count_for(self.db, self.config.provider).unwrap_or_else(|error| {
            tracing::warn!(%error, service = self.config.service, "could not count submitted scrobbles");
            0
        })
    }

    fn publish_error(&self) {
        self.publish(ConnectionStatus::Error {
            pending: self.pending(),
            submitted: self.submitted(),
        });
    }

    fn check_cancelled(&self) -> Result<(), WorkerExit> {
        if self.coordination.cancelled.load(Ordering::Acquire) {
            Err(WorkerExit::Cancelled)
        } else {
            Ok(())
        }
    }

    /// One pass of the loop: validate if needed, announce, flush, then wait.
    fn step(&mut self) -> Result<(), WorkerExit> {
        self.check_cancelled()?;
        if self.user_name.is_none() {
            self.validate()?;
            if self.user_name.is_none() {
                return Ok(());
            }
        }
        if let Some(track) = self.deferred_playing_now.take() {
            self.check_cancelled()?;
            self.announce(&track)?;
            if self.user_name.is_none() {
                return Ok(());
            }
        }
        self.check_cancelled()?;
        if !self.flush()? {
            return Ok(());
        }
        match self.receiver.recv() {
            Ok(WorkerCommand::PlayingNow(track)) => {
                self.check_cancelled()?;
                self.announce(&track)
            }
            Ok(WorkerCommand::Flush) => Ok(()),
            Ok(WorkerCommand::Stop) => Err(WorkerExit::Stopped),
            Err(mpsc::RecvError) => Err(WorkerExit::CommandChannelClosed),
        }
    }

    fn validate(&mut self) -> Result<(), WorkerExit> {
        self.publish(ConnectionStatus::Connecting);
        match self.transport.validate_token(self.config.credential) {
            Ok(user) => {
                self.user_name = Some(user);
                self.check_cancelled()
            }
            Err(error) => self.recover(&error),
        }
    }

    /// "Now playing" is best-effort: a failure is logged and the drain goes
    /// on. Only a rejected credential changes the status.
    fn announce(&mut self, track: &TrackMetadata) -> Result<(), WorkerExit> {
        match self.transport.playing_now(self.config.credential, track) {
            Ok(()) => Ok(()),
            Err(TransportError::Unauthorized) => self.recover(&TransportError::Unauthorized),
            Err(error) => {
                tracing::warn!(
                    service = self.config.service,
                    status = error.status(),
                    kind = error.kind(),
                    %error,
                    "could not announce the playing track; scrobbles are unaffected"
                );
                Ok(())
            }
        }
    }

    /// Drains the queue. `Ok(true)` means the queue is drained and the worker
    /// may wait for commands; `Ok(false)` means a failure was handled and the
    /// loop should start over.
    fn flush(&mut self) -> Result<bool, WorkerExit> {
        let result = {
            let _guard = self
                .coordination
                .drain_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            flush_pending(
                self.db,
                self.config.provider,
                self.transport,
                self.config.credential,
            )
        };
        match result {
            Ok(pending) => {
                self.backoff = INITIAL_BACKOFF;
                self.publish(ConnectionStatus::Connected {
                    user_name: self.user_name.clone().unwrap_or_default(),
                    pending,
                    submitted: self.submitted(),
                });
                Ok(true)
            }
            Err(FlushError::Transport(error)) => {
                self.recover(&error)?;
                Ok(false)
            }
            Err(FlushError::Queue(error)) => {
                tracing::warn!(%error, service = self.config.service, "could not drain scrobbling queue");
                self.publish_error();
                park(self.receiver, &mut self.deferred_playing_now)?;
                Ok(false)
            }
            Err(FlushError::MissingQueueId) => {
                tracing::warn!(
                    service = self.config.service,
                    "scrobbling queue returned a row without an id"
                );
                self.publish_error();
                park(self.receiver, &mut self.deferred_playing_now)?;
                Ok(false)
            }
        }
    }

    /// Applies a transport failure: logs it, publishes the status it
    /// deserves, forgets the validated user, then either backs off (the
    /// service may come back) or parks (only a new command or token helps).
    /// No branch ends the worker; only `Stop` and a closed channel do.
    fn recover(&mut self, error: &TransportError) -> Result<(), WorkerExit> {
        tracing::warn!(
            service = self.config.service,
            status = error.status(),
            kind = error.kind(),
            %error,
            "scrobbling request failed"
        );
        self.user_name = None;
        match error {
            TransportError::Unauthorized => {
                self.publish(ConnectionStatus::Unauthorized);
                park(self.receiver, &mut self.deferred_playing_now)
            }
            TransportError::Rejected { .. } | TransportError::InvalidMetadata(_) => {
                self.publish_error();
                park(self.receiver, &mut self.deferred_playing_now)
            }
            TransportError::Retryable(_)
            | TransportError::Network
            | TransportError::InvalidResponse => {
                self.publish(ConnectionStatus::Offline {
                    pending: self.pending(),
                    submitted: self.submitted(),
                });
                wait_for_retry(
                    self.receiver,
                    &mut self.backoff,
                    &mut self.deferred_playing_now,
                )
            }
        }
    }
}

pub(super) fn run_worker<T: ScrobblerTransport + ?Sized>(
    config: WorkerConfig<'_>,
    receiver: &mpsc::Receiver<WorkerCommand>,
    status_sender: &StatusSender,
    transport: &T,
    coordination: WorkerCoordination<'_>,
) {
    let service = config.service;
    let exit = match Db::open_migrated(Some(config.database_path)) {
        Ok(db) => {
            let mut worker = Worker {
                db: &db,
                config,
                receiver,
                status_sender,
                transport,
                coordination,
                user_name: None,
                backoff: INITIAL_BACKOFF,
                deferred_playing_now: None,
            };
            loop {
                if let Err(exit) = worker.step() {
                    break exit;
                }
            }
        }
        Err(error) => {
            tracing::warn!(%error, service, "could not open scrobbling queue");
            let _ = status_sender.try_send((
                config.generation,
                ConnectionStatus::Error {
                    pending: 0,
                    submitted: 0,
                },
            ));
            WorkerExit::DatabaseUnavailable
        }
    };
    match exit {
        WorkerExit::DatabaseUnavailable => {
            tracing::warn!(service, "scrobbling worker ended: database unavailable");
        }
        other => tracing::debug!(service, reason = ?other, "scrobbling worker ended"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::VecDeque;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Arc;

    use reprise_core::scrobbling::Listen;

    /// Scripted transport: each queue is consumed front to back, then the
    /// steady-state field answers.
    struct FakeTransport {
        validation: Result<String, TransportError>,
        validation_script: Mutex<VecDeque<Result<String, TransportError>>>,
        result: Result<(), TransportError>,
        submit_script: Mutex<VecDeque<Result<(), TransportError>>>,
        playing_now_result: Result<(), TransportError>,
        refused_listened_at: Vec<i64>,
        submitted: Arc<Mutex<Vec<Listen>>>,
        /// The `listened_at` values of every `submit` call, accepted or not.
        submit_batches: Arc<Mutex<Vec<Vec<i64>>>>,
        validate_calls: Arc<AtomicUsize>,
        playing_now_calls: Arc<AtomicUsize>,
    }

    impl FakeTransport {
        fn new(
            validation: Result<String, TransportError>,
            result: Result<(), TransportError>,
        ) -> Self {
            Self {
                validation,
                validation_script: Mutex::new(VecDeque::new()),
                result,
                submit_script: Mutex::new(VecDeque::new()),
                playing_now_result: Ok(()),
                refused_listened_at: Vec::new(),
                submitted: Arc::new(Mutex::new(Vec::new())),
                submit_batches: Arc::new(Mutex::new(Vec::new())),
                validate_calls: Arc::new(AtomicUsize::new(0)),
                playing_now_calls: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn healthy() -> Self {
            Self::new(Ok("tester".to_string()), Ok(()))
        }

        fn first_validation(self, outcome: Result<String, TransportError>) -> Self {
            self.validation_script.lock().unwrap().push_back(outcome);
            self
        }

        fn first_submit(self, outcome: Result<(), TransportError>) -> Self {
            self.submit_script.lock().unwrap().push_back(outcome);
            self
        }

        /// Like ListenBrainz refusing a payload: any batch holding one of these
        /// listens is answered with a 400.
        fn refusing(mut self, listened_at: &[i64]) -> Self {
            self.refused_listened_at = listened_at.to_vec();
            self
        }

        fn playing_now_fails_with(mut self, error: TransportError) -> Self {
            self.playing_now_result = Err(error);
            self
        }
    }

    impl ScrobblerTransport for FakeTransport {
        fn validate_token(&self, _token: &str) -> Result<String, TransportError> {
            self.validate_calls.fetch_add(1, Ordering::SeqCst);
            let scripted = self.validation_script.lock().unwrap().pop_front();
            scripted.unwrap_or_else(|| self.validation.clone())
        }

        fn playing_now(&self, _token: &str, _track: &TrackMetadata) -> Result<(), TransportError> {
            self.playing_now_calls.fetch_add(1, Ordering::SeqCst);
            self.playing_now_result.clone()
        }

        fn submit(&self, _token: &str, listens: &[Listen]) -> Result<(), TransportError> {
            self.submit_batches
                .lock()
                .unwrap()
                .push(listens.iter().map(|listen| listen.listened_at).collect());
            let scripted = self.submit_script.lock().unwrap().pop_front();
            let outcome = scripted.unwrap_or_else(|| {
                if listens
                    .iter()
                    .any(|listen| self.refused_listened_at.contains(&listen.listened_at))
                {
                    Err(TransportError::rejected(400))
                } else {
                    self.result.clone()
                }
            });
            if outcome.is_ok() {
                self.submitted.lock().unwrap().extend_from_slice(listens);
            }
            outcome
        }
    }

    fn sample_listen(listened_at: i64) -> Listen {
        Listen {
            id: None,
            listened_at,
            track: TrackMetadata {
                artist_name: "Artist".to_string(),
                track_name: format!("Track {listened_at}"),
                release_name: None,
                duration_ms: 120_000,
            },
        }
    }

    fn sample_track() -> TrackMetadata {
        sample_listen(0).track
    }

    fn queued_conn() -> Db {
        let db = crate::test_db::open().unwrap();
        for listened_at in [1, 2] {
            reprise_core::scrobbling::enqueue(&db, &sample_listen(listened_at)).unwrap();
        }
        db
    }

    #[test]
    fn successful_flush_submits_fifo_and_acknowledges_rows() {
        let conn = queued_conn();
        let transport = FakeTransport::healthy();
        assert_eq!(
            flush_pending(&conn, ScrobbleProvider::ListenBrainz, &transport, "token",).unwrap(),
            0
        );
        assert_eq!(
            transport
                .submitted
                .lock()
                .unwrap()
                .iter()
                .map(|listen| listen.listened_at)
                .collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert_eq!(reprise_core::scrobbling::pending_count(&conn).unwrap(), 0);
    }

    #[test]
    fn failed_flush_preserves_every_row() {
        let conn = queued_conn();
        let transport = FakeTransport::new(
            Ok("tester".to_string()),
            Err(TransportError::Retryable(503)),
        );
        assert!(matches!(
            flush_pending(&conn, ScrobbleProvider::ListenBrainz, &transport, "token",),
            Err(FlushError::Transport(TransportError::Retryable(503)))
        ));
        assert_eq!(reprise_core::scrobbling::pending_count(&conn).unwrap(), 2);
    }

    #[test]
    fn unauthorized_flush_preserves_rows_for_new_credentials() {
        let conn = queued_conn();
        let transport =
            FakeTransport::new(Ok("tester".to_string()), Err(TransportError::Unauthorized));
        assert!(matches!(
            flush_pending(&conn, ScrobbleProvider::ListenBrainz, &transport, "token",),
            Err(FlushError::Transport(TransportError::Unauthorized))
        ));
        assert_eq!(reprise_core::scrobbling::pending_count(&conn).unwrap(), 2);
    }

    fn queue_of(listened_at: &[i64]) -> Db {
        let db = crate::test_db::open().unwrap();
        for at in listened_at {
            reprise_core::scrobbling::enqueue(&db, &sample_listen(*at)).unwrap();
        }
        db
    }

    fn submitted_at(transport: &FakeTransport) -> Vec<i64> {
        transport
            .submitted
            .lock()
            .unwrap()
            .iter()
            .map(|listen| listen.listened_at)
            .collect()
    }

    #[test]
    fn a_refused_listen_in_the_middle_is_quarantined_and_the_others_go_out() {
        let conn = queue_of(&[1, 2, 3, 4, 5]);
        let transport = FakeTransport::healthy().refusing(&[3]);
        let provider = ScrobbleProvider::ListenBrainz;

        assert_eq!(
            flush_pending(&conn, provider, &transport, "token").unwrap(),
            0
        );

        let mut sent = submitted_at(&transport);
        sent.sort_unstable();
        assert_eq!(sent, vec![1, 2, 4, 5]);
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
        assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 0);

        // The next flush does not offer the quarantined listen again.
        let requests_before = transport.submit_batches.lock().unwrap().len();
        flush_pending(&conn, provider, &transport, "token").unwrap();
        assert_eq!(
            transport.submit_batches.lock().unwrap().len(),
            requests_before
        );
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
    }

    #[test]
    fn a_listen_that_arrives_after_a_quarantine_is_submitted() {
        let conn = queue_of(&[1, 2]);
        let transport = FakeTransport::healthy().refusing(&[1]);
        let provider = ScrobbleProvider::ListenBrainz;
        flush_pending(&conn, provider, &transport, "token").unwrap();

        reprise_core::scrobbling::enqueue(&conn, &sample_listen(3)).unwrap();
        flush_pending(&conn, provider, &transport, "token").unwrap();

        assert_eq!(submitted_at(&transport), vec![2, 3]);
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
    }

    #[test]
    fn a_single_refused_listen_is_quarantined_without_a_split() {
        let conn = queue_of(&[1]);
        let transport = FakeTransport::healthy().refusing(&[1]);
        let provider = ScrobbleProvider::ListenBrainz;

        assert_eq!(
            flush_pending(&conn, provider, &transport, "token").unwrap(),
            0
        );

        assert_eq!(transport.submit_batches.lock().unwrap().len(), 1);
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
    }

    #[test]
    fn the_isolation_of_one_refused_listen_stays_logarithmic() {
        let conn = queue_of(&(1..=64).collect::<Vec<_>>());
        let transport = FakeTransport::healthy().refusing(&[37]);
        flush_pending(&conn, ScrobbleProvider::ListenBrainz, &transport, "token").unwrap();

        // The whole batch, then two halves per level over six levels.
        assert!(transport.submit_batches.lock().unwrap().len() <= 1 + 2 * 6);
        assert_eq!(submitted_at(&transport).len(), 63);
    }

    #[test]
    fn a_throttle_mid_isolation_stops_it_and_keeps_every_unsent_row() {
        let conn = queue_of(&[1, 2, 3, 4]);
        let transport = FakeTransport::healthy()
            .refusing(&[3])
            .first_submit(Err(TransportError::rejected(400)))
            .first_submit(Ok(()))
            .first_submit(Err(TransportError::Retryable(429)));
        let provider = ScrobbleProvider::ListenBrainz;

        assert!(matches!(
            flush_pending(&conn, provider, &transport, "token"),
            Err(FlushError::Transport(TransportError::Retryable(429)))
        ));

        // The accepted half is gone, the throttled half is untouched, and
        // nothing was quarantined on the strength of a 429.
        assert_eq!(submitted_at(&transport), vec![1, 2]);
        assert_eq!(scrobbling::pending_count_for(&conn, provider).unwrap(), 2);
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            0
        );
    }

    #[test]
    fn an_exhausted_isolation_budget_ends_the_drain_but_keeps_its_progress() {
        let all = (1..=200).collect::<Vec<_>>();
        let conn = queue_of(&all);
        let transport = FakeTransport::healthy().refusing(&all);
        let provider = ScrobbleProvider::ListenBrainz;

        assert!(matches!(
            flush_pending(&conn, provider, &transport, "token"),
            Err(FlushError::Transport(TransportError::Rejected { .. }))
        ));

        assert_eq!(
            transport.submit_batches.lock().unwrap().len(),
            1 + MAX_ISOLATION_REQUESTS
        );
        assert!(scrobbling::quarantined_count_for(&conn, provider).unwrap() > 0);
        assert!(scrobbling::pending_count_for(&conn, provider).unwrap() > 0);
    }

    #[test]
    fn a_queued_listen_with_invalid_metadata_is_quarantined_without_a_request() {
        let conn = queue_of(&[1, 2]);
        crate::test_db::connection(&conn)
            .execute(
                "UPDATE listenbrainz_queue SET artist_name = ' ' WHERE id = 1",
                [],
            )
            .unwrap();
        let transport = FakeTransport::healthy();
        let provider = ScrobbleProvider::ListenBrainz;

        assert_eq!(
            flush_pending(&conn, provider, &transport, "token").unwrap(),
            0
        );

        assert_eq!(submitted_at(&transport), vec![2]);
        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
    }

    #[test]
    fn a_single_listen_the_transport_calls_invalid_is_quarantined() {
        let conn = queue_of(&[1]);
        let transport = FakeTransport::healthy().first_submit(Err(
            TransportError::InvalidMetadata(scrobbling::MetadataError::Serialization),
        ));
        let provider = ScrobbleProvider::ListenBrainz;

        assert_eq!(
            flush_pending(&conn, provider, &transport, "token").unwrap(),
            0
        );

        assert_eq!(
            scrobbling::quarantined_count_for(&conn, provider).unwrap(),
            1
        );
    }

    #[test]
    fn retry_backoff_doubles_and_caps_at_five_minutes() {
        assert_eq!(next_backoff(Duration::from_secs(5)).as_secs(), 10);
        assert_eq!(next_backoff(Duration::from_secs(240)).as_secs(), 300);
        assert_eq!(next_backoff(Duration::from_secs(300)).as_secs(), 300);
    }

    #[test]
    fn new_work_wakes_backoff_and_preserves_latest_playing_now() {
        let (sender, receiver) = mpsc::channel();
        let track = sample_track();
        sender
            .send(WorkerCommand::PlayingNow(track.clone()))
            .unwrap();
        let mut backoff = INITIAL_BACKOFF;
        let mut deferred = None;
        assert_eq!(
            wait_for_retry(&receiver, &mut backoff, &mut deferred),
            Ok(())
        );
        assert_eq!(deferred, Some(track));
        assert_eq!(backoff, Duration::from_secs(10));

        sender.send(WorkerCommand::Stop).unwrap();
        assert_eq!(
            wait_for_retry(&receiver, &mut backoff, &mut deferred),
            Err(WorkerExit::Stopped)
        );
        drop(sender);
        assert_eq!(
            wait_for_retry(&receiver, &mut backoff, &mut deferred),
            Err(WorkerExit::CommandChannelClosed)
        );
    }

    mod worker_tests {
        include!("tests/scrobble_runtime_worker_tests.rs");
    }
}
