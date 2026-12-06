//! Where the engine's live presentation is reset: a decoded-stream boundary, a
//! state catching up to one, and live audio going stale.

use std::time::Duration;

use super::adopted_shape_hold::{HoldPhase, ReleaseReason};
use super::diagnostics::VisualizerEvent;
use super::{silent_pressure, PlaybackIntent, VisualState, LIVE_AUDIO_STALE_AFTER};

/// Resets CAVA/bass-detector bookkeeping shared by two different callers: a
/// genuine decoded-stream boundary (`reset_audio_stream`, `note_track_changed`,
/// or any state catching up to one of those through
/// [`reconcile_stream_generation`] — `reset_audio_history` deliberately does
/// not go through here at all, so a later reconciliation cannot mistake its
/// own generation bump for one) and ordinary live-audio staleness
/// (`expire_stale_live_audio`), which bumps nothing and calls this with the
/// same generation. Only the former holds the display
/// (see `awaiting_stream_after_reset`'s doc): staleness during otherwise
/// uninterrupted live playback keeps its existing paused/idle fallback
/// instead, exactly as before this fix — a stall that never speaks again
/// must not freeze the screen forever just because live audio happened to go
/// quiet for one measurement.
pub(super) fn reset_live_presentation(
    state: &mut VisualState,
    stream_generation: u64,
    now: Duration,
    holds_display: bool,
) {
    state.stream_generation = stream_generation;
    if state.adopted_shape_hold.clear() != HoldPhase::Inactive {
        let reason = if holds_display {
            ReleaseReason::StreamBoundary
        } else {
            ReleaseReason::StaleExpiry
        };
        state.report_hold_release(reason, now, None);
    }
    state.has_live_audio = false;
    state.last_live_audio_at = None;
    state.live_pressure = silent_pressure();
    state.engine.set_retain_paused_live_shape(false);
    // Only a stream that is playing has a picture worth holding: a boundary
    // that lands while paused or stopped must let the resting projection show,
    // or a later resume would snap the old picture back on screen.
    state.awaiting_stream_after_reset = holds_display && state.playing;
    let has_audio = state.has_audio(now);
    state.set_engine_playing(state.playing && has_audio, now);
}

pub(super) fn reconcile_stream_generation(
    state: &mut VisualState,
    stream_generation: u64,
    now: Duration,
) {
    if state.stream_generation != stream_generation {
        reset_live_presentation(state, stream_generation, now, true);
    }
}

pub(super) fn expire_stale_live_audio(state: &mut VisualState, now: Duration) {
    if state.has_live_audio && !live_audio_is_current(state, now) {
        // Once per expiry: the reset below clears `has_live_audio`, which is
        // what lets this branch be reached.
        let intent = match state.playback_intent {
            PlaybackIntent::Unknown => "unknown",
            PlaybackIntent::Playing => "playing",
            PlaybackIntent::Paused => "paused",
        };
        let event = VisualizerEvent::StaleExpiry {
            silent_for_ms: state.last_live_audio_at.map(|last| {
                u64::try_from(now.saturating_sub(last).as_millis()).unwrap_or(u64::MAX)
            }),
            intent,
            hold: state.adopted_shape_hold.phase(),
        };
        state.diagnostics.record(now, event);
        reset_live_presentation(state, state.stream_generation, now, false);
    }
}

fn live_audio_is_current(state: &VisualState, now: Duration) -> bool {
    state.has_live_audio
        && (state.playback_intent == PlaybackIntent::Paused
            || state
                .last_live_audio_at
                .is_some_and(|last| now.saturating_sub(last) < LIVE_AUDIO_STALE_AFTER))
}
