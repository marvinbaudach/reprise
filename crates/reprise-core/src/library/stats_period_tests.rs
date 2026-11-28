use crate::format::DatePattern;
use chrono::{FixedOffset, LocalResult, NaiveDate, NaiveDateTime, Offset, TimeZone, Utc};

use super::{local_parts, week_start, Granularity, StatsPeriod};

const NOW_2026_07_19: i64 = 1_784_424_000;

#[test]
fn stats_12_axis_matches_period() {
    let year_to_date = StatsPeriod::YearToDate(2026).resolve(
        NOW_2026_07_19,
        &Utc,
        Some(timestamp(2026, 1, 2, 12, 0)),
    );
    assert_eq!(year_to_date.granularity, Granularity::Week);
    assert_eq!(year_to_date.buckets.len(), 29);
    assert_eq!(year_to_date.buckets[0].label, "Week of 12-29");
    assert_eq!(
        year_to_date.buckets[0].start_unix,
        timestamp(2026, 1, 1, 0, 0)
    );
    assert!(year_to_date.buckets.last().unwrap().open);
    assert!(year_to_date.buckets[..28].iter().all(|bucket| !bucket.open));

    let previous_year =
        StatsPeriod::Year(2025).resolve(NOW_2026_07_19, &Utc, Some(timestamp(2025, 1, 1, 0, 0)));
    assert_eq!(previous_year.granularity, Granularity::Week);
    assert_eq!(previous_year.buckets.len(), 53);
    assert!(previous_year.buckets.iter().all(|bucket| !bucket.open));

    let last_30_days = StatsPeriod::Last30Days.resolve(NOW_2026_07_19, &Utc, Some(NOW_2026_07_19));
    assert_eq!(last_30_days.granularity, Granularity::Day);
    assert_eq!(last_30_days.buckets.len(), 30);
    assert!(last_30_days.buckets.last().unwrap().open);
    assert_eq!(last_30_days.buckets.last().unwrap().label, "07-19");
}

#[test]
fn stats_12_year_axis_uses_week_buckets() {
    let year_to_date = StatsPeriod::YearToDate(2026).resolve(
        NOW_2026_07_19,
        &Utc,
        Some(timestamp(2026, 1, 1, 0, 0)),
    );
    assert_eq!(year_to_date.granularity, Granularity::Week);
    assert_eq!(year_to_date.buckets.len(), 29);
    assert!(year_to_date.buckets.last().unwrap().open);

    let full_year =
        StatsPeriod::Year(2025).resolve(NOW_2026_07_19, &Utc, Some(timestamp(2025, 1, 1, 0, 0)));
    assert_eq!(full_year.granularity, Granularity::Week);
    assert!((52..=53).contains(&full_year.buckets.len()));
    assert_eq!(full_year.buckets[0].label, "Week of 12-30");
    assert!(full_year.buckets.iter().all(|bucket| !bucket.open));
}

#[test]
fn spans_longer_than_two_years_use_month_buckets() {
    assert_eq!(super::granularity_for(730, 365), Granularity::Week);
    assert_eq!(super::granularity_for(731, 365), Granularity::Month);
}

#[test]
fn week_start_folds_days_onto_monday() {
    let monday = NaiveDate::from_ymd_opt(2026, 7, 13).unwrap();

    assert_eq!(
        week_start(&Utc, timestamp(2026, 7, 13, 12, 0)),
        Some(monday)
    );
    assert_eq!(
        week_start(&Utc, timestamp(2026, 7, 19, 23, 59)),
        Some(monday)
    );
    assert_eq!(
        week_start(&Utc, timestamp(2026, 7, 20, 0, 0)),
        NaiveDate::from_ymd_opt(2026, 7, 20)
    );
}

/// `resolve` is public and the module promises never to panic, so a year
/// outside chrono's calendar must resolve to an empty range, not unwind.
#[test]
fn resolve_never_panics_on_an_out_of_calendar_year() {
    for period in [
        StatsPeriod::Year(i32::MAX),
        StatsPeriod::Year(i32::MIN),
        StatsPeriod::YearToDate(i32::MAX),
        StatsPeriod::YearToDate(i32::MIN),
    ] {
        let range = period.resolve(NOW_2026_07_19, &Utc, Some(NOW_2026_07_19));
        assert!(range.buckets.is_empty(), "period: {period:?}");
    }
}

