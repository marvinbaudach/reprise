//! Column folding in the composed main window: the fold must survive the
//! width policy that runs on every viewport change, and vice versa.

use std::time::{Duration, Instant};

use gtk4::prelude::*;
use reprise_core::browser::{
    BrowserPlace, LibraryScope, SortDirection, TrackCollection, TrackSort, TrackViewState,
};

use super::real_window_tests::{build_real_window_with_db, pump_until, table_report, SidebarSeed};
use super::window_layout_test_hook::WindowLayoutTestHandles;
use crate::ui::column_layout::ColumnId;

const WIDE: i32 = 1_300;
const NARROW: i32 = 720;
/// The cover column stays too, but carries no id.
const PRIMARY: [&str; 2] = ["title", "artist"];

fn visible_columns(handles: &WindowLayoutTestHandles) -> Vec<String> {
    let columns = handles.column_view.columns();
    (0..columns.n_items())
        .filter_map(|index| columns.item(index))
        .filter_map(|item| item.downcast::<gtk4::ColumnViewColumn>().ok())
        .filter(gtk4::ColumnViewColumn::is_visible)
        .filter_map(|column| column.id().map(|id| id.to_string()))
        .collect()
}

fn resize(handles: &WindowLayoutTestHandles, width: i32, height: i32) {
    // Without a window manager the client-side shadow takes five pixels on
    // every edge, as in `build_real_window_with_db`.
    handles.window.set_size_request(width + 10, height + 10);
    let deadline = Instant::now() + Duration::from_secs(5);
    assert!(
        pump_until(deadline, || handles.window.width() == width
            && handles.window.height() == height),
        "the window must reach {width}x{height}; actual={}x{}",
        handles.window.width(),
        handles.window.height(),
    );
    // Allocation, breakpoints and the idle refit settle within a few frames.
    let settled = Instant::now() + Duration::from_millis(400);
    pump_until(settled, || false);
}

fn wide_window_without_sidebar() -> WindowLayoutTestHandles {
    let (handles, _db) = build_real_window_with_db(
        WIDE,
        720,
        SidebarSeed {
            track_rows: 3,
            ..Default::default()
        },
    );
    handles.split_view.set_show_sidebar(false);
    resize(&handles, WIDE, 700);
    handles
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_a_narrow_window_keeps_secondary_columns_folded() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let handles = wide_window_without_sidebar();
    let wide = visible_columns(&handles);
    assert!(
        wide.iter().any(|id| id == "album"),
        "wide columns: {wide:?}"
    );

    resize(&handles, NARROW, 700);
    assert_eq!(
        visible_columns(&handles),
        PRIMARY,
        "only the primary columns stay\n{}",
        table_report(&handles)
    );
    resize(&handles, NARROW - 20, 700);
    assert_eq!(
        visible_columns(&handles),
        PRIMARY,
        "a further resize keeps the fold"
    );

    resize(&handles, WIDE, 700);
    assert_eq!(visible_columns(&handles), wide, "widening ends the fold");
    handles.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_show_columns_keeps_the_users_columns_while_narrow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let handles = wide_window_without_sidebar();
    let wide = visible_columns(&handles);

    resize(&handles, NARROW, 700);
    gtk4::prelude::WidgetExt::activate_action(&handles.window, "win.show-folded-columns", None)
        .expect("the window offers Show columns");
    pump_until(Instant::now() + Duration::from_millis(400), || false);
    assert_eq!(
        visible_columns(&handles),
        wide,
        "Show columns restores the layout"
    );

    resize(&handles, NARROW - 20, 700);
    assert_eq!(
        visible_columns(&handles),
        wide,
        "a restored layout scrolls instead of folding again"
    );
    handles.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_a_layout_edit_while_folded_waits_for_the_wide_window() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let handles = wide_window_without_sidebar();
    let mut expected = visible_columns(&handles);
    assert!(expected.iter().any(|id| id == "album"), "{expected:?}");
    expected.retain(|id| id != "album");

    resize(&handles, NARROW, 700);
    let registry = &handles.track_list.column_registry;
    let mut layout = registry.layout();
    layout.visible.remove(&ColumnId::Album);
    registry.apply(&layout);
    assert_eq!(
        visible_columns(&handles),
        PRIMARY,
        "the edit keeps the fold"
    );

    resize(&handles, WIDE, 700);
    assert_eq!(
        visible_columns(&handles),
        expected,
        "widening shows the edit"
    );
    handles.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_the_fold_returns_after_the_restored_window_was_wide_again() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let handles = wide_window_without_sidebar();
    let show_columns = || {
        gtk4::prelude::WidgetExt::activate_action(&handles.window, "win.show-folded-columns", None)
            .expect("the window offers Show columns");
    };
    // Wider than any window here, so the width policy must collapse it unless
    // a restored layout is still in force.
    let columns = handles.column_view.columns();
    let album = (0..columns.n_items())
        .filter_map(|index| columns.item(index).and_downcast::<gtk4::ColumnViewColumn>())
        .find(|column| column.id().as_deref() == Some("album"))
        .expect("the album column exists");
    album.set_fixed_width(WIDE);

    show_columns();
    resize(&handles, WIDE - 100, 700);
    assert!(
        !album.is_visible(),
        "the action leaves a wide window to the width policy"
    );
    resize(&handles, NARROW, 700);
    assert_eq!(
        visible_columns(&handles),
        PRIMARY,
        "the action has nothing to restore in a wide window"
    );
    show_columns();
    assert!(album.is_visible(), "the narrow window shows every column");
    resize(&handles, WIDE, 700);
    assert!(!album.is_visible(), "widening ends the restored layout");
    resize(&handles, NARROW, 700);
    assert_eq!(visible_columns(&handles), PRIMARY, "a new fold");
    handles.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_a_place_keeps_its_sort_by_a_folded_column() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let handles = wide_window_without_sidebar();
    resize(&handles, NARROW, 700);
    assert_eq!(visible_columns(&handles), PRIMARY);

    let place = BrowserPlace::tracks(
        TrackCollection::Library(LibraryScope::All),
        TrackViewState {
            sort: TrackSort {
                field: "album".to_owned(),
                direction: SortDirection::Descending,
            },
            ..Default::default()
        },
    );
    assert!(
        crate::ui::view_session::restore_browser_place_with_viewport(
            &handles.track_list,
            &place,
            crate::ui::view_session::BrowserPlaceViewport::PreserveAnchor,
        )
    );
    let sort = handles.track_list.shared.sort.borrow().clone();
    assert_eq!((sort.field.as_str(), sort.dir.as_str()), ("album", "desc"));
    handles.window.close();
}
