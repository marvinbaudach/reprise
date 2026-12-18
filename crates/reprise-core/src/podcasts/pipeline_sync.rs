//! Per-subscription feed sync and its observable progress contract.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use rusqlite::{Connection, Transaction, TransactionBehavior};

use super::episode_artwork::plan_episode_artwork;
use super::{
    adopt_resolved_channel_url, clear_retry, elapsed_ms, previous_attempt, reclaim_download,
    record_failed_outcome_in, set_retry, FeedFetcher, PipelineError, RefreshSummary, RetryKey,
    SubscriptionOutcome, SubscriptionRefresh, YoutubeFetcher, OFFICIAL_YOUTUBE_LIMIT,
};
use crate::db::Db;
use crate::podcasts::config::PodcastConfig;
use crate::podcasts::feed::ParsedEpisode;
use crate::podcasts::refresh::RefreshPolicy;
use crate::podcasts::store::FetchSuccess;
use crate::podcasts::{PodcastError, PodcastKind, SubscriptionRow};
use crate::source_error::SourceErrorKind;

/// Entries to ask yt-dlp for when filling missing runtimes. Fixed, not
/// derived from the gap count: the gaps are not always the newest episodes
/// (Nordheim Melodies needed ~98 entries for gaps that a 30-entry window
/// missed), and a window that leaves a residue re-lists on every later
/// refresh. Measured cost at 200 entries: ~3 s.
const DURATION_FILL_WINDOW: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct SyncAbort {
    cancelled: Arc<AtomicBool>,
}

