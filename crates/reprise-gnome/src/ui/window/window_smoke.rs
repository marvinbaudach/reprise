//! Small window-level verification hooks kept out of edge-tight `window.rs`.

use std::rc::Rc;

use gtk4::prelude::*;
use reprise_core::db::Db;
use reprise_core::library::settings;

const SMOKE_BAR_POSITION_ENV_VAR: &str = "REPRISE_SMOKE_BAR_POSITION";
const SMOKE_LISTENBRAINZ_ENV_VAR: &str = "REPRISE_SMOKE_LISTENBRAINZ";
const SMOKE_QUIT_ENV_VAR: &str = "REPRISE_SMOKE_QUIT";
const SMOKE_QUIT_DELAY_SECS_ENV_VAR: &str = "REPRISE_SMOKE_QUIT_DELAY_SECS";
const SMOKE_QUIT_DELAY_SECS_DEFAULT: u32 = 3;

pub(in crate::ui) fn arm_quit(window: &libadwaita::ApplicationWindow) {
    if std::env::var(SMOKE_QUIT_ENV_VAR).is_err() {
        return;
    }
    let delay_secs = std::env::var(SMOKE_QUIT_DELAY_SECS_ENV_VAR)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(SMOKE_QUIT_DELAY_SECS_DEFAULT);
    tracing::info!(
        delay_secs,
        "{SMOKE_QUIT_ENV_VAR} set: arming headless smoke-quit timer"
    );
    let window = window.clone();
    gtk4::glib::timeout_add_seconds_local(delay_secs, move || {
        tracing::info!("smoke-quit timer fired: closing main window");
        window.close();
        gtk4::glib::ControlFlow::Break
    });
}

pub(in crate::ui) fn arm_bar_position(
    conn: &Rc<Db>,
    library_player_bar: &crate::ui::player_bar::library_player_bar::LibraryPlayerBarShell,
) {
    let Ok(value) = std::env::var(SMOKE_BAR_POSITION_ENV_VAR) else {
        return;
    };
    let position = if value == "top" {
        settings::PlayerBarPosition::Top
    } else {
        settings::PlayerBarPosition::Bottom
    };
    {
        let conn = &conn;
        let _ = settings::set_player_bar_position(conn, position);
    }
    library_player_bar.set_position(position);
    tracing::info!(smoke_position = %value, "smoke: applied player bar position");
}

/// Queues one synthetic listen and starts the worker only when a debug build
/// also has a validated loopback-only API override. The fixed fake token and
/// metadata never represent user data and the hook cannot redirect a release
/// build or a real keyring token.
pub(in crate::ui) fn arm_listenbrainz(
    conn: &Rc<Db>,
    runtime: &Rc<super::scrobble_runtime::ScrobbleRuntime>,
) {
    if std::env::var(SMOKE_LISTENBRAINZ_ENV_VAR).as_deref() != Ok("exercise") {
        return;
    }
    let Some(api_root) = crate::ui::scrobbling::smoke::listenbrainz_api_root() else {
        tracing::warn!("ListenBrainz smoke requested without a loopback API root");
        return;
    };
    let listen = reprise_core::scrobbling::Listen {
        id: None,
        listened_at: 1_700_000_000,
        track: reprise_core::scrobbling::TrackMetadata {
            artist_name: "Reprise Smoke Artist".to_string(),
            track_name: "Reprise Smoke Track".to_string(),
            release_name: Some("Reprise Smoke Release".to_string()),
            duration_ms: 120_000,
        },
    };
    match reprise_core::scrobbling::enqueue(conn, &listen) {
        Ok(queue_id) => {
            runtime.configure(
                "reprise-smoke-token".to_string(),
                Box::new(reprise_core::scrobbling::ListenBrainzClient::with_api_root(
                    &api_root,
                )),
            );
            tracing::info!(queue_id, "smoke: queued synthetic ListenBrainz listen");
        }
        Err(error) => tracing::warn!(%error, "ListenBrainz smoke could not queue listen"),
    }
}
