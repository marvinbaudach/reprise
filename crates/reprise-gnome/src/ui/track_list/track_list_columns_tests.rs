use reprise_core::models::{MissingReason, Track};
use reprise_core::queries::QueueItemMetadata;
use std::cell::RefCell;
use std::rc::Rc;

use super::*;

fn track_metadata(id: i64, title: &str, album: &str, album_artist: &str) -> QueueItemMetadata {
    QueueItemMetadata::Track(Track {
        segment: None,
        id,
        path: format!("/music/{id}.flac"),
        title: title.into(),
        artist: album_artist.into(),
        album: album.into(),
        album_artist: album_artist.into(),
        year: None,
        track_no: None,
        genre: String::new(),
        duration_ms: 0,
        bitrate_kbps: None,
        rating: 0,
        play_count: 0,
        last_played_at: None,
        added_at: 0,
        file_mtime: 0,
        missing_since: None,
        missing_reason: None,
        untagged: false,
        file_size: 0,
        device: None,
        inode: None,
        playlist_position: None,
        is_ai: false,
    })
}

#[test]
fn cover_link_presentation_requires_an_album_and_names_the_target() {
    let album = cover_link_presentation(&track_metadata(7, "Blue", "Blue Album", "The Artist"));
    assert_eq!(album.accessible_label, "Go to album Blue Album");
    assert_eq!(
        album.target,
        Some(CoverAlbumTarget {
            track_id: 7,
            album: "Blue Album".into(),
            album_artist: "The Artist".into(),
        })
    );

    let untitled = cover_link_presentation(&track_metadata(8, "Loose Track", "  ", "Solo"));
    assert_eq!(untitled.accessible_label, "Loose Track");
    assert_eq!(untitled.target, None);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn browse_13_track_cover_is_an_album_link_only_with_an_unambiguous_target() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let cover = TrackCover::new();
    let slot = arm_cover_album_link(&cover);
    let activate: Rc<dyn Fn(CoverAlbumTarget)> = Rc::new(|_| {});

    bind_cover_album_link(
        &cover,
        &slot,
        cover_link_presentation(&track_metadata(7, "Blue", "Blue Album", "The Artist")),
        activate.clone(),
    );
    assert!(cover.is_focusable());
    assert_eq!(cover.accessible_role(), gtk4::AccessibleRole::Link);
    assert!(cover.has_css_class(crate::ui::link_activation::LINK_CLASS));
    assert_eq!(
        cover.cursor().and_then(|cursor| cursor.name()).as_deref(),
        Some("pointer")
    );
    assert!(gtk4::test_accessible_has_property(
        &cover,
        gtk4::AccessibleProperty::Label
    ));

    bind_cover_album_link(
        &cover,
        &slot,
        cover_link_presentation(&track_metadata(8, "Loose Track", "", "Solo")),
        activate,
    );
    assert!(!cover.is_focusable());
    // The role stays `Link` in both states by design. GTK refuses a role change
    // once the widget is realized, so the swap this test used to assert only
    // ever passed on an unrealized test widget while the real, realized cell
    // logged a `Gtk-CRITICAL` on every bind. Reachability — focusability,
    // styling, cursor and the armed target — is what actually distinguishes the
    // two states, and that is what the assertions above and below check.
    assert_eq!(cover.accessible_role(), gtk4::AccessibleRole::Link);
    assert!(!cover.has_css_class(crate::ui::link_activation::LINK_CLASS));
    assert!(cover.cursor().is_none());
    assert!(slot.borrow().is_none());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn recycled_cover_activation_uses_the_newly_bound_album_target() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let cover = TrackCover::new();
    let slot = arm_cover_album_link(&cover);
    let targets = Rc::new(RefCell::new(Vec::new()));
    let activate: Rc<dyn Fn(CoverAlbumTarget)> = {
        let targets = targets.clone();
        Rc::new(move |target| targets.borrow_mut().push(target))
    };

    bind_cover_album_link(
        &cover,
        &slot,
        cover_link_presentation(&track_metadata(1, "First", "First Album", "First Artist")),
        activate.clone(),
    );
    bind_cover_album_link(
        &cover,
        &slot,
        cover_link_presentation(&track_metadata(
            2,
            "Second",
            "Second Album",
            "Second Artist",
        )),
        activate,
    );

    let callback = slot.borrow().clone().expect("the rebound cover is armed");
    callback();
    assert_eq!(
        *targets.borrow(),
        vec![CoverAlbumTarget {
            track_id: 2,
            album: "Second Album".into(),
            album_artist: "Second Artist".into(),
        }]
    );

    clear_cover_album_link(&cover, &slot, "");
    assert!(
        slot.borrow().is_none(),
        "an unbound cell keeps no old target"
    );
    assert_eq!(cover.accessible_role(), gtk4::AccessibleRole::Link);
    assert!(!cover.has_css_class(crate::ui::link_activation::LINK_CLASS));
}

