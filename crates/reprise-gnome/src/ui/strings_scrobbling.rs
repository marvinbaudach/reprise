//! Scrobbling-provider copy extracted from the central string catalog.

use super::{formatted, plural};

macro_rules! N_ {
    ($message:literal) => {
        $message
    };
}

pub const PLUGIN_LISTENBRAINZ_DESCRIPTION: &str =
    N_!("Scrobble completed listens to ListenBrainz (network; off by default)");
pub const SCROBBLING: &str = N_!("Scrobbling");
pub const SCROBBLING_OPEN_SETTINGS: &str = N_!("Open Scrobbling Settings");
pub const SCROBBLING_CONNECT_SERVICES: &str = N_!("Connect ListenBrainz");
pub const SCROBBLING_LISTENBRAINZ_ENABLED: &str = N_!("ListenBrainz enabled");
pub const LOCAL_FEATURES: &str = N_!("Local Features");
pub const ONLINE_CONTENT: &str = N_!("Online Content");
pub const CONNECTED_SERVICES: &str = N_!("Connected Services");
pub const LISTENBRAINZ: &str = N_!("ListenBrainz");
pub const LISTENBRAINZ_ACCOUNT: &str = N_!("ListenBrainz Account");
pub const LISTENBRAINZ_NOT_CONNECTED: &str = N_!("Not connected");
pub const LISTENBRAINZ_CONNECTING: &str = N_!("Connecting…");
pub const LISTENBRAINZ_TOKEN_REJECTED: &str = N_!("Token rejected");
pub const LISTENBRAINZ_CONNECTION_ERROR: &str = N_!("Connection error");
pub const LISTENBRAINZ_OFFLINE: &str = N_!("Offline");
pub const LISTENBRAINZ_DIALOG_BODY: &str = N_!(
    "Enter a user token from your ListenBrainz profile. The token is stored in the system keyring."
);
pub const LISTENBRAINZ_TOKEN: &str = N_!("User token");
pub const LISTENBRAINZ_CONNECT: &str = N_!("Connect");
/// TIP-2b: reason shown while the ListenBrainz connect button is disabled.
pub const CONNECT_REQUIRES_TOKEN: &str = N_!("Requires your ListenBrainz user token");
pub const LISTENBRAINZ_DISCONNECT: &str = N_!("Disconnect");
pub const LISTENBRAINZ_RETRY: &str = N_!("Retry");
pub const LISTENBRAINZ_RETRY_SET_ASIDE: &str = N_!("Retry Set-Aside Listens");
pub const LISTENBRAINZ_KEYRING_ERROR: &str =
    N_!("Could not access the system keyring. The token was not stored.");
pub const LISTENBRAINZ_DISCONNECT_ERROR: &str =
    N_!("Could not remove the ListenBrainz token from the system keyring.");
pub fn listenbrainz_connected(user_name: &str) -> String {
    formatted(N_!("Connected as {user_name}"), &[("user_name", user_name)])
}

/// The title of the row that offers the set-aside listens another attempt.
pub fn listenbrainz_set_aside(count: usize) -> String {
    let n = count.to_string();
    plural(
        "{n} listen set aside",
        "{n} listens set aside",
        count,
        &[("n", &n)],
    )
}

/// Builds a combined "N submitted · M queued" suffix.
/// Returns `None` when both counts are zero.
pub fn scrobble_counts(submitted: usize, queued: usize) -> Option<String> {
    let submitted_part = if submitted > 0 {
        let n = submitted.to_string();
        Some(plural(
            "{n} submitted",
            "{n} submitted",
            submitted,
            &[("n", &n)],
        ))
    } else {
        None
    };
    let queued_part = if queued > 0 {
        let n = queued.to_string();
        Some(plural("{n} queued", "{n} queued", queued, &[("n", &n)]))
    } else {
        None
    };
    match (submitted_part, queued_part) {
        (Some(s), Some(q)) => Some(format!("{s} · {q}")),
        (Some(s), None) => Some(s),
        (None, Some(q)) => Some(q),
        (None, None) => None,
    }
}
