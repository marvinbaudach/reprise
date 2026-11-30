//! The spellings of time that Reprise persists. Each one is read back by an
//! older or newer build, so none may change.

use jiff::tz::TimeZone;
use jiff::Timestamp;

use super::Date;

/// The epoch month a timestamp outside the calendar silently becomes.
const EPOCH_MONTH_KEY: &str = "1970-01";
const NANOS_PER_SECOND: i128 = 1_000_000_000;
const NANOS_PER_MILLI: i128 = 1_000_000;
const NANOS_PER_MICRO: i128 = 1_000;

/// `YYYY-MM-DD`, zero padded, so keys compare as text in date order. This is
/// the `date_key` of a stored concert and the bound its queries compare with.
#[must_use]
pub fn date_key(date: Date) -> String {
    format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day())
}

/// `YYYY-MM` of the UTC month a Unix second falls in. A second outside the
/// calendar reads as the epoch month rather than failing.
#[must_use]
pub fn month_key(unix: i64) -> String {
    let Ok(instant) = Timestamp::from_second(unix) else {
        return EPOCH_MONTH_KEY.to_owned();
    };
    let date = TimeZone::UTC.to_datetime(instant);
    format!("{:04}-{:02}", date.year(), date.month())
}

/// The stamp of a run-log line: RFC 3339 in UTC with exactly three digits of
/// milliseconds (cut, never rounded) and a `Z`.
#[must_use]
pub fn run_log_stamp(at: Timestamp) -> String {
    let milliseconds = at.as_nanosecond().rem_euclid(NANOS_PER_SECOND) / NANOS_PER_MILLI;
    format!("{}.{milliseconds:03}Z", seconds_text(at))
}

/// The stamp of the running marker and the panic report: RFC 3339 in UTC with a
/// numeric `+00:00` offset (never `Z`) and a fraction that is left out when
/// zero, otherwise shown to the next whole group of three digits.
#[must_use]
pub fn crash_stamp(at: Timestamp) -> String {
    let nanos = at.as_nanosecond().rem_euclid(NANOS_PER_SECOND);
    let fraction = if nanos == 0 {
        String::new()
    } else if nanos % NANOS_PER_MILLI == 0 {
        format!(".{:03}", nanos / NANOS_PER_MILLI)
    } else if nanos % NANOS_PER_MICRO == 0 {
        format!(".{:06}", nanos / NANOS_PER_MICRO)
    } else {
        format!(".{nanos:09}")
    };
    format!("{}{fraction}+00:00", seconds_text(at))
}

/// `YYYY-MM-DDTHH:MM:SS` of the UTC wall clock.
fn seconds_text(at: Timestamp) -> String {
    let at = TimeZone::UTC.to_datetime(at);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}
