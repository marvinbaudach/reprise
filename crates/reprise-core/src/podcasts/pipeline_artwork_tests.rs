//! `#1514`: a refresh that moves a show's artwork URL must not strand the
//! image the user already has on disk. The cache is keyed by the whole URL,
//! so a new URL is a cache miss, and with the artwork gate closed a miss
//! draws the placeholder on the show row and on every episode row that falls
//! back to the show image (`NET-1a`: switching a module off never hides an
//! already-cached image). The refresh therefore keeps the stored URL until the
//! new URL's own image is on disk, and never writes the cache under a URL it
//! did not fetch.

use std::cell::RefCell;

use super::tests::{add_subscription, conn, FakeFeed, FakeYoutube};
use super::*;
use crate::db::Db;
use crate::remote_image::{self, CacheScope, ImageOutcome};

const FEED: &str = "https://example.test/artwork-feed";

fn png(side: u32) -> Vec<u8> {
    let mut buffer = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(side, side)
        .write_to(&mut buffer, image::ImageFormat::Png)
        .unwrap();
    buffer.into_inner()
}

fn cache_image(url: &str, bytes: &[u8]) {
    let outcome = remote_image::resolve(Some(url), CacheScope::Persistent, true, &mut |_| {
        Ok(bytes.to_vec())
    });
    assert!(
        matches!(outcome, ImageOutcome::Fetched(_) | ImageOutcome::Cached(_)),
        "fixture image must be cached, got {outcome:?}"
    );
}

fn feed_with_image(image_url: &str) -> Response {
    Response {
        body: format!(
            "<rss xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\"><channel>\
             <title>Show</title><itunes:image href=\"{image_url}\"/>\
             <item><guid>g0</guid><title>Episode</title>\
             <enclosure url=\"https://example.test/0.mp3\" type=\"audio/mpeg\"/></item>\
             </channel></rss>"
        ),
        etag: None,
        last_modified: None,
    }
}

/// A feed whose artwork fetch is scripted, so no test reaches the network.
struct ArtFeed {
    feed: FakeFeed,
    artwork: Result<Vec<u8>, String>,
    fetched: RefCell<Vec<String>>,
}

impl FeedFetcher for ArtFeed {
    fn fetch(&self, subscription: &SubscriptionRow) -> Result<Response, PodcastError> {
        self.feed.fetch(subscription)
    }

    fn download(&self, url: &str, destination: &Path) -> Result<(), PodcastError> {
        self.feed.download(url, destination)
    }

    fn fetch_artwork(&self, url: &str) -> Result<Vec<u8>, String> {
        self.fetched.borrow_mut().push(url.to_owned());
        self.artwork.clone()
    }
}

fn subscribe_with_image(db: &Db, feed_url: &str, stored_url: &str) -> i64 {
    let id = add_subscription(db.conn(), feed_url, false);
    db.conn()
        .execute(
            "UPDATE podcast_subscriptions SET image_url = ?2 WHERE id = ?1",
            rusqlite::params![id, stored_url],
        )
        .unwrap();
    id
}

/// One successful refresh of subscription `id` whose feed reports `feed_url`
/// as its image. Returns the URL the store holds afterwards.
fn refresh(
    db: &Db,
    id: i64,
    feed_url: &str,
    artwork: Result<Vec<u8>, String>,
) -> (Option<String>, Vec<String>) {
    let feed = ArtFeed {
        feed: FakeFeed {
            responses: RefCell::new(vec![Ok(feed_with_image(feed_url))]),
            ..FakeFeed::default()
        },
        artwork,
        fetched: RefCell::default(),
    };
    sync_subscription(
        db,
        &feed,
        &FakeYoutube,
        10,
        id,
        &SyncAbort::new(),
        &mut |_| {},
    )
    .unwrap();
    let stored = crate::podcasts::store::subscription(db, id)
        .unwrap()
        .unwrap()
        .image_url;
    (stored, feed.fetched.into_inner())
}

fn allow_artwork(db: &Db) {
    crate::modules::set_enabled(db, &crate::modules::ARTWORK_MODULE, true).unwrap();
}

fn cache_only(url: &str) -> ImageOutcome {
    remote_image::resolve(Some(url), CacheScope::Persistent, false, &mut |_| {
        panic!("a cache-only lookup must not fetch")
    })
}

