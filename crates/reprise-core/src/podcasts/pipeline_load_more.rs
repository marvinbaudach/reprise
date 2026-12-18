//! Explicit extended YouTube listing import.

use super::episode_artwork::plan_episode_artwork;
use super::*;
use crate::podcasts::store;

pub fn load_more_youtube(
    db: &Db,
    youtube_fetcher: &dyn YoutubeFetcher,
    subscription_id: i64,
    end: usize,
    now: i64,
) -> Result<usize, PipelineError> {
    let conn = db.conn();
    let subscription = store::subscription_in(conn, subscription_id)?
        .filter(|subscription| {
            subscription.removed_at.is_none() && subscription.kind == PodcastKind::Youtube
        })
        .ok_or(PipelineError::YoutubeSourceUnavailable)?;
    // NET-1a: this explicit user action is a network entry point too, not
    // just the periodic refresh.
    if !crate::podcasts::config::source_network_allowed_in(conn, PodcastKind::Youtube)? {
        return Err(PipelineError::YoutubeSourceUnavailable);
    }
    let end = end.clamp(1, 40);
    let feed = youtube_fetcher.list_range(&subscription.feed_url, end)?;
    let baseline = store::future_only_baseline_in(conn, subscription.id)?
        .into_iter()
        .collect::<std::collections::HashSet<_>>();
    // `#1554`: "Load more" is no artwork-fetching path, so the fetch always
    // fails. A rotated thumbnail URL is then adopted only when its image is
    // already cached; otherwise the stored URL stays and the next refresh
    // adopts the new one through the artwork gate.
    let episode_art = plan_episode_artwork(
        conn,
        subscription.id,
        &feed.episodes,
        &SyncAbort::new(),
        &mut |_| Err("Load more does not fetch episode artwork".to_owned()),
    )?;
    let mut changed = 0;
    for episode in &feed.episodes {
        if baseline.contains(&episode.guid) {
            continue;
        }
        // An episode that keeps its stored image URL is written with no URL,
        // which the upsert reads as "leave the column alone".
        let keeping_image;
        let stored_form = if episode_art.keeps_stored_image(&episode.guid) {
            keeping_image = ParsedEpisode {
                image_url: None,
                ..episode.clone()
            };
            &keeping_image
        } else {
            episode
        };
        if store::upsert_episode_in(conn, subscription.id, stored_form, now)?.is_some() {
            changed += 1;
        }
    }
    Ok(changed)
}
