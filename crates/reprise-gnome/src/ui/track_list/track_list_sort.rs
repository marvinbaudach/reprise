//! Sort state and the SQL-backed sort logic for `ui::track_list`: the
//! `SortState` (field + direction) the model queries with, the header-click
//! observer (`wire_sort_clicks`/`on_sorter_changed`) that maps a
//! `ColumnViewSorter` change back to a whitelisted `queries` field, and the
//! pure source-switch sort matrix (`default_sort_for_source`/
//! `resolve_sort_on_switch`). Split out of `track_list.rs`; the pure matrix
//! functions carry their own unit tests here.

use std::rc::Rc;

use gtk4::prelude::*;

use crate::ui::column_layout::ColumnId;
use crate::ui::track_list::{reload, Shared};
use reprise_core::view_source::ViewSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) struct SortState {
    pub(in crate::ui) field: String,
    pub(in crate::ui) dir: String,
}

/// Default sort: artist ascending, matching the secondary-order convention
/// already baked into `queries::SORT_WHITELIST` for the "artist" field.
impl Default for SortState {
    fn default() -> Self {
        Self {
            field: "artist".to_string(),
            dir: "asc".to_string(),
        }
    }
}

pub(in crate::ui) fn restored_sort(field: &str, dir: &str) -> SortState {
    if ColumnId::from_sort_field(field).is_none() {
        return SortState {
            field: "title".into(),
            dir: "asc".into(),
        };
    }
    SortState {
        field: field.into(),
        dir: if dir == "desc" { "desc" } else { "asc" }.into(),
    }
}

/// Applies one primary column sort and synchronizes the app-owned header
/// indicator before GTK's delayed internal style-class update can expose both
/// the old and new arrows in the same frame.
pub(in crate::ui) fn sort_by_column(
    view: &gtk4::ColumnView,
    column: &gtk4::ColumnViewColumn,
    order: gtk4::SortType,
) {
    view.sort_by_column(Some(column), order);
    crate::ui::table_columns::single_sort_indicator::sync_primary_sort_indicator(view);
}

/// Mirrors a query sort in the header when that sort has a column. Definition-
/// only fields such as `last_played_at` clear the indicator instead of
/// pointing at an unrelated visible column.
pub(in crate::ui) fn reflect_sort_in_header(view: &gtk4::ColumnView, sort: &SortState) {
    let order = if sort.dir == "desc" {
        gtk4::SortType::Descending
    } else {
        gtk4::SortType::Ascending
    };
    let columns = view.columns();
    let column = (0..columns.n_items()).find_map(|index| {
        columns
            .item(index)
            .and_downcast::<gtk4::ColumnViewColumn>()
            .filter(|column| column.id().as_deref() == Some(sort.field.as_str()))
    });
    match column {
        Some(column) => sort_by_column(view, &column, order),
        None => {
            view.sort_by_column(None::<&gtk4::ColumnViewColumn>, order);
            crate::ui::table_columns::single_sort_indicator::sync_primary_sort_indicator(view);
        }
    }
}

/// Observes the `ColumnView`'s aggregate sorter for header clicks and maps
/// them back to a whitelisted sort field + direction, then reloads.
pub(in crate::ui) fn wire_sort_clicks(column_view: &gtk4::ColumnView, shared: &Rc<Shared>) {
    let Some(sorter) = column_view.sorter() else {
        tracing::warn!("track list: ColumnView has no aggregate sorter; header clicks won't sort");
        return;
    };
    let Some(cv_sorter) = sorter.downcast_ref::<gtk4::ColumnViewSorter>() else {
        tracing::warn!(
            "track list: ColumnView sorter is not a ColumnViewSorter; header clicks won't sort"
        );
        return;
    };

    {
        let shared = shared.clone();
        cv_sorter.connect_primary_sort_column_notify(move |s| on_sorter_changed(&shared, s));
    }
    {
        let shared = shared.clone();
        cv_sorter.connect_primary_sort_order_notify(move |s| on_sorter_changed(&shared, s));
    }
}

