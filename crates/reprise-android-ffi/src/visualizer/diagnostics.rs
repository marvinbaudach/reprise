//! Edge-triggered diagnostics for the song-swipe bars (#1091).
//!
//! The engine records an event where something decides the bars' fate: a
//! history reset, an adopted-shape hold ending, the old stream going stale, the
//! first PCM of a new stream. Each is queued with the engine-clock time it
//! happened at and handed to Kotlin in the next `AndroidVisualFrame`, which
//! logs it under the `RepriseVisualizer` tag next to the lines Kotlin
//! already writes. Nothing here logs per tick: an event exists only at an edge.
//!
//! Rust's own `tracing` sink writes under the `Reprise` tag and has no clock the
//! phone's logcat shares, so the events travel to Kotlin instead, riding the
//! per-frame record that already crosses the FFI boundary.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use reprise_core::playback::SPECTRUM_BAND_COUNT;

use super::adopted_shape_hold::{HoldPhase, ReleaseReason};
use super::clock::MonotonicClock;
use super::{AndroidVisualEngine, VisualState, LIVE_AUDIO_STALE_AFTER};

/// Events held between two frames. Frames stop while a panel is not drawn,
/// but resets and PCM keep arriving, so the queue must not grow without bound.
pub(crate) const MAX_PENDING_EVENTS: usize = 64;

/// One diagnostic line, before Kotlin adds the phone's own monotonic time.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AndroidVisualizerEvent {
    /// Engine-clock milliseconds at which the event happened.
    pub at_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum VisualizerEvent {
    HistoryReset {
        hold: HoldPhase,
        has_live_audio: bool,
    },
    HoldReleased {
        reason: ReleaseReason,
        displayed_mean: f32,
        /// `None` where no smoother output exists at that moment.
        smoother_mean: Option<f32>,
    },
    FirstLivePcm {
        generation: u64,
    },
    StaleExpiry {
        silent_for_ms: Option<u64>,
        intent: &'static str,
        hold: HoldPhase,
    },
    Dropped {
        count: usize,
    },
}

impl fmt::Display for VisualizerEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HistoryReset {
                hold,
                has_live_audio,
            } => write!(
                f,
                "resetAudioHistory hold={} hasLiveAudio={has_live_audio}",
                hold.label()
            ),
            Self::HoldReleased {
                reason,
                displayed_mean,
                smoother_mean,
            } => {
                write!(
                    f,
                    "holdReleased reason={} displayedMean={displayed_mean:.3} smootherMean=",
                    reason.label()
                )?;
                match smoother_mean {
                    Some(mean) => write!(f, "{mean:.3}"),
                    None => f.write_str("n/a"),
                }
            }
            Self::FirstLivePcm { generation } => write!(f, "firstLivePcm generation={generation}"),
            Self::StaleExpiry {
                silent_for_ms,
                intent,
                hold,
            } => {
                f.write_str("staleExpiry silentMs=")?;
                match silent_for_ms {
                    Some(ms) => write!(f, "{ms}")?,
                    None => f.write_str("n/a")?,
                }
                write!(
                    f,
                    " staleAfterMs={} intent={intent} hold={}",
                    LIVE_AUDIO_STALE_AFTER.as_millis(),
                    hold.label()
                )
            }
            Self::Dropped { count } => write!(f, "eventsDropped count={count}"),
        }
    }
}

/// The events waiting for the next frame, oldest first.
#[derive(Default)]
pub(crate) struct EventLog {
    pending: Vec<(Duration, VisualizerEvent)>,
    dropped: usize,
}

impl EventLog {
    pub(crate) fn record(&mut self, at: Duration, event: VisualizerEvent) {
        if self.pending.len() >= MAX_PENDING_EVENTS {
            self.dropped = self.dropped.saturating_add(1);
        } else {
            self.pending.push((at, event));
        }
    }

    fn take(&mut self, now: Duration) -> Vec<(Duration, VisualizerEvent)> {
        let mut events = std::mem::take(&mut self.pending);
        let dropped = std::mem::take(&mut self.dropped);
        if dropped > 0 {
            events.push((now, VisualizerEvent::Dropped { count: dropped }));
        }
        events
    }
}

