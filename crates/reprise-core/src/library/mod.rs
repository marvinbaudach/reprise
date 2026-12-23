pub mod artist_detail;
pub mod audio_effect_settings;
pub mod exclusions;
pub mod group_key;
pub(crate) mod import_errors;
pub mod library_doctor;
pub mod listenbrainz;
pub mod loudness;
pub mod loudness_store;
pub mod m3u;
pub(crate) mod mounts;
pub mod path_guard;
mod playlist_delete;
pub mod playlist_membership;
pub mod playlists;
pub mod relink;
pub mod remote_stats;
pub mod rhythmbox_import;
pub mod rhythmbox_locations;
#[cfg(test)]
mod rival_commit_contention_tests;
#[cfg(test)]
pub(crate) mod rival_commit_test_support;
pub mod scanner;
pub mod session;
mod session_lifecycle;
pub mod settings;
mod smart_playlist_edit;
pub mod smart_rules;
pub mod source;
#[cfg(test)]
pub(crate) mod source_test_support;
mod source_unix;
pub mod startup_tasks;
#[cfg(test)]
mod startup_tasks_loudness_tests;
pub mod stats;
pub mod stats_period;
pub mod stats_screen;
pub mod stats_snapshot;
pub mod tag_edit;
pub mod taste;
// The single seam that opens library content for a lofty parser — see its
// module doc for why all four tag readers go through one place.
#[cfg(test)]
mod cue_tag_edit_tests;
mod tag_edit_seed;
pub mod tag_edit_session;
mod tag_edit_write;
#[cfg(test)]
mod tag_edit_write_adversarial_tests;
mod tag_edit_write_pipeline;
mod tag_edit_write_report;
mod tag_file_write_pool;
mod tag_mutation;
mod tag_mutation_commit;
mod tag_mutation_guarded;
#[cfg(test)]
mod tag_mutation_guarded_tests;
pub(crate) mod tag_probe;
pub mod tag_write_job;
mod tag_write_lock;
#[cfg(test)]
mod tag_write_lock_tests;
pub use tag_write_lock::{TagWriteBusy, TagWriteLiveness, TagWriteLock, TagWriteLockAttempt};
pub mod trash_tracks;
pub mod watcher;