#[test]
fn ac_24_the_running_row_reads_neither_bass_signal() {
    // The EQ bars and the row colour are the whole marker (MOT-5, NAV-10b).
    for source in [
        include_str!("track_list_columns.rs"),
        include_str!("track_list_title_column.rs"),
    ] {
        assert!(!source.contains("row_wash"));
        assert!(!source.contains("kick"));
    }
}

#[test]
fn rating_sort_requires_query_reload_but_other_sorts_need_one_row() {
    assert_eq!(rating_refresh_for_sort("rating"), RatingRefresh::Query);
    assert_eq!(rating_refresh_for_sort("title"), RatingRefresh::Row);
}

#[test]
fn missing_track_explanation_distinguishes_unavailable_drive_from_missing_file() {
    assert_eq!(
        missing_track_explanation(Some(1_000_000_000), Some(MissingReason::Unmounted)),
        Some("On unavailable drive — returns when mounted".into())
    );
    let formatted = reprise_core::format::format_unix_timestamp(
        1_000_000_000,
        crate::ui::date_format::current(),
    );
    let missing = crate::ui::strings::missing_row_file_since(&formatted);
    for reason in [MissingReason::Deleted, MissingReason::Unknown] {
        assert_eq!(
            missing_track_explanation(Some(1_000_000_000), Some(reason)),
            Some(missing.clone())
        );
    }
    assert_eq!(missing_track_explanation(None, None), None);
}

#[test]
fn missing_title_css_uses_half_opacity() {
    let css = crate::ui::track_list_row_interaction::css();
    assert!(css.contains(".missing-track-title"));
    assert!(css.contains("opacity: 0.5"));
}

#[test]
fn row_cell_construction_never_uses_eager_tooltip_text() {
    for source in [
        include_str!("rating.rs"),
        include_str!("track_list_columns.rs"),
        include_str!("track_list_title_column.rs"),
    ] {
        assert!(
            !source.contains(".set_tooltip_text"),
            "row setup and bind paths must use demand-driven query-tooltip handlers"
        );
    }
}

