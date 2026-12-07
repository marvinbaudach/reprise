pub(in crate::ui) mod lastfm_secret;
pub(in crate::ui) mod listenbrainz_secret;
mod scrobble_flush;
pub(in crate::ui) mod scrobble_runtime;
pub(in crate::ui) mod scrobble_session;
mod scrobble_worker;
pub(in crate::ui) mod smoke;

/// Native installs used this application ID for keyring attributes before the
/// Flathub rename. Remove this fallback a few releases after the transition.
const LEGACY_APP_ID: &str = "org.reprise.Reprise";

#[expect(
    unused_imports,
    reason = "child modules share the parent UI vocabulary through this import"
)]
use super::*;
