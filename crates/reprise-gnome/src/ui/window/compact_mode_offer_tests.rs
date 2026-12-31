//! `MINI-5`: the Compact Mode offer in the fully composed main window.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::AdwApplicationWindowExt;
use reprise_core::library::settings::{CompactLayout, WindowViewMode};

use super::window_layout_test_hook::WindowLayoutTestHandles;
use crate::ui::compact_player::CompactPlayer;
use crate::ui::minimal_view::{MinimalView, ViewTransition};
use crate::ui::test_settle::settle_until;
use crate::ui::test_x11_window::{wait_for_window_state, x11_window_id, xdotool};

/// Inside the 680px width arm of the offer and above the enforced minimum.
const SMALL_WIDTH: i32 = 640;
const SMALL_HEIGHT: i32 = 560;
/// Longer than the 10 s "info panel was closed" toast, which has priority and
/// may keep a queued offer off the screen for that long.
const OFFER_DEADLINE: Duration = Duration::from_secs(13);

fn shows_offer(root: &gtk4::Widget) -> bool {
    let offer = crate::ui::strings::text(crate::ui::strings::USE_COMPACT_MODE);
    if root
        .downcast_ref::<gtk4::Label>()
        .is_some_and(|label| label.is_mapped() && label.text() == offer.as_str())
    {
        return true;
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if shows_offer(&widget) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

/// Watches every window from now on. The offer comes at most once per session
/// and dismisses itself, so it must be watched for from before the window
/// exists, not looked up afterwards.
fn watch_for_offer() -> Rc<Cell<bool>> {
    let seen = Rc::new(Cell::new(false));
    let seen_by_watch = seen.clone();
    gtk4::glib::timeout_add_local(Duration::from_millis(50), move || {
        if gtk4::Window::list_toplevels().iter().any(shows_offer) {
            seen_by_watch.set(true);
            return gtk4::glib::ControlFlow::Break;
        }
        gtk4::glib::ControlFlow::Continue
    });
    seen
}

fn application(id: &str) -> adw::Application {
    let app = adw::Application::builder().application_id(id).build();
    app.register(None::<&gtk4::gio::Cancellable>)
        .expect("register test application");
    app
}

fn build_production_window(id: &str, width: i32, height: i32) -> WindowLayoutTestHandles {
    build_production_window_at_least(id, width, height, None)
}

/// GTK clamps a saved size to the 640x480 test screen, so a window that has to
/// be born larger than that needs a size request before its first layout.
fn build_production_window_at_least(
    id: &str,
    width: i32,
    height: i32,
    minimum: Option<(i32, i32)>,
) -> WindowLayoutTestHandles {
    let app = application(id);
    let db = Rc::new(crate::test_db::open().expect("open test database"));
    let state = reprise_core::library::session::SessionState {
        window_width: width,
        window_height: height,
        maximized: false,
        ..Default::default()
    };
    reprise_core::library::session::save(&db, &state).expect("save test window geometry");
    let db_path = db.path().expect("file-backed test database").to_path_buf();
    let _handler = super::surface::build(
        &app,
        &db,
        &db_path,
        crate::ui::file_open::StartupOpenIntent::Library,
    );
    let handles = super::window_layout_test_hook::take()
        .expect("window composition publishes layout test handles");
    assert!(
        handles.player_bar.is_some(),
        "without a player the offer is rightly absent and this test proves nothing"
    );
    if let Some((width, height)) = minimum {
        handles.window.set_size_request(width, height);
    }
    wait_for_window_state("the library window is laid out", || {
        handles.window.is_mapped() && handles.window.width() > 0
    });
    handles
}

fn describe(window: &adw::ApplicationWindow) -> String {
    format!(
        "window {}x{}, active breakpoint {:?}",
        window.width(),
        window.height(),
        window
            .current_breakpoint()
            .and_then(|breakpoint| breakpoint.condition())
            .map(|condition| condition.to_str().to_string())
    )
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_a_small_library_window_offers_compact_mode() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let handles = build_production_window(
        "de.reprise.Reprise.CompactOfferTest",
        SMALL_WIDTH,
        SMALL_HEIGHT,
    );

    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        handles.window.width() <= 680,
        "the window must sit inside the offer's width arm: {}",
        describe(&handles.window)
    );
    assert!(
        offered.get(),
        "the small library window never offered Compact Mode: {}",
        describe(&handles.window)
    );
}

/// Control in the same production window: the player, the wiring and the watcher
/// are sound. It isolates nothing since the offer watches the window size: the
/// window is born about 630px wide on this screen, so the offer is already there
/// before the resize to wide and short. The height arm alone is covered by
/// `mini_5_a_wide_short_library_window_offers_compact_mode`.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_control_the_production_offer_appears_when_no_other_breakpoint_matches() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let handles = build_production_window(
        "de.reprise.Reprise.CompactOfferControl",
        SMALL_WIDTH,
        SMALL_HEIGHT,
    );
    handles.window.set_size_request(1, 1);
    crate::ui::test_settle::settle_for(Duration::from_millis(200));

    xdotool(&["windowsize", &x11_window_id(&handles.window), "1500", "470"]);
    wait_for_window_state("wide and shorter than the offer's height arm", || {
        handles.window.width() > 1300 && handles.window.height() <= 480
    });
    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        offered.get(),
        "the offer must appear here: {}",
        describe(&handles.window)
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_shrinking_a_library_window_offers_compact_mode() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let handles = build_production_window_at_least(
        "de.reprise.Reprise.CompactOfferShrink",
        1100,
        800,
        Some((1100, 800)),
    );
    assert!(
        handles.window.width() > 680 && handles.window.height() > 580,
        "the window must start comfortably large: {}",
        describe(&handles.window)
    );
    // Waits the full deadline: a queued offer may sit behind another toast.
    settle_until(OFFER_DEADLINE, || offered.get());
    assert!(
        !offered.get(),
        "the comfortable starting size must not prompt"
    );

    handles.window.set_size_request(
        super::window_bootstrap::MIN_WIDTH,
        super::window_bootstrap::MIN_HEIGHT,
    );
    xdotool(&["windowsize", &x11_window_id(&handles.window), "640", "560"]);
    wait_for_window_state("the window shrinks inside the offer width", || {
        handles.window.width() <= 680 && handles.window.height() > 0
    });
    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        offered.get(),
        "shrinking a window after it is open must offer Compact Mode: {}",
        describe(&handles.window)
    );
    handles.window.close();
}

