//! Bounds how long an adopted visualizer shape waits for a new stream to speak.

use std::time::Duration;

#[derive(Default)]
pub(crate) struct AdoptedShapeHold {
    phase: Phase,
    begun_at: Duration,
}

#[derive(Default)]
enum Phase {
    #[default]
    Inactive,
    AwaitingSignal {
        silent_samples: usize,
    },
    SignalArrived {
        silent_samples: usize,
    },
}

/// Where a hold stood, named for the diagnostics that report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldPhase {
    Inactive,
    AwaitingSignal,
    SignalArrived,
}

impl HoldPhase {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::AwaitingSignal => "awaiting_signal",
            Self::SignalArrived => "signal_arrived",
        }
    }
}

/// Why an active hold ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReleaseReason {
    /// The processor stopped waiting on its boundary window.
    BoundaryComplete,
    /// The stream stayed silent for longer than the boundary window.
    SilenceExceeded,
    /// `reset_audio_history` dropped it.
    HistoryReset,
    /// A decoded-stream boundary dropped it.
    StreamBoundary,
    /// Live audio went stale and dropped it.
    StaleExpiry,
    /// No PCM of the new stream arrived within the adoption bound, so the
    /// sample-counted window never ran.
    NoSignalTimeout,
}

impl ReleaseReason {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::BoundaryComplete => "boundary_complete",
            Self::SilenceExceeded => "silence_exceeded",
            Self::HistoryReset => "history_reset",
            Self::StreamBoundary => "stream_boundary",
            Self::StaleExpiry => "stale_expiry",
            Self::NoSignalTimeout => "no_signal_timeout",
        }
    }
}

/// What one analyzed live frame did to the hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HoldVerdict {
    /// No hold was active; nothing to report.
    Idle,
    Holding,
    /// The hold was active until this frame.
    Released(ReleaseReason),
}

impl HoldVerdict {
    pub(crate) fn holds(self) -> bool {
        self == Self::Holding
    }
}

impl AdoptedShapeHold {
    pub(crate) fn begin(&mut self, now: Duration) {
        self.phase = Phase::AwaitingSignal { silent_samples: 0 };
        self.begun_at = now;
    }

    /// Ends a hold that has waited longer than `bound` without any analyzed
    /// audio. The window `evaluate` counts is in samples, so a stream that
    /// delivers none would never end it. The clock runs from the adoption
    /// (`begin`), not from any resume since. Answers whether it ended one.
    pub(crate) fn expire_unheard(&mut self, now: Duration, bound: Duration) -> bool {
        let unheard = matches!(self.phase, Phase::AwaitingSignal { .. })
            && now.saturating_sub(self.begun_at) > bound;
        if unheard {
            self.clear();
        }
        unheard
    }

    /// Ends the hold and answers where it stood, so a caller can tell a
    /// release from clearing one that was never active.
    pub(crate) fn clear(&mut self) -> HoldPhase {
        let before = self.phase();
        self.phase = Phase::Inactive;
        before
    }