fn on_sorter_changed(shared: &Rc<Shared>, sorter: &gtk4::ColumnViewSorter) {
    let Some(column) = sorter.primary_sort_column() else {
        return;
    };
    let Some(id) = column.id() else {
        tracing::warn!("track list: sorted column has no id; ignoring click");
        return;
    };
    let dir = match sorter.primary_sort_order() {
        gtk4::SortType::Descending => "desc",
        _ => "asc",
    };
    let new_sort = SortState {
        field: id.to_string(),
        dir: dir.to_string(),
    };
    if shared.restoring_view.get() {
        return;
    }

    // A single header click can fire both `primary-sort-column-notify` and
    // `primary-sort-order-notify` (e.g. switching to a new column changes
    // both which column is primary and its initial direction). Both land
    // here; only reload once the (field, dir) pair has actually changed so
    // one click can't trigger two identical SQL queries.
    if *shared.sort.borrow() == new_sort {
        return;
    }

    *shared.sort.borrow_mut() = new_sort;
    reload(shared);
}

/// Mirrors `queries.rs`'s `"playlist_order"` `SORT_WHITELIST` sentinel (see
/// that module's `Playlist(id)` doc section) — the one sort field this
/// module ever sets on a source switch rather than a column-header click.
pub(in crate::ui) const PLAYLIST_ORDER_SORT_FIELD: &str = "playlist_order";

pub(in crate::ui) fn restore_playlist_order(shared: &Rc<Shared>, order: gtk4::SortType) {
    let source = shared.source.borrow().clone();
    if !matches!(source, ViewSource::Playlist(_)) {
        return;
    }
    let next = SortState {
        field: PLAYLIST_ORDER_SORT_FIELD.to_owned(),
        dir: if order == gtk4::SortType::Descending {
            "desc"
        } else {
            "asc"
        }
        .to_owned(),
    };
    if *shared.sort.borrow() == next {
        return;
    }
    shared
        .column_view
        .sort_by_column(None::<&gtk4::ColumnViewColumn>, order);
    *shared.sort.borrow_mut() = next;
    reload(shared);
}

/// Pure decision of what `shared.sort` should become when the track list
/// switches to `source`, *before* the switch's reload runs — factored out of
/// `set_source_and_reload` so it can be unit tested without building a live
/// `TrackList` (constructing one requires an initialized GTK display, unlike
/// this plain function).
///
/// `Some(sort)` names the exact default a newly-selected source forces
/// regardless of whatever sort was previously active: today only `Playlist`
/// does this, defaulting to `pt.position` order via the `"playlist_order"`
/// sentinel (see `queries.rs`'s module doc) rather than the general
/// `SortState::default()` (artist/asc) every other source starts from.
///
/// `None` means the new source has no forced default of its own — the
/// caller (`set_source_and_reload`) then only needs to make sure a
/// *previous* source's forced default doesn't linger: the `"playlist_order"`
/// sentinel only resolves to valid SQL inside a query that joins
/// `playlist_tracks` (i.e. only for `ViewSource::Playlist`), so leaving a
/// playlist for any other source must reset it back to `SortState::
/// default()` rather than silently keep sorting by a column expression the
/// new source's query doesn't select.
pub(in crate::ui) fn default_sort_for_source(
    db: &reprise_core::db::Db,
    source: &ViewSource,
) -> Option<SortState> {
    match source {
        ViewSource::Playlist(_) => Some(SortState {
            field: PLAYLIST_ORDER_SORT_FIELD.to_string(),
            dir: "asc".to_string(),
        }),
        ViewSource::RecentlyAdded => Some(SortState {
            field: "added_at".to_string(),
            dir: "desc".to_string(),
        }),
        ViewSource::Smart(id) => match reprise_core::library::playlists::list_smart(db) {
            Ok(playlists) => playlists
                .into_iter()
                .find(|playlist| playlist.id == *id)
                .map(|playlist| SortState {
                    field: playlist.sort_field,
                    dir: playlist.sort_dir,
                }),
            Err(error) => {
                tracing::warn!(%error, smart_id = id, "smart-list sort lookup failed");
                None
            }
        },
        ViewSource::Library
        | ViewSource::Queue
        | ViewSource::Missing
        | ViewSource::Album { .. }
        | ViewSource::Artist(_)
        | ViewSource::Genre(_) => None,
        ViewSource::ImportErrors
        | ViewSource::MyStats
        | ViewSource::Releases
        | ViewSource::Concerts
        | ViewSource::Podcasts
        | ViewSource::Youtube
        | ViewSource::Radio
        | ViewSource::Conversions => None,
    }
}

