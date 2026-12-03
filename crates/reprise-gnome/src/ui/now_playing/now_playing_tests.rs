use super::*;

use libadwaita::prelude::AdwApplicationWindowExt;
use std::time::Duration;

fn wait_for_layout(milliseconds: u64) {
    crate::ui::test_settle::settle_for(Duration::from_millis(milliseconds));
}

fn context_window(ids: &[i64]) -> Rc<dyn crate::ui::track_list::queue_sections::ContextWindow> {
    Rc::new(ids.to_vec())
}

pub(in crate::ui::now_playing) fn loaded_track() -> NowPlaying {
    NowPlaying {
        id: 7,
        title: "Loaded title".into(),
        artist: "Loaded artist".into(),
        album: "Loaded album".into(),
        album_artist: "Loaded artist".into(),
        genre: "Test".into(),
        artist_mbid: None,
        art_url: None,
        duration_ms: 180_000,
        path: "/tmp/loaded.mp3".into(),
    }
}

pub(super) fn test_widgets(content: &impl IsA<gtk4::Widget>, visible: bool) -> PanelWidgets {
    let conn = crate::test_db::open().unwrap();
    let cover_loader = CoverLoader::new(crate::ui::cover_download_worker::setup_for_test());
    build_widgets(content, visible, &Rc::new(conn), &cover_loader)
}

fn test_widgets_for_session(
    content: &impl IsA<gtk4::Widget>,
    visible: bool,
    session: &Rc<TabSession>,
) -> PanelWidgets {
    let conn = crate::test_db::open().unwrap();
    let cover_loader = CoverLoader::new(crate::ui::cover_download_worker::setup_for_test());
    build_widgets_for_session(content, visible, session, &Rc::new(conn), &cover_loader)
}

#[test]
fn loaded_track_presentation_is_identical_while_playing_or_paused() {
    let track = loaded_track();
    let playing = panel_presentation(Some(&track), PlaybackState::Playing);
    let paused = panel_presentation(Some(&track), PlaybackState::Paused);

    assert_eq!(playing, paused);
    assert_eq!(playing.title, "Loaded title");
    assert_eq!(playing.subtitle, "Loaded artist · Loaded album");
    assert!(!playing.idle);
}

#[test]
fn no_loaded_track_uses_the_idle_presentation() {
    let presentation = panel_presentation(None, PlaybackState::Stopped);

    assert_eq!(presentation.title, "Nothing playing");
    assert_eq!(presentation.subtitle, "");
    assert!(presentation.idle);
}

#[test]
fn npp_12_panel_defaults_hidden_and_visibility_round_trips() {
    let conn = crate::test_db::open().unwrap();
    assert!(!reprise_core::library::settings::get_info_panel_visible(
        &conn
    ));
    reprise_core::library::settings::set_info_panel_visible(&conn, true).unwrap();
    assert!(reprise_core::library::settings::get_info_panel_visible(
        &conn
    ));
    reprise_core::library::settings::set_info_panel_visible(&conn, false).unwrap();
    assert!(!reprise_core::library::settings::get_info_panel_visible(
        &conn
    ));
}

#[test]
fn que_6_closed_panel_does_not_render() {
    assert!(!should_render_up_next(false, PanelTab::UpNext));
    assert!(!should_render_up_next(true, PanelTab::Lyrics));
    assert!(should_render_up_next(true, PanelTab::UpNext));
}

