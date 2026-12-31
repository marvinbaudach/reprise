//! GTK renderer for scan messages described by `reprise-view`.

use reprise_view::strings::scan as messages;

use super::{formatted, plural};

// `RETRY` is the only msgid the frontend still names directly — it labels a
// button rather than arriving through a `Message`. The other six were either
// private before the move or publicly exported with no consumer at all; a
// blanket `#[allow(unused_imports)]` was keeping the latter alive, so they go
// rather than the lint.
pub use messages::RETRY;

pub const SCAN_CHIP_SCANNING: &str = N_!("Scanning");
pub const LIBRARY_UP_TO_DATE: &str = N_!("Library up to date");
pub const SCAN_CHIP_WARNING: &str = N_!("Library unavailable");
pub const SCAN_CHIP_CANCEL: &str = N_!("Cancel library scan");

pub fn scan_complete_toast(new_tracks: u32, failed: u32) -> String {
    let count = usize::try_from(new_tracks).unwrap_or(usize::MAX);
    let new_tracks = new_tracks.to_string();
    if failed > 0 {
        plural(
            "Scan complete · {count} new, {failed} failed",
            "Scan complete · {count} new, {failed} failed",
            count,
            &[("count", &new_tracks), ("failed", &failed.to_string())],
        )
    } else {
        plural(
            "Scan complete · {count} new track",
            "Scan complete · {count} new tracks",
            count,
            &[("count", &new_tracks)],
        )
    }
}

pub fn scan_chip_scanning(percent: u32) -> String {
    let percent = percent.to_string();
    formatted(N_!("Scanning · {percent}%"), &[("percent", &percent)])
}

pub fn scan_chip_fetching(percent: u32) -> String {
    let percent = percent.to_string();
    formatted(N_!("Fetching · {percent}%"), &[("percent", &percent)])
}

pub fn scan_chip_batch(title: &str, percent: u32) -> String {
    let percent = percent.to_string();
    formatted(
        N_!("{title} · {percent}%"),
        &[("title", title), ("percent", &percent)],
    )
}

pub fn scan_chip_accessible_label(status: &str) -> String {
    formatted(N_!("Library scan status: {status}"), &[("status", status)])
}

fn borrowed<'a>(args: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
    args.iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect()
}

pub(super) fn render(message: &reprise_view::strings::Message) -> String {
    let template = match &message.plural {
        Some(plural) => crate::i18n::plural_template(message, plural),
        None => crate::i18n::gettext(message.id),
    };
    crate::i18n::format_message(&template, &borrowed(&message.args))
}

pub fn library_folder_not_mounted(root: &str) -> String {
    render(&messages::library_folder_not_mounted(root))
}

pub fn moved_files_relinked(count: u32) -> String {
    render(&messages::moved_files_relinked(count))
}

pub fn failed_files_imported(count: u32) -> String {
    render(&messages::failed_files_imported(count))
}

pub fn unavailable_title() -> String {
    render(&messages::unavailable_title())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_folder_not_mounted_preserves_the_rendered_copy() {
        assert_eq!(library_folder_not_mounted("/music"), "/music not mounted");
    }

    #[test]
    fn moved_files_relinked_preserves_singular_and_plural_copy() {
        assert_eq!(moved_files_relinked(1), "1 moved file relinked");
        assert_eq!(moved_files_relinked(2), "2 moved files relinked");
    }

    #[test]
    fn a_zero_count_renders_the_plural_copy() {
        // English takes the plural at zero. A renderer that dropped the count
        // on its way through `Message` would show the singular here.
        assert_eq!(moved_files_relinked(0), "0 moved files relinked");
        assert_eq!(
            failed_files_imported(0),
            "0 previously failed files imported"
        );
    }

    #[test]
    fn failed_files_imported_preserves_singular_and_plural_copy() {
        assert_eq!(
            failed_files_imported(1),
            "1 previously failed file imported"
        );
        assert_eq!(
            failed_files_imported(2),
            "2 previously failed files imported"
        );
    }

    #[test]
    fn unavailable_title_preserves_the_rendered_copy() {
        assert_eq!(unavailable_title(), "Library folder unavailable");
    }

    #[test]
    fn scan_chrome_copy_is_compact_but_accessibility_remains_explicit() {
        assert_eq!(scan_chip_scanning(39), "Scanning · 39%");
        assert_eq!(scan_chip_fetching(8), "Fetching · 8%");
        assert_eq!(
            scan_chip_batch("Checking missing lyrics…", 39),
            "Checking missing lyrics… · 39%"
        );
        assert_eq!(super::super::text(SCAN_CHIP_SCANNING), "Scanning");
        assert_eq!(super::super::text(LIBRARY_UP_TO_DATE), "Library up to date");
        assert_eq!(super::super::text(SCAN_CHIP_WARNING), "Library unavailable");
        assert_eq!(
            scan_chip_accessible_label("Scanning · 39%"),
            "Library scan status: Scanning · 39%"
        );
        assert_eq!(super::super::text(SCAN_CHIP_CANCEL), "Cancel library scan");
    }

    #[test]
    fn scan_complete_toast_without_failures() {
        assert_eq!(scan_complete_toast(1, 0), "Scan complete · 1 new track");
        assert_eq!(scan_complete_toast(2, 0), "Scan complete · 2 new tracks");
    }

    #[test]
    fn scan_complete_toast_with_failures() {
        assert_eq!(scan_complete_toast(1, 3), "Scan complete · 1 new, 3 failed");
        assert_eq!(scan_complete_toast(2, 3), "Scan complete · 2 new, 3 failed");
    }
}
