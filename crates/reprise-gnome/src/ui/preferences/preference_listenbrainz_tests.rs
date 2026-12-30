use super::*;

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