impl SyncAbort {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Whether both handles identify the same scoped sync request.
    #[must_use]
    pub fn is_same_request(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.cancelled, &other.cancelled)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncError {
    Source(SourceErrorKind),
    Database,
    SubscriptionUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncProgress {
    Started,
    FeedRead { episodes_found: usize },
    FetchingArtwork,
    Done(RefreshSummary),
    Failed(SyncError),
}

struct FeedRead {
    feed: crate::podcasts::feed::ParsedFeed,
    response: Option<crate::podcasts::http::Response>,
    resolved_channel_url: Option<String>,
}

enum FeedReadOutcome {
    Changed(FeedRead),
    NotModified {
        resolved_channel_url: Option<String>,
    },
}

pub fn sync_subscription(
    db: &Db,
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    now: i64,
    subscription_id: i64,
    abort: &SyncAbort,
    on_progress: &mut dyn FnMut(SyncProgress),
) -> Result<RefreshSummary, PipelineError> {
    on_progress(SyncProgress::Started);
    let result = sync_subscription_in(
        db,
        feed_fetcher,
        youtube_fetcher,
        now,
        subscription_id,
        abort,
        on_progress,
    );
    if let Err(error) = &result {
        if !matches!(error, PipelineError::SyncAborted) {
            on_progress(SyncProgress::Failed(match error {
                PipelineError::SubscriptionNotFound => SyncError::SubscriptionUnavailable,
                _ => SyncError::Database,
            }));
        }
    }
    result
}

fn sync_subscription_in(
    db: &Db,
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    now: i64,
    subscription_id: i64,
    abort: &SyncAbort,
    on_progress: &mut dyn FnMut(SyncProgress),
) -> Result<RefreshSummary, PipelineError> {
    abort_if_requested(abort)?;
    let conn = db.conn();
    let config = crate::podcasts::config::load_in(conn)?;
    let rss_allowed = crate::podcasts::config::source_network_allowed_in(conn, PodcastKind::Rss)?;
    let youtube_allowed =
        crate::podcasts::config::source_network_allowed_in(conn, PodcastKind::Youtube)?;
    let Some(subscription) = crate::podcasts::store::subscription_in(conn, subscription_id)? else {
        return Err(PipelineError::SubscriptionNotFound);
    };
    if subscription.removed_at.is_some() {
        return Err(PipelineError::SubscriptionNotFound);
    }
    let mut summary = RefreshSummary::default();
    refresh_one_in(RefreshOneParams {
        conn,
        feed_fetcher,
        youtube_fetcher,
        now,
        policy: RefreshPolicy::Force,
        download_root: &crate::podcasts::downloads::default_download_root(),
        config: &config,
        rss_allowed,
        youtube_allowed,
        subscription: &subscription,
        summary: &mut summary,
        abort,
        on_progress,
    })?;
    abort_if_requested(abort)?;
    crate::podcasts::downloads::enforce_cleanup_in(
        conn,
        &crate::podcasts::downloads::default_download_root(),
        config.cleanup_policy,
        config.keep_downloaded_default,
        now,
    )?;
    if summary.failures.is_empty() {
        on_progress(SyncProgress::Done(summary.clone()));
    }
    Ok(summary)
}

pub(super) struct RefreshOneParams<'a, 'output> {
    pub conn: &'a Connection,
    pub feed_fetcher: &'a dyn FeedFetcher,
    pub youtube_fetcher: &'a dyn YoutubeFetcher,
    pub now: i64,
    pub policy: RefreshPolicy,
    pub download_root: &'a Path,
    pub config: &'a PodcastConfig,
    pub rss_allowed: bool,
    pub youtube_allowed: bool,
    pub subscription: &'a SubscriptionRow,
    pub summary: &'output mut RefreshSummary,
    pub abort: &'a SyncAbort,
    pub on_progress: &'output mut dyn FnMut(SyncProgress),
}

pub(super) fn refresh_one_in(params: RefreshOneParams<'_, '_>) -> Result<(), PipelineError> {
    let RefreshOneParams {
        conn,
        feed_fetcher,
        youtube_fetcher,
        now,
        policy,
        download_root,
        config,
        rss_allowed,
        youtube_allowed,
        subscription,
        summary,
        abort,
        on_progress,
    } = params;
    abort_if_requested(abort)?;
    summary.attempted += 1;
    let started = Instant::now();
    let retry_key = RetryKey {
        connection: std::ptr::from_ref(conn).addr(),
        subscription_id: subscription.id,
    };
    let read = read_feed(
        feed_fetcher,
        youtube_fetcher,
        config,
        rss_allowed,
        youtube_allowed,
        subscription,
    );
    let read = match read {
        Ok(FeedReadOutcome::Changed(read)) => read,
        Ok(FeedReadOutcome::NotModified {
            resolved_channel_url,
        }) => {
            abort_if_requested(abort)?;
            let transaction = conn.unchecked_transaction()?;
            if let Some(url) = resolved_channel_url.as_deref() {
                adopt_resolved_channel_url(&transaction, subscription.id, url)?;
            }
            crate::podcasts::store::update_fetch_not_modified_in(
                &transaction,
                subscription.id,
                now,
            )?;
            abort_if_requested(abort)?;
            transaction.commit()?;
            clear_retry(retry_key);
            summary.not_modified += 1;
            record_subscription_timing(
                summary,
                subscription,
                started,
                SubscriptionOutcome::NotModified,
            );
            return Ok(());
        }
        Err(error) => {
            record_failure(conn, subscription, now, policy, retry_key, &error, summary)?;
            record_subscription_timing(summary, subscription, started, SubscriptionOutcome::Failed);
            on_progress(SyncProgress::Failed(SyncError::Source(
                SourceErrorKind::from(&error),
            )));
            return Ok(());
        }
    };

    on_progress(SyncProgress::FeedRead {
        episodes_found: read.feed.episodes.len(),
    });
    abort_if_requested(abort)?;

    // Before the write lock: this may fetch images. The step is announced
    // right before the first fetch, so the label is true while the user waits;
    // a refresh with nothing to fetch announces it at the lock below instead.
    let mut announced = false;
    let mut announce = || {
        if !announced {
            announced = true;
            on_progress(SyncProgress::FetchingArtwork);
        }
    };
    let image = adoptable_image_url(
        conn,
        subscription.image_url.as_deref(),
        read.feed.image_url.as_deref(),
        &mut |url| {
            announce();
            feed_fetcher.fetch_artwork(url)
        },
    );
    abort_if_requested(abort)?;
    let episode_art = plan_episode_artwork(
        conn,
        subscription.id,
        &read.feed.episodes,
        abort,
        &mut |url| {
            announce();
            feed_fetcher.fetch_artwork(url)
        },
    )?;

    // Take the write lock before the active read. This makes removal from a
    // second connection wait or fail before the check instead of committing
    // between this snapshot and the episode writes.
    let transaction = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let active = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM podcast_subscriptions WHERE id = ?1 AND removed_at IS NULL)",
        [subscription.id],
        |row| row.get::<_, bool>(0),
    )?;
    if !active {
        return Err(PipelineError::SubscriptionNotFound);
    }
    if !announced {
        on_progress(SyncProgress::FetchingArtwork);
    }
    abort_if_requested(abort)?;
    if let Some(url) = read.resolved_channel_url.as_deref() {
        adopt_resolved_channel_url(&transaction, subscription.id, url)?;
    }
    let baseline = crate::podcasts::store::future_only_baseline_in(&transaction, subscription.id)?
        .into_iter()
        .collect::<HashSet<_>>();
    let first_seen_at = if matches!(
        subscription.last_outcome.as_deref(),
        Some("ok" | "not_modified")
    ) {
        now
    } else {
        subscription.added_at
    };
    for episode in &read.feed.episodes {
        abort_if_requested(abort)?;
        if baseline.contains(&episode.guid) {
            continue;
        }
        // `#1554`: an episode that keeps its stored image URL is written with
        // no URL, which the upsert reads as "leave the column alone".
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
        let Some(upsert) = crate::podcasts::store::upsert_episode_in(
            &transaction,
            subscription.id,
            stored_form,
            first_seen_at,
        )?
        else {
            continue;
        };
        if upsert.inserted {
            summary.episodes_inserted += 1;
        } else {
            summary.episodes_updated += 1;
        }
        reclaim_download(
            &transaction,
            download_root,
            subscription,
            episode,
            upsert.episode_id,
        )?;
    }
    abort_if_requested(abort)?;
    let response = read.response.as_ref();
    let declined_while_gate_closed =
        image.declined_while_gate_closed || episode_art.declined_while_gate_closed;
    crate::podcasts::store::update_fetch_success_in(
        &transaction,
        subscription.id,
        now,
        FetchSuccess {
            // A refresh that declined the feed's image only because artwork
            // loading is off must read the body again once it is on, so it
            // keeps the validators it would be answered `304` with.
            etag: response
                .and_then(|value| value.etag.as_deref())
                .filter(|_| !declined_while_gate_closed),
            last_modified: response
                .and_then(|value| value.last_modified.as_deref())
                .filter(|_| !declined_while_gate_closed),
            title: match subscription.kind {
                PodcastKind::Rss => read.feed.title.as_deref(),
                PodcastKind::Youtube => crate::podcasts::youtube::subscription_title(&read.feed),
            },
            author: read.feed.author.as_deref(),
            image_url: image.url,
        },
    )?;
    abort_if_requested(abort)?;
    transaction.commit()?;
    if !abort.is_cancelled() {
        // Keep this listing after the commit: the IMMEDIATE transaction holds the write lock,
        // and running a 1-3 s yt-dlp subprocess inside it would block every other writer.
        let channel_url = read
            .resolved_channel_url
            .as_deref()
            .unwrap_or(&subscription.feed_url);
        if let Err(error) = fill_missing_youtube_durations(
            conn,
            youtube_fetcher,
            youtube_allowed,
            subscription,
            channel_url,
        ) {
            tracing::warn!(
                subscription_id = subscription.id,
                %error,
                "podcast duration store failed"
            );
        }
    }
    clear_retry(retry_key);
    summary.refreshed += 1;
    record_subscription_timing(
        summary,
        subscription,
        started,
        SubscriptionOutcome::Refreshed,
    );
    Ok(())
}

