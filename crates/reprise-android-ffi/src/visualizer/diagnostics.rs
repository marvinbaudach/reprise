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
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use reprise_core::playback::SPECTRUM_BAND_COUNT;

use super::adopted_shape_hold::{HoldPhase, ReleaseReason};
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
#[derive(Default)]
pub(crate) struct FirstPcmProbe {
    /// `generation + 1` of the last block seen; zero means none yet.
    seen: AtomicU64,
    at_nanos: AtomicU64,
    unreported: AtomicBool,
}

impl FirstPcmProbe {
    pub(crate) fn observe(&self, generation: u64, at: Duration) {
        let stamp = generation.wrapping_add(1);
        if self.seen.swap(stamp, Ordering::Relaxed) == stamp {
            return;
        }
        self.at_nanos.store(nanos(at), Ordering::Relaxed);
        self.unreported.store(true, Ordering::Release);
    }

    fn take(&self) -> Option<(Duration, VisualizerEvent)> {
        if !self.unreported.swap(false, Ordering::Acquire) {
            return None;
        }
        let generation = self.seen.load(Ordering::Relaxed).wrapping_sub(1);
        let at = Duration::from_nanos(self.at_nanos.load(Ordering::Relaxed));
        Some((at, VisualizerEvent::FirstLivePcm { generation }))
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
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

        probe.observe(0, Duration::from_millis(10));
        probe.observe(0, Duration::from_millis(30));
        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(10),
                VisualizerEvent::FirstLivePcm { generation: 0 }
            ))
        );
        assert_eq!(probe.take(), None);

        probe.observe(1, Duration::from_millis(50));
        assert_eq!(
            probe.take(),
            Some((
                Duration::from_millis(50),
                VisualizerEvent::FirstLivePcm { generation: 1 }
            ))
        );
    }
}