#[test]
fn now_playing_panel_has_the_fixed_npp_width() {
    assert_eq!(PANEL_WIDTH, 300);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_1_panel_remains_300_px_when_text_is_scaled() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let settings = gtk4::Settings::default().unwrap();
    let previous_dpi = settings.property::<i32>("gtk-xft-dpi");
    settings.set_property("gtk-xft-dpi", 144 * 1024);

    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingScaledWidthTest");
    panel.retain_for_window(&window);
    panel.widgets.column.set_visible(true);
    window.set_default_size(1200, 800);
    window.present();
    wait_for_layout(100);

    let width_unit = panel.widgets.column.widget().sidebar_width_unit();
    let allocated_width = panel.widgets.stage.width();
    window.close();
    settings.set_property("gtk-xft-dpi", previous_dpi);

    assert_eq!(
        width_unit,
        adw::LengthUnit::Px,
        "the NPP-1 width is a pixel contract, not a text-scaled sp value"
    );
    assert_eq!(
        allocated_width, PANEL_WIDTH,
        "enlarged text must not widen and partially clip the Now Playing panel"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_1_full_size_cover_cannot_resize_the_fixed_sidebar() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingCoverWidthTest");
    panel.retain_for_window(&window);
    window.set_default_size(1200, 800);
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}

    let placeholder_width = panel.widgets.stage.width();
    let bytes = gtk4::glib::Bytes::from_owned(vec![0x80_u8; 1024 * 768 * 4]);
    let texture = gtk4::gdk::MemoryTexture::new(
        1024,
        768,
        gtk4::gdk::MemoryFormat::R8g8b8a8,
        &bytes,
        1024 * 4,
    );
    panel.widgets.cover.set_paintable(Some(&texture));
    while gtk4::glib::MainContext::default().iteration(false) {}

    assert_eq!(
        placeholder_width, PANEL_WIDTH,
        "the placeholder must begin at the fixed sidebar width"
    );
    assert_eq!(
        panel.widgets.stage.width(),
        PANEL_WIDTH,
        "a decoded cover's intrinsic dimensions must not widen the sidebar"
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_1_long_queue_source_cannot_resize_the_fixed_sidebar() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingSourceWidthTest");
    panel.retain_for_window(&window);
    crate::test_db::connection(&panel.conn)
        .execute(
            "INSERT INTO tracks (id,path,title,artist,album,duration_ms,added_at) \
             VALUES (1,'/source-width.flac','Track','Artist','Album',180000,0)",
            [],
        )
        .unwrap();
    window.set_default_size(1200, 800);
    window.present();

    let short =
        crate::ui::track_list::queue_sections::compose(None, &[], &[1], Some("Popular Monster"));
    panel.set_up_next_model(&short, &context_window(&[1]));
    wait_for_layout(100);
    let short_width = panel.widgets.stage.width();

    let long = crate::ui::track_list::queue_sections::compose(
        None,
        &[],
        &[1],
        Some("I Feel The Everblack Festering Within Me"),
    );
    panel.set_up_next_model(&long, &context_window(&[1]));
    wait_for_layout(100);

    let expected_header = "Playing from I Feel The Everblack Festering Within Me · 1 track";
    assert!(
        widget_tree(panel.widgets.up_next.widget().upcast_ref())
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk4::Label>().ok())
            .any(|label| label.text() == expected_header),
        "the production ListView header must be bound before measuring its width"
    );

    assert_eq!(short_width, PANEL_WIDTH);
    assert_eq!(
        panel.widgets.stage.width(),
        PANEL_WIDTH,
        "the Playing-from header must ellipsize instead of widening the sidebar"
    );
    window.close();
}