/// Notices the first PCM block of each stream generation on the audio thread,
/// where taking the display lock would change how contention drops audio.
///
/// Two generations that both start between frames report only the later one;
/// a diagnostic line is not worth a lock on the audio path.
///
/// The generation, its time and the "not yet reported" flag live in one
/// atomic word, so the frame thread can never read one generation with
/// another's time, and a take clears the flag in the same step that reads the
/// pair. Layout, high to low: 1 flag bit, [`STAMP_BITS`] of `generation + 1`
/// (zero means none yet), [`TIME_BITS`] of milliseconds. The generation wraps
/// after [`STAMP_MODULUS`] values, far beyond the swipes of one session, and
/// the time saturates after about 35 years of engine uptime. Only the audio
/// thread calls `observe`; any thread may `take`.
#[derive(Default)]
pub(crate) struct FirstPcmProbe {
    word: AtomicU64,
}

const STAMP_BITS: u32 = 23;
const TIME_BITS: u32 = 40;
const TIME_MASK: u64 = (1 << TIME_BITS) - 1;
const STAMP_MASK: u64 = (1 << STAMP_BITS) - 1;
/// Stamps run `1..=STAMP_MASK`, so a wrapped generation never reads as "none".
const STAMP_MODULUS: u64 = STAMP_MASK;
const UNREPORTED: u64 = 1 << (STAMP_BITS + TIME_BITS);

impl FirstPcmProbe {
    /// Records `generation` the first time it is seen. The clock is only read
    /// then, so the common block of an already-seen generation reads none.
    pub(crate) fn observe(&self, generation: u64, clock: &dyn MonotonicClock) {
        let stamp = generation % STAMP_MODULUS + 1;
        if (self.word.load(Ordering::Relaxed) >> TIME_BITS) & STAMP_MASK == stamp {
            return;
        }
        let at_ms = millis(clock.now()).min(TIME_MASK);
        self.word
            .store(UNREPORTED | (stamp << TIME_BITS) | at_ms, Ordering::Relaxed);
    }

    fn take(&self) -> Option<(Duration, VisualizerEvent)> {
        let word = self.word.fetch_and(!UNREPORTED, Ordering::Relaxed);
        if word & UNREPORTED == 0 {
            return None;
        }
        let generation = (word >> TIME_BITS) & STAMP_MASK;
        let at = Duration::from_millis(word & TIME_MASK);
        Some((
            at,
            VisualizerEvent::FirstLivePcm {
                generation: generation - 1,
            },
        ))
    }
}

fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub(crate) fn mean(bands: &[f32; SPECTRUM_BAND_COUNT]) -> f32 {
    bands.iter().sum::<f32>() / SPECTRUM_BAND_COUNT as f32
}

impl VisualState {
    /// Reports a hold that just ended, with what the screen shows right now.
    pub(crate) fn report_hold_release(
        &mut self,
        reason: ReleaseReason,
        at: Duration,
        smoother_mean: Option<f32>,
    ) {
        let displayed_mean = mean(self.engine.current_bands());
        self.diagnostics.record(
            at,
            VisualizerEvent::HoldReleased {
                reason,
                displayed_mean,
                smoother_mean,
            },
        );
    }
}

