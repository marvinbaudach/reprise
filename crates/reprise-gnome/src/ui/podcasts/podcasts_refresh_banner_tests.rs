//! `POD-19` / `SRC-5`: which refresh failures the Podcasts page announces, and
//! that a failure stays announced until a refresh actually succeeds.
//!
//! The view, the worker lanes, the pipeline and the window-level scheduler are
//! the production ones. Feeds come from a loopback server and yt-dlp is a
//! binary that always fails, so nothing leaves the machine.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::time::Duration;

use reprise_core::podcasts::feed::ParsedEpisode;
use reprise_core::podcasts::store::{self, NewSubscription};

use super::*;
use crate::ui::test_settle::{settle_for, settle_until};
use crate::ui::window::podcast_refresh_scheduler;

const FAILING_YTDLP: &str = "/bin/false";
/// A feed answers over a network, never before the next main-loop turn.
const FEED_LATENCY: Duration = Duration::from_millis(400);
const REFRESH_TIMEOUT: Duration = Duration::from_secs(20);

const HEALTHY_FEED: &str = "healthy";
/// 404: not retried, the source counts as fetched just now.
const REMOVED_FEED: &str = "removed";
/// 503: retried after a two-second backoff, the source stays due.
const UNAVAILABLE_FEED: &str = "unavailable";
/// A feed that fills the list with one episode.
const FILLED_FEED: &str = "filled";
const ONE_EPISODE: &str = "<rss><channel><title>Filled</title><item><guid>one</guid>\
    <title>One</title><enclosure url=\"http://127.0.0.1:9/one.mp3\" type=\"audio/mpeg\" \
    length=\"1\"/></item></channel></rss>";

/// Serves `/healthy` as a feed, `/unavailable` as 503 and anything else as 404.
fn serve_feeds() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            std::thread::sleep(FEED_LATENCY);
            let (status, body) = if request.contains(FILLED_FEED) {
                ("200 OK", ONE_EPISODE)
            } else if request.contains(HEALTHY_FEED) {
                (
                    "200 OK",
                    "<rss><channel><title>Show</title></channel></rss>",
                )
            } else if request.contains(UNAVAILABLE_FEED) {
                ("503 Service Unavailable", "")
            } else {
                ("404 Not Found", "")
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    base
}

fn subscribe(conn: &Db, kind: PodcastKind, title: &str, feed_url: String) -> i64 {
    store::add_or_restore(
        conn,
        &NewSubscription {
            kind,
            feed_url,
            title: title.to_owned(),
            author: None,
            image_url: None,
            auto_download: false,
        },
        1,
    )
    .unwrap()
}

struct Harness {
    feed_base: String,
    conn: Rc<Db>,
    runtime: Rc<PodcastsRuntime>,
    view: Rc<PodcastsView>,
    window: gtk4::Window,
}

impl Harness {
    /// A Podcasts page over one RSS show with a cached episode, plus
    /// `failing_channels` YouTube channels that cannot be refreshed.
    fn new(rss_feed: &str, failing_channels: usize) -> Self {
        gtk4::init().unwrap();
        let base = serve_feeds();
        let conn = crate::test_db::open().unwrap();
        reprise_core::online_sources::set_enabled(&conn, true).unwrap();
        for module in [
            &reprise_core::modules::PODCASTS_MODULE,
            &reprise_core::modules::YOUTUBE_MODULE,
        ] {
            reprise_core::modules::set_enabled(&conn, module, true).unwrap();
        }
        reprise_core::library::settings::set_setting(
            &conn,
            podcasts::config::YTDLP_PATH_KEY,
            FAILING_YTDLP,
        )
        .unwrap();
        let show = subscribe(
            &conn,
            PodcastKind::Rss,
            "Show",
            format!("{base}/{rss_feed}"),
        );
        store::upsert_episode(
            &conn,
            show,
            &ParsedEpisode {
                guid: "episode".to_owned(),
                title: "Episode".to_owned(),
                image_url: None,
                audio_url: format!("{base}/episode.mp3"),
                page_url: None,
                published_at: None,
                duration_secs: None,
            },
            2,
        )
        .unwrap();
        for index in 0..failing_channels {
            subscribe(
                &conn,
                PodcastKind::Youtube,
                &format!("Channel {index}"),
                format!("https://www.youtube.com/@reprise-test-{index}"),
            );
        }
        let runtime = PodcastsRuntime::setup(&conn);
        let conn = Rc::new(conn);
        let view = PodcastsView::install(
            conn.clone(),
            runtime.clone(),
            PodcastsCallbacks::default(),
            PodcastKind::Rss,
        );
        let window = gtk4::Window::new();
        window.set_default_size(620, 440);
        window.set_child(Some(view.root()));
        window.present();
        Self {
            feed_base: base,
            conn,
            runtime,
            view,
            window,
        }
    }

