macro_rules! N_ {
    ($message:literal) => {
        $message
    };
}

use super::{formatted, plural};

pub const CONCERTS: &str = N_!("Concerts");
pub const CONCERTS_DESCRIPTION: &str =
    N_!("Show upcoming concerts for library artists · contacts event providers");
pub const CONCERTS_DATE: &str = N_!("Date");
pub const CONCERTS_ARTIST: &str = N_!("Artist");
pub const CONCERTS_CITY: &str = N_!("City");
pub const CONCERTS_VENUE: &str = N_!("Venue");
pub const CONCERTS_DISTANCE: &str = N_!("Distance");
pub const CONCERTS_TICKETS: &str = N_!("Tickets");
pub const CONCERTS_ON_SALE: &str = N_!("On sale");
pub const CONCERTS_OFF_SALE: &str = N_!("Off sale");
pub const CONCERTS_UNKNOWN: &str = N_!("Unknown");
pub const CONCERTS_OFF_SALE_TOOLTIP: &str =
    N_!("The ticket source reports no active sale. This can mean sold out, or not on sale yet.");
pub const CONCERTS_ADD_FILTER: &str = N_!("+ Add filter");
pub const CONCERTS_CLEAR_ALL: &str = N_!("Clear all ×");
pub const CONCERTS_RADIUS: &str = N_!("Radius");
pub const CONCERTS_COUNTRY: &str = N_!("Country");
pub const CONCERTS_DATE_RANGE: &str = N_!("Date range");
pub const CONCERTS_SOURCE: &str = N_!("Source");
pub const CONCERTS_ALL_UPCOMING: &str = N_!("All upcoming");
pub const CONCERTS_NEXT_30_DAYS: &str = N_!("Next 30 days");
pub const CONCERTS_NEXT_3_MONTHS: &str = N_!("Next 3 months");
pub const CONCERTS_NEXT_6_MONTHS: &str = N_!("Next 6 months");
pub const CONCERTS_LIBRARY_ARTISTS_ONLY: &str = N_!("Library artists only");
pub const CONCERTS_INCLUDE_SIMILAR: &str = N_!("Include similar artists");
pub const CONCERTS_SET_LOCATION_TOOLTIP: &str = N_!("Set a location in Preferences");
pub const CONCERTS_NO_DATA_TITLE: &str = N_!("No concert data yet");
pub const CONCERTS_NO_UPCOMING_TITLE: &str = N_!("No upcoming concerts for your artists");
pub const CONCERTS_COULD_NOT_REFRESH: &str = N_!("Couldn't refresh concerts");
pub const CONCERTS_NEEDS_CONFIGURATION: &str = N_!("Concerts needs provider credentials");
pub const CONCERTS_CACHED_FAILURE_DESCRIPTION: &str =
    N_!("Saved concerts stay available. Ticket and event links need a connection.");
pub const CONCERTS_EMPTY_FAILURE_DESCRIPTION: &str =
    N_!("There are no saved concerts to show. Your music is unaffected.");
pub const CONCERTS_CONFIGURATION_DESCRIPTION: &str =
    N_!("Saved concerts stay available. Add credentials in Preferences to refresh them.");
pub const CONCERTS_NO_LINK: &str = N_!("No ticket or event link available");
pub const CONCERTS_PLAY_WINDOW: &str = N_!("Consider artists played in the last N days");
pub const CONCERTS_SIMILAR_ENABLED: &str = N_!("Include similar artists");
pub const CONCERTS_SIMILAR_COUNT: &str = N_!("Similar artists per top artist");
pub const CONCERTS_OFF: &str = N_!("Off");
pub const CONCERTS_NO_LOCATION_DESCRIPTION: &str =
    N_!("Distance and the radius filter stay switched off until a city is known.");
pub const FEED_LOADED_AT: &str = N_!("Up to date — loaded at {time}");
pub const FEED_CHECKED_AT: &str = N_!("Up to date — checked {time}");
pub const CONCERTS_UPDATING: &str = N_!("Updating concerts …");
pub const FEED_NOT_LOADED: &str = N_!("Not loaded yet");
pub const FEED_NETWORK_OFF: &str = N_!("Online sources are off");
pub const FEED_RELOAD: &str = N_!("Reload");
pub const CONCERTS_UPDATE_FAILED: &str = N_!("Update failed — showing saved concerts from {time}");
pub const CONCERTS_OFFLINE: &str = N_!("Offline — showing saved concerts from {time}");

#[cfg(test)]
pub fn concert_count_line(shown: usize, total: usize) -> String {
    concert_count(&shown.to_string(), total)
}

/// FIL-2: the same line with the shown number accented. The bold goes in as
/// the *argument*, not as a substring search over the rendered sentence — a
/// translation that puts the total first would otherwise bold the wrong
/// number, silently.
pub fn concert_count_line_markup(shown: usize, total: usize) -> String {
    concert_count(&format!("<b>{shown}</b>"), total)
}

fn concert_count(shown: &str, total: usize) -> String {
    plural(
        "{shown} of {total} concert",
        "{shown} of {total} concerts",
        total,
        &[("shown", shown), ("total", &total.to_string())],
    )
}

pub fn concert_total_line(total: usize) -> String {
    plural(
        "{total} concert",
        "{total} concerts",
        total,
        &[("total", &total.to_string())],
    )
}

