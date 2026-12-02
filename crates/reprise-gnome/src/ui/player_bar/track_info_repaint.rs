//! Forces a repaint of the whole title and artist rows when their text changes.
//!
//! At a fractional display scale (seen at 1.67 with GTK 4.24) a label's
//! glyphs reach about one device pixel above the bounds of the text node that
//! draws them. GTK repaints only what changed between two frames, measured by
//! those bounds. So when the crossfade stops drawing a title directly, the
//! top pixel row of that title is never cleared, and it stays on screen beside
//! a shorter title that replaces it until something else repaints the bar.
//!
//! The rows therefore carry a background in one of two parities. Flipping the
//! parity changes that background, which makes GTK repaint the full row
//! allocation in the same frame. Both backgrounds are the bar's own surface
//! colour at a sliver of alpha, so drawn over that surface they change no
//! pixel at all.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;

pub(super) const EVEN_CSS_CLASS: &str = "player-bar-repaint-even";
pub(super) const ODD_CSS_CLASS: &str = "player-bar-repaint-odd";

/// Both alphas stay above GDK's "clear" cut-off of 255/65535, below which GTK
/// skips a background entirely and a flip would change nothing.
pub(super) const EVEN_ALPHA: f64 = 0.0045;
pub(super) const ODD_ALPHA: f64 = 0.0055;

/// The two backgrounds, in the bar surface's colour (`SURFACE_CSS_CLASS`).
pub(super) fn css() -> String {
    format!(
        ".{EVEN_CSS_CLASS} {{ background-color: alpha(@headerbar_bg_color, {EVEN_ALPHA}); }}\n\
         .{ODD_CSS_CLASS} {{ background-color: alpha(@headerbar_bg_color, {ODD_ALPHA}); }}"
    )
}

/// Flips the repaint parity of `row`, so the next frame repaints all of it.
pub(super) fn flip(row: &impl IsA<gtk4::Widget>) {
    let row = row.as_ref();
    if row.has_css_class(EVEN_CSS_CLASS) {
        row.remove_css_class(EVEN_CSS_CLASS);
        row.add_css_class(ODD_CSS_CLASS);
    } else {
        row.remove_css_class(ODD_CSS_CLASS);
        row.add_css_class(EVEN_CSS_CLASS);
    }
}

/// Repaints the title and artist rows, at most once per frame.
///
/// Two flips before the same frame would cancel out and repaint nothing, and
/// that happens in practice: starting a crossfade skips the previous one,
/// whose completion asks for a repaint of its own. So a request made while one
/// is still waiting for its frame leaves that one standing.
#[derive(Clone)]
pub(super) struct TrackInfoRepaint {
    labels: [gtk4::Label; 2],
    pending: Rc<Cell<bool>>,
}

impl TrackInfoRepaint {
    /// Covers the rows that hold `title` and `artist`: each label's direct
    /// parent, which `player_bar_layout` builds as one box per label.
    pub(super) fn new(title: &gtk4::Label, artist: &gtk4::Label) -> Self {
        Self {
            labels: [title.clone(), artist.clone()],
            pending: Rc::new(Cell::new(false)),
        }
    }

    pub(super) fn request(&self) {
        if self.pending.get() {
            return;
        }
        for label in &self.labels {
            if let Some(row) = label.parent() {
                flip(&row);
            }
        }
        // An unmapped bar paints no frame that would clear the flag again.
        let [title, _] = &self.labels;
        if !title.is_mapped() {
            return;
        }
        self.pending.set(true);
        let pending = self.pending.clone();
        title.add_tick_callback(move |_, _| {
            pending.set(false);
            gtk4::glib::ControlFlow::Break
        });
    }
}

#[cfg(test)]
#[path = "track_info_repaint_tests.rs"]
mod tests;
