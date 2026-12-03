//! Track-content rendering and the cover transition for `NowPlayingPanel`,
//! split out of `now_playing.rs` to keep that file under the 800-line cap. These
//! stay `NowPlayingPanel` methods — a child-module `impl super::NowPlayingPanel`
//! block reaches the panel's (and `PanelWidgets`') private fields as a
//! descendant — and are exposed `pub(super)` so `now_playing.rs` can still call
//! them.

use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::AnimationExt;
use reprise_core::cover::ThumbnailSize;

use crate::ui::now_playing::cover_bloom::CoverBloom;
use crate::ui::now_playing::cover_cloud::CoverCloud;
use crate::ui::now_playing::cover_loader::CoverLoader;
use crate::ui::now_playing::cover_shadow::CoverShadow;
use crate::ui::now_playing::panel_state::*;
use crate::ui::now_playing::panel_tint::PanelTint;
use crate::ui::playback::external_media::ExternalMedia;
use crate::ui::podcasts::source_image::ArtworkStage;
use crate::ui::style::tokens;

/// Every layer that is made from the artwork: the backdrop, the clouds, the
/// shadow and the ground's cast.
#[derive(Clone)]
struct ArtworkLayers {
    bloom: CoverBloom,
    cloud: CoverCloud,
    shadow: CoverShadow,
    tint: Rc<PanelTint>,
}

impl ArtworkLayers {
    /// A load begins. The backdrop and the clouds let go of the outgoing cover
    /// at once; the shadow and the cast do not, because the cover has not
    /// changed yet. They hold the outgoing cover's state until the load ends in
    /// [`Self::set_cover`], so a skip never shows a grey shadow or a plain
    /// ground in between (NPP-19, NPP-21).
    fn clear_for_load(&self, generation: u64, stage: ArtworkStage) {
        self.bloom.set_cover(None, generation, stage);
        self.cloud.set_cover(None, generation, stage);
    }

    /// The load's outcome: the new cover, or `None` for a cover that does not
    /// exist (none found, the load failed, no track, no image). All four
    /// layers take it, the shadow and the cast included.
    fn set_cover(
        &self,
        texture: Option<&gtk4::gdk::Texture>,
        generation: u64,
        stage: ArtworkStage,
    ) {
        self.bloom.set_cover(texture, generation, stage);
        self.cloud.set_cover(texture, generation, stage);
        self.shadow.set_cover(texture);
        self.tint.set_cover(texture);
    }
}

impl super::NowPlayingPanel {
    /// The outcome of a load that needs no waiting: there is no cover.
    fn set_no_artwork(&self, generation: u64) {
        self.artwork_layers()
            .set_cover(None, generation, ArtworkStage::Primary);
    }

    /// The layers that take the artwork, in a handle the cover callbacks can
    /// own.
    fn artwork_layers(&self) -> ArtworkLayers {
        ArtworkLayers {
            bloom: self.widgets.bloom.clone(),
            cloud: self.widgets.cloud.clone(),
            shadow: self.widgets.shadow.clone(),
            tint: self.widgets.tint.clone(),
        }
    }

    pub(super) fn render_track(&self) {
        self.render_track_with_cover_resolution(|_| {});
    }

