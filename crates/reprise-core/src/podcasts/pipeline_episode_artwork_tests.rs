//! `#1554`: the `#1514` rule for episodes that carry their own image. A
//! refresh that rotates an episode's image URL (a CDN token, another host)
//! must not strand the image the user already has cached, must adopt the new
//! URL once its own image is cached or fetched through the artwork gate, and
//! must never write the cache under a URL it did not fetch.

use std::cell::RefCell;
use std::collections::HashMap;

use super::artwork_tests::{allow_artwork, cache_image, cache_only, png};
use super::episode_artwork::EPISODE_ARTWORK_FETCHES_PER_REFRESH;
use super::tests::{add_subscription, conn, FakeYoutube};
use super::*;
use crate::db::Db;
use crate::remote_image::ImageOutcome;

const FEED: &str = "https://example.test/episode-artwork-feed";

/// A feed of `(guid, image_url)` episodes with scripted, URL-keyed artwork, so
/// no test reaches the network. Its ETag is a hash of the body, and it answers
/// `304` while the subscription holds the ETag of the body it would serve, like
/// a server honouring conditional GET.
struct EpisodeFeed {
    episodes: Vec<(String, String)>,
    artwork: HashMap<String, Result<Vec<u8>, String>>,
    fetched: RefCell<Vec<String>>,
}

impl EpisodeFeed {
    fn new(episodes: &[(&str, &str)]) -> Self {
        Self {
            episodes: episodes
                .iter()
                .map(|(guid, url)| ((*guid).to_owned(), (*url).to_owned()))
                .collect(),
            artwork: HashMap::new(),
            fetched: RefCell::default(),
        }
    }

    fn serving(mut self, url: &str, bytes: Vec<u8>) -> Self {
        self.artwork.insert(url.to_owned(), Ok(bytes));
        self
    }

    fn failing(mut self, url: &str) -> Self {
        self.artwork
            .insert(url.to_owned(), Err("offline".to_owned()));
        self
    }

    fn etag(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.body().hash(&mut hasher);
        format!("\"{:x}\"", hasher.finish())
    }

    fn body(&self) -> String {
        let items: String = self
            .episodes
            .iter()
            .map(|(guid, url)| {
                format!(
                    "<item><guid>{guid}</guid><title>{guid}</title>\
                     <itunes:image href=\"{url}\"/>\
                     <enclosure url=\"https://example.test/{guid}.mp3\" type=\"audio/mpeg\"/></item>"
                )
            })
            .collect();
        format!(
            "<rss xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\"><channel>\
             <title>Show</title>{items}</channel></rss>"
        )
    }
}

impl FeedFetcher for EpisodeFeed {
    fn fetch(&self, subscription: &SubscriptionRow) -> Result<Response, PodcastError> {
        let etag = self.etag();
        if subscription.etag.as_deref() == Some(etag.as_str()) {
            return Err(PodcastError::NotModified);
        }
        Ok(Response {
            body: self.body(),
            etag: Some(etag),
            last_modified: None,
        })
    }

    fn download(&self, _: &str, _: &Path) -> Result<(), PodcastError> {
        Err(PodcastError::Transport("no downloads here".to_owned()))
    }

    fn fetch_artwork(&self, url: &str) -> Result<Vec<u8>, String> {
        self.fetched.borrow_mut().push(url.to_owned());
        self.artwork
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err("unscripted artwork".to_owned()))
    }
}

fn refresh(db: &Db, id: i64, feed: &EpisodeFeed) {
    sync_subscription(
        db,
        feed,
        &FakeYoutube,
        10,
        id,
        &SyncAbort::new(),
        &mut |_| {},
    )
    .unwrap();
}

/// A subscription whose episodes are stored with `episodes`' image URLs. The
/// first refresh sees no cached image, so every URL is adopted as it comes.
fn subscribed_with(db: &Db, episodes: &[(&str, &str)]) -> i64 {
    let id = add_subscription(db.conn(), FEED, false);
    refresh(db, id, &EpisodeFeed::new(episodes));
    id
}

