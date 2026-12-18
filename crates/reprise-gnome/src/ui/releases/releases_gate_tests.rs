//! `NET-1a` for the Releases view: the status page's manual fetch and the
//! release-cover cells follow the online-sources gate.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::tests::{insert_release, pump_until};
use super::*;
use crate::ui::artist_news::artist_news_worker::ArtistNewsRuntime;
use reprise_core::modules::{self, NEW_RELEASES_MODULE};
use reprise_core::online_sources;

/// Pumps the main loop for `duration`, so a worker that was wrongly started
/// has time to show itself.
fn pump_for(duration: std::time::Duration) {
    let deadline = std::time::Instant::now() + duration;
    while std::time::Instant::now() < deadline {
        while gtk4::glib::MainContext::default().iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn net_1a_releases_fetch_now_stays_off_the_network_while_the_gate_is_shut() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    modules::set_enabled(&conn, &NEW_RELEASES_MODULE, true).unwrap();
    online_sources::set_enabled(&conn, false).unwrap();
    let path = conn.path().unwrap();
    let view = ReleasesView::new(conn.clone(), path);
    let started = Arc::new(AtomicBool::new(false));
    let seen = started.clone();
    view.shared
        .fetch_override
        .replace(Some(Arc::new(move |_, _| {
            seen.store(true, Ordering::SeqCst);
            Ok(artist_news::RefreshReport::default())
        })));
    view.refresh();
    assert_eq!(
        view.shared.empty_state.get(),
        ReleasesEmptyState::NeverFetched
    );
    assert!(
        !view.shared.status_button.is_visible(),
        "no \"Fetch now\" while the gate is shut"
    );

    // Whatever reaches the handler anyway — the button, a footer reload, a
    // failure banner's "Try again" — must not start a run that counts as the
    // first fetch.
    view.shared.status_button.emit_clicked();
    pump_for(std::time::Duration::from_millis(300));
    assert!(!started.load(Ordering::SeqCst), "a fetch started");
    assert!(!view.shared.fetching.get());
    assert!(!reprise_core::library::settings::get_new_releases_fetch_completed(&conn).unwrap());

    online_sources::set_enabled(&conn, true).unwrap();
    view.refresh();
    assert!(view.shared.status_button.is_visible());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn net_1a_a_releases_fetch_the_gate_cut_short_is_not_the_first_full_fetch() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    modules::set_enabled(&conn, &NEW_RELEASES_MODULE, true).unwrap();
    online_sources::set_enabled(&conn, true).unwrap();
    let path = conn.path().unwrap();
    let view = ReleasesView::new(conn.clone(), path);
    view.refresh();
    let completed =
        || reprise_core::library::settings::get_new_releases_fetch_completed(&conn).unwrap();
    assert!(!completed());
    pump_until("the status page offers the first fetch", || {
        view.shared.empty_state.get() == ReleasesEmptyState::NeverFetched
            && view.shared.status_button.is_visible()
    });

    // The gate shut mid-run: the worker stopped before the last two artists.
    view.shared.fetch_override.replace(Some(Arc::new(|_, _| {
        Ok(artist_news::RefreshReport {
            artists_queued: 3,
            artists_fetched: 1,
            artists_skipped: 2,
            ..artist_news::RefreshReport::default()
        })
    })));
    view.shared.status_button.emit_clicked();
    pump_until("the cut-short fetch finishes", || {
        !view.shared.fetching.get()
    });
    assert!(
        !completed(),
        "a run the gate cut short must leave the first fetch pending"
    );

    view.shared.fetch_override.replace(Some(Arc::new(|_, _| {
        Ok(artist_news::RefreshReport {
            artists_queued: 3,
            artists_fetched: 3,
            ..artist_news::RefreshReport::default()
        })
    })));
    view.shared.status_button.emit_clicked();
    pump_until("the full fetch finishes", || !view.shared.fetching.get());
    assert!(completed());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn net_1a_opening_the_gate_lets_already_bound_release_covers_fetch() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    insert_release(&conn, "mbid-gate", "Gated");
    // The view lists releases only by artists the library still owns.
    crate::test_db::connection(&conn)
        .execute(
            "INSERT INTO tracks (path, title, artist, album_artist, album, added_at)
             VALUES ('/music/artist.flac', 'Song', 'Artist', 'Artist', 'Owned', 0)",
            [],
        )
        .unwrap();
    modules::set_enabled(&conn, &NEW_RELEASES_MODULE, true).unwrap();
    online_sources::set_enabled(&conn, false).unwrap();
    let fetched = Rc::new(RefCell::new(Vec::<String>::new()));
    let recorded = fetched.clone();
    let _fetch = crate::ui::updates::release_cover::override_cover_fetch(move |mbid| {
        recorded.borrow_mut().push(mbid.to_owned());
        reprise_core::cover_download::ReleaseGroupCover::Fallback
    });
    let bound = Rc::new(RefCell::new(Vec::<String>::new()));
    let recorded = bound.clone();
    let _state = crate::ui::updates::release_cover::override_cover_state(move |mbid| {
        recorded.borrow_mut().push(mbid.to_owned());
        reprise_core::cover_download::CoverState::Unknown
    });
    // Set up after the fetch override, which opens the mirror: the runtime
    // publishes the real answer, a shut gate.
    let runtime = ArtistNewsRuntime::setup(&conn);
    let path = conn.path().unwrap();
    let view = ReleasesView::new(conn.clone(), path);
    view.follow_online_gate(&runtime);
    view.refresh();
    let window = gtk4::Window::new();
    window.set_default_size(900, 500);
    window.set_child(Some(view.root()));
    window.present();

    pump_until("the cover cell binds its release", || {
        !bound.borrow().is_empty()
    });
    pump_for(std::time::Duration::from_millis(300));
    assert!(
        fetched.borrow().is_empty(),
        "a shut gate keeps the cell off the network"
    );

    online_sources::set_enabled(&conn, true).unwrap();
    runtime.recompute_enabled(&conn);

    pump_until("the bound cover fetches once the gate opens", || {
        !fetched.borrow().is_empty()
    });
    assert_eq!(fetched.borrow().as_slice(), ["mbid-gate"]);
    window.close();
}
