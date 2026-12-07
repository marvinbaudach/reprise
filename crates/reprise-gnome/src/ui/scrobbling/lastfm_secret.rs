//! One-shot removal of the Last.fm credentials an older Reprise stored in the
//! system keyring. Last.fm scrobbling is gone; the credentials must not linger.

// The keyring error this module forwards is `oo7::Error`, which is 128 bytes
// wide on its own — the size is not ours to shrink, and the alternative is
// boxing an error type these callers match on directly.
#![allow(
    clippy::result_large_err,
    reason = "oo7::Error is 128 bytes and not ours to shrink; clippy 1.99+ flags it, 1.97 does not"
)]

use std::rc::Rc;

use gtk4::glib;
use reprise_core::db::Db;
use reprise_core::library::settings;
use reprise_core::modules::RETIRED_LASTFM_ENABLED_KEY;

const ATTRIBUTES: [(&str, &str); 2] = [("application", crate::APP_ID), ("service", "lastfm")];
const LEGACY_ATTRIBUTES: [(&str, &str); 2] =
    [("application", super::LEGACY_APP_ID), ("service", "lastfm")];

/// What to do about the retired credentials at startup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PurgeStep {
    /// The Last.fm module never ran here, so no credential can exist. The
    /// keyring is not touched: even a search can prompt for an unlock.
    Skip,
    Purge,
}

/// What to do once the purge has run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PurgeFollowUp {
    /// The credentials are gone; the row has served its purpose.
    DeleteRow,
    /// The keyring could not be reached; keep the row and try again next start.
    KeepRowForNextStart,
}

fn purge_step(row_present: bool) -> PurgeStep {
    if row_present {
        PurgeStep::Purge
    } else {
        PurgeStep::Skip
    }
}

fn purge_follow_up(purge_succeeded: bool) -> PurgeFollowUp {
    if purge_succeeded {
        PurgeFollowUp::DeleteRow
    } else {
        PurgeFollowUp::KeepRowForNextStart
    }
}

/// Deletes the `service=lastfm` keyring items under the current and the legacy
/// application id. Deleting what is not there is not an error.
pub(in crate::ui) async fn purge_retired_credentials() -> Result<(), oo7::Error> {
    let keyring = oo7::Keyring::new().await?;
    keyring.delete(&ATTRIBUTES).await?;
    keyring.delete(&LEGACY_ATTRIBUTES).await
}

/// Purges the retired credentials in the background, once, when the retired
/// `module.lastfm.enabled` row shows the module ever ran on this install.
pub(in crate::ui) fn purge_retired_credentials_once(conn: &Rc<Db>) {
    let row_present = match settings::get_setting(conn, RETIRED_LASTFM_ENABLED_KEY) {
        Ok(value) => value.is_some(),
        Err(error) => {
            tracing::warn!(%error, "could not read the retired Last.fm flag");
            return;
        }
    };
    if purge_step(row_present) == PurgeStep::Skip {
        return;
    }
    let conn = conn.clone();
    glib::spawn_future_local(async move {
        let result = purge_retired_credentials().await;
        if let Err(error) = &result {
            tracing::warn!(%error, "could not delete the retired Last.fm credentials; retrying next start");
        }
        if purge_follow_up(result.is_ok()) == PurgeFollowUp::DeleteRow {
            if let Err(error) = settings::delete_setting(&conn, RETIRED_LASTFM_ENABLED_KEY) {
                tracing::warn!(%error, "could not delete the retired Last.fm flag");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keyring_is_only_touched_when_the_retired_row_exists() {
        assert_eq!(purge_step(false), PurgeStep::Skip);
        assert_eq!(purge_step(true), PurgeStep::Purge);
    }

    #[test]
    fn the_row_goes_only_after_a_successful_purge() {
        assert_eq!(purge_follow_up(true), PurgeFollowUp::DeleteRow);
        assert_eq!(purge_follow_up(false), PurgeFollowUp::KeepRowForNextStart);
    }

    #[test]
    fn both_application_ids_are_purged_and_name_no_credential() {
        assert_eq!(
            ATTRIBUTES,
            [("application", crate::APP_ID), ("service", "lastfm")]
        );
        assert_eq!(LEGACY_ATTRIBUTES[0].1, super::super::LEGACY_APP_ID);
        assert_eq!(LEGACY_ATTRIBUTES[1], ("service", "lastfm"));
    }
}
