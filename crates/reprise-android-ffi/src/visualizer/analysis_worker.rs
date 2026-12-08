//! Runs the live-PCM analysis (the FFT behind each frame's bars) on its own
//! thread, so the display tick that Kotlin drives on the UI thread never waits
//! for it.
//!
//! The tick hands over the time it owes ([`AnalysisWorker::submit`]) and takes
//! whatever finished frame is ready ([`AnalysisWorker::take_ready`]); neither
//! call waits for an analysis. The worker consumes the owed time under the
//! `live_audio` lock, exactly as the tick used to, and publishes the result
//! for the next tick. A tick that finds nothing ready holds the previous frame.
//!
//! The worker shares only the `live_audio` slot and the stream generation with
//! the engine, never the engine itself, so dropping the engine drops the
//! worker, which stops and joins its thread.

use std::mem;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::live_audio::{AnalyzedLiveFrame, LiveAudioState};
use super::try_lock_recovering;

const WORKER_THREAD_NAME: &str = "reprise-visualizer-analysis";

/// A finished frame and the decoded stream it was analyzed from.
struct PublishedFrame {
    generation: u64,
    frame: AnalyzedLiveFrame,
}

struct Shared {
    live_audio: Arc<Mutex<Option<LiveAudioState>>>,
    stream_generation: Arc<AtomicU64>,
    /// Display time the ticks have handed over and no job has consumed yet.
    owed_nanos: AtomicU64,
    /// A tick asked for a job that has not started.
    requested: AtomicBool,
    /// The worker is between claiming a request and publishing its result.
    busy: AtomicBool,
    stop: AtomicBool,
    ready: Mutex<Option<PublishedFrame>>,
}

enum ThreadSlot {
    NotStarted,
    Running(JoinHandle<()>),
    /// The thread could not be started: analysis runs on the ticking thread,
    /// which is the behaviour before the worker existed.
    Inline,
}

pub(super) struct AnalysisWorker {
    shared: Arc<Shared>,
    thread: Mutex<ThreadSlot>,
    /// Set by the first PCM block: an engine that never receives PCM (a panel
    /// showing stored analysis) never starts a thread.
    pcm_seen: AtomicBool,
    /// Tests wait for each job so a tick still shows its own analysis; the
    /// tests of the non-blocking property switch this off.
    #[cfg(test)]
    settle_after_submit: AtomicBool,
}

impl AnalysisWorker {
    pub(super) fn new(
        live_audio: Arc<Mutex<Option<LiveAudioState>>>,
        stream_generation: Arc<AtomicU64>,
    ) -> Self {
        Self {
            shared: Arc::new(Shared {
                live_audio,
                stream_generation,
                owed_nanos: AtomicU64::new(0),
                requested: AtomicBool::new(false),
                busy: AtomicBool::new(false),
                stop: AtomicBool::new(false),
                ready: Mutex::new(None),
            }),
            thread: Mutex::new(ThreadSlot::NotStarted),
            pcm_seen: AtomicBool::new(false),
            #[cfg(test)]
            settle_after_submit: AtomicBool::new(true),
        }
    }

    pub(super) fn note_pcm_buffered(&self) {
        self.pcm_seen.store(true, Ordering::Release);
    }

    /// Hands `elapsed` of display time to the worker and wakes it. Never waits
    /// for an analysis in progress; the time simply adds to what is owed.
    pub(super) fn submit(&self, elapsed: Duration) {
        if !self.pcm_seen.load(Ordering::Acquire) {
            return;
        }
        let nanos = u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX);
        // `fetch_update` cannot fail with a closure that always answers `Some`.
        let _ = self
            .shared
            .owed_nanos
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |owed| {
                Some(owed.saturating_add(nanos))
            });
        self.shared.requested.store(true, Ordering::SeqCst);

        let mut thread = self.lock_thread();
        if matches!(*thread, ThreadSlot::NotStarted) {
            *thread = spawn_worker(&self.shared);
        }
        match &*thread {
            ThreadSlot::Running(handle) => handle.thread().unpark(),
            ThreadSlot::NotStarted | ThreadSlot::Inline => {
                drop(thread);
                run_requested_job(&self.shared);
            }
        }
        #[cfg(test)]
        self.settle_if_enabled();
    }

    /// The latest finished frame of `generation`, if one is ready. A frame of
    /// another stream is dropped, and so is the frame behind a contended slot
    /// until the next tick.
    pub(super) fn take_ready(&self, generation: u64) -> Option<AnalyzedLiveFrame> {
        let mut ready = try_lock_recovering(&self.shared.ready)?;
        ready
            .take()
            .filter(|published| published.generation == generation)
            .map(|published| published.frame)
    }

    /// Drops a finished frame nobody will show, so it cannot surface later.
    pub(super) fn discard_ready(&self) {
        self.shared.lock_ready().take();
    }

    fn lock_thread(&self) -> std::sync::MutexGuard<'_, ThreadSlot> {
        self.thread.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Shared {
    fn lock_ready(&self) -> std::sync::MutexGuard<'_, Option<PublishedFrame>> {
        self.ready.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Replaces the unshown frame, if any. What the replaced frame counted must
    /// not vanish: the adopted-shape hold measures its silence window in
    /// analyzed samples and ends on any signal.
    fn publish(&self, mut published: PublishedFrame) {
        let mut ready = self.lock_ready();
        if let Some(replaced) = ready.take() {
            if replaced.generation == published.generation {
                published.frame.analyzed_samples = published
                    .frame
                    .analyzed_samples
                    .saturating_add(replaced.frame.analyzed_samples);
                published.frame.signal_present |= replaced.frame.signal_present;
            }
        }
        *ready = Some(published);
    }
}

