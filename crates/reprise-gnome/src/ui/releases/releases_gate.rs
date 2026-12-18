//! `NET-1a` for the Releases view: what the view shows and offers follows the
//! New Releases runtime's gate answer (module **and** the global gate).
//!
//! Release-cover cells fetch when they bind or map, so one that bound while
//! the gate was shut has nothing to wake it when the gate opens. The view
//! therefore re-renders on every change — the status page's "Fetch now" and
//! the footer follow the gate — and, when the gate opens, has the list rebind
//! its rows so the visible cells fetch the covers they went without.

use std::cell::Cell;
use std::rc::Rc;

use super::releases_view::{render_cache, Shared};
use crate::ui::artist_news::artist_news_worker::ArtistNewsRuntime;

pub(super) fn follow(shared: &Rc<Shared>, runtime: &ArtistNewsRuntime) {
    let alive = Rc::downgrade(shared);
    let target = alive.clone();
    // The subscription replays the current value at once; only a change acts.
    let previous = Cell::new(runtime.enabled.get());
    runtime.subscribe_enabled(
        move || alive.upgrade().is_some(),
        move |enabled| {
            if previous.replace(enabled) == enabled {
                return;
            }
            let Some(shared) = target.upgrade() else {
                return;
            };
            if let Err(error) = render_cache(&shared) {
                tracing::warn!(%error, "could not re-render Releases after the online gate changed");
            }
            if enabled {
                shared.model.rebind_all();
            }
        },
    );
}
