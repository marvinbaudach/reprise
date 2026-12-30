use super::*;
use reprise_core::device_sync::SyncStep;
use reprise_core::time::{shift_days, Timestamp};

#[test]
fn step_glyph_uses_one_sync_vocabulary() {
    assert_eq!(step_glyph(&SyncStep::Transcoding), "⟳ transcoding ·");
    assert_eq!(step_glyph(&SyncStep::Copying), "↑");
    assert_eq!(step_glyph(&SyncStep::WritingAnalysis), "↑ analysis ·");
    assert_eq!(step_glyph(&SyncStep::WritingLyrics), "↑ lyrics ·");
    assert_eq!(step_glyph(&SyncStep::Removing), "− removing ·");
    assert_eq!(step_glyph(&SyncStep::WritingPlaylists), "≡");
    assert_eq!(step_glyph(&SyncStep::WritingTrackMetadata), "≡ metadata ·");
}

#[test]
fn byte_formatting_uses_compact_binary_units() {
    assert_eq!(format_bytes(0), "0 B");
    assert_eq!(format_bytes(1_024), "1.0 KiB");
    assert_eq!(format_bytes(2 * 1_024 * 1_024), "2.0 MiB");
    assert_eq!(free_space(Some(2 * 1_024 * 1_024)), "2.0 MiB free");
}

#[test]
fn tip_2a_eject_tooltip_names_reason_while_syncing() {
    assert_eq!(eject_tooltip(true), "Eject device — Sync in progress");
    assert_eq!(eject_tooltip(false), "Eject device");
}

#[test]
fn device_open_action_names_its_target() {
    assert_eq!(open_device_label("Pixel 8"), "Open Pixel 8");
}

#[test]
fn retired_media_notice_names_the_configured_target_folder() {
    assert_eq!(
        legacy_media_notice("/Audio/Reprise"),
        "Podcast and YouTube files are no longer synced and were left untouched outside /Audio/Reprise."
    );
}

#[test]
fn track_progress_keeps_both_counts_visible() {
    assert_eq!(track_progress(2, 5), "2 of 5 tracks");
}

#[test]
fn mtp_22_balance_text_matches_the_designs_exact_vocabulary() {
    use reprise_core::device_sync::SyncBalance;

    let balance = SyncBalance {
        files_to_copy: 14,
        bytes_to_copy: (2.6 * 1024.0 * 1024.0 * 1024.0) as u64,
        files_to_remove: 3,
        bytes_freed: 148 * 1024 * 1024,
        playlists_rewritten: 2,
    };

    assert_eq!(
        balance_text(&balance),
        "14 files to copy · 2.6 GiB · 3 to remove · 2 playlists to update"
    );
}

#[test]
fn mtp_22_deletions_only_balance_never_claims_zero_bytes_to_copy() {
    use reprise_core::device_sync::SyncBalance;

    let balance = SyncBalance {
        files_to_copy: 0,
        bytes_to_copy: 0,
        files_to_remove: 3,
        bytes_freed: 148 * 1024 * 1024,
        playlists_rewritten: 0,
    };

    assert_eq!(balance_text(&balance), "3 to remove");
}

#[test]
fn relative_time_buckets_minutes_hours_and_days() {
    let now = Timestamp::from_second(1_753_723_200).unwrap_or_default();
    assert_eq!(
        relative_time(now, now - std::time::Duration::from_secs(10)),
        "just now"
    );
    assert_eq!(
        relative_time(now, now - std::time::Duration::from_secs(12 * 60)),
        "12 min ago"
    );
    assert_eq!(
        relative_time(now, now - std::time::Duration::from_secs(3 * 60 * 60)),
        "3 h ago"
    );
    assert_eq!(relative_time(now, shift_days(now, -2)), "2 d ago");
}

#[test]
fn pinned_1460_date_and_time_join_through_one_translatable_template() {
    assert_eq!(DATE_AT_TIME, "{date} at {time}");
    assert_eq!(date_at_time("4 Dec 2026", "14:05"), "4 Dec 2026 at 14:05");
}

#[test]
fn single_counts_name_their_unit_in_the_singular() {
    assert_eq!(picker_content(1), "1 track");
    assert_eq!(picker_content(2), "2 tracks");
    assert_eq!(music_track_count(1), "1 track");
    assert_eq!(track_progress(0, 1), "0 of 1 track");
    assert_eq!(syncing_files(0, 1), "Syncing · 0 of 1 file");
    assert_eq!(syncing_files(1, 2), "Syncing · 1 of 2 files");
}