    /// What `window/wiring/clear_all.rs` does when the page is materialized.
    fn arm_scheduler(&self) {
        let db_path = self.conn.path().expect("file-backed test database");
        podcast_refresh_scheduler::arm(&self.conn, &db_path, &self.runtime, &self.view);
    }

    fn wait_for_refreshes(&self, requested: u64) {
        assert!(
            settle_until(REFRESH_TIMEOUT, || {
                self.view.generation.get() >= requested && self.view.refresh_in_flight.get() == 0
            }),
            "{requested} refreshes must be requested and finish; requested {}, in flight {}",
            self.view.generation.get(),
            self.view.refresh_in_flight.get()
        );
        settle_for(Duration::from_millis(100));
        assert_eq!(self.view.generation.get(), requested);
    }

    fn failed_sources(&self, kind: PodcastKind) -> usize {
        store::active_subscriptions(&self.conn)
            .unwrap()
            .iter()
            .filter(|source| source.kind == kind)
            .filter(|source| source.last_outcome.as_deref() == Some("failed"))
            .count()
    }

    /// The banner's headline while it is on screen.
    fn announced_failure(&self) -> Option<String> {
        announced_by(&self.view)
    }

    /// The YouTube page as the window builds it: on the same runtime, early or
    /// late.
    fn youtube_page(&self) -> (Rc<PodcastsView>, gtk4::Window) {
        let view = PodcastsView::install(
            self.conn.clone(),
            self.runtime.clone(),
            PodcastsCallbacks::default(),
            PodcastKind::Youtube,
        );
        let window = gtk4::Window::new();
        window.set_default_size(620, 440);
        window.set_child(Some(view.root()));
        window.present();
        (view, window)
    }

    /// One cached upload, so the YouTube page has a list to put a banner over.
    fn cache_an_upload(&self) {
        let channel = self.first_source(PodcastKind::Youtube);
        store::upsert_episode(
            &self.conn,
            channel,
            &ParsedEpisode {
                guid: "upload".to_owned(),
                title: "Upload".to_owned(),
                image_url: None,
                audio_url: "https://www.youtube.com/watch?v=reprise-test".to_owned(),
                page_url: None,
                published_at: None,
                duration_secs: None,
            },
            2,
        )
        .unwrap();
    }

    fn first_source(&self, kind: PodcastKind) -> i64 {
        store::active_subscriptions(&self.conn)
            .unwrap()
            .iter()
            .find(|source| source.kind == kind)
            .expect("a source of that kind")
            .id
    }

    /// Forgets the episode `new` caches: both pages then start without rows.
    fn drop_cached_episodes(&self) {
        crate::test_db::connection(&self.conn)
            .execute("DELETE FROM podcast_episodes", [])
            .unwrap();
        self.view.refresh();
    }

    fn close_banner(&self) {
        let close =
            close_button(self.view.error_banner.widget()).expect("the banner has a close button");
        close.emit_clicked();
    }
}

fn announced_by(view: &PodcastsView) -> Option<String> {
    let banner = view
        .error_banner
        .widget()
        .downcast_ref::<gtk4::Revealer>()
        .expect("the source banner is a revealer");
    let shown = banner.reveals_child();
    assert_eq!(view.fetch_failure.borrow().is_some(), shown);
    shown.then(|| headline(banner.upcast_ref()).expect("a shown banner has a headline"))
}