/// The height arm alone: a wide window that is only short.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_a_wide_short_library_window_offers_compact_mode() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let handles = build_production_window_at_least(
        "de.reprise.Reprise.CompactOfferShort",
        1500,
        560,
        Some((1500, 560)),
    );

    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        handles.window.width() > 1300 && handles.window.height() <= 580,
        "only the height arm may apply here: {}",
        describe(&handles.window)
    );
    assert!(
        offered.get(),
        "a short library window never offered Compact Mode: {}",
        describe(&handles.window)
    );
    handles.window.close();
}

/// Control for the width arm: the same offer, installed alone in a window of
/// the same small size, does appear.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_control_the_width_arm_works_without_the_side_panel_breakpoint() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let app = application("de.reprise.Reprise.CompactOfferAlone");
    let overlay = adw::ToastOverlay::new();
    let window = adw::ApplicationWindow::builder()
        .application(&app)
        .default_width(SMALL_WIDTH)
        .default_height(SMALL_HEIGHT)
        .width_request(super::window_bootstrap::MIN_WIDTH)
        .height_request(super::window_bootstrap::MIN_HEIGHT)
        .content(&overlay)
        .build();
    let compact = CompactPlayer::new();
    let mode = MinimalView::new(
        &window,
        Some(&compact),
        Rc::new(crate::test_db::open().unwrap()),
        ViewTransition {
            mode: WindowViewMode::Library,
            layout: CompactLayout::Card,
        },
        Rc::new(|_| {}),
    );
    crate::ui::compact_mode_suggestion::install(&window, &overlay, &mode, true);
    window.present();

    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        offered.get(),
        "the offer must appear here: {}",
        describe(&window)
    );
    window.close();
}

/// The offer installed alone over a small window, in the given view mode.
fn install_offer_alone(
    id: &str,
    view_mode: WindowViewMode,
) -> (adw::ApplicationWindow, Rc<MinimalView>) {
    let app = application(id);
    let overlay = adw::ToastOverlay::new();
    let window = adw::ApplicationWindow::builder()
        .application(&app)
        .default_width(SMALL_WIDTH)
        .default_height(SMALL_HEIGHT)
        .width_request(super::window_bootstrap::MIN_WIDTH)
        .height_request(super::window_bootstrap::MIN_HEIGHT)
        .content(&overlay)
        .build();
    let compact = CompactPlayer::new();
    let mode = MinimalView::new(
        &window,
        Some(&compact),
        Rc::new(crate::test_db::open().unwrap()),
        ViewTransition {
            mode: view_mode,
            layout: CompactLayout::Card,
        },
        Rc::new(|_| {}),
    );
    crate::ui::compact_mode_suggestion::install(&window, &overlay, &mode, true);
    window.present();
    (window, mode)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_no_offer_appears_while_compact_mode_is_active() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let (window, mode) = install_offer_alone(
        "de.reprise.Reprise.CompactOfferWhileCompact",
        WindowViewMode::Compact,
    );
    assert!(!mode.is_library_mode());
    wait_for_window_state("the small window is laid out", || {
        window.is_mapped() && window.width() > 0
    });

    settle_until(OFFER_DEADLINE, || offered.get());

    assert!(
        !offered.get(),
        "Compact Mode must not be offered while active"
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mini_5_shrinking_a_second_time_offers_nothing_again() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let offered = watch_for_offer();
    let (window, _mode) = install_offer_alone(
        "de.reprise.Reprise.CompactOfferTwice",
        WindowViewMode::Library,
    );
    settle_until(OFFER_DEADLINE, || offered.get());
    assert!(offered.get(), "precondition: the first offer");
    assert!(
        settle_until(OFFER_DEADLINE, || {
            !gtk4::Window::list_toplevels().iter().any(shows_offer)
        }),
        "the first offer must be gone before a second one could be seen"
    );
    xdotool(&["windowsize", &x11_window_id(&window), "1100", "800"]);
    wait_for_window_state("the window grows past both thresholds", || {
        window.width() > 680 && window.height() > 580
    });
    // The offer looks at the size in an idle callback: let it see this one.
    crate::ui::test_settle::settle_for(Duration::from_millis(500));

    let offered_again = watch_for_offer();
    xdotool(&["windowsize", &x11_window_id(&window), "640", "560"]);
    wait_for_window_state("the window shrinks a second time", || window.width() <= 680);
    settle_until(OFFER_DEADLINE, || offered_again.get());

    assert!(!offered_again.get(), "the offer comes once per session");
    window.close();
}
