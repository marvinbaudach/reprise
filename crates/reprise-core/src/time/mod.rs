//! The one place `reprise-core` reads the clock, formats a stored time and
//! parses an external one.
//!
//! Everything else in the workspace asks this module instead of a date crate:
//! the stored formats (date keys, month keys, the run-log and crash-marker
//! stamps) and the external parsers (feed dates, `Retry-After`, iTunes, YouTube
//! and MusicBrainz dates) are pinned byte for byte by `pinned_1385_*` tests, and
//! keeping them behind one door keeps them from drifting apart.
//!
//! * [`format`] renders the persisted spellings.
//! * [`parse`] reads the spellings other services send.
//! * [`zone`] resolves the local zone and local calendar days.

mod format;
mod parse;
mod zone;

pub use format::{
    crash_stamp, date_key, local_file_stamp, month_key, rfc3339_stamp, run_log_stamp,
};
pub use jiff::civil::Date;
pub use jiff::civil::DateTime;
pub use jiff::tz::TimeZone;
pub use jiff::Timestamp;
pub use parse::{
    parse_compact_date_utc, parse_date_key, parse_partial_date, parse_rfc2822, parse_rfc3339,
};
pub use zone::{
    local_date_at, local_datetime_at, local_midnight_unix, local_today, local_unix_at, monday_of,
    system_zone, today_in,
};

use jiff::{SignedDuration, Span};

/// The UTC zone, for callers that want the calendar of the instant itself.
pub const UTC: TimeZone = TimeZone::UTC;

const SECONDS_PER_DAY: i64 = 86_400;

/// The current instant.
#[must_use]
pub fn now() -> Timestamp {
    Timestamp::now()
}

/// The current instant as Unix seconds.
#[must_use]
pub fn now_unix() -> i64 {
    Timestamp::now().as_second()
}

/// A calendar date, or `None` for a combination that does not exist (a
/// `year` outside -9999..=9999, month 13, February 30th).
#[must_use]
pub fn date(year: i32, month: u32, day: u32) -> Option<Date> {
    Date::new(
        i16::try_from(year).ok()?,
        i8::try_from(month).ok()?,
        i8::try_from(day).ok()?,
    )
    .ok()
}

/// `date` shifted by a whole number of days, saturating at the calendar's ends.
#[must_use]
pub fn add_days(date: Date, days: i64) -> Date {
    match Span::new().try_days(days) {
        Ok(span) => date.saturating_add(span),
        Err(_) if days < 0 => Date::MIN,
        Err(_) => Date::MAX,
    }
}

/// `date` shifted by whole calendar months. The day of the month clamps to the
/// last day of a shorter month (31 August plus three months is 30 November).
/// `None` when the result leaves the calendar.
#[must_use]
pub fn add_months(date: Date, months: i32) -> Option<Date> {
    date.checked_add(Span::new().try_months(months).ok()?).ok()
}

/// `instant` moved by a whole number of days (negative for the past),
/// saturating at the calendar's ends.
#[must_use]
pub fn shift_days(instant: Timestamp, days: i64) -> Timestamp {
    let shift = SignedDuration::from_secs(days.saturating_mul(SECONDS_PER_DAY));
    instant.saturating_add(shift).unwrap_or(if days < 0 {
        Timestamp::MIN
    } else {
        Timestamp::MAX
    })
}

/// Whole days from `from` to `to` (negative when `to` is earlier).
#[must_use]
pub fn days_between(from: Date, to: Date) -> i64 {
    to.duration_since(from).as_secs() / SECONDS_PER_DAY
}

/// Whole minutes from `from` to `to`, truncated toward zero and signed.
#[must_use]
pub fn minutes_between(from: Timestamp, to: Timestamp) -> i64 {
    let nanos = to.as_nanosecond().saturating_sub(from.as_nanosecond());
    let minutes = nanos / 60_000_000_000;
    minutes.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Test helper: a date that must exist.
#[cfg(test)]
#[must_use]
pub fn ymd(year: i32, month: u32, day: u32) -> Date {
    date(year, month, day).expect("valid test date")
}

/// Test helper: the Unix second of a UTC wall-clock time that must exist.
#[cfg(test)]
#[must_use]
pub fn utc_unix(year: i16, month: i8, day: i8, hour: i8, minute: i8, second: i8) -> i64 {
    TimeZone::UTC
        .to_timestamp(jiff::civil::datetime(
            year, month, day, hour, minute, second, 0,
        ))
        .expect("valid test instant")
        .as_second()
}

#[cfg(test)]
mod tests;
