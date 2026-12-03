//! The cast the Now Playing column's ground takes from its cover (NPP-21).
//!
//! The cast is painted: the stage appends one colour rectangle over the ground
//! the stylesheet already drew, and the scrim under the clouds ends in the same
//! colour. Nothing here restyles anything, because a provider reload restyles
//! the whole window and a cover changes every few minutes.
//!
//! The colour is the cover's mean in linear light, leaned onto the ground at
//! the ground's own luminance (`reprise_view::ground_tint`), so the text keeps
//! the contrast the stylesheet verified. It changes when the cover changes and
//! at no other time.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::glib::subclass::prelude::ObjectSubclassIsExt;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::AnimationExt;
use reprise_view::colour::{from_linear, srgb_channel_to_linear, Rgb};
use reprise_view::ground_tint::{ground_tint, TINT_CHROMA_CAP};

use crate::ui::cover_glow;
use crate::ui::motion;

/// The cover is read at this edge; a mean needs no more.
const MEAN_EDGE: i32 = 16;
/// A mean that carries no cast: a mid grey.
const NO_CAST: [f64; 3] = [0.18, 0.18, 0.18];
/// Two means closer than this in every linear channel are the same cover
/// delivered again, for instance at a higher artwork stage.
const SAME_MEAN_TOLERANCE: f64 = 0.002;
/// The stage's own `border-left` (`surface_css.rs`). GTK hands the snapshot an
/// origin inside it, so the cast starts where the border ends and is that much
/// narrower than the allocation.
const STAGE_BORDER_LEFT: f32 = 1.0;

/// Whether two means are the same colour for the purpose of starting a fade.
fn same_mean(first: [f64; 3], second: [f64; 3]) -> bool {
    first
        .iter()
        .zip(second)
        .all(|(first, second)| (first - second).abs() < SAME_MEAN_TOLERANCE)
}

fn lerp(from: [f64; 3], to: [f64; 3], progress: f64) -> [f64; 3] {
    std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * progress)
}

/// The mean colour of a cover in linear light, weighted by coverage.
fn mean_of(texture: &gdk::Texture) -> Option<[f64; 3]> {
    let mut surface = cover_glow::rasterized_surface(texture, MEAN_EDGE)?;
    surface.flush();
    let data = surface.data().ok()?;
    let (mut sum, mut weight) = ([0.0_f64; 3], 0.0_f64);
    for pixel in data.as_chunks::<4>().0 {
        let alpha = f64::from(pixel[3]) / 255.0;
        if alpha <= 0.0 {
            continue;
        }
        // Cairo's ARgb32 is premultiplied BGRA in memory on little-endian.
        for (slot, channel) in sum.iter_mut().zip([pixel[2], pixel[1], pixel[0]]) {
            let straight = (f64::from(channel) / 255.0 / alpha).min(1.0);
            *slot += srgb_channel_to_linear(straight) * alpha;
        }
        weight += alpha;
    }
    (weight > 0.0).then(|| sum.map(|channel| channel / weight))
}

/// The shared state behind the stage's ground and the scrim's end colour.
pub(super) struct PanelTint {
    /// The mean the fade runs from and to, in linear light.
    from: Cell<[f64; 3]>,
    to: Cell<[f64; 3]>,
    /// 0 is `from`, 1 is `to`.
    progress: Cell<f64>,
    /// The current cover's own mean, whatever the backdrop is doing.
    cover: Cell<[f64; 3]>,
    resting: Cell<bool>,
    animation: RefCell<Option<adw::TimedAnimation>>,
    /// Everything that has to be drawn again when the colour moves; the first
    /// one also hosts the animation.
    watched: RefCell<Vec<glib::WeakRef<gtk4::Widget>>>,
}

