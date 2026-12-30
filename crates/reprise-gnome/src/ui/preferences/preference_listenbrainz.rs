//! ListenBrainz-specific preferences, secure activation, and startup bootstrap.
//!
//! Presents an inline `adw::ExpanderRow` with an enable switch and one
//! connection row (see `preference_listenbrainz_row`): the token entry, one
//! status row whose button follows the status, and the hint. The credential
//! goes to the keyring; the worker's token validation is the only validation.

use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::db::Db;

use crate::ui::scrobble_runtime::ScrobbleRuntime;
use crate::ui::{listenbrainz_secret, strings};

use super::preference_listenbrainz_row::{status_text, ButtonKind, StatusRow};
use super::PreferencesContext;

#[cfg(test)]
#[path = "preference_listenbrainz_tests.rs"]
mod focus_tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum ActivationDecision {
    Configure,
    Enable,
    Disable,
}

pub(in crate::ui) fn activation_decision(
    requested: bool,
    token_available: bool,
) -> ActivationDecision {
    match (requested, token_available) {
        (true, false) => ActivationDecision::Configure,
        (true, true) => ActivationDecision::Enable,
        (false, _) => ActivationDecision::Disable,
    }
}

struct ListenBrainzExpanderSurface {
    expander: adw::ExpanderRow,
    row: StatusRow,
}

fn build_listenbrainz_expander(is_enabled: bool) -> ListenBrainzExpanderSurface {
    let description = crate::ui::preferences::preference_plugins::plugin_description(
        &reprise_core::modules::LISTENBRAINZ_MODULE,
    );
    let expander = crate::ui::rows::expander_row()
        .title(strings::text(strings::LISTENBRAINZ))
        .subtitle(&description)
        .show_enable_switch(true)
        .enable_expansion(is_enabled)
        .build();

    let row = StatusRow::new();
    expander.add_row(&row.token);
    expander.add_row(&row.status_row);
    expander.add_row(&row.set_aside_row);
    expander.add_row(&row.hint);
    row.set_enabled(is_enabled);

    // The enable switch greys the body instead of collapsing it, so the user
    // can still see what is there.
    expander.connect_enable_expansion_notify({
        let row = row.downgrade();
        move |expander| {
            let Some(row) = row.upgrade() else {
                return;
            };
            let held_focus = expander
                .root()
                .and_then(|root| root.focus())
                .is_some_and(|focus| focus.is_ancestor(expander));
            row.set_enabled(expander.enables_expansion());
            // `ACC-6`: greying the body must not take the focus out of the row.
            let dropped = expander.root().is_some_and(|root| root.focus().is_none());
            if held_focus && dropped {
                expander.grab_focus();
            }
        }
    });

    ListenBrainzExpanderSurface { expander, row }
}

pub(in crate::ui) fn bootstrap(conn: &Rc<Db>, runtime: &Rc<ScrobbleRuntime>) {
    let enabled =
        reprise_core::modules::is_enabled(conn, &reprise_core::modules::LISTENBRAINZ_MODULE)
            .unwrap_or(false);
    if !enabled {
        return;
    }

    let weak_runtime = Rc::downgrade(runtime);
    let conn = conn.clone();
    glib::spawn_future_local(async move {
        let Some(runtime) = weak_runtime.upgrade() else {
            return;
        };
        match listenbrainz_secret::load().await {
            Ok(Some(token)) if !token.trim().is_empty() => {
                runtime.configure(
                    token,
                    Box::new(crate::ui::scrobbling::smoke::listenbrainz_client()),
                );
            }
            Ok(_) => {
                if let Err(error) = reprise_core::modules::set_enabled(
                    &conn,
                    &reprise_core::modules::LISTENBRAINZ_MODULE,
                    false,
                ) {
                    tracing::warn!(%error, "could not disable tokenless ListenBrainz module");
                }
                runtime.disable();
            }
            Err(error) => {
                tracing::warn!(%error, "could not load ListenBrainz token from keyring");
                runtime.mark_credentials_unavailable(pending_count(&conn), submitted_count(&conn));
            }
        }
    });
}

