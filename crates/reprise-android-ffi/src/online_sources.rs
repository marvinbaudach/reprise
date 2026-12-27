use reprise_core::db::Db;
use reprise_core::library::settings;
use reprise_core::{modules, online_sources};

use crate::{LibraryError, MusicLibrary};

/// Set once the Android default below has been applied to a database. From
/// then on the stored switch is the listener's own answer.
const ARTWORK_DEFAULT_APPLIED_KEY: &str = "android.artwork-default-applied";

/// Turns the artwork download on, once per database: on Android it is on by
/// default, unlike the desktop, which asks in its first-run wizard. Core's own
/// default stays off. This is a platform decision the shared code does not
/// have, so it lives at this FFI boundary instead.
///
/// An "off" stored before the marker existed cannot be told from "never
/// decided", because no version since then offered a switch, so it is turned
/// on as well. After that nothing here writes again and an "off" stays off.
///
/// This reaches through `online_sources::set_enabled`, the app-wide network
/// gate shared by every module, not an artwork-only switch. On a database
/// where the gate has never been turned on, that call also runs core's
/// one-shot first-enable seed, which writes `module.radio.enabled = true`
/// (`RADIO_MODULE.default_enabled` is `true`) alongside the other modules it
/// decides for. Accepted, not a bug: Android has no per-module onboarding of
/// its own, and forcing Radio off here would be a behaviour change this FFI
/// boundary does not own.
///
/// The marker is written last: a start interrupted in between applies the
/// default again instead of leaving the download off for good.
pub(crate) fn apply_artwork_default(writer: &Db) -> Result<(), LibraryError> {
    if settings::get_bool(writer, ARTWORK_DEFAULT_APPLIED_KEY, false).map_err(database_error)? {
        return Ok(());
    }
    if !artwork_downloads_enabled(writer) {
        store_artwork_downloads(writer, true)?;
    }
    settings::set_bool(writer, ARTWORK_DEFAULT_APPLIED_KEY, true).map_err(database_error)
}

/// Whether the phone may download artwork: the global gate and the module.
pub(crate) fn artwork_downloads_enabled(db: &Db) -> bool {
    online_sources::network_allowed_or_off(db, &modules::ARTWORK_MODULE)
}

/// Turning on opens the global gate first, so core's first-enable seed runs
/// before the explicit artwork write and cannot overwrite it. Turning off
/// closes only the module: the gate belongs to every online source.
fn store_artwork_downloads(writer: &Db, enabled: bool) -> Result<(), LibraryError> {
    if enabled {
        online_sources::set_enabled(writer, true).map_err(database_error)?;
    }
    modules::set_enabled(writer, &modules::ARTWORK_MODULE, enabled).map_err(database_error)
}

#[uniffi::export]
impl MusicLibrary {
    /// Stores the artwork switch. Turning it off also stops a running pass;
    /// artwork that is already on the phone stays.
    pub fn set_artwork_downloads_enabled(&self, enabled: bool) -> Result<(), LibraryError> {
        {
            let writer = self.writer()?;
            store_artwork_downloads(&writer, enabled)?;
        }
        if !enabled {
            self.cancel_artist_portrait_backfill();
        }
        Ok(())
    }
}

