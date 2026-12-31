//! `PLAY-2` / `BROWSE-13`: a real pointer double-click on a track-list cover.
//!
//! The pointer goes through the X server, so the cover's link gesture and the
//! row's own activation gesture compete exactly as they do for a user.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk4::prelude::*;

use crate::ui::test_settle::{settle_for, settle_until};
use crate::ui::test_x11_window::{x11_window_id, xdotool, TestWindowManager};
use crate::ui::track_cover::TrackCover;
use crate::ui::track_list::queue_sections::QueueViewModel;
use crate::ui::track_list::TrackList;

const LOOSE_TRACK: &str = "Loose Track";
const ALBUM_TRACK: &str = "Album Track";
/// Longer than GTK's 400 ms double-click time, so two gestures never merge.
const BETWEEN_CLICKS: Duration = Duration::from_millis(900);
const REACTION: Duration = Duration::from_secs(2);

struct Harness {
    window: gtk4::Window,
    track_list: Rc<TrackList>,
    played: Rc<RefCell<Vec<String>>>,
    opened_albums: Rc<RefCell<Vec<String>>>,
    _window_manager: TestWindowManager,
}

impl Harness {
    fn new() -> Self {
        let window_manager = TestWindowManager::start();
        gtk4::init().unwrap();
        crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
        let conn = crate::test_db::open().unwrap();
        for (id, title, album) in [(1, LOOSE_TRACK, ""), (2, ALBUM_TRACK, "The Album")] {
            crate::test_db::connection(&conn)
                .execute(
                    "INSERT INTO tracks (id, path, title, artist, album, added_at) \
                     VALUES (?1, ?2, ?3, 'Artist', ?4, 0)",
                    (id, format!("/cover-click/{id}.flac"), title, album),
                )
                .unwrap();
        }
        let played = Rc::new(RefCell::new(Vec::new()));
        let played_by_list = played.clone();
        let track_list = Rc::new(TrackList::new(
            Rc::new(conn),
            Box::new(move |track, _, _, _| played_by_list.borrow_mut().push(track.title.clone())),
            |_, _, _, _| {},
            QueueViewModel::default,
            crate::ui::cover_download_worker::setup_for_test(),
        ));
        let opened_albums = Rc::new(RefCell::new(Vec::new()));
        let opened_by_list = opened_albums.clone();
        track_list.set_on_go_to_album(move |_, album, _| opened_by_list.borrow_mut().push(album));
        let window = gtk4::Window::builder()
            .default_width(620)
            .default_height(440)
            .child(track_list.widget())
            .build();
        window.present();
        crate::ui::source_context_surface::settle_layout();
        Self {
            window,
            track_list,
            played,
            opened_albums,
            _window_manager: window_manager,
        }
    }

    fn title_cell(&self, title: &str) -> gtk4::Widget {
        descendants(self.track_list.shared.column_view.upcast_ref())
            .into_iter()
            .find(|widget| {
                widget.is_mapped()
                    && widget
                        .downcast_ref::<gtk4::Label>()
                        .is_some_and(|label| label.text() == title)
            })
            .unwrap_or_else(|| panic!("no visible title cell for {title}"))
    }

    fn center(&self, widget: &gtk4::Widget) -> gtk4::graphene::Point {
        widget
            .compute_bounds(&self.window)
            .expect("the cell is laid out in the window")
            .center()
    }

    /// The cover in the row whose title cell reads `title`.
    fn cover(&self, title: &str) -> gtk4::Widget {
        let row_y = self.center(&self.title_cell(title)).y();
        descendants(self.track_list.shared.column_view.upcast_ref())
            .into_iter()
            .filter(|widget| widget.is_mapped() && widget.is::<TrackCover>())
            .min_by(|left, right| {
                let distance = |widget| (self.center(widget).y() - row_y).abs();
                distance(left).total_cmp(&distance(right))
            })
            .unwrap_or_else(|| panic!("no visible cover for {title}"))
    }

    fn click(&self, widget: &gtk4::Widget, count: &str) {
        settle_for(BETWEEN_CLICKS);
        let center = self.center(widget);
        xdotool(&[
            "mousemove",
            "--window",
            &x11_window_id(&self.window),
            &center.x().round().to_string(),
            &center.y().round().to_string(),
            "click",
            "--repeat",
            count,
            "--delay",
            "80",
            "1",
        ]);
    }

    fn plays(&self, title: &str) -> bool {
        settle_until(REACTION, || {
            self.played.borrow().iter().any(|played| played == title)
        })
    }
}

fn descendants(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.push(widget.clone());
        found.extend(descendants(&widget));
        child = widget.next_sibling();
    }
    found
}

/// The gesture `link_activation::arm` installs: primary button, bubble phase.
fn link_gesture(cover: &gtk4::Widget) -> gtk4::GestureClick {
    let gestures = cover
        .observe_controllers()
        .iter::<gtk4::glib::Object>()
        .filter_map(|controller| controller.ok()?.downcast::<gtk4::GestureClick>().ok())
        .filter(|gesture| {
            gesture.button() == gtk4::gdk::BUTTON_PRIMARY
                && gesture.propagation_phase() == gtk4::PropagationPhase::Bubble
        })
        .collect::<Vec<_>>();
    assert_eq!(gestures.len(), 1, "exactly the link gesture must match");
    gestures[0].clone()
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn play_2_double_clicking_the_cover_of_a_track_without_an_album_plays_it() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new();

    // Control: the same row plays from its title cell.
    harness.click(&harness.title_cell(LOOSE_TRACK), "2");
    assert!(
        harness.plays(LOOSE_TRACK),
        "control: a double-click on the title cell must play the row"
    );
    // Control: the pointer lands on covers, and a real album link still opens.
    harness.click(&harness.cover(ALBUM_TRACK), "1");
    assert!(
        settle_until(REACTION, || !harness.opened_albums.borrow().is_empty()),
        "control: a click on the cover of an album track must open the album"
    );
    harness.played.borrow_mut().clear();

    harness.click(&harness.cover(LOOSE_TRACK), "2");

    assert!(
        harness.plays(LOOSE_TRACK),
        "a double-click on the cover of a track without an album played nothing"
    );
    harness.window.close();
}

/// Control for the cause: with the link gesture taken off that one cover, the
/// identical double-click plays the row.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn play_2_control_the_same_cover_plays_without_its_link_gesture() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let harness = Harness::new();
    let cover = harness.cover(LOOSE_TRACK);
    cover.remove_controller(&link_gesture(&cover));

    harness.click(&cover, "2");

    assert!(
        harness.plays(LOOSE_TRACK),
        "without the link gesture the cover must behave like the rest of the row"
    );
    harness.window.close();
}
