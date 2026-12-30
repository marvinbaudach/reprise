macro_rules! N_ {
    ($message:literal) => {
        $message
    };
}

use super::plural;
use super::{formatted, text};

pub fn issue_show_more(count: u32) -> String {
    let count_text = count.to_string();
    let count = usize::try_from(count).unwrap_or(usize::MAX);
    plural(
        "Show {count} more",
        "Show {count} more",
        count,
        &[("count", &count_text)],
    )
}

pub const MISSING_CLEAR_TITLE: &str = N_!("No missing files ✓");
pub const MISSING_CLEAR_DESCRIPTION: &str = N_!("Your library has no missing file entries.");
pub const MISSING_UNAVAILABLE_ICON: &str = "⏏";
pub const MISSING_UNAVAILABLE_TITLE: &str = N_!("On unavailable drive");
pub const MISSING_NOT_MOUNTED: &str = N_!("not mounted");
pub const MISSING_RETURNS_WHEN_MOUNTED: &str =
    N_!("return automatically when the drive is mounted");
// U+2753, not a plain "?": the sibling cards use ⏏ and 🗑, which render with
// emoji presentation. An ASCII question mark renders as a small text glyph
// next to them and reads as "this failed to render" rather than as an icon.
pub const MISSING_UNLOCATABLE_ICON: &str = "❓";
pub const MISSING_UNLOCATABLE_TITLE: &str = N_!("Location unknown");
pub const MISSING_UNLOCATABLE_META: &str = N_!("files may still exist");
pub const MISSING_DELETED_ICON: &str = "🗑";
pub const MISSING_DELETED_TITLE: &str = N_!("Deleted from disk");
pub const MISSING_DELETED_META: &str = N_!("folder still exists");
pub const MISSING_REMOVE: &str = N_!("Remove");
pub const MISSING_REMOVE_HEADING: &str = N_!("Remove from library?");
pub const MISSING_UNDO: &str = N_!("Undo");
pub const MISSING_AUTO_CLEAN_OFF: &str = N_!("Auto-clean: off ▾");
pub const MISSING_AUTO_CLEAN_DAYS: &str = N_!("Auto-clean: {days} days ▾");
pub const MISSING_AUTO_CLEAN_OPTION_OFF: &str = N_!("Off");
pub const MISSING_AUTO_CLEAN_OPTION_30: &str = N_!("30 days");
pub const MISSING_AUTO_CLEAN_OPTION_90: &str = N_!("90 days");
pub const MISSING_AUTO_CLEAN_HEADING: &str = N_!("Enable auto-clean?");
pub const MISSING_AUTO_CLEAN_REMOVE_NOW: &str = N_!("Remove now");
pub const MISSING_AUTO_CLEAN_START_TODAY: &str = N_!("Start counting from today");
pub const MISSING_RELINK_INFO: &str =
    N_!("Reprise automatically reconnects moved tracks when it can identify them.");
pub const MISSING_AUTO_CLEAN_HINT: &str = N_!("Tracks deleted from disk stay listed until you remove them — enable auto-clean to do this automatically.");
pub const MISSING_FOOTNOTE: &str = N_!("Remove only removes library entries — never files.");
pub const MISSING_SINCE: &str = N_!("since {date}");
pub const MISSING_ROW_UNAVAILABLE: &str = N_!("On unavailable drive — returns when mounted");
pub const MISSING_ROW_FILE_SINCE: &str = N_!("File missing since {date}");
pub const MISSING_SHOW_IN_FILES: &str = N_!("Show in Missing files");
pub const MISSING_LOCATE: &str = N_!("Locate…");
pub const MISSING_LOCATE_FILE_TITLE: &str = N_!("Locate replacement file");
pub const MISSING_SEARCH_FOLDER: &str = N_!("Search folder…");
pub const MISSING_SEARCH_FOLDER_TITLE: &str = N_!("Search folder for missing tracks");
pub const MISSING_DIFFERENT_RECORDING: &str = N_!("This looks like a different recording");
pub const MISSING_OUTSIDE_LIBRARY_HEADING: &str = N_!("Outside library folder");
pub const MISSING_RELINK_ANYWAY: &str = N_!("Relink anyway");
pub const MISSING_RELINK_DURATION: &str = N_!("Duration: {old} → {new}");
pub const MISSING_RELINK_TITLE: &str = N_!("Title: {old} → {new}");
pub const MISSING_OUTSIDE_LIBRARY: &str =
    N_!("This file is outside your library folder — it won't be watched or rescanned.");
pub const MISSING_RELINK_PROGRESS_TITLE: &str = N_!("Searching for missing tracks");
pub const MISSING_RELINK_PROGRESS_DETAIL: &str =
    N_!("Files checked: {processed} of {total} · Tracks to relink: {count}");
