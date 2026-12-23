//! Smart playlists in the sidebar (NAV-22 to NAV-24): the SMART header's create
//! action, and the context menu that edits or deletes a user's smart row. The
//! built-in Recently Added row is the Library's own scope and has no menu.

use std::rc::Rc;

use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::library::playlists::{self, SmartPlaylist};
use reprise_core::view_source::ViewSource;

use super::{
    find_row, notify_playlists_changed, rebuild, show_toast, Shared, Sidebar, SidebarPlace,
};
use crate::ui::playlists::smart_playlist_dialog;
use crate::ui::{popover_lifecycle, strings};

const ACTION_EDIT: &str = "edit";
const ACTION_DELETE: &str = "delete";
const ACTION_GROUP: &str = "smartrow";
const RESPONSE_CANCEL: &str = "cancel";
const RESPONSE_DELETE: &str = "delete";

impl Sidebar {
    /// Invoked with the id of a smart playlist after the editor changed it, so
    /// that a list showing it can take over the new order.
    pub(in crate::ui) fn set_on_smart_playlist_edited(&self, callback: impl Fn(i64) + 'static) {
        *self.shared.on_smart_playlist_edited.borrow_mut() = Some(Rc::new(callback));
    }
}

/// Opens the editor for a new smart playlist. Saving adds the row and leaves
/// the current view alone, as naming a new playlist does (NAV-14a).
pub(super) fn begin_create(shared: &Rc<Shared>) {
    let Some(window) = shared.window.upgrade() else {
        tracing::warn!("sidebar: window is gone; cannot create a smart playlist");
        return;
    };
    let dialog = {
        let shared = shared.clone();
        smart_playlist_dialog::present(&window, shared.conn.clone(), None, move |_, _| {
            rebuild(&shared, None, "smart playlist created");
            notify_playlists_changed(&shared);
        })
    };
    // The rebuild replaces the button the dialog was opened from.
    let shared = Rc::downgrade(shared);
    dialog.connect_closed(move |_| {
        let shared = shared.clone();
        glib::idle_add_local_once(move || {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let button = shared.smart_add_button.borrow().clone();
            if let Some(button) = button {
                button.grab_focus();
            }
        });
    });
}

fn stored(shared: &Shared, id: i64) -> Option<SmartPlaylist> {
    playlists::list_smart(&shared.conn)
        .inspect_err(|error| tracing::error!(%error, "could not read smart playlists"))
        .ok()?
        .into_iter()
        .find(|row| row.id == id)
}

pub(super) fn begin_edit(shared: &Rc<Shared>, id: i64) -> Option<adw::Dialog> {
    let window = shared.window.upgrade()?;
    let Some(original) = stored(shared, id) else {
        rebuild(shared, None, "smart playlist vanished");
        return None;
    };
    let dialog = {
        let shared = shared.clone();
        smart_playlist_dialog::present(
            &window,
            shared.conn.clone(),
            Some(original),
            move |id, name| after_edit(&shared, id, name),
        )
    };
    let shared = Rc::downgrade(shared);
    dialog.connect_closed(move |_| {
        let shared = shared.clone();
        glib::idle_add_local_once(move || {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            if let Some(row) = find_row(&shared, &ViewSource::Smart(id)) {
                row.grab_focus();
            }
        });
    });
    Some(dialog)
}

fn after_edit(shared: &Rc<Shared>, id: i64, name: &str) {
    rebuild(shared, None, "smart playlist edited");
    notify_playlists_changed(shared);
    let edited = shared.on_smart_playlist_edited.borrow().clone();
    if let Some(edited) = edited {
        edited(id);
    }
    // A rebuild never re-announces the source it keeps selected, so an open
    // list learns its new name and rows from here.
    let source = ViewSource::Smart(id);
    let showing = matches!(*shared.current_place.borrow(), SidebarPlace::Source)
        && *shared.current_source.borrow() == source;
    if showing {
        let on_select = shared.on_select.borrow().clone();
        if let Some(on_select) = on_select {
            on_select(source, name.to_string());
        }
    }
}

/// Deletes the smart playlist row, never a track. A list showing it falls back
/// to Music with the rebuild.
pub(super) fn delete_smart_playlist(shared: &Rc<Shared>, id: i64, name: &str) {
    match playlists::delete_smart(&shared.conn, id, name) {
        Ok(true) => {
            rebuild(shared, None, "smart playlist deleted");
            notify_playlists_changed(shared);
            show_toast(shared, &strings::smart_playlist_deleted_toast(name));
        }
        Ok(false) => {
            rebuild(shared, None, "smart playlist delete no-op");
        }
        Err(error) => {
            tracing::error!(%error, id, "smart playlist deletion failed");
            show_toast(shared, &strings::smart_playlist_delete_failed_toast(name));
        }
    }
}

