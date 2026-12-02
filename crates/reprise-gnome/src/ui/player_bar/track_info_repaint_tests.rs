use super::*;
use crate::ui::player_bar::PlayerBar;
use std::time::Duration;

/// GDK treats an alpha below 255/65535 as clear and draws no background.
const GDK_CLEAR_ALPHA: f64 = 255.0 / 65535.0;

#[test]
fn the_two_backgrounds_differ_and_neither_is_skipped_as_clear() {
    assert_ne!(
        EVEN_ALPHA, ODD_ALPHA,
        "a flip between equal backgrounds repaints nothing"
    );
    for alpha in [EVEN_ALPHA, ODD_ALPHA] {
        assert!(
            alpha > GDK_CLEAR_ALPHA,
            "{alpha} is drawn as no background at all"
        );
        assert!(alpha < 0.01, "{alpha} is more than a sliver");
    }
    let css = css();
    assert!(css.contains(EVEN_CSS_CLASS) && css.contains(ODD_CSS_CLASS));
    assert!(
        css.matches("@headerbar_bg_color").count() == 2,
        "both backgrounds must be the bar surface's own colour, so they change no pixel"
    );
}

fn parity(label: &gtk4::Label) -> Option<&'static str> {
    let row = label.parent()?;
    if row.has_css_class(EVEN_CSS_CLASS) {
        Some(EVEN_CSS_CLASS)
    } else if row.has_css_class(ODD_CSS_CLASS) {
        Some(ODD_CSS_CLASS)
    } else {
        None
    }
}

fn pump_until(condition: impl Fn() -> bool) {
    for _ in 0..600 {
        if condition() {
            return;
        }
        let main_loop = gtk4::glib::MainLoop::new(None, false);
        let quit = main_loop.clone();
        gtk4::glib::timeout_add_local_once(Duration::from_millis(5), move || quit.quit());
        main_loop.run();
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn a_track_change_repaints_both_rows_as_the_fade_starts_and_ends() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let settings = gtk4::Settings::default().unwrap();
    let previous = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(true);

    let bar = PlayerBar::new();
    let window = gtk4::Window::new();
    window.set_child(Some(bar.widget()));
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}
    let links = || {
        crate::ui::playing_links::player_bar_labels(
            crate::ui::playback::preview::PlaybackMode::Queue,
            crate::ui::playing_links::LinkAvailability {
                artist: true,
                album: true,
            },
        )
    };

    bar.set_track("A considerably longer first title", "Artist", links());
    // Settle completely, as a running app does between two tracks: the fade-in
    // has reported `done` (one frame after its end value) and that frame is
    // painted, so the next change cannot lean on finishing this animation.
    let first_fading_in = || bar.title_label.text() != "" && bar.title_label.opacity() < 1.0;
    pump_until(first_fading_in);
    let first_during_fade_in = parity(&bar.title_label);
    pump_until(|| parity(&bar.title_label) != first_during_fade_in);
    assert_ne!(
        parity(&bar.title_label),
        first_during_fade_in,
        "the first fade-in never ended"
    );
    let painted = || !bar.track_info_repaint.pending.get();
    pump_until(painted);
    assert!(
        painted(),
        "no frame was painted after the first title settled"
    );
    let settled = parity(&bar.title_label);
    assert!(
        settled.is_some(),
        "a settled title row carries a repaint parity"
    );

    // The outgoing title stops being drawn directly on the fade's first
    // frame, so the flip has to be in place before that frame is painted.
    // Starting the fade also completes the previous one, which asks for a
    // repaint of its own; the two must not cancel each other out.
    bar.set_track("Short", "Artist", links());
    assert_ne!(
        parity(&bar.title_label),
        settled,
        "the fade-out did not repaint the title row"
    );
    assert_ne!(
        parity(&bar.artist_label),
        settled,
        "the fade-out did not repaint the artist row"
    );

    let fading_in = || bar.title_label.text() == "Short" && bar.title_label.opacity() < 1.0;
    pump_until(fading_in);
    assert!(fading_in(), "the new title never faded in");
    let during_fade_in = parity(&bar.title_label);
    pump_until(|| bar.title_label.opacity() == 1.0);
    assert_eq!(bar.title_label.opacity(), 1.0, "the fade-in never finished");
    // The animation reports `done` one frame after it reached its end value.
    pump_until(|| parity(&bar.title_label) != during_fade_in);
    assert_ne!(
        parity(&bar.title_label),
        during_fade_in,
        "back at full opacity the row must be repainted once more"
    );

    pump_until(painted);
    bar.clear_track();
    assert_ne!(
        parity(&bar.title_label),
        settled,
        "clearing the title did not repaint its row"
    );
    assert_ne!(
        parity(&bar.artist_label),
        settled,
        "clearing the artist did not repaint its row"
    );

    settings.set_gtk_enable_animations(previous);
    window.close();
}
