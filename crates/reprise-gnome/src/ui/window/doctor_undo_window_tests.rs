//! `DOC-8a` / `DOC-9b` through the production window: after an Undo the Doctor's
//! page and its review list show the findings the Undo reopened, also when a
//! review page had been opened before.

use gtk4::prelude::*;
use libadwaita as adw;
use reprise_core::library::tag_edit::{apply_patch_to_file, TagPatch};
use reprise_core::library::TagWriteLockAttempt;
use reprise_core::library_doctor::{
    DoctorScanOptions, DoctorScanOutcome, DoctorScanRequest, DoctorScopeRequest,
    DoctorWriteControl, LibraryDoctor, ScanControl,
};

const WAIT_STEP_MILLISECONDS: u64 = 50;
const WAIT_STEPS: usize = 200;

fn pause(milliseconds: u64) {
    let context = gtk4::glib::MainContext::default();
    context.block_on(gtk4::glib::timeout_future(
        std::time::Duration::from_millis(milliseconds),
    ));
    while context.iteration(false) {}
}

/// The first mapped button that carries `text`, as its own label or inside it.
fn button_labelled(root: &gtk4::Widget, text: &str) -> Option<gtk4::Button> {
    fn says(widget: &gtk4::Widget, text: &str) -> bool {
        if widget
            .downcast_ref::<gtk4::Label>()
            .is_some_and(|label| label.text() == text)
        {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(current) = child {
            if says(&current, text) {
                return true;
            }
            child = current.next_sibling();
        }
        false
    }
    if let Some(button) = root.downcast_ref::<gtk4::Button>() {
        if button.is_mapped() && says(root, text) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(current) = child {
        if let Some(found) = button_labelled(&current, text) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn wait_for_button(window: &adw::ApplicationWindow, text: &str) -> gtk4::Button {
    for _ in 0..WAIT_STEPS {
        if let Some(button) = button_labelled(window.upcast_ref(), text) {
            return button;
        }
        pause(WAIT_STEP_MILLISECONDS);
    }
    panic!("no mapped button says {text:?}");
}

/// Whether some mapped label says `text`, a toast's title included.
fn says_on_screen(root: &gtk4::Widget, text: &str) -> bool {
    if root
        .downcast_ref::<gtk4::Label>()
        .is_some_and(|label| label.is_mapped() && label.text() == text)
    {
        return true;
    }
    let mut child = root.first_child();
    while let Some(current) = child {
        if says_on_screen(&current, text) {
            return true;
        }
        child = current.next_sibling();
    }
    false
}

fn wait_for_text(window: &adw::ApplicationWindow, text: &str) {
    for _ in 0..WAIT_STEPS {
        if says_on_screen(window.upcast_ref(), text) {
            return;
        }
        pause(WAIT_STEP_MILLISECONDS);
    }
    panic!("nothing on screen says {text:?}");
}

fn activate(window: &adw::ApplicationWindow, action: &str) {
    gtk4::prelude::WidgetExt::activate_action(window, action, None)
        .unwrap_or_else(|error| panic!("{action}: {error}"));
    pause(300);
}

/// The production window over padded files whose quiet fix is already on disk.
struct QuietlyFixedLibrary<H> {
    window: adw::ApplicationWindow,
    db: std::rc::Rc<reprise_core::db::Db>,
    _app: adw::Application,
    music: tempfile::TempDir,
    _handler: H,
}

fn quietly_fixed_library(tracks: usize) -> QuietlyFixedLibrary<impl Sized> {
    gtk4::init().expect("GTK test display");
    let app = adw::Application::builder()
        .application_id("de.reprise.Reprise.DoctorUndoWindowTest")
        .build();
    app.register(None::<&gtk4::gio::Cancellable>)
        .expect("register test application");

    let music = tempfile::tempdir().expect("create the music folder");
    for index in 0..tracks {
        let path = music.path().join(format!("padded-{index}.flac"));
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../reprise-core/tests/fixtures/sine.flac"),
            &path,
        )
        .expect("copy the audio fixture");
        apply_patch_to_file(
            &path,
            &TagPatch {
                title: Some(format!("Track {index}")),
                artist: Some(" Artist ".into()),
                album: Some("Album".into()),
                album_artist: Some("Artist".into()),
                ..TagPatch::default()
            },
        )
        .expect("tag the audio fixture");
    }

    let db = std::rc::Rc::new(crate::test_db::open().expect("open test database"));
    reprise_core::library::scanner::scan_folder(&db, music.path()).expect("import the fixtures");
    let outcome = LibraryDoctor::new(&db)
        .scan(
            &DoctorScanRequest {
                scope: DoctorScopeRequest::WholeLibrary,
                options: DoctorScanOptions::local_only(),
            },
            None,
            |_| ScanControl::Continue,
        )
        .expect("scan the library");
    let DoctorScanOutcome::Completed(scan) = outcome else {
        panic!("scan must complete")
    };
    LibraryDoctor::new(&db)
        .apply_auto_tier(&scan, TagWriteLockAttempt::Unenforceable, |_| {
            DoctorWriteControl::Continue
        })
        .expect("apply the quiet fixes");

    let db_path = db.path().expect("file-backed test database").to_path_buf();
    let handler = super::surface::build(
        &app,
        &db,
        &db_path,
        crate::ui::file_open::StartupOpenIntent::Library,
    );
    let handles = super::window_layout_test_hook::take()
        .expect("window composition publishes layout test handles");
    let window = handles.window.clone();
    pause(300);
    QuietlyFixedLibrary {
        window,
        db,
        _app: app,
        music,
        _handler: handler,
    }
}

/// From the Doctor's page to the start page, which carries the revert.
fn revert_last_cleanup(window: &adw::ApplicationWindow) {
    wait_for_button(window, "Scan again").emit_clicked();
    pause(300);
    wait_for_button(window, "Revert Last Cleanup").emit_clicked();
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn doc_9b_after_an_undo_the_window_offers_the_reopened_fix_for_review() {
    let library = quietly_fixed_library(1);
    let window = library.window.clone();

    // Open the review while there is nothing to review, then leave it.
    activate(&window, "win.library-doctor-findings");
    wait_for_button(&window, "Apply 0 fixes");
    activate(&window, "win.library-doctor");

    revert_last_cleanup(&window);

    let review = wait_for_button(&window, "Review 1 change");
    assert!(
        button_labelled(window.upcast_ref(), "Undo").is_none(),
        "nothing is left applied, so there is nothing to undo"
    );
    review.emit_clicked();

    wait_for_button(&window, "Apply 1 fix");
    window.close();
}

/// An Undo that fails inside its only job has already taken the first file
/// back. The page must not go on reporting that file as applied.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn doc_9a_an_undo_that_fails_half_way_shows_what_it_took_back() {
    let library = quietly_fixed_library(2);
    let window = library.window.clone();
    crate::test_db::connection(&library.db)
        .execute_batch(
            "CREATE TRIGGER doctor_undo_stops_at_the_second_file
             BEFORE UPDATE ON library_doctor_scan_tracks
             WHEN NEW.position=1
             BEGIN SELECT RAISE(ABORT, 'the second file does not come back'); END",
        )
        .expect("arm the failing revert");
    activate(&window, "win.library-doctor");

    revert_last_cleanup(&window);

    // The second file is back on disk too; only its bookkeeping failed, and
    // the recovery of the job reads that from the file.
    wait_for_button(&window, "Review 1 change");
    assert!(
        button_labelled(window.upcast_ref(), "Undo").is_none(),
        "both files are back, so nothing is left to undo"
    );
    window.close();
}

/// An Undo that somebody else's edit refuses has nothing of the Doctor's left to
/// report, and its failure toast has no review page to lead to.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn doc_8a_a_refused_undo_offers_neither_an_applied_fix_nor_details() {
    let library = quietly_fixed_library(1);
    let window = library.window.clone();
    apply_patch_to_file(
        &library.music.path().join("padded-0.flac"),
        &TagPatch {
            artist: Some("Somebody".into()),
            ..TagPatch::default()
        },
    )
    .expect("edit the file behind the Doctor's back");
    activate(&window, "win.library-doctor");

    revert_last_cleanup(&window);

    wait_for_text(&window, "0 updated, 1 failed");
    assert!(
        button_labelled(window.upcast_ref(), "Undo").is_none(),
        "what is on disk now is not the Doctor's"
    );
    assert!(
        button_labelled(window.upcast_ref(), "Details").is_none(),
        "there is no review page to open"
    );
    window.close();
}
