//! The ListenBrainz status row (SET-6c): one status, one button that
//! follows it. [`connection_row`] is the pure model; [`StatusRow`] holds
//! the widgets and renders a model into them. Nothing here talks to the
//! network or the keyring.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::ui::scrobble_runtime::ConnectionStatus;
use crate::ui::strings;

/// What the single suffix button does right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum ButtonKind {
    Connect,
    Connecting,
    Disconnect,
    Retry,
}

/// Everything the row shows for one runtime status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) struct RowModel {
    /// The status text; the expander subtitle carries the same text.
    pub text: String,
    /// Why the button is insensitive, while it is (TIP-2b).
    pub reason: Option<String>,
    pub token_visible: bool,
    pub token_sensitive: bool,
    /// The rejected token is wiped so a new one can be typed.
    pub clears_token: bool,
    pub button: ButtonKind,
    pub button_sensitive: bool,
    pub button_suggested: bool,
    /// The title of the row that offers the set-aside listens another
    /// attempt; `None` hides that row (SET-6d).
    pub set_aside: Option<String>,
}

pub(in crate::ui) fn status_text(status: &ConnectionStatus) -> String {
    let (base, submitted, pending) = match status {
        ConnectionStatus::Disabled => return strings::text(strings::LISTENBRAINZ_NOT_CONNECTED),
        ConnectionStatus::Connecting => return strings::text(strings::LISTENBRAINZ_CONNECTING),
        ConnectionStatus::Connected {
            user_name,
            pending,
            submitted,
            ..
        } => (
            strings::listenbrainz_connected(user_name),
            *submitted,
            *pending,
        ),
        ConnectionStatus::Offline {
            pending, submitted, ..
        } => (
            strings::text(strings::LISTENBRAINZ_OFFLINE),
            *submitted,
            *pending,
        ),
        ConnectionStatus::Unauthorized => {
            return strings::text(strings::LISTENBRAINZ_TOKEN_REJECTED)
        }
        ConnectionStatus::Error {
            pending, submitted, ..
        } => (
            strings::text(strings::LISTENBRAINZ_CONNECTION_ERROR),
            *submitted,
            *pending,
        ),
    };
    match strings::scrobble_counts(submitted, pending) {
        Some(counts) => format!("{base} · {counts}"),
        None => base,
    }
}

/// The row for `status`. `entry_has_text` says whether the token entry holds
/// anything: Connect is offered, and suggested, only then.
pub(in crate::ui) fn connection_row(status: &ConnectionStatus, entry_has_text: bool) -> RowModel {
    let quiet = RowModel {
        text: status_text(status),
        reason: None,
        token_visible: false,
        token_sensitive: false,
        clears_token: false,
        button: ButtonKind::Connect,
        button_sensitive: true,
        button_suggested: false,
        set_aside: Some(status.counts().2)
            .filter(|count| *count > 0)
            .map(strings::listenbrainz_set_aside),
    };
    match status {
        ConnectionStatus::Disabled => RowModel {
            reason: (!entry_has_text).then(|| strings::text(strings::CONNECT_REQUIRES_TOKEN)),
            token_visible: true,
            token_sensitive: true,
            button_sensitive: entry_has_text,
            button_suggested: entry_has_text,
            ..quiet
        },
        ConnectionStatus::Connecting => RowModel {
            token_visible: true,
            button: ButtonKind::Connecting,
            button_sensitive: false,
            ..quiet
        },
        ConnectionStatus::Connected { .. } => RowModel {
            button: ButtonKind::Disconnect,
            ..quiet
        },
        ConnectionStatus::Offline { .. } | ConnectionStatus::Error { .. } => RowModel {
            button: ButtonKind::Retry,
            ..quiet
        },
        ConnectionStatus::Unauthorized => RowModel {
            token_visible: true,
            token_sensitive: true,
            clears_token: true,
            button_sensitive: entry_has_text,
            button_suggested: entry_has_text,
            ..quiet
        },
    }
}

fn button_label(kind: ButtonKind) -> String {
    strings::text(match kind {
        ButtonKind::Connect => strings::LISTENBRAINZ_CONNECT,
        ButtonKind::Connecting => strings::LISTENBRAINZ_CONNECTING,
        ButtonKind::Disconnect => strings::LISTENBRAINZ_DISCONNECT,
        ButtonKind::Retry => strings::LISTENBRAINZ_RETRY,
    })
}

