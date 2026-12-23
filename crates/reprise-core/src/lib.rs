//! reprise-core: the cross-platform, GUI-free engine behind Reprise
//! (Transmission model — one core, multiple native frontends). Everything
//! here compiles from cross-platform crates only: no gtk4/libadwaita, no
//! gstreamer, no zbus, not even glib (`cargo tree -p reprise-core` is the
//! enforced proof). A frontend consumes: `db` (open/migrate/default_path);
//! `library` (scanner, watcher, playlists, m3u, settings, stats); the
//! `queries` and `view_source` windowed query layer; `queue` (playback
//! order engine); `format`; and the platform contracts — `playback`
//! (`PlaybackBackend` trait plus `PlayerEvent`) and `media_integration`
//! (`MediaIntegrationHandles` plus state/command types), plus `waveform`
//! (`WaveformBackend`) and `fingerprint` (`FingerprintBackend`) — whose concrete
//! implementations live in per-OS platform crates (Linux: GStreamer and
//! MPRIS in `reprise-platform-linux`).

// Production code must not panic on bad input or broken invariants: every
// fallible step returns an error instead. A genuine, documented invariant is
// suppressed at its site with `#[expect(clippy::<lint>, reason = "…")]`, and
// scripts/check-crate-layers.sh counts those suppressions against a budget.
// Test builds are exempt; test doubles legitimately use unreachable!/expect.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented,
        clippy::unreachable
    )
)]

pub mod agent_device_sync;
pub mod ai_conversion;
pub mod ai_jobs;
pub mod ai_promotion;
pub mod ai_staging;
pub mod artist_news;
mod artist_news_candidates;
pub mod artist_news_history;
mod artist_news_ledger;
pub mod artist_news_links;
pub mod artist_news_notify;
mod artist_news_parsing;
mod artist_news_pipeline;
mod artist_news_query;
pub mod artist_news_refresh;
mod artist_news_scope;
mod artist_news_view;
pub mod artist_portrait;
pub mod browser;
pub mod cache_root;
pub mod concerts;
pub mod connectivity;
pub mod cover;
pub mod cover_download;
pub mod cover_writeback;
pub mod crash_report;
pub mod cue;
#[cfg(test)]
mod cue_lookup_tests;
pub mod data_root;
pub mod db;
mod db_ai_jobs;
mod db_artist_news_fetch;
mod db_artwork;
mod db_change_log;
mod db_concerts;
mod db_cover_download;
mod db_cue_segments;
mod db_cue_wave3;
mod db_deleted_releases;
mod db_device_playlist_sources;
mod db_device_sync;
mod db_drop_audio_analysis_mix;
mod db_drop_sound_features;
mod db_equalizer;
mod db_grandfather;
mod db_library_doctor;
mod db_library_doctor_remote;
mod db_library_exclusions;
mod db_listen_history;
mod db_listens_back;
mod db_migrations;
mod db_mix_planner;
mod db_mobile_sync;
mod db_new_releases_accent;
mod db_new_releases_history;
mod db_new_releases_notify;
mod db_online_sources;
mod db_play_journal;
mod db_playlist_track_index;
mod db_podcast_channel_image;
mod db_podcast_last_success;
mod db_podcast_resume_scope;
mod db_podcasts_radio;
#[cfg(test)]
mod db_recent_test_support;
mod db_recently_added;
mod db_release_discography;
mod db_releases_view_scope;
mod db_schema_baseline;
mod db_scrobble_quarantine;
mod db_smart_playlist_names;
mod db_sort_indexes;
mod db_spectrogram;
mod db_sync_log;
mod db_tag_write_jobs;
mod deleted_releases;
pub mod device_sync;
pub mod diagnostics;
pub mod equalizer;
pub mod error;
pub use error::CoreError;
pub mod events;
pub mod external_link;
pub mod fingerprint;
pub mod format;
mod http_body;
pub mod library;
pub use library::library_doctor;
pub mod location;
pub mod lyrics;
mod marker_expiry;
pub mod media_integration;
pub mod models;
pub mod modules;
pub mod musicbrainz;
pub(crate) mod net;
/// The one HTTP agent constructor other crates may use, see [`net::client`].
pub use net::client::default_agent as default_http_agent;
pub mod online_sources;
pub mod pcm_resample;
pub mod perf_report;
pub mod playback;
pub mod playback_history;
pub mod podcasts;
pub mod provenance;
mod punctuation_fold;
pub mod queries;
pub mod queue;
pub mod radio;
pub mod remote_image;
pub mod render_data_segments;
pub mod render_data_session;
pub mod run_log;
pub mod scrobbling;
pub mod source_error;
pub mod spectrogram;
pub mod spectrogram_backfill;
pub mod state_root;
pub mod stem_separation;
pub(crate) mod sync;
pub mod time;
pub mod up_next;
pub mod updates;
pub mod view_source;
pub mod visuals;
pub mod waveform;
pub mod waveform_cache;
mod writeback_publish;

#[cfg(test)]
mod log_capture;

#[cfg(test)]
mod artist_news_candidates_tests;
#[cfg(test)]
mod artist_news_deleted_memory_tests;
#[cfg(test)]
mod artist_news_parsing_tests;
#[cfg(test)]
mod artist_news_pipeline_stop_early_tests;
#[cfg(test)]
mod artist_news_pipeline_tests;
#[cfg(test)]
mod artist_news_progress_tests;
#[cfg(test)]
mod artist_news_query_tests;
#[cfg(test)]
mod artist_news_view_tests;
#[cfg(test)]
mod deleted_releases_tests;
#[cfg(test)]
mod fingerprint_tests;
#[cfg(test)]
mod read_first_transaction_tests;
