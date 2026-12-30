use super::*;

use crate::ui::scrobble_runtime::ConnectionStatus;

fn settle() {
    while gtk4::glib::MainContext::default().iteration(false) {}
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_6_listenbrainz_row_gets_its_focus_back_after_the_check() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    libadwaita::init().unwrap();
    let row = build_listenbrainz_expander(false).expander;
    let other = gtk4::Button::with_label("Other");
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content.append(&row);
    content.append(&other);
    let window = gtk4::Window::builder().child(&content).build();
    window.present();
    settle();

    assert!(row.grab_focus());
    let held = gtk4::prelude::GtkWindowExt::focus(&window).expect("a widget inside the row");
    assert!(held.is_ancestor(&row));

    let pending = begin_activation_pending(&row);
    settle();
    // A second activation stays impossible while the check is pending.
    assert!(!row.is_sensitive());
    end_activation_pending(&row, pending);
    settle();
    assert_eq!(
        gtk4::prelude::GtkWindowExt::focus(&window),
        Some(held.clone())
    );

    // A failed check switches the row back off; the focus stays on it.
    let pending = begin_activation_pending(&row);
    settle();
    end_activation_pending(&row, pending);
    row.set_enable_expansion(false);
    settle();
    assert_eq!(gtk4::prelude::GtkWindowExt::focus(&window), Some(held));

    // Focus the user moved elsewhere in the meantime is not pulled back.
    let pending = begin_activation_pending(&row);
    settle();
    assert!(other.grab_focus());
    end_activation_pending(&row, pending);
    settle();
    assert_eq!(
        gtk4::prelude::GtkWindowExt::focus(&window),
        Some(other.clone().upcast())
    );

    // A row that did not hold the focus does not take it.
    gtk4::prelude::GtkWindowExt::set_focus(&window, gtk4::Widget::NONE);
    let pending = begin_activation_pending(&row);
    end_activation_pending(&row, pending);
    settle();
    assert_eq!(gtk4::prelude::GtkWindowExt::focus(&window), None);
    window.close();
}

fn connected() -> ConnectionStatus {
    ConnectionStatus::Connected {
        user_name: "listener".to_string(),
        pending: 0,
        submitted: 0,
        set_aside: 0,
    }
}

fn offline() -> ConnectionStatus {
    ConnectionStatus::Offline {
        pending: 0,
        submitted: 0,
        set_aside: 0,
    }
}

/// The open, enabled expander next to another button.
fn presented_row() -> (adw::ExpanderRow, StatusRow, gtk4::Window, gtk4::Button) {
    gtk4::init().unwrap();
    libadwaita::init().unwrap();
    let surface = build_listenbrainz_expander(true);
    surface.expander.set_expanded(true);
    let other = gtk4::Button::with_label("Other");
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content.append(&surface.expander);
    content.append(&other);
    let window = gtk4::Window::builder().child(&content).build();
    window.present();
    settle();
    (surface.expander, surface.row, window, other)
}

fn focused(window: &gtk4::Window) -> Option<gtk4::Widget> {
    gtk4::prelude::GtkWindowExt::focus(window)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_6_listenbrainz_button_gets_its_focus_back_when_the_status_answers() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let (_expander, row, window, other) = presented_row();
    let button: gtk4::Widget = row.button.clone().upcast();

    // Connect with a token, and Retry after an outage: both answer later.
    for (before, answer) in [
        (ConnectionStatus::Disabled, connected()),
        (offline(), connected()),
    ] {
        row.show_status(&before);
        row.token.set_text("token");
        assert!(row.button.grab_focus());
        row.show_status(&ConnectionStatus::Connecting);
        settle();
        row.show_status(&answer);
        settle();
        assert_eq!(focused(&window), Some(button.clone()));
    }

    // Focus the user moved elsewhere in the meantime is not pulled back.
    row.show_status(&offline());
    assert!(row.button.grab_focus());
    row.show_status(&ConnectionStatus::Connecting);
    assert!(other.grab_focus());
    row.show_status(&connected());
    settle();
    assert_eq!(focused(&window), Some(other.clone().upcast()));

    // A button that did not hold the focus does not take it.
    row.show_status(&offline());
    gtk4::prelude::GtkWindowExt::set_focus(&window, gtk4::Widget::NONE);
    row.show_status(&ConnectionStatus::Connecting);
    row.show_status(&connected());
    settle();
    assert_eq!(focused(&window), None);
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_6_listenbrainz_disconnect_keeps_the_focus_in_the_expander() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let (expander, row, window, _other) = presented_row();

    row.show_status(&connected());
    assert!(row.button.grab_focus());
    // The order of `disconnect_listenbrainz`: the worker stops, then the
    // switch goes off and greys the whole body.
    row.show_status(&ConnectionStatus::Disabled);
    expander.set_enable_expansion(false);
    settle();

    let focus = focused(&window).expect("the focus is kept");
    assert!(focus == *expander.upcast_ref::<gtk4::Widget>() || focus.is_ancestor(&expander));
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_6_listenbrainz_rejected_token_leaves_the_focus_on_the_status_row() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let (_expander, row, window, _other) = presented_row();

    row.show_status(&ConnectionStatus::Disabled);
    row.token.set_text("wrong");
    assert!(row.button.grab_focus());
    row.note_connect_pressed();
    row.show_status(&ConnectionStatus::Connecting);
    row.show_status(&ConnectionStatus::Unauthorized);
    settle();

    // The rejected token is wiped, so the button stays insensitive.
    assert!(!row.button.is_sensitive());
    assert_eq!(focused(&window), Some(row.status_row.clone().upcast()));
    window.close();
}
