use std::rc::Rc;

use reprise_core::connectivity::Connectivity;

use super::PreferencesContext;

pub(super) type ArtworkPermissionCallback = Rc<dyn Fn(bool)>;
pub(super) type OnlineModuleStateCallback = Rc<dyn Fn()>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct OnlineSourceState {
    /// The global switch itself: surfaces that follow it directly (the Library
    /// Doctor start page) must hear of a flip even while every source module
    /// is off.
    gate: bool,
    podcasts: bool,
    youtube: bool,
    radio: bool,
}

impl OnlineSourceState {
    pub(super) fn read(conn: &reprise_core::db::Db) -> Self {
        Self {
            gate: reprise_core::online_sources::is_enabled(conn).unwrap_or(false),
            podcasts: reprise_core::online_sources::network_allowed_or_off(
                conn,
                &reprise_core::modules::PODCASTS_MODULE,
            ),
            youtube: reprise_core::online_sources::network_allowed_or_off(
                conn,
                &reprise_core::modules::YOUTUBE_MODULE,
            ),
            radio: reprise_core::online_sources::network_allowed_or_off(
                conn,
                &reprise_core::modules::RADIO_MODULE,
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PermissionEffect {
    None,
    Start,
    WaitForNetwork,
    Stop,
}

fn effect_for_transition(was_allowed: bool, is_allowed: bool) -> PermissionEffect {
    match (was_allowed, is_allowed) {
        (true, false) => PermissionEffect::Stop,
        (false, true) => PermissionEffect::Start,
        _ => PermissionEffect::None,
    }
}

fn artwork_effect_for_transition(
    was_allowed: bool,
    is_allowed: bool,
    connectivity: Connectivity,
) -> PermissionEffect {
    match (effect_for_transition(was_allowed, is_allowed), connectivity) {
        (PermissionEffect::Start, Connectivity::Offline) => PermissionEffect::WaitForNetwork,
        (effect, _) => effect,
    }
}

impl PreferencesContext {
    pub(in crate::ui) fn set_connectivity(&self, connectivity: Connectivity) {
        self.connectivity.set(connectivity);
    }

    pub(in crate::ui) fn set_on_artwork_permission_changed(
        &self,
        callback: impl Fn(bool) + 'static,
    ) {
        self.on_artwork_permission_changed
            .replace(Some(Rc::new(callback)));
    }

    pub(in crate::ui) fn set_on_online_module_state_changed(&self, callback: impl Fn() + 'static) {
        self.on_online_module_state_changed
            .replace(Some(Rc::new(callback)));
    }

    /// Adds a listener after the ones already installed, which keep running.
    pub(in crate::ui) fn add_on_online_module_state_changed(&self, callback: impl Fn() + 'static) {
        let previous = self.on_online_module_state_changed.borrow().clone();
        self.on_online_module_state_changed
            .replace(Some(Rc::new(move || {
                if let Some(previous) = &previous {
                    previous();
                }
                callback();
            })));
    }

    pub(in crate::ui) fn refresh_online_module_state(&self, reason: &'static str) {
        let artwork_was_allowed = self.cover_download.enabled.get();
        let lyrics_was_allowed = self.lyrics_batch.permission_enabled();

        self.cover_download.recompute_enabled(&self.conn);
        self.artist_portrait.recompute_enabled(&self.conn);
        self.artist_news.recompute_enabled(&self.conn);
        self.concerts.recompute_enabled(&self.conn);
        self.podcasts.recompute_enabled(&self.conn);
        // `SRC-11`: source artwork keeps its gate in a process-wide atomic the
        // artwork workers read, so it has to be republished here too.
        crate::ui::podcasts::source_image::recompute_gate(&self.conn);
        if let Some(player) = &self.player {
            player.recompute_lyrics_enabled();
        }
        let lyrics_is_allowed = self.lyrics_batch.republish_enabled();

        self.apply_artwork_effect(artwork_effect_for_transition(
            artwork_was_allowed,
            self.cover_download.enabled.get(),
            self.connectivity.get(),
        ));
        match effect_for_transition(lyrics_was_allowed, lyrics_is_allowed) {
            PermissionEffect::Start => self.lyrics_batch.start(),
            PermissionEffect::Stop => self.lyrics_batch.cancel(),
            PermissionEffect::None => {}
            PermissionEffect::WaitForNetwork => {
                tracing::warn!("ignored an unsupported wait-for-network lyrics transition");
            }
        }
        let source_state = OnlineSourceState::read(&self.conn);
        let source_state_changed = self.online_source_state.replace(source_state) != source_state;
        if source_state_changed {
            let refresh_sources = self.on_online_module_state_changed.borrow().clone();
            if let Some(refresh_sources) = refresh_sources {
                refresh_sources();
            }
        }
        self.refresh_background_bar_gate();
        self.sidebar.refresh(reason);
    }

    fn apply_artwork_effect(&self, effect: PermissionEffect) {
        let enabled = match effect {
            PermissionEffect::Start => true,
            PermissionEffect::Stop => false,
            PermissionEffect::WaitForNetwork => {
                self.cover_batch.wait_for_network_return();
                return;
            }
            PermissionEffect::None => return,
        };
        let callback = self.on_artwork_permission_changed.borrow().clone();
        if let Some(callback) = callback {
            callback(enabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use reprise_core::connectivity::Connectivity;

    use super::{artwork_effect_for_transition, effect_for_transition, PermissionEffect};

    #[test]
    fn an_online_off_to_on_transition_starts_once() {
        assert_eq!(
            artwork_effect_for_transition(false, true, Connectivity::Online),
            PermissionEffect::Start
        );
        assert_eq!(
            artwork_effect_for_transition(true, true, Connectivity::Online),
            PermissionEffect::None
        );
    }

    #[test]
    fn an_offline_off_to_on_transition_waits_without_failure() {
        assert_eq!(
            artwork_effect_for_transition(false, true, Connectivity::Offline),
            PermissionEffect::WaitForNetwork
        );
    }

    #[test]
    fn an_on_to_off_transition_stops_even_while_offline() {
        assert_eq!(
            artwork_effect_for_transition(true, false, Connectivity::Offline),
            PermissionEffect::Stop
        );
    }

    #[test]
    fn offline_lyrics_enable_still_starts_the_batch() {
        assert_eq!(effect_for_transition(false, true), PermissionEffect::Start);
    }
}