/// Pure decision of what the active sort should become when the track list
/// switches from a state currently sorted by `current` to `target` —
/// factored out of `set_source_and_reload` (like `default_sort_for_source`,
/// which it builds on) so the *whole* switch matrix is unit-testable,
/// including the previously-untested leaving-a-playlist reset arm:
///
/// - `target` forces a default of its own (today: `Playlist` →
///   `"playlist_order"`) → that default wins, whatever was active.
/// - `target` forces nothing, but `current` is the `"playlist_order"`
///   sentinel → reset to `SortState::default()`: the sentinel only
///   resolves to valid SQL inside a query that joins `playlist_tracks`,
///   so it must never leak into any other source's query.
/// - otherwise → `current` is kept as-is; a column-header click's sort
///   deliberately survives source switches (matching pre-Stage-3 behavior
///   for Library/Missing/… hops).
pub(in crate::ui) fn resolve_sort_on_switch(
    db: &reprise_core::db::Db,
    current: &SortState,
    target: &ViewSource,
) -> SortState {
    match default_sort_for_source(db, target) {
        Some(sort) => sort,
        None if current.field == PLAYLIST_ORDER_SORT_FIELD => SortState::default(),
        None => current.clone(),
    }
}

/// Applies a source-owned sort only when a route has changed the model's
/// source. Header clicks therefore remain effective for reloads within the
/// same place.
pub(in crate::ui) fn apply_route_default_sort(shared: &Rc<Shared>) {
    let source = shared.source.borrow().clone();
    let already_queried_source = (shared.model.generation() != 0)
        .then(|| shared.model.query_signature().0)
        .is_some_and(|previous| previous == source);
    if already_queried_source {
        return;
    }
    let Some(sort) = default_sort_for_source(&shared.conn, &source) else {
        return;
    };

    *shared.sort.borrow_mut() = sort.clone();
    let was_restoring = shared.restoring_view.replace(true);
    reflect_sort_in_header(&shared.column_view, &sort);
    shared.restoring_view.set(was_restoring);
}

pub(in crate::ui) fn apply_direct_source_sort(shared: &Rc<Shared>, source: &ViewSource) {
    let sort = resolve_sort_on_switch(&shared.conn, &SortState::default(), source);
    *shared.sort.borrow_mut() = sort.clone();
    let was_restoring = shared.restoring_view.replace(true);
    reflect_sort_in_header(&shared.column_view, &sort);
    shared.restoring_view.set(was_restoring);
}

impl crate::ui::track_list::TrackList {
    /// Takes over the stored order of smart playlist `id` after it was edited,
    /// if the list is showing it (NAV-24).
    pub(in crate::ui) fn reapply_edited_smart_playlist(&self, id: i64) {
        let source = self.current_source();
        if source == ViewSource::Smart(id) {
            apply_direct_source_sort(&self.shared, &source);
            self.reload();
        }
    }
}

#[cfg(test)]
mod default_sort_for_source_tests {
    use super::*;

    fn test_db() -> reprise_core::db::Db {
        reprise_core::db::Db::open_in_memory().unwrap()
    }

    #[test]
    fn smart_definition_supplies_the_route_default() {
        let db = reprise_core::db::Db::open_in_memory().unwrap();
        let smart_lists = reprise_core::library::playlists::list_smart(&db).unwrap();

        for name in ["Recently Played", "Recently Added", "Top Rated"] {
            let smart = smart_lists.iter().find(|smart| smart.name == name).unwrap();
            assert_eq!(
                default_sort_for_source(&db, &ViewSource::Smart(smart.id)),
                Some(SortState {
                    field: smart.sort_field.clone(),
                    dir: smart.sort_dir.clone(),
                }),
                "{name} must open in its definition's order"
            );
        }
    }

    /// CRITICAL fix (review round 1): a `Playlist` source must always
    /// resolve to the `"playlist_order"` sentinel/asc, regardless of the id
    /// it carries — this is what `set_source_and_reload` now applies to
    /// `shared.sort` *before* reloading, which is the missing wiring that
    /// let switching to a playlist silently reload with whatever sort
    /// (usually artist/asc) was already active instead of `pt.position`.
    #[test]
    fn playlist_always_defaults_to_playlist_order_ascending() {
        for id in [1, 2, 42] {
            assert_eq!(
                default_sort_for_source(&test_db(), &ViewSource::Playlist(id)),
                Some(SortState {
                    field: "playlist_order".to_string(),
                    dir: "asc".to_string(),
                })
            );
        }
    }