impl PreferencesContext {
    /// Build the ListenBrainz expander row and wire up all controls.
    /// Returns the `ExpanderRow` to be added to the plugins group.
    pub(in crate::ui) fn build_listenbrainz_row(self: &Rc<Self>) -> adw::ExpanderRow {
        let is_enabled = reprise_core::modules::is_enabled(
            &self.conn,
            &reprise_core::modules::LISTENBRAINZ_MODULE,
        )
        .unwrap_or(false);
        let surface = build_listenbrainz_expander(is_enabled);

        let description = crate::ui::preferences::preference_plugins::plugin_description(
            &reprise_core::modules::LISTENBRAINZ_MODULE,
        );

        // The one writer of what is shown is the runtime: the status row and
        // the expander subtitle both render its status and nothing else. The
        // subscription replays the current status at once.
        self.listenbrainz.subscribe(Rc::new({
            let expander = surface.expander.downgrade();
            let row = surface.row.downgrade();
            let description = description.clone();
            move |status| {
                if let Some(row) = row.upgrade() {
                    row.show_status(&status);
                }
                if let Some(expander) = expander.upgrade() {
                    expander.set_subtitle(
                        &crate::ui::preferences::preference_dependencies::service_subtitle(
                            &description,
                            expander.enables_expansion(),
                            &status_text(&status),
                        ),
                    );
                }
            }
        }));

        // Enable switch toggle
        let weak = Rc::downgrade(self);
        let description_for_toggle = description.clone();
        surface
            .expander
            .connect_enable_expansion_notify(move |expander| {
                if let Some(context) = weak.upgrade() {
                    // Update subtitle immediately
                    expander.set_subtitle(
                        &crate::ui::preferences::preference_dependencies::service_subtitle(
                            &description_for_toggle,
                            expander.enables_expansion(),
                            &status_text(&context.listenbrainz.status()),
                        ),
                    );
                    context.change_listenbrainz_activation(expander, expander.enables_expansion());
                }
            });

        // The one button does what the status row says it does.
        let weak = Rc::downgrade(self);
        let expander = surface.expander.clone();
        let row = surface.row.downgrade();
        surface.row.button.connect_clicked(move |_| {
            let (Some(context), Some(row)) = (weak.upgrade(), row.upgrade()) else {
                return;
            };
            match row.kind() {
                ButtonKind::Connect => {
                    row.note_connect_pressed();
                    context.connect_listenbrainz(&expander, row.token_text());
                }
                ButtonKind::Retry => context.retry_listenbrainz(&expander),
                ButtonKind::Disconnect => context.disconnect_listenbrainz(&expander),
                ButtonKind::Connecting => {}
            }
        });

        // Set-aside listens get one more attempt; the drain's evidence rule
        // sets aside again only what the service still refuses.
        let weak = Rc::downgrade(self);
        surface.row.set_aside_button.connect_clicked(move |_| {
            if let Some(context) = weak.upgrade() {
                context.retry_set_aside_listens();
            }
        });

        surface.expander
    }

    /// Puts the set-aside listens back into the queue and asks the worker to
    /// drain it. The row hides itself when the worker's next status says none
    /// are left set aside.
    fn retry_set_aside_listens(&self) {
        let conn = &self.conn;
        self.listenbrainz.retry_set_aside(|| {
            reprise_core::scrobbling::release_quarantined_for(
                conn,
                reprise_core::scrobbling::ScrobbleProvider::ListenBrainz,
            )
        });
    }