struct RowState {
    status: RefCell<ConnectionStatus>,
    enabled: Cell<bool>,
    kind: Cell<ButtonKind>,
    /// Connect was pressed and the worker has not answered yet.
    connect_pressed: Cell<bool>,
    /// The set-aside count of the last status that reported one. "Connecting…"
    /// reports none, and the row must not blink away while a worker revalidates.
    set_aside: Cell<usize>,
    /// The button held the focus when going insensitive took it.
    focus_owed: Cell<bool>,
}

/// The token entry, the status row with its one button, and the hint.
#[derive(Clone)]
pub(in crate::ui) struct StatusRow {
    pub token: adw::PasswordEntryRow,
    pub status_row: adw::ActionRow,
    pub button: gtk4::Button,
    pub set_aside_row: adw::ActionRow,
    pub set_aside_button: gtk4::Button,
    pub hint: adw::ActionRow,
    state: Rc<RowState>,
}

/// What a signal handler holds: a handler on a widget the row owns must not
/// keep that widget alive.
pub(in crate::ui) struct WeakStatusRow {
    token: glib::WeakRef<adw::PasswordEntryRow>,
    status_row: glib::WeakRef<adw::ActionRow>,
    button: glib::WeakRef<gtk4::Button>,
    set_aside_row: glib::WeakRef<adw::ActionRow>,
    set_aside_button: glib::WeakRef<gtk4::Button>,
    hint: glib::WeakRef<adw::ActionRow>,
    state: Rc<RowState>,
}

impl WeakStatusRow {
    pub(in crate::ui) fn upgrade(&self) -> Option<StatusRow> {
        Some(StatusRow {
            token: self.token.upgrade()?,
            status_row: self.status_row.upgrade()?,
            button: self.button.upgrade()?,
            set_aside_row: self.set_aside_row.upgrade()?,
            set_aside_button: self.set_aside_button.upgrade()?,
            hint: self.hint.upgrade()?,
            state: self.state.clone(),
        })
    }
}

impl StatusRow {
    pub(in crate::ui) fn new() -> Self {
        let token = crate::ui::rows::password_entry_row()
            .title(strings::text(strings::LISTENBRAINZ_TOKEN))
            .build();
        let button = gtk4::Button::builder().valign(gtk4::Align::Center).build();
        let status_row = crate::ui::rows::action_row()
            .activatable_widget(&button)
            .build();
        status_row.add_suffix(&button);
        let set_aside_button = gtk4::Button::builder()
            .valign(gtk4::Align::Center)
            .label(strings::text(strings::LISTENBRAINZ_RETRY_SET_ASIDE))
            .build();
        let set_aside_row = crate::ui::rows::action_row()
            .activatable_widget(&set_aside_button)
            .build();
        set_aside_row.set_visible(false);
        set_aside_row.add_suffix(&set_aside_button);
        let hint = crate::ui::rows::action_row()
            .subtitle(strings::text(strings::LISTENBRAINZ_DIALOG_BODY))
            .build();
        hint.add_css_class("property");

        let row = Self {
            token,
            status_row,
            button,
            set_aside_row,
            set_aside_button,
            hint,
            state: Rc::new(RowState {
                status: RefCell::new(ConnectionStatus::Disabled),
                enabled: Cell::new(false),
                kind: Cell::new(ButtonKind::Connect),
                connect_pressed: Cell::new(false),
                set_aside: Cell::new(0),
                focus_owed: Cell::new(false),
            }),
        };
        let weak = row.downgrade();
        row.token.connect_changed(move |_| {
            if let Some(row) = weak.upgrade() {
                row.refresh();
            }
        });
        row.refresh();
        row
    }

    pub(in crate::ui) fn downgrade(&self) -> WeakStatusRow {
        WeakStatusRow {
            token: self.token.downgrade(),
            status_row: self.status_row.downgrade(),
            button: self.button.downgrade(),
            set_aside_row: self.set_aside_row.downgrade(),
            set_aside_button: self.set_aside_button.downgrade(),
            hint: self.hint.downgrade(),
            state: self.state.clone(),
        }
    }

    /// What the button would do if pressed now.
    pub(in crate::ui) fn kind(&self) -> ButtonKind {
        self.state.kind.get()
    }

    pub(in crate::ui) fn token_text(&self) -> String {
        self.token.text().trim().to_string()
    }

    /// Connect was pressed: the answer to it may wipe the entry.
    pub(in crate::ui) fn note_connect_pressed(&self) {
        self.state.connect_pressed.set(true);
    }

