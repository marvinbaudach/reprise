use super::super::ReloadEmit;
use super::*;
use gtk4::glib::translate::IntoGlib;
use std::cell::RefCell;
use std::rc::Rc;

fn edited_track(fixture: &Fixture) -> reprise_core::models::Track {
    fixture
        .track_list
        .shared
        .model
        .track_at(ANCHOR_ROW)
        .expect("the anchor row must be a track")
}

fn walk_widgets(root: &gtk4::Widget, visit: &mut impl FnMut(&gtk4::Widget)) {
    visit(root);
    let mut child = root.first_child();
    while let Some(widget) = child {
        walk_widgets(&widget, visit);
        child = widget.next_sibling();
    }
}

fn realized_cover_for_title(
    fixture: &Fixture,
    title: &str,
) -> Option<crate::ui::track_cover::TrackCover> {
    let viewport = fixture
        .track_list
        .shared
        .column_view
        .upcast_ref::<gtk4::Widget>();
    let mut row_y = None;
    walk_widgets(viewport, &mut |widget| {
        if row_y.is_none()
            && widget
                .downcast_ref::<gtk4::Label>()
                .is_some_and(|label| label.text() == title)
        {
            row_y = widget.compute_bounds(viewport).map(|bounds| bounds.y());
        }
    });
    let row_y = row_y?;
    let mut result = None;
    walk_widgets(viewport, &mut |widget| {
        if result.is_none()
            && widget.is::<crate::ui::track_cover::TrackCover>()
            && widget
                .compute_bounds(viewport)
                .is_some_and(|bounds| (bounds.y() - row_y).abs() < 1.0)
        {
            result = widget
                .clone()
                .downcast::<crate::ui::track_cover::TrackCover>()
                .ok();
        }
    });
    result
}

fn activate_cover_link(cover: &crate::ui::track_cover::TrackCover) {
    let controllers = cover.observe_controllers();
    for index in 0..controllers.n_items() {
        if let Some(controller) = controllers
            .item(index)
            .and_downcast::<gtk4::EventControllerKey>()
        {
            controller.emit_by_name::<bool>(
                "key-pressed",
                &[
                    &gtk4::gdk::Key::Return.into_glib(),
                    &0u32,
                    &gtk4::gdk::ModifierType::empty(),
                ],
            );
            return;
        }
    }
    panic!("cover link must have a keyboard activation controller");
}

fn realized_rating_titles(fixture: &Fixture) -> Vec<String> {
    let mut titles = Vec::new();
    walk_widgets(
        fixture.track_list.shared.column_view.upcast_ref(),
        &mut |widget| {
            if let Some(rating) =
                widget.downcast_ref::<crate::ui::track_list::rating::RatingWidget>()
            {
                if let Some(title) = rating.track_title() {
                    titles.push(title);
                }
            }
        },
    );
    titles
}

fn scroll_to_rating_column(fixture: &Fixture) {
    let columns = fixture.track_list.shared.column_view.columns();
    for index in 0..columns.n_items() {
        if let Some(column) = columns.item(index).and_downcast::<gtk4::ColumnViewColumn>() {
            if column.id().as_deref() == Some("rating") {
                column.set_visible(true);
            }
        }
    }
    let mut widget = fixture
        .track_list
        .shared
        .column_view
        .clone()
        .upcast::<gtk4::Widget>();
    while let Some(parent) = widget.parent() {
        if let Ok(scroller) = parent.clone().downcast::<gtk4::ScrolledWindow>() {
            let adjustment = scroller.hadjustment();
            adjustment.set_value(adjustment.upper());
            crate::ui::test_settle::settle_for(Duration::from_millis(200));
            return;
        }
        widget = parent;
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_metadata_title_refreshes_the_realized_title_cell() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let fixture = scrolled_library();
    let track = edited_track(&fixture);
    let edited_title = format!("{} edited", track.title);
    crate::test_db::connection(&fixture.track_list.shared.conn)
        .execute(
            "UPDATE tracks SET title = ?1 WHERE id = ?2",
            (&edited_title, track.id),
        )
        .unwrap();

    let receipt = delta_save_refresh(&fixture);
    settle_after_reload(&fixture, &receipt);
    assert_eq!(
        receipt.get().expect("reload receipt").emit,
        ReloadEmit::Metadata
    );
    assert!(visible_labels(&fixture)
        .iter()
        .any(|label| label == &edited_title));

    fixture.track_list.shared.reapply_now_playing_markers();
    assert!(visible_labels(&fixture)
        .iter()
        .any(|label| label == &edited_title));
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_metadata_cover_refreshes_the_album_link_payload() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let fixture = scrolled_library();
    let track = edited_track(&fixture);
    let album = "Edited Album";
    let album_artist = "Edited Album Artist";
    crate::test_db::connection(&fixture.track_list.shared.conn)
        .execute(
            "UPDATE tracks SET album = ?1, album_artist = ?2 WHERE id = ?3",
            (album, album_artist, track.id),
        )
        .unwrap();
    let target = Rc::new(RefCell::new(None));
    let target_for_callback = target.clone();
    *fixture.track_list.shared.on_go_to_album.borrow_mut() =
        Some(Rc::new(move |track_id, album, album_artist| {
            *target_for_callback.borrow_mut() = Some((track_id, album, album_artist));
        }));

    let receipt = delta_save_refresh(&fixture);
    settle_after_reload(&fixture, &receipt);
    assert_eq!(
        receipt.get().expect("reload receipt").emit,
        ReloadEmit::Metadata
    );
    // Cover cells are realized even when the Album text column is clipped.
    let cover = realized_cover_for_title(&fixture, &track.title)
        .expect("the anchor row cover cell must be realized");
    assert!(cover.is_mapped(), "the target cover cell must be mapped");
    activate_cover_link(&cover);
    assert_eq!(
        target.borrow().as_ref(),
        Some(&(track.id, album.to_owned(), album_artist.to_owned()))
    );
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_metadata_rating_refreshes_its_track_title() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let fixture = scrolled_library();
    scroll_to_rating_column(&fixture);
    let track = edited_track(&fixture);
    let edited_title = format!("{} edited", track.title);
    crate::test_db::connection(&fixture.track_list.shared.conn)
        .execute(
            "UPDATE tracks SET title = ?1, rating = 5 WHERE id = ?2",
            (&edited_title, track.id),
        )
        .unwrap();

    let receipt = delta_save_refresh(&fixture);
    settle_after_reload(&fixture, &receipt);
    assert_eq!(
        receipt.get().expect("reload receipt").emit,
        ReloadEmit::Metadata
    );
    assert!(realized_rating_titles(&fixture).contains(&edited_title));
    fixture.window.close();
}