    pub(in crate::ui) fn change_listenbrainz_activation(
        self: &Rc<Self>,
        row: &adw::ExpanderRow,
        requested: bool,
    ) {
        if self.syncing_listenbrainz.get() {
            return;
        }
        if activation_decision(requested, false) == ActivationDecision::Disable {
            self.persist_listenbrainz_enabled(false);
            self.listenbrainz.disable();
            return;
        }
        if self.listenbrainz_activation_pending.replace(true) {
            return;
        }

        let held_focus = begin_activation_pending(row);
        let weak = Rc::downgrade(self);
        let row = row.clone();
        glib::spawn_future_local(async move {
            let result = listenbrainz_secret::load().await;
            let Some(context) = weak.upgrade() else {
                return;
            };
            context.listenbrainz_activation_pending.set(false);
            end_activation_pending(&row, held_focus);
            match result {
                Ok(token) => match (
                    activation_decision(
                        true,
                        token.as_ref().is_some_and(|token| !token.trim().is_empty()),
                    ),
                    token,
                ) {
                    (ActivationDecision::Enable, Some(token)) => {
                        context.enable_listenbrainz(&row, token);
                    }
                    _ => {
                        // No stored token: expand the row so the user sees the
                        // token field, but keep the enable switch on (it will
                        // revert if the user closes without connecting).
                        row.set_expanded(true);
                    }
                },
                Err(error) => {
                    tracing::warn!(%error, "could not access ListenBrainz token in keyring");
                    context.credentials_unavailable();
                    context.restore_listenbrainz_switch(&row);
                    context.show_listenbrainz_error(strings::LISTENBRAINZ_KEYRING_ERROR);
                }
            }
        });
    }

    /// Stores the token and starts the worker; its token validation is the
    /// only one, and its outcome reaches the row through the runtime status.
    fn connect_listenbrainz(self: &Rc<Self>, row: &adw::ExpanderRow, token: String) {
        if token.is_empty() {
            return;
        }
        let weak = Rc::downgrade(self);
        let row = row.clone();
        glib::spawn_future_local(async move {
            let result = listenbrainz_secret::save(&token).await;
            let Some(context) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(()) => context.enable_listenbrainz(&row, token),
                Err(error) => {
                    tracing::warn!(%error, "could not store ListenBrainz token in keyring");
                    context.credentials_unavailable();
                    context.restore_listenbrainz_switch(&row);
                    context.show_listenbrainz_error(strings::LISTENBRAINZ_KEYRING_ERROR);
                }
            }
        });
    }

    /// Runs the worker again with the stored token.
    fn retry_listenbrainz(self: &Rc<Self>, row: &adw::ExpanderRow) {
        let weak = Rc::downgrade(self);
        let row = row.clone();
        glib::spawn_future_local(async move {
            let result = listenbrainz_secret::load().await;
            let Some(context) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(Some(token)) if !token.trim().is_empty() => {
                    context.enable_listenbrainz(&row, token);
                }
                Ok(_) => {
                    // The token is gone from the keyring: nothing to retry.
                    context.persist_listenbrainz_enabled(false);
                    context.listenbrainz.disable();
                    context.set_listenbrainz_switch(&row, false);
                }
                Err(error) => {
                    tracing::warn!(%error, "could not load ListenBrainz token from keyring");
                    context.credentials_unavailable();
                    context.show_listenbrainz_error(strings::LISTENBRAINZ_KEYRING_ERROR);
                }
            }
        });
    }

    /// The keyring could not be read, so no worker can run.
    fn credentials_unavailable(&self) {
        self.listenbrainz
            .mark_credentials_unavailable(pending_count(&self.conn), submitted_count(&self.conn));
    }

    fn enable_listenbrainz(&self, row: &adw::ExpanderRow, token: String) {
        if self.persist_listenbrainz_enabled(true) {
            self.set_listenbrainz_switch(row, true);
            self.listenbrainz.configure(
                token,
                Box::new(crate::ui::scrobbling::smoke::listenbrainz_client()),
            );
        } else {
            self.restore_listenbrainz_switch(row);
        }
    }

    fn disconnect_listenbrainz(self: &Rc<Self>, row: &adw::ExpanderRow) {
        let weak = Rc::downgrade(self);
        let row = row.clone();
        glib::spawn_future_local(async move {
            let Some(context) = weak.upgrade() else {
                return;
            };
            match listenbrainz_secret::delete().await {
                Ok(()) => {
                    let cleared = {
                        let conn = &context.conn;
                        reprise_core::scrobbling::clear_pending(conn)
                    };
                    if let Err(error) = cleared {
                        tracing::warn!(%error, "could not clear ListenBrainz queue on disconnect");
                    }
                    context.persist_listenbrainz_enabled(false);
                    context.listenbrainz.disable();
                    context.set_listenbrainz_switch(&row, false);
                }
                Err(error) => {
                    tracing::warn!(%error, "could not delete ListenBrainz token from keyring");
                    context.restore_listenbrainz_switch(&row);
                    context.show_listenbrainz_error(strings::LISTENBRAINZ_DISCONNECT_ERROR);
                }
            }
        });
    }

    fn persist_listenbrainz_enabled(&self, enabled: bool) -> bool {
        match reprise_core::modules::set_enabled(
            &self.conn,
            &reprise_core::modules::LISTENBRAINZ_MODULE,
            enabled,
        ) {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(%error, "could not save ListenBrainz plugin state");
                false
            }
        }
    }

    fn set_listenbrainz_switch(&self, row: &adw::ExpanderRow, active: bool) {
        self.syncing_listenbrainz.set(true);
        row.set_enable_expansion(active);
        self.syncing_listenbrainz.set(false);
    }

    fn restore_listenbrainz_switch(&self, row: &adw::ExpanderRow) {
        self.set_listenbrainz_switch(row, self.listenbrainz.is_active());
    }

    fn show_listenbrainz_error(&self, body: &str) {
        let dialog = adw::AlertDialog::builder()
            .heading(strings::text(strings::LISTENBRAINZ_ACCOUNT))
            .body(strings::text(body))
            .close_response("close")
            .build();
        dialog.add_response("close", &strings::text(strings::CLOSE));
        dialog.present(Some(&self.preferences_parent()));
    }
}

