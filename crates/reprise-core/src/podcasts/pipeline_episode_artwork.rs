//! `#1554`: the per-episode half of the `#1514` rule. An episode that carries
//! its own image keeps the URL it has stored while that image is cached and
//! the feed's new URL is not, because the artwork cache is keyed by the whole
//! URL and a rotated CDN token would otherwise turn the row into a cache miss.
//!
//! Everything here runs before the refresh takes its write lock, since it may
//! fetch an image.

use std::collections::{HashMap, HashSet};

use rusqlite::Connection;

use super::sync::{adoptable_image_url, SyncAbort};
use super::PipelineError;
use crate::podcasts::feed::ParsedEpisode;

/// Episode images one refresh may fetch. A feed can list hundreds of episodes
/// and a CDN migration can change every URL at once; the cap keeps a refresh
/// from turning into a bulk download. Candidates past the cap keep their
/// stored URL (and so their cached image) and are looked at again when the
/// feed body next changes, which is every refresh for a feed that rotates
/// tokens.
pub(super) const EPISODE_ARTWORK_FETCHES_PER_REFRESH: usize = 8;

/// Which episodes of a refresh keep the image URL they already have.
#[derive(Debug, Default)]
pub(super) struct EpisodeArtwork {
    keep_stored: HashSet<String>,
    /// An episode's new image was declined only because artwork loading is
    /// off, so the refresh must not save the validators that would answer the
    /// next one with `304` (see `adoptable_image_url`).
    pub(super) declined_while_gate_closed: bool,
}

impl EpisodeArtwork {
    pub(super) fn keeps_stored_image(&self, guid: &str) -> bool {
        self.keep_stored.contains(guid)
    }
}

/// Decides, per episode whose feed URL differs from the stored one, whether
/// the new URL may replace it. Only an episode whose stored image is cached
/// can cost anything; an episode that never had its image cached adopts the
/// new URL at once, with no lookup beyond the cache check.
pub(super) fn plan_episode_artwork(
    conn: &Connection,
    subscription_id: i64,
    episodes: &[ParsedEpisode],
    abort: &SyncAbort,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> Result<EpisodeArtwork, PipelineError> {
    let stored = stored_image_urls(conn, subscription_id)?;
    let mut plan = EpisodeArtwork::default();
    let mut fetches = 0;
    // Episodes often share one image (the show's). A URL that was tried and
    // did not end up cached would otherwise be requested again by each of
    // them, spending the whole budget on one dead URL.
    let mut attempted: HashSet<String> = HashSet::new();
    for episode in episodes {
        let (Some(old), Some(new)) = (stored.get(&episode.guid), episode.image_url.as_deref())
        else {
            continue;
        };
        if old.trim() == new.trim() {
            continue;
        }
        if abort.is_cancelled() {
            return Err(PipelineError::SyncAborted);
        }
        let adopted = adoptable_image_url(conn, Some(old), Some(new), &mut |url| {
            if !attempted.insert(url.to_owned()) {
                return Err("this refresh already tried that episode image".to_owned());
            }
            if fetches >= EPISODE_ARTWORK_FETCHES_PER_REFRESH {
                return Err("the episode artwork budget of this refresh is spent".to_owned());
            }
            fetches += 1;
            fetch(url)
        });
        if adopted.url.is_none() {
            plan.keep_stored.insert(episode.guid.clone());
            plan.declined_while_gate_closed |= adopted.declined_while_gate_closed;
        }
    }
    Ok(plan)
}

fn stored_image_urls(
    conn: &Connection,
    subscription_id: i64,
) -> Result<HashMap<String, String>, rusqlite::Error> {
    let mut statement = conn.prepare(
        "SELECT guid, image_url FROM podcast_episodes
         WHERE subscription_id = ?1 AND image_url IS NOT NULL",
    )?;
    let rows = statement.query_map([subscription_id], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}