impl AndroidVisualEngine {
    /// Drains what happened since the last frame, in the order it happened,
    /// and the engine clock it is measured on.
    pub(crate) fn take_diagnostics(&self) -> (u64, Vec<AndroidVisualizerEvent>) {
        let now = self.clock.now();
        let mut events = self.lock().diagnostics.take(now);
        events.extend(self.first_pcm.take());
        events.sort_by_key(|(at, _)| *at);
        let events = events
            .into_iter()
            .map(|(at, event)| AndroidVisualizerEvent {
                at_ms: millis(at),
                text: event.to_string(),
            })
            .collect();
        (millis(now), events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StepClock {
        at: Duration,
        reads: AtomicU64,
    }

    impl StepClock {
        fn at(at: Duration) -> Self {
            Self {
                at,
                reads: AtomicU64::new(0),
            }
        }
    }

    impl MonotonicClock for StepClock {
        fn now(&self) -> Duration {
            self.reads.fetch_add(1, Ordering::Relaxed);
            self.at
        }
    }

    #[test]
    fn events_beyond_the_bound_are_counted_not_queued() {
        let mut log = EventLog::default();
        for _ in 0..MAX_PENDING_EVENTS + 3 {
            log.record(
                Duration::ZERO,
                VisualizerEvent::FirstLivePcm { generation: 0 },
            );
        }

        let events = log.take(Duration::from_millis(5));

        assert_eq!(events.len(), MAX_PENDING_EVENTS + 1);
        assert_eq!(
            events.last().map(|(_, event)| event),
            Some(&VisualizerEvent::Dropped { count: 3 })
        );
        assert!(log.take(Duration::from_millis(6)).is_empty());
    }

    #[test]
    fn the_probe_reports_a_generation_once_and_the_next_generation_again() {
        let probe = FirstPcmProbe::default();

        probe.observe(0, &StepClock::at(Duration::from_millis(10)));
        probe.observe(0, &StepClock::at(Duration::from_millis(30)));
        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(10),
                VisualizerEvent::FirstLivePcm { generation: 0 }
            ))
        );
        assert_eq!(probe.take(), None);
        probe.observe(0, &StepClock::at(Duration::from_millis(40)));
        assert_eq!(probe.take(), None);

        probe.observe(1, &StepClock::at(Duration::from_millis(50)));
        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(50),
                VisualizerEvent::FirstLivePcm { generation: 1 }
            ))
        );
    }

    #[test]
    fn the_probe_reports_the_later_of_two_generations_between_frames_with_its_own_time() {
        let probe = FirstPcmProbe::default();

        probe.observe(4, &StepClock::at(Duration::from_millis(100)));
        probe.observe(5, &StepClock::at(Duration::from_millis(250)));

        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(250),
                VisualizerEvent::FirstLivePcm { generation: 5 }
            ))
        );
        assert_eq!(probe.take(), None);
    }

    #[test]
    fn the_probe_reads_the_clock_only_for_a_new_generation() {
        let probe = FirstPcmProbe::default();
        let clock = StepClock::at(Duration::from_millis(7));

        probe.observe(3, &clock);
        probe.observe(3, &clock);
        probe.observe(3, &clock);
        assert_eq!(clock.reads.load(Ordering::Relaxed), 1);

        probe.observe(4, &clock);
        assert_eq!(clock.reads.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn the_probe_round_trips_extreme_pairs_and_wraps_without_reading_as_none() {
        let probe = FirstPcmProbe::default();
        let last_time = Duration::from_millis(TIME_MASK);

        probe.observe(STAMP_MODULUS - 1, &StepClock::at(last_time));
        assert_eq!(
            probe.take(),
            Some((
                last_time,
                VisualizerEvent::FirstLivePcm {
                    generation: STAMP_MODULUS - 1
                }
            ))
        );

        probe.observe(STAMP_MODULUS, &StepClock::at(Duration::from_millis(1)));
        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(1),
                VisualizerEvent::FirstLivePcm { generation: 0 }
            ))
        );

        probe.observe(9, &StepClock::at(Duration::MAX));
        assert_eq!(probe.take().map(|(at, _)| at), Some(last_time));
    }

    #[test]
    fn a_concurrent_take_never_pairs_a_generation_with_another_generations_time() {
        const GENERATIONS: u64 = 20_000;
        let probe = std::sync::Arc::new(FirstPcmProbe::default());
        let writer = {
            let probe = std::sync::Arc::clone(&probe);
            std::thread::spawn(move || {
                for generation in 0..GENERATIONS {
                    probe.observe(
                        generation,
                        &StepClock::at(Duration::from_millis(generation)),
                    );
                }
            })
        };

        let mut last_reported = None;
        while !writer.is_finished() || last_reported != Some(GENERATIONS - 1) {
            if let Some((at, VisualizerEvent::FirstLivePcm { generation })) = probe.take() {
                assert_eq!(at, Duration::from_millis(generation));
                assert!(last_reported.is_none_or(|last| generation > last));
                last_reported = Some(generation);
            }
        }
        assert!(writer.join().is_ok());
        assert_eq!(probe.take(), None);
    }
}