pub(super) fn confirm_delete(shared: &Rc<Shared>, id: i64, name: &str) -> Option<adw::AlertDialog> {
    let window = shared.window.upgrade()?;
    let dialog = adw::AlertDialog::builder()
        .heading(strings::playlist_delete_heading(name))
        .body(strings::text(strings::SMART_PLAYLIST_DELETE_BODY))
        .close_response(RESPONSE_CANCEL)
        .build();
    dialog.add_response(RESPONSE_CANCEL, &strings::text(strings::CANCEL));
    dialog.add_response(
        RESPONSE_DELETE,
        &strings::text(strings::SMART_PLAYLIST_DELETE_RESPONSE),
    );
    dialog.set_response_appearance(RESPONSE_DELETE, adw::ResponseAppearance::Destructive);
    let shared = shared.clone();
    let name = name.to_string();
    dialog.connect_response(Some(RESPONSE_DELETE), move |_, _| {
        delete_smart_playlist(&shared, id, &name);
    });
    dialog.present(Some(&window));
    Some(dialog)
}

/// Secondary click and Menu/Shift+F10 on a user's smart row.
pub(super) fn wire_context_menu(shared: &Rc<Shared>, row: &gtk4::ListBoxRow, id: i64, name: &str) {
    row.update_property(&[gtk4::accessible::Property::KeyShortcuts("Menu Shift+F10")]);

    // input-parity: ACC-8 keyboard=menu-shift-f10
    let gesture = crate::ui::source_context_surface::secondary_click();
    {
        let shared = Rc::downgrade(shared);
        let name = name.to_string();
        gesture.connect_pressed(move |gesture, _, x, y| {
            let Some(shared) = shared.upgrade() else {
                return;
            };
            let Some(row) = gesture.widget().and_downcast::<gtk4::ListBoxRow>() else {
                return;
            };
            gesture.set_state(gtk4::EventSequenceState::Claimed);
            let at = gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1);
            show(&shared, &row, id, &name, at);
        });
    }
    row.add_controller(gesture);

    let keys = crate::ui::source_context_surface::context_keys();
    {
        let shared = Rc::downgrade(shared);
        let name = name.to_string();
        keys.connect_key_pressed(move |keys, key, _, modifiers| {
            if !crate::ui::source_context_surface::is_context_menu_shortcut(key, modifiers) {
                return glib::Propagation::Proceed;
            }
            let Some(shared) = shared.upgrade() else {
                return glib::Propagation::Proceed;
            };
            let Some(row) = keys.widget().and_downcast::<gtk4::ListBoxRow>() else {
                return glib::Propagation::Proceed;
            };
            let at = gtk4::gdk::Rectangle::new(0, 0, row.width(), row.height());
            show(&shared, &row, id, &name, at);
            glib::Propagation::Stop
        });
    }
    row.add_controller(keys);
}

fn show(
    shared: &Rc<Shared>,
    row: &gtk4::ListBoxRow,
    id: i64,
    name: &str,
    at: gtk4::gdk::Rectangle,
) {
    let actions = gio::SimpleActionGroup::new();
    let edit = gio::SimpleAction::new(ACTION_EDIT, None);
    {
        let shared = Rc::downgrade(shared);
        edit.connect_activate(move |_, _| {
            if let Some(shared) = shared.upgrade() {
                begin_edit(&shared, id);
            }
        });
    }
    actions.add_action(&edit);
    let delete = gio::SimpleAction::new(ACTION_DELETE, None);
    {
        let shared = Rc::downgrade(shared);
        let name = name.to_string();
        delete.connect_activate(move |_, _| {
            if let Some(shared) = shared.upgrade() {
                confirm_delete(&shared, id, &name);
            }
        });
    }
    actions.add_action(&delete);
    row.insert_action_group(ACTION_GROUP, Some(&actions));

    let menu = gio::Menu::new();
    menu.append(
        Some(&strings::text(strings::EDIT_SMART_PLAYLIST)),
        Some(&format!("{ACTION_GROUP}.{ACTION_EDIT}")),
    );
    menu.append(
        Some(&strings::text(strings::DELETE_SMART_PLAYLIST)),
        Some(&format!("{ACTION_GROUP}.{ACTION_DELETE}")),
    );
    let popover = crate::ui::menu_a11y::popover_menu_from_model(&menu);
    popover.set_parent(row);
    popover.set_has_arrow(false);
    popover.set_pointing_to(Some(&at));
    popover_lifecycle::unparent_after_actions(popover.upcast_ref());
    let focus_guard = crate::ui::transient_focus::TransientFocusGuard::capture(row);
    focus_guard.restore_on_popover_close(popover.upcast_ref());
    popover.popup();
}

#[cfg(test)]
#[path = "sidebar_smart_playlist_display_tests.rs"]
mod display_tests;
