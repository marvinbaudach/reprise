//! The date spellings other services send. Each parser keeps the exact reach
//! of the one it replaced, because a feed that read before must still read:
//! where jiff is more permissive than the pinned behaviour, the input is
//! checked first.

use jiff::civil::{Date, Time};
use jiff::fmt::rfc2822::DateTimeParser;
use jiff::tz::TimeZone;
use jiff::Timestamp;

const DATE_KEY_LEN: usize = 10;
const MONTH_KEY_LEN: usize = 7;
const YEAR_KEY_LEN: usize = 4;
/// Fraction digits jiff reads; further digits are dropped, as feeds expect.
const MAX_FRACTION_DIGITS: usize = 9;
/// `YYYY-MM-DDTHH:MM:SS`, the part of an RFC 3339 stamp before any fraction.
const RFC3339_SECONDS_END: usize = 19;
const RFC3339_MINIMUM_LEN: usize = RFC3339_SECONDS_END + 1;
/// `+HH:MM`, the numeric zone an RFC 3339 stamp ends with.
const RFC3339_NUMERIC_OFFSET_LEN: usize = 6;

/// A `YYYY-MM-DD` key: four, two and two ASCII digits, nothing around them.
#[must_use]
pub fn parse_date_key(value: &str) -> Option<Date> {
    let bytes = value.as_bytes();
    if bytes.len() != DATE_KEY_LEN || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = digits(&bytes[0..4])?;
    let month = digits(&bytes[5..7])?;
    let day = digits(&bytes[8..10])?;
    date_from(year, month, day)
}

/// A MusicBrainz release date, which is `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
/// A missing month or day reads as the first.
#[must_use]
pub fn parse_partial_date(value: &str) -> Option<Date> {
    match value.len() {
        DATE_KEY_LEN => parse_date_key(value),
        MONTH_KEY_LEN => parse_date_key(&format!("{value}-01")),
        YEAR_KEY_LEN => parse_date_key(&format!("{value}-01-01")),
        _ => None,
    }
}

/// yt-dlp's `upload_date`, `YYYYMMDD`, as UTC midnight. Like the reader this
/// replaced, it takes the first four digits as the year and then up to two
/// each for month and day (`2026073` is 3 July 2026), and skips leading
/// whitespace before each numeric field, as the previous parser did.
#[must_use]
pub fn parse_compact_date_utc(value: &str) -> Option<Timestamp> {
    let mut rest = value;
    let mut field = |max_digits: usize| {
        rest = rest.trim_start();
        let len = rest
            .bytes()
            .take(max_digits)
            .take_while(u8::is_ascii_digit)
            .count();
        let (head, tail) = rest.split_at(len);
        rest = tail;
        digits(head.as_bytes())
    };
    let year = field(4)?;
    let month = field(2)?;
    let day = field(2)?;
    if !rest.is_empty() {
        return None;
    }
    let midnight = date_from(year, month, day)?.to_datetime(Time::midnight());
    TimeZone::UTC.to_timestamp(midnight).ok()
}

/// An RFC 2822 date such as `Wed, 22 Jul 2026 10:00:00 +0000`, as feeds and
/// HTTP `Retry-After` headers write it. Leading whitespace is skipped, trailing
/// whitespace is refused, and a weekday that does not match the date makes the
/// whole date unknown.
#[must_use]
pub fn parse_rfc2822(value: &str) -> Option<Timestamp> {
    if value.ends_with(char::is_whitespace) {
        return None;
    }
    let trimmed = value.trim_start();
    let fields = trimmed.split_whitespace().collect::<Vec<_>>();
    let comment_start = fields.iter().position(|field| field.starts_with('('));
    let zone_index = comment_start.unwrap_or(fields.len()).checked_sub(1)?;
    let zone = fields[zone_index];
    if zone.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && !is_chrono_named_zone(zone) {
        return None;
    }
    if zone.starts_with(['+', '-']) {
        let digits = zone.trim_start_matches(['+', '-']).as_bytes();
        if digits.len() == 4 && digits.iter().all(u8::is_ascii_digit) {
            let hour = u16::from(digits[0] - b'0') * 10 + u16::from(digits[1] - b'0');
            let minute = u16::from(digits[2] - b'0') * 10 + u16::from(digits[3] - b'0');
            if hour > 23 || minute > 59 {
                return None;
            }
        }
    }
    DateTimeParser::new().parse_timestamp(trimmed).ok()
}

fn is_chrono_named_zone(zone: &str) -> bool {
    matches!(
        zone.to_ascii_lowercase().as_str(),
        "gmt"
            | "ut"
            | "z"
            | "est"
            | "edt"
            | "cst"
            | "cdt"
            | "mst"
            | "mdt"
            | "pst"
            | "pdt"
            | "a"
            | "b"
            | "c"
            | "d"
            | "e"
            | "f"
            | "g"
            | "h"
            | "i"
            | "k"
            | "l"
            | "m"
            | "n"
            | "o"
            | "p"
            | "q"
            | "r"
            | "s"
            | "t"
            | "u"
            | "v"
            | "w"
            | "x"
            | "y"
    )
}

/// An RFC 3339 stamp such as `2026-07-22T10:00:00Z`. The separator may be `T`,
/// `t` or a space, the zone is `Z`/`z` or `+HH:MM`, and seconds are required.
/// Other zone spellings (`+0200`) and a bare date are unknown.
#[must_use]
pub fn parse_rfc3339(value: &str) -> Option<Timestamp> {
    let bytes = value.as_bytes();
    if bytes.len() < RFC3339_MINIMUM_LEN
        || !value.is_ascii()
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let (clock, zone) = split_fraction_and_zone(&value[RFC3339_SECONDS_END..])?;
    if !zone_is_rfc3339(zone) {
        return None;
    }
    let text = format!("{}{clock}{zone}", &value[..RFC3339_SECONDS_END]);
    text.parse::<Timestamp>().ok()
}

/// Splits what follows the seconds into the fraction (with its point, cut to
/// nine digits) and the zone. `None` when a fraction has no digits.
fn split_fraction_and_zone(rest: &str) -> Option<(String, &str)> {
    let Some(after_point) = rest.strip_prefix('.') else {
        return Some((String::new(), rest));
    };
    let digit_count = after_point.bytes().take_while(u8::is_ascii_digit).count();
    if digit_count == 0 {
        return None;
    }
    let (fraction, zone) = after_point.split_at(digit_count);
    let kept = &fraction[..fraction.len().min(MAX_FRACTION_DIGITS)];
    Some((format!(".{kept}"), zone))
}

fn zone_is_rfc3339(zone: &str) -> bool {
    if matches!(zone, "Z" | "z") {
        return true;
    }
    let bytes = zone.as_bytes();
    bytes.len() == RFC3339_NUMERIC_OFFSET_LEN
        && matches!(bytes[0], b'+' | b'-')
        && bytes[3] == b':'
        && bytes[1..3].iter().all(u8::is_ascii_digit)
        && bytes[4..6].iter().all(u8::is_ascii_digit)
        && (u16::from(bytes[1] - b'0') * 10 + u16::from(bytes[2] - b'0')) <= 23
        && (u16::from(bytes[4] - b'0') * 10 + u16::from(bytes[5] - b'0')) <= 59
}

fn date_from(year: u32, month: u32, day: u32) -> Option<Date> {
    super::date(i32::try_from(year).ok()?, month, day)
}

/// The value of a run of ASCII digits, or `None` for an empty or other run.
fn digits(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    bytes.iter().try_fold(0_u32, |value, digit| {
        value.checked_mul(10)?.checked_add(u32::from(digit - b'0'))
    })
}