    /// Ordinary non-Playlist sources have no forced default of their own — the
    /// caller (`set_source_and_reload`, via `resolve_sort_on_switch`) is
    /// responsible for resetting away from a lingering playlist sentinel in
    /// this case, not this function.
    #[test]
    fn non_playlist_sources_have_no_forced_default() {
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::Library),
            None
        );
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::Queue),
            None
        );
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::Missing),
            None
        );
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::ImportErrors),
            None
        );
        assert_eq!(
            default_sort_for_source(
                &test_db(),
                &ViewSource::Album {
                    album: "Blue".into(),
                    album_artist: "Joni Mitchell".into(),
                }
            ),
            None
        );
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::Artist("Björk".into())),
            None
        );
    }

    #[test]
    fn fil_8_recently_added_defaults_to_newest_first() {
        let expected = SortState {
            field: "added_at".into(),
            dir: "desc".into(),
        };
        assert_eq!(
            default_sort_for_source(&test_db(), &ViewSource::RecentlyAdded),
            Some(expected.clone())
        );
        assert_eq!(
            resolve_sort_on_switch(
                &test_db(),
                &SortState {
                    field: PLAYLIST_ORDER_SORT_FIELD.into(),
                    dir: "asc".into(),
                },
                &ViewSource::RecentlyAdded
            ),
            expected
        );
    }
}

#[cfg(test)]
#[path = "track_list_sort_browse_tests.rs"]
mod browse_15_display_tests;

/// The full source-switch sort matrix for `resolve_sort_on_switch` — the
/// exact logic `set_source_and_reload` applies to `shared.sort` before
/// every reload, including the previously-untested leaving-a-playlist
/// reset arm (Stage 3 re-review follow-up).
#[cfg(test)]
mod resolve_sort_on_switch_tests {
    use super::*;

    fn test_db() -> reprise_core::db::Db {
        reprise_core::db::Db::open_in_memory().unwrap()
    }

    fn playlist_order_sort() -> SortState {
        SortState {
            field: PLAYLIST_ORDER_SORT_FIELD.to_string(),
            dir: "asc".to_string(),
        }
    }

    fn header_click_sort() -> SortState {
        SortState {
            field: "title".to_string(),
            dir: "desc".to_string(),
        }
    }

    #[test]
    fn library_to_playlist_forces_playlist_order() {
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &SortState::default(), &ViewSource::Playlist(1)),
            playlist_order_sort()
        );
    }

    #[test]
    fn playlist_to_playlist_keeps_forcing_playlist_order() {
        // Switching between two playlists: the sentinel is re-applied (and
        // any header-click override from the first playlist is dropped —
        // the second playlist starts in its own default order).
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &playlist_order_sort(), &ViewSource::Playlist(2)),
            playlist_order_sort()
        );
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &header_click_sort(), &ViewSource::Playlist(2)),
            playlist_order_sort()
        );
    }

    /// The reset arm this module exists to pin down: leaving a playlist
    /// while the `"playlist_order"` sentinel is active must fall back to
    /// the general default — the sentinel only resolves to valid SQL in a
    /// query that joins `playlist_tracks`.
    #[test]
    fn playlist_to_library_resets_sentinel_to_default() {
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &playlist_order_sort(), &ViewSource::Library),
            SortState::default()
        );
    }

    #[test]
    fn playlist_sentinel_resets_for_every_non_playlist_target() {
        for target in [
            ViewSource::Library,
            ViewSource::Queue,
            ViewSource::Missing,
            ViewSource::ImportErrors,
            ViewSource::Album {
                album: "Blue".into(),
                album_artist: "Joni Mitchell".into(),
            },
            ViewSource::Artist("Björk".into()),
        ] {
            assert_eq!(
                resolve_sort_on_switch(&test_db(), &playlist_order_sort(), &target),
                SortState::default(),
                "sentinel must not leak into {target:?}"
            );
        }
    }

    #[test]
    fn library_to_missing_keeps_current_sort() {
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &SortState::default(), &ViewSource::Missing),
            SortState::default()
        );
    }

    /// A column-header click inside a playlist overrides the sentinel; on
    /// leaving the playlist that (non-sentinel) sort survives — only the
    /// sentinel itself is reset, matching pre-Stage-3 behavior where a
    /// header-click sort persisted across Library/Missing/… hops.
    #[test]
    fn header_click_override_survives_leaving_a_playlist() {
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &header_click_sort(), &ViewSource::Library),
            header_click_sort()
        );
        assert_eq!(
            resolve_sort_on_switch(&test_db(), &header_click_sort(), &ViewSource::Queue),
            header_click_sort()
        );
    }
}