fn close_button(root: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Some(button) = root.downcast_ref::<gtk4::Button>() {
        if button.icon_name().as_deref() == Some("window-close-symbolic") {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = close_button(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn headline(root: &gtk4::Widget) -> Option<String> {
    if root.has_css_class("heading") {
        return root
            .downcast_ref::<gtk4::Label>()
            .map(|label| label.text().to_string());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = headline(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_the_podcasts_page_does_not_announce_youtube_failures() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);

    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    assert_eq!(harness.failed_sources(PodcastKind::Rss), 0);
    assert_eq!(harness.failed_sources(PodcastKind::Youtube), 3);
    assert_eq!(
        harness.announced_failure(),
        None,
        "every podcast refreshed, yet the Podcasts page announces a failure"
    );
    harness.window.close();
}

/// Control: the same sources, refreshed by opening the tab instead. That
/// request is scoped to the page's own kind.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_control_a_tab_open_refresh_announces_nothing_when_podcasts_are_healthy() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);

    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);

    assert_eq!(harness.failed_sources(PodcastKind::Rss), 0);
    assert_eq!(harness.failed_sources(PodcastKind::Youtube), 0);
    assert_eq!(harness.announced_failure(), None);
    harness.window.close();
}

/// The first opening of the page: materializing it arms the scheduler, whose
/// first pass runs on idle, and the tab-open refresh is requested before that.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_opening_the_page_announces_a_failed_podcast_despite_the_scheduler_pass() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);

    harness.arm_scheduler();
    harness.view.refresh();
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(2);

    assert_eq!(harness.failed_sources(PodcastKind::Rss), 1);
    assert!(
        harness.announced_failure().is_some(),
        "the only podcast failed to refresh, yet the page announces nothing"
    );
    harness.window.close();
}

/// A failure already on screen, then a scheduled pass inside the backoff: the
/// source is still due, so the scheduler asks, but the pipeline skips it.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_scheduled_pass_that_fetches_nothing_keeps_the_announced_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(UNAVAILABLE_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(
        harness.announced_failure().is_some(),
        "precondition: the failure is on screen"
    );

    harness.arm_scheduler();
    harness.wait_for_refreshes(2);

    assert_eq!(harness.failed_sources(PodcastKind::Rss), 1);
    assert!(
        harness.announced_failure().is_some(),
        "no podcast was refreshed successfully, yet the failure is gone"
    );
    harness.window.close();
}

/// Control: the same failing podcast without the scheduler's second pass, and
/// again after a second pass that does reach the feed.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_control_a_failed_podcast_is_announced_when_each_pass_reaches_it() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);

    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(harness.announced_failure().is_some());

    assert!(harness.view.request_refresh(true));
    harness.wait_for_refreshes(2);
    assert!(harness.announced_failure().is_some());
    harness.window.close();
}

/// A 404 counts as fetched just now, so a due pass right after it skips the
/// source whatever the clock does.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_due_pass_that_skips_a_removed_feed_keeps_the_announced_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(harness.announced_failure().is_some());

    assert!(harness.view.request_refresh(false));
    harness.wait_for_refreshes(2);

    assert!(
        harness.announced_failure().is_some(),
        "no podcast was refreshed successfully, yet the failure is gone"
    );
    harness.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_closed_failure_returns_only_when_the_source_fails_again() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);

    harness.close_banner();
    assert_eq!(harness.announced_failure(), None);
    assert!(harness.view.request_refresh(false));
    harness.wait_for_refreshes(2);
    assert_eq!(harness.announced_failure(), None, "nothing was fetched");

    assert!(harness.view.request_refresh(true));
    harness.wait_for_refreshes(3);
    assert!(harness.announced_failure().is_some());
    harness.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_refresh_that_reaches_the_source_again_removes_the_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(harness.announced_failure().is_some());

    crate::test_db::connection(&harness.conn)
        .execute(
            "UPDATE podcast_subscriptions SET feed_url = replace(feed_url, ?1, ?2)",
            (REMOVED_FEED, HEALTHY_FEED),
        )
        .unwrap();
    assert!(harness.view.request_refresh(true));
    harness.wait_for_refreshes(2);

    assert_eq!(harness.announced_failure(), None);
    harness.window.close();
}

/// A source synced on its own counts as just fetched, so no due pass would
/// take the notice down afterwards.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_successful_sync_of_the_failed_source_removes_its_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(harness.announced_failure().is_some());

    crate::test_db::connection(&harness.conn)
        .execute(
            "UPDATE podcast_subscriptions SET feed_url = replace(feed_url, ?1, ?2)",
            (REMOVED_FEED, HEALTHY_FEED),
        )
        .unwrap();
    assert!(harness
        .view
        .request_subscription_sync(harness.first_source(PodcastKind::Rss)));
    assert!(
        settle_until(REFRESH_TIMEOUT, || harness.view.syncing.borrow().is_empty()),
        "the sync must finish"
    );

    assert_eq!(harness.failed_sources(PodcastKind::Rss), 0);
    assert_eq!(harness.announced_failure(), None);
    harness.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_unsubscribing_the_failed_podcast_removes_its_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(1);
    assert!(harness.announced_failure().is_some());

    harness
        .view
        .unsubscribe(harness.first_source(PodcastKind::Rss));

    assert_eq!(harness.announced_failure(), None);
    harness.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_the_youtube_page_announces_a_failure_from_the_scheduled_pass() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    let (youtube, youtube_window) = harness.youtube_page();

    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    assert_eq!(harness.failed_sources(PodcastKind::Youtube), 3);
    assert_eq!(
        announced_by(&youtube).as_deref(),
        Some("Couldn't refresh 3 sources")
    );
    assert_eq!(harness.announced_failure(), None);
    youtube_window.close();
    harness.window.close();
}