    fn render_track_with_cover_resolution(
        &self,
        on_cover_resolved: impl Fn(Option<std::path::PathBuf>) + 'static,
    ) {
        let track = self.loaded_track.borrow().clone();
        let external = self.external_snapshot.borrow().clone();
        let presentation = panel_presentation_with_external(
            track.as_ref(),
            external.as_ref(),
            self.playback_state.get(),
        );
        self.widgets.title.set_label(&presentation.title);
        let (artist, album) = external.as_ref().map_or_else(
            || {
                track.as_ref().map_or(("", ""), |track| {
                    (track.artist.as_str(), track.album.as_str())
                })
            },
            |_| (presentation.subtitle.as_str(), ""),
        );
        self.widgets.artist.set_label(artist);
        self.widgets
            .album
            .set_label(&album_label_text(artist, album));
        self.widgets.artist.set_visible(!artist.trim().is_empty());
        self.widgets.album.set_visible(!album.trim().is_empty());
        if presentation.idle {
            self.widgets.stage.add_css_class("reprise-now-playing-idle");
        } else {
            self.widgets
                .stage
                .remove_css_class("reprise-now-playing-idle");
        }
        // `PLAY-12`: the panel's four link surfaces answer to the same rule as
        // the bar's — operable exactly while something is loaded. `idle` is
        // the panel's own "nothing loaded at all", so a surface can never sit
        // there looking like a link and swallow the click.
        for surface in [
            self.widgets.cover.upcast_ref::<gtk4::Widget>(),
            self.widgets.title.upcast_ref(),
            self.widgets.artist.upcast_ref(),
            self.widgets.album.upcast_ref(),
        ] {
            surface.set_sensitive(!presentation.idle);
        }
        let generation = self.cover_generation.get().wrapping_add(1);
        self.cover_generation.set(generation);
        if let Some(external) = external {
            self.widgets.cover_stack.set_visible_child_name("external");
            while let Some(child) = self.widgets.external_cover.first_child() {
                self.widgets.external_cover.remove(&child);
            }
            let fallback_icon = match external.media {
                ExternalMedia::Podcast { .. } => "audio-input-microphone-symbolic",
                ExternalMedia::Radio { .. } => "audio-volume-high-symbolic",
            };
            let images_allowed = reprise_core::online_sources::network_allowed(
                &self.conn,
                &reprise_core::modules::ARTWORK_MODULE,
            )
            .unwrap_or(false);
            self.artwork_layers()
                .clear_for_load(generation, ArtworkStage::Primary);
            // The shadow and the cast hold the outgoing cover's state until a
            // texture arrives; with no image to wait for, they end here.
            let image_expected = external.carries_music()
                && images_allowed
                && (external.art_url.is_some() || external.fallback_art_url.is_some());
            if !image_expected {
                self.set_no_artwork(generation);
            }
            // The bloom and the clouds want the very texture the cover shows,
            // so they observe that one load instead of starting a second one
            // for the same URL — see `SourceImage::new_observed`. A podcast
            // observes nothing: it keeps the cleared bloom above.
            //
            // The observer is fed on every publish the chain makes, not just
            // the last one: a YouTube item legitimately publishes the
            // show/channel fallback and then the episode's own primary image
            // in the same generation (SRC-11), and the bloom/cloud caches key
            // on `(generation, stage)` precisely so the second publish still
            // lands instead of being mistaken for a repeat of the first.
            let observer = external.carries_music().then(|| {
                let layers = self.artwork_layers();
                let cover_generation = self.cover_generation.clone();
                move |texture: &gtk4::gdk::Texture, stage: ArtworkStage| {
                    if cover_generation.get() == generation {
                        layers.set_cover(Some(texture), generation, stage);
                    }
                }
            });
            let source_image = crate::ui::podcasts::source_image::SourceImage::new_observed(
                crate::ui::podcasts::source_image::ArtworkRequest::new(
                    external.art_url.as_deref(),
                    external.fallback_art_url.as_deref(),
                    (
                        tokens::NOW_PLAYING_COVER_SIZE,
                        tokens::NOW_PLAYING_COVER_SIZE,
                    ),
                    images_allowed,
                    reprise_core::remote_image::CacheScope::Persistent,
                    if external.restored {
                        crate::ui::podcasts::source_image::StartupTiming::AfterQuiet
                    } else {
                        crate::ui::podcasts::source_image::StartupTiming::Immediate
                    },
                ),
                fallback_icon,
                move |texture, stage| {
                    if let Some(observer) = observer.as_ref() {
                        observer(texture, stage);
                    }
                },
            );
            source_image
                .widget()
                .add_css_class("reprise-now-playing-cover");
            self.widgets.external_cover.append(source_image.widget());
            on_cover_resolved(None);
            return;
        }
        self.widgets.cover_stack.set_visible_child_name("track");
        CoverLoader::set_placeholder(&self.widgets.cover);
        // A track's own cover is never staged: it is always the one and only
        // image for its generation, so it is always `Primary`.
        self.artwork_layers()
            .clear_for_load(generation, ArtworkStage::Primary);
        if let Some(track) = track {
            let layers = self.artwork_layers();
            let cover_widget = self.widgets.cover.clone();
            let cover_generation = self.cover_generation.clone();
            self.cover_loader.load_into_now_playing(
                &self.widgets.cover,
                &track.path,
                ThumbnailSize::Full,
                generation,
                &self.cover_generation,
                move |resolved_path| {
                    // The loader guards its answers by this same generation;
                    // a track that has been replaced since must still never
                    // reach the layers, whatever path it took to get here.
                    if cover_generation.get() != generation {
                        return;
                    }
                    // `load_target` already set `cover_widget`'s paintable to
                    // the decoded texture before invoking this callback (same
                    // generation), so reuse it instead of decoding the
                    // full-resolution file a second time. Only fall back to a
                    // fresh decode if the paintable isn't a texture for some
                    // reason (e.g. still showing the placeholder icon).
                    if let Some(resolved_path) = resolved_path.as_ref() {
                        let texture = cover_widget
                            .paintable()
                            .and_downcast::<gtk4::gdk::Texture>()
                            .or_else(|| gtk4::gdk::Texture::from_filename(resolved_path).ok());
                        layers.set_cover(texture.as_ref(), generation, ArtworkStage::Primary);
                    } else {
                        // This is the current track's final outcome: it has
                        // no artwork, so the layers go neutral.
                        layers.set_cover(None, generation, ArtworkStage::Primary);
                    }
                    on_cover_resolved(resolved_path);
                },
            );
        } else {
            self.set_no_artwork(generation);
            on_cover_resolved(None);
        }
    }