/// STATS-1: the compared span is seasonally congruent, not merely the equally
/// long stretch immediately before. "2026 so far" is measured against Jan–Jul
/// 2025 — comparing it against Jun–Dec 2025 would pit summer against winter,
/// and listening time is seasonal.
#[test]
fn stats_11_year_to_date_compares_the_same_span_of_the_previous_year() {
    let (start, end) = StatsPeriod::YearToDate(2026)
        .previous_range(NOW_2026_07_19, &Utc)
        .expect("a year to date has a comparison span");

    assert_eq!(start, timestamp(2025, 1, 1, 0, 0));
    assert_eq!(end, timestamp(2025, 7, 19, 1, 20) + 1);

    let selected = StatsPeriod::YearToDate(2026).resolve(NOW_2026_07_19, &Utc, None);
    assert!(
        end <= selected.start_unix,
        "the compared span must lie strictly before the selected one"
    );
    assert_ne!(
        start,
        selected.start_unix - (selected.end_unix - selected.start_unix),
        "the compared span must not be the stretch immediately before (Jun-Dec 2025)"
    );
}

/// A selected full calendar year is compared against the whole year before it.
#[test]
fn stats_11_full_year_compares_against_the_whole_previous_year() {
    let (start, end) = StatsPeriod::Year(2025)
        .previous_range(NOW_2026_07_19, &Utc)
        .expect("a full year has a comparison span");

    assert_eq!(start, timestamp(2024, 1, 1, 0, 0));
    assert_eq!(end, timestamp(2025, 1, 1, 0, 0));
}

/// A rolling window has no seasonal counterpart a year back that a reader
/// would recognise, so it keeps the stretch immediately before it.
#[test]
fn stats_11_last_30_days_compares_against_the_30_days_before() {
    let (start, end) = StatsPeriod::Last30Days
        .previous_range(NOW_2026_07_19, &Utc)
        .expect("a rolling window has a comparison span");

    assert_eq!(start, timestamp(2026, 5, 21, 0, 0));
    assert_eq!(end, timestamp(2026, 6, 20, 0, 0));

    let selected = StatsPeriod::Last30Days.resolve(NOW_2026_07_19, &Utc, None);
    assert_eq!(end, selected.start_unix);
}

/// All time has nothing before it to compare against, so the hero pill stays
/// hidden.
#[test]
fn stats_11_all_time_has_no_compared_span() {
    assert_eq!(
        StatsPeriod::AllTime.previous_range(NOW_2026_07_19, &Utc),
        None
    );
}

/// February 29th has no counterpart in a common year. The compared span clamps
/// to the last day the previous February actually has rather than panicking or
/// silently sliding into March.
#[test]
fn stats_11_leap_day_clamps_the_compared_span_to_february() {
    let leap_day = timestamp(2028, 2, 29, 10, 0);
    let (start, end) = StatsPeriod::YearToDate(2028)
        .previous_range(leap_day, &Utc)
        .expect("a leap day still has a comparison span");

    assert_eq!(start, timestamp(2027, 1, 1, 0, 0));
    assert_eq!(end, timestamp(2027, 2, 28, 10, 0) + 1);
}

/// `previous_range` is public alongside `resolve` and inherits its promise
/// never to panic on an untrusted year.
#[test]
fn previous_range_never_panics_on_an_out_of_calendar_year() {
    for period in [
        StatsPeriod::Year(i32::MAX),
        StatsPeriod::Year(i32::MIN),
        StatsPeriod::YearToDate(i32::MAX),
        StatsPeriod::YearToDate(i32::MIN),
    ] {
        assert_eq!(
            period.previous_range(NOW_2026_07_19, &Utc),
            None,
            "period: {period:?}"
        );
    }
}

/// A year to date whose year is already over behaves like that full calendar
/// year, so it is compared against the whole year before it.
#[test]
fn year_to_date_of_a_finished_year_compares_against_that_whole_year() {
    let (start, end) = StatsPeriod::YearToDate(2024)
        .previous_range(NOW_2026_07_19, &Utc)
        .expect("a finished year to date has a comparison span");

    assert_eq!(start, timestamp(2023, 1, 1, 0, 0));
    assert_eq!(end, timestamp(2024, 1, 1, 0, 0));
}