/// The window builds the YouTube page on first visit, which may be long after
/// the pass that failed.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_youtube_page_built_after_the_scheduled_pass_announces_its_failures() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    let (youtube, youtube_window) = harness.youtube_page();

    assert_eq!(
        announced_by(&youtube).as_deref(),
        Some("Couldn't refresh 3 sources")
    );
    youtube_window.close();
    harness.window.close();
}

/// The pipeline reports each channel of a switched-off source as a failure; no
/// page has anything to announce about that.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn src_5_a_switched_off_youtube_source_announces_no_failure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    reprise_core::modules::set_enabled(
        &harness.conn,
        &reprise_core::modules::YOUTUBE_MODULE,
        false,
    )
    .unwrap();
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    let (youtube, youtube_window) = harness.youtube_page();

    assert_eq!(announced_by(&youtube), None);
    assert_eq!(harness.announced_failure(), None);
    youtube_window.close();
    harness.window.close();
}

/// The window tells a late page that it is offline only after building it.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_youtube_page_built_offline_says_so_until_the_connection_returns() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    harness.view.set_connectivity(Connectivity::Offline);
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    let (youtube, youtube_window) = harness.youtube_page();
    youtube.set_connectivity(Connectivity::Offline);

    assert_eq!(announced_by(&youtube).as_deref(), Some("You're offline"));
    harness.view.set_connectivity(Connectivity::Online);
    youtube.set_connectivity(Connectivity::Online);
    assert_eq!(announced_by(&youtube), None);
    youtube_window.close();
    harness.window.close();
}

/// First opening with nothing cached: the superseded tab-open refresh finds the
/// failure, and only the pass after it loads the first rows.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_failure_found_before_the_first_rows_loaded_stays_announced() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(REMOVED_FEED, 0);
    let base = harness.feed_base.clone();
    subscribe(
        &harness.conn,
        PodcastKind::Rss,
        "Filled",
        format!("{base}/{FILLED_FEED}"),
    );
    harness.drop_cached_episodes();
    assert!(harness.view.rows.borrow().is_empty());

    harness.arm_scheduler();
    assert!(harness.view.request_tab_open_refresh());
    harness.wait_for_refreshes(2);

    assert_eq!(harness.view.rows.borrow().len(), 1);
    assert!(
        harness.announced_failure().is_some(),
        "the list is on screen without the failure of the other podcast"
    );
    harness.window.close();
}

/// The same for a page that is alive without rows while another page's pass
/// runs, and loads them on the next visit.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_a_failure_is_announced_when_the_next_visit_loads_the_first_rows() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    let (youtube, youtube_window) = harness.youtube_page();
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);

    // What a channel of that pass would have brought.
    harness.cache_an_upload();
    youtube.refresh();

    assert_eq!(
        announced_by(&youtube).as_deref(),
        Some("Couldn't refresh 3 sources")
    );
    youtube_window.close();
    harness.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn src_5_a_page_built_after_its_source_was_switched_off_announces_nothing() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);
    reprise_core::modules::set_enabled(
        &harness.conn,
        &reprise_core::modules::YOUTUBE_MODULE,
        false,
    )
    .unwrap();

    let (youtube, youtube_window) = harness.youtube_page();

    assert_eq!(announced_by(&youtube), None);
    youtube_window.close();
    harness.window.close();
}

/// A late page built offline holds a failure learned online and one learned
/// offline; the reconnect leaves the first one only.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_19_reconnecting_recounts_the_failures_that_remain() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new(HEALTHY_FEED, 3);
    harness.cache_an_upload();
    harness.arm_scheduler();
    harness.wait_for_refreshes(1);
    subscribe(
        &harness.conn,
        PodcastKind::Youtube,
        "Added later",
        "https://www.youtube.com/@reprise-test-later".to_owned(),
    );
    harness.view.set_connectivity(Connectivity::Offline);
    assert!(harness.view.request_refresh(false));
    harness.wait_for_refreshes(2);
    let (youtube, youtube_window) = harness.youtube_page();
    youtube.set_connectivity(Connectivity::Offline);
    assert_eq!(
        announced_by(&youtube).as_deref(),
        Some("Couldn't refresh 4 sources")
    );

    harness.view.set_connectivity(Connectivity::Online);
    youtube.set_connectivity(Connectivity::Online);

    assert_eq!(
        announced_by(&youtube).as_deref(),
        Some("Couldn't refresh 3 sources")
    );
    youtube_window.close();
    harness.window.close();
}