    pub(super) fn animate_cover_change(self: &Rc<Self>) {
        let visible_cover = if self.cover_transition_active.get() {
            &self.widgets.outgoing_cover
        } else {
            &self.widgets.cover
        };
        let outgoing_paintable = visible_cover.paintable();
        let outgoing_icon = visible_cover.icon_name();
        self.cancel_cover_animation();
        let generation = self.cover_animation_generation.get().wrapping_add(1);
        self.cover_animation_generation.set(generation);
        self.cover_transition_active.set(true);
        if let Some(paintable) = outgoing_paintable {
            self.widgets.outgoing_cover.set_paintable(Some(&paintable));
        } else {
            self.widgets
                .outgoing_cover
                .set_icon_name(outgoing_icon.as_deref());
        }
        self.widgets.outgoing_cover.set_visible(true);
        self.widgets.outgoing_cover.set_opacity(1.0);

        let panel = Rc::downgrade(self);
        self.render_track_with_cover_resolution(move |_| {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            if panel.cover_animation_generation.get() == generation {
                panel.start_cover_fade(generation);
            }
        });
    }

    fn start_cover_fade(self: &Rc<Self>, generation: u64) {
        let target = adw::CallbackAnimationTarget::new({
            let cover = self.widgets.outgoing_cover.clone();
            move |value| cover.set_opacity(value)
        });
        let transition = crate::ui::motion::timed(
            &self.widgets.outgoing_cover,
            1.0,
            0.0,
            crate::ui::motion::STANDARD,
            target,
        );
        let panel = Rc::downgrade(self);
        transition.connect_done(move |_| {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            if panel.cover_animation_generation.get() != generation {
                return;
            }
            panel.cover_animation.borrow_mut().take();
            panel.cover_transition_active.set(false);
            panel.widgets.outgoing_cover.set_opacity(0.0);
            panel.widgets.outgoing_cover.set_visible(false);
        });
        *self.cover_animation.borrow_mut() = Some(transition.clone());
        transition.play();
    }

    pub(super) fn cancel_cover_animation(&self) {
        self.cover_animation_generation
            .set(self.cover_animation_generation.get().wrapping_add(1));
        let previous = self.cover_animation.borrow_mut().take();
        if let Some(animation) = previous {
            animation.skip();
        }
        self.cover_transition_active.set(false);
        self.widgets.outgoing_cover.set_opacity(0.0);
        self.widgets.outgoing_cover.set_visible(false);
    }

    #[cfg(test)]
    pub(super) fn has_cover_transition(&self) -> bool {
        self.cover_transition_active.get()
    }
}