    /// Shows what the runtime reports. The token the worker rejected after a
    /// Connect press is wiped, so a new one can be typed; a background
    /// re-validation never erases what the user is typing.
    pub(in crate::ui) fn show_status(&self, status: &ConnectionStatus) {
        let answered = *status != ConnectionStatus::Connecting;
        let pressed = answered && self.state.connect_pressed.replace(false);
        if pressed && connection_row(status, false).clears_token {
            self.token.set_text("");
        }
        *self.state.status.borrow_mut() = status.clone();
        if *status != ConnectionStatus::Connecting {
            self.state.set_aside.set(status.counts().2);
        }
        // A hidden entry cannot be typed into, so clearing it loses no input;
        // left filled, the token would reappear in a later status that shows
        // the entry again.
        if !connection_row(status, false).token_visible && !self.token.text().is_empty() {
            self.token.set_text("");
        }
        self.refresh();
    }

    /// The expander's enable switch: off greys the whole body.
    pub(in crate::ui) fn set_enabled(&self, enabled: bool) {
        self.state.enabled.set(enabled);
        self.refresh();
    }

    fn refresh(&self) {
        let status = self.state.status.borrow().clone();
        let enabled = self.state.enabled.get();
        let mut model = connection_row(&status, !self.token_text().is_empty());
        if status == ConnectionStatus::Connecting {
            model.set_aside = Some(self.state.set_aside.get())
                .filter(|count| *count > 0)
                .map(strings::listenbrainz_set_aside);
        }

        let button_focused = self
            .button
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| focus == *self.button.upcast_ref::<gtk4::Widget>());

        self.token.set_visible(model.token_visible);
        self.token.set_sensitive(enabled && model.token_sensitive);
        self.hint.set_sensitive(enabled);
        self.status_row.set_sensitive(enabled);
        self.set_aside_row.set_visible(model.set_aside.is_some());
        self.set_aside_row.set_sensitive(enabled);
        self.set_aside_row
            .set_title(model.set_aside.as_deref().unwrap_or_default());
        self.status_row.set_title(&model.text);
        self.status_row
            .set_subtitle(model.reason.as_deref().unwrap_or_default());
        self.state.kind.set(model.button);
        self.button.set_label(&button_label(model.button));
        self.button.set_sensitive(enabled && model.button_sensitive);
        if model.button_suggested {
            self.button.add_css_class("suggested-action");
        } else {
            self.button.remove_css_class("suggested-action");
        }
        if model.button == ButtonKind::Disconnect {
            self.button.add_css_class("destructive-action");
        } else {
            self.button.remove_css_class("destructive-action");
        }