pub const MISSING_RELINK_FAILED: &str = N_!("Could not relink the selected track");
pub const MISSING_RELINK_ALREADY_RUNNING: &str = N_!("A folder search is already running");
pub const MISSING_NO_READABLE_TITLE: &str = N_!("no readable title");

pub fn missing_tracks(count: u32) -> String {
    let value = count.to_string();
    plural(
        "{count} track",
        "{count} tracks",
        count as usize,
        &[("count", &value)],
    )
}

pub fn missing_remove_all(count: usize) -> String {
    plural(
        "Remove {count} track from library",
        "Remove all {count} from library",
        count,
        &[("count", &count.to_string())],
    )
}

pub fn missing_remove_body(count: usize) -> String {
    plural(
        "This removes {count} track from the library, including its rating, playlist entries, and device sync state. Listening history stays in My Stats. Files are never touched.",
        "This removes {count} tracks from the library, including their ratings, playlist entries, and device sync state. Listening history stays in My Stats. Files are never touched.",
        count,
        &[("count", &count.to_string())],
    )
}

pub fn missing_unlocatable_remove_body(count: usize) -> String {
    plural(
        "This file may still exist, but Reprise no longer knows where it is. This removes {count} track from the library, including its rating, playlist entries, and device sync state. Listening history stays in My Stats. Files are never touched.",
        "These files may still exist, but Reprise no longer knows where they are. This removes {count} tracks from the library, including their ratings, playlist entries, and device sync state. Listening history stays in My Stats. Files are never touched.",
        count,
        &[("count", &count.to_string())],
    )
}

pub fn missing_removed(count: usize) -> String {
    let value = count.to_string();
    plural(
        "{count} removed",
        "{count} removed",
        count,
        &[("count", &value)],
    )
}

pub fn missing_auto_clean_label(days: u32) -> String {
    formatted(MISSING_AUTO_CLEAN_DAYS, &[("days", &days.to_string())])
}

pub fn missing_auto_clean_body(count: usize, days: u32) -> String {
    plural(
        "This will remove {count} track now (deleted more than {days} days ago), including its rating, playlist entries, and device sync state. Listening history stays in My Stats.",
        "This will remove {count} tracks now (deleted more than {days} days ago), including their ratings, playlist entries, and device sync state. Listening history stays in My Stats.",
        count,
        &[("count", &count.to_string()), ("days", &days.to_string())],
    )
}

pub fn missing_last_relinked(count: u32) -> String {
    plural(
        "Last scan relinked {count} track",
        "Last scan relinked {count} tracks",
        usize::try_from(count).unwrap_or(usize::MAX),
        &[("count", &count.to_string())],
    )
}

pub fn missing_since(date: &str) -> String {
    formatted(MISSING_SINCE, &[("date", date)])
}

pub fn missing_row_file_since(date: &str) -> String {
    formatted(MISSING_ROW_FILE_SINCE, &[("date", date)])
}

pub fn missing_relink_duration(old: &str, new: &str) -> String {
    formatted(MISSING_RELINK_DURATION, &[("old", old), ("new", new)])
}

pub fn missing_relink_title(old: &str, new: &str) -> String {
    formatted(MISSING_RELINK_TITLE, &[("old", old), ("new", new)])
}

pub fn missing_relink_progress_detail(processed: u32, total: u32, count: u32) -> String {
    formatted(
        MISSING_RELINK_PROGRESS_DETAIL,
        &[
            ("processed", &processed.to_string()),
            ("total", &total.to_string()),
            ("count", &count.to_string()),
        ],
    )
}

pub fn missing_relink_result(relinked: u32, count: u32) -> String {
    plural(
        "{relinked} of {count} track relinked",
        "{relinked} of {count} tracks relinked",
        usize::try_from(count).unwrap_or(usize::MAX),
        &[
            ("relinked", &relinked.to_string()),
            ("count", &count.to_string()),
        ],
    )
}

pub fn issue_text(message: &str) -> String {
    text(message)
}

pub const IMPORT_ISSUE_TAGS_ICON: &str = "✎";
pub const IMPORT_ISSUE_TAGS_TITLE: &str = N_!("Unreadable tags");
pub const IMPORT_ISSUE_TAGS_ROW: &str =
    N_!("Tags unreadable — the file itself can usually still be played");