pub fn concerts_location_radius(city: &str, radius: u32) -> String {
    formatted(
        N_!("{city} · {radius} km"),
        &[("city", city), ("radius", &radius.to_string())],
    )
}

pub fn concerts_location_name(city: &str, country: Option<&str>) -> String {
    country
        .map(str::trim)
        .filter(|country| !country.is_empty())
        .map_or_else(
            || city.to_owned(),
            |country| {
                formatted(
                    N_!("{city}, {country}"),
                    &[("city", city), ("country", country)],
                )
            },
        )
}

pub fn concerts_radius_off(radius: u32) -> String {
    formatted(N_!("{radius} km · off"), &[("radius", &radius.to_string())])
}

pub fn concerts_no_location_title(total: usize) -> String {
    plural(
        "No location set — showing {total} concert worldwide",
        "No location set — showing all {total} concerts worldwide",
        total,
        &[("total", &total.to_string())],
    )
}

pub fn concert_similar_caption(artist: &str) -> String {
    formatted(N_!("similar to {artist}"), &[("artist", artist)])
}

pub fn concerts_opens_source(source: &str) -> String {
    formatted(N_!("Opens {source}"), &[("source", source)])
}

pub fn feed_loaded_at(time: &str) -> String {
    formatted(FEED_LOADED_AT, &[("time", time)])
}

pub fn feed_checked_at(time: &str) -> String {
    formatted(FEED_CHECKED_AT, &[("time", time)])
}

pub fn concerts_update_failed(time: &str) -> String {
    formatted(CONCERTS_UPDATE_FAILED, &[("time", time)])
}

pub fn concerts_offline(time: &str) -> String {
    formatted(CONCERTS_OFFLINE, &[("time", time)])
}

pub(in crate::ui) fn concerts_feed_footer_copy() -> crate::ui::feed_footer::FeedFooterCopy {
    crate::ui::feed_footer::FeedFooterCopy {
        updating: CONCERTS_UPDATING,
        no_credentials: CONCERTS_NEEDS_CONFIGURATION,
        failed: concerts_update_failed,
        offline: concerts_offline,
    }
}

pub fn show_all_concerts(total: usize) -> String {
    plural(
        "Show {total} concert",
        "Show all {total} concerts",
        total,
        &[("total", &total.to_string())],
    )
}

pub fn concerts_end_of_radius(hidden: usize, radius: f64, city: Option<&str>) -> String {
    let radius = if radius.fract() == 0.0 {
        format!("{radius:.0}")
    } else {
        radius.to_string()
    };
    let hidden_text = hidden.to_string();
    city.map_or_else(
        || {
            plural(
                "End of results — {hidden} concert hidden by the {radius} km radius",
                "End of results — {hidden} concerts hidden by the {radius} km radius",
                hidden,
                &[("hidden", &hidden_text), ("radius", &radius)],
            )
        },
        |city| {
            plural(
                "End of results — {hidden} concert hidden by the {radius} km radius around {city}",
                "End of results — {hidden} concerts hidden by the {radius} km radius around {city}",
                hidden,
                &[
                    ("hidden", &hidden_text),
                    ("radius", &radius),
                    ("city", city),
                ],
            )
        },
    )
}

pub fn concerts_radius_km(radius: u32) -> String {
    formatted(N_!("{radius} km"), &[("radius", &radius.to_string())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concert_count_line_formats_shown_and_total() {
        assert_eq!(concert_count_line(5, 23), "5 of 23 concerts");
        assert_eq!(concert_count_line(0, 1), "0 of 1 concert");
        assert_eq!(concert_count_line(1, 2), "1 of 2 concerts");
        assert_eq!(concert_total_line(1), "1 concert");
    }

    #[test]
    fn concert_similar_caption_formats_seed_artist() {
        assert_eq!(
            concert_similar_caption("Lorna Shore"),
            "similar to Lorna Shore"
        );
    }

    #[test]
    fn show_all_concerts_formats_count() {
        assert_eq!(show_all_concerts(1), "Show 1 concert");
        assert_eq!(show_all_concerts(14), "Show all 14 concerts");
    }

    #[test]
    fn location_and_radius_notes_pick_a_form_by_their_count() {
        use crate::i18n::take_last_plural_count;

        assert_eq!(
            concerts_no_location_title(1),
            "No location set — showing 1 concert worldwide"
        );
        assert_eq!(take_last_plural_count(), Some(1));
        assert_eq!(
            concerts_end_of_radius(1, 50.0, None),
            "End of results — 1 concert hidden by the 50 km radius"
        );
        assert_eq!(take_last_plural_count(), Some(1));
        assert_eq!(
            concerts_end_of_radius(2, 50.0, Some("Bern")),
            "End of results — 2 concerts hidden by the 50 km radius around Bern"
        );
        assert_eq!(take_last_plural_count(), Some(2));
    }

    #[test]
    fn set_15_location_name_omits_the_separator_without_a_country() {
        assert_eq!(
            concerts_location_name("Zürich", Some("Schweiz")),
            "Zürich, Schweiz"
        );
        assert_eq!(concerts_location_name("Zürich", None), "Zürich");
        assert_eq!(concerts_location_name("Zürich", Some("")), "Zürich");
        assert_eq!(concerts_location_name("Zürich", Some("  ")), "Zürich");
    }
}