        if button_focused && !self.button.is_sensitive() {
            self.state.focus_owed.set(true);
        }
        if status != ConnectionStatus::Connecting && self.state.focus_owed.replace(false) {
            self.restore_button_focus();
        }
    }

    /// `ACC-6`: the answer gives the button its focus back, unless the user has
    /// moved it meanwhile. A button that stays insensitive hands it to its row.
    fn restore_button_focus(&self) {
        let unfocused = self
            .button
            .root()
            .is_some_and(|root| root.focus().is_none());
        if unfocused && !self.button.grab_focus() {
            self.status_row.grab_focus();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_states() -> Vec<ConnectionStatus> {
        vec![
            ConnectionStatus::Disabled,
            ConnectionStatus::Connecting,
            ConnectionStatus::Connected {
                user_name: "listener".to_string(),
                pending: 2,
                submitted: 5,
                set_aside: 2,
            },
            ConnectionStatus::Offline {
                pending: 3,
                submitted: 0,
                set_aside: 0,
            },
            ConnectionStatus::Error {
                pending: 1,
                submitted: 5,
                set_aside: 1,
            },
            ConnectionStatus::Unauthorized,
        ]
    }

    #[test]
    fn disabled_without_a_token_names_what_connect_needs() {
        let row = connection_row(&ConnectionStatus::Disabled, false);
        assert_eq!(row.text, "Not connected");
        assert_eq!(
            row.reason.as_deref(),
            Some("Requires your ListenBrainz user token")
        );
        assert!(row.token_visible && row.token_sensitive);
        assert_eq!(row.button, ButtonKind::Connect);
        assert!(!row.button_sensitive && !row.button_suggested);
    }

    #[test]
    fn disabled_with_a_token_offers_a_suggested_connect() {
        let row = connection_row(&ConnectionStatus::Disabled, true);
        assert_eq!(row.text, "Not connected");
        assert_eq!(row.reason, None);
        assert!(row.token_visible && row.token_sensitive);
        assert_eq!(row.button, ButtonKind::Connect);
        assert!(row.button_sensitive && row.button_suggested);
    }

    #[test]
    fn connecting_locks_the_entry_and_the_button() {
        let row = connection_row(&ConnectionStatus::Connecting, true);
        assert_eq!(row.text, "Connecting…");
        assert!(row.token_visible && !row.token_sensitive);
        assert_eq!(row.button, ButtonKind::Connecting);
        assert!(!row.button_sensitive && !row.button_suggested);
    }

    #[test]
    fn connected_hides_the_entry_and_offers_disconnect_with_counts() {
        let row = connection_row(
            &ConnectionStatus::Connected {
                user_name: "listener".to_string(),
                pending: 3,
                submitted: 42,
                set_aside: 0,
            },
            false,
        );
        assert_eq!(row.text, "Connected as listener · 42 submitted · 3 queued");
        assert!(!row.token_visible);
        assert_eq!(row.button, ButtonKind::Disconnect);
        assert!(row.button_sensitive && !row.button_suggested);
    }

    #[test]
    fn offline_and_error_offer_retry_with_counts() {
        let offline = connection_row(
            &ConnectionStatus::Offline {
                pending: 3,
                submitted: 0,
                set_aside: 0,
            },
            false,
        );
        assert_eq!(offline.text, "Offline · 3 queued");
        let error = connection_row(
            &ConnectionStatus::Error {
                pending: 1,
                submitted: 5,
                set_aside: 0,
            },
            false,
        );
        assert_eq!(error.text, "Connection error · 5 submitted · 1 queued");
        for row in [offline, error] {
            assert!(!row.token_visible);
            assert_eq!(row.button, ButtonKind::Retry);
            assert!(row.button_sensitive && !row.button_suggested);
        }
    }

    #[test]
    fn a_rejected_token_asks_for_a_new_one() {
        let empty = connection_row(&ConnectionStatus::Unauthorized, false);
        assert_eq!(empty.text, "Token rejected");
        assert!(empty.token_visible && empty.token_sensitive && empty.clears_token);
        assert_eq!(empty.button, ButtonKind::Connect);
        assert!(!empty.button_sensitive);
        let typed = connection_row(&ConnectionStatus::Unauthorized, true);
        assert!(typed.button_sensitive && typed.button_suggested);
    }

    #[test]
    fn only_a_rejected_token_clears_the_entry() {
        for status in all_states() {
            assert_eq!(
                connection_row(&status, true).clears_token,
                status == ConnectionStatus::Unauthorized,
                "{status:?}"
            );
        }
    }

    #[test]
    fn no_connected_state_suggests_connect() {
        for status in all_states() {
            for entry_has_text in [false, true] {
                let row = connection_row(&status, entry_has_text);
                if matches!(
                    status,
                    ConnectionStatus::Connected { .. }
                        | ConnectionStatus::Offline { .. }
                        | ConnectionStatus::Error { .. }
                ) {
                    assert_ne!(row.button, ButtonKind::Connect, "{status:?}");
                    assert!(!row.button_suggested, "{status:?}");
                }
            }
        }
    }

    #[test]
    fn status_copy_distinguishes_connection_and_pending_states() {
        assert_eq!(status_text(&ConnectionStatus::Disabled), "Not connected");
        assert_eq!(
            status_text(&ConnectionStatus::Connected {
                user_name: "listener".to_string(),
                pending: 0,
                submitted: 0,
                set_aside: 0,
            }),
            "Connected as listener"
        );
        assert_eq!(
            status_text(&ConnectionStatus::Unauthorized),
            "Token rejected"
        );
    }

    #[test]
    fn set_aside_listens_are_named_only_while_a_worker_can_retry_them() {
        let with = |status: ConnectionStatus| connection_row(&status, false).set_aside;
        assert_eq!(
            with(ConnectionStatus::Connected {
                user_name: "listener".to_string(),
                pending: 0,
                submitted: 0,
                set_aside: 1,
            })
            .as_deref(),
            Some("1 listen set aside")
        );
        assert_eq!(
            with(ConnectionStatus::Offline {
                pending: 0,
                submitted: 0,
                set_aside: 3,
            })
            .as_deref(),
            Some("3 listens set aside")
        );
        for status in all_states() {
            let (_, _, set_aside) = status.counts();
            assert_eq!(
                connection_row(&status, false).set_aside.is_some(),
                set_aside > 0,
                "{status:?}"
            );
        }
        assert_eq!(with(ConnectionStatus::Unauthorized), None);
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn set_6c_status_row_follows_the_connection_state() {
        gtk4::init().unwrap();
        let row = StatusRow::new();
        row.set_enabled(true);

        for status in all_states() {
            row.show_status(&status);
            let model = connection_row(&status, false);
            assert_eq!(row.status_row.title(), model.text, "{status:?}");
            assert_eq!(
                row.button.label().as_deref(),
                Some(button_label(model.button).as_str()),
                "{status:?}"
            );
            assert_eq!(row.kind(), model.button, "{status:?}");
            assert_eq!(row.token.get_visible(), model.token_visible, "{status:?}");
            assert_eq!(
                row.button.is_sensitive(),
                model.button_sensitive,
                "{status:?}"
            );
            assert_eq!(
                row.button.has_css_class("suggested-action"),
                model.button_suggested,
                "{status:?}"
            );
        }

        // Typing a token makes Connect the suggested action.
        row.show_status(&ConnectionStatus::Disabled);
        assert!(!row.button.is_sensitive());
        row.token.set_text("token");
        assert!(row.button.is_sensitive());
        assert!(row.button.has_css_class("suggested-action"));

        // The token rejected after a Connect press is wiped, so a new one can
        // be typed.
        row.note_connect_pressed();
        row.show_status(&ConnectionStatus::Connecting);
        assert_eq!(row.token.text(), "token");
        row.show_status(&ConnectionStatus::Unauthorized);
        assert_eq!(row.token.text(), "");
        assert_eq!(row.status_row.title(), "Token rejected");

        // A background re-validation does not erase what is being typed.
        row.token.set_text("typing");
        row.show_status(&ConnectionStatus::Connecting);
        row.show_status(&ConnectionStatus::Unauthorized);
        assert_eq!(row.token.text(), "typing");

        // A token the entry no longer shows is gone: it must not come back
        // when a later status shows the entry again.
        row.token.set_text("accepted");
        row.show_status(&ConnectionStatus::Connected {
            user_name: "listener".to_string(),
            pending: 0,
            submitted: 0,
            set_aside: 0,
        });
        row.show_status(&ConnectionStatus::Unauthorized);
        assert_eq!(row.token.text(), "");
        row.token.set_text("accepted");
        row.show_status(&ConnectionStatus::Connected {
            user_name: "listener".to_string(),
            pending: 0,
            submitted: 0,
            set_aside: 0,
        });
        row.show_status(&ConnectionStatus::Disabled);
        assert_eq!(row.token.text(), "");

        // Disabling the module greys the whole body.
        row.set_enabled(false);
        assert!(!row.button.is_sensitive());
        assert!(!row.status_row.is_sensitive());
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn set_6d_set_aside_listens_show_their_count_and_one_retry() {
        gtk4::init().unwrap();
        let row = StatusRow::new();
        row.set_enabled(true);
        let connected = |set_aside| ConnectionStatus::Connected {
            user_name: "listener".to_string(),
            pending: 0,
            submitted: 4,
            set_aside,
        };

        // Nothing is set aside: no row, so the page is unchanged.
        row.show_status(&connected(0));
        assert!(!row.set_aside_row.get_visible());

        // The worker reports set-aside listens: the row names how many and
        // offers the one action.
        row.show_status(&connected(3));
        assert!(row.set_aside_row.get_visible());
        assert_eq!(row.set_aside_row.title(), "3 listens set aside");
        assert_eq!(
            row.set_aside_button.label().as_deref(),
            Some("Retry Set-Aside Listens")
        );
        assert!(row.set_aside_button.is_sensitive());
        row.show_status(&connected(1));
        assert_eq!(row.set_aside_row.title(), "1 listen set aside");

        // Revalidating after an outage does not make the row blink away.
        row.show_status(&connected(3));
        row.show_status(&ConnectionStatus::Connecting);
        assert!(row.set_aside_row.get_visible());
        assert_eq!(row.set_aside_row.title(), "3 listens set aside");
        row.show_status(&ConnectionStatus::Disabled);
        assert!(!row.set_aside_row.get_visible());
        row.show_status(&ConnectionStatus::Connecting);
        assert!(!row.set_aside_row.get_visible());

        // Offline and Error keep a worker that a retry wakes; the other
        // states have none, so they offer nothing.
        for status in all_states() {
            row.show_status(&status);
            assert_eq!(
                row.set_aside_row.get_visible(),
                status.counts().2 > 0,
                "{status:?}"
            );
        }

        // The retry released them and the worker's next status counts none.
        row.show_status(&connected(0));
        assert!(!row.set_aside_row.get_visible());

        // Disabling the module greys the row with the rest of the body.
        row.show_status(&connected(2));
        row.set_enabled(false);
        assert!(!row.set_aside_row.is_sensitive());
        assert!(!row.set_aside_button.is_sensitive());
    }
}
