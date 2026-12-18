pub(in crate::ui) mod badge;
mod concerts_section;
pub(in crate::ui) mod css;
mod feed_row;
mod feed_snapshot;
mod footer_state;
pub(in crate::ui) mod popover;
pub(in crate::ui) mod release_cover;
pub(in crate::ui) mod release_cover_gate;
#[cfg(test)]
mod release_cover_portrait_tests;
mod release_cover_tile;
pub(in crate::ui) mod release_row;
mod shell;

/// The New Releases feature's CSS section (D1), composed here so
/// `style::app_css` can call `updates::css()` the same way it calls
/// every other feature's aggregator (see e.g. `now_playing::css`).
pub(in crate::ui) fn css() -> String {
    css::css()
}

/// Whether New Releases may touch the network right now (`NET-1a`): the
/// module is on **and** the global online-sources gate is open. An unreadable
/// database counts as off. Every automatic New Releases request — the
/// background refresh, a fetch's start, its worker, the notification covers —
/// asks this instead of reading the module flag alone.
pub(in crate::ui) fn news_fetch_allowed(db: &reprise_core::db::Db) -> bool {
    reprise_core::online_sources::network_allowed_or_off(
        db,
        &reprise_core::modules::NEW_RELEASES_MODULE,
    )
}
