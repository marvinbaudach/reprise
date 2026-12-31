//! Ephemeral narrow-window column folding.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gio;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use super::column_layout::{ColumnId, ColumnLayout, ColumnRegistry};
use super::track_list_column_widths::{self, Fold};
use crate::ui::table_columns::registry::preferred_visibility;

const ALWAYS_REACHABLE: [ColumnId; 3] = [ColumnId::Cover, ColumnId::Title, ColumnId::Artist];
pub(in crate::ui) const FOLD_BREAKPOINT_WIDTH: i32 = 760;
const SHOW_FOLDED_ACTION: &str = "show-folded-columns";

type OnFolded = Rc<dyn Fn()>;

fn secondary_columns(layout: &ColumnLayout) -> Vec<ColumnId> {
    layout
        .order
        .iter()
        .copied()
        .filter(|id| !ALWAYS_REACHABLE.contains(id))
        .collect()
}

/// Gives the columns back the visibility the user chose for them.
fn show_preferred(columns: &[gtk4::ColumnViewColumn]) {
    for column in columns {
        if let Some(visible) = preferred_visibility(column) {
            column.set_visible(visible);
        }
    }
}

pub(super) struct ResponsiveColumns {
    breakpoint: adw::Breakpoint,
    secondary: Vec<gtk4::ColumnViewColumn>,
    fold: Rc<Cell<Fold>>,
    on_folded: Rc<RefCell<Option<OnFolded>>>,
}

impl ResponsiveColumns {
    pub(super) fn new(
        host: &adw::BreakpointBin,
        view: &gtk4::ColumnView,
        registry: &ColumnRegistry,
        layout: &ColumnLayout,
    ) -> Rc<Self> {
        let condition = adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            f64::from(FOLD_BREAKPOINT_WIDTH),
            adw::LengthUnit::Px,
        );
        let breakpoint = adw::Breakpoint::new(condition);
        // Every secondary column, including those hidden right now, so
        // preferences changed after startup remain authoritative. These are
        // not breakpoint setters: a setter restores the live value it found,
        // which may be a collapse by the width policy and not the preference.
        let secondary = secondary_columns(layout)
            .into_iter()
            .filter_map(|id| registry.column(id).cloned())
            .collect::<Vec<_>>();
        let fold = Rc::new(Cell::new(Fold::default()));
        track_list_column_widths::install(view, &fold);
        // A changed layout (column editor, header drag, reset) writes every
        // column's visibility; the fold outlives it, the preference is kept.
        for column in &secondary {
            let fold = fold.clone();
            column.connect_visible_notify(move |column| {
                if fold.get() == Fold::Folded && column.is_visible() {
                    column.set_visible(false);
                }
            });
        }
        let on_folded: Rc<RefCell<Option<OnFolded>>> = Rc::new(RefCell::new(None));
        {
            let fold = fold.clone();
            let secondary = secondary.clone();
            let on_folded = on_folded.clone();
            breakpoint.connect_apply(move |_| {
                fold.set(Fold::Folded);
                for column in &secondary {
                    column.set_visible(false);
                }
                let callback = on_folded.borrow().clone();
                if let Some(callback) = callback {
                    callback();
                }
            });
        }
        {
            let fold = fold.clone();
            let secondary = secondary.clone();
            breakpoint.connect_unapply(move |_| {
                fold.set(Fold::Fitted);
                show_preferred(&secondary);
            });
        }

        host.add_breakpoint(breakpoint.clone());

        Rc::new(Self {
            breakpoint,
            secondary,
            fold,
            on_folded,
        })
    }

    pub(super) fn install_notice(
        self: &Rc<Self>,
        window: &adw::ApplicationWindow,
        overlay: &adw::ToastOverlay,
    ) {
        let active_toast = Rc::new(RefCell::new(None::<adw::Toast>));
        let action = gio::SimpleAction::new(SHOW_FOLDED_ACTION, None);
        {
            let this = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = this.upgrade() {
                    this.show_all();
                }
            });
        }
        window.add_action(&action);

        let overlay = overlay.downgrade();
        let notice_toast = active_toast.clone();
        let show_notice: OnFolded = Rc::new(move || {
            let Some(overlay) = overlay.upgrade() else {
                return;
            };
            let previous = notice_toast.borrow_mut().take();
            if let Some(previous) = previous {
                previous.dismiss();
            }
            let toast = crate::ui::toasts::plain(&crate::ui::strings::text(
                crate::ui::strings::COLUMNS_FOLDED,
            ));
            toast.set_button_label(Some(&crate::ui::strings::text(
                crate::ui::strings::SHOW_COLUMNS,
            )));
            toast.set_action_name(Some(&format!("win.{SHOW_FOLDED_ACTION}")));
            overlay.add_toast(toast.clone());
            *notice_toast.borrow_mut() = Some(toast);
        });
        *self.on_folded.borrow_mut() = Some(show_notice.clone());
        self.breakpoint.connect_unapply(move |_| {
            let toast = active_toast.borrow_mut().take();
            if let Some(toast) = toast {
                toast.dismiss();
            }
        });
        if self.fold.get() == Fold::Folded {
            show_notice();
        }
    }

    fn show_all(&self) {
        if self.fold.get() != Fold::Folded {
            return;
        }
        self.fold.set(Fold::Restored);
        show_preferred(&self.secondary);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn style_6_narrow_folding_is_ephemeral_and_preserves_primary_columns() {
        let layout = ColumnLayout {
            order: vec![
                ColumnId::Cover,
                ColumnId::Title,
                ColumnId::Album,
                ColumnId::Artist,
                ColumnId::Year,
                ColumnId::Duration,
            ],
            visible: HashSet::from([
                ColumnId::Cover,
                ColumnId::Title,
                ColumnId::Album,
                ColumnId::Artist,
                ColumnId::Year,
            ]),
        };
        let serialized_before = super::super::column_layout::serialize_layout(&layout);

        assert_eq!(
            secondary_columns(&layout),
            vec![ColumnId::Album, ColumnId::Year, ColumnId::Duration]
        );
        assert_eq!(
            super::super::column_layout::serialize_layout(&layout),
            serialized_before,
            "responsive folding must not rewrite the persisted layout"
        );
    }
}