#[test]
fn a_moved_image_url_keeps_the_cached_art_while_artwork_loading_is_off() {
    let old = "https://cdn.test/1514/move-old.png";
    let new = "https://other.test/1514/move-new.png";
    cache_image(old, &png(1));
    let db = conn();
    let id = subscribe_with_image(&db, FEED, old);

    let (stored, fetched) = refresh(&db, id, new, Ok(png(2)));

    assert_eq!(
        stored.as_deref(),
        Some(old),
        "the cached image stays in use"
    );
    assert!(matches!(cache_only(old), ImageOutcome::Cached(_)));
    assert!(fetched.is_empty(), "a closed gate never fetches");
    assert_eq!(cache_only(new), ImageOutcome::NotAllowed);
}

#[test]
fn a_changed_query_token_keeps_the_cached_art_while_artwork_loading_is_off() {
    let old = "https://cdn.test/1514/token.png?token=aaa";
    let new = "https://cdn.test/1514/token.png?token=bbb";
    cache_image(old, &png(1));
    let db = conn();
    let id = subscribe_with_image(&db, FEED, old);

    let (stored, _) = refresh(&db, id, new, Ok(png(2)));

    assert_eq!(stored.as_deref(), Some(old));
}

#[test]
fn the_new_url_is_adopted_once_its_own_image_is_fetched() {
    let old = "https://cdn.test/1514/real-old.png";
    let new = "https://cdn.test/1514/real-new.png";
    cache_image(old, &png(1));
    let db = conn();
    allow_artwork(&db);
    let id = subscribe_with_image(&db, FEED, old);
    let fresh = png(2);

    let (stored, fetched) = refresh(&db, id, new, Ok(fresh.clone()));

    assert_eq!(stored.as_deref(), Some(new));
    assert_eq!(fetched, [new]);
    let ImageOutcome::Cached(path) = cache_only(new) else {
        panic!("the new image must be cached under the new URL");
    };
    assert_eq!(std::fs::read(path).unwrap(), fresh);
}

#[test]
fn genuinely_new_artwork_arrives_once_artwork_loading_is_switched_on() {
    let old = "https://cdn.test/1514/later-old.png";
    let new = "https://cdn.test/1514/later-new.png";
    cache_image(old, &png(1));
    let db = conn();
    let id = subscribe_with_image(&db, FEED, old);
    assert_eq!(refresh(&db, id, new, Ok(png(2))).0.as_deref(), Some(old));

    allow_artwork(&db);
    let (stored, _) = refresh(&db, id, new, Ok(png(2)));

    assert_eq!(stored.as_deref(), Some(new));
}

#[test]
fn a_failed_artwork_fetch_keeps_the_cached_art() {
    let old = "https://cdn.test/1514/fail-old.png";
    let new = "https://cdn.test/1514/fail-new.png";
    cache_image(old, &png(1));
    let db = conn();
    allow_artwork(&db);
    let id = subscribe_with_image(&db, FEED, old);

    let (stored, fetched) = refresh(&db, id, new, Err("offline".to_owned()));

    assert_eq!(stored.as_deref(), Some(old));
    assert_eq!(fetched, [new]);
    assert_eq!(cache_only(new), ImageOutcome::NotAllowed);
}

#[test]
fn a_url_whose_old_image_was_never_cached_is_adopted_at_once() {
    let old = "https://cdn.test/1514/never-old.png";
    let new = "https://cdn.test/1514/never-new.png";
    let db = conn();
    let id = subscribe_with_image(&db, FEED, old);

    let (stored, fetched) = refresh(&db, id, new, Ok(png(2)));

    assert_eq!(stored.as_deref(), Some(new));
    assert!(fetched.is_empty());
}

#[test]
fn an_unchanged_image_url_is_stored_without_any_fetch() {
    let url = "https://cdn.test/1514/same.png";
    cache_image(url, &png(1));
    let db = conn();
    allow_artwork(&db);
    let id = subscribe_with_image(&db, FEED, url);

    let (stored, fetched) = refresh(&db, id, url, Ok(png(2)));

    assert_eq!(stored.as_deref(), Some(url));
    assert!(fetched.is_empty());
}

/// A feed may claim any image URL, including the one another show's artwork
/// lives under. The refresh must never answer for that URL with the claimant's
/// own image.
#[test]
fn a_feed_claiming_another_shows_artwork_url_cannot_fill_that_cache_entry() {
    let own = "https://cdn.test/1514/attacker-own.png";
    let victim = "https://cdn.test/1514/victim-artwork.png";
    cache_image(own, &png(1));
    let db = conn();
    let id = subscribe_with_image(&db, FEED, own);

    let (stored, _) = refresh(&db, id, victim, Ok(png(2)));

    assert_eq!(stored.as_deref(), Some(own));
    assert_eq!(
        cache_only(victim),
        ImageOutcome::NotAllowed,
        "no cache entry may exist under a URL nothing was fetched from"
    );
}
