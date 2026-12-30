//! Trigger-free now-playing marker updates.
//!
//! The track list has no per-row `GObject`; its model hands out fresh
//! `BoxedAnyObject<Track>` clones, so the only way it could push a changed
//! now-playing marker to a visible cell used to be `items_changed(pos, 1, 1)`
//! — a *fake* remove+insert. GtkColumnView reacts to that by replacing the row
//! widget under the pointer/focus and snapping the viewport back to the top:
//! the long-standing "double-clicking a row to play it jumps the table to the
//! top" bug (and the same for the previous-row and stop clears).
//!
//! Instead, each column's `connect_bind` registers a small re-applier closure
//! (keyed by its `ListItem`) that reasserts *this* cell's marker against the
//! current [`Shared::playing_track_id`]. A playback change sets
//! `playing_track_id` and calls [`Shared::reapply_now_playing_markers`], which
//! runs every registered closure — the marker moves to the new row and off the
//! old one by mutating already-realised widgets in place, with no model signal
//! and therefore no viewport jump.
//!
//! Every `bind` re-registers, replacing that item's entry (dedup by
//! `ListItem` identity) with the current track, and `connect_unbind` drops it
//! again — see [`unregister_cell`] for why that counterpart is required rather
//! than optional. Entries whose `ListItem` died are pruned when the markers are
//! next re-applied, and a stale applier on a pooled-but-unbound (hence
//! invisible) cell only ever toggles a class no one can see.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::prelude::*;

use crate::ui::track_list::Shared;
use reprise_core::queries::QueueItemMetadata;

/// Registers `apply` as the now-playing re-applier for `item`'s cell. Call at
/// the end of each column's `connect_bind`, capturing that cell's own widgets
/// and its bound track id; `apply` re-runs this column's marker logic (class,
/// and for the title column the equaliser + bold title) against the current
/// `playing_track_id`. The re-applier holds only a weak reference to `shared`,
/// so it no-ops rather than resurrecting the list once it is gone.
pub(in crate::ui) fn register_cell(
    shared: &Rc<Shared>,
    item: &gtk4::ListItem,
    apply: impl Fn(&Rc<Shared>) + 'static,
) {
    let weak = Rc::downgrade(shared);
    shared.register_now_playing_marker(
        item,
        Rc::new(move || {
            if let Some(shared) = weak.upgrade() {
                apply(&shared);
            }
        }),
    );
}

/// Registers a marker that also re-renders its cell when the model metadata
/// generation changes, without emitting a model signal.
pub(in crate::ui) fn register_metadata_cell(
    shared: &Rc<Shared>,
    item: &gtk4::ListItem,
    initial_metadata: QueueItemMetadata,
    render: impl Fn(&Rc<Shared>, &QueueItemMetadata) + 'static,
    apply: impl Fn(&Rc<Shared>, &QueueItemMetadata) + 'static,
) {
    let rendered_generation = Rc::new(Cell::new(shared.model.metadata_generation()));
    let rendered_metadata = Rc::new(RefCell::new(Some(initial_metadata)));
    let weak_item = item.downgrade();
    register_cell(shared, item, move |shared| {
        let metadata_generation = shared.model.metadata_generation();
        if metadata_generation == rendered_generation.get() {
            let metadata = rendered_metadata.borrow().clone();
            if let Some(metadata) = metadata {
                apply(shared, &metadata);
            }
            return;
        }
        let Some(item) = weak_item.upgrade() else {
            return;
        };
        let position = item.position();
        if position == gtk4::INVALID_LIST_POSITION {
            return;
        }
        let Some(metadata) = shared.model.queue_item_at(position) else {
            return;
        };
        render(shared, &metadata);
        apply(shared, &metadata);
        *rendered_metadata.borrow_mut() = Some(metadata);
        rendered_generation.set(metadata_generation);
    });
}

/// Drops the marker entry for `item`'s cell. Call from each column's
/// `connect_unbind`: `GtkColumnView` keeps unbound `ListItem`s alive in a
/// recycle pool, so without this the registry (and the cell widgets its
/// re-appliers capture) grows by one full screen of cells on every
/// `items_changed(0, N, N)` re-sort — a widget leak that makes each successive
/// re-sort progressively slower. Unregistering on unbind keeps the registry
/// bounded to the currently-bound (visible) cells.
pub(in crate::ui) fn unregister_cell(shared: &Shared, item: &gtk4::ListItem) {
    shared.unregister_now_playing_marker(item);
}

