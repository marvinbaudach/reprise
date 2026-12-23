//! The editor driven through its own widgets, from the empty form to the
//! stored row (NAV-22, NAV-23).

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::AdwDialogExt;
use reprise_core::library::playlists::{self, SmartPlaylist};

use super::present;

pub(in crate::ui) fn descendants<T: IsA<gtk4::Widget>>(root: &impl IsA<gtk4::Widget>) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.as_ref().first_child();
    while let Some(widget) = child {
        if let Ok(hit) = widget.clone().downcast::<T>() {
            found.push(hit);
        }
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

pub(in crate::ui) fn button(root: &impl IsA<gtk4::Widget>, label: &str) -> gtk4::Button {
    descendants::<gtk4::Button>(root)
        .into_iter()
        .find(|button| button.label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no {label} button"))
}

fn host() -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .default_width(900)
        .default_height(700)
        .build();
    window.present();
    window
}

fn row_named(conn: &reprise_core::db::Db, name: &str) -> SmartPlaylist {
    playlists::list_smart(conn)
        .unwrap()
        .into_iter()
        .find(|row| row.name == name)
        .unwrap()
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_22_the_editor_creates_a_smart_playlist_from_the_typed_form() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let saved = Rc::new(RefCell::new(Vec::new()));
    let window = host();
    let dialog = {
        let saved = saved.clone();
        present(&window, conn.clone(), None, move |_, name| {
            saved.borrow_mut().push(name.to_string());
        })
    };
    let create = button(&dialog, "Create");
    assert!(!create.is_sensitive(), "no name and no value yet");

    descendants::<adw::EntryRow>(&dialog)[0].set_text("Rock");
    assert!(!create.is_sensitive(), "the text rule still has no value");
    let value = descendants::<gtk4::Entry>(&dialog)[0].clone();
    value.set_text("rock");
    assert!(create.is_sensitive());

    button(&dialog, "Add rule").emit_clicked();
    assert!(!create.is_sensitive(), "the second rule is still empty");
    // The second rule becomes "Rating is at least 4".
    let fields: Vec<gtk4::DropDown> = descendants::<gtk4::DropDown>(&dialog)
        .into_iter()
        .filter(|dropdown| dropdown.model().is_some_and(|model| model.n_items() == 10))
        .collect();
    assert_eq!(fields.len(), 2);
    fields[1].set_selected(5);
    assert!(create.is_sensitive(), "a rating starts with a value");
    create.emit_clicked();

    assert_eq!(*saved.borrow(), ["Rock"]);
    let row = row_named(&conn, "Rock");
    assert_eq!(
        serde_like(&row.rules_json),
        r#"[{"field":"genre","op":"contains","value":"rock"},{"field":"rating","op":">=","value":4}]"#
    );
    assert_eq!(
        (
            row.sort_field.as_str(),
            row.sort_dir.as_str(),
            row.limit_count
        ),
        ("artist", "asc", None)
    );
    window.close();
}

/// Object keys in the order the assertions spell them.
fn serde_like(rules_json: &str) -> String {
    let rules: Vec<serde_json::Value> = serde_json::from_str(rules_json).unwrap();
    let rules: Vec<String> = rules
        .iter()
        .map(|rule| {
            format!(
                r#"{{"field":{},"op":{},"value":{}}}"#,
                rule["field"], rule["op"], rule["value"]
            )
        })
        .collect();
    format!("[{}]", rules.join(","))
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_23_rules_the_editor_cannot_show_leave_only_the_name_to_edit() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let odd = r#"[{"field":"title","op":">","value":"m"}]"#;
    playlists::create_smart(&conn, "Odd", odd, "track_no", "asc", None).unwrap();
    let window = host();
    let dialog = present(
        &window,
        conn.clone(),
        Some(row_named(&conn, "Odd")),
        |_, _| {},
    );

    assert!(descendants::<gtk4::DropDown>(&dialog).is_empty());
    assert!(descendants::<adw::ComboRow>(&dialog).is_empty());
    descendants::<adw::EntryRow>(&dialog)[0].set_text("Still odd");
    button(&dialog, "Save").emit_clicked();

    let row = row_named(&conn, "Still odd");
    assert_eq!(row.rules_json, odd);
    assert_eq!(row.sort_field, "track_no");
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_23_saving_an_untouched_smart_playlist_keeps_its_definition() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let window = host();
    let original = row_named(&conn, "Top Rated");
    let saved = Rc::new(RefCell::new(Vec::new()));
    let dialog = {
        let saved = saved.clone();
        present(
            &window,
            conn.clone(),
            Some(original.clone()),
            move |id, _| saved.borrow_mut().push(id),
        )
    };

    button(&dialog, "Save").emit_clicked();

    assert_eq!(*saved.borrow(), [original.id], "the save went through");
    let row = row_named(&conn, "Top Rated");
    assert_eq!(
        serde_like(&row.rules_json),
        serde_like(&original.rules_json)
    );
    assert_eq!(
        (row.sort_field, row.sort_dir, row.limit_count),
        (original.sort_field, original.sort_dir, original.limit_count)
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_23_a_stale_save_changes_nothing_and_keeps_the_dialog_open() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let window = host();
    let original = row_named(&conn, "Top Rated");
    let saved = Rc::new(RefCell::new(0));
    let dialog = {
        let saved = saved.clone();
        present(
            &window,
            conn.clone(),
            Some(original.clone()),
            move |_, _| *saved.borrow_mut() += 1,
        )
    };
    let closed = Rc::new(RefCell::new(false));
    {
        let closed = closed.clone();
        dialog.connect_closed(move |_| *closed.borrow_mut() = true);
    }
    assert!(playlists::update_smart(&conn, &original, "Changed elsewhere", None).unwrap());

    descendants::<adw::EntryRow>(&dialog)[0].set_text("Mine now");
    button(&dialog, "Save").emit_clicked();

    assert_eq!(*saved.borrow(), 0);
    assert!(!*closed.borrow());
    assert!(descendants::<gtk4::Label>(&dialog)
        .iter()
        .any(|label| label.has_css_class("error") && label.is_visible()));
    assert_eq!(
        row_named(&conn, "Changed elsewhere").rules_json,
        original.rules_json
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_22_control_w_closes_the_editor() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let window = host();
    let dialog = present(&window, conn.clone(), None, |_, _| {});
    let closed = Rc::new(RefCell::new(false));
    {
        let closed = closed.clone();
        dialog.connect_closed(move |_| *closed.borrow_mut() = true);
    }

    let controllers = dialog.observe_controllers();
    let handled = (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .filter_map(|object| object.downcast::<gtk4::EventControllerKey>().ok())
        .any(|keys| {
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk4::gdk::Key::w,
                    &0u32,
                    &gtk4::gdk::ModifierType::CONTROL_MASK,
                ],
            )
        });
    while gtk4::glib::MainContext::default().iteration(false) {}

    assert!(handled);
    assert!(*closed.borrow());
    window.close();
}
