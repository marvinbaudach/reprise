//! The production path of a cover into the shadow (NPP-19) and the ground's
//! cast (NPP-21): a track is loaded, its cover resolves through the loader, and
//! `ArtworkLayers::set_cover` hands the texture to both. The tests of each layer
//! call that layer's own `set_cover`; only these drive the wiring.

use std::cell::Cell;
use std::rc::Rc;

use gtk4::prelude::*;

use crate::ui::cover_download_worker::{CoverDownloadRuntime, DownloadOutcome, DownloadRequest};
use crate::ui::now_playing::cover_loader::CoverLoader;
use crate::ui::now_playing::render_probe::{set_appearance, settle, solid_cover, texture_bytes};
use crate::ui::now_playing::surface::tests::{loaded_track, test_panel_with_cover_loader};
use crate::ui::test_settle::{settle_until, DISPLAY_TEST_TIMEOUT};

/// A panel with a track loaded whose cover is a saturated red PNG, resolved
/// through a controlled download worker. `neutral` holds the bytes of the
/// shadow the panel draws with no cover.
struct ResolvedCover {
    window: libadwaita::ApplicationWindow,
    panel: Rc<super::surface::NowPlayingPanel>,
    neutral: Vec<u8>,
    requests: async_channel::Receiver<DownloadRequest>,
    png: std::path::PathBuf,
    _directory: tempfile::TempDir,
}

impl ResolvedCover {
    /// Answers every cover request the loader has made so far. A track change
    /// renders more than once and only the newest generation's answer counts,
    /// so each request gets the same answer.
    fn answer_requests(&self) {
        while let Ok(request) = self.requests.try_recv() {
            request
                .response
                .try_send(DownloadOutcome::Downloaded(self.png.clone()))
                .ok();
        }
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
        _directory: directory,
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