/// `#1514`: the image URL a refresh may store for a show.
///
/// The artwork cache is keyed by the whole URL. A feed that reports another
/// URL than the stored one (another host, or a CDN token in the query) would
/// turn the show header and every episode row that falls back to the show
/// image into a cache miss, and with artwork loading off the placeholder
/// stays for good, against the promise that switching a module off never
/// hides a cached image. So while the stored URL's image is on disk, the new
/// URL replaces it only once its own image is on disk too: fetched here when
/// artwork loading is on, never when it is off. The cache itself is left
/// alone, so no entry can ever answer for a URL it was not fetched from.
pub(super) fn adoptable_image_url<'a>(
    conn: &Connection,
    stored: Option<&str>,
    reported: Option<&'a str>,
    fetch: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
) -> AdoptedImage<'a> {
    use crate::remote_image::{resolve, CacheScope, ImageOutcome};
    let Some(new) = reported else {
        return AdoptedImage::default();
    };
    let adopt = AdoptedImage {
        url: Some(new),
        declined_while_gate_closed: false,
    };
    let Some(old) = stored.filter(|old| old.trim() != new.trim()) else {
        return adopt;
    };
    let scope = CacheScope::Persistent;
    let mut never = |_: &str| Err("cache-only lookup must not fetch".to_owned());
    if !matches!(
        resolve(Some(old), scope, false, &mut never),
        ImageOutcome::Cached(_)
    ) {
        return adopt;
    }
    let allowed =
        crate::online_sources::network_allowed_or_off_in(conn, &crate::modules::ARTWORK_MODULE);
    match resolve(Some(new), scope, allowed, fetch) {
        ImageOutcome::Cached(_) | ImageOutcome::Fetched(_) => adopt,
        // Only a closed gate is worth re-reading the body for. A failed fetch
        // keeps the validators, so a permanently unfetchable image is retried
        // when the feed body changes, not on every refresh.
        ImageOutcome::NotAllowed => AdoptedImage {
            url: None,
            declined_while_gate_closed: true,
        },
        ImageOutcome::NoUrl | ImageOutcome::FetchFailed => AdoptedImage::default(),
    }
}

