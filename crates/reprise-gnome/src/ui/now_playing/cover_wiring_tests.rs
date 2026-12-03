//! The production path of a cover into the shadow (NPP-19) and the ground's
//! cast (NPP-21): a track is loaded, its cover resolves through the loader, and
//! `ArtworkLayers::set_cover` hands the texture to both. The tests of each layer
//! call that layer's own `set_cover`; only these drive the wiring.
//!
//! The other half is what the layers do between two covers: a skip holds the
//! outgoing cover's shadow and cast until the new cover resolves, and they go
//! neutral only when the track turns out to have no artwork.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::ui::cover_download_worker::{CoverDownloadRuntime, DownloadOutcome, DownloadRequest};
use crate::ui::now_playing::cover_loader::CoverLoader;
use crate::ui::now_playing::render_probe::{set_appearance, settle, solid_cover, texture_bytes};
use crate::ui::now_playing::surface::external_tests::external_youtube_snapshot;
use crate::ui::now_playing::surface::tests::{loaded_track, test_panel_with_cover_loader};
use crate::ui::player_controller::NowPlaying;
use crate::ui::test_settle::{settle_until, DISPLAY_TEST_TIMEOUT};

/// The track a skip lands on: another id and path, so the loader asks again.
const SECOND_PATH: &str = "/tmp/loaded-2.mp3";

fn second_track() -> NowPlaying {
    NowPlaying {
        id: 8,
        path: SECOND_PATH.into(),
        ..loaded_track()
    }
}

/// A panel with a track loaded whose cover is a saturated red PNG, resolved
/// through a controlled download worker. `neutral` holds the bytes of the
/// shadow the panel draws with no cover.
struct ResolvedCover {
    window: libadwaita::ApplicationWindow,
    panel: Rc<super::surface::NowPlayingPanel>,
    neutral: Vec<u8>,
    requests: async_channel::Receiver<DownloadRequest>,
    png: std::path::PathBuf,
    directory: tempfile::TempDir,
}

impl ResolvedCover {
    /// Answers every cover request the loader has made so far. A track change
    /// renders more than once and only the newest generation's answer counts,
    /// so each request gets the same answer.
    fn answer_requests(&self) {
        self.answer_requests_with(|_| DownloadOutcome::Downloaded(self.png.clone()));
    }

    /// Answers every pending request with the outcome `answer` names for its
    /// track path.
    fn answer_requests_with(&self, answer: impl Fn(&str) -> DownloadOutcome) {
        while let Ok(request) = self.requests.try_recv() {
            request.response.try_send(answer(&request.track_path)).ok();
        }
    }

    /// Waits until the red cover's shadow and cast are both showing.
    fn red_reached(&self) -> bool {
        settle_until(DISPLAY_TEST_TIMEOUT, || {
            self.answer_requests();
            shadow_bytes(&self.panel) != self.neutral
                && self.panel.widgets.tint.cast_over_plain().is_some()
        })
    }
}

/// Keeps the animation setting off for a test and puts it back.
struct AnimationsOff(bool);

impl AnimationsOff {
    fn new() -> Self {
        let settings = gtk4::Settings::default().unwrap();
        let before = settings.is_gtk_enable_animations();
        settings.set_gtk_enable_animations(false);
        Self(before)
    }
}

impl Drop for AnimationsOff {
    fn drop(&mut self) {
        gtk4::Settings::default()
            .unwrap()
            .set_gtk_enable_animations(self.0);
    }
}

fn resolved_red_cover(application_id: &str) -> ResolvedCover {
    crate::ui::style::install_css_string_for_test(&crate::ui::style::app_css_for_test());
    crate::ui::style::install();
    let (worker, requests) = async_channel::unbounded();
    let cover_loader = CoverLoader::new(CoverDownloadRuntime {
        enabled: Rc::new(Cell::new(true)),
        worker,
    });
    let (window, panel) = test_panel_with_cover_loader(application_id, cover_loader);
    panel.retain_for_window(&window);
    panel.widgets.column.set_visible(true);
    window.set_default_size(900, 800);
    window.present();
    settle();
    set_appearance("dark");
    panel.set_transient_visibility(true);
    panel.set_song_visuals_enabled(true);
    settle();

    let directory = tempfile::tempdir().expect("a directory for the cover");
    let png = directory.path().join("red.png");
    solid_cover([200, 30, 40])
        .save_to_png(&png)
        .expect("the cover is written");
    let neutral = texture_bytes(
        &panel
            .widgets
            .shadow
            .texture_for_test()
            .expect("the shadow starts neutral"),
    );

    panel.set_loaded_track(Some(loaded_track()));
    ResolvedCover {
        window,
        panel,
        neutral,
        requests,
        png,
        directory,
    }
}

