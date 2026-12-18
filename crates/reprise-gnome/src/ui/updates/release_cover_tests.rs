use super::*;

fn descendant_with_class(widget: &gtk4::Widget, class: &str) -> Option<gtk4::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = descendant_with_class(&current, class) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn release_cover_in_column_view(
    artist: &str,
    tall_row_height: Option<i32>,
) -> (gtk4::Window, LazyReleaseCover) {
    let model = gtk4::gio::ListStore::new::<gtk4::StringObject>();
    model.append(&gtk4::StringObject::new(artist));
    let selection = gtk4::NoSelection::new(Some(model));
    let view = gtk4::ColumnView::new(Some(selection));
    view.add_css_class(crate::ui::source_context_surface::TABLE_CSS_CLASS);
    let factory = gtk4::SignalListItemFactory::new();
    factory.connect_setup(|_, object| {
        let item = object.downcast_ref::<gtk4::ListItem>().unwrap();
        let cover = LazyReleaseCover::new_unbound(56);
        item.set_child(Some(&crate::ui::source_context_surface::wrap(
            cover.widget(),
        )));
    });
    let artist = artist.to_owned();
    factory.connect_bind(move |_, object| {
        let item = object.downcast_ref::<gtk4::ListItem>().unwrap();
        let child = item.child().unwrap();
        let root = descendant_with_class(&child, "new-release-cover")
            .unwrap()
            .downcast::<gtk4::Overlay>()
            .unwrap();
        LazyReleaseCover::from_widget(&root)
            .unwrap()
            .set_release("11111111-1111-1111-1111-111111111111", &artist);
    });
    let column = gtk4::ColumnViewColumn::new(Some("Cover"), Some(factory));
    column.set_fixed_width(crate::ui::table_column_widths::COVER_COLUMN);
    view.append_column(&column);
    if let Some(height) = tall_row_height {
        let height_factory = gtk4::SignalListItemFactory::new();
        height_factory.connect_setup(move |_, object| {
            let item = object.downcast_ref::<gtk4::ListItem>().unwrap();
            let label = gtk4::Label::new(Some("Tall row"));
            label.set_size_request(80, height);
            item.set_child(Some(&label));
        });
        view.append_column(&gtk4::ColumnViewColumn::new(
            Some("Height"),
            Some(height_factory),
        ));
    }
    let window = gtk4::Window::builder()
        .default_width(180)
        .default_height(120)
        .child(&view)
        .build();
    window.present();
    crate::ui::source_context_surface::settle_layout();
    let root = descendant_with_class(view.upcast_ref(), "new-release-cover")
        .expect("the ColumnView realized its release-cover cell")
        .downcast::<gtk4::Overlay>()
        .unwrap();
    (window, LazyReleaseCover::from_widget(&root).unwrap())
}

struct RenderedTile {
    width: i32,
    height: i32,
    stride: usize,
    pixels: Vec<u8>,
}

impl RenderedTile {
    fn rgba_at(&self, x: i32, y: i32) -> [u8; 4] {
        let offset = y as usize * self.stride + x as usize * 4;
        self.pixels[offset..offset + 4]
            .try_into()
            .expect("one RGBA pixel")
    }

    fn ink_bounds(&self) -> (i32, i32, i32, i32) {
        let mut bounds = (self.width, self.height, -1, -1);
        for y in 3..self.height - 3 {
            let left_ground = self.rgba_at(3, y);
            let right_ground = self.rgba_at(self.width - 4, y);
            for x in 4..self.width - 4 {
                let fraction = f64::from(x - 3) / f64::from(self.width - 7);
                let expected = std::array::from_fn::<_, 4, _>(|channel| {
                    (f64::from(left_ground[channel]) * (1.0 - fraction)
                        + f64::from(right_ground[channel]) * fraction)
                        .round() as u8
                });
                let pixel = self.rgba_at(x, y);
                let distance: u16 = (0..3)
                    .map(|channel| u16::from(pixel[channel].abs_diff(expected[channel])))
                    .sum();
                if distance > 36 {
                    bounds.0 = bounds.0.min(x);
                    bounds.1 = bounds.1.min(y);
                    bounds.2 = bounds.2.max(x);
                    bounds.3 = bounds.3.max(y);
                }
            }
        }
        assert!(
            bounds.2 >= bounds.0,
            "the rendered tile contains no glyph ink"
        );
        bounds
    }
}

fn render_tile(window: &gtk4::Window, cover: &LazyReleaseCover) -> RenderedTile {
    let width = cover.root.width();
    let height = cover.root.height();
    let paintable = gtk4::WidgetPaintable::new(Some(&cover.root));
    let snapshot = gtk4::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().expect("the release tile paints a node");
    let renderer = window
        .native()
        .and_then(|native| native.renderer())
        .expect("the presented window has a renderer");
    let texture = renderer.render_texture(&node, None);
    let stride = texture.width() as usize * 4;
    let mut pixels = vec![0; stride * texture.height() as usize];
    texture.download(&mut pixels, stride);
    RenderedTile {
        width: texture.width(),
        height: texture.height(),
        stride,
        pixels,
    }
}