impl PanelTint {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self {
            from: Cell::new(NO_CAST),
            to: Cell::new(NO_CAST),
            progress: Cell::new(1.0),
            cover: Cell::new(NO_CAST),
            resting: Cell::new(false),
            animation: RefCell::new(None),
            watched: RefCell::new(Vec::new()),
        })
    }

    /// Registers a widget that paints this ground and so must be redrawn when
    /// it moves.
    pub(super) fn watch(&self, widget: &impl IsA<gtk4::Widget>) {
        self.watched
            .borrow_mut()
            .push(widget.upcast_ref().downgrade());
    }

    /// The ground as it is painted now, for the current theme and appearance.
    /// The plain ground is read every time, so a theme or appearance switch
    /// needs no signal.
    pub(super) fn ground(&self) -> [u8; 3] {
        let plain = crate::ui::style::accent::sidebar_background_rgb();
        let mean = lerp(self.from.get(), self.to.get(), self.progress.get());
        let tinted = ground_tint(
            Rgb {
                r: from_linear(mean[0]),
                g: from_linear(mean[1]),
                b: from_linear(mean[2]),
            },
            Rgb {
                r: plain[0],
                g: plain[1],
                b: plain[2],
            },
            TINT_CHROMA_CAP,
        );
        [tinted.r, tinted.g, tinted.b]
    }

    /// The ground when it differs from the plain one, else `None`.
    pub(super) fn cast_over_plain(&self) -> Option<[u8; 3]> {
        let ground = self.ground();
        (ground != crate::ui::style::accent::sidebar_background_rgb()).then_some(ground)
    }

    /// The new cover; `None` is a cover without artwork and casts nothing.
    pub(super) fn set_cover(self: &Rc<Self>, texture: Option<&gdk::Texture>) {
        let mean = texture.and_then(mean_of).unwrap_or(NO_CAST);
        self.cover.set(mean);
        self.retarget();
    }

    /// The backdrop rests (Song Visuals off, not music, column hidden): so does
    /// the cast.
    pub(super) fn set_resting(self: &Rc<Self>, resting: bool) {
        self.resting.set(resting);
        self.retarget();
    }

    fn effective(&self) -> [f64; 3] {
        if self.resting.get() {
            NO_CAST
        } else {
            self.cover.get()
        }
    }

    /// Moves towards the effective mean: a cross-fade with the Ambient token,
    /// or at once without animations. A running fade is replaced from where it
    /// stands, never stacked.
    fn retarget(self: &Rc<Self>) {
        let target = self.effective();
        if same_mean(self.to.get(), target) {
            return;
        }
        let shown = lerp(self.from.get(), self.to.get(), self.progress.get());
        let host = self
            .watched
            .borrow()
            .first()
            .and_then(glib::WeakRef::upgrade);
        let Some(host) = host.filter(|_| motion::animations_enabled()) else {
            self.animation.borrow_mut().take();
            self.from.set(target);
            self.to.set(target);
            self.progress.set(1.0);
            self.queue_redraws();
            return;
        };
        let weak = Rc::downgrade(self);
        let animation = motion::timed(
            &host,
            0.0,
            1.0,
            motion::AMBIENT,
            adw::CallbackAnimationTarget::new(move |progress| {
                if let Some(tint) = weak.upgrade() {
                    tint.progress.set(progress);
                    tint.queue_redraws();
                }
            }),
        );
        // Replacing skips the old fade to its end, which writes the old
        // progress; the new endpoints are set after it.
        motion::replace_animation(&self.animation, animation.clone());
        self.from.set(shown);
        self.to.set(target);
        self.progress.set(0.0);
        animation.play();
    }

    fn queue_redraws(&self) {
        let widgets = self
            .watched
            .borrow()
            .iter()
            .filter_map(glib::WeakRef::upgrade)
            .collect::<Vec<_>>();
        for widget in widgets {
            widget.queue_draw();
        }
    }

    #[cfg(test)]
    pub(super) fn set_mean_for_test(self: &Rc<Self>, mean: [f64; 3]) {
        self.cover.set(mean);
        self.retarget();
    }

    #[cfg(test)]
    pub(super) fn fade_requested_for_test(&self, mean: [f64; 3]) -> bool {
        !same_mean(self.to.get(), mean)
    }
}

mod imp {
    use super::*;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct TintedStage {
        pub(super) tint: RefCell<Option<Rc<PanelTint>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for TintedStage {
        const NAME: &'static str = "RepriseNowPlayingTintedStage";
        type Type = super::TintedStage;
        type ParentType = gtk4::Box;
    }

    impl ObjectImpl for TintedStage {}

    impl WidgetImpl for TintedStage {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            // GTK has painted the stylesheet's ground before this runs and
            // paints the children after the chain-up below.
            let tint = self.tint.borrow().clone();
            if let Some([red, green, blue]) = tint.and_then(|tint| tint.cast_over_plain()) {
                let obj = self.obj();
                let colour = gdk::RGBA::new(
                    srgb_fraction(red),
                    srgb_fraction(green),
                    srgb_fraction(blue),
                    1.0,
                );
                snapshot.append_color(
                    &colour,
                    &gtk4::graphene::Rect::new(
                        0.0,
                        0.0,
                        obj.width() as f32 - STAGE_BORDER_LEFT,
                        obj.height() as f32,
                    ),
                );
            }
            self.parent_snapshot(snapshot);
        }
    }

    impl BoxImpl for TintedStage {}

    /// `gdk::RGBA` channels are sRGB fractions of the 8-bit value.
    fn srgb_fraction(channel: u8) -> f32 {
        f32::from(channel) / 255.0
    }
}

glib::wrapper! {
    pub struct TintedStage(ObjectSubclass<imp::TintedStage>) @extends gtk4::Box, gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget, gtk4::Orientable;
}

impl TintedStage {
    /// A vertical box that paints `tint`'s ground over the stylesheet's.
    pub(super) fn new(tint: &Rc<PanelTint>) -> Self {
        let stage: Self = glib::Object::builder()
            .property("orientation", gtk4::Orientation::Vertical)
            .property("spacing", 0)
            .build();
        stage.imp().tint.replace(Some(tint.clone()));
        tint.watch(&stage);
        stage
    }
}

#[cfg(test)]
#[path = "panel_tint_tests.rs"]
mod tests;
