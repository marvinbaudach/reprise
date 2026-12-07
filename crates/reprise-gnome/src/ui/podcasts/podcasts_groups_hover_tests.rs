//! UX POD-29: the pointer is answered on a podcast or channel group header.
//!
//! Its own file so `podcasts_groups_tests` stays under the repository's
//! 800-line source-size gate.

use super::*;

/// One show with no episodes: the header is all that matters here.
fn header_only_group() -> RenderedSourceGroup {
    RenderedSourceGroup {
        summary: SourceSummary {
            episode_count: 0,
            new_count: 0,
            downloaded_bytes: 0,
            latest_published_at: None,
        },
        group: SourceGroup {
            subscription_id: 1,
            title: "Werkbank".into(),
            author: None,
            image_url: None,
            kind: PodcastKind::Rss,
            episodes: Vec::new(),
        },
    }
}

/// The `title` node of a `GtkExpander` (`expander-widget > box > title`), the
/// surface a pointer over the header lands on.
fn title_node(expander: &gtk4::Expander) -> gtk4::Widget {
    let title = expander
        .first_child()
        .and_then(|inner| inner.first_child())
        .expect("an expander is expander-widget > box > title");
    assert_eq!(
        title.css_name(),
        "title",
        "the hover rule is written against this node"
    );
    title
}

/// One rendered RGBA pixel of `widget`, or `None` when it paints nothing at
/// all (a transparent resting header is exactly that widget).
///
/// A single pixel on purpose: comparing the whole header would also pick up
/// the expander arrow's own hover colour, which Adwaita already draws, and the
/// rule is about the header's surface.
fn rendered_pixel(
    window: &gtk4::Window,
    widget: &gtk4::Widget,
    x: usize,
    y: usize,
) -> Option<[u8; 4]> {
    let paintable = gtk4::WidgetPaintable::new(Some(widget));
    let snapshot = gtk4::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(widget.width()),
        f64::from(widget.height()),
    );
    let node = snapshot.to_node()?;
    let texture = window
        .native()
        .and_then(|native| native.renderer())
        .expect("the presented window has a renderer")
        .render_texture(&node, None);
    let stride = texture.width() as usize * 4;
    let mut pixels = vec![0; stride * texture.height() as usize];
    texture.download(&mut pixels, stride);
    let offset = y * stride + x * 4;
    pixels
        .get(offset..offset + 4)
        .and_then(|pixel| pixel.try_into().ok())
}

/// The header's pixel at rest and with the hover state set, as
/// `(rest, hovered)`. Walks the real path: the real app stylesheet over a real,
/// presented group row, with the hover state set on the node a pointer would
/// land on. `syncing` puts the row in its POD-26 locked state first.
fn sample_header(syncing: bool) -> (Option<[u8; 4]>, Option<[u8; 4]>) {
    gtk4::init().unwrap();
    // Transitions off, so the sample is the settled state and not a frame of
    // the 150 ms fade between two of them.
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_enable_animations(false);
    }
    // The palette provider defines the hover colour in the app; a bare test
    // display has none, and an unknown `@color` would drop the whole rule.
    crate::ui::style::install_css_string_for_test(&format!(
        "@define-color reprise_hover_bg #ff0000;\n{}",
        crate::ui::style::app_css_for_test()
    ));

    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    replace(
        &container,
        &[header_only_group()],
        GroupRenderInputs {
            playing_episode: None,
            expanded_sources: &Rc::new(RefCell::new(BTreeSet::new())),
            expanded_episode_sources: &Rc::new(RefCell::new(BTreeSet::new())),
            download_states: &BTreeMap::new(),
            images_allowed: false,
            conn: &Rc::new(crate::test_db::open().unwrap()),
            connectivity: Connectivity::Online,
            unavailable_episode: None,
            selection: &Rc::new(RefCell::new(PodcastSelection::default())),
            query: "",
        },
    );
    let expander = container
        .first_child()
        .and_downcast::<gtk4::Expander>()
        .expect("one expander per show");
    if syncing {
        expander.add_css_class("reprise-podcast-group-syncing");
    }
    let window = gtk4::Window::builder()
        .default_width(900)
        .default_height(300)
        .child(&container)
        .build();
    window.present();
    crate::ui::source_context_surface::settle_layout();
    let title = title_node(&expander);

    // Inside the title's top padding, clear of the content and of the
    // rounded corners.
    let (x, y) = (usize::try_from(title.width() / 2).unwrap_or(0), 2);
    let rest = rendered_pixel(&window, &title, x, y);

    title.set_state_flags(gtk4::StateFlags::PRELIGHT, false);
    crate::ui::source_context_surface::settle_layout();
    let hovered = rendered_pixel(&window, &title, x, y);
    title.unset_state_flags(gtk4::StateFlags::PRELIGHT);

    (rest, hovered)
}

/// The test palette defines the hover colour as opaque red. `download` writes
/// the default memory format, premultiplied BGRA.
fn is_hover_wash(pixel: Option<[u8; 4]>) -> bool {
    pixel.is_some_and(|[blue, green, red, _]| red > 200 && green < 50 && blue < 50)
}

/// `POD-29`: hovering the header paints something the resting header does not.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_29_a_group_header_paints_a_hover_state() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let (rest, hovered) = sample_header(false);
    assert!(
        !is_hover_wash(rest),
        "a resting header must not wear the hover wash: {rest:?}"
    );
    assert!(
        is_hover_wash(hovered),
        "a hovered group header must paint the shared hover tint, got {hovered:?}"
    );
}

/// `POD-29`: a syncing (POD-26) header is locked and shows no hover.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn pod_29_a_syncing_group_header_shows_no_hover() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    let (_, hovered) = sample_header(true);
    assert!(
        !is_hover_wash(hovered),
        "a syncing group header must not paint the hover tint, got {hovered:?}"
    );
}