fn episode_image(db: &Db, id: i64, guid: &str) -> Option<String> {
    db.conn()
        .query_row(
            "SELECT image_url FROM podcast_episodes WHERE subscription_id = ?1 AND guid = ?2",
            rusqlite::params![id, guid],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn a_rotated_token_keeps_the_cached_episode_art_while_artwork_loading_is_off() {
    let old = "https://cdn.test/1554/token.png?token=aaa";
    let new = "https://cdn.test/1554/token.png?token=bbb";
    let db = conn();
    let id = subscribed_with(&db, &[("g1", old)]);
    cache_image(old, &png(1));
    let feed = EpisodeFeed::new(&[("g1", new)]).serving(new, png(2));

    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));
    assert!(matches!(cache_only(old), ImageOutcome::Cached(_)));
    assert!(
        feed.fetched.borrow().is_empty(),
        "a closed gate never fetches"
    );
    assert_eq!(cache_only(new), ImageOutcome::NotAllowed);
}

#[test]
fn the_new_episode_url_is_adopted_once_its_own_image_is_fetched() {
    let old = "https://cdn.test/1554/adopt-old.png";
    let new = "https://cdn.test/1554/adopt-new.png";
    let db = conn();
    allow_artwork(&db);
    let id = subscribed_with(&db, &[("g1", old)]);
    cache_image(old, &png(1));
    let fresh = png(2);
    let feed = EpisodeFeed::new(&[("g1", new)]).serving(new, fresh.clone());

    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(new));
    assert_eq!(*feed.fetched.borrow(), [new]);
    let ImageOutcome::Cached(path) = cache_only(new) else {
        panic!("the new image must be cached under the new URL");
    };
    assert_eq!(std::fs::read(path).unwrap(), fresh);
}

#[test]
fn a_failed_episode_artwork_fetch_keeps_the_cached_art() {
    let old = "https://cdn.test/1554/fail-old.png";
    let new = "https://cdn.test/1554/fail-new.png";
    let db = conn();
    allow_artwork(&db);
    let id = subscribed_with(&db, &[("g1", old)]);
    cache_image(old, &png(1));
    let feed = EpisodeFeed::new(&[("g1", new)]).failing(new);

    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));
    assert_eq!(*feed.fetched.borrow(), [new]);
    assert_eq!(cache_only(new), ImageOutcome::NotAllowed);
}

/// A feed may claim any image URL for an episode, including one another
/// episode's artwork lives under or one nothing has fetched. The refresh must
/// never answer for such a URL with an image it did not fetch from there.
#[test]
fn an_episode_claiming_another_url_cannot_fill_that_cache_entry() {
    let own_a = "https://cdn.test/1554/poison-a.png";
    let own_b = "https://cdn.test/1554/poison-b.png";
    let victim = "https://cdn.test/1554/poison-victim.png";
    let db = conn();
    let id = subscribed_with(&db, &[("a", own_a), ("b", own_b)]);
    let a_bytes = png(1);
    let b_bytes = png(3);
    cache_image(own_a, &a_bytes);
    cache_image(own_b, &b_bytes);

    // Gate closed: A claims the victim URL, B stays.
    let closed = EpisodeFeed::new(&[("a", victim), ("b", own_b)]).serving(victim, png(2));
    refresh(&db, id, &closed);
    assert_eq!(episode_image(&db, id, "a").as_deref(), Some(own_a));
    assert_eq!(cache_only(victim), ImageOutcome::NotAllowed);

    // Gate open, the fetch for the claimed URL fails: still nothing under it,
    // and neither episode's own entry was touched.
    let db_open = conn();
    allow_artwork(&db_open);
    let id_open = subscribed_with(&db_open, &[("a", own_a), ("b", own_b)]);
    let failing = EpisodeFeed::new(&[("a", victim), ("b", own_b)]).failing(victim);
    refresh(&db_open, id_open, &failing);
    assert_eq!(
        episode_image(&db_open, id_open, "a").as_deref(),
        Some(own_a)
    );
    assert_eq!(*failing.fetched.borrow(), [victim]);
    assert_eq!(cache_only(victim), ImageOutcome::NotAllowed);

    for (url, bytes) in [(own_a, &a_bytes), (own_b, &b_bytes)] {
        let ImageOutcome::Cached(path) = cache_only(url) else {
            panic!("{url} must stay cached");
        };
        assert_eq!(&std::fs::read(path).unwrap(), bytes);
    }
}

#[test]
fn an_episode_url_whose_old_image_was_never_cached_is_adopted_at_once() {
    let old = "https://cdn.test/1554/never-old.png";
    let new = "https://cdn.test/1554/never-new.png";
    let db = conn();
    allow_artwork(&db);
    let id = subscribed_with(&db, &[("g1", old)]);
    let feed = EpisodeFeed::new(&[("g1", new)]).serving(new, png(2));

    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(new));
    assert!(feed.fetched.borrow().is_empty());
}