fn assert_rendered_ink_is_centered(artist: &str) -> RenderedTile {
    let (window, cover) = release_cover_in_column_view(artist, None);
    let tile = render_tile(&window, &cover);
    let (min_x, min_y, max_x, max_y) = tile.ink_bounds();
    let left = min_x;
    let right = tile.width - 1 - max_x;
    let top = min_y;
    let bottom = tile.height - 1 - max_y;
    assert!(
        (left - right).abs() <= 1 && (top - bottom).abs() <= 1,
        "{artist:?} ink is not optically centered: left={left}, right={right}, \
         top={top}, bottom={bottom}"
    );
    window.close();
    tile
}

fn observe_fetches(observer: impl Fn(&str) + 'static) -> CoverOverrideGuard {
    override_cover_fetch(move |mbid| {
        observer(mbid);
        reprise_core::cover_download::ReleaseGroupCover::Fallback
    })
}

/// STYLE-10: `ColumnView` recycles row widgets, so a cover cell is bound
/// to a second release without ever being constructed again.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_13_releases_cover_rebinds_when_the_row_changes() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let cover = LazyReleaseCover::new_unbound(40);
    cover.set_release("11111111-1111-1111-1111-111111111111", "Falling Leaves");
    let first = cover.initials_text();
    cover.set_release("22222222-2222-2222-2222-222222222222", "Air");
    assert_ne!(cover.initials_text(), first, "the cell kept the old row");
    assert!(
        !cover.shows_image(),
        "a rebound cell must clear its picture"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nr_2a_release_placeholder_initials_are_optically_centered() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    crate::ui::style::install_css_string_for_test(&format!(
        "{}\n{}",
        crate::ui::style::theme::theme_css(
            crate::ui::style::theme::Theme::DEFAULT,
            false,
            crate::ui::style::accent::AccentSource::App,
        ),
        crate::ui::style::app_css_for_test(),
    ));
    let tile = assert_rendered_ink_is_centered("Mental Cruelty");
    assert_rendered_ink_is_centered("W");
    assert_ne!(
        tile.rgba_at(4, 4),
        tile.rgba_at(4, tile.height - 5),
        "the muted placeholder must visibly carry its vertical gradient"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn nr_2a_release_placeholder_stays_square_and_centered_in_a_tall_row() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
    let (window, cover) = release_cover_in_column_view("Mental Cruelty", Some(88));
    let surface = cover
        .root
        .parent()
        .expect("the source-cell surface owns the tile");
    let bounds = cover
        .root
        .compute_bounds(&surface)
        .expect("tile bounds inside the source-cell surface");

    assert_eq!((bounds.width(), bounds.height()), (56.0, 56.0));
    assert!(
        (bounds.y() * 2.0 + bounds.height() - surface.height() as f32).abs() <= 1.0,
        "tile is not vertically centered: y={:.1}, tile={:.1}, surface={}",
        bounds.y(),
        bounds.height(),
        surface.height()
    );
    window.close();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn concert_artist_binding_uses_a_separate_key_without_a_release_fetch() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let cover = LazyReleaseCover::new_unbound(56);

    cover.set_artist_key("Falling Leaves");

    assert_eq!(cover.artist_key(), "Falling Leaves");
    assert_eq!(cover.initials_text(), "FL");
    assert!(cover.mbid.text().is_empty());
    assert!(cover.started.text().is_empty());
    assert!(!cover.shows_image());
}

/// STYLE-10: `unbind`/`bind` can recycle one mapped cell for a different
/// release without an intervening `unmap`/`map`. Bind time must therefore
/// start the second release's fetch instead of waiting for a map that will
/// never happen.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn style_13_releases_cover_fetches_again_when_rebound_without_unmap() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let fetches = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let recorded = fetches.clone();
    let _observer = observe_fetches(move |mbid| {
        recorded.borrow_mut().push(mbid.to_owned());
    });
    let cover = LazyReleaseCover::new_unbound(40);
    let first = "11111111-1111-1111-1111-111111111111";
    let second = "22222222-2222-2222-2222-222222222222";
    cover.set_release(first, "Falling Leaves");
    let window = gtk4::Window::new();
    window.set_child(Some(cover.widget()));
    window.present();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while fetches.borrow().is_empty() {
        while gtk4::glib::MainContext::default().iteration(false) {}
        assert!(
            std::time::Instant::now() < deadline,
            "the first map never started its fetch"
        );
    }
    cover.set_release(second, "Air");

    assert_eq!(fetches.borrow().as_slice(), [first, second]);
    assert!(cover.widget().is_mapped(), "the cell was never unmapped");
    window.close();
}
