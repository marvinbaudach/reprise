//! Copy of the smart playlist editor and the smart row's context menu.

use reprise_core::library::smart_rules::{RuleField, RuleOp};

use super::{formatted, pgettext, plural, text};

pub const NEW_SMART_PLAYLIST: &str = N_!("New smart playlist");
pub const EDIT_SMART_PLAYLIST_HEADING: &str = N_!("Edit smart playlist");
pub const EDIT_SMART_PLAYLIST: &str = N_!("Edit smart playlist…");
pub const DELETE_SMART_PLAYLIST: &str = N_!("Delete smart playlist…");
pub const SMART_PLAYLIST_DELETE_RESPONSE: &str = N_!("Delete Smart Playlist");
pub const SMART_PLAYLIST_DELETE_BODY: &str =
    N_!("The smart playlist will be deleted. Its tracks will remain in your library.");
pub const SMART_PLAYLIST_NAME: &str = N_!("Name");
pub const SMART_PLAYLIST_RULES: &str = N_!("Tracks must match all of these rules");
pub const SMART_PLAYLIST_NO_RULES: &str = N_!("Without rules, every track matches.");
pub const SMART_PLAYLIST_ADD_RULE: &str = N_!("Add rule");
pub const SMART_PLAYLIST_REMOVE_RULE: &str = N_!("Remove rule");
pub const SMART_PLAYLIST_RULE_FIELD: &str = N_!("Rule field");
pub const SMART_PLAYLIST_RULE_CONDITION: &str = N_!("Rule condition");
pub const SMART_PLAYLIST_RULE_VALUE: &str = N_!("Rule value");
pub const SMART_PLAYLIST_DATE_HINT: &str = N_!("YYYY-MM-DD");
pub const SMART_PLAYLIST_DURATION_HINT: &str = N_!("Minutes:seconds");
pub const SMART_PLAYLIST_SORT: &str = N_!("Sort by");
pub const SMART_PLAYLIST_ORDER: &str = N_!("Order");
pub const SMART_PLAYLIST_ASCENDING: &str = N_!("Ascending");
pub const SMART_PLAYLIST_DESCENDING: &str = N_!("Descending");
pub const SMART_PLAYLIST_LIMIT: &str = N_!("Limit number of tracks");
pub const SMART_PLAYLIST_MAX_TRACKS: &str = N_!("Maximum tracks");
pub const SMART_PLAYLIST_UNSUPPORTED: &str = N_!(
    "This smart playlist uses rules or an order that this editor cannot show. You can rename it; everything else stays as it is."
);
pub const SMART_PLAYLIST_STALE: &str =
    N_!("This smart playlist changed in the meantime. Close this dialog and try again.");
pub const SMART_PLAYLIST_SAVE_FAILED: &str = N_!("Could not save the smart playlist.");

pub fn smart_playlist_deleted_toast(name: &str) -> String {
    formatted(N_!("Smart playlist “{name}” deleted"), &[("name", name)])
}

pub fn smart_playlist_delete_failed_toast(name: &str) -> String {
    formatted(
        N_!("Could not delete smart playlist “{name}”"),
        &[("name", name)],
    )
}

/// A field as the track list's column header names it, where it has one.
pub fn smart_field(field: RuleField) -> String {
    text(match field {
        RuleField::Title => N_!("Title"),
        RuleField::Artist => N_!("Artist"),
        RuleField::Album => N_!("Album"),
        RuleField::Genre => N_!("Genre"),
        RuleField::Year => N_!("Year"),
        RuleField::Rating => N_!("Rating"),
        RuleField::PlayCount => super::COLUMN_PLAY_COUNT,
        RuleField::Duration => super::COLUMN_LENGTH,
        RuleField::LastPlayed => N_!("Last played"),
        RuleField::Added => super::COLUMN_ADDED,
    })
}

/// The label of a sort key from `SMART_SORT_FIELDS`.
pub fn smart_sort_field(sort_field: &str) -> String {
    RuleField::ALL
        .into_iter()
        .find(|field| field.column() == sort_field)
        .map_or_else(|| sort_field.to_string(), smart_field)
}

/// The operator as it reads after `field`.
pub fn smart_operator(field: RuleField, op: RuleOp) -> String {
    match (field, op) {
        (RuleField::LastPlayed, RuleOp::IsSet) => {
            pgettext("smart playlist rule", "has been played")
        }
        (RuleField::LastPlayed, RuleOp::IsNotSet) => {
            pgettext("smart playlist rule", "has never been played")
        }
        (RuleField::LastPlayed | RuleField::Added, RuleOp::Less) => {
            pgettext("smart playlist rule", "is before")
        }
        (RuleField::LastPlayed | RuleField::Added, RuleOp::AtLeast) => {
            pgettext("smart playlist rule", "is on or after")
        }
        (RuleField::Duration, RuleOp::Greater) => pgettext("smart playlist rule", "is longer than"),
        (RuleField::Duration, RuleOp::Less) => pgettext("smart playlist rule", "is shorter than"),
        (_, RuleOp::Is) => pgettext("smart playlist rule", "is"),
        (_, RuleOp::IsNot) => pgettext("smart playlist rule", "is not"),
        (_, RuleOp::Contains) => pgettext("smart playlist rule", "contains"),
        (_, RuleOp::Greater) => pgettext("smart playlist rule", "is greater than"),
        (_, RuleOp::Less) => pgettext("smart playlist rule", "is less than"),
        (_, RuleOp::AtLeast) => pgettext("smart playlist rule", "is at least"),
        (_, RuleOp::AtMost) => pgettext("smart playlist rule", "is at most"),
        (_, RuleOp::IsSet) => pgettext("smart playlist rule", "is set"),
        (_, RuleOp::IsNotSet) => pgettext("smart playlist rule", "is not set"),
    }
}

/// A rating choice in words, so that it has a name of its own.
pub fn smart_rating(stars: u32) -> String {
    if stars == 0 {
        return text(N_!("No rating"));
    }
    plural(
        "{count} star",
        "{count} stars",
        stars as usize,
        &[("count", &stars.to_string())],
    )
}