pub const IMPORT_ISSUE_PERMISSION_ICON: &str = "🔒";
pub const IMPORT_ISSUE_PERMISSION_TITLE: &str = N_!("Permission denied");
pub const IMPORT_ISSUE_PERMISSION_ROW: &str = N_!("Reprise cannot read this file");
pub const IMPORT_ISSUE_FORMAT_ICON: &str = "◇";
pub const IMPORT_ISSUE_FORMAT_TITLE: &str = N_!("Unsupported format");
pub const IMPORT_ISSUE_FORMAT_ROW: &str = N_!("This audio format is not supported");
pub const IMPORT_ISSUE_IO_ICON: &str = "⚠";
pub const IMPORT_ISSUE_IO_TITLE: &str = N_!("Read error");
pub const IMPORT_ISSUE_IO_ROW: &str = N_!("The file could not be read");
pub const IMPORT_ISSUE_CUE_ICON: &str = "♫";
pub const IMPORT_ISSUE_CUE_TITLE: &str = N_!("CUE sheet not applied");
pub const IMPORT_ISSUE_CUE_ROW: &str = N_!("The sheet beside this file could not be applied to it");
pub const IMPORT_ISSUE_UNKNOWN_ICON: &str = "?";
pub const IMPORT_ISSUE_UNKNOWN_TITLE: &str = N_!("Unclassified");
pub const IMPORT_ISSUE_UNKNOWN_ROW: &str = N_!("The error could not be classified");
pub const IMPORT_ISSUE_HINT_PREFIX: &str = N_!("Imported without metadata");
pub const IMPORT_ISSUE_EDIT_TAGS: &str = N_!("Open in Tag Editor");
pub const IMPORT_ISSUE_SHOW_FILES: &str = N_!("Show in Files");
pub const IMPORT_ISSUE_RETRY_ALL: &str = N_!("Retry all");
pub const IMPORT_ISSUE_DISMISS_ALL: &str = N_!("Dismiss all");
pub const IMPORT_ISSUE_EXPORT: &str = N_!("Export list…");
pub const IMPORT_ISSUE_EXPORT_TITLE: &str = N_!("Export import errors");
pub const IMPORT_ISSUE_RESTORE: &str = N_!("Restore");
pub const IMPORT_ISSUE_DISMISSED: &str = N_!("{count} dismissed · Show");
pub const IMPORT_ISSUE_HIDE_DISMISSED: &str = N_!("Hide dismissed");
pub const IMPORT_ISSUE_DISMISS_FAILED: &str = N_!("Could not dismiss — the file is unavailable");
pub const IMPORT_ISSUE_RETRY_ALL_FAILED: &str = N_!("Could not retry all import errors");
pub const IMPORT_ISSUE_EXPORT_FAILED: &str = N_!("Could not export the import-error list");
pub const IMPORT_ISSUE_DETAILS: &str = N_!("Details");

pub fn import_issue_file_count(count: usize) -> String {
    let value = count.to_string();
    plural("{count} file", "{count} files", count, &[("count", &value)])
}

pub fn import_issue_seen(count: i64) -> String {
    let count = usize::try_from(count.max(0)).unwrap_or(usize::MAX);
    let value = count.to_string();
    plural(
        "seen in {count} scan",
        "seen in {count} scans",
        count,
        &[("count", &value)],
    )
}

pub fn import_issue_dismissed(count: u32) -> String {
    formatted(IMPORT_ISSUE_DISMISSED, &[("count", &count.to_string())])
}

pub fn import_issue_failed(count: u32) -> String {
    let value = count.to_string();
    plural(
        "{count} failed",
        "{count} failed",
        count as usize,
        &[("count", &value)],
    )
}

/// FB-6's single exception to silent background missing-file feedback.
pub const TRACK_UNAVAILABLE_SKIPPED: &str = N_!("Track unavailable — skipped");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_counts_select_the_form_by_their_total() {
        assert_eq!(missing_relink_result(1, 2), "1 of 2 tracks relinked");
        assert_eq!(missing_relink_result(0, 1), "0 of 1 track relinked");
        assert_eq!(missing_remove_all(1), "Remove 1 track from library");
        assert_eq!(missing_remove_all(2), "Remove all 2 from library");
        assert_eq!(missing_last_relinked(1), "Last scan relinked 1 track");
        assert_eq!(missing_last_relinked(2), "Last scan relinked 2 tracks");
    }

    #[test]
    fn missing_removal_bodies_agree_with_their_track_count() {
        assert!(missing_remove_body(1).starts_with(
            "This removes 1 track from the library, including its rating, playlist entries,"
        ));
        assert!(missing_remove_body(2).starts_with(
            "This removes 2 tracks from the library, including their ratings, playlist entries,"
        ));
        assert!(missing_unlocatable_remove_body(1).starts_with(
            "This file may still exist, but Reprise no longer knows where it is. This removes 1 track "
        ));
        assert!(missing_unlocatable_remove_body(2).starts_with(
            "These files may still exist, but Reprise no longer knows where they are. This removes 2 tracks "
        ));
    }

    #[test]
    fn auto_clean_body_agrees_with_its_track_count() {
        assert!(missing_auto_clean_body(1, 30).starts_with(
            "This will remove 1 track now (deleted more than 30 days ago), including its rating,"
        ));
        assert!(missing_auto_clean_body(2, 90).starts_with(
            "This will remove 2 tracks now (deleted more than 90 days ago), including their ratings,"
        ));
    }
}
