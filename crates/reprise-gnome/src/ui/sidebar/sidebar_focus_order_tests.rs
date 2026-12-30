//! `ACC-3` and `ACC-3a` in the sidebar: each list is one Tab stop, arrows move inside it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk4::glib::translate::IntoGlib;
use gtk4::prelude::*;
use libadwaita::prelude::*;

use super::*;
use crate::ui::sidebar::sidebar_presentation;

const ACTIVATION_DEADLINE: Duration = Duration::from_secs(5);
const REBUILD_SETTLE: Duration = Duration::from_millis(300);
/// X11's Mod2, where Num Lock sits; GDK has no name for it.
const NUM_LOCK_BIT: u32 = 1 << 4;

struct Page {
    sidebar: Sidebar,
    window: adw::ApplicationWindow,
    before: gtk4::Button,
    after: gtk4::Button,
    issues: [gtk4::ListBoxRow; 2],
    routed: Rc<Cell<usize>>,
}

fn settle() {
    while gtk4::glib::MainContext::default().iteration(false) {}
}

/// The real sidebar with a device card and two issue rows, between two buttons.
fn page() -> Page {
    gtk4::init().unwrap();
    libadwaita::init().unwrap();
    let conn = Rc::new(crate::test_db::open().unwrap());
    let app = adw::Application::builder()
        .application_id("io.github.marvinbaudach.Reprise.FocusOrderTest")
        .build();
    let window = adw::ApplicationWindow::builder()
        .application(&app)
        .default_width(260)
        .default_height(900)
        .build();
    let sidebar = Sidebar::new(conn, &window, || 0);
    let list = sidebar.shared.issues_listbox.clone();
    let issues = ["Missing files", "Import errors"].map(|title| {
        let row = sidebar_presentation::build_issue_nav_row(
            title,
            sidebar_presentation::issue_row_presentation(1, sidebar_presentation::NavIcon::Missing),
            sidebar_presentation::NavIcon::Missing,
        );
        list.append(&row);
        remember_issue_focus_entry(&list, &row);
        row
    });
    list.set_visible(true);
    sidebar.present_device_for_layout_test();
    let before = gtk4::Button::with_label("Before");
    let after = gtk4::Button::with_label("After");
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    content.append(&before);
    content.append(sidebar.widget());
    content.append(&after);
    window.set_content(Some(&content));
    let routed = Rc::new(Cell::new(0));
    sidebar.set_on_select({
        let routed = routed.clone();
        move |_, _| routed.set(routed.get() + 1)
    });
    window.present();
    // `has_focus()` needs an active toplevel.
    let deadline = Instant::now() + ACTIVATION_DEADLINE;
    while !window.is_active() {
        assert!(Instant::now() < deadline, "test window never became active");
        gtk4::glib::MainContext::default().iteration(true);
    }
    settle();
    Page {
        sidebar,
        window,
        before,
        after,
        issues,
        routed,
    }
}

impl Page {
    fn focus(&self) -> gtk4::Widget {
        gtk4::prelude::GtkWindowExt::focus(&self.window).expect("something has the focus")
    }

    fn tab(&self, direction: gtk4::DirectionType) -> gtk4::Widget {
        assert!(self.window.child_focus(direction), "{direction:?} moved");
        settle();
        self.focus()
    }

    fn row(&self, source: &ViewSource) -> gtk4::ListBoxRow {
        crate::ui::sidebar::find_row(&self.sidebar.shared, source).expect("a row for the source")
    }

    fn in_main_list(&self, widget: &gtk4::Widget) -> bool {
        widget.is_ancestor(&self.sidebar.shared.listbox)
    }

    fn in_issues(&self, widget: &gtk4::Widget) -> bool {
        widget.is_ancestor(&self.sidebar.shared.issues_listbox)
    }

    /// An arrow key as GTK delivers it: capture controllers first, then the
    /// list box's own `move-cursor` binding.
    fn arrow(&self, key: gtk4::gdk::Key) {
        self.arrow_with(key, gtk4::gdk::ModifierType::empty());
    }