#[test]
fn mtp_22_single_counts_in_both_balances_are_singular() {
    use reprise_core::device_sync::SyncBalance;

    let balance = SyncBalance {
        files_to_copy: 1,
        bytes_to_copy: 1_024,
        files_to_remove: 1,
        bytes_freed: 2_048,
        playlists_rewritten: 1,
    };

    assert_eq!(
        balance_text(&balance),
        "1 file to copy · 1.0 KiB · 1 to remove · 1 playlist to update"
    );
    assert_eq!(
        detailed_balance_text(&balance),
        "To copy 1 file · 1.0 KiB · To remove 1 file · 2.0 KiB · Playlists rewritten 1"
    );
}

#[test]
fn mtp_22_detailed_balance_keeps_its_wording_for_several_and_none() {
    use reprise_core::device_sync::SyncBalance;

    let balance = SyncBalance {
        files_to_copy: 14,
        bytes_to_copy: 1_024,
        files_to_remove: 3,
        bytes_freed: 2_048,
        playlists_rewritten: 2,
    };
    assert_eq!(
        detailed_balance_text(&balance),
        "To copy 14 files · 1.0 KiB · To remove 3 files · 2.0 KiB · Playlists rewritten 2"
    );

    let idle = SyncBalance {
        files_to_copy: 0,
        bytes_to_copy: 0,
        files_to_remove: 0,
        bytes_freed: 0,
        playlists_rewritten: 0,
    };
    assert_eq!(detailed_balance_text(&idle), "Nothing pending");
}

#[test]
fn picker_footer_counts_selected_playlists_and_their_tracks() {
    assert_eq!(picker_footer(1, 1, 1_024), "1 selected · 1 track · 1.0 KiB");
}

/// English reads alike for every count, so this stands in a catalog that does
/// not, the way German, Spanish, French and Italian catalogs do not.
#[test]
fn picker_footer_inflects_by_the_selected_playlists_not_their_tracks() {
    let inflecting = |_: &str, _: &str, count: usize, _: &[(&str, &str)]| {
        String::from(if count == 1 { "one" } else { "several" })
    };

    assert_eq!(picker_footer_with(inflecting, 1, 2, 0), "one");
    assert_eq!(picker_footer_with(inflecting, 2, 1, 0), "several");
}

#[test]
fn failed_item_count_names_one_item_in_the_singular() {
    assert_eq!(sync_items_failed(1), "1 synchronization item failed");
    assert_eq!(sync_items_failed(2), "2 synchronization items failed");
}

#[test]
fn mtp_29_card_counts_read_the_same_for_one_and_several() {
    assert_eq!(card_to_copy(1), "1 to copy");
    assert_eq!(card_to_copy(2), "2 to copy");
    assert_eq!(to_remove(1), "1 to remove");
    assert_eq!(to_remove(2), "2 to remove");
    assert_eq!(removal_only(1, 1_024), "1 to remove · frees 1.0 KiB");
    assert_eq!(removal_only(2, 1_024), "2 to remove · frees 1.0 KiB");
}

#[test]
fn mtp_50_remembered_status_words_every_age() {
    use reprise_core::device_sync::RememberedAge;

    for (age, expected) in [
        (
            RememberedAge::NeverVerified,
            "Not connected · never verified",
        ),
        (RememberedAge::JustNow, "Not connected · synced just now"),
        (
            RememberedAge::Minutes(1),
            "Not connected · synced 1 min ago",
        ),
        (
            RememberedAge::Minutes(2),
            "Not connected · synced 2 min ago",
        ),
        (RememberedAge::Hours(1), "Not connected · synced 1 hour ago"),
        (
            RememberedAge::Hours(2),
            "Not connected · synced 2 hours ago",
        ),
        (RememberedAge::Days(1), "Not connected · synced 1 day ago"),
        (RememberedAge::Days(2), "Not connected · synced 2 days ago"),
    ] {
        assert_eq!(remembered_status(age), expected);
    }
}

/// Without a catalog both forms read the same English, so only the recorded
/// count shows which number selected the form.
#[test]
fn mtp_29_count_lines_select_the_form_by_their_own_count() {
    use crate::i18n::take_last_plural_count;

    for count in [1_u32, 2] {
        card_to_copy(count as usize);
        assert_eq!(take_last_plural_count(), Some(count));
        to_remove(count as usize);
        assert_eq!(take_last_plural_count(), Some(count));
        removal_only(count as usize, 1_024);
        assert_eq!(take_last_plural_count(), Some(count));
        sync_complete(count);
        assert_eq!(take_last_plural_count(), Some(count));
    }
}

#[test]
fn device_toasts_name_the_device_and_the_progress() {
    assert_eq!(device_disconnected("Pixel", None), "Pixel disconnected");
    assert_eq!(
        device_disconnected("Pixel", Some((1, 2))),
        "Pixel disconnected — sync incomplete (1 of 2)"
    );
    assert_eq!(sync_complete(1), "Sync complete · 1 copied");
}