    pub(crate) fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Inactive)
    }

    pub(crate) fn phase(&self) -> HoldPhase {
        match self.phase {
            Phase::Inactive => HoldPhase::Inactive,
            Phase::AwaitingSignal { .. } => HoldPhase::AwaitingSignal,
            Phase::SignalArrived { .. } => HoldPhase::SignalArrived,
        }
    }

    pub(crate) fn evaluate(
        &mut self,
        boundary_waiting: bool,
        signal_present: bool,
        analyzed_samples: usize,
        boundary_window_samples: usize,
    ) -> HoldVerdict {
        if !self.is_active() {
            return HoldVerdict::Idle;
        }
        if !boundary_waiting {
            self.clear();
            return HoldVerdict::Released(ReleaseReason::BoundaryComplete);
        }

        match &mut self.phase {
            Phase::Inactive => HoldVerdict::Idle,
            Phase::SignalArrived { silent_samples } if signal_present => {
                *silent_samples = 0;
                HoldVerdict::Holding
            }
            Phase::SignalArrived { silent_samples } => {
                *silent_samples = silent_samples.saturating_add(analyzed_samples);
                if *silent_samples > boundary_window_samples {
                    self.clear();
                    HoldVerdict::Released(ReleaseReason::SilenceExceeded)
                } else {
                    HoldVerdict::Holding
                }
            }
            Phase::AwaitingSignal { .. } if signal_present => {
                self.phase = Phase::SignalArrived { silent_samples: 0 };
                HoldVerdict::Holding
            }
            Phase::AwaitingSignal { silent_samples } => {
                *silent_samples = silent_samples.saturating_add(analyzed_samples);
                if *silent_samples > boundary_window_samples {
                    self.clear();
                    HoldVerdict::Released(ReleaseReason::SilenceExceeded)
                } else {
                    HoldVerdict::Holding
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: usize = 1_000;

    #[test]
    fn an_inactive_hold_is_idle_on_every_tick_and_never_reports_a_release() {
        let mut hold = AdoptedShapeHold::default();

        for _ in 0..3 {
            assert_eq!(hold.evaluate(false, false, 100, WINDOW), HoldVerdict::Idle);
            assert_eq!(hold.evaluate(true, true, 100, WINDOW), HoldVerdict::Idle);
        }
    }

    #[test]
    fn a_boundary_that_stops_waiting_releases_the_hold_once() {
        let mut hold = AdoptedShapeHold::default();
        hold.begin(Duration::ZERO);

        assert_eq!(
            hold.evaluate(false, true, 100, WINDOW),
            HoldVerdict::Released(ReleaseReason::BoundaryComplete)
        );
        assert_eq!(hold.evaluate(false, true, 100, WINDOW), HoldVerdict::Idle);
    }

    #[test]
    fn silence_beyond_the_window_releases_a_hold_still_awaiting_a_signal() {
        let mut hold = AdoptedShapeHold::default();
        hold.begin(Duration::ZERO);

        assert_eq!(
            hold.evaluate(true, false, WINDOW, WINDOW),
            HoldVerdict::Holding
        );
        assert_eq!(
            hold.evaluate(true, false, 1, WINDOW),
            HoldVerdict::Released(ReleaseReason::SilenceExceeded)
        );
    }

    #[test]
    fn silence_beyond_the_window_releases_a_hold_after_its_signal_arrived() {
        let mut hold = AdoptedShapeHold::default();
        hold.begin(Duration::ZERO);
        assert_eq!(hold.evaluate(true, true, 100, WINDOW), HoldVerdict::Holding);
        assert_eq!(hold.phase(), HoldPhase::SignalArrived);

        assert_eq!(
            hold.evaluate(true, false, WINDOW, WINDOW),
            HoldVerdict::Holding
        );
        assert_eq!(
            hold.evaluate(true, false, 1, WINDOW),
            HoldVerdict::Released(ReleaseReason::SilenceExceeded)
        );
    }

    #[test]
    fn a_hold_awaiting_a_signal_expires_only_after_the_bound() {
        let mut hold = AdoptedShapeHold::default();
        hold.begin(Duration::from_secs(5));

        assert!(!hold.expire_unheard(Duration::from_secs(7), Duration::from_secs(2)));
        assert!(hold.is_active());
        assert!(hold.expire_unheard(Duration::from_millis(7_001), Duration::from_secs(2)));
        assert!(!hold.is_active());
    }

    #[test]
    fn a_hold_whose_signal_arrived_never_expires_by_the_clock() {
        let mut hold = AdoptedShapeHold::default();
        hold.begin(Duration::ZERO);
        hold.evaluate(true, true, 100, WINDOW);

        assert!(!hold.expire_unheard(Duration::from_secs(60), Duration::from_secs(2)));
        assert!(hold.is_active());
    }

    #[test]
    fn clearing_names_the_phase_it_ended() {
        let mut hold = AdoptedShapeHold::default();
        assert_eq!(hold.clear(), HoldPhase::Inactive);
        hold.begin(Duration::ZERO);
        assert_eq!(hold.clear(), HoldPhase::AwaitingSignal);
        assert!(!hold.is_active());
    }
}
