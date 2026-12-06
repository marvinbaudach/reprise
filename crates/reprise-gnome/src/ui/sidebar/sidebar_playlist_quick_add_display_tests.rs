//! NAV-14a: committing the inline name of a new playlist saves the name and
//! nothing else. These tests need a display; run them via `xvfb-run`.

use std::cell::RefCell;
use std::rc::Rc;

use gtk4::prelude::*;
use reprise_core::library::playlists;
use reprise_core::view_source::ViewSource;

use super::{commit_and_rebuild, CommitFocus};
use crate::ui::sidebar::sidebar_session::sync_current_source;
use crate::ui::sidebar::surface::test_shared;
use crate::ui::sidebar::{find_row, rebuild, Shared};

const SETTLE_DEADLINE: std::time::Duration = std::time::Duration::from_secs(2);

fn pump_main_context() {
    while gtk4::glib::MainContext::default().iteration(false) {}
}

/// Builds the sidebar on `start`, presents it, and records every `on_select`
/// call. `on_select` is wired after the first build, as in the app.
fn presented_sidebar_on(
    start: ViewSource,
) -> (Rc<Shared>, gtk4::Window, Rc<RefCell<Vec<ViewSource>>>) {
    let shared = test_shared();
    rebuild(&shared, Some(start), "test build");
    let window = gtk4::Window::builder().child(&shared.listbox).build();
    window.present();
    pump_main_context();
    let routed: Rc<RefCell<Vec<ViewSource>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let routed = routed.clone();
        *shared.on_select.borrow_mut() = Some(Rc::new(move |source: ViewSource, _title| {
            routed.borrow_mut().push(source);
        }));
    }
    (shared, window, routed)
}

fn descendant_editor(widget: &gtk4::Widget) -> Option<gtk4::EditableLabel> {
    if let Some(editor) = widget.downcast_ref::<gtk4::EditableLabel>() {
        return Some(editor.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(editor) = descendant_editor(&current) {
            return Some(editor);
        }
        child = current.next_sibling();
    }
    None
}

/// Clicks the PLAYLISTS `+` button and waits until the new row's inline
/// editor is editing. Returns the new playlist id and its editor.
fn begin_new_playlist(shared: &Rc<Shared>) -> (i64, gtk4::EditableLabel) {
    let button = shared
        .playlist_add_button
        .borrow()
        .clone()
        .expect("the sidebar builds the new-playlist button");
    button.emit_clicked();
    let id = shared
        .playlist_quick_edit_id
        .get()
        .expect("the + button starts an inline name edit");
    let deadline = std::time::Instant::now() + SETTLE_DEADLINE;
    loop {
        let editor = find_row(shared, &ViewSource::Playlist(id))
            .and_then(|row| descendant_editor(row.upcast_ref()));
        if let Some(editor) = editor.filter(gtk4::EditableLabel::is_editing) {
            return (id, editor);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the new playlist row did not start editing within 2s"
        );
        gtk4::glib::MainContext::default().iteration(true);
    }
}

fn playlist_name(shared: &Rc<Shared>, id: i64) -> String {
    playlists::get(&shared.conn, id)
        .expect("the playlist lookup succeeds")
        .expect("the new playlist exists")
        .name
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_14a_clicking_away_from_a_new_playlist_name_keeps_the_place_the_click_led_to() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (shared, window, routed) = presented_sidebar_on(ViewSource::MyStats);
    let (id, editor) = begin_new_playlist(&shared);
    editor.set_text("Road trip");

    // The stats artist link routes the way `route_to_place_with_viewport`
    // does: the artist becomes the current source before anything else runs.
    let artist = ViewSource::Artist("Björk".into());
    sync_current_source(&shared, &artist);
    // A focus loss ends the edit; `stop_editing` runs the production
    // `connect_editing_notify` closure, the click-away commit path.
    editor.stop_editing(true);
    pump_main_context();

    assert_eq!(
        playlist_name(&shared, id),
        "Road trip",
        "the click-away path must reach commit_and_rebuild and save the name"
    );
    assert!(
        routed.borrow().is_empty(),
        "committing the name must not route anywhere, but on_select received {:?}",
        routed.borrow()
    );
    assert_eq!(*shared.current_source.borrow(), artist);
    let row = find_row(&shared, &ViewSource::Playlist(id))
        .expect("the playlist row stays in the sidebar");
    assert_ne!(
        shared.listbox.selected_row().as_ref(),
        Some(&row),
        "the new playlist row must not be selected"
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nav_14a_enter_on_a_new_playlist_name_keeps_the_current_view() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (shared, window, routed) = presented_sidebar_on(ViewSource::MyStats);
    let (id, editor) = begin_new_playlist(&shared);
    editor.set_text("Road");

    // A real Enter key cannot be delivered reliably without a window manager,
    // so the Enter commit is called directly. That bypasses the editor's
    // `finalized` latch, so the stale editor would commit its own text once
    // more when the rebuild destroys it; typing the name first keeps that
    // second commit harmless. Row focus after Enter is left unasserted: it
    // needs window activation, which Xvfb does not grant here.
    commit_and_rebuild(&shared, id, "Road", CommitFocus::Row);
    pump_main_context();

    assert!(
        routed.borrow().is_empty(),
        "Enter must not route anywhere, but on_select received {:?}",
        routed.borrow()
    );
    assert_eq!(*shared.current_source.borrow(), ViewSource::MyStats);
    assert_eq!(playlist_name(&shared, id), "Road");
    window.close();
}
