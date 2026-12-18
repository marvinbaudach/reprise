pub(in crate::ui) mod preference_appearance;
pub(in crate::ui) mod preference_background_bar;
pub(in crate::ui) mod preference_concerts;
pub(in crate::ui) mod preference_dependencies;
pub(in crate::ui) mod preference_effects;
mod preference_equalizer;
pub(in crate::ui) mod preference_layout;
pub(in crate::ui) mod preference_layout_preview;
pub(in crate::ui) mod preference_library;
mod preference_library_rhythmbox;
pub(in crate::ui) mod preference_listenbrainz;
pub(in crate::ui) mod preference_listenbrainz_row;
pub(in crate::ui) mod preference_location;
mod preference_module_state;
pub(in crate::ui) mod preference_new_releases;
pub(in crate::ui) mod preference_online_master;
mod preference_online_module_effects;
pub(in crate::ui) mod preference_playback;
mod preference_playback_page;
pub(in crate::ui) mod preference_plugin_chrome;
pub(in crate::ui) mod preference_plugins;
pub(in crate::ui) mod preference_podcasts;
pub(in crate::ui) mod preference_radio;
pub(in crate::ui) mod preference_rhythmbox;
pub(in crate::ui) mod preference_scrobbling;
pub(in crate::ui) mod preference_visual_strings;
pub(in crate::ui) mod preference_window_decorations;
pub(in crate::ui) mod preference_youtube;
mod preferences_search;
mod preferences_search_index;
mod preferences_search_results;
pub(in crate::ui) mod preferences_window;
#[path = "preferences.rs"]
mod surface;

#[allow(
    unused_imports,
    reason = "child modules share the parent UI vocabulary through this import"
)]
use super::*;
pub(in crate::ui) use surface::{action_row, replay_gain_index, PreferencesContext, SMOKE_ENV};
