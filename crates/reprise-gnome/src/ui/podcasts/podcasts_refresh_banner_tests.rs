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
/// 503: retried after a two-second backoff, the source stays due.
const UNAVAILABLE_FEED: &str = "unavailable";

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
            let (status, body) = if request.contains(HEALTHY_FEED) {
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
        let banner = self
            .view
            .error_banner
            .widget()
            .downcast_ref::<gtk4::Revealer>()
            .expect("the source banner is a revealer");
        let shown = banner.reveals_child();
        assert_eq!(self.view.fetch_failure.borrow().is_some(), shown);
        shown.then(|| headline(banner.upcast_ref()).expect("a shown banner has a headline"))
    }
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
