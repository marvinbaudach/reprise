//! Serial podcast refresh and download pipeline.

use std::path::Path;

use rusqlite::Connection;

#[path = "pipeline_retry.rs"]
mod retry;
use retry::{clear_retry, pending_retry, previous_attempt, set_retry, RetryKey};

use crate::{db::Db, source_error::SourceErrorKind};

use super::download_state::DownloadProgress;
#[cfg(test)]
use super::download_state::DownloadState;
use super::feed::{ParsedEpisode, ParsedFeed};
use super::http::Response;
use super::refresh::{RefreshPolicy, RefreshRequest};
use super::{PodcastError, PodcastKind, SubscriptionRow};

#[path = "pipeline_load_more.rs"]
mod load_more;
pub use load_more::load_more_youtube;

#[path = "pipeline_sync.rs"]
mod sync;
pub use sync::{sync_subscription, SyncAbort, SyncError, SyncProgress};

#[path = "pipeline_episode_artwork.rs"]
mod episode_artwork;

const OFFICIAL_YOUTUBE_LIMIT: usize = 15;

pub trait FeedFetcher {
    fn fetch(&self, subscription: &SubscriptionRow) -> Result<Response, PodcastError>;
    fn fetch_url(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<Response, PodcastError> {
        super::http::get_feed_conditional(url, etag, last_modified)
    }
    fn download(&self, url: &str, destination: &Path) -> Result<(), PodcastError>;
    /// Fetches the bytes of a show's artwork, for a refresh that has to see the
    /// image a feed moved to before it lets go of the one it has cached.
    /// Fetchers that do not reach the network (every test double) answer with
    /// an error by default, so a refresh keeps the stored URL instead of going
    /// online behind their back; only [`HttpFeedFetcher`] fetches.
    fn fetch_artwork(&self, _url: &str) -> Result<Vec<u8>, String> {
        Err("this fetcher does not fetch artwork".to_owned())
    }

    fn download_with_progress(
        &self,
        url: &str,
        destination: &Path,
        _on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<(), PodcastError> {
        self.download(url, destination)
    }
}

pub trait YoutubeFetcher {
    fn resolve_channel_url(&self, _url: &str) -> Result<Option<String>, PodcastError> {
        Ok(None)
    }
    fn list(&self, url: &str, limit: usize) -> Result<ParsedFeed, PodcastError>;
    fn list_range(&self, url: &str, end: usize) -> Result<ParsedFeed, PodcastError> {
        self.list(url, end)
    }
    fn download(&self, url: &str, destination: &Path) -> Result<(), PodcastError>;

    fn download_with_progress(
        &self,
        url: &str,
        destination: &Path,
        _on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<(), PodcastError> {
        self.download(url, destination)
    }

    fn download_with_metadata_and_progress(
        &self,
        url: &str,
        destination: &Path,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<super::ytdlp::YoutubeDownloadMetadata, PodcastError> {
        self.download_with_progress(url, destination, on_progress)
            .map(|_| super::ytdlp::YoutubeDownloadMetadata::default())
    }

    /// `AC-26`: an extraction spent on the episode's category alone, for the
    /// episodes the download path can no longer reach. A fetcher that knows
    /// no categories answers "nothing learned" rather than failing — an
    /// unclassified episode is a normal outcome here, not an error.
    fn classify(&self, _url: &str) -> Result<super::classify::EpisodeClassification, PodcastError> {
        Ok(super::classify::EpisodeClassification::default())
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HttpFeedFetcher;

impl FeedFetcher for HttpFeedFetcher {
    fn fetch(&self, subscription: &SubscriptionRow) -> Result<Response, PodcastError> {
        super::http::get_feed_conditional(
            &subscription.feed_url,
            subscription.etag.as_deref(),
            subscription.last_modified.as_deref(),
        )
    }

    fn download(&self, url: &str, destination: &Path) -> Result<(), PodcastError> {
        super::http::download(url, destination)
    }

    fn fetch_artwork(&self, url: &str) -> Result<Vec<u8>, String> {
        super::source_artwork::fetch(url).map_err(|error| error.to_string())
    }

    fn download_with_progress(
        &self,
        url: &str,
        destination: &Path,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<(), PodcastError> {
        super::http::download_with_progress(url, destination, on_progress)
    }
}

impl YoutubeFetcher for super::ytdlp::YtDlp {
    fn resolve_channel_url(&self, url: &str) -> Result<Option<String>, PodcastError> {
        Ok(super::ytdlp::YtDlp::list(self, url)?.source_url)
    }

    fn list(&self, url: &str, limit: usize) -> Result<ParsedFeed, PodcastError> {
        let listing = super::youtube::project_playlist(super::ytdlp::YtDlp::list(self, url)?);
        Ok(project_youtube_feed(listing, limit))
    }

    fn download(&self, url: &str, destination: &Path) -> Result<(), PodcastError> {
        super::ytdlp::YtDlp::download(self, url, destination).map(|_| ())
    }

    fn list_range(&self, url: &str, end: usize) -> Result<ParsedFeed, PodcastError> {
        let listing =
            super::youtube::project_playlist(super::ytdlp::YtDlp::list_range(self, url, end)?);
        Ok(project_youtube_feed(listing, end))
    }

    fn download_with_progress(
        &self,
        url: &str,
        destination: &Path,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<(), PodcastError> {
        super::ytdlp::YtDlp::download_with_progress(self, url, destination, on_progress).map(|_| ())
    }

    fn download_with_metadata_and_progress(
        &self,
        url: &str,
        destination: &Path,
        on_progress: &mut dyn FnMut(DownloadProgress),
    ) -> Result<super::ytdlp::YoutubeDownloadMetadata, PodcastError> {
        super::ytdlp::YtDlp::download_with_progress(self, url, destination, on_progress)
    }

    fn classify(&self, url: &str) -> Result<super::classify::EpisodeClassification, PodcastError> {
        let resolved = super::ytdlp::YtDlp::resolve(self, url)?;
        Ok(super::classify::EpisodeClassification {
            media_category: resolved
                .categories
                .into_iter()
                .find(|category| !category.trim().is_empty()),
            duration_secs: resolved.duration_secs,
        })
    }
}

pub fn project_youtube_feed(listing: super::youtube::YoutubeListing, limit: usize) -> ParsedFeed {
    // yt-dlp names the channel in `channel`/`uploader` on most channel dumps,
    // but not on all of them — and where it does not, its `title` *is* the
    // channel name, because this path fetches a channel URL rather than the
    // uploads playlist. (The useless "Videos" title comes from the RSS feed,
    // which is a different path and is handled where that feed is parsed.)
    // Falling through to `None` here is what made a freshly added channel fall
    // back to its own URL as a title.
    let channel = listing.channel.or(listing.title);
    ParsedFeed {
        title: channel.clone(),
        author: channel,
        description: None,
        // Was a hard `None` until 2026-08-18, which is why
        // `podcast_subscriptions.image_url` could never hold a channel avatar.
        image_url: listing.image_url,
        episodes: listing
            .episodes
            .into_iter()
            .take(limit)
            .map(|episode| ParsedEpisode {
                guid: episode.guid,
                title: episode.title,
                image_url: episode.image_url,
                audio_url: episode.audio_url,
                page_url: None,
                published_at: episode.published_at,
                duration_secs: episode.duration_secs,
            })
            .collect(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefreshFailure {
    pub subscription_id: i64,
    pub title: String,
    pub kind: SourceErrorKind,
    pub classified_cause: &'static str,
}

impl RefreshFailure {
    pub(crate) fn from_error(
        subscription_id: i64,
        title: impl Into<String>,
        error: &PodcastError,
    ) -> Self {
        Self {
            subscription_id,
            title: title.into(),
            kind: SourceErrorKind::from(error),
            classified_cause: error.classify(),
        }
    }
}

/// How a single subscription's refresh attempt ended. Distinct from
/// `RefreshFailure`, which only ever describes a failure — this covers every
/// outcome so `RefreshSummary::subscriptions` can carry one record per
/// attempted subscription regardless of how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscriptionOutcome {
    Refreshed,
    NotModified,
    Failed,
}

/// Per-subscription cost of one refresh, logged so a slow refresh is
/// diagnosable from the app's own log instead of reconstructed after the
/// fact (measured 2026-09-22: 14.4 s steady state, floor-bound by the
/// process-wide HTTP rate limiter in `http.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubscriptionRefresh {
    pub subscription_id: i64,
    pub kind: PodcastKind,
    pub elapsed_ms: u64,
    pub outcome: SubscriptionOutcome,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefreshSummary {
    pub attempted: usize,
    pub refreshed: usize,
    pub not_modified: usize,
    pub failed: usize,
    pub failures: Vec<RefreshFailure>,
    pub episodes_inserted: usize,
    pub episodes_updated: usize,
    pub subscriptions: Vec<SubscriptionRefresh>,
    pub elapsed_ms: u64,
}

impl RefreshSummary {
    fn push_failure(&mut self, subscription: &SubscriptionRow, error: &PodcastError) {
        self.failed += 1;
        self.failures.push(RefreshFailure::from_error(
            subscription.id,
            &subscription.title,
            error,
        ));
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PipelineError {
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error(transparent)]
    Provider(#[from] PodcastError),
    #[error("YouTube channel is no longer available")]
    YoutubeSourceUnavailable,
    #[error(transparent)]
    Cleanup(#[from] super::downloads::CleanupError),
    #[error("podcast episode does not exist")]
    EpisodeNotFound,
    #[error("a download for this episode is already running")]
    DownloadAlreadyRunning,
    #[error("podcast sync was cancelled")]
    SyncAborted,
    #[error("podcast subscription does not exist")]
    SubscriptionNotFound,
}

impl From<crate::CoreError> for PipelineError {
    fn from(error: crate::CoreError) -> Self {
        Self::Database(error.into())
    }
}

#[path = "pipeline_download.rs"]
mod download;
#[cfg(test)]
use download::remove_completed_download;
pub use download::{download_episode, download_episode_waiting};

pub fn refresh(
    db: &Db,
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    now: i64,
    request: RefreshRequest,
) -> Result<RefreshSummary, PipelineError> {
    let conn = db.conn();
    refresh_to_root_in(
        conn,
        feed_fetcher,
        youtube_fetcher,
        now,
        request,
        &super::downloads::default_download_root(),
    )
}

pub fn refresh_to_root(
    db: &Db,
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    now: i64,
    request: RefreshRequest,
    download_root: &Path,
) -> Result<RefreshSummary, PipelineError> {
    let conn = db.conn();
    refresh_to_root_in(
        conn,
        feed_fetcher,
        youtube_fetcher,
        now,
        request,
        download_root,
    )
}

/// Persists the canonical channel URL a `@handle` resolved to, so later
/// refreshes skip the yt-dlp round trip entirely.
///
/// The write is refused when another subscription already holds that URL. That
/// is the right outcome — two rows must not share a `feed_url` — but it leaves
/// the handle subscription resolving forever, so it is worth a line in the log
/// rather than a discarded `bool`.
fn adopt_resolved_channel_url(
    conn: &Connection,
    subscription_id: i64,
    channel_url: &str,
) -> Result<(), rusqlite::Error> {
    if !super::store::update_feed_url_in(conn, subscription_id, channel_url)? {
        tracing::warn!(
            subscription_id,
            channel_url,
            "resolved channel URL already belongs to another subscription; keeping the handle URL"
        );
    }
    Ok(())
}

fn refresh_to_root_in(
    conn: &Connection,
    feed_fetcher: &dyn FeedFetcher,
    youtube_fetcher: &dyn YoutubeFetcher,
    now: i64,
    request: RefreshRequest,
    download_root: &Path,
) -> Result<RefreshSummary, PipelineError> {
    let started = std::time::Instant::now();
    let config = super::config::load_in(conn)?;
    let rss_allowed = super::config::source_network_allowed_in(conn, PodcastKind::Rss)?;
    let youtube_allowed = super::config::source_network_allowed_in(conn, PodcastKind::Youtube)?;
    let jitter = super::refresh::jitter_seconds(&database_seed(conn)?);
    let subscriptions = super::store::active_subscriptions_in(conn)?;
    let mut summary = RefreshSummary::default();
    for subscription in subscriptions {
        if let Some(kind) = request.kind {
            if subscription.kind != kind {
                continue;
            }
        }
        let retry_key = RetryKey {
            connection: std::ptr::from_ref(conn).addr(),
            subscription_id: subscription.id,
        };
        if !matches!(request.policy, RefreshPolicy::Force) {
            let retry = if subscription.last_outcome.as_deref() == Some("failed") {
                pending_retry(retry_key)
            } else {
                clear_retry(retry_key);
                None
            };
            let due = retry.map_or_else(
                || match request.policy {
                    RefreshPolicy::Due => super::refresh::refresh_due_with_hours(
                        subscription.last_fetch_at,
                        now,
                        config.refresh_hours,
                        jitter,
                    ),
                    RefreshPolicy::StaleFor { seconds } => {
                        super::refresh::refresh_due_after_seconds(
                            subscription.last_fetch_at,
                            now,
                            seconds,
                        )
                    }
                    RefreshPolicy::Force => true,
                },
                |retry| retry.is_due(now),
            );
            if !due {
                continue;
            }
        }
        sync::refresh_one_in(sync::RefreshOneParams {
            conn,
            feed_fetcher,
            youtube_fetcher,
            now,
            policy: request.policy,
            download_root,
            config: &config,
            rss_allowed,
            youtube_allowed,
            subscription: &subscription,
            summary: &mut summary,
            abort: &SyncAbort::default(),
            on_progress: &mut |_| {},
        })?;
    }
    super::downloads::enforce_cleanup_in(
        conn,
        download_root,
        config.cleanup_policy,
        config.keep_downloaded_default,
        now,
    )?;
    summary.elapsed_ms = elapsed_ms(started);
    tracing::info!(
        policy = ?request.policy,
        kind = ?request.kind,
        subscriptions = summary.attempted,
        elapsed_ms = summary.elapsed_ms,
        "podcast refresh completed"
    );
    Ok(summary)
}

fn elapsed_ms(started: std::time::Instant) -> u64 {
    started.elapsed().as_millis() as u64
}

fn record_failed_outcome_in(
    conn: &Connection,
    subscription_id: i64,
) -> Result<(), rusqlite::Error> {
    // A retryable failure changes the readable state immediately without
    // pretending that the last successful fetch happened just now.
    conn.execute(
        "UPDATE podcast_subscriptions
         SET last_outcome = 'failed'
         WHERE id = ?1",
        [subscription_id],
    )?;
    Ok(())
}

fn reclaim_download(
    conn: &Connection,
    download_root: &Path,
    subscription: &SubscriptionRow,
    episode: &ParsedEpisode,
    episode_id: i64,
) -> Result<(), PipelineError> {
    let Some(row) = super::store::episode_in(conn, episode_id)? else {
        return Ok(());
    };
    if row.downloaded_path.is_some() {
        return Ok(());
    }
    if let Some(path) =
        super::downloads::reclaim_existing(download_root, &subscription.feed_url, &episode.guid)
            .map_err(super::downloads::CleanupError::from)?
    {
        let bytes = std::fs::metadata(&path)
            .map_err(super::downloads::CleanupError::from)?
            .len()
            .min(i64::MAX as u64) as i64;
        super::downloads::set_downloaded_file_in(conn, episode_id, path.to_str(), Some(bytes))?;
    }
    Ok(())
}

fn database_seed(conn: &Connection) -> Result<String, rusqlite::Error> {
    conn.query_row(
        "SELECT file FROM pragma_database_list WHERE name = 'main'",
        [],
        |row| row.get::<_, String>(0),
    )
    .map(|value| {
        if value.is_empty() {
            "podcasts-in-memory".to_owned()
        } else {
            value
        }
    })
}

#[cfg(test)]
#[path = "pipeline_youtube_test_support.rs"]
mod youtube_test_support;

#[cfg(test)]
#[path = "pipeline_youtube_projection_tests.rs"]
mod youtube_projection_tests;

#[cfg(test)]
#[path = "pipeline_youtube_duration_tests.rs"]
mod youtube_duration_tests;

#[cfg(test)]
#[path = "pipeline_youtube_handle_tests.rs"]
mod youtube_handle_tests;

#[cfg(test)]
#[path = "pipeline_youtube_window_tests.rs"]
mod youtube_window_tests;

#[cfg(test)]
#[path = "pipeline_youtube_gate_tests.rs"]
mod youtube_gate_tests;

#[cfg(test)]
#[path = "pipeline_load_more_artwork_tests.rs"]
mod load_more_artwork_tests;

#[cfg(test)]
#[path = "pipeline_refresh_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "pipeline_download_tests.rs"]
mod download_tests;

#[cfg(test)]
#[path = "fill_downloads_tests.rs"]
mod fill_downloads_tests;

#[cfg(test)]
#[path = "pipeline_refresh_policy_tests.rs"]
mod refresh_policy_tests;

#[cfg(test)]
#[path = "pipeline_sync_tests.rs"]
mod sync_tests;

#[cfg(test)]
#[path = "pipeline_artwork_tests.rs"]
mod artwork_tests;

#[cfg(test)]
#[path = "pipeline_episode_artwork_tests.rs"]
mod episode_artwork_tests;

#[cfg(test)]
#[path = "pipeline_tag_tests.rs"]
mod tag_tests;