    fn arrow_with(&self, key: gtk4::gdk::Key, modifiers: gtk4::gdk::ModifierType) {
        let listbox = &self.sidebar.shared.listbox;
        let controllers = listbox.observe_controllers();
        let handled = (0..controllers.n_items())
            .filter_map(|index| controllers.item(index))
            .filter_map(|item| item.downcast::<gtk4::EventControllerKey>().ok())
            .filter(|keys| keys.propagation_phase() == gtk4::PropagationPhase::Capture)
            .any(|keys| {
                keys.emit_by_name::<bool>("key-pressed", &[&key.into_glib(), &0u32, &modifiers])
            });
        if !handled {
            let up = key == gtk4::gdk::Key::Up || key == gtk4::gdk::Key::KP_Up;
            let count: i32 = if up { -1 } else { 1 };
            listbox.emit_by_name::<()>(
                "move-cursor",
                &[&gtk4::MovementStep::DisplayLines, &count, &false, &false],
            );
        }
        settle();
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_3a_each_sidebar_list_is_one_tab_stop() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let page = page();
    let queue = page.row(&ViewSource::Queue);

    assert!(queue.grab_focus());
    let forward = page.tab(gtk4::DirectionType::TabForward);
    assert!(!page.in_main_list(&forward), "Tab leaves the main list");
    assert!(
        forward.is_ancestor(page.sidebar.activity_slot.widget()),
        "the device section is the next stop"
    );
    assert!(page.in_issues(&page.tab(gtk4::DirectionType::TabForward)));
    assert!(queue.grab_focus());
    assert_eq!(
        page.tab(gtk4::DirectionType::TabBackward),
        page.before.clone().upcast::<gtk4::Widget>(),
        "Shift+Tab leaves the main list backwards"
    );

    for row in &page.issues {
        assert!(row.grab_focus());
        assert_eq!(
            page.tab(gtk4::DirectionType::TabForward),
            page.after.clone().upcast::<gtk4::Widget>(),
            "Tab leaves the issues list"
        );
        assert!(row.grab_focus());
        let backward = page.tab(gtk4::DirectionType::TabBackward);
        assert!(
            !page.in_issues(&backward),
            "Shift+Tab leaves the issues list"
        );
    }

    // Entering again lands on the row that marks the shown place.
    assert!(page.before.grab_focus());
    settle();
    assert_eq!(
        page.tab(gtk4::DirectionType::TabForward),
        page.row(&ViewSource::Library).upcast::<gtk4::Widget>()
    );
    assert_eq!(page.routed.get(), 0, "focus alone never navigates");
    page.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_3_arrows_reach_the_sidebar_add_buttons() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let page = page();
    let playlist_add = page
        .sidebar
        .shared
        .playlist_add_button
        .borrow()
        .clone()
        .expect("playlist add button");
    let smart_add = page
        .sidebar
        .shared
        .smart_add_button
        .borrow()
        .clone()
        .expect("smart playlist add button");
    let queue: gtk4::Widget = page.row(&ViewSource::Queue).upcast();
    let after_smart: gtk4::Widget = smart_add
        .ancestor(gtk4::ListBoxRow::static_type())
        .and_then(|header| header.next_sibling())
        .expect("a row below the smart header");

    assert!(queue.grab_focus());
    let down: [gtk4::Widget; 3] = [
        playlist_add.clone().upcast(),
        smart_add.clone().upcast(),
        after_smart,
    ];
    for expected in &down {
        page.arrow(gtk4::gdk::Key::Down);
        assert_eq!(&page.focus(), expected, "Down");
    }
    for expected in [&down[1], &down[0], &queue] {
        page.arrow(gtk4::gdk::Key::Up);
        assert_eq!(&page.focus(), expected, "Up");
    }
    // An add button is part of the list's stop: Tab leaves from it, too.
    assert!(playlist_add.grab_focus());
    let next = page.tab(gtk4::DirectionType::TabForward);
    assert!(!page.in_main_list(&next), "Tab leaves from an add button");
    assert!(queue.grab_focus());
    // The list's own cursor followed: a plain row-to-row arrow still works.
    page.arrow(gtk4::gdk::Key::Up);
    assert!(page.in_main_list(&page.focus()));
    assert_ne!(page.focus(), queue);
    assert_eq!(page.routed.get(), 0, "arrows never navigate");
    page.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_3_tab_enters_an_unmarked_sidebar_list_before_the_device_card() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let page = page();
    // The device page has no row of its own, so the list has no selection.
    *page.sidebar.shared.current_place.borrow_mut() = SidebarPlace::Device("pixel".into());
    crate::ui::sidebar::apply_marking(&page.sidebar.shared);
    assert!(page.sidebar.shared.listbox.selected_row().is_none());

    for round in ["first", "second"] {
        assert!(page.before.grab_focus());
        settle();
        let entered = page.tab(gtk4::DirectionType::TabForward);
        assert!(
            page.in_main_list(&entered),
            "{round} entry lands in the main list"
        );
        let next = page.tab(gtk4::DirectionType::TabForward);
        assert!(!page.in_main_list(&next), "{round} Tab leaves the list");
    }
    assert_eq!(page.routed.get(), 0, "focus alone never navigates");
    page.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_3_tab_still_enters_the_unmarked_list_after_a_rebuild_took_its_focused_row() {
    let _guard = crate::ui::test_main_context::lock_main_context();
    let page = page();
    *page.sidebar.shared.current_place.borrow_mut() = SidebarPlace::Device("pixel".into());
    crate::ui::sidebar::apply_marking(&page.sidebar.shared);
    assert!(page.row(&ViewSource::Queue).grab_focus());
    settle();

    page.sidebar.refresh("counts refresh");
    // No entry is named while GTK still has to move the removed row's focus:
    // that move would follow it into this list and select a row.
    assert!(page.sidebar.shared.listbox.focus_child().is_none());
    // GTK moves a removed row's focus with a later frame.
    let deadline = Instant::now() + REBUILD_SETTLE;
    while Instant::now() < deadline {
        settle();
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(page.before.grab_focus());
    settle();
    let entered = page.tab(gtk4::DirectionType::TabForward);
    assert!(page.in_main_list(&entered), "entry lands in the main list");
    assert_eq!(page.routed.get(), 0, "a refresh never navigates");
    page.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn acc_3_arrows_reach_the_add_buttons_with_lock_keys_and_the_keypad() {
    use gtk4::gdk::{Key, ModifierType};

    let _guard = crate::ui::test_main_context::lock_main_context();
    let page = page();
    let playlist_add: gtk4::Widget = page
        .sidebar
        .shared
        .playlist_add_button
        .borrow()
        .clone()
        .expect("playlist add button")
        .upcast();
    let queue: gtk4::Widget = page.row(&ViewSource::Queue).upcast();
    let num_lock = ModifierType::from_bits_retain(NUM_LOCK_BIT);

    for (down, up, modifiers) in [
        (Key::Down, Key::Up, ModifierType::LOCK_MASK),
        (Key::Down, Key::Up, num_lock),
        (Key::KP_Down, Key::KP_Up, ModifierType::empty()),
        (Key::KP_Down, Key::KP_Up, ModifierType::LOCK_MASK | num_lock),
    ] {
        assert!(queue.grab_focus());
        page.arrow_with(down, modifiers);
        assert_eq!(page.focus(), playlist_add, "{down:?} with {modifiers:?}");
        page.arrow_with(up, modifiers);
        assert_eq!(page.focus(), queue, "{up:?} with {modifiers:?}");
    }
    assert_eq!(page.routed.get(), 0, "arrows never navigate");
    page.window.close();
}
