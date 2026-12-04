//! The local zone and the local calendar. Every function that depends on a
//! zone takes it as a parameter; only [`system_zone`] and [`local_today`] read
//! the machine's own, so the arithmetic is testable with a fixed zone.

use jiff::civil::{DateTime, Weekday};
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{Span, Timestamp};
use std::sync::atomic::{AtomicBool, Ordering};

use super::Date;

/// The machine's time zone. A zone that cannot be detected (no `TZ`, no
/// `/etc/localtime`, no Android `persist.sys.timezone`) reads as UTC, with a
/// warning so the fallback is never silent.
#[must_use]
pub fn system_zone() -> TimeZone {
    TimeZone::try_system().unwrap_or_else(|error| {
        static WARNED: AtomicBool = AtomicBool::new(false);
        if !WARNED.swap(true, Ordering::Relaxed) {
            tracing::warn!(%error, "the system time zone is unknown, using UTC");
        }
        TimeZone::UTC
    })
}

/// Today's date on the machine's clock and zone.
#[must_use]
pub fn local_today() -> Date {
    today_in(&system_zone(), Timestamp::now().as_second())
}

/// The calendar day `unix` falls on in `zone`. A second outside the calendar
/// reads as today's UTC date, so a damaged timestamp never blocks the caller.
#[must_use]
pub fn today_in(zone: &TimeZone, unix: i64) -> Date {
    local_date_at(zone, unix).unwrap_or_else(|| TimeZone::UTC.to_datetime(Timestamp::now()).date())
}

/// The calendar day and wall-clock time `unix` falls on in `zone`, or `None`
/// outside the calendar.
#[must_use]
pub fn local_datetime_at(zone: &TimeZone, unix: i64) -> Option<DateTime> {
    Timestamp::from_second(unix)
        .ok()
        .map(|instant| zone.to_datetime(instant))
}

/// The calendar day `unix` falls on in `zone`, or `None` outside the calendar.
#[must_use]
pub fn local_date_at(zone: &TimeZone, unix: i64) -> Option<Date> {
    local_datetime_at(zone, unix).map(DateTime::date)
}

/// The Unix second of a local wall-clock time. A time that happens twice (the
/// clocks go back) takes its first pass; a time the clocks skip does not exist
/// and is `None`.
#[must_use]
pub fn local_unix_at(zone: &TimeZone, local: DateTime) -> Option<i64> {
    let ambiguous = zone.to_ambiguous_timestamp(local);
    if matches!(ambiguous.offset(), AmbiguousOffset::Gap { .. }) {
        return None;
    }
    ambiguous.earlier().ok().map(Timestamp::as_second)
}

/// The Unix second local midnight of `date` begins at, or `None` when the
/// clocks skip it.
#[must_use]
pub fn local_midnight_unix(zone: &TimeZone, date: Date) -> Option<i64> {
    local_unix_at(zone, date.to_datetime(jiff::civil::Time::midnight()))
}

/// The Monday that begins the calendar week holding `date`.
#[must_use]
pub fn monday_of(date: Date) -> Date {
    let back = date.weekday().since(Weekday::Monday);
    date.saturating_sub(Span::new().days(back))
}