/// Mark the expander row as pending (sensitive = false, switch forced on) and
/// return the focus that going insensitive drops, if the row holds it.
fn begin_activation_pending(row: &adw::ExpanderRow) -> Option<gtk4::Widget> {
    let held = row
        .root()
        .and_then(|root| root.focus())
        .filter(|focus| focus == row.upcast_ref::<gtk4::Widget>() || focus.is_ancestor(row));
    row.set_enable_expansion(true);
    row.set_sensitive(false);
    held
}

/// End the pending state. `ACC-6`: the row gets its focus back, unless the user
/// has moved the focus elsewhere in the meantime.
fn end_activation_pending(row: &adw::ExpanderRow, held: Option<gtk4::Widget>) {
    row.set_sensitive(true);
    let Some(held) = held else {
        return;
    };
    if held.root().is_some_and(|root| root.focus().is_none()) {
        held.grab_focus();
    }
}

fn pending_count(conn: &Rc<Db>) -> usize {
    reprise_core::scrobbling::pending_count(conn).unwrap_or(0)
}

fn submitted_count(conn: &Rc<Db>) -> usize {
    reprise_core::scrobbling::submitted_count_for(
        conn,
        reprise_core::scrobbling::ScrobbleProvider::ListenBrainz,
    )
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The labels of the buttons a user can see: a hidden row, such as the
    /// set-aside row before any listen is set aside, offers nothing.
    fn collect_button_labels(widget: &gtk4::Widget, labels: &mut Vec<String>) {
        if !widget.is_visible() {
            return;
        }
        if let Some(button) = widget.downcast_ref::<gtk4::Button>() {
            if let Some(label) = button.label().filter(|label| !label.is_empty()) {
                labels.push(label.to_string());
            }
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            collect_button_labels(&current, labels);
            child = current.next_sibling();
        }
    }

    #[test]
    fn enabling_without_a_token_opens_configuration_but_stays_disabled() {
        assert_eq!(
            activation_decision(true, false),
            ActivationDecision::Configure
        );
        assert_eq!(activation_decision(true, true), ActivationDecision::Enable);
        assert_eq!(
            activation_decision(false, true),
            ActivationDecision::Disable
        );
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn set_6c_no_test_connection_action() {
        gtk4::init().unwrap();
        let surface = build_listenbrainz_expander(true);
        let mut labels = Vec::new();
        collect_button_labels(surface.expander.upcast_ref(), &mut labels);

        assert!(!labels.iter().any(|label| label == "Test connection"));
        assert_eq!(labels, vec!["Connect".to_string()]);
        assert!(surface.expander.shows_enable_switch());
        assert!(surface.row.token.is::<adw::PasswordEntryRow>());
    }
}
