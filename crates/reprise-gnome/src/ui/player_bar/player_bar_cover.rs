//! Cover, metadata links, and the shared track-change crossfade for PlayerBar.
//!
//! Kept beside `player_bar.rs` so cover behavior does not push the main surface
//! past the project's 800-line code-file cap.

use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita::prelude::AnimationExt;

use crate::ui::playing_links::{self, LinkLabels};
use crate::ui::{cover_loader::CoverLoader, motion, strings};

use super::PlayerBar;

impl PlayerBar {
    /// The cover thumbnail widget — the controller feeds it through the shared
    /// `CoverLoader` after `set_track`.
    pub fn cover_image(&self) -> &gtk4::Image {
        &self.cover
    }

    /// Resets the cover and its lift when no track remains active.
    pub fn clear_cover(&self) {
        CoverLoader::set_placeholder(&self.cover);
        self.reset_cover_swell();
    }

    pub fn set_on_title_click<F: Fn() + 'static>(&self, f: F) {
        *self.on_title_click.borrow_mut() = Some(Rc::new(f));
    }

    /// Registers the GRID-5 callback for cover link activation.
    pub fn connect_cover_clicked<F: Fn() + 'static>(&self, f: F) {
        *self.on_cover_click.borrow_mut() = Some(Rc::new(f));
    }

    /// Registers a callback invoked when the user clicks the artist label.
    pub fn connect_artist_clicked<F: Fn() + 'static>(&self, f: F) {
        *self.on_artist_click.borrow_mut() = Some(Rc::new(f));
    }

    /// Shows `title`/`artist` and starts their shared 250 ms crossfade.
    ///
    /// The crossfade belongs to the track *change*. Re-feeding the pair the
    /// bar already carries — a tag edit on the playing track re-reads title
    /// and artist whichever field was edited, and re-announcing the loaded
    /// track re-sends both — names nothing new, so cover and metadata stay
    /// where they are. The link labels are applied either way: they follow
    /// the playback mode, which can change under an unchanged track.
    pub fn set_track(&self, title: &str, artist: &str, links: LinkLabels) {
        self.apply_link_labels(links, true);
        let unchanged = {
            let displayed = self.displayed_track.borrow();
            displayed.0 == title && displayed.1 == artist
        };
        if unchanged {
            return;
        }
        *self.displayed_track.borrow_mut() = (title.to_owned(), artist.to_owned());
        self.animate_track_change(title, artist);
    }

    /// `PLAY-12`: the three metadata surfaces always name their current target
    /// and are operable exactly while something is loaded.
    fn apply_link_labels(&self, links: LinkLabels, sensitive: bool) {
        let title_link = strings::text(links.title);
        let artist_link = strings::text(links.subtitle);
        let cover_link = strings::text(links.cover);
        self.title_button
            .update_property(&[gtk4::accessible::Property::Label(&title_link)]);
        self.artist_button
            .update_property(&[gtk4::accessible::Property::Label(&artist_link)]);
        self.cover_button
            .update_property(&[gtk4::accessible::Property::Label(&cover_link)]);
        self.title_button.set_tooltip_text(Some(&title_link));
        self.artist_button.set_tooltip_text(Some(&artist_link));
        self.cover_button.set_tooltip_text(Some(&cover_link));
        self.title_button.set_sensitive(sensitive);
        self.artist_button.set_sensitive(sensitive);
        self.cover_button.set_sensitive(sensitive);
    }

    /// 250 ms opacity crossfade: fade out cover + labels, swap text, fade in.
    /// The cover and metadata share one transition.
    fn animate_track_change(&self, title: &str, artist: &str) {
        let generation = self.track_animation_generation.get().wrapping_add(1);
        self.track_animation_generation.set(generation);
        let title = title.to_string();
        let artist = artist.to_string();
        let title_label = self.title_label.clone();
        let artist_label = self.artist_label.clone();
        let cover = self.cover.clone();
        let animation_slot = self.current_track_animation.clone();
        let animation_generation = self.track_animation_generation.clone();
        let repaint = self.track_info_repaint.clone();

        let fade_out_target = libadwaita::CallbackAnimationTarget::new({
            let title_label = title_label.clone();
            let artist_label = artist_label.clone();
            let cover = cover.clone();
            move |value| {
                title_label.set_opacity(value);
                artist_label.set_opacity(value);
                cover.set_opacity(value);
            }
        });
        let fade_out = motion::timed(
            &self.title_label,
            1.0,
            0.0,
            motion::STANDARD,
            fade_out_target,
        );

        fade_out.connect_done({
            let title_label = title_label.clone();
            let artist_label = artist_label.clone();
            let cover = cover.clone();
            move |_| {
                title_label.set_text(&title);
                artist_label.set_text(&artist);

                if animation_generation.get() != generation {
                    title_label.set_opacity(1.0);
                    artist_label.set_opacity(1.0);
                    cover.set_opacity(1.0);
                    repaint.request();
                    return;
                }

                let fade_in_target = libadwaita::CallbackAnimationTarget::new({
                    let title_label = title_label.clone();
                    let artist_label = artist_label.clone();
                    let cover = cover.clone();
                    move |value| {
                        title_label.set_opacity(value);
                        artist_label.set_opacity(value);
                        cover.set_opacity(value);
                    }
                });
                let fade_in =
                    motion::timed(&title_label, 0.0, 1.0, motion::STANDARD, fade_in_target);
                fade_in.set_duration(motion::half(motion::STANDARD));
                // Back at full opacity the glyphs draw straight to the
                // surface again, one row above their bounds: repaint the rows
                // so that row is drawn too.
                fade_in.connect_done({
                    let repaint = repaint.clone();
                    move |_| repaint.request()
                });
                motion::replace_animation(&animation_slot, fade_in.clone());
                fade_in.play();
            }
        });
        fade_out.set_duration(motion::half(motion::STANDARD));
        motion::replace_animation(&self.current_track_animation, fade_out.clone());
        // The fade's first frame stops drawing the outgoing text directly.
        // Repaint the rows with it, or the text's top pixel row stays behind.
        self.track_info_repaint.request();
        fade_out.play();
    }

    /// Clears the track labels back to empty when playback stops.
    ///
    /// `PLAY-12`: the surfaces go insensitive *and* back to the neutral idle
    /// labels. Keeping the finished session's labels would leave "Jump to the
    /// playing station" on a bar that plays nothing.
    pub fn clear_track(&self) {
        let generation = self.track_animation_generation.get().wrapping_add(1);
        self.track_animation_generation.set(generation);
        // Nothing is shown any more, so the next load — even of the track that
        // was just cleared — is a change again.
        *self.displayed_track.borrow_mut() = (String::new(), String::new());
        let previous = self.current_track_animation.borrow_mut().take();
        if let Some(previous) = previous {
            previous.skip();
        }
        self.title_label.set_text("");
        self.artist_label.set_text("");
        self.track_info_repaint.request();
        self.apply_link_labels(playing_links::idle_player_bar_labels(), false);
        self.clear_cover();
    }
}
