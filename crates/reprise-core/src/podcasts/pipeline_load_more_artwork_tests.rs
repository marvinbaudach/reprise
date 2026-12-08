//! `#1554`: "Load more" applies the per-episode artwork rule of the refresh. A
//! listing that rotates an episode's thumbnail URL must not strand the image
//! the user already has cached, and "Load more" never fetches an image itself.

use std::path::Path;

use super::artwork_tests::{allow_artwork, cache_image, cache_only, png};
use super::youtube_test_support::conn;
use super::*;
use crate::db::Db;
use crate::podcasts::store::{self, NewSubscription};
use crate::remote_image::ImageOutcome;

/// A YouTube listing of `(guid, thumbnail)` episodes.
struct Listing(Vec<(&'static str, &'static str)>);

impl YoutubeFetcher for Listing {
    fn list(&self, _: &str, _: usize) -> Result<ParsedFeed, PodcastError> {
        panic!("Load more must use the explicit ranged listing boundary")
    }

    fn list_range(&self, _: &str, _: usize) -> Result<ParsedFeed, PodcastError> {
        Ok(ParsedFeed {
            title: Some("Channel".to_owned()),
            author: None,
            description: None,
            image_url: None,
            episodes: self
                .0
                .iter()
                .map(|(guid, url)| episode(guid, url))
                .collect(),
        })
    }

    fn download(&self, _: &str, _: &Path) -> Result<(), PodcastError> {
        panic!("Load more must not download")
    }
}

fn episode(guid: &str, image_url: &str) -> ParsedEpisode {
    ParsedEpisode {
        guid: guid.to_owned(),
        title: format!("Video {guid}"),
        image_url: Some(image_url.to_owned()),
        audio_url: format!("https://www.youtube.com/watch?v={guid}"),
        page_url: None,
        published_at: None,
        duration_secs: Some(600),
    }
}

/// A YouTube subscription that already stores `guid` with `stored_image`.
fn subscribed_with(db: &Db, guid: &str, stored_image: &str) -> i64 {
    let id = store::add_or_restore(
        db,
        &NewSubscription {
            kind: PodcastKind::Youtube,
            feed_url: "https://www.youtube.com/channel/UC1554".to_owned(),
            title: "Channel".to_owned(),
            author: None,
            image_url: None,
            auto_download: false,
        },
        1,
    )
    .unwrap();
    store::upsert_episode_in(db.conn(), id, &episode(guid, stored_image), 2).unwrap();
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
fn load_more_keeps_the_cached_image_when_the_listed_url_rotates() {
    let old = "https://i.ytimg.test/1554/more-keep-old.jpg?sqp=aaa";
    let new = "https://i.ytimg.test/1554/more-keep-new.jpg?sqp=bbb";
    let db = conn();
    // An open gate is the strongest case: Load more still must not fetch.
    allow_artwork(&db);
    let id = subscribed_with(&db, "g1", old);
    cache_image(old, &png(1));

    load_more_youtube(&db, &Listing(vec![("g1", new)]), id, 10, 20).unwrap();

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));
    assert!(matches!(cache_only(old), ImageOutcome::Cached(_)));
    assert!(
        !matches!(cache_only(new), ImageOutcome::Cached(_)),
        "Load more must not fetch the new image"
    );
}

#[test]
fn load_more_adopts_the_listed_url_once_its_image_is_cached() {
    let old = "https://i.ytimg.test/1554/more-adopt-old.jpg?sqp=aaa";
    let new = "https://i.ytimg.test/1554/more-adopt-new.jpg?sqp=bbb";
    let db = conn();
    let id = subscribed_with(&db, "g1", old);
    cache_image(old, &png(1));
    cache_image(new, &png(2));

    load_more_youtube(&db, &Listing(vec![("g1", new)]), id, 10, 20).unwrap();

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(new));
}

#[test]
fn load_more_stores_the_listed_url_of_a_newly_listed_episode() {
    let stored = "https://i.ytimg.test/1554/more-new-stored.jpg";
    let listed = "https://i.ytimg.test/1554/more-new-listed.jpg";
    let db = conn();
    let id = subscribed_with(&db, "g1", stored);
    cache_image(stored, &png(1));

    load_more_youtube(
        &db,
        &Listing(vec![("g1", stored), ("g2", listed)]),
        id,
        10,
        20,
    )
    .unwrap();

    assert_eq!(episode_image(&db, id, "g2").as_deref(), Some(listed));
    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(stored));
}

#[test]
fn load_more_keeps_the_cached_image_while_the_artwork_gate_is_closed() {
    let old = "https://i.ytimg.test/1554/more-closed-old.jpg?sqp=aaa";
    let new = "https://i.ytimg.test/1554/more-closed-new.jpg?sqp=bbb";
    let db = conn();
    let id = subscribed_with(&db, "g1", old);
    cache_image(old, &png(1));

    load_more_youtube(&db, &Listing(vec![("g1", new)]), id, 10, 20).unwrap();

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));
    assert!(matches!(cache_only(old), ImageOutcome::Cached(_)));
    assert!(
        !matches!(cache_only(new), ImageOutcome::Cached(_)),
        "Load more must not fetch the new image"
    );
}

#[test]
fn load_more_adopts_the_listed_url_at_once_when_the_stored_image_is_not_cached() {
    let old = "https://i.ytimg.test/1554/more-uncached-old.jpg?sqp=aaa";
    let new = "https://i.ytimg.test/1554/more-uncached-new.jpg?sqp=bbb";
    let db = conn();
    let id = subscribed_with(&db, "g1", old);
    assert!(
        !matches!(cache_only(old), ImageOutcome::Cached(_)),
        "fixture: the stored image must not be cached"
    );

    load_more_youtube(&db, &Listing(vec![("g1", new)]), id, 10, 20).unwrap();

    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(new));
    assert!(
        !matches!(cache_only(new), ImageOutcome::Cached(_)),
        "adopting the URL must not fetch its image"
    );
}

#[test]
fn load_more_leaves_a_future_only_baseline_episode_untouched() {
    let old = "https://i.ytimg.test/1554/more-baseline-old.jpg?sqp=aaa";
    let new = "https://i.ytimg.test/1554/more-baseline-new.jpg?sqp=bbb";
    let fresh = "https://i.ytimg.test/1554/more-baseline-fresh.jpg";
    let db = conn();
    let id = subscribed_with(&db, "g1", old);
    store::replace_future_only_baseline(&db, id, &["g1".to_owned()]).unwrap();
    // The stored image is not cached, so without the baseline the new URL
    // would be adopted at once.

    let changed =
        load_more_youtube(&db, &Listing(vec![("g1", new), ("g2", fresh)]), id, 10, 20).unwrap();

    assert_eq!(changed, 1, "only the episode outside the baseline changes");
    assert_eq!(episode_image(&db, id, "g1").as_deref(), Some(old));
    assert_eq!(episode_image(&db, id, "g2").as_deref(), Some(fresh));
}
