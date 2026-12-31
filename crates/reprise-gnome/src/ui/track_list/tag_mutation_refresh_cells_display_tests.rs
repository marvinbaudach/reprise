use super::super::ReloadEmit;
use super::*;
use crate::ui::column_layout::ColumnId;
use gtk4::glib::translate::IntoGlib;
use gtk4::subclass::prelude::ObjectSubclassIsExt;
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

/// The display-test screen is narrower than the fixture's default width, so the
/// table starts folded (STYLE-6). This is wide enough for every column to be on
/// screen.
fn unfold_the_table(fixture: &Fixture) {
    let table = fixture.track_list.widget();
    fixture.window.set_size_request(1_300, 320);
    crate::ui::test_settle::settle_until(crate::ui::test_settle::DISPLAY_TEST_TIMEOUT, || {
        table.width() > crate::ui::track_list::responsive_columns::FOLD_BREAKPOINT_WIDTH
    });
    crate::ui::test_settle::settle_for(Duration::from_millis(100));
    // Unfolding puts the list back to its top.
    fixture.track_list.shared.column_view.scroll_to(
        ANCHOR_ROW,
        None,
        gtk4::ListScrollFlags::FOCUS,
        None,
    );
    crate::ui::test_settle::settle_until(crate::ui::test_settle::DISPLAY_TEST_TIMEOUT, || {
        fixture.adjustment.value() > 0.0
    });
}

fn scroll_to_rating_column(fixture: &Fixture) {
    set_column_visible(fixture, ColumnId::Rating, true);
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

/// Changes the layout the way the column editor does, so the width policy
/// respects it.
fn set_column_visible(fixture: &Fixture, id: ColumnId, visible: bool) {
    let registry = &fixture.track_list.column_registry;
    let mut layout = registry.layout();
    if visible {
        layout.visible.insert(id);
    } else {
        layout.visible.remove(&id);
    }
    registry.apply(&layout);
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
    let cover_dir = tempfile::tempdir().unwrap();
    let fixture = scrolled_library_with_anchor_path(Some(cover_dir.path()));
    let track = edited_track(&fixture);
    let track_path = std::path::Path::new(&track.path);
    std::fs::write(
        cover_dir.path().join("cover.png"),
        [
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x08,
            0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x72, 0x9c,
            0x52, 0x67, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ],
    )
    .unwrap();
    assert!(reprise_core::cover::thumbnail_for_track(
        track_path,
        reprise_core::cover::ThumbnailSize::List,
    )
    .is_some());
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
    assert_eq!(
        fixture
            .track_list
            .shared
            .model
            .track_at(ANCHOR_ROW)
            .expect("the edited row remains loaded")
            .path,
        track.path
    );
    for _ in 0..20 {
        let is_fixture_image = cover
            .imp()
            .paintable
            .borrow()
            .as_ref()
            .is_some_and(|paintable| paintable.intrinsic_width() == 1);
        if is_fixture_image {
            break;
        }
        crate::ui::test_settle::settle_for(Duration::from_millis(100));
    }
    let paintable = cover
        .imp()
        .paintable
        .borrow()
        .clone()
        .expect("the cover cell has a paintable");
    assert_eq!(
        paintable.intrinsic_width(),
        1,
        "the metadata refresh loads the fixture image instead of the placeholder"
    );
    assert_eq!(
        crate::ui::test_accessible_label::accessible_label_mismatch(
            &cover,
            &crate::ui::strings::formatted(
                crate::ui::strings::GO_TO_ALBUM_NAMED,
                &[("album", album)],
            ),
        ),
        None,
        "the cover exposes its edited album in the accessible label"
    );
    activate_cover_link(&cover);
    assert_eq!(
        target.borrow().as_ref(),
        Some(&(track.id, album.to_owned(), album_artist.to_owned()))
    );
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_metadata_revealed_genre_column_uses_the_current_model_item() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let fixture = scrolled_library();
    unfold_the_table(&fixture);
    let track = edited_track(&fixture);
    set_column_visible(&fixture, ColumnId::Genre, false);
    crate::test_db::connection(&fixture.track_list.shared.conn)
        .execute(
            "UPDATE tracks SET genre = 'Edited Genre' WHERE id = ?1",
            [track.id],
        )
        .unwrap();

    let receipt = delta_save_refresh(&fixture);
    settle_after_reload(&fixture, &receipt);
    set_column_visible(&fixture, ColumnId::Genre, true);
    crate::ui::test_settle::settle_for(Duration::from_millis(200));

    assert!(visible_labels(&fixture)
        .iter()
        .any(|label| label == "Edited Genre"));
    fixture.window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn tag_1_metadata_rating_refreshes_its_track_title() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let fixture = scrolled_library();
    unfold_the_table(&fixture);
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
    let mut edited_stars = None;
    walk_widgets(
        fixture.track_list.shared.column_view.upcast_ref(),
        &mut |widget| {
            if let Some(rating) =
                widget.downcast_ref::<crate::ui::track_list::rating::RatingWidget>()
            {
                let stars = rating.imp().stars.borrow().clone();
                let filled = stars
                    .iter()
                    .filter(|(_, label)| label.text() == "★")
                    .count();
                if rating.track_title().as_deref() == Some(edited_title.as_str()) {
                    edited_stars = Some(filled);
                    assert_eq!(
                        crate::ui::test_accessible_label::accessible_label_mismatch(
                            &stars[0].0,
                            &crate::ui::strings::rate_track_n_stars(&edited_title, 1),
                        ),
                        None
                    );
                }
            }
        },
    );
    assert_eq!(
        edited_stars,
        Some(5),
        "the edited track shows five filled stars"
    );
    fixture.window.close();
}