#[cfg(test)]
mod restored_sort_tests {
    use super::*;

    #[test]
    fn unknown_restored_sort_falls_back_to_title_ascending() {
        assert_eq!(
            restored_sort("drop table", "sideways"),
            SortState {
                field: "title".into(),
                dir: "asc".into(),
            }
        );
    }
}

#[cfg(test)]
mod header_sort_display_tests {
    use std::cell::Cell;

    use super::*;
    use crate::ui::track_list::TrackList;

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn column_headers_update_sort_state_and_reload_once() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let reloads = Rc::new(Cell::new(0));
        let track_list = TrackList::new(
            Rc::new(crate::test_db::open().unwrap()),
            Box::new(|_, _, _, _| {}),
            {
                let reloads = reloads.clone();
                move |_, _, _, _| reloads.set(reloads.get() + 1)
            },
            super::super::queue_sections::QueueViewModel::default,
            crate::ui::cover_download_worker::setup_for_test(),
        );
        let window = gtk4::Window::builder().child(track_list.widget()).build();
        window.present();
        let initial_reloads = reloads.get();

        let title = column_for_field(&track_list.shared.column_view, "title");
        sort_by_column(
            &track_list.shared.column_view,
            &title,
            gtk4::SortType::Ascending,
        );
        assert_eq!(
            *track_list.shared.sort.borrow(),
            SortState {
                field: "title".into(),
                dir: "asc".into(),
            }
        );
        assert_eq!(reloads.get(), initial_reloads + 1);

        sort_by_column(
            &track_list.shared.column_view,
            &title,
            gtk4::SortType::Descending,
        );
        assert_eq!(
            *track_list.shared.sort.borrow(),
            SortState {
                field: "title".into(),
                dir: "desc".into(),
            }
        );
        assert_eq!(reloads.get(), initial_reloads + 2);

        let artist = column_for_field(&track_list.shared.column_view, "artist");
        sort_by_column(
            &track_list.shared.column_view,
            &artist,
            gtk4::SortType::Ascending,
        );
        assert_eq!(
            *track_list.shared.sort.borrow(),
            SortState {
                field: "artist".into(),
                dir: "asc".into(),
            },
            "a header sort owns the persisted sort state"
        );
        assert_eq!(reloads.get(), initial_reloads + 3);
        window.close();
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn style_13_table_customization_sort_and_header_click_converge_and_reload_once() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let reloads = Rc::new(Cell::new(0));
        let track_list = Rc::new(TrackList::new(
            Rc::new(crate::test_db::open().unwrap()),
            Box::new(|_, _, _, _| {}),
            {
                let reloads = reloads.clone();
                move |_, _, _, _| reloads.set(reloads.get() + 1)
            },
            super::super::queue_sections::QueueViewModel::default,
            crate::ui::cover_download_worker::setup_for_test(),
        ));
        let window = gtk4::Window::builder().child(track_list.widget()).build();
        window.present();

        let title = column_for_field(&track_list.shared.column_view, "title");
        let before_header = reloads.get();
        sort_by_column(
            &track_list.shared.column_view,
            &title,
            gtk4::SortType::Ascending,
        );
        let header_state = track_list.shared.sort.borrow().clone();
        assert_eq!(reloads.get(), before_header + 1);

        let artist = column_for_field(&track_list.shared.column_view, "artist");
        sort_by_column(
            &track_list.shared.column_view,
            &artist,
            gtk4::SortType::Ascending,
        );
        let before_menu = reloads.get();
        let model = crate::ui::column_layout::model(&track_list);
        model.set_sort("title", gtk4::SortType::Ascending);
        assert_eq!(*track_list.shared.sort.borrow(), header_state);
        assert_eq!(
            reloads.get(),
            before_menu + 1,
            "one menu choice reaches the shared sorter and reloads exactly once"
        );

