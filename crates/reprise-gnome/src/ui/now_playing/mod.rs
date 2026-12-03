pub(in crate::ui) mod artist_portrait_worker;
mod cover_bloom;
mod cover_bloom_area;
mod cover_cloud;
mod cover_cloud_blob;
#[cfg(test)]
mod cover_edge_tests;
mod cover_scrim;
mod cover_shadow;
#[cfg(test)]
mod cover_wiring_tests;
pub(in crate::ui) mod now_playing_column;
mod now_playing_head;
mod now_playing_light;
mod panel_state;
mod panel_tint;
#[cfg(test)]
mod render_probe;
pub(in crate::ui) mod song_visualizer;
#[path = "now_playing.rs"]
mod surface;
mod surface_css;
pub(in crate::ui) mod up_next_panel;

#[allow(
    unused_imports,
    reason = "child modules share the parent UI vocabulary through this import"
)]
use super::*;
pub(in crate::ui) use surface::NowPlayingPanel;

pub(in crate::ui) fn css() -> String {
    [surface::css(), up_next_panel::css(), song_visualizer::css()].join("\n")
}