fn shadow_bytes(panel: &super::surface::NowPlayingPanel) -> Vec<u8> {
    texture_bytes(
        &panel
            .widgets
            .shadow
            .texture_for_test()
            .expect("a shadow texture"),
    )
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_loaded_cover_reaches_the_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverWiringShadowTest");
    let ResolvedCover {
        window,
        panel,
        neutral,
        ..
    } = &resolved;

    let reached = settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests();
        shadow_bytes(panel) != *neutral
    });
    let cast = reached.then(|| shadow_bytes(panel));
    panel.set_loaded_track(None);
    let neutral_again = shadow_bytes(panel);
    set_appearance("default");
    window.close();

    assert!(reached, "the loaded cover never reached the shadow");
    assert_ne!(cast.as_ref(), Some(neutral));
    assert!(
        neutral_again == *neutral,
        "with no cover the shadow is not back to neutral"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_a_loaded_cover_reaches_the_ground_cast() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverWiringCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;

    let tint = panel.widgets.tint.clone();
    let reached = settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests();
        tint.cast_over_plain().is_some()
    });
    panel.set_loaded_track(None);
    let gone = settle_until(DISPLAY_TEST_TIMEOUT, || tint.cast_over_plain().is_none());
    set_appearance("default");
    window.close();

    assert!(reached, "the loaded cover never cast onto the ground");
    assert!(gone, "the cast stayed after the cover was gone");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_skip_holds_the_shadow_until_the_new_cover_resolves() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverHoldShadowTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let red = shadow_bytes(panel);

    panel.set_loaded_track(Some(second_track()));
    let between = shadow_bytes(panel);
    // The same cover resolves again: the shadow is the one it already was.
    settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests();
        false
    });
    let after = shadow_bytes(panel);
    set_appearance("default");
    window.close();

    assert!(
        between == red,
        "the shadow let go of the outgoing cover before the new one resolved"
    );
    assert!(after == red, "the same cover changed the shadow");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_a_skip_holds_the_cast_until_the_new_cover_resolves() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let _animations = AnimationsOff::new();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverHoldCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let tint = panel.widgets.tint.clone();
    let red = tint.ground();

    panel.set_loaded_track(Some(second_track()));
    let between = tint.ground();
    settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests();
        false
    });
    let after = tint.ground();
    set_appearance("default");
    window.close();

    assert_eq!(
        between, red,
        "the cast let go of the outgoing cover before the new one resolved"
    );
    assert_eq!(after, red, "the same cover changed the cast");
}