        let before_direction = reloads.get();
        model.set_sort("title", gtk4::SortType::Descending);
        assert_eq!(
            *track_list.shared.sort.borrow(),
            SortState {
                field: "title".into(),
                dir: "desc".into(),
            }
        );
        assert_eq!(
            reloads.get(),
            before_direction + 1,
            "one direction choice reaches the shared sorter and reloads exactly once"
        );

        *track_list.shared.source.borrow_mut() = ViewSource::Playlist(7);
        let before_playlist_order = reloads.get();
        restore_playlist_order(&track_list.shared, gtk4::SortType::Ascending);
        assert_eq!(
            reloads.get(),
            before_playlist_order + 1,
            "restoring manual playlist order reloads exactly once"
        );
        assert_eq!(
            model.sort(),
            Some((
                PLAYLIST_ORDER_SORT_FIELD.to_owned(),
                gtk4::SortType::Ascending
            ))
        );
        assert_eq!(
            track_list
                .shared
                .column_view
                .sorter()
                .and_downcast::<gtk4::ColumnViewSorter>()
                .expect("ColumnView owns its aggregate sorter")
                .primary_sort_column(),
            None,
            "manual playlist order clears the stale header indicator"
        );
        let before_return = reloads.get();
        model.set_sort("title", gtk4::SortType::Ascending);
        assert_eq!(track_list.shared.sort.borrow().field, "title");
        assert_eq!(
            reloads.get(),
            before_return + 1,
            "the same column and order remain selectable after restoring manual order"
        );
        window.close();
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn style_13_header_sort_is_marked_when_table_customization_opens() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        gtk4::init().unwrap();
        let track_list = Rc::new(TrackList::new(
            Rc::new(crate::test_db::open().unwrap()),
            Box::new(|_, _, _, _| {}),
            |_, _, _, _| {},
            super::super::queue_sections::QueueViewModel::default,
            crate::ui::cover_download_worker::setup_for_test(),
        ));
        let window = gtk4::Window::builder().child(track_list.widget()).build();
        window.present();

        let title = column_for_field(&track_list.shared.column_view, "title");
        sort_by_column(
            &track_list.shared.column_view,
            &title,
            gtk4::SortType::Descending,
        );
        let model = crate::ui::column_layout::model(&track_list);
        assert_eq!(
            model.sort(),
            Some(("title".to_owned(), gtk4::SortType::Descending)),
            "the customization surface reads the header-owned sorter when it opens"
        );
        let surface = crate::ui::table_columns::editor::build_surface(&model, true);
        let title_choice = check_button_with_label(
            surface.toolbar.upcast_ref(),
            &crate::ui::strings::text(crate::ui::strings::COLUMN_TITLE),
        );
        let descending_choice = check_button_with_label(
            surface.toolbar.upcast_ref(),
            &crate::ui::strings::text(crate::ui::strings::SORT_DESCENDING),
        );
        assert!(title_choice.is_active(), "the active sort field is marked");
        assert!(
            descending_choice.is_active(),
            "the active sort direction is marked"
        );
        window.close();
    }

    fn check_button_with_label(widget: &gtk4::Widget, label: &str) -> gtk4::CheckButton {
        find_check_button_with_label(widget, label)
            .unwrap_or_else(|| panic!("missing radio choice {label}"))
    }

    fn find_check_button_with_label(
        widget: &gtk4::Widget,
        label: &str,
    ) -> Option<gtk4::CheckButton> {
        if let Some(choice) = widget.downcast_ref::<gtk4::CheckButton>() {
            if choice.label().as_deref() == Some(label) {
                return Some(choice.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(candidate) = child {
            if let Some(choice) = find_check_button_with_label(&candidate, label) {
                return Some(choice);
            }
            child = candidate.next_sibling();
        }
        None
    }

    fn column_for_field(view: &gtk4::ColumnView, field: &str) -> gtk4::ColumnViewColumn {
        let columns = view.columns();
        (0..columns.n_items())
            .find_map(|index| {
                columns
                    .item(index)
                    .and_downcast::<gtk4::ColumnViewColumn>()
                    .filter(|column| column.id().as_deref() == Some(field))
            })
            .unwrap_or_else(|| panic!("missing sortable column {field}"))
    }
}
