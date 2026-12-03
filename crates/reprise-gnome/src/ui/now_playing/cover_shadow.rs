//! The still shadow behind the Now Playing cover, cast in the cover's own
//! colours (NPP-19).
//!
//! The wide layer is the cover itself: rasterized small, every pixel brought
//! to one low lightness with its hue kept, blurred, and laid below the cover.
//! It is built once per cover from the cover's pixels and never from a colour
//! extracted out of them.

use std::cell::RefCell;

use gtk4::gdk;
use gtk4::glib;
use gtk4::glib::subclass::prelude::ObjectSubclassIsExt;
use gtk4::prelude::*;
use reprise_view::colour::Rgb;
use reprise_view::shadow_tone::shadow_tone;

use super::cover_bloom::texture_from_surface;
use crate::ui::cover_glow;
use crate::ui::style::tokens;

/// The cover is rasterized to this edge before it is toned and blurred.
pub(super) const SHADOW_COVER_EDGE: i32 = 64;
pub(super) const SHADOW_LIGHTNESS: f64 = 0.22;
pub(super) const SHADOW_ALPHA: f64 = 0.60;
/// Transparent room around the raster, so the blur has space to fall off.
pub(super) const SHADOW_MARGIN: i32 = 16;
/// How far the shadow lies below the cover, in widget pixels.
pub(super) const SHADOW_OFFSET_Y: f32 = 12.0;
/// The standard deviation of the former 30 px CSS blur, in raster pixels.
pub(super) const SHADOW_SIGMA: f32 =
    15.0 * SHADOW_COVER_EDGE as f32 / tokens::NOW_PLAYING_COVER_SIZE as f32;
const CANVAS_EDGE: i32 = SHADOW_COVER_EDGE + 2 * SHADOW_MARGIN;
/// The cover's corner radius, scaled to the raster.
const RASTER_RADIUS: f64 = 12.0 * SHADOW_COVER_EDGE as f64 / tokens::NOW_PLAYING_COVER_SIZE as f64;
const NEUTRAL_COVER_GREY: u8 = 128;

/// Where the shadow texture lies in an allocation of the cover's size, as
/// `(x, y, width, height)`. The texture is larger than the allocation: the
/// cover sits `SHADOW_MARGIN` raster pixels inside it.
pub(super) fn shadow_rect(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let scale = tokens::NOW_PLAYING_COVER_SIZE as f32 / SHADOW_COVER_EDGE as f32;
    let edge = CANVAS_EDGE as f32 * scale;
    (
        (width - edge) / 2.0,
        (height - edge) / 2.0 + SHADOW_OFFSET_Y,
        edge,
        edge,
    )
}

mod imp {
    use super::*;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct ShadowArea {
        pub texture: RefCell<Option<gdk::Texture>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ShadowArea {
        const NAME: &'static str = "RepriseNowPlayingCoverShadow";
        type Type = super::ShadowArea;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("reprise-now-playing-cover-shadow");
            class.set_accessible_role(gtk4::AccessibleRole::Presentation);
        }
    }

    impl ObjectImpl for ShadowArea {}