#[test]
fn available_periods_include_only_calendar_years_with_detailed_history() {
    let conn = crate::db::Db::open_in_memory().unwrap();
    conn.conn()
        .execute(
            "INSERT INTO tracks \
         (id, path, title, artist, album, duration_ms, play_count, added_at) \
         VALUES (1, '/music/imported.flac', 'Imported', 'Artist', 'Album', 300000, 194, 0)",
            [],
        )
        .unwrap();
    conn.conn()
        .execute(
            "INSERT INTO listen_events (track_id, played_at, ms_played) VALUES (1, ?1, 200000)",
            [timestamp(2024, 6, 1, 12, 0)],
        )
        .unwrap();

    assert_eq!(
        StatsPeriod::available(&conn, 2026, &Utc).unwrap(),
        [
            StatsPeriod::YearToDate(2026),
            StatsPeriod::Year(2024),
            StatsPeriod::AllTime,
            StatsPeriod::Last30Days,
        ]
    );
}

/// STYLE-11: an axis label names a bucket, so it may show fewer fields
/// than the pattern holds — the period selector above the chart already
/// says which span is on screen. It may not show a different pattern.
#[test]
fn style_11_axis_labels_follow_the_pattern_at_bucket_precision() {
    let pattern = DatePattern::from_platform("%d.%m.%Y");
    assert_eq!(super::day_label(2026, 8, 15, &pattern), "15.08");
    assert_eq!(super::week_label(2026, 8, 15, &pattern), "Week of 15.08");
    assert_eq!(super::month_label(2026, 8, &pattern), "08.2026");
}

fn timestamp(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .unwrap()
        .timestamp()
}

// --- Pinned for #1385: local time across daylight-saving transitions ---
//
// `chrono-tz` is not a dependency, so these zones are test-only tables of
// (first UTC second, offset east of UTC in seconds). The functions under test
// are generic over `TimeZone`, which is the seam the jiff migration replaces.

/// Europe/Berlin around the three years the tests use: spring forward on
/// 2025-03-30, 2026-03-29 and 2027-03-28, fall back on 2025-10-26,
/// 2026-10-25 and 2027-10-31, each at 01:00 UTC.
const BERLIN: TableZone = TableZone(&[
    (i64::MIN, 3_600),
    (1_743_296_400, 7_200),
    (1_761_440_400, 3_600),
    (1_774_746_000, 7_200),
    (1_792_890_000, 3_600),
    (1_806_195_600, 7_200),
    (1_824_944_400, 3_600),
]);

/// A zone whose clocks skip the whole first hour of 2026-11-01 (local
/// midnight does not exist that day), like Sao Paulo did before 2019.
const MIDNIGHT_GAP: TableZone = TableZone(&[(i64::MIN, -10_800), (1_793_502_000, -7_200)]);