fn spawn_worker(shared: &Arc<Shared>) -> ThreadSlot {
    let worker_shared = Arc::clone(shared);
    match thread::Builder::new()
        .name(WORKER_THREAD_NAME.to_owned())
        .spawn(move || worker_loop(&worker_shared))
    {
        Ok(handle) => ThreadSlot::Running(handle),
        Err(error) => {
            tracing::warn!(%error, "visualizer analysis thread did not start; analysing on the display tick");
            ThreadSlot::Inline
        }
    }
}

fn worker_loop(shared: &Shared) {
    while !shared.stop.load(Ordering::SeqCst) {
        // Before claiming the request, so a caller that sees neither flag set
        // knows no job is pending.
        shared.busy.store(true, Ordering::SeqCst);
        run_requested_job(shared);
        shared.busy.store(false, Ordering::SeqCst);
        // An unpark that arrived since the claim leaves its token, so this
        // returns at once instead of losing the wake-up.
        thread::park();
    }
}

fn run_requested_job(shared: &Shared) {
    if !shared.requested.swap(false, Ordering::SeqCst) {
        return;
    }
    let published = {
        let mut live_audio_slot = shared
            .live_audio
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // After the lock: ticks that arrived while this job waited for it are
        // analyzed by this job instead of a second one.
        let owed = Duration::from_nanos(shared.owed_nanos.swap(0, Ordering::SeqCst));
        let generation = shared.stream_generation.load(Ordering::Acquire);
        live_audio_slot
            .as_mut()
            .and_then(|live_audio| {
                if live_audio.stream_generation != generation {
                    live_audio.reset();
                    live_audio.stream_generation = generation;
                    return None;
                }
                live_audio.analyze_elapsed(owed)
            })
            .map(|frame| PublishedFrame { generation, frame })
    };
    if let Some(published) = published {
        shared.publish(published);
    }
}

impl Drop for AnalysisWorker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let slot = self
            .thread
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if let ThreadSlot::Running(handle) = mem::replace(slot, ThreadSlot::NotStarted) {
            handle.thread().unpark();
            // A worker that panicked has nothing left to clean up.
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
impl AnalysisWorker {
    pub(super) fn set_settle_after_submit_for_testing(&self, settle: bool) {
        self.settle_after_submit.store(settle, Ordering::SeqCst);
    }

    fn settle_if_enabled(&self) {
        if self.settle_after_submit.load(Ordering::SeqCst) {
            self.settle_for_testing();
        }
    }

    /// Blocks until every submitted job has published.
    pub(super) fn settle_for_testing(&self) {
        const GIVE_UP_AFTER: Duration = Duration::from_secs(10);
        let started = std::time::Instant::now();
        while self.shared.requested.load(Ordering::SeqCst)
            || self.shared.busy.load(Ordering::SeqCst)
        {
            if started.elapsed() > GIVE_UP_AFTER {
                return;
            }
            thread::yield_now();
        }
    }

    /// Dead once the worker thread has exited and the engine let go of it.
    pub(super) fn liveness_probe_for_testing(&self) -> std::sync::Weak<impl Sized> {
        Arc::downgrade(&self.shared)
    }
}

/// The handles the tests of `visualizer_tests` reach the worker through; they
/// live outside `visualizer`, so the worker's own fields stay private.
#[cfg(test)]
impl super::AndroidVisualEngine {
    pub(crate) fn set_analysis_settling_for_testing(&self, settle: bool) {
        self.analysis.set_settle_after_submit_for_testing(settle);
    }

    pub(crate) fn settle_analysis_for_testing(&self) {
        self.analysis.settle_for_testing();
    }

    pub(crate) fn take_ready_frame_for_testing(&self) -> Option<AnalyzedLiveFrame> {
        self.analysis.take_ready(self.current_stream_generation())
    }

    /// Dead once the worker thread has exited and the engine let go of it.
    pub(crate) fn analysis_liveness_probe_for_testing(&self) -> std::sync::Weak<impl Sized> {
        self.analysis.liveness_probe_for_testing()
    }
}