    impl WidgetImpl for ShadowArea {
        fn measure(&self, _orientation: gtk4::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            let edge = tokens::NOW_PLAYING_COVER_SIZE;
            (edge, edge, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let texture = self.texture.borrow().clone();
            let Some(texture) = texture else {
                return;
            };
            let obj = self.obj();
            let (x, y, width, height) = shadow_rect(obj.width() as f32, obj.height() as f32);
            snapshot.append_texture(&texture, &gtk4::graphene::Rect::new(x, y, width, height));
        }
    }
}

glib::wrapper! {
    pub struct ShadowArea(ObjectSubclass<imp::ShadowArea>) @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

#[derive(Clone)]
pub(super) struct CoverShadow {
    area: ShadowArea,
    neutral: Option<gdk::Texture>,
}

impl CoverShadow {
    pub(super) fn new() -> Self {
        let area = glib::Object::new::<ShadowArea>();
        area.set_can_target(false);
        area.set_halign(gtk4::Align::Center);
        area.set_valign(gtk4::Align::Center);
        let neutral = neutral_texture();
        if neutral.is_none() {
            tracing::warn!("Could not build the neutral cover shadow; drawing none");
        }
        let shadow = Self { area, neutral };
        shadow.set_cover(None);
        shadow
    }

    pub(super) fn widget(&self) -> &gtk4::Widget {
        self.area.upcast_ref()
    }

    /// The texture the shadow draws now, for tests.
    #[cfg(test)]
    pub(super) fn texture_for_test(&self) -> Option<gdk::Texture> {
        self.area.imp().texture.borrow().clone()
    }

    pub(super) fn set_cover(&self, texture: Option<&gdk::Texture>) {
        let built = texture.and_then(|cover| {
            let built = shadow_texture_with(cover, SHADOW_LIGHTNESS, SHADOW_ALPHA, SHADOW_SIGMA);
            if built.is_none() {
                tracing::warn!("Could not build the artwork-coloured cover shadow; using neutral");
            }
            built
        });
        self.area
            .imp()
            .texture
            .replace(built.or_else(|| self.neutral.clone()));
        self.area.queue_draw();
    }
}

/// The shadow of `cover` at the given strength: rasterized, toned to
/// `lightness`, clipped to the cover's rounded shape on a transparent canvas,
/// blurred with `sigma` (alpha included) and scaled to `alpha`.
pub(super) fn shadow_texture_with(
    cover: &gdk::Texture,
    lightness: f64,
    alpha: f64,
    sigma: f32,
) -> Option<gdk::Texture> {
    let source = cover_glow::rasterized_surface(cover, SHADOW_COVER_EDGE)?;
    let mut canvas =
        gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, CANVAS_EDGE, CANVAS_EDGE)
            .ok()?;
    {
        let cr = gtk4::cairo::Context::new(&canvas).ok()?;
        let margin = f64::from(SHADOW_MARGIN);
        rounded_rectangle(
            &cr,
            margin,
            margin,
            f64::from(SHADOW_COVER_EDGE),
            RASTER_RADIUS,
        );
        cr.clip();
        cr.set_source_surface(&source, margin, margin).ok()?;
        cr.paint().ok()?;
    }
    canvas.flush();
    tone_pixels(&mut canvas, lightness)?;
    cover_glow::blur_surface_in_place(&mut canvas, sigma)?;
    scale_alpha(&mut canvas, alpha)?;
    let texture = texture_from_surface(&mut canvas)?;
    Some(texture.upcast())
}

/// The same path on a flat mid-grey cover.
fn neutral_texture() -> Option<gdk::Texture> {
    let edge = SHADOW_COVER_EDGE as usize;
    let mut rgba = vec![NEUTRAL_COVER_GREY; edge * edge * 4];
    for alpha in rgba.iter_mut().skip(3).step_by(4) {
        *alpha = u8::MAX;
    }
    let grey: gdk::Texture = gdk::MemoryTexture::new(
        SHADOW_COVER_EDGE,
        SHADOW_COVER_EDGE,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(rgba),
        edge * 4,
    )
    .upcast();
    shadow_texture_with(&grey, SHADOW_LIGHTNESS, SHADOW_ALPHA, SHADOW_SIGMA)
}

/// Sends every pixel of a premultiplied surface through `shadow_tone`.
fn tone_pixels(surface: &mut gtk4::cairo::ImageSurface, lightness: f64) -> Option<()> {
    let mut data = surface.data().ok()?;
    for pixel in data.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        if alpha == 0 {
            continue;
        }
        let straight = |channel: u8| {
            let value = u32::from(channel) * 255 / u32::from(alpha);
            u8::try_from(value.min(255)).unwrap_or(u8::MAX)
        };
        // Cairo's ARgb32 is BGRA in memory on little-endian.
        let toned = shadow_tone(
            Rgb {
                r: straight(pixel[2]),
                g: straight(pixel[1]),
                b: straight(pixel[0]),
            },
            lightness,
        );
        let premultiplied = |channel: u8| {
            u8::try_from(u32::from(channel) * u32::from(alpha) / 255).unwrap_or(u8::MAX)
        };
        pixel[2] = premultiplied(toned.r);
        pixel[1] = premultiplied(toned.g);
        pixel[0] = premultiplied(toned.b);
    }
    Some(())
}

/// Multiplies a premultiplied surface by `alpha`, which keeps it premultiplied.
fn scale_alpha(surface: &mut gtk4::cairo::ImageSurface, alpha: f64) -> Option<()> {
    let mut data = surface.data().ok()?;
    for byte in data.iter_mut() {
        *byte = (f64::from(*byte) * alpha).round().clamp(0.0, 255.0) as u8;
    }
    Some(())
}

fn rounded_rectangle(cr: &gtk4::cairo::Context, x: f64, y: f64, edge: f64, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cr.new_sub_path();
    cr.arc(x + edge - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    cr.arc(x + edge - radius, y + edge - radius, radius, 0.0, FRAC_PI_2);
    cr.arc(x + radius, y + edge - radius, radius, FRAC_PI_2, PI);
    cr.arc(x + radius, y + radius, radius, PI, PI + FRAC_PI_2);
    cr.close_path();
}

#[cfg(test)]
#[path = "cover_shadow_tests.rs"]
mod tests;
