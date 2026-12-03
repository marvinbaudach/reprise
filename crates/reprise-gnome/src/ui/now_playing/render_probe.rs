//! Test-only: render a realized Now Playing panel and read pixels back, and the
//! generated covers every cover-design test and sheet shares.

use std::time::Duration;

use gtk4::prelude::*;

pub(super) struct Rendered {
    width: i32,
    height: i32,
    stride: usize,
    pixels: Vec<u8>,
}

impl Rendered {
    /// The bytes of the region `(x, y, width, height)`, cut to the render, to
    /// compare two renders of the same place.
    pub(super) fn region_bytes(&self, (x, y, width, height): (i32, i32, i32, i32)) -> Vec<u8> {
        let (left, right) = (x.max(0), (x + width).min(self.width));
        let (top, bottom) = (y.max(0), (y + height).min(self.height));
        let mut bytes = Vec::new();
        for row in top..bottom {
            let start = row as usize * self.stride + left as usize * 4;
            let end = row as usize * self.stride + right as usize * 4;
            bytes.extend_from_slice(&self.pixels[start..end]);
        }
        bytes
    }

    /// The rendered pixel as `[red, green, blue]`.
    pub(super) fn rgb_at(&self, x: i32, y: i32) -> [u8; 3] {
        assert!((0..self.width).contains(&x), "sample x {x} outside render");
        assert!((0..self.height).contains(&y), "sample y {y} outside render");
        let offset = y as usize * self.stride + x as usize * 4;
        [
            self.pixels[offset + 2],
            self.pixels[offset + 1],
            self.pixels[offset],
        ]
    }
}

/// The panel in a presented window with the application stylesheet installed.
pub(super) fn realized_panel(
    application_id: &str,
) -> (
    libadwaita::ApplicationWindow,
    std::rc::Rc<super::surface::NowPlayingPanel>,
) {
    crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
    // The theme provider too: without it `@sidebar_bg_color` is libadwaita's
    // and not the palette ground the panel paints in the application.
    crate::ui::style::install();
    let (window, panel) = super::surface::tests::test_panel(application_id);
    panel.widgets.column.set_visible(true);
    window.set_default_size(900, 800);
    window.present();
    settle();
    (window, panel)
}

pub(super) fn settle() {
    crate::ui::test_settle::settle_for(Duration::from_millis(100));
}

/// Forces the appearance and lets the stylesheet follow it.
pub(super) fn set_appearance(scheme: &str) {
    crate::ui::style::set_color_scheme(scheme);
    settle();
}

pub(super) fn render_widget(
    window: &impl IsA<gtk4::Widget>,
    widget: &impl IsA<gtk4::Widget>,
) -> Rendered {
    let paintable = gtk4::WidgetPaintable::new(Some(widget));
    let snapshot = gtk4::Snapshot::new();
    paintable.snapshot(
        &snapshot,
        f64::from(widget.width()),
        f64::from(widget.height()),
    );
    let node = snapshot.to_node().expect("the widget paints a node");
    let renderer = window
        .native()
        .and_then(|native| native.renderer())
        .expect("the presented window has a renderer");
    let texture = renderer.render_texture(&node, None);
    let stride = texture.width() as usize * 4;
    let mut pixels = vec![0; stride * texture.height() as usize];
    texture.download(&mut pixels, stride);
    Rendered {
        width: texture.width(),
        height: texture.height(),
        stride,
        pixels,
    }
}

/// The bytes a texture holds, to compare two textures.
pub(super) fn texture_bytes(texture: &gtk4::gdk::Texture) -> Vec<u8> {
    let stride = texture.width() as usize * 4;
    let mut bytes = vec![0; stride * texture.height() as usize];
    texture.download(&mut bytes, stride);
    bytes
}

/// A 64 px cover whose left half is `left` and whose right half is `right`.
pub(super) fn split_cover(left: [u8; 3], right: [u8; 3]) -> gtk4::gdk::Texture {
    cover_from(|x, _| if x < 32 { left } else { right })
}

pub(super) fn solid_cover(colour: [u8; 3]) -> gtk4::gdk::Texture {
    cover_from(|_, _| colour)
}

