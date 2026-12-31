mod active_content_focus;
#[cfg(test)]
mod compact_mode_offer_tests;
pub(in crate::ui) mod content_stack;
#[cfg(test)]
mod cover_double_click_tests;
#[cfg(test)]
mod doctor_undo_window_tests;
pub(in crate::ui) mod focus_evidence;
pub(in crate::ui) mod library_chrome;
pub(in crate::ui) mod library_chrome_css;
pub(in crate::ui) mod library_shell;
pub(in crate::ui) mod metadata_navigation;
mod player_backends;
pub(in crate::ui) mod podcast_refresh_scheduler;
#[cfg(test)]
mod real_window_fold_tests;
#[cfg(test)]
mod real_window_nav_tests;
#[cfg(test)]
mod real_window_tests;
pub(in crate::ui) mod responsive_side_panels;
pub(in crate::ui) mod search_popover;
pub(in crate::ui) mod section_search;
#[cfg(test)]
mod section_search_reroute_tests;
pub(in crate::ui) mod section_search_wiring;
mod source_connectivity;
pub(in crate::ui) mod source_views;
mod source_views_smoke;
mod spectrogram_backend;
#[path = "window.rs"]
mod surface;
mod table_columns;
#[cfg(test)]
mod table_columns_click_tests;
pub(in crate::ui) mod visible_place;
pub(in crate::ui) mod window_action_wiring;
mod window_bootstrap;
mod window_build_badge;
mod window_content_pages;
pub(in crate::ui) mod window_decoration_strings;
pub(in crate::ui) mod window_decorations;
mod window_first_paint;
mod window_header;
#[cfg(test)]
mod window_layout_test_hook;
pub(in crate::ui) mod window_navigation;
pub(in crate::ui) mod window_now_playing_wiring;
#[cfg(test)]
mod window_online_module_effects_tests;
#[cfg(test)]
mod window_online_module_test_hook;
pub(in crate::ui) mod window_queue_model;
mod window_runtime_setup;
pub(in crate::ui) mod window_runtime_wiring;
pub(in crate::ui) mod window_smoke;

#[allow(
    unused_imports,
    reason = "child modules share the parent UI vocabulary through this import"
)]
use super::*;
pub(crate) use surface::build;
