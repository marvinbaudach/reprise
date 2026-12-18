//! Display coverage for the first-sync notice (`MTP-74`) on the device page.

use super::*;

const FOREIGN_MUSIC_BYTES: u64 = 3 * 1_024 * 1_024;

fn page_for(device: &DeviceView) -> Rc<DeviceSyncPage> {
    let (surface, _root) = DeviceSyncPage::new(
        device,
        PageActions {
            set_profile: Rc::new(|_| {}),
            set_playlist: Rc::new(|_, _| {}),
            start: Rc::new(|| {}),
            cancel: Rc::new(|| {}),
            eject: Rc::new(|| {}),
        },
        &no_op_content_actions(),
    );
    surface
}

fn device_with(recorded_files: usize, other_music_bytes: u64) -> DeviceView {
    let mut device = device();
    device.managed_track_count = recorded_files;
    device.storage.other_music_bytes = other_music_bytes;
    device
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mtp_74_first_sync_notice_shows_before_the_first_sync_with_foreign_music() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let surface = page_for(&device_with(0, FOREIGN_MUSIC_BYTES));

    let notice = &surface.dashboard.first_sync_notice;
    assert!(notice.is_revealed());
    assert!(notice.is_visible());
    assert_eq!(
        notice.title(),
        "This phone already holds 3.0 MiB of music outside the Reprise folder. \
         Those files stay untouched. After the sync, the Reprise app on the phone \
         shows only the music from this computer."
    );
    // Information only: the sync stays startable.
    assert!(surface.dashboard.dock.primary.is_sensitive());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mtp_74_first_sync_notice_is_hidden_after_a_sync_recorded_files() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let surface = page_for(&device_with(0, FOREIGN_MUSIC_BYTES));
    assert!(surface.dashboard.first_sync_notice.is_revealed());
    assert!(surface.dashboard.first_sync_notice.is_visible());

    surface.update(&device_with(12, FOREIGN_MUSIC_BYTES));

    assert!(!surface.dashboard.first_sync_notice.is_revealed());
    assert!(!surface.dashboard.first_sync_notice.is_visible());
}

#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn mtp_74_first_sync_notice_is_hidden_without_foreign_music() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().expect("GTK test display");
    let surface = page_for(&device_with(0, 0));

    assert!(!surface.dashboard.first_sync_notice.is_revealed());
    // Hidden, not merely unrevealed: an invisible child takes no box spacing.
    assert!(!surface.dashboard.first_sync_notice.is_visible());
}
