//! The horizon's last day, pinned as the chrono-based code spells it so the
//! move to jiff for #1385 can prove it changed none.

use chrono::NaiveDate;

use super::horizon_end;
use crate::concerts::DateHorizon;

fn end(year: i32, month: u32, day: u32, horizon: DateHorizon) -> Option<String> {
    horizon_end(NaiveDate::from_ymd_opt(year, month, day).unwrap(), horizon)
}

/// Pinned for #1385: the key is `YYYY-MM-DD` with a zero-padded month and day,
/// so keys compare as text in the same order as the dates.
#[test]
fn pinned_1385_the_horizon_end_is_a_zero_padded_date_key() {
    assert_eq!(
        end(2026, 3, 5, DateHorizon::Next30Days).as_deref(),
        Some("2026-04-04")
    );
    assert_eq!(
        end(2026, 1, 5, DateHorizon::Next3Months).as_deref(),
        Some("2026-04-05")
    );
    assert_eq!(
        end(2026, 1, 5, DateHorizon::Next6Months).as_deref(),
        Some("2026-07-05")
    );
    assert_eq!(
        end(2026, 12, 15, DateHorizon::Next30Days).as_deref(),
        Some("2027-01-14")
    );
    assert_eq!(
        end(2026, 12, 31, DateHorizon::Next30Days).as_deref(),
        Some("2027-01-30")
    );
}

/// Pinned for #1385: an open horizon has no last day.
#[test]
fn pinned_1385_an_open_horizon_has_no_end() {
    assert_eq!(end(2026, 3, 5, DateHorizon::AllUpcoming), None);
}

/// Pinned for #1385: adding months clamps to the last day of a shorter month
/// instead of spilling into the next one.
#[test]
fn pinned_1385_the_horizon_end_clamps_to_the_last_day_of_a_short_month() {
    assert_eq!(
        end(2026, 8, 31, DateHorizon::Next3Months).as_deref(),
        Some("2026-11-30")
    );
    assert_eq!(
        end(2026, 8, 31, DateHorizon::Next6Months).as_deref(),
        Some("2027-02-28")
    );
    assert_eq!(
        end(2023, 8, 31, DateHorizon::Next6Months).as_deref(),
        Some("2024-02-29")
    );
    assert_eq!(
        end(2024, 2, 29, DateHorizon::Next3Months).as_deref(),
        Some("2024-05-29")
    );
    assert_eq!(
        end(2026, 11, 30, DateHorizon::Next3Months).as_deref(),
        Some("2027-02-28")
    );
    assert_eq!(
        end(2026, 5, 31, DateHorizon::Next3Months).as_deref(),
        Some("2026-08-31")
    );
}

/// Pinned for #1385: thirty days is a count of days, so it crosses a month
/// end and a leap day exactly.
#[test]
fn pinned_1385_thirty_days_cross_month_ends_and_a_leap_day() {
    assert_eq!(
        end(2024, 2, 1, DateHorizon::Next30Days).as_deref(),
        Some("2024-03-02")
    );
    assert_eq!(
        end(2026, 2, 1, DateHorizon::Next30Days).as_deref(),
        Some("2026-03-03")
    );
    assert_eq!(
        end(2026, 1, 31, DateHorizon::Next30Days).as_deref(),
        Some("2026-03-02")
    );
}
