//! Behaviour of the time module that no `pinned_1385_*` test already holds:
//! the parsers' edges, the arithmetic's limits and the local-zone seams, which
//! take the zone as a parameter so a fixed zone can stand in for the machine's.

use jiff::tz::TimeZone as JiffZone;

use super::*;

/// Europe/Berlin as its POSIX rule: spring forward on the last Sunday of
/// March at 02:00, fall back on the last Sunday of October at 03:00.
fn berlin() -> TimeZone {
    JiffZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

fn fixed_offset(hours: i32) -> TimeZone {
    jiff::tz::Offset::from_seconds(hours * 3_600)
        .unwrap()
        .to_time_zone()
}

#[test]
fn rfc3339_stamp_keeps_numeric_offsets_and_chronos_fraction_widths() {
    let zone = fixed_offset(2);
    let cases = [
        (0, "2026-08-04T15:20:30+02:00"),
        (123_000_000, "2026-08-04T15:20:30.123+02:00"),
        (123_456_000, "2026-08-04T15:20:30.123456+02:00"),
        (123_456_789, "2026-08-04T15:20:30.123456789+02:00"),
    ];

    for (nanos, expected) in cases {
        let at = Timestamp::new(utc_unix(2026, 8, 4, 13, 20, 30), nanos).unwrap();
        assert_eq!(rfc3339_stamp(&zone, at), expected);
    }
    assert_eq!(
        rfc3339_stamp(&UTC, Timestamp::UNIX_EPOCH),
        "1970-01-01T00:00:00+00:00"
    );
}

#[test]
fn local_file_stamp_is_fixed_width_for_modern_and_pre_millennium_dates() {
    let zone = fixed_offset(2);
    let at = Timestamp::from_second(utc_unix(2026, 8, 4, 13, 20, 30)).unwrap();

    assert_eq!(local_file_stamp(&zone, at), "20260804-152030");
    let pre_1000 = Timestamp::new(-32_000_000_000, 0).unwrap();
    assert_eq!(local_file_stamp(&UTC, pre_1000), "09551217-150640");
}

#[test]
fn local_file_stamp_falls_back_when_the_year_cannot_fit_four_digits() {
    let zone = fixed_offset(-1);

    assert_eq!(local_file_stamp(&zone, Timestamp::MIN), "19700101-000000");
}

#[test]
fn minutes_between_truncates_toward_zero_and_keeps_its_sign() {
    let start = Timestamp::UNIX_EPOCH;

    assert_eq!(
        minutes_between(start, start + jiff::SignedDuration::from_secs(119)),
        1
    );
    assert_eq!(
        minutes_between(start, start - jiff::SignedDuration::from_secs(119)),
        -1
    );
    assert_eq!(
        minutes_between(start, start + jiff::SignedDuration::from_secs(59)),
        0
    );
}

#[test]
fn a_leap_second_in_an_rfc2822_date_reads_as_the_last_second_of_the_minute() {
    let leap = parse_rfc2822("Tue, 30 Jun 2026 23:59:60 +0000").map(Timestamp::as_second);
    let last = parse_rfc2822("Tue, 30 Jun 2026 23:59:59 +0000").map(Timestamp::as_second);

    assert_eq!(leap, last);
    assert!(leap.is_some());
}

#[test]
fn rfc3339_wants_seconds_and_a_colon_in_a_numeric_zone() {
    for text in [
        "2026-07-22T10:00Z",
        "2026-07-22T10:00:00+02",
        "2026-07-22T10:00:00+0200",
        "2026-07-22T10:00:00.Z",
        "2026-07-22T10:00:00Z[Europe/Berlin]",
        "2026-07-22T10:00:00+02:00[Europe/Berlin]",
        " 2026-07-22T10:00:00Z",
        "2026-07-22T10:00:00Z ",
        "2026-07-22T10:00:00Ö",
    ] {
        assert_eq!(parse_rfc3339(text), None, "{text:?}");
    }
}

#[test]
fn pinned_1385_rfc3339_rejects_offsets_outside_the_chrono_range() {
    assert_eq!(parse_rfc3339("2026-07-22T10:00:00+24:00"), None);
    assert!(parse_rfc3339("2026-07-22T10:00:00+23:59").is_some());
}

#[test]
fn rfc3339_cuts_a_fraction_longer_than_nanoseconds() {
    let long = parse_rfc3339("2026-08-04T04:00:00.123456789123Z").unwrap();

    assert_eq!(long.as_second(), 1_785_816_000);
    assert_eq!(long.subsec_nanosecond(), 123_456_789);
}

#[test]
fn a_date_key_is_four_two_and_two_digits_only() {
    assert_eq!(parse_date_key("2026-07-04"), Some(ymd(2026, 7, 4)));
    for text in [
        "2026-7-04",
        "2026-07-4",
        "26-07-04",
        "2026/07/04",
        "2026-07-04 ",
        "٢٠٢٦-٠٧-٠٤",
    ] {
        assert_eq!(parse_date_key(text), None, "{text:?}");
    }
}

#[test]
fn a_date_key_round_trips_through_the_key_text() {
    for date in [
        ymd(1, 1, 1),
        ymd(2026, 3, 5),
        ymd(2024, 2, 29),
        ymd(9999, 12, 31),
    ] {
        assert_eq!(parse_date_key(&date_key(date)), Some(date));
    }
    assert_eq!(date_key(ymd(2026, 3, 5)), "2026-03-05");
}

#[test]
fn dates_outside_the_calendar_do_not_exist() {
    assert_eq!(date(2026, 2, 30), None);
    assert_eq!(date(2026, 13, 1), None);
    assert_eq!(date(10_000, 1, 1), None);
    assert_eq!(date(i32::MAX, 1, 1), None);
    assert_eq!(date(2026, u32::MAX, 1), None);
}

#[test]
fn adding_days_saturates_at_the_ends_of_the_calendar() {
    assert_eq!(add_days(ymd(2026, 3, 1), -1), ymd(2026, 2, 28));
    assert_eq!(add_days(ymd(2024, 3, 1), -1), ymd(2024, 2, 29));
    assert_eq!(add_days(ymd(9999, 12, 31), 1), Date::MAX);
    assert_eq!(add_days(ymd(2026, 1, 1), i64::MAX), Date::MAX);
    assert_eq!(add_days(ymd(2026, 1, 1), i64::MIN), Date::MIN);
}

#[test]
fn adding_months_clamps_to_the_end_of_a_shorter_month_or_leaves_the_calendar() {
    assert_eq!(add_months(ymd(2026, 8, 31), 3), Some(ymd(2026, 11, 30)));
    assert_eq!(add_months(ymd(2026, 3, 31), -1), Some(ymd(2026, 2, 28)));
    assert_eq!(add_months(ymd(9999, 12, 1), 1), None);
    assert_eq!(add_months(ymd(2026, 1, 1), i32::MAX), None);
}

#[test]
fn shifting_an_instant_by_days_never_panics() {
    let now = Timestamp::from_second(1_793_527_200).unwrap();

    assert_eq!(shift_days(now, -1).as_second(), 1_793_527_200 - 86_400);
    assert_eq!(shift_days(now, i64::MAX), Timestamp::MAX);
    assert_eq!(shift_days(now, i64::MIN), Timestamp::MIN);
}

#[test]
fn days_between_counts_calendar_days_in_either_direction() {
    assert_eq!(days_between(ymd(2026, 2, 28), ymd(2026, 3, 1)), 1);
    assert_eq!(days_between(ymd(2024, 2, 28), ymd(2024, 3, 1)), 2);
    assert_eq!(days_between(ymd(2026, 3, 1), ymd(2026, 2, 1)), -28);
    assert_eq!(days_between(ymd(2026, 3, 1), ymd(2026, 3, 1)), 0);
}

#[test]
fn a_week_starts_on_monday() {
    assert_eq!(monday_of(ymd(2026, 7, 22)), ymd(2026, 7, 20)); // a Wednesday
    assert_eq!(monday_of(ymd(2026, 7, 20)), ymd(2026, 7, 20));
    assert_eq!(monday_of(ymd(2026, 7, 26)), ymd(2026, 7, 20)); // the Sunday
    assert_eq!(monday_of(Date::MIN), Date::MIN);
}

#[test]
fn today_follows_the_zone_it_is_asked_in() {
    let unix = 1_774_823_400; // 2026-03-29 22:30 UTC, 2026-03-30 00:30 in Berlin

    assert_eq!(today_in(&UTC, unix), ymd(2026, 3, 29));
    assert_eq!(today_in(&berlin(), unix), ymd(2026, 3, 30));
}

#[test]
fn today_for_a_second_outside_the_calendar_is_the_current_utc_date() {
    let before = today_in(&UTC, now_unix());
    let outside = today_in(&berlin(), i64::MAX);
    let after = today_in(&UTC, now_unix());

    assert!(before <= outside && outside <= after);
}

#[test]
fn a_local_time_the_clocks_skip_has_no_instant_and_a_repeated_one_takes_its_first_pass() {
    let zone = berlin();
    let at = |month, day, hour, minute| {
        let local = ymd(2026, month, day).at(hour, minute, 0, 0);
        local_unix_at(&zone, local)
    };

    assert_eq!(at(3, 29, 2, 30), None);
    assert_eq!(at(3, 29, 3, 0), Some(1_774_746_000));
    assert_eq!(at(10, 25, 2, 30), Some(1_792_888_200)); // 00:30 UTC, the CEST pass
    assert_eq!(at(10, 25, 3, 0), Some(1_792_893_600)); // 02:00 UTC, once
}

#[test]
fn local_midnight_is_none_where_the_clocks_skip_it() {
    let zone = JiffZone::posix("<-03>3<-02>,J305/0,J365/24").unwrap();

    assert!(local_midnight_unix(&zone, ymd(2026, 10, 31)).is_some());
    assert_eq!(local_midnight_unix(&zone, ymd(2026, 11, 1)), None);
    assert!(local_midnight_unix(&zone, ymd(2026, 11, 2)).is_some());
}

#[test]
fn the_system_zone_always_resolves_to_something_usable() {
    let zone = system_zone();

    assert!(local_datetime_at(&zone, 0).is_some());
}

#[test]
fn month_keys_and_stamps_cover_the_epoch() {
    assert_eq!(month_key(0), "1970-01");
    assert_eq!(
        run_log_stamp(Timestamp::UNIX_EPOCH),
        "1970-01-01T00:00:00.000Z"
    );
    assert_eq!(
        crash_stamp(Timestamp::UNIX_EPOCH),
        "1970-01-01T00:00:00+00:00"
    );
}