#[test]
fn now_playing_css_defines_the_21a_stage_head_and_glow() {
    let css = css();

    assert!(css.contains(".reprise-now-playing-stage"));
    assert!(css.contains("background-color: @sidebar_bg_color"));
    assert!(!css.contains("background-color: #17191c"));
    assert!(css.contains(".reprise-now-playing-glow"));
    assert!(css.contains("radial-gradient"));
    assert!(css.contains("@reprise_now_playing_glow"));
    assert!(css.contains("border-left: 1px solid @reprise_hairline"));
    assert!(css.contains("box-shadow: 0 2px 6px @reprise_cover_shadow"));
    assert!(!css.contains("reprise_cover_edge"));
    assert!(css.contains(".reprise-now-playing-idle .reprise-now-playing-glow"));
    assert!(css.contains(".reprise-now-playing-head { padding: 50px 18px 0; }"));
    assert!(css.contains(".reprise-now-playing-metadata { padding: 0 18px 16px; }"));
    assert!(css.contains("border-radius: 12px"));
    assert!(css.contains("font-size: 15px"));
    assert!(css.contains("font-size: 12px"));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn now_playing_css_parses_without_gtk_errors() {
    gtk4::init().unwrap();
    let errors = crate::ui::style::css_parse_errors(&css());
    assert!(errors.is_empty(), "GTK reported CSS errors: {errors:?}");
}

#[test]
fn npp_11_now_playing_css_defines_the_adaptive_view_switcher_and_footer() {
    let css = css();

    assert!(css.contains(".reprise-now-playing-tabs"));
    assert!(css.contains("border-radius: 7px"));
    assert!(css.contains(".reprise-now-playing-tabs toggle-group"));
    assert!(css.contains(".reprise-now-playing-tabs separator"));
    assert!(css.contains(".reprise-now-playing-tabs toggle"));
    assert!(css.contains(".reprise-now-playing-tabs toggle:checked"));
    assert!(!css.contains(".reprise-now-playing-tabs button"));
    assert!(css.contains("alpha(@sidebar_fg_color, 0.06)"));
    assert!(css.contains("background-color: @reprise_tab_active_bg"));
    assert!(css.contains("box-shadow: 0 1px 2px @reprise_tab_active_shadow"));
    assert!(css.contains(".reprise-now-playing-footer"));
    assert!(css.contains("font-size: 10.5px"));
    assert!(css.contains("color: @reprise_secondary_fg_color"));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn panel_has_no_local_header_refresh_or_close_buttons() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);
    let tree = widget_tree(widgets.column.widget().upcast_ref());

    assert!(tree.iter().all(|widget| !widget.is::<adw::HeaderBar>()));
    let icon_names = tree
        .iter()
        .filter_map(|widget| widget.clone().downcast::<gtk4::Button>().ok())
        .filter_map(|button| button.icon_name())
        .collect::<Vec<_>>();
    assert!(!icon_names
        .iter()
        .any(|name| { name == "view-refresh-symbolic" || name == "window-close-symbolic" }));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
#[expect(deprecated, reason = "the compatible API supports the workspace MSRV")]
fn npp_2_no_volume_in_panel() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);
    let tree = widget_tree(widgets.column.widget().upcast_ref());

    assert!(tree.iter().all(|widget| !widget.is::<gtk4::VolumeButton>()));
    assert!(tree.iter().all(|widget| !widget.is::<gtk4::Scale>()));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn head_and_pill_match_the_21a_structure() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);

    assert_eq!(widgets.cover.pixel_size(), 184);
    assert_eq!(widgets.cover.width_request(), 184);
    assert_eq!(widgets.cover.height_request(), 184);
    assert!(widgets.title.has_css_class("reprise-now-playing-title"));
    assert!(widgets.artist.has_css_class("reprise-now-playing-artist"));
    assert!(widgets.album.has_css_class("reprise-now-playing-album"));
    assert_eq!(PANEL_TABS.len(), 3);
    assert!(widgets
        .tab_switcher
        .has_css_class("reprise-now-playing-tabs"));
    assert_eq!(
        widgets.tab_switcher.stack().as_ref(),
        Some(&widgets.tab_stack)
    );
    assert!(widgets.tab_stack.child_by_name(VISUAL_PAGE).is_some());
    assert_eq!(
        widgets.tab_switcher.next_sibling().as_ref(),
        Some(widgets.list_rule.upcast_ref())
    );
    assert_eq!(
        widgets.list_rule.next_sibling().as_ref(),
        Some(widgets.tab_stack.upcast_ref())
    );
    assert_eq!(widgets.tab_stack.pages().n_items(), 3);
    let visual = widgets.tab_stack.child_by_name(VISUAL_PAGE).unwrap();
    let page = widgets.tab_stack.page(&visual);
    assert_eq!(page.title().as_deref(), Some("Visuals"));
    assert_eq!(
        page.icon_name().as_deref(),
        Some("reprise-visual-bars-symbolic")
    );
    assert!(widgets.footer.has_css_class("reprise-now-playing-footer"));
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_18_head_band_keeps_body_text_outside_every_artwork_layer() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);

    assert_eq!(
        widgets.artwork_band.height_request(),
        tokens::NOW_PLAYING_ARTWORK_BAND
    );
    assert!(!widgets.artwork_band.can_target());
    assert_eq!(widgets.head.valign(), gtk4::Align::Start);
    let artwork_children = std::iter::successors(
        widgets.artwork_overlay.first_child(),
        gtk4::prelude::WidgetExt::next_sibling,
    )
    .collect::<Vec<_>>();
    assert_eq!(
        artwork_children,
        [
            widgets.artwork_band.clone().upcast::<gtk4::Widget>(),
            widgets.bloom.widget().clone().upcast::<gtk4::Widget>(),
            widgets.cloud.widget().clone().upcast::<gtk4::Widget>(),
            widgets.head.clone().upcast::<gtk4::Widget>(),
        ],
        "the artwork overlay must hold its geometry, the bloom, the clouds and the \
         cover head, in that order: the cover is last so no moving layer can carry it"
    );
    assert_eq!(
        tokens::NOW_PLAYING_ARTWORK_BAND,
        tokens::NOW_PLAYING_HEAD_TOP
            + tokens::NOW_PLAYING_COVER_SIZE
            + tokens::NOW_PLAYING_COVER_TO_TITLE
    );
    assert!(!artwork_children.contains(&widgets.metadata.clone().upcast::<gtk4::Widget>()));
    assert_eq!(
        widgets.head.parent().as_ref(),
        Some(widgets.artwork_overlay.upcast_ref())
    );
    assert_eq!(
        widgets.artwork_overlay.parent().as_ref(),
        Some(widgets.head_column.upcast_ref())
    );
    assert_eq!(
        widgets.metadata.parent().as_ref(),
        Some(widgets.head_column.upcast_ref())
    );
    assert_eq!(
        widgets.artwork_overlay.next_sibling().as_ref(),
        Some(widgets.metadata.upcast_ref())
    );
    assert!(widgets.metadata.next_sibling().is_none());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_14_icons_only_switcher_keeps_three_labeled_keyboard_targets() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);
    assert_eq!(
        widgets.tab_switcher.display_mode(),
        adw::InlineViewSwitcherDisplayMode::Icons
    );
    assert!(widgets
        .tab_switcher
        .parent()
        .is_some_and(|parent| parent.is::<gtk4::Box>()));
    assert_eq!(widgets.tab_switcher.width_request(), 1);
    assert_eq!(
        widgets.tab_switcher.height_request(),
        tokens::NOW_PLAYING_SEGMENT_HEIGHT
    );

    let buttons = widget_tree(widgets.tab_switcher.upcast_ref())
        .into_iter()
        .filter_map(|widget| widget.downcast::<gtk4::Button>().ok())
        .collect::<Vec<_>>();
    assert_eq!(buttons.len(), 3);
    assert!(buttons.iter().all(gtk4::prelude::WidgetExt::is_focusable));
    assert!(buttons
        .iter()
        .all(|button| gtk4::test_accessible_has_property(button, gtk4::AccessibleProperty::Label)));
    assert_eq!(
        buttons
            .iter()
            .map(gtk4::prelude::WidgetExt::tooltip_text)
            .collect::<Vec<_>>(),
        [
            Some("Up Next".into()),
            Some("Lyrics".into()),
            Some("Visuals".into())
        ]
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn ac_29_visual_page_shrinks_instead_of_overlapping_the_tab_switcher() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);
    let visual_page = widgets.tab_stack.child_by_name(VISUAL_PAGE).unwrap();
    let viewport = visual_page
        .downcast::<gtk4::ScrolledWindow>()
        .expect("the fixed-height visual content must live in a shrinkable viewport");

    assert_eq!(viewport.hscrollbar_policy(), gtk4::PolicyType::Never);
    assert_eq!(viewport.vscrollbar_policy(), gtk4::PolicyType::Automatic);
    assert!(viewport.vexpands());
    let (minimum_height, _, _, _) = viewport.measure(gtk4::Orientation::Vertical, PANEL_WIDTH);
    assert!(
        minimum_height < 220,
        "the Visual page minimum {minimum_height}px still reserves the full canvas height"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn idle_uses_a_placeholder_cover_without_the_accent_glow() {
    gtk4::init().unwrap();
    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingIdleTest");
    panel.retain_for_window(&window);
    let settings = gtk4::Settings::default().unwrap();
    let animations_were_enabled = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(false);

    assert_eq!(panel.widgets.title.text(), "Nothing playing");
    assert_eq!(
        panel.widgets.cover.icon_name().as_deref(),
        Some("audio-x-generic-symbolic")
    );
    assert!(panel
        .widgets
        .stage
        .has_css_class("reprise-now-playing-idle"));
    panel.set_loaded_track(Some(loaded_track()));
    assert!(!panel
        .widgets
        .stage
        .has_css_class("reprise-now-playing-idle"));
    settings.set_gtk_enable_animations(animations_were_enabled);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_4_tab_persists_in_session() {
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let session = Rc::new(TabSession::default());

    let first = test_widgets_for_session(&content, true, &session);
    first.tab_stack.set_visible_child_name(LYRICS_PAGE);
    assert_eq!(session.selected.get(), PanelTab::Lyrics);

    let rebuilt = test_widgets_for_session(&content, true, &session);
    assert_eq!(
        rebuilt.tab_stack.visible_child_name().as_deref(),
        Some(LYRICS_PAGE)
    );

    let restarted_session = Rc::new(TabSession::default());
    let restarted = test_widgets_for_session(&content, true, &restarted_session);
    assert_eq!(
        restarted.tab_stack.visible_child_name().as_deref(),
        Some(UP_NEXT_PAGE)
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn loaded_and_idle_tracks_render_from_the_player_context() {
    gtk4::init().unwrap();
    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingContextTest");
    panel.retain_for_window(&window);
    let settings = gtk4::Settings::default().unwrap();
    let animations_were_enabled = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(false);

    panel.set_loaded_track(Some(loaded_track()));
    panel.set_playback_state(PlaybackState::Playing);
    assert_eq!(panel.widgets.title.text(), "Loaded title");
    assert_eq!(panel.widgets.artist.text(), "Loaded artist");
    assert_eq!(
        panel.widgets.album.text(),
        album_label_text("Loaded artist", "Loaded album")
    );
    panel.set_playback_state(PlaybackState::Paused);
    assert_eq!(panel.widgets.title.text(), "Loaded title");

    panel.set_loaded_track(None);
    assert_eq!(panel.widgets.title.text(), "Nothing playing");
    assert!(panel.widgets.artist.text().is_empty());
    assert!(panel.widgets.album.text().is_empty());
    settings.set_gtk_enable_animations(animations_were_enabled);
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn browse_4_now_playing_metadata_exposes_track_album_and_artist_links() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (_window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingRevealLinkTest");

    for surface in [
        panel.widgets.cover.clone().upcast::<gtk4::Widget>(),
        panel.widgets.title.clone().upcast::<gtk4::Widget>(),
        panel.widgets.artist.clone().upcast::<gtk4::Widget>(),
        panel.widgets.album.clone().upcast::<gtk4::Widget>(),
    ] {
        assert!(surface.is_focusable());
        assert!(gtk4::test_accessible_has_role(
            &surface,
            gtk4::AccessibleRole::Link
        ));
        assert!(gtk4::test_accessible_has_property(
            &surface,
            gtk4::AccessibleProperty::Label
        ));
        assert!(surface.has_css_class(crate::ui::link_activation::LINK_CLASS));
    }
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn fixed_panel_owner_survives_and_header_toggle_reopens_it() {
    gtk4::init().unwrap();
    let (window, panel) = test_panel("io.github.marvinbaudach.Reprise.NowPlayingOwnerTest");
    panel.retain_for_window(&window);
    let weak = Rc::downgrade(&panel);
    let toggle = panel.toggle_button();

    drop(panel);
    assert!(weak.upgrade().is_some());
    toggle.set_active(false);
    assert!(!weak.upgrade().unwrap().widgets.column.is_visible());
    toggle.set_active(true);
    assert!(weak.upgrade().unwrap().widgets.column.is_visible());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_13_cold_cover_resolves_before_the_outgoing_cover_fades() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let widgets = test_widgets(&content, true);
    let shared_tree = widget_tree(widgets.track_content.upcast_ref());
    assert!(shared_tree.iter().any(|widget| widget == &widgets.cover));
    assert!(shared_tree.iter().any(|widget| widget == &widgets.title));
    assert!(!shared_tree
        .iter()
        .any(|widget| widget == &widgets.tab_stack));
    assert_eq!(
        widgets.stage.first_child(),
        Some(widgets.track_content.clone().upcast())
    );
    assert!(widgets.track_content.next_sibling().is_some());

    let (worker, requests) = async_channel::unbounded();
    let cover_loader = CoverLoader::new(crate::ui::cover_download_worker::CoverDownloadRuntime {
        enabled: Rc::new(Cell::new(true)),
        worker,
    });
    let (window, panel) = test_panel_with_cover_loader(
        "io.github.marvinbaudach.Reprise.NowPlayingCoverTransitionTest",
        cover_loader,
    );
    panel.retain_for_window(&window);
    panel.widgets.column.set_visible(true);
    window.present();
    while gtk4::glib::MainContext::default().iteration(false) {}
    assert!(panel.widgets.track_content.is_mapped());
    let settings = gtk4::Settings::default().unwrap();
    let animations_were_enabled = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(true);
    let bytes = gtk4::glib::Bytes::from_owned(vec![0x80_u8; 4 * 4 * 4]);
    let old_cover =
        gtk4::gdk::MemoryTexture::new(4, 4, gtk4::gdk::MemoryFormat::R8g8b8a8, &bytes, 4 * 4);
    panel.widgets.cover.set_paintable(Some(&old_cover));

    let mut next = loaded_track();
    next.id = 8;
    next.title = "Next title".into();
    panel.set_loaded_track(Some(next));
    assert_eq!(panel.widgets.title.text(), "Next title");
    assert!(panel.has_cover_transition());
    assert!(panel.widgets.outgoing_cover.is_visible());
    assert_eq!(panel.widgets.outgoing_cover.opacity(), 1.0);
    assert_eq!(panel.widgets.track_content.opacity(), 1.0);

    wait_for_layout(u64::from(crate::ui::motion::STANDARD_MS) + 40);
    assert_eq!(
        panel.widgets.outgoing_cover.opacity(),
        1.0,
        "the outgoing cover must not expose a cold-cache placeholder"
    );

    let context = gtk4::glib::MainContext::default();
    let request = (0..10_000)
        .find_map(|_| {
            while context.pending() {
                context.iteration(false);
            }
            std::thread::yield_now();
            requests.try_recv().ok()
        })
        .expect("the cold-cache cover request should reach the controlled worker");
    let downloaded = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/images/similar-mix/01-context-menu.png");
    request
        .response
        .try_send(crate::ui::cover_download_worker::DownloadOutcome::Downloaded(downloaded))
        .unwrap();
    let resolved_before_fade = (0..200).any(|_| {
        wait_for_layout(10);
        panel
            .widgets
            .cover
            .paintable()
            .and_downcast::<gtk4::gdk::Texture>()
            .is_some()
            && panel.widgets.outgoing_cover.opacity() < 1.0
    });
    assert!(
        resolved_before_fade,
        "the decoded new cover must be underneath before the outgoing cover fades"
    );

    settings.set_gtk_enable_animations(false);
    let mut next = loaded_track();
    next.id = 9;
    next.title = "Hard-switched title".into();
    panel.set_loaded_track(Some(next));
    assert_eq!(panel.widgets.title.text(), "Hard-switched title");
    assert_eq!(panel.widgets.track_content.opacity(), 1.0);
    assert!(!panel.has_cover_transition());
    settings.set_gtk_enable_animations(animations_were_enabled);
}

pub(in crate::ui::now_playing) fn test_panel(
    application_id: &str,
) -> (adw::ApplicationWindow, Rc<NowPlayingPanel>) {
    let cover_runtime = crate::ui::cover_download_worker::setup_for_test();
    test_panel_with_cover_loader(application_id, CoverLoader::new(cover_runtime))
}

pub(in crate::ui::now_playing) fn test_panel_with_cover_loader(
    application_id: &str,
    cover_loader: Rc<CoverLoader>,
) -> (adw::ApplicationWindow, Rc<NowPlayingPanel>) {
    let conn = Rc::new(crate::test_db::open().unwrap());
    let runtime = ArtistNewsRuntime::setup(&conn);
    let app = adw::Application::builder()
        .application_id(application_id)
        .build();
    app.register(None::<&gtk4::gio::Cancellable>).unwrap();
    let window = adw::ApplicationWindow::new(&app);
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let panel = NowPlayingPanel::new(&content, conn, runtime, cover_loader);
    window.set_content(Some(panel.widget()));
    (window, panel)
}

fn widget_tree(root: &gtk4::Widget) -> Vec<gtk4::Widget> {
    let mut widgets = vec![root.clone()];
    let mut index = 0;
    while index < widgets.len() {
        let mut child = widgets[index].first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            widgets.push(widget);
        }
        index += 1;
    }
    widgets
}

/// UX NPP-1: the two side columns are a PIXEL contract, and deliberately
/// unequal (240 left, 300 right). Both numbers and the panel's own pixel
/// pin are asserted here; the sidebar half lives in `sidebar_presentation`.
#[test]
fn npp_1_panel_uses_the_fixed_pixel_width() {
    assert_eq!(super::super::now_playing_column::PANEL_WIDTH, 300);
}

/// UX NPP-3: the glow is an effective-accent radial gradient confined to the
/// upper third, fading into the neutral stage — never a full tint, so the
/// lyric contrast below it stays constant. Asserted on the CSS because the
/// gradient is what carries the rule; a rendered check is a manual item.
#[test]
fn npp_3_glow_uses_the_effective_accent_over_a_neutral_stage() {
    let css = super::css();

    assert!(css.contains(".reprise-now-playing-glow"));
    assert!(css.contains("radial-gradient(ellipse at center"));
    // The appearance token resolves from the shared player accent, never a literal here.
    assert!(css.contains("@reprise_now_playing_glow"));
    // It has to fade out, otherwise it is a tint and not a glow.
    assert!(css.contains("0) 70%"));
    // The stage underneath stays neutral so lyric contrast is constant.
    assert!(css.contains(".reprise-now-playing-stage"));
    // Idle drops the glow entirely (Beschluss 4).
    assert!(css.contains(".reprise-now-playing-idle .reprise-now-playing-glow"));
}
