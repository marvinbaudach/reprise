use std::cell::Cell;
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::db::Db;

use crate::ui::strings;

const RESPONSE_CANCEL: &str = "cancel";
const RESPONSE_ENABLE: &str = "enable";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RemoteToggleAction {
    Disable,
    Enable,
    Confirm,
}

const fn remote_toggle_action(
    requested_active: bool,
    preference: reprise_core::library_doctor::RemoteSuggestionPreference,
) -> RemoteToggleAction {
    if !requested_active {
        RemoteToggleAction::Disable
    } else if preference.consent_required {
        RemoteToggleAction::Confirm
    } else {
        RemoteToggleAction::Enable
    }
}

/// The remote-suggestions switch row with a way to change what it *shows*
/// without that counting as the user's choice.
pub(in crate::ui) struct RemoteSuggestionsRow {
    row: adw::SwitchRow,
    syncing: Rc<Cell<bool>>,
}

impl RemoteSuggestionsRow {
    /// Sets the displayed state only: the change handler never sees it, so no
    /// enable, disable or confirmation follows and nothing is written.
    pub(super) fn set_displayed_active(&self, active: bool) {
        set_active_without_notify(&self.row, &self.syncing, active);
    }
}

impl std::ops::Deref for RemoteSuggestionsRow {
    type Target = adw::SwitchRow;

    fn deref(&self) -> &adw::SwitchRow {
        &self.row
    }
}

pub(in crate::ui) fn remote_suggestions_row_for(
    conn: &Rc<Db>,
    parent: &impl IsA<gtk4::Widget>,
    on_changed: Rc<dyn Fn(bool)>,
) -> RemoteSuggestionsRow {
    let preference = reprise_core::library_doctor::remote_suggestion_preference(conn).unwrap_or(
        reprise_core::library_doctor::RemoteSuggestionPreference {
            enabled: false,
            consent_required: true,
        },
    );
    let row = crate::ui::rows::switch_row()
        .title(strings::text(strings::LIBRARY_DOCTOR_REMOTE))
        .subtitle(strings::text(strings::LIBRARY_DOCTOR_REMOTE_DESCRIPTION))
        .active(preference.enabled)
        .build();
    let syncing = Rc::new(Cell::new(false));
    let conn = conn.clone();
    let parent = parent.upcast_ref::<gtk4::Widget>().downgrade();
    let syncing_notify = syncing.clone();
    row.connect_active_notify(move |row| {
        if syncing_notify.get() {
            return;
        }
        let preference = reprise_core::library_doctor::remote_suggestion_preference(&conn)
            .unwrap_or(reprise_core::library_doctor::RemoteSuggestionPreference {
                enabled: false,
                consent_required: true,
            });
        match remote_toggle_action(row.is_active(), preference) {
            RemoteToggleAction::Disable => {
                let result = reprise_core::library_doctor::disable_remote_suggestions(&conn);
                if let Err(error) = result {
                    tracing::warn!(%error, "could not disable Library Doctor remote suggestions");
                    set_active_without_notify(row, &syncing_notify, true);
                } else {
                    on_changed(false);
                }
            }
            RemoteToggleAction::Enable => {
                let result = reprise_core::library_doctor::accept_remote_suggestions(&conn);
                if let Err(error) = result {
                    tracing::warn!(%error, "could not enable Library Doctor remote suggestions");
                    set_active_without_notify(row, &syncing_notify, false);
                } else {
                    on_changed(true);
                }
            }
            RemoteToggleAction::Confirm => {
                set_active_without_notify(row, &syncing_notify, false);
                let Some(parent) = parent.upgrade() else {
                    return;
                };
                present_remote_confirmation(&conn, &parent, row, &syncing_notify, &on_changed);
            }
        }
    });
    RemoteSuggestionsRow { row, syncing }
}

fn set_active_without_notify(row: &adw::SwitchRow, syncing: &Cell<bool>, active: bool) {
    syncing.set(true);
    row.set_active(active);
    syncing.set(false);
}

fn present_remote_confirmation(
    conn: &Rc<Db>,
    parent: &gtk4::Widget,
    row: &adw::SwitchRow,
    syncing: &Rc<Cell<bool>>,
    on_changed: &Rc<dyn Fn(bool)>,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(strings::text(strings::LIBRARY_DOCTOR_REMOTE_HEADING))
        .body(strings::text(strings::LIBRARY_DOCTOR_REMOTE_BODY))
        .default_response(RESPONSE_CANCEL)
        .close_response(RESPONSE_CANCEL)
        .build();
    dialog.add_response(RESPONSE_CANCEL, &strings::text(strings::CANCEL));
    dialog.add_response(
        RESPONSE_ENABLE,
        &strings::text(strings::LIBRARY_DOCTOR_REMOTE_ENABLE),
    );
    dialog.set_response_appearance(RESPONSE_ENABLE, adw::ResponseAppearance::Suggested);
    let conn = conn.clone();
    let row = row.clone();
    let syncing = syncing.clone();
    let on_changed = on_changed.clone();
    dialog.choose(Some(parent), gio::Cancellable::NONE, move |response| {
        if response != RESPONSE_ENABLE {
            return;
        }
        match reprise_core::library_doctor::accept_remote_suggestions(&conn) {
            Ok(()) => {
                set_active_without_notify(&row, &syncing, true);
                on_changed(true);
            }
            Err(error) => {
                tracing::warn!(%error, "could not record Library Doctor remote consent");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_7c_first_remote_enable_requires_confirmation_and_cancel_stays_off() {
        let consent_required = reprise_core::library_doctor::RemoteSuggestionPreference {
            enabled: false,
            consent_required: true,
        };
        let consented = reprise_core::library_doctor::RemoteSuggestionPreference {
            enabled: false,
            consent_required: false,
        };

        assert_eq!(
            remote_toggle_action(true, consent_required),
            RemoteToggleAction::Confirm
        );
        assert_eq!(
            remote_toggle_action(true, consented),
            RemoteToggleAction::Enable
        );
        assert_eq!(
            remote_toggle_action(false, consented),
            RemoteToggleAction::Disable
        );
    }
}
