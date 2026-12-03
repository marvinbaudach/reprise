//! The now-playing bloom: an out-of-focus, enlarged copy of the current cover
//! lying behind the cover, breathing with the bass.
//!
//! Honest by construction — the colour comes from the artwork itself, not from
//! a hue derived from it. The blur is bought once per track: the cover is
//! rasterized to a 64 px square, Gaussian-blurred, and handed to the renderer
//! as a texture. The renderer enlarges the already-blurred result. There is no
//! blur node in the snapshot path and nothing per frame but an alpha and scale.
//!
//! Those two are all a frame ever changes, so a frame costs a snapshot and not
//! a rasterization: `cover_bloom_area` places the texture, and the widget it
//! replaced — a `GtkDrawingArea` re-painting the blurred cover through Cairo
//! every frame — was the larger half of the app's whole idle cost on a GPU.
//!
//! While playing, the spectrum events are the frame source (they arrive every
//! 11.6 ms) — no tick callback runs. The only tick here drives the slow breath
//! while playback is paused, and it stops the moment it is not needed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::cairo;
use gtk4::prelude::*;
use reprise_core::playback::PlaybackState;

use super::cover_bloom_area::BloomArea;
use crate::ui::podcasts::source_image::ArtworkStage;
use crate::ui::{cover_glow, style::tokens};

type OnFrame = Rc<dyn Fn(i64)>;
/// Height of the bloom band. It ends where the title block begins, so the
/// cover-derived light cannot paint behind text.
pub(super) const BLOOM_HEIGHT: f64 = tokens::NOW_PLAYING_ARTWORK_BAND as f64;
/// The bloom remains at full strength through the cover's bottom edge.
pub(super) const BLOOM_FULL_STRENGTH_Y: f64 =
    tokens::NOW_PLAYING_HEAD_TOP as f64 + tokens::NOW_PLAYING_COVER_SIZE as f64;
/// Width as a share of the panel width. The overflow is clipped by the panel.
pub(super) const BLOOM_WIDTH_FACTOR: f64 = 1.24;

const REST_OPACITY: f64 = 0.06;
const OPACITY_PER_PRESSURE: f64 = 0.20;
const OPACITY_PER_SWELL: f64 = 0.22;
const LIGHT_REST_OPACITY: f64 = 0.14;
const LIGHT_OPACITY_PER_PRESSURE: f64 = 0.26;
const LIGHT_OPACITY_PER_SWELL: f64 = 0.24;
const DARK_OPACITY_CAP: f64 = 0.46;
const LIGHT_OPACITY_CAP: f64 = 0.60;
const REST_SCALE: f64 = 1.0;
const SCALE_PER_SWELL: f64 = 0.025;

/// A reading that moves the alpha by less than this cannot be seen and does not
/// earn a redraw.
const LIGHT_EPSILON: f64 = 0.01;
/// Redraw interval (µs) of the paused breath. A six-second sine does not need
/// sixty frames a second; the slow envelope only needs this tick as a clock.
const BREATH_FRAME_INTERVAL_US: i64 = 33_000;

#[derive(Clone, Copy, Debug, PartialEq)]
struct BloomOpacityModel {
    rest: f64,
    per_pressure: f64,
    per_swell: f64,
    cap: f64,
}

fn bloom_opacity_model(is_dark: bool) -> BloomOpacityModel {
    if is_dark {
        BloomOpacityModel {
            rest: REST_OPACITY,
            per_pressure: OPACITY_PER_PRESSURE,
            per_swell: OPACITY_PER_SWELL,
            cap: DARK_OPACITY_CAP,
        }
    } else {
        BloomOpacityModel {
            rest: LIGHT_REST_OPACITY,
            per_pressure: LIGHT_OPACITY_PER_PRESSURE,
            per_swell: LIGHT_OPACITY_PER_SWELL,
            cap: LIGHT_OPACITY_CAP,
        }
    }
}

