//! The SMART section from the rows a user sees (NAV-22, NAV-24).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::library::playlists;
use reprise_core::view_source::ViewSource;

use crate::ui::playlists::smart_playlist_dialog::display_tests::{button, descendants};
use crate::ui::sidebar::sidebar_row_wiring::wire_row_selected;
use crate::ui::sidebar::surface::test_shared;
use crate::ui::sidebar::{find_row, rebuild, Shared};

struct Fixture {
    shared: Rc<Shared>,
    window: adw::ApplicationWindow,
    routed: Rc<RefCell<Vec<(ViewSource, String)>>>,
    id: i64,
}

fn fixture() -> Fixture {
    let shared = test_shared();
    let id = playlists::create_smart(&shared.conn, "Mine", "[]", "title", "asc", None).unwrap();
    let window = adw::ApplicationWindow::builder()
        .default_width(900)
        .default_height(900)
        .content(&shared.listbox)
        .build();
    shared.window.set(Some(&window));
    wire_row_selected(&shared);
    let routed: Rc<RefCell<Vec<(ViewSource, String)>>> = Rc::default();
    {
        let routed = routed.clone();
        *shared.on_select.borrow_mut() = Some(Rc::new(move |source, title| {
            routed.borrow_mut().push((source, title));
        }));
    }
    rebuild(&shared, None, "test build");
    window.present();
    Fixture {
        shared,
        window,
        routed,
        id,
    }
}

/// Counts the announcements device selections are pruned from.
fn count_playlist_changes(shared: &Rc<Shared>) -> Rc<Cell<u32>> {
    let count = Rc::new(Cell::new(0));
    let counter = count.clone();
    *shared.on_playlists_changed.borrow_mut() =
        Some(Rc::new(move || counter.set(counter.get() + 1)));
    count
}

fn open_menu_by_keyboard(row: &gtk4::ListBoxRow) -> bool {
    let controllers = row.observe_controllers();
    (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .filter_map(|object| object.downcast::<gtk4::EventControllerKey>().ok())
        .any(|keys| {
            keys.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk4::gdk::Key::F10,
                    &0u32,
                    &gtk4::gdk::ModifierType::SHIFT_MASK,
                ],
            )
        })
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_22_a_smart_row_offers_edit_and_delete_and_the_built_in_scope_does_not() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let fixture = fixture();
    let shared = &fixture.shared;

    let recent = find_row(shared, &ViewSource::RecentlyAdded).unwrap();
    assert!(!open_menu_by_keyboard(&recent));
    let mine = find_row(shared, &ViewSource::Smart(fixture.id)).unwrap();
    assert!(open_menu_by_keyboard(&mine));
    let popover = descendants::<gtk4::PopoverMenu>(&mine)
        .pop()
        .expect("the row's menu");
    let model = popover.menu_model().unwrap();
    let labels: Vec<String> = (0..model.n_items())
        .filter_map(|index| {
            model
                .item_attribute_value(index, "label", None)
                .and_then(|label| label.get::<String>())
        })
        .collect();
    assert_eq!(labels, ["Edit smart playlist…", "Delete smart playlist…"]);
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_24_deleting_the_open_smart_playlist_asks_and_falls_back_to_music() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let fixture = fixture();
    let shared = &fixture.shared;
    let row = find_row(shared, &ViewSource::Smart(fixture.id)).unwrap();
    shared.listbox.select_row(Some(&row));
    assert_eq!(
        *shared.current_source.borrow(),
        ViewSource::Smart(fixture.id)
    );

    let announced = count_playlist_changes(shared);

    let dialog = super::confirm_delete(shared, fixture.id, "Mine").unwrap();
    assert!(
        find_row(shared, &ViewSource::Smart(fixture.id)).is_some(),
        "nothing is deleted before the answer"
    );
    dialog.emit_by_name_with_details::<()>(
        "response",
        gtk4::glib::Quark::from_str("delete"),
        &[&"delete"],
    );

    assert!(find_row(shared, &ViewSource::Smart(fixture.id)).is_none());
    assert_eq!(*shared.current_source.borrow(), ViewSource::Library);
    assert_eq!(announced.get(), 1);
    assert_eq!(
        fixture
            .routed
            .borrow()
            .last()
            .map(|(source, _)| source.clone()),
        Some(ViewSource::Library)
    );
    dialog.force_close();
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_24_saving_the_open_smart_playlist_announces_its_new_name() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let fixture = fixture();
    let shared = &fixture.shared;
    let row = find_row(shared, &ViewSource::Smart(fixture.id)).unwrap();
    shared.listbox.select_row(Some(&row));
    let edited = Rc::new(RefCell::new(Vec::new()));
    {
        let edited = edited.clone();
        *shared.on_smart_playlist_edited.borrow_mut() =
            Some(Rc::new(move |id| edited.borrow_mut().push(id)));
    }
    fixture.routed.borrow_mut().clear();
    let announced = count_playlist_changes(shared);

    let dialog = super::begin_edit(shared, fixture.id).unwrap();
    descendants::<adw::EntryRow>(&dialog)[0].set_text("Renamed");
    button(&dialog, "Save").emit_clicked();

    assert_eq!(*edited.borrow(), [fixture.id]);
    assert_eq!(announced.get(), 1);
    assert_eq!(
        *fixture.routed.borrow(),
        [(ViewSource::Smart(fixture.id), "Renamed".to_string())]
    );
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_24_an_edited_order_reaches_the_list_showing_it() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let id = playlists::create_smart(&conn, "Mine", "[]", "title", "asc", None).unwrap();
    let track_list = crate::ui::track_list::TrackList::new(
        conn.clone(),
        Box::new(|_, _, _, _| {}),
        |_, _, _, _| {},
        crate::ui::track_list::queue_sections::QueueViewModel::default,
        crate::ui::cover_download_worker::setup_for_test(),
    );
    track_list.set_source(ViewSource::Smart(id));
    assert_eq!(track_list.shared.sort.borrow().dir, "asc");
    let original = playlists::list_smart(&conn)
        .unwrap()
        .into_iter()
        .find(|row| row.id == id)
        .unwrap();
    let definition = reprise_core::library::smart_rules::SmartDefinition::from_stored(
        "[]", "title", "desc", None,
    )
    .unwrap();
    assert!(playlists::update_smart(&conn, &original, "Mine", Some(&definition)).unwrap());

    track_list.reapply_edited_smart_playlist(id);

    assert_eq!(track_list.shared.sort.borrow().dir, "desc");
}
