use std::rc::Rc;

use gtk4::prelude::*;

use super::surface::Shared;

pub(super) fn first_issue_row(shared: &Shared) -> Option<gtk4::ListBoxRow> {
    shared
        .rows
        .borrow()
        .iter()
        .find(|(row, _, _)| row.parent().as_ref() == Some(shared.issues_listbox.upcast_ref()))
        .map(|(row, _, _)| row.clone())
}

pub(super) fn last_main_row(shared: &Shared) -> Option<gtk4::ListBoxRow> {
    shared
        .rows
        .borrow()
        .iter()
        .rev()
        .find(|(row, _, _)| row.parent().as_ref() == Some(shared.listbox.upcast_ref()))
        .map(|(row, _, _)| row.clone())
}

/// The main list's arrow stops, top to bottom: every navigation row, and the
/// add button of a header row that has one.
fn main_list_stops(shared: &Shared) -> Vec<gtk4::Widget> {
    let buttons = [
        shared.playlist_add_button.borrow().clone(),
        shared.smart_add_button.borrow().clone(),
    ];
    (0..)
        .map_while(|index| shared.listbox.row_at_index(index))
        .filter(gtk4::prelude::WidgetExt::is_visible)
        .filter_map(|row| {
            if row.is_focusable() {
                return Some(row.upcast());
            }
            buttons
                .iter()
                .flatten()
                .find(|button| button.is_ancestor(&row))
                .map(|button| button.clone().upcast())
        })
        .collect()
}

/// `ACC-3`: the list's own cursor skips the header buttons, so an arrow step
/// onto or off one is taken here. Row-to-row steps stay with the list.
fn step_over_header_button(shared: &Shared, step: isize) -> bool {
    let stops = main_list_stops(shared);
    let Some(current) = stops.iter().position(gtk4::prelude::WidgetExt::has_focus) else {
        return false;
    };
    let Some(target) = current
        .checked_add_signed(step)
        .and_then(|index| stops.get(index))
    else {
        return false;
    };
    let between_rows = stops[current].is::<gtk4::ListBoxRow>() && target.is::<gtk4::ListBoxRow>();
    if between_rows || !target.grab_focus() {
        return false;
    }
    // Arrows select the row they land on; focus keeps that from navigating.
    if let Some(row) = target.downcast_ref::<gtk4::ListBoxRow>() {
        shared.listbox.select_row(Some(row));
    }
    true
}

/// `ACC-3`: with no row selected, GTK enters the list at its first row, a
/// header that cannot take the focus, and so skips the whole list. Name the
/// current source's row, or else the first one, as the entry.
pub(super) fn remember_main_focus_entry(shared: &Shared) {
    if shared.listbox.selected_row().is_some() || shared.listbox.focus_child().is_some() {
        return;
    }
    // A rebuild removed the focused row and GTK has yet to move the focus.
    // Naming an entry now would pull that move, and a selection, into this list.
    let move_pending = shared
        .listbox
        .root()
        .and_then(|root| root.focus())
        .is_some_and(|focus| focus.root().is_none());
    if move_pending {
        return;
    }
    let current = shared.current_source.borrow().clone();
    let entry = {
        let rows = shared.rows.borrow();
        let mut main_rows = rows
            .iter()
            .filter(|(row, _, _)| row.parent().as_ref() == Some(shared.listbox.upcast_ref()));
        let first = main_rows.clone().next();
        main_rows
            .find(|(_, source, _)| *source == current)
            .or(first)
            .map(|(row, _, _)| row.clone())
    };
    if let Some(row) = entry {
        shared.listbox.set_focus_child(Some(&row));
    }
}

pub(super) fn wire_collection_boundary_navigation(shared: &Rc<Shared>) {
    let arrows = gtk4::EventControllerKey::new();
    arrows.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let shared_arrows = shared.clone();
    arrows.connect_key_pressed(move |_, key, _, modifiers| {
        let step = match key {
            gtk4::gdk::Key::Down | gtk4::gdk::Key::KP_Down => 1,
            gtk4::gdk::Key::Up | gtk4::gdk::Key::KP_Up => -1,
            _ => return gtk4::glib::Propagation::Proceed,
        };
        // Lock keys are not part of a shortcut.
        let unmodified = (modifiers & gtk4::accelerator_get_default_mod_mask()).is_empty();
        if unmodified && step_over_header_button(&shared_arrows, step) {
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    shared.listbox.add_controller(arrows);

    // `ACC-3`: GTK drops a list's focus child when the focus leaves it, so the
    // main list's entry is named again after every focus move.
    if let Some(window) = shared.window.upgrade() {
        let shared = Rc::downgrade(shared);
        window.connect_focus_widget_notify(move |_| {
            let shared = shared.clone();
            gtk4::glib::idle_add_local_once(move || {
                if let Some(shared) = shared.upgrade() {
                    remember_main_focus_entry(&shared);
                }
            });
        });
    }

    let down = gtk4::EventControllerKey::new();
    down.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let shared_down = shared.clone();
    down.connect_key_pressed(move |_, key, _, modifiers| {
        if key != gtk4::gdk::Key::Down || !modifiers.is_empty() {
            return gtk4::glib::Propagation::Proceed;
        }
        let Some(current) = last_main_row(&shared_down) else {
            return gtk4::glib::Propagation::Proceed;
        };
        if !current.has_focus() {
            return gtk4::glib::Propagation::Proceed;
        }
        let Some(target) = first_issue_row(&shared_down) else {
            return gtk4::glib::Propagation::Proceed;
        };
        if target.grab_focus() {
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    shared.listbox.add_controller(down);

    let up = gtk4::EventControllerKey::new();
    up.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let shared_up = shared.clone();
    up.connect_key_pressed(move |_, key, _, modifiers| {
        if key != gtk4::gdk::Key::Up || !modifiers.is_empty() {
            return gtk4::glib::Propagation::Proceed;
        }
        let Some(current) = first_issue_row(&shared_up) else {
            return gtk4::glib::Propagation::Proceed;
        };
        if !current.has_focus() {
            return gtk4::glib::Propagation::Proceed;
        }
        let Some(target) = last_main_row(&shared_up) else {
            return gtk4::glib::Propagation::Proceed;
        };
        if target.grab_focus() {
            gtk4::glib::Propagation::Stop
        } else {
            gtk4::glib::Propagation::Proceed
        }
    });
    shared.issues_listbox.add_controller(up);
}