pub(super) fn bloom_opacity(pressure: f64, swell: f64, is_dark: bool) -> f64 {
    let model = bloom_opacity_model(is_dark);
    (model.rest
        + model.per_pressure * pressure.clamp(0.0, 1.0)
        + model.per_swell * swell.clamp(0.0, 1.0))
    .min(model.cap)
}

/// Vertical alpha ramp of the bloom: 1.0 above `full`, 0.0 at `band`, linear
/// in between. The band's bottom edge is where the title block begins, so the
/// bloom is gone before it instead of being hard-clipped there.
pub(super) fn bloom_falloff(y: f64, full: f64, band: f64) -> f64 {
    if y <= full {
        return 1.0;
    }
    if y >= band {
        return 0.0;
    }
    (band - y) / (band - full)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BloomMaskStop {
    pub(super) offset: f64,
    pub(super) alpha: f64,
}

impl BloomMaskStop {
    pub(super) const fn new(offset: f64, alpha: f64) -> Self {
        Self { offset, alpha }
    }
}

pub(super) fn bloom_mask_stops(band: f64) -> [BloomMaskStop; 3] {
    let full_offset = (BLOOM_FULL_STRENGTH_Y / band).clamp(0.0, 1.0);
    let opaque_alpha = bloom_falloff(0.0, BLOOM_FULL_STRENGTH_Y, band);
    let clear_alpha = bloom_falloff(band, BLOOM_FULL_STRENGTH_Y, band);
    [
        BloomMaskStop::new(0.0, opaque_alpha),
        BloomMaskStop::new(full_offset, opaque_alpha),
        BloomMaskStop::new(1.0, clear_alpha),
    ]
}

pub(super) fn bloom_mask_needs_rebuild(
    cached_size: Option<(i32, i32)>,
    width: i32,
    band: i32,
) -> bool {
    cached_size != Some((width, band))
}

pub(super) fn bloom_scale(swell: f64) -> f64 {
    REST_SCALE + SCALE_PER_SWELL * swell.clamp(0.0, 1.0)
}

/// The blurred surface is cached against the panel's cover generation, which is
/// bumped once per rendered track. The key also carries the artwork stage: the
/// same generation legitimately publishes a fallback (show/channel) texture
/// and then a primary (episode) texture, and a generation-only key would
/// mistake the second publish for a repeat of the first and drop it — leaving
/// the bloom stuck on the fallback image (SRC-11).
pub(super) fn needs_rebuild(
    cached: Option<(u64, ArtworkStage)>,
    generation: u64,
    stage: ArtworkStage,
) -> bool {
    cached != Some((generation, stage))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Reacting to the live reading.
    Live,
    /// Slow breath while a track is loaded but not playing.
    Breathing,
    /// Held at the rest value: Visual tab open, plugin off, or panel hidden.
    Pinned,
}

struct Inner {
    generation: Cell<Option<(u64, ArtworkStage)>>,
    swell: Cell<f64>,
    pressure: Cell<f64>,
    mode: Cell<Mode>,
    last_breath_frame_us: Cell<i64>,
    tick_id: RefCell<Option<gtk4::TickCallbackId>>,
    on_frame: RefCell<Option<OnFrame>>,
}

#[derive(Clone)]
pub(super) struct CoverBloom {
    area: BloomArea,
    inner: Rc<Inner>,
}

/// The blurred 64 px surface as something the renderer can keep.
///
/// Built once per track. The data guard locks the surface for as long as it
/// lives, so it is dropped before the texture leaves this function.
pub(super) fn texture_from_surface(
    surface: &mut cairo::ImageSurface,
) -> Option<gtk4::gdk::MemoryTexture> {
    let width = surface.width();
    let height = surface.height();
    let stride = surface.stride() as usize;
    match surface.data() {
        Ok(data) => {
            let bytes = gtk4::glib::Bytes::from(&*data);
            Some(gtk4::gdk::MemoryTexture::new(
                width,
                height,
                // Cairo's ARgb32 is premultiplied BGRA on little-endian.
                gtk4::gdk::MemoryFormat::B8g8r8a8Premultiplied,
                &bytes,
                stride,
            ))
        }
        Err(error) => {
            tracing::warn!(%error, "bloom: blurred cover surface was not readable");
            None
        }
    }
}

impl CoverBloom {
    pub(super) fn new() -> Self {
        let area = BloomArea::new();
        let inner = Rc::new(Inner {
            generation: Cell::new(None),
            swell: Cell::new(0.0),
            pressure: Cell::new(0.0),
            mode: Cell::new(Mode::Pinned),
            last_breath_frame_us: Cell::new(0),
            tick_id: RefCell::new(None),
            on_frame: RefCell::new(None),
        });
        let bloom = Self { area, inner };
        bloom.apply_light();
        bloom
    }

    pub(super) fn widget(&self) -> &BloomArea {
        &self.area
    }

    pub(super) fn set_on_frame(&self, callback: impl Fn(i64) + 'static) {
        *self.inner.on_frame.borrow_mut() = Some(Rc::new(callback));
    }

    /// A resolved cover texture, or `None` for external media, a placeholder,
    /// or no track. Without a texture the bloom stays off — it never falls back
    /// to a substitute colour, because a colour that is not in the artwork is
    /// exactly the dishonesty this effect exists to avoid.
    ///
    /// `stage` distinguishes a show/channel fallback texture from the
    /// episode's own primary texture within the same generation — see
    /// [`needs_rebuild`].
    pub(super) fn set_cover(
        &self,
        texture: Option<&gtk4::gdk::Texture>,
        generation: u64,
        stage: ArtworkStage,
    ) {
        match texture {
            Some(texture) => {
                if !needs_rebuild(self.inner.generation.get(), generation, stage) {
                    return;
                }
                let blurred = cover_glow::blurred_surface(texture, cover_glow::BLUR_EDGE)
                    .as_mut()
                    .and_then(texture_from_surface);
                self.area
                    .set_texture(blurred.as_ref().map(gtk4::prelude::Cast::upcast_ref));
                self.inner.generation.set(Some((generation, stage)));
            }
            None => {
                self.area.set_texture(None);
                self.inner.generation.set(None);
            }
        }
        self.apply_light();
    }

    #[cfg(test)]
    pub(super) fn has_cover_for_test(&self) -> bool {
        self.area.has_texture()
    }

    /// The blurred texture currently painted, and the `(generation, stage)`
    /// pair it was accepted for — lets a test tell an episode's artwork apart
    /// from its show/channel fallback without depending on internal timing.
    #[cfg(test)]
    pub(super) fn accepted_cover_for_test(
        &self,
    ) -> Option<(gtk4::gdk::Texture, (u64, ArtworkStage))> {
        let generation = self.inner.generation.get()?;
        let texture = self.area.texture_for_test()?;
        Some((texture, generation))
    }

    pub(super) fn set_light(&self, pressure: f64, swell: f64) {
        if self.inner.mode.get() == Mode::Pinned {
            return;
        }
        let pressure = pressure.clamp(0.0, 1.0);
        let swell = swell.clamp(0.0, 1.0);
        if (self.inner.swell.get() - swell).abs() < LIGHT_EPSILON
            && (self.inner.pressure.get() - pressure).abs() < LIGHT_EPSILON
        {
            return;
        }
        self.inner.swell.set(swell);
        self.inner.pressure.set(pressure);
        self.apply_light();
    }

    /// Hands the current reading to the surface. The whole per-frame cost.
    fn apply_light(&self) {
        let is_dark = libadwaita::StyleManager::default().is_dark();
        let (opacity, scale) = match self.inner.mode.get() {
            Mode::Live | Mode::Breathing => (
                bloom_opacity(self.inner.pressure.get(), self.inner.swell.get(), is_dark),
                bloom_scale(self.inner.swell.get()),
            ),
            Mode::Pinned => (bloom_opacity(0.0, 0.0, is_dark), bloom_scale(0.0)),
        };
        self.area.set_light(opacity, scale);
    }

    fn notify_frame(&self, frame_time_us: i64) {
        let callback = self.inner.on_frame.borrow().clone();
        if let Some(callback) = callback {
            callback(frame_time_us);
        }
    }

    pub(super) fn set_playback_state(&self, state: PlaybackState) {
        let mode = if state == PlaybackState::Playing {
            Mode::Live
        } else {
            Mode::Breathing
        };
        self.apply_mode(mode);
    }

    /// Holds the bloom at its rest value while the Visual tab is open (that tab
    /// runs its own light language and two systems pulsing in different colours
    /// against each other is the failure case) or the plugin is off.
    pub(super) fn set_pinned(&self, pinned: bool) {
        if pinned {
            self.apply_mode(Mode::Pinned);
        }
        // Un-pinning restores the mode the next state update brings; the panel
        // re-sends the playback state, so there is nothing to remember here.
    }

    fn apply_mode(&self, mode: Mode) {
        if mode == Mode::Pinned {
            self.notify_frame(0);
        }
        if self.inner.mode.get() == mode {
            return;
        }
        self.inner.mode.set(mode);
        if mode == Mode::Pinned {
            self.inner.swell.set(0.0);
            self.inner.pressure.set(0.0);
        }
        if mode == Mode::Breathing {
            self.inner.last_breath_frame_us.set(0);
            self.start_breath();
        } else {
            self.stop_breath();
        }
        self.apply_light();
    }

    fn start_breath(&self) {
        if self.inner.tick_id.borrow().is_some() {
            return;
        }
        let inner = self.inner.clone();
        let bloom = self.clone();
        let id = self.area.add_tick_callback(move |_, clock| {
            if inner.mode.get() != Mode::Breathing {
                *inner.tick_id.borrow_mut() = None;
                return gtk4::glib::ControlFlow::Break;
            }
            let now = clock.frame_time();
            let last = inner.last_breath_frame_us.get();
            if last != 0 && now - last < BREATH_FRAME_INTERVAL_US {
                return gtk4::glib::ControlFlow::Continue;
            }
            inner.last_breath_frame_us.set(now);
            let callback = inner.on_frame.borrow().clone();
            if let Some(callback) = callback {
                callback(now);
            }
            bloom.apply_light();
            gtk4::glib::ControlFlow::Continue
        });
        *self.inner.tick_id.borrow_mut() = Some(id);
    }

    fn stop_breath(&self) {
        if let Some(id) = self.inner.tick_id.borrow_mut().take() {
            id.remove();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_bloom_stays_stronger_while_dark_regains_presence() {
        let dark = bloom_opacity_model(true);
        let light = bloom_opacity_model(false);

        assert_eq!(dark.rest, 0.06);
        assert_eq!(dark.per_pressure, 0.20);
        assert_eq!(dark.per_swell, 0.22);
        assert_eq!(dark.cap, 0.46);
        assert_eq!(light.rest, 0.14);
        assert_eq!(light.per_pressure, 0.26);
        assert_eq!(light.per_swell, 0.24);
        assert_eq!(light.cap, 0.60);
        assert!(light.rest > dark.rest);
    }

    #[test]
    fn npp_18_bloom_falloff_is_full_then_monotonic_and_clamped_to_the_band() {
        let full = BLOOM_FULL_STRENGTH_Y;
        let band = BLOOM_HEIGHT;

        assert_eq!(bloom_falloff(-20.0, full, band), 1.0);
        assert_eq!(bloom_falloff(full, full, band), 1.0);
        assert_eq!(bloom_falloff((full + band) / 2.0, full, band), 0.5);
        assert_eq!(bloom_falloff(band, full, band), 0.0);
        assert_eq!(bloom_falloff(band + 20.0, full, band), 0.0);

        let samples = (0..=10)
            .map(|step| bloom_falloff(full + (band - full) * f64::from(step) / 10.0, full, band))
            .collect::<Vec<_>>();
        assert!(samples.windows(2).all(|pair| pair[0] >= pair[1]));
    }

    #[test]
    fn npp_18_bloom_mask_stops_fade_outward_and_resize_rebuilds_cache() {
        let band = 280.0;
        let stops = bloom_mask_stops(band);

        assert_eq!(stops[0], BloomMaskStop::new(0.0, 1.0));
        assert_eq!(
            stops[1],
            BloomMaskStop::new(BLOOM_FULL_STRENGTH_Y / band, 1.0)
        );
        assert_eq!(stops[2], BloomMaskStop::new(1.0, 0.0));

        let taller_band = 400.0;
        assert_eq!(
            bloom_mask_stops(taller_band),
            [
                BloomMaskStop::new(0.0, 1.0),
                BloomMaskStop::new(BLOOM_FULL_STRENGTH_Y / taller_band, 1.0),
                BloomMaskStop::new(1.0, 0.0),
            ]
        );

        let clamped_band = BLOOM_FULL_STRENGTH_Y / 2.0;
        assert_eq!(
            bloom_mask_stops(clamped_band),
            [
                BloomMaskStop::new(0.0, 1.0),
                BloomMaskStop::new(1.0, 1.0),
                BloomMaskStop::new(1.0, 1.0),
            ]
        );

        assert!(bloom_mask_needs_rebuild(None, 900, 280));
        assert!(!bloom_mask_needs_rebuild(Some((900, 280)), 900, 280));
        assert!(bloom_mask_needs_rebuild(Some((900, 280)), 901, 280));
        assert!(bloom_mask_needs_rebuild(Some((900, 280)), 900, 279));
    }

    #[test]
    fn ac_24_bloom_adds_a_swell_on_top_of_a_pressure_bed() {
        // Silence: the rest value, and nothing else.
        assert!((bloom_opacity(0.0, 0.0, true) - 0.06).abs() < 1e-9);
        // A held breakdown: no attack left, but the light stays up.
        assert!((bloom_opacity(0.9, 0.0, true) - 0.24).abs() < 1e-9);
        // A broad swell on a lit bed.
        assert!((bloom_opacity(0.85, 0.8, true) - 0.406).abs() < 1e-9);
        // Both at full: the settled appearance caps.
        assert!((bloom_opacity(1.0, 1.0, true) - 0.46).abs() < 1e-9);
        assert!((bloom_opacity(1.0, 1.0, false) - 0.60).abs() < 1e-9);
        assert!((bloom_opacity(1.0, 0.0, true) - 0.26).abs() < 1e-9);
        // The bed alone must never out-shine bed plus hit.
        assert!(bloom_opacity(1.0, 0.0, true) < bloom_opacity(1.0, 1.0, true));

        assert!((bloom_scale(0.0) - 1.0).abs() < 1e-9);
        assert!((bloom_scale(1.0) - 1.025).abs() < 1e-9);

        // Out-of-range readings clamp, never extrapolate.
        assert!((bloom_opacity(4.0, 4.0, true) - 0.46).abs() < 1e-9);
        assert!((bloom_opacity(-1.0, -1.0, true) - 0.06).abs() < 1e-9);
    }

    #[test]
    fn ac_24_blurred_cover_is_rebuilt_once_per_track_change() {
        // The cache is keyed on the panel's cover generation, which the panel
        // bumps exactly once per rendered track. Same generation must never
        // pay for a second rasterization.
        assert!(needs_rebuild(None, 7, ArtworkStage::Primary));
        assert!(!needs_rebuild(
            Some((7, ArtworkStage::Primary)),
            7,
            ArtworkStage::Primary
        ));
        assert!(needs_rebuild(
            Some((7, ArtworkStage::Primary)),
            8,
            ArtworkStage::Primary
        ));
        // Generations wrap; a wrapped value is still a change.
        assert!(needs_rebuild(
            Some((u64::MAX, ArtworkStage::Primary)),
            0,
            ArtworkStage::Primary
        ));
        // The same generation may publish a fallback (show/channel) texture
        // and then a primary (episode) texture — SRC-11. Only the identical
        // `(generation, stage)` pair is a no-op; a stage change within the
        // same generation must still rebuild.
        assert!(needs_rebuild(
            Some((7, ArtworkStage::Fallback)),
            7,
            ArtworkStage::Primary
        ));
        assert!(!needs_rebuild(
            Some((7, ArtworkStage::Fallback)),
            7,
            ArtworkStage::Fallback
        ));
    }
}