#[test]
fn an_unchanged_episode_url_is_stored_without_any_fetch() {
    let url = "https://cdn.test/1554/same.png";
    let db = conn();
    allow_artwork(&db);
    let id = subscribed_with(&db, &[("g1", url)]);
    cache_image(url, &png(1));
    let feed = EpisodeFeed::new(&[("g1", url)]);

    // The first refresh stored the validators, so force a body read.
    db.conn()
        .execute("UPDATE podcast_subscriptions SET etag = NULL", [])
        .unwrap();
    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(url));
    assert!(feed.fetched.borrow().is_empty());
}

#[test]
fn a_refresh_fetches_only_a_bounded_number_of_episode_images() {
    let total = EPISODE_ARTWORK_FETCHES_PER_REFRESH + 2;
    let old_urls: Vec<String> = (0..total)
        .map(|n| format!("https://cdn.test/1554/cap-old-{n}.png"))
        .collect();
    let new_urls: Vec<String> = (0..total)
        .map(|n| format!("https://cdn.test/1554/cap-new-{n}.png"))
        .collect();
    let guids: Vec<String> = (0..total).map(|n| format!("g{n}")).collect();
    let db = conn();
    allow_artwork(&db);
    let seed: Vec<(&str, &str)> = guids
        .iter()
        .zip(&old_urls)
        .map(|(guid, url)| (guid.as_str(), url.as_str()))
        .collect();
    let id = subscribed_with(&db, &seed);
    for url in &old_urls {
        cache_image(url, &png(1));
    }
    let moved: Vec<(&str, &str)> = guids
        .iter()
        .zip(&new_urls)
        .map(|(guid, url)| (guid.as_str(), url.as_str()))
        .collect();
    let feed = new_urls.iter().fold(EpisodeFeed::new(&moved), |feed, url| {
        feed.serving(url, png(2))
    });

    refresh(&db, id, &feed);

    assert_eq!(
        feed.fetched.borrow().len(),
        EPISODE_ARTWORK_FETCHES_PER_REFRESH
    );
    for (n, guid) in guids.iter().enumerate() {
        let expected = if n < EPISODE_ARTWORK_FETCHES_PER_REFRESH {
            &new_urls[n]
        } else {
            &old_urls[n]
        };
        assert_eq!(
            episode_image(&db, id, guid).as_deref(),
            Some(expected.as_str())
        );
    }
}

/// Episodes that share one image URL must not each request it again after it
/// failed: that would spend the whole budget on a single dead URL.
#[test]
fn a_shared_episode_image_that_fails_is_requested_once_per_refresh() {
    let shared_old = "https://cdn.test/1554/shared-old.png";
    let shared_new = "https://cdn.test/1554/shared-new.png";
    let db = conn();
    allow_artwork(&db);
    let seed: Vec<(String, &str)> = (0..EPISODE_ARTWORK_FETCHES_PER_REFRESH)
        .map(|n| (format!("g{n}"), shared_old))
        .collect();
    let seed: Vec<(&str, &str)> = seed.iter().map(|(g, u)| (g.as_str(), *u)).collect();
    let id = subscribed_with(&db, &seed);
    cache_image(shared_old, &png(1));
    let moved: Vec<(&str, &str)> = seed.iter().map(|(g, _)| (*g, shared_new)).collect();
    let feed = EpisodeFeed::new(&moved).failing(shared_new);

    refresh(&db, id, &feed);

    assert_eq!(feed.fetched.borrow().as_slice(), [shared_new]);
    for (guid, _) in &seed {
        assert_eq!(episode_image(&db, id, guid).as_deref(), Some(shared_old));
    }
}

/// While the gate is closed the new image is declined, and the validator that
/// would answer the next refresh with `304` must not be saved with it.
#[test]
fn episode_art_declined_by_a_closed_gate_is_adopted_by_the_first_refresh_after_it_opens() {
    let old = "https://cdn.test/1554/later-old.png";
    let new = "https://cdn.test/1554/later-new.png";
    let db = conn();
    let id = subscribed_with(&db, &[("g1", old)]);
    cache_image(old, &png(1));
    let feed = EpisodeFeed::new(&[("g1", new)]).serving(new, png(2));

    refresh(&db, id, &feed);
    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));

    allow_artwork(&db);
    refresh(&db, id, &feed);

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(new));
}