/// What [`adoptable_image_url`] decided for a refresh.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct AdoptedImage<'a> {
    /// The URL to store, or `None` to keep the stored one.
    pub(super) url: Option<&'a str>,
    /// The feed's new image was declined only because artwork loading is off.
    pub(super) declined_while_gate_closed: bool,
}

/// Records this subscription's refresh cost on the summary and logs it, so a
/// slow refresh is diagnosable from the app's own log instead of
/// reconstructed after the fact from `last_fetch_at` timestamps.
fn record_subscription_timing(
    summary: &mut RefreshSummary,
    subscription: &SubscriptionRow,
    started: Instant,
    outcome: SubscriptionOutcome,
) {
    let elapsed_ms = elapsed_ms(started);
    tracing::info!(
        subscription_id = subscription.id,
        kind = ?subscription.kind,
        elapsed_ms,
        outcome = ?outcome,
        "podcast subscription refresh finished"
    );
    summary.subscriptions.push(SubscriptionRefresh {
        subscription_id: subscription.id,
        kind: subscription.kind,
        elapsed_ms,
        outcome,
    });
}

fn fill_missing_youtube_durations(
    conn: &Connection,
    youtube_fetcher: &dyn YoutubeFetcher,
    youtube_allowed: bool,
    subscription: &SubscriptionRow,
    channel_url: &str,
) -> Result<(), rusqlite::Error> {
    if subscription.kind != PodcastKind::Youtube || !youtube_allowed {
        return Ok(());
    }
    let gaps = crate::podcasts::store::episodes_missing_duration_in(conn, subscription.id)?;
    if gaps == 0 {
        return Ok(());
    }
    let listing_url = crate::podcasts::youtube::videos_tab_url(channel_url);
    let feed = match youtube_fetcher.list_range(&listing_url, DURATION_FILL_WINDOW) {
        Ok(feed) => feed,
        Err(error) => {
            tracing::warn!(
                subscription_id = subscription.id,
                %error,
                "podcast duration listing failed"
            );
            return Ok(());
        }
    };
    let durations: Vec<(String, i64)> = feed
        .episodes
        .into_iter()
        .filter_map(|episode| Some((episode.guid, episode.duration_secs?)))
        .filter(|(_, secs)| *secs > 0)
        .collect();
    let transaction = conn.unchecked_transaction()?;
    crate::podcasts::store::fill_missing_durations_in(&transaction, subscription.id, &durations)?;
    transaction.commit()
}

