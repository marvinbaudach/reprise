//! `NET-1a` for release covers: a Cover Art Archive request needs the New
//! Releases module **and** the global online-sources gate.
//!
//! A release-cover cell has no database handle, so it asks this mirror of
//! `ArtistNewsRuntime.enabled` instead. The runtime owns the value — it is
//! `network_allowed_or_off(NEW_RELEASES_MODULE)` and is recomputed whenever
//! the gate or the module flips — and publishes every change here. GTK cells
//! live on the main thread, so a thread-local is the whole sharing story.
//! Until a runtime has published, the answer is "not allowed".

use std::cell::Cell;

thread_local! {
    static NETWORK_ALLOWED: Cell<bool> = const { Cell::new(false) };
}

pub(in crate::ui) fn set_network_allowed(allowed: bool) {
    NETWORK_ALLOWED.with(|slot| slot.set(allowed));
}

pub(in crate::ui) fn network_allowed() -> bool {
    NETWORK_ALLOWED.with(Cell::get)
}