/// Animations off: the cast snaps from the old cover's to the new one's and
/// never passes through the plain ground.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_without_animations_the_cast_snaps_from_old_to_new() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let _animations = AnimationsOff::new();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverSnapCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let tint = panel.widgets.tint.clone();
    let blue = resolved.directory.path().join("blue.png");
    solid_cover([30, 60, 210])
        .save_to_png(&blue)
        .expect("the cover is written");

    panel.set_loaded_track(Some(second_track()));
    let mut passed_plain = tint.cast_over_plain().is_none();
    let arrived = settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests_with(|_| DownloadOutcome::Downloaded(blue.clone()));
        let ground = tint.cast_over_plain();
        passed_plain |= ground.is_none();
        ground.is_some_and(|ground| ground[2] > ground[0])
    });
    set_appearance("default");
    window.close();

    assert!(arrived, "the blue cast never arrived");
    assert!(!passed_plain, "the cast went through the plain ground");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_track_without_artwork_ends_with_the_neutral_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverNoneShadowTest");
    let ResolvedCover {
        window,
        panel,
        neutral,
        ..
    } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");

    panel.set_loaded_track(Some(second_track()));
    let neutral_at_the_end = settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests_with(|_| DownloadOutcome::Unavailable);
        shadow_bytes(panel) == *neutral
    });
    set_appearance("default");
    window.close();

    assert!(
        neutral_at_the_end,
        "a track without artwork kept the outgoing cover's shadow"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_a_track_without_artwork_ends_with_no_cast() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverNoneCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let tint = panel.widgets.tint.clone();

    panel.set_loaded_track(Some(second_track()));
    let gone = settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests_with(|_| DownloadOutcome::Unavailable);
        tint.cast_over_plain().is_none()
    });
    set_appearance("default");
    window.close();

    assert!(
        gone,
        "a track without artwork kept the outgoing cover's cast"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_no_loaded_track_ends_with_the_neutral_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverEmptyShadowTest");
    let ResolvedCover {
        window,
        panel,
        neutral,
        ..
    } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");

    panel.set_loaded_track(None);
    let after = shadow_bytes(panel);
    set_appearance("default");
    window.close();

    assert!(
        after == *neutral,
        "with no track loaded the shadow is not neutral"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_no_loaded_track_ends_with_no_cast() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverEmptyCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let tint = panel.widgets.tint.clone();

    panel.set_loaded_track(None);
    let gone = settle_until(DISPLAY_TEST_TIMEOUT, || tint.cast_over_plain().is_none());
    set_appearance("default");
    window.close();

    assert!(gone, "with no track loaded the cast stayed");
}

/// A resolve that belongs to an older generation, delivered after the newer
/// track has ended with no artwork, must set neither layer.
fn stale_red_resolve_after_a_newer_track_without_artwork(
    application_id: &str,
) -> (ResolvedCover, Vec<u8>) {
    let resolved = resolved_red_cover(application_id);
    // The first track's request is still unanswered when the second arrives.
    let mut stale = Vec::new();
    settle_until(DISPLAY_TEST_TIMEOUT, || {
        while let Ok(request) = resolved.requests.try_recv() {
            stale.push(request);
        }
        !stale.is_empty()
    });
    resolved.panel.set_loaded_track(Some(second_track()));
    settle_until(DISPLAY_TEST_TIMEOUT, || {
        resolved.answer_requests_with(|_| DownloadOutcome::Unavailable);
        false
    });
    for request in stale {
        request
            .response
            .try_send(DownloadOutcome::Downloaded(resolved.png.clone()))
            .ok();
    }
    settle_until(std::time::Duration::from_millis(700), || false);
    let shadow = shadow_bytes(&resolved.panel);
    (resolved, shadow)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_stale_resolve_does_not_set_the_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (resolved, shadow) = stale_red_resolve_after_a_newer_track_without_artwork(
        "io.github.marvinbaudach.Reprise.CoverStaleShadowTest",
    );
    set_appearance("default");
    resolved.window.close();

    assert!(
        shadow == resolved.neutral,
        "an older generation's cover set the shadow"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_a_stale_resolve_does_not_set_the_cast() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (resolved, _) = stale_red_resolve_after_a_newer_track_without_artwork(
        "io.github.marvinbaudach.Reprise.CoverStaleCastTest",
    );
    let cast = resolved.panel.widgets.tint.cast_over_plain();
    set_appearance("default");
    resolved.window.close();

    assert_eq!(cast, None, "an older generation's cover cast on the ground");
}

/// A "no artwork" answer that is still waiting on the loader's cache write when
/// a newer track resolves belongs to a superseded generation. It must not
/// neutralise the layers under the newer cover.
///
/// The write is held up on purpose: the index file it reads is swapped for a
/// FIFO, which blocks the reader until a writer opens the other end.
fn late_no_artwork_for_a_superseded_track(application_id: &str) -> (ResolvedCover, Vec<u8>) {
    let resolved = resolved_red_cover(application_id);
    let directory = resolved.directory.path().join("first");
    std::fs::create_dir_all(&directory).expect("a directory for the first track");
    let file = directory.join("first.mp3");
    std::fs::write(&file, b"").expect("the first track's file");
    let path = file.to_string_lossy().into_owned();
    resolved.panel.set_loaded_track(Some(NowPlaying {
        id: 9,
        path: path.clone(),
        ..loaded_track()
    }));

    // The first track's own request, once the loader has looked locally.
    let mut own = None;
    let asked = settle_until(DISPLAY_TEST_TIMEOUT, || {
        while let Ok(request) = resolved.requests.try_recv() {
            if request.track_path == path {
                own = Some(request);
            }
        }
        own.is_some()
    });
    assert!(asked, "the first track's cover request never arrived");

    // Its resolution index exists by now; swap it for a FIFO.
    let resolved_dir = reprise_core::cover::cache_dir().join("resolved");
    let indexes: Vec<_> = std::fs::read_dir(&resolved_dir)
        .expect("the resolution index directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert!(
        !indexes.is_empty(),
        "the first track left no resolution index"
    );
    for index in &indexes {
        std::fs::remove_file(index).expect("the index is removed");
        let made = std::process::Command::new("mkfifo")
            .arg(index)
            .status()
            .expect("mkfifo runs");
        assert!(made.success(), "mkfifo failed");
    }

    // Answer "no artwork" and let the loader reach its blocked cache write.
    own.expect("the request")
        .response
        .try_send(DownloadOutcome::Unavailable)
        .expect("the answer is delivered");
    settle_until(std::time::Duration::from_millis(400), || false);

    // A newer track resolves with the red cover while that write is stuck.
    resolved.panel.set_loaded_track(Some(second_track()));
    assert!(resolved.red_reached(), "the newer cover never arrived");
    let red = shadow_bytes(&resolved.panel);

    // Release the write: the superseded answer now completes.
    for index in indexes {
        std::thread::spawn(move || {
            let _ = std::fs::OpenOptions::new().write(true).open(index);
        });
    }
    settle_until(std::time::Duration::from_millis(800), || false);
    (resolved, red)
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_a_late_no_artwork_answer_does_not_neutralise_a_newer_shadow() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let (resolved, red) = late_no_artwork_for_a_superseded_track(
        "io.github.marvinbaudach.Reprise.CoverLateNoneShadowTest",
    );
    let after = shadow_bytes(&resolved.panel);
    set_appearance("default");
    resolved.window.close();

    assert!(
        after == red,
        "a superseded track's late answer neutralised the newer cover's shadow"
    );
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_a_late_no_artwork_answer_does_not_remove_a_newer_cast() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let _animations = AnimationsOff::new();
    let (resolved, _) = late_no_artwork_for_a_superseded_track(
        "io.github.marvinbaudach.Reprise.CoverLateNoneCastTest",
    );
    let cast = resolved.panel.widgets.tint.cast_over_plain();
    set_appearance("default");
    resolved.window.close();

    assert!(
        cast.is_some(),
        "a superseded track's late answer removed the newer cover's cast"
    );
}

/// Seeds the artwork cache with a solid image, as a prior fetch would.
fn cache_image(url: &str, colour: [u8; 3]) {
    let bytes = solid_cover(colour).save_to_png_bytes().to_vec();
    reprise_core::remote_image::resolve(
        Some(url),
        reprise_core::remote_image::CacheScope::Persistent,
        true,
        &mut |_| Ok(bytes.clone()),
    );
}

/// Lets the panel's database load artwork, as a user who enabled it would.
fn allow_artwork(panel: &super::surface::NowPlayingPanel) {
    reprise_core::modules::set_enabled(&panel.conn, &reprise_core::modules::ARTWORK_MODULE, true)
        .expect("the artwork module is enabled");
}

fn youtube_with_image(url: &str) -> crate::ui::playback::external_media::ExternalPlaybackSnapshot {
    let mut snapshot = external_youtube_snapshot();
    snapshot.art_url = Some(url.into());
    snapshot
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_19_external_media_starts_neutral_until_its_image_arrives() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverExternalShadowTest");
    let ResolvedCover {
        window,
        panel,
        neutral,
        ..
    } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let red = shadow_bytes(panel);

    // Artwork is allowed, so an image is expected; this one never arrives, its
    // address being no address at all.
    allow_artwork(panel);
    panel.set_external_snapshot(Some(youtube_with_image("not an image address")));
    let without_image = shadow_bytes(panel);

    let url = "https://images.test/npp-19-arrives.png";
    cache_image(url, [30, 60, 210]);
    panel.set_external_snapshot(Some(youtube_with_image(url)));
    let arrived = settle_until(DISPLAY_TEST_TIMEOUT, || {
        let shadow = shadow_bytes(panel);
        shadow != *neutral && shadow != red
    });
    set_appearance("default");
    window.close();

    assert!(
        without_image == *neutral,
        "external media with no image kept the previous cover's shadow"
    );
    assert!(arrived, "the external image never reached the shadow");
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn npp_21_external_media_starts_with_no_cast_until_its_image_arrives() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let _animations = AnimationsOff::new();
    let resolved = resolved_red_cover("io.github.marvinbaudach.Reprise.CoverExternalCastTest");
    let ResolvedCover { window, panel, .. } = &resolved;
    assert!(resolved.red_reached(), "the red cover never arrived");
    let tint = panel.widgets.tint.clone();

    allow_artwork(panel);
    panel.set_external_snapshot(Some(youtube_with_image("not an image address")));
    let without_image = tint.cast_over_plain();

    let url = "https://images.test/npp-21-arrives.png";
    cache_image(url, [30, 60, 210]);
    panel.set_external_snapshot(Some(youtube_with_image(url)));
    let arrived = settle_until(DISPLAY_TEST_TIMEOUT, || {
        tint.cast_over_plain()
            .is_some_and(|ground| ground[2] > ground[0])
    });
    set_appearance("default");
    window.close();

    assert_eq!(
        without_image, None,
        "external media with no image kept the previous cover's cast"
    );
    assert!(arrived, "the external image never reached the cast");
}