fn read_feed(
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    config: &PodcastConfig,
    rss_allowed: bool,
    youtube_allowed: bool,
    subscription: &SubscriptionRow,
) -> Result<FeedReadOutcome, PodcastError> {
    match subscription.kind {
        PodcastKind::Rss if rss_allowed => feed_fetcher
            .fetch(subscription)
            .and_then(|response| {
                let feed = crate::podcasts::feed::parse_feed(&response.body, config.import_count)?;
                Ok(FeedReadOutcome::Changed(FeedRead {
                    feed,
                    response: Some(response),
                    resolved_channel_url: None,
                }))
            })
            .or_else(|error| match error {
                PodcastError::NotModified => Ok(FeedReadOutcome::NotModified {
                    resolved_channel_url: None,
                }),
                error => Err(error),
            }),
        PodcastKind::Rss => Err(PodcastError::Disabled(
            "RSS podcasts are disabled".to_owned(),
        )),
        PodcastKind::Youtube if youtube_allowed => {
            read_youtube_feed(feed_fetcher, youtube_fetcher, config, subscription)
        }
        PodcastKind::Youtube => Err(PodcastError::Disabled(
            "YouTube sources are disabled".to_owned(),
        )),
    }
}

fn read_youtube_feed(
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    config: &PodcastConfig,
    subscription: &SubscriptionRow,
) -> Result<FeedReadOutcome, PodcastError> {
    let channel_url = youtube_channel_url(youtube_fetcher, subscription)?;
    let resolved_channel_url = (channel_url != subscription.feed_url).then(|| channel_url.clone());
    if let Some(feed_url) = crate::podcasts::youtube::long_form_feed_url(&channel_url) {
        let official = feed_fetcher
            .fetch_url(
                &feed_url,
                subscription.etag.as_deref(),
                subscription.last_modified.as_deref(),
            )
            .and_then(|response| {
                let feed =
                    crate::podcasts::feed::parse_feed(&response.body, OFFICIAL_YOUTUBE_LIMIT)?;
                Ok(FeedReadOutcome::Changed(FeedRead {
                    feed,
                    response: Some(response),
                    resolved_channel_url: resolved_channel_url.clone(),
                }))
            });
        match official {
            Ok(read) => Ok(read),
            Err(PodcastError::NotModified) => Ok(FeedReadOutcome::NotModified {
                resolved_channel_url,
            }),
            Err(_) => youtube_fetcher
                .list(&channel_url, config.youtube_import_count)
                .map(|feed| {
                    FeedReadOutcome::Changed(FeedRead {
                        feed,
                        response: None,
                        resolved_channel_url,
                    })
                }),
        }
    } else {
        youtube_fetcher
            .list(&channel_url, config.youtube_import_count)
            .map(|feed| {
                FeedReadOutcome::Changed(FeedRead {
                    feed,
                    response: None,
                    resolved_channel_url,
                })
            })
    }
}

fn youtube_channel_url(
    youtube_fetcher: &dyn YoutubeFetcher,
    subscription: &SubscriptionRow,
) -> Result<String, PodcastError> {
    if crate::podcasts::youtube::long_form_feed_url(&subscription.feed_url).is_some() {
        Ok(subscription.feed_url.clone())
    } else {
        Ok(youtube_fetcher
            .resolve_channel_url(&subscription.feed_url)?
            .unwrap_or_else(|| subscription.feed_url.clone()))
    }
}

fn record_failure(
    conn: &Connection,
    subscription: &SubscriptionRow,
    now: i64,
    policy: RefreshPolicy,
    retry_key: RetryKey,
    error: &PodcastError,
    summary: &mut RefreshSummary,
) -> Result<(), rusqlite::Error> {
    tracing::warn!(subscription_id = subscription.id, %error, "podcast refresh failed");
    let retry = if matches!(policy, RefreshPolicy::Force) {
        None
    } else {
        crate::podcasts::refresh::next_retry(error, previous_attempt(retry_key), now)
    };
    if retry.is_some() {
        record_failed_outcome_in(conn, subscription.id)?;
    } else {
        crate::podcasts::store::update_fetch_failed_in(conn, subscription.id, now)?;
    }
    set_retry(retry_key, retry);
    summary.push_failure(subscription, error);
    Ok(())
}

fn abort_if_requested(abort: &SyncAbort) -> Result<(), PipelineError> {
    if abort.is_cancelled() {
        Err(PipelineError::SyncAborted)
    } else {
        Ok(())
    }
}