fn database_error(error: impl std::fmt::Display) -> LibraryError {
    LibraryError::Database {
        detail: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;

    #[test]
    fn net_4e_a_fresh_database_opens_with_the_artwork_gate_on() {
        let directory = tempfile::tempdir().unwrap();
        let library = MusicLibrary::open(
            directory.path().to_str().unwrap(),
            directory.path().join("cache").to_str().unwrap(),
        )
        .unwrap();

        let reader = library.reader().unwrap();
        assert!(online_sources::network_allowed(&reader, &modules::ARTWORK_MODULE).unwrap());
        assert!(settings::get_setting(
            &reader,
            settings::ONLINE_SOURCES_FIRST_ENABLE_COMPLETED_KEY
        )
        .unwrap()
        .is_some());
    }

    #[test]
    fn a_fresh_database_pins_every_module_state_the_seed_leaves() {
        let directory = tempfile::tempdir().unwrap();
        let library = MusicLibrary::open(
            directory.path().to_str().unwrap(),
            directory.path().join("cache").to_str().unwrap(),
        )
        .unwrap();

        let reader = library.reader().unwrap();

        // The gate itself, and the one module this FFI boundary decides for
        // explicitly.
        assert!(online_sources::is_enabled(&reader).unwrap());
        assert!(modules::is_enabled(&reader, &modules::ARTWORK_MODULE).unwrap());

        // Core's one-shot first-enable seed (`online_sources::set_enabled`)
        // runs once behind that write and leaves its own row for Radio —
        // `module.radio.enabled`, hard-coded here rather than reaching for
        // `modules::enabled_key`, which is `pub(crate)` to core. Presence,
        // not a literal encoding this test does not own.
        assert!(settings::get_setting(&reader, "module.radio.enabled")
            .unwrap()
            .is_some());

        // Every module's effective state after a fresh `open`, read through
        // `modules::is_enabled` — the way a real caller reads it — so a
        // future change to the seed list or to a `ModuleDescriptor::
        // default_enabled` goes red here instead of surfacing as an
        // undocumented app-wide side effect.
        let expected = [
            (&modules::SONG_VISUALS_MODULE, true),
            (&modules::LIBRARY_DOCTOR_MODULE, true),
            (&modules::NEW_RELEASES_MODULE, false),
            (&modules::CONCERTS_MODULE, false),
            (&modules::PODCASTS_MODULE, false),
            (&modules::YOUTUBE_MODULE, false),
            (&modules::RADIO_MODULE, true),
            (&modules::ARTWORK_MODULE, true),
            (&modules::ONLINE_LYRICS_MODULE, false),
            (&modules::LISTENBRAINZ_MODULE, false),
        ];
        for (module, expected_enabled) in expected {
            assert_eq!(
                modules::is_enabled(&reader, module).unwrap(),
                expected_enabled,
                "module {} state after a fresh open",
                module.id
            );
        }
    }

    fn open(directory: &std::path::Path) -> MusicLibrary {
        MusicLibrary::open(
            directory.to_str().unwrap(),
            directory.join("cache").to_str().unwrap(),
        )
        .unwrap()
    }

    fn switch_is_on(library: &MusicLibrary) -> bool {
        library
            .playback_settings()
            .unwrap()
            .artwork_downloads_enabled
    }

    #[test]
    fn net_4e_a_switch_turned_off_stays_off_on_the_next_open() {
        let directory = tempfile::tempdir().unwrap();
        {
            let library = open(directory.path());
            assert!(switch_is_on(&library));
            library.set_artwork_downloads_enabled(false).unwrap();
            assert!(!switch_is_on(&library));
        }

        assert!(!switch_is_on(&open(directory.path())));
    }

    #[test]
    fn net_4e_a_switch_turned_back_on_stays_on_on_the_next_open() {
        let directory = tempfile::tempdir().unwrap();
        {
            let library = open(directory.path());
            library.set_artwork_downloads_enabled(false).unwrap();
            library.set_artwork_downloads_enabled(true).unwrap();
        }

        assert!(switch_is_on(&open(directory.path())));
    }

    #[test]
    fn net_4e_an_off_from_before_the_default_is_turned_on_once() {
        let directory = tempfile::tempdir().unwrap();
        {
            let library = open(directory.path());
            let writer = library.writer().unwrap();
            online_sources::set_enabled(&writer, false).unwrap();
            modules::set_enabled(&writer, &modules::ARTWORK_MODULE, false).unwrap();
            // A database from before the marker existed.
            settings::set_bool(&writer, ARTWORK_DEFAULT_APPLIED_KEY, false).unwrap();
        }

        assert!(switch_is_on(&open(directory.path())));
    }

    #[test]
    fn net_4e_switched_off_no_fetch_reaches_the_network() {
        let directory = tempfile::tempdir().unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let library = MusicLibrary::open_with_portrait_fetch(
            directory.path().to_str().unwrap(),
            directory.path().join("cache").to_str().unwrap(),
            move |_, _| {
                counted.fetch_add(1, Ordering::Relaxed);
                Ok(reprise_core::artist_portrait::PortraitOutcome::NotFound)
            },
        )
        .unwrap();
        library.set_artwork_downloads_enabled(false).unwrap();

        library
            .artist_portrait_fetch("Band", crate::AndroidArtworkSize::List)
            .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 0);

        library.set_artwork_downloads_enabled(true).unwrap();
        library
            .artist_portrait_fetch("Band", crate::AndroidArtworkSize::List)
            .unwrap();
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn the_gate_is_open_for_fetches() {
        let directory = tempfile::tempdir().unwrap();
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let library = MusicLibrary::open_with_portrait_fetch(
            directory.path().to_str().unwrap(),
            directory.path().join("cache").to_str().unwrap(),
            move |_, _| {
                counted.fetch_add(1, Ordering::Relaxed);
                Ok(reprise_core::artist_portrait::PortraitOutcome::NotFound)
            },
        )
        .unwrap();

        library
            .artist_portrait_fetch("Band", crate::AndroidArtworkSize::List)
            .unwrap();

        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }
}
