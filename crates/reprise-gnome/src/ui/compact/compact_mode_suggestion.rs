//! Once-per-session Compact Mode suggestion for constrained Library windows.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;

use super::minimal_view::MinimalView;

const SUGGEST_MAX_WIDTH: i32 = 680;
const SUGGEST_MAX_HEIGHT: i32 = 580;

fn take_suggestion(shown: &Cell<bool>, library_mode: bool, compact_available: bool) -> bool {
    library_mode && compact_available && !shown.replace(true)
}

pub(in crate::ui) fn install(
    window: &adw::ApplicationWindow,
    overlay: &adw::ToastOverlay,
    mode: &Rc<MinimalView>,
    compact_available: bool,
) {
    let shown = Rc::new(Cell::new(false));
    let overlay = overlay.downgrade();
    let mode = Rc::downgrade(mode);
    let check_size: Rc<dyn Fn(&adw::ApplicationWindow)> = Rc::new(move |window| {
        if window.width() <= 0 || window.height() <= 0 {
            return;
        }
        if window.width() > SUGGEST_MAX_WIDTH && window.height() > SUGGEST_MAX_HEIGHT {
            return;
        }
        let Some(mode) = mode.upgrade() else {
            return;
        };
        if !take_suggestion(&shown, mode.is_library_mode(), compact_available) {
            return;
        }
        let Some(overlay) = overlay.upgrade() else {
            return;
        };
        let toast = crate::ui::toasts::plain(&crate::ui::strings::text(
            crate::ui::strings::COMPACT_MODE_SUGGESTION,
        ));
        toast.set_button_label(Some(&crate::ui::strings::text(
            crate::ui::strings::USE_COMPACT_MODE,
        )));
        toast.set_action_name(Some("win.toggle-minimal-view"));
        overlay.add_toast(toast);
    });
    watch_size(window, check_size);
}

/// Calls `check` after every layout of the window's surface.
///
/// A window breakpoint cannot carry the offer: a window applies only one of its
/// breakpoints at a time, so the side-panel breakpoint would shadow it
/// (MINI-5). The surface is laid out for a window born small as well as for one
/// shrunk later.
fn watch_size(window: &adw::ApplicationWindow, check: Rc<dyn Fn(&adw::ApplicationWindow)>) {
    let watch_surface = move |window: &adw::ApplicationWindow| {
        let Some(surface) = window.surface() else {
            return;
        };
        let window = window.downgrade();
        let check = check.clone();
        surface.connect_layout(move |_, _, _| {
            let window = window.clone();
            let check = check.clone();
            // The toast is added outside the layout pass it was noticed in.
            gtk4::glib::idle_add_local_once(move || {
                if let Some(window) = window.upgrade() {
                    check(&window);
                }
            });
        });
    };
    if window.is_realized() {
        watch_surface(window);
    }
    window.connect_realize(watch_surface);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mini_5_suggestion_is_explicit_available_and_once_per_session() {
        let shown = Cell::new(false);

        assert!(!take_suggestion(&shown, true, false));
        assert!(
            !shown.get(),
            "an unavailable compact player must not consume the prompt"
        );
        assert!(!take_suggestion(&shown, false, true));
        assert!(
            !shown.get(),
            "Compact Mode must not prompt while already active"
        );
        assert!(take_suggestion(&shown, true, true));
        assert!(shown.get());
        assert!(!take_suggestion(&shown, true, true));
    }

    #[test]
    fn mini_5_both_offer_thresholds_are_reachable_above_the_window_minimum() {
        use reprise_core::library::session::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH};

        for (axis, threshold, minimum) in [
            ("width", SUGGEST_MAX_WIDTH, MIN_WINDOW_WIDTH),
            ("height", SUGGEST_MAX_HEIGHT, MIN_WINDOW_HEIGHT),
        ] {
            assert!(
                threshold >= minimum,
                "the {axis} arm offers Compact Mode at {threshold}px or less, but the window \
                 never gets smaller than {minimum}px"
            );
        }
    }
}