#[derive(Clone, Copy, Debug)]
struct TableZone(&'static [(i64, i32)]);

#[derive(Clone, Copy, Debug)]
struct TableOffset {
    seconds: i32,
    table: &'static [(i64, i32)],
}

impl Offset for TableOffset {
    fn fix(&self) -> FixedOffset {
        FixedOffset::east_opt(self.seconds).unwrap()
    }
}

impl TableZone {
    fn offset_at(&self, unix: i64) -> i32 {
        self.0
            .iter()
            .rev()
            .find(|(start, _)| *start <= unix)
            .map_or(self.0[0].1, |(_, seconds)| *seconds)
    }

    fn offset(&self, seconds: i32) -> TableOffset {
        TableOffset {
            seconds,
            table: self.0,
        }
    }
}

impl TimeZone for TableZone {
    type Offset = TableOffset;

    fn from_offset(offset: &TableOffset) -> Self {
        Self(offset.table)
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<TableOffset> {
        self.offset_from_local_datetime(&local.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<TableOffset> {
        let as_utc = local.and_utc().timestamp();
        let mut valid = Vec::new();
        for (_, seconds) in self.0 {
            if !valid.contains(seconds) && self.offset_at(as_utc - i64::from(*seconds)) == *seconds
            {
                valid.push(*seconds);
            }
        }
        // The earlier instant is the one with the larger offset.
        valid.sort_by(|left, right| right.cmp(left));
        match valid.as_slice() {
            [] => LocalResult::None,
            [only] => LocalResult::Single(self.offset(*only)),
            [first, second, ..] => {
                LocalResult::Ambiguous(self.offset(*first), self.offset(*second))
            }
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> TableOffset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(0, 0, 0).unwrap())
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> TableOffset {
        self.offset(self.offset_at(utc.and_utc().timestamp()))
    }
}

fn week_of<Tz: TimeZone>(tz: &Tz, unix: i64) -> Option<String> {
    week_start(tz, unix).map(|date| date.to_string())
}

fn parts_of(tz: &TableZone, unix: i64) -> Option<(String, u32)> {
    local_parts(tz, unix).map(|(date, hour)| (date.to_string(), hour))
}

/// Pinned for #1385: the local calendar day and hour a stored second falls on
/// either side of the spring-forward gap (Berlin, 2026-03-29, 02:00 to 03:00
/// does not exist).
#[test]
fn pinned_1385_local_parts_jump_over_the_spring_forward_gap() {
    assert_eq!(
        parts_of(&BERLIN, 1_774_745_999),
        Some(("2026-03-29".into(), 1))
    );
    assert_eq!(
        parts_of(&BERLIN, 1_774_746_000),
        Some(("2026-03-29".into(), 3))
    );
}

/// Pinned for #1385: both passes through the repeated fall-back hour (Berlin,
/// 2026-10-25, 02:00 to 03:00 happens twice) read as the same wall hour.
#[test]
fn pinned_1385_local_parts_repeat_the_fall_back_hour() {
    assert_eq!(
        parts_of(&BERLIN, 1_792_888_200),
        Some(("2026-10-25".into(), 2))
    );
    assert_eq!(
        parts_of(&BERLIN, 1_792_891_800),
        Some(("2026-10-25".into(), 2))
    );
}

/// Pinned for #1385: the Monday that starts the local week, around the
/// spring-forward Sunday, differs from the UTC one for the first local hours
/// of Monday.
#[test]
fn pinned_1385_week_start_follows_local_days_across_spring_forward() {
    // 2026-03-29 00:30 CET, a Sunday.
    assert_eq!(
        week_of(&BERLIN, 1_774_740_600).as_deref(),
        Some("2026-03-23")
    );
    // 2026-03-29 23:30 CEST, still Sunday.
    assert_eq!(
        week_of(&BERLIN, 1_774_819_800).as_deref(),
        Some("2026-03-23")
    );
    // 2026-03-30 00:30 CEST, Monday locally but still Sunday 22:30 in UTC.
    assert_eq!(
        week_of(&BERLIN, 1_774_823_400).as_deref(),
        Some("2026-03-30")
    );
    assert_eq!(week_of(&Utc, 1_774_823_400).as_deref(), Some("2026-03-23"));
}

/// Pinned for #1385: the same across the fall-back Sunday.
#[test]
fn pinned_1385_week_start_follows_local_days_across_fall_back() {
    // 2026-10-25 00:30 CEST and 23:30 CET, both Sunday.
    assert_eq!(
        week_of(&BERLIN, 1_792_881_000).as_deref(),
        Some("2026-10-19")
    );
    assert_eq!(
        week_of(&BERLIN, 1_792_967_400).as_deref(),
        Some("2026-10-19")
    );
    // 2026-10-26 00:30 CET, Monday.
    assert_eq!(
        week_of(&BERLIN, 1_792_971_000).as_deref(),
        Some("2026-10-26")
    );
}

/// Pinned for #1385: a calendar year starts at local midnight of January 1st,
/// and the week bucket that holds the spring-forward is one hour short.
#[test]
fn pinned_1385_a_local_year_starts_at_local_midnight_with_dst_length_weeks() {
    let range = StatsPeriod::Year(2026).resolve(1_775_383_200, &BERLIN, None);

    assert_eq!(range.start_unix, 1_767_222_000); // 2026-01-01 00:00 CET
    assert_eq!(range.end_unix, 1_798_758_000); // 2027-01-01 00:00 CET
    assert_eq!(range.granularity, Granularity::Week);
    let week = range
        .buckets
        .iter()
        .find(|bucket| bucket.label == "Week of 03-23")
        .unwrap();
    assert_eq!(week.start_unix, 1_774_220_400); // 2026-03-23 00:00 CET
    assert_eq!(week.end_unix, 1_774_821_600); // 2026-03-30 00:00 CEST
    assert_eq!(week.end_unix - week.start_unix, 7 * 86_400 - 3_600);
}

/// Pinned for #1385: a rolling window holds thirty local days, and the day that
/// has the spring-forward is 23 hours long.
#[test]
fn pinned_1385_a_rolling_window_has_a_23_hour_day_at_spring_forward() {
    // 2026-04-05 12:00 CEST.
    let range = StatsPeriod::Last30Days.resolve(1_775_383_200, &BERLIN, None);

    assert_eq!(range.start_unix, 1_772_838_000); // 2026-03-07 00:00 CET
    assert_eq!(range.granularity, Granularity::Day);
    assert_eq!(range.buckets.len(), 30);
    let lengths = |label: &str| {
        range
            .buckets
            .iter()
            .find(|bucket| bucket.label == label)
            .map(|bucket| bucket.end_unix - bucket.start_unix)
    };
    assert_eq!(lengths("03-28"), Some(86_400));
    assert_eq!(lengths("03-29"), Some(82_800));
    assert_eq!(lengths("03-30"), Some(86_400));
}

/// Pinned for #1385: the day that has the fall-back is 25 hours long.
#[test]
fn pinned_1385_a_rolling_window_has_a_25_hour_day_at_fall_back() {
    // 2026-11-02 12:00 CET.
    let range = StatsPeriod::Last30Days.resolve(1_793_617_200, &BERLIN, None);

    assert_eq!(range.start_unix, 1_791_064_800); // 2026-10-04 00:00 CEST
    assert_eq!(range.buckets.len(), 30);
    let length = range
        .buckets
        .iter()
        .find(|bucket| bucket.label == "10-25")
        .map(|bucket| bucket.end_unix - bucket.start_unix);
    assert_eq!(length, Some(90_000));
}

/// Pinned for #1385: when last year's same wall-clock moment falls in the
/// spring-forward gap, the compared span ends at that day's local midnight
/// (plus the one second the range is exclusive by).
#[test]
fn pinned_1385_previous_range_falls_back_to_midnight_in_the_spring_forward_gap() {
    // 2027-03-29 02:30 CEST; 2026-03-29 02:30 does not exist in Berlin.
    let range = StatsPeriod::YearToDate(2027).previous_range(1_806_280_200, &BERLIN);

    assert_eq!(range, Some((1_767_222_000, 1_774_738_800 + 1)));
}

/// Pinned for #1385: when last year's moment happens twice, the compared span
/// ends at the first of them.
#[test]
fn pinned_1385_previous_range_takes_the_first_pass_of_the_fall_back_hour() {
    // 2027-10-25 02:30 CEST; 2026-10-25 02:30 is the CEST one, 00:30 UTC.
    let range = StatsPeriod::YearToDate(2027).previous_range(1_824_424_200, &BERLIN);

    assert_eq!(range, Some((1_767_222_000, 1_792_888_200 + 1)));
}

/// Pinned for #1385: a rolling window whose first day has no local midnight
/// resolves to the empty range instead of a shifted one.
#[test]
fn pinned_1385_a_window_starting_on_a_day_without_midnight_is_empty() {
    // 2026-11-30 12:00 local; thirty days back is 2026-11-01, which has no 00:00.
    let range = StatsPeriod::Last30Days.resolve(1_796_047_200, &MIDNIGHT_GAP, None);

    assert_eq!((range.start_unix, range.end_unix), (0, 0));
    assert!(range.buckets.is_empty());
    assert_eq!(
        StatsPeriod::Last30Days.previous_range(1_796_047_200, &MIDNIGHT_GAP),
        None
    );
}

/// Pinned for #1385: day buckets stop at the first day whose local midnight
/// does not exist; the window's last days are then missing from its buckets.
#[test]
fn pinned_1385_day_buckets_stop_before_a_day_without_midnight() {
    // 2026-11-10 12:00 local; the window opens 2026-10-12 00:00 (-03:00).
    let range = StatsPeriod::Last30Days.resolve(1_794_319_200, &MIDNIGHT_GAP, None);

    assert_eq!(range.start_unix, 1_791_774_000);
    assert_eq!(range.buckets.len(), 19);
    assert_eq!(range.buckets[0].label, "10-12");
    let last = range.buckets.last().unwrap();
    assert_eq!(last.label, "10-30");
    assert_eq!(last.end_unix, 1_793_415_600); // 2026-10-31 00:00 (-03:00)
    assert!(range.end_unix > last.end_unix);
    assert!(!last.open);
}
