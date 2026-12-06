//! The per-display-frame answer: one FFI crossing instead of a tick followed
//! by two queries.

use super::{AndroidBassPressure, AndroidVisualEngine, AndroidVisualizerEvent};

/// What the phone reads after advancing the engine by one display frame.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AndroidVisualFrame {
    /// The same answer [`AndroidVisualEngine::tick`] gives.
    pub advanced: bool,
    /// [`AndroidVisualEngine::has_live_audio`], read right after the tick.
    pub has_live_audio: bool,
    /// [`AndroidVisualEngine::bass_pressure`], read right after the tick.
    pub bass_pressure: AndroidBassPressure,
    /// The engine clock, in milliseconds, at the moment of this answer. The
    /// phone subtracts it from each event's `at_ms` to place the event on its
    /// own monotonic clock.
    pub now_ms: u64,
    /// What happened since the previous frame, oldest first. Empty on almost
    /// every frame.
    pub events: Vec<AndroidVisualizerEvent>,
}

#[uniffi::export]
impl AndroidVisualEngine {
    /// Advances the engine like [`Self::tick`] and answers the two per-frame
    /// queries from the state that tick left behind, so Kotlin crosses the
    /// FFI boundary once per frame for all three.
    pub fn frame(&self) -> AndroidVisualFrame {
        let advanced = self.tick();
        let has_live_audio = self.has_live_audio();
        let bass_pressure = self.bass_pressure();
        // Last: the queries above can expire stale audio, which is an event.
        let (now_ms, events) = self.take_diagnostics();
        AndroidVisualFrame {
            advanced,
            has_live_audio,
            bass_pressure,
            now_ms,
            events,
        }
    }
}