// UX INST-10: the AI badge renders for AI-manipulated tracks and never on a
// plain one. The provenance flag is the only input — no gate sits in front
// of it, so a track the CLI produced is always marked.
#[test]
fn inst_10_ai_badge_shows_only_for_ai_tracks() {
    assert!(ai_badge_visible(true), "an AI track shows the badge");
    assert!(!ai_badge_visible(false), "a plain track shows no badge");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_the_table_never_overflows_its_viewport() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();

    for viewport_width in [700, 1_000, 1_600] {
        let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
        let columns = super::super::track_list_column_widths::test_columns(&view);
        for (column, width) in columns.iter().zip([41, 161, 201, 221, 65, 73, 89]) {
            column.column.set_fixed_width(width);
            column.column.set_expand(column.id == "title");
        }
        let widths_before = columns
            .iter()
            .map(|column| column.column.fixed_width())
            .collect::<Vec<_>>();
        let expands_before = columns
            .iter()
            .map(|column| column.column.expands())
            .collect::<Vec<_>>();
        super::super::track_list_column_widths::fit(&columns, viewport_width);
        assert_eq!(
            columns
                .iter()
                .map(|column| column.column.fixed_width())
                .collect::<Vec<_>>(),
            widths_before,
            "responsive fitting must preserve registry-owned widths"
        );
        assert_eq!(
            columns
                .iter()
                .map(|column| column.column.expands())
                .collect::<Vec<_>>(),
            expands_before,
            "responsive fitting must preserve the registry-owned filler"
        );
        let scrolled = gtk4::ScrolledWindow::builder()
            .width_request(viewport_width)
            .height_request(120)
            .child(&view)
            .build();
        let window = gtk4::Window::builder().child(&scrolled).build();
        window.present();
        while gtk4::glib::MainContext::default().iteration(false) {}

        let visible_width: i32 = columns
            .iter()
            .filter(|column| column.column.is_visible())
            .map(|column| column.column.fixed_width())
            .sum();
        assert!(visible_width <= viewport_width);
        assert_eq!(
            scrolled.hadjustment().upper(),
            scrolled.hadjustment().page_size()
        );
        let visible = |id| {
            columns
                .iter()
                .find(|column| column.id == id)
                .unwrap()
                .column
                .is_visible()
        };
        if viewport_width == 700 {
            assert!(visible("cover"));
            assert!(visible("title"));
            assert!(visible("artist"));
            assert!(!visible("rating"));
            assert!(!visible("year"));
            assert!(visible("duration_ms"));
            assert!(visible("album"));
        }
        if viewport_width == 1_600 {
            assert!(columns.iter().all(|column| column.column.is_visible()));
            let rating = columns.iter().find(|column| column.id == "rating").unwrap();
            let stars = gtk4::Label::new(Some("★★★★★"));
            assert!(
                rating.column.fixed_width() >= stars.measure(gtk4::Orientation::Horizontal, -1).1
            );
            for (id, widest_sample) in [("year", "2025"), ("duration_ms", "12:34")] {
                let column = columns.iter().find(|column| column.id == id).unwrap();
                let sample = gtk4::Label::new(Some(widest_sample));
                assert!(
                    column.column.fixed_width()
                        >= sample.measure(gtk4::Orientation::Horizontal, -1).1
                );
            }
        }
        window.close();
    }

    let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
    let columns = super::super::track_list_column_widths::test_columns(&view);
    let registry = crate::ui::table_columns::registry::ColumnRegistry::new(
        &view,
        Rc::new(crate::test_db::open().unwrap()),
        crate::ui::table_columns::registry::TableKeys {
            layout: reprise_core::library::settings::COLUMN_LAYOUT_KEY,
            widths: reprise_core::library::settings::COLUMN_WIDTHS_KEY,
        },
        columns
            .iter()
            .map(|column| {
                let id = reprise_view::columns::ColumnId::from_sort_field(column.id)
                    .or_else(|| reprise_view::columns::ColumnId::parse(column.id))
                    .unwrap();
                (id, column.column.clone())
            })
            .collect(),
    );
    super::super::track_list_column_widths::fit(&columns, 1_600);
    let album = columns.iter().find(|column| column.id == "album").unwrap();
    let hidden_album = reprise_view::columns::layout::set_visible(
        &registry.layout(),
        reprise_view::columns::ColumnId::Album,
        false,
    );
    registry.apply(&hidden_album);
    super::super::track_list_column_widths::fit(&columns, 700);
    super::super::track_list_column_widths::fit(&columns, 1_600);
    assert!(
        !album.column.is_visible(),
        "a registry-hidden column must stay hidden when the viewport changes"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_the_viewport_page_size_drives_responsive_fitting() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
    let columns = super::super::track_list_column_widths::test_columns(&view);
    for (column, width) in columns.iter().zip([41, 161, 201, 221, 65, 73, 89]) {
        column.column.set_fixed_width(width);
    }
    super::super::track_list_column_widths::install(&view, &Rc::default());
    let scrolled = gtk4::ScrolledWindow::builder()
        .width_request(1_000)
        .height_request(120)
        .child(&view)
        .build();
    let window = gtk4::Window::builder().child(&scrolled).build();
    window.present();
    gtk4::glib::MainContext::default().block_on(gtk4::glib::timeout_future(
        std::time::Duration::from_millis(20),
    ));
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(columns.iter().all(|column| column.column.is_visible()));

    scrolled.set_width_request(700);
    window.set_size_request(700, 120);
    gtk4::glib::MainContext::default().block_on(gtk4::glib::timeout_future(
        std::time::Duration::from_millis(20),
    ));
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(
        columns.iter().any(|column| !column.column.is_visible()),
        "a narrowed real viewport must refit immediately; page_size={}",
        scrolled.hadjustment().page_size()
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_an_unmapped_table_disconnects_viewport_fitting() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
    let columns = super::super::track_list_column_widths::test_columns(&view);
    super::super::track_list_column_widths::install(&view, &Rc::default());
    let scrolled = gtk4::ScrolledWindow::builder()
        .width_request(1_600)
        .height_request(120)
        .child(&view)
        .build();
    let window = gtk4::Window::builder().child(&scrolled).build();
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(columns.iter().all(|column| column.column.is_visible()));

    window.set_child(None::<&gtk4::Widget>);
    while gtk4::glib::MainContext::default().iteration(false) {}
    scrolled.hadjustment().set_page_size(700.0);
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(
        columns.iter().all(|column| column.column.is_visible()),
        "an outlived viewport adjustment must not refit an unmapped table"
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn play_17_the_playing_row_is_one_highlight() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let cell = Rc::new(RefCell::new(None));
    let factory = gtk4::SignalListItemFactory::new();
    factory.connect_setup({
        let cell = cell.clone();
        move |_, object| {
            let item = object.downcast_ref::<gtk4::ListItem>().unwrap();
            let label = gtk4::Label::new(Some("Track"));
            super::super::track_list_row_interaction::expand_to_cell(&label);
            item.set_child(Some(&label));
            cell.replace(Some(label));
        }
    });
    let model = gtk4::StringList::new(&["Track"]);
    let selection = gtk4::NoSelection::new(Some(model));
    let view = gtk4::ColumnView::new(Some(selection));
    view.append_column(&gtk4::ColumnViewColumn::new(Some("Title"), Some(factory)));
    let scrolled = gtk4::ScrolledWindow::builder()
        .width_request(320)
        .height_request(120)
        .child(&view)
        .build();
    let window = gtk4::Window::builder().child(&scrolled).build();
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}

    let cell = cell.borrow().clone().expect("the row cell is realised");
    let row = enclosing_row(&cell).expect("the cell belongs to a GTK row");
    toggle_now_playing_cell(&cell, true, true);
    toggle_class(&row, NOW_PLAYING_ROW_CLASS, true);
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(cell.has_css_class(NOW_PLAYING_CLASS));
    assert!(row.has_css_class(NOW_PLAYING_ROW_CLASS));
    let css = super::super::track_list_row_interaction::css();
    let parse_errors = crate::ui::style::css_parse_errors(&css);
    assert!(
        parse_errors.is_empty(),
        "playing-row CSS must parse: {parse_errors:?}"
    );
    assert!(css.contains("row.now-playing-row"));
    assert!(css.contains("background-color: @reprise_now_playing_tint"));
    assert!(
        !css.contains(".reprise-track-cell.now-playing"),
        "individual cells must carry no background rule"
    );

    toggle_now_playing_cell(&cell, false, true);
    toggle_class(&row, NOW_PLAYING_ROW_CLASS, false);
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(!cell.has_css_class(NOW_PLAYING_CLASS));
    assert!(!cell.has_css_class(NOW_PLAYING_LEADING_CLASS));
    assert!(!row.has_css_class(NOW_PLAYING_ROW_CLASS));
    window.set_child(None::<&gtk4::Widget>);
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn play_17_an_episode_row_has_one_episode_aware_highlight() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
    let conn = Rc::new(crate::test_db::open().unwrap());
    crate::test_db::connection(&conn)
        .execute_batch(
            "INSERT INTO podcast_subscriptions
             (id, kind, feed_url, title, added_at)
             VALUES (1, 'rss', 'https://example.test/feed', 'Systems Weekly', 0);
             INSERT INTO podcast_episodes
             (id, subscription_id, guid, title, audio_url, duration_secs, first_seen_at)
             VALUES
             (7, 1, 'episode-seven', 'Episode Seven',
              'https://example.test/seven.mp3', 90, 0);",
        )
        .unwrap();
    let queue = super::super::queue_sections::compose(
        Some(reprise_core::up_next::QueueItem::Episode(7)),
        &[],
        &[],
        None,
    );
    let track_list = super::super::TrackList::new(
        conn,
        Box::new(|_, _, _, _| {}),
        |_, _, _, _| {},
        move || queue.clone(),
        crate::ui::cover_download_worker::setup_for_test(),
    );
    track_list.set_source(reprise_core::view_source::ViewSource::Queue);
    let window = gtk4::Window::builder()
        .default_width(1_200)
        .default_height(320)
        .child(track_list.widget())
        .build();
    window.present();
    assert!(crate::ui::test_settle::settle_until(
        crate::ui::test_settle::DISPLAY_TEST_TIMEOUT,
        || track_list.shared.model.n_items() == 1
    ));

    track_list.shared.model.invalidate_cached_metadata(0, 1);
    track_list.set_playing_episode(Some(crate::ui::podcasts::EpisodeMark::new(7, true)));
    while gtk4::glib::MainContext::default().iteration(false) {}

    let widgets = std::iter::successors(
        track_list.shared.column_view.first_child(),
        gtk4::prelude::WidgetExt::next_sibling,
    )
    .flat_map(|root| {
        let mut found = Vec::new();
        let mut pending = vec![root];
        while let Some(widget) = pending.pop() {
            let mut child = widget.first_child();
            while let Some(current) = child {
                pending.push(current.clone());
                child = current.next_sibling();
            }
            found.push(widget);
        }
        found
    })
    .collect::<Vec<_>>();
    let marked_cells = widgets
        .iter()
        .filter(|widget| widget.has_css_class(NOW_PLAYING_CLASS))
        .collect::<Vec<_>>();
    assert!(
        marked_cells.len() >= 3,
        "the precondition needs several independently bound episode cells; got {}",
        marked_cells.len()
    );
    let row = enclosing_row(marked_cells[0]).expect("the marked episode cell belongs to a row");
    assert!(
        row.has_css_class(NOW_PLAYING_ROW_CLASS),
        "the episode-aware shared playback state must decide the row highlight"
    );

    window.set_child(None::<&gtk4::Widget>);
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_6_remapping_does_not_freeze_a_responsive_collapse() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
    let columns = super::super::track_list_column_widths::test_columns(&view);
    super::super::track_list_column_widths::install(&view, &Rc::default());
    let scrolled = gtk4::ScrolledWindow::builder()
        .width_request(700)
        .height_request(120)
        .child(&view)
        .build();
    let window = gtk4::Window::builder().child(&scrolled).build();
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(columns.iter().any(|column| !column.column.is_visible()));

    window.set_child(None::<&gtk4::Widget>);
    window.close();
    while gtk4::glib::MainContext::default().iteration(false) {}
    scrolled.set_width_request(-1);
    let wide_window = gtk4::Window::builder()
        .width_request(1_600)
        .height_request(120)
        .child(&scrolled)
        .build();
    wide_window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}

    assert!(
        columns.iter().all(|column| column.column.is_visible()),
        "a remap while narrow must not make responsive hiding permanent; view width={}, hidden={:?}",
        view.width(),
        columns
            .iter()
            .filter(|column| !column.column.is_visible())
            .map(|column| column.id)
            .collect::<Vec<_>>()
    );
    wide_window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn hiding_an_auto_collapsed_column_survives_widening() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let view = gtk4::ColumnView::new(None::<gtk4::SelectionModel>);
    let columns = super::super::track_list_column_widths::test_columns(&view);
    let registry = crate::ui::table_columns::registry::ColumnRegistry::new(
        &view,
        Rc::new(crate::test_db::open().unwrap()),
        crate::ui::table_columns::registry::TableKeys {
            layout: "test.collapsed-visibility.layout",
            widths: "test.collapsed-visibility.widths",
        },
        columns
            .iter()
            .map(|column| {
                let id = reprise_view::columns::ColumnId::from_sort_field(column.id)
                    .or_else(|| reprise_view::columns::ColumnId::parse(column.id))
                    .unwrap();
                (id, column.column.clone())
            })
            .collect(),
    );
    let rating = columns.iter().find(|column| column.id == "rating").unwrap();

    super::super::track_list_column_widths::fit(&columns, 700);
    assert!(
        !rating.column.is_visible(),
        "the narrow viewport must auto-collapse Rating before the preference changes"
    );

    crate::ui::table_columns::EditorModel::set_visible(
        registry.as_ref(),
        reprise_view::columns::ColumnId::Rating.as_str(),
        false,
    );
    super::super::track_list_column_widths::fit(&columns, 1_600);

    assert!(
        !rating.column.is_visible(),
        "a user-hidden Rating column must not return when the viewport widens"
    );
}