/// A 64 px cover whose pixels `colour_at(x, y)` names.
pub(super) fn cover_from(colour_at: impl Fn(usize, usize) -> [u8; 3]) -> gtk4::gdk::Texture {
    let edge = 64usize;
    let mut data = vec![0u8; edge * edge * 4];
    for y in 0..edge {
        for x in 0..edge {
            let [red, green, blue] = colour_at(x, y);
            let offset = (y * edge + x) * 4;
            data[offset..offset + 4].copy_from_slice(&[red, green, blue, 255]);
        }
    }
    gtk4::gdk::MemoryTexture::new(
        edge as i32,
        edge as i32,
        gtk4::gdk::MemoryFormat::R8g8b8a8,
        &gtk4::glib::Bytes::from_owned(data),
        edge * 4,
    )
    .upcast()
}

/// The five covers every sheet shows, then one row for each image named in
/// `COVER_DESIGN_SHEET_SRC` (a colon-separated list of paths, read only).
pub(super) fn sheet_covers() -> Vec<(String, gtk4::gdk::Texture)> {
    let grey_detail = cover_from(|x, y| {
        let value = if (x / 4 + y / 4) % 2 == 0 { 70 } else { 170 };
        let value = if x == y { 240 } else { value };
        [value, value, value]
    });
    let mut covers = vec![
        ("saturated red".to_string(), solid_cover([210, 28, 36])),
        (
            "blue beside yellow".to_string(),
            split_cover([30, 70, 220], [235, 200, 30]),
        ),
        ("greyscale with detail".to_string(), grey_detail),
        ("near black".to_string(), solid_cover([10, 10, 12])),
        ("white".to_string(), solid_cover([250, 250, 250])),
    ];
    if let Ok(paths) = std::env::var("COVER_DESIGN_SHEET_SRC") {
        for path in paths.split(':').filter(|path| !path.is_empty()) {
            let texture = gtk4::gdk::Texture::from_filename(path)
                .unwrap_or_else(|error| panic!("could not load {path}: {error}"));
            covers.push((path.to_string(), texture));
        }
    }
    covers
}

/// Where a sheet goes: the named variable, else a file under `target/`.
pub(super) fn sheet_path(variable: &str, default: &str) -> String {
    std::env::var(variable).unwrap_or_else(|_| default.to_string())
}

/// Fills `cr` with the panel's ground for the given appearance.
pub(super) fn paint_ground(cr: &gtk4::cairo::Context, ground: [u8; 3]) {
    cr.set_source_rgb(
        f64::from(ground[0]) / 255.0,
        f64::from(ground[1]) / 255.0,
        f64::from(ground[2]) / 255.0,
    );
    cr.paint().expect("paint the ground");
}

/// Draws the cover as the panel shows it: 184 px, radius 12, at `(x, y)`.
pub(super) fn paint_cover(cr: &gtk4::cairo::Context, texture: &gtk4::gdk::Texture, x: f64, y: f64) {
    let edge = crate::ui::style::tokens::NOW_PLAYING_COVER_SIZE;
    let surface = crate::ui::cover_glow::rasterized_surface(texture, edge).expect("cover raster");
    let size = f64::from(edge);
    let radius = 12.0;
    cr.save().expect("save");
    cr.new_sub_path();
    cr.arc(
        x + size - radius,
        y + radius,
        radius,
        -std::f64::consts::FRAC_PI_2,
        0.0,
    );
    cr.arc(
        x + size - radius,
        y + size - radius,
        radius,
        0.0,
        std::f64::consts::FRAC_PI_2,
    );
    cr.arc(
        x + radius,
        y + size - radius,
        radius,
        std::f64::consts::FRAC_PI_2,
        std::f64::consts::PI,
    );
    cr.arc(
        x + radius,
        y + radius,
        radius,
        std::f64::consts::PI,
        std::f64::consts::PI * 1.5,
    );
    cr.close_path();
    cr.clip();
    cr.set_source_surface(&surface, x, y).expect("cover source");
    cr.paint().expect("paint the cover");
    cr.restore().expect("restore");
}

/// Draws a texture into `cr` through a snapshot, at the given rectangle.
pub(super) fn paint_texture(
    cr: &gtk4::cairo::Context,
    texture: &gtk4::gdk::Texture,
    (x, y, width, height): (f32, f32, f32, f32),
) {
    let snapshot = gtk4::Snapshot::new();
    snapshot.append_texture(texture, &gtk4::graphene::Rect::new(x, y, width, height));
    if let Some(node) = snapshot.to_node() {
        node.draw(cr);
    }
}