/// One registered cell's marker re-applier plus a weak handle to the
/// `ListItem` it is bound to, used both to drop the entry when that item dies
/// and to de-duplicate on rebind.
pub(in crate::ui) struct NowPlayingMarker {
    item: gtk4::glib::WeakRef<gtk4::ListItem>,
    apply: Rc<dyn Fn()>,
}

/// Registry key for a cell: the `ListItem`'s address, which is what identifies
/// a cell across rebinds. Shared with `rating_cell_refresh`, which keys the same
/// way for the same reason.
pub(in crate::ui) fn cell_key(item: &gtk4::ListItem) -> usize {
    item.as_ptr() as usize
}

impl Shared {
    /// Registers (or, on rebind of the same `ListItem`, replaces) the marker
    /// re-applier for a cell.
    ///
    /// Keyed rather than scanned: this runs once per cell per bind, and a
    /// distant scroll makes GtkColumnView rebind ~1600 cells in one go. The
    /// previous linear `retain` turned that into ~130k `WeakRef` upgrades —
    /// each a GObject refcount round trip — for a single jump. Pruning dead
    /// entries moved to [`Shared::reapply_now_playing_markers`], which runs
    /// once per playback change instead of once per bind. A recycled address
    /// colliding with a dead entry is harmless: the insert replaces it.
    pub(in crate::ui) fn register_now_playing_marker(
        &self,
        item: &gtk4::ListItem,
        apply: Rc<dyn Fn()>,
    ) {
        let weak = gtk4::glib::WeakRef::new();
        weak.set(Some(item));
        self.now_playing_markers
            .borrow_mut()
            .insert(cell_key(item), NowPlayingMarker { item: weak, apply });
    }

    /// Removes the registry entry for `item`, releasing the cell widgets that
    /// entry's re-applier captured. See [`unregister_cell`] for why this must
    /// run on unbind.
    pub(in crate::ui) fn unregister_now_playing_marker(&self, item: &gtk4::ListItem) {
        self.now_playing_markers
            .borrow_mut()
            .remove(&cell_key(item));
    }

    /// Re-runs every registered cell's marker application against the current
    /// [`Shared::playing_track_id`]. Clones the closures out of the `RefCell`
    /// before invoking any — a closure re-entering the registry (a rebind
    /// triggered mid-apply) must never find the borrow still held.
    pub(in crate::ui) fn reapply_now_playing_markers(&self) {
        let appliers: Vec<Rc<dyn Fn()>> = {
            let mut markers = self.now_playing_markers.borrow_mut();
            markers.retain(|_, marker| marker.item.upgrade().is_some());
            markers
                .values()
                .map(|marker| marker.apply.clone())
                .collect()
        };
        for apply in appliers {
            apply();
        }
    }

    /// Re-applies the now-playing markers viewport-neutrally: it runs on the
    /// next idle tick (out of the row-activation handler) and pins the scroll
    /// offset across the update.
    ///
    /// Applying the marker mutates the visible now-playing cell (equaliser
    /// shown, bold title). In the release build's timing some GtkColumnView
    /// states re-anchor the viewport when that mutation happens *inside* the
    /// double-click activation — the "double-click-to-play jumps the table to
    /// the top and snaps back" report. Deferring the mutation out of the
    /// activation handler, and restoring the captured scroll value afterwards
    /// (synchronously and once more on idle, since GTK's re-anchor can land a
    /// frame later), keeps the marker from ever moving the list. The
    /// intentional center-on-track reveal (explicit transport / auto-advance)
    /// keeps the plain, synchronous `reapply_now_playing_markers` — it owns the
    /// viewport itself and must not be pinned.
    pub(in crate::ui) fn reapply_now_playing_markers_pinned(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        gtk4::glib::idle_add_local_once(move || {
            let Some(shared) = weak.upgrade() else {
                return;
            };
            let saved = gtk4::prelude::ScrollableExt::vadjustment(&shared.column_view)
                .map(|adjustment| (adjustment.clone(), adjustment.value()));
            shared.reapply_now_playing_markers();
            if let Some((adjustment, value)) = saved {
                adjustment.set_value(value);
                gtk4::glib::idle_add_local_once(move || adjustment.set_value(value));
            }
        });
    }
}
