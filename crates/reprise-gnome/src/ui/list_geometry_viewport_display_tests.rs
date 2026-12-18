//! A list that shrinks below its viewport must still hand GTK a valid range.

use gtk4::prelude::*;

use crate::ui::list_geometry::{record_configured_upper, ListGeometry, ListGeometryCache};

const LONG_LIST_ROWS: u32 = 200;
const SHORT_LIST_ROWS: usize = 4;
const MEASURED_ROW_HEIGHT: f64 = 34.0;
const CRITICAL_ASSERTION: &str = "lower + page_size <= upper";

fn long_list_in_a_window() -> (gtk4::ColumnView, gtk4::Window) {
    crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
    let strings = (0..LONG_LIST_ROWS)
        .map(|row| format!("Track {row:03}"))
        .collect::<Vec<_>>();
    let model = gtk4::StringList::new(&strings.iter().map(String::as_str).collect::<Vec<_>>());
    let factory = gtk4::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        if let Some(item) = item.downcast_ref::<gtk4::ListItem>() {
            item.set_child(Some(&gtk4::Label::new(None)));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk4::ListItem>() else {
            return;
        };
        let text = item
            .item()
            .and_then(|object| object.downcast::<gtk4::StringObject>().ok())
            .map(|object| object.string());
        if let Some(label) = item
            .child()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
        {
            label.set_label(text.as_deref().unwrap_or_default());
        }
    });
    let view = gtk4::ColumnView::new(Some(gtk4::NoSelection::new(Some(model))));
    view.append_column(&gtk4::ColumnViewColumn::new(Some("Title"), Some(factory)));
    let window = gtk4::Window::builder()
        .default_width(900)
        .default_height(320)
        .child(&gtk4::ScrolledWindow::builder().child(&view).build())
        .build();
    window.present();
    (view, window)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn a_list_shorter_than_the_viewport_does_not_trip_gtk_adjustment_configure() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (view, window) = long_list_in_a_window();
    let adjustment = view
        .vadjustment()
        .expect("a column view scrolls vertically");
    assert!(
        crate::ui::test_settle::settle_until(crate::ui::test_settle::DISPLAY_TEST_TIMEOUT, || {
            adjustment.page_size() > 0.0 && adjustment.upper() > adjustment.page_size()
        }),
        "the long list must lay out before the test shrinks it"
    );
    let db = crate::test_db::open().unwrap();
    // The long model's range was written by this service, so the short model's
    // row count is a swap and its preseed is allowed to shrink the range.
    let cache = ListGeometryCache::default();
    cache.seed_measured_row_height(MEASURED_ROW_HEIGHT);
    record_configured_upper(&cache, LONG_LIST_ROWS as usize, adjustment.upper());
    let mark = crate::ui::gtk_log_capture::mark();

    let configured =
        ListGeometry::for_view(&view).configure(&adjustment, 0.0, &db, &cache, SHORT_LIST_ROWS, 0);

    let logged = crate::ui::gtk_log_capture::messages_since(mark);
    assert!(configured, "the short list's content height is known");
    assert!(
        logged
            .iter()
            .all(|message| !message.contains(CRITICAL_ASSERTION)),
        "GTK rejected the preseeded range: {logged:?}"
    );
    assert!(
        adjustment.lower() + adjustment.page_size() <= adjustment.upper(),
        "the range {}..{} cannot hold the {} px page",
        adjustment.lower(),
        adjustment.upper(),
        adjustment.page_size()
    );
    window.close();
}
