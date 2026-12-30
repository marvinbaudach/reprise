//! Column folding in the composed main window: the fold must survive the
//! width policy that runs on every viewport change, and vice versa.

use std::time::{Duration, Instant};

use gtk4::prelude::*;

use super::real_window_tests::{build_real_window_with_db, pump_until, table_report, SidebarSeed};
use super::window_layout_test_hook::WindowLayoutTestHandles;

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
