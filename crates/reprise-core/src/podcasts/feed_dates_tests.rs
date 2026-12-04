//! The publication dates a feed may carry, pinned as the chrono-based parser
//! reads them today so the move to jiff for #1385 can prove it changed none.

use super::parse_published_at;

const TEN_UTC: i64 = 1_784_714_400; // 2026-07-22T10:00:00Z

/// Pinned for #1385: every RFC 2822 spelling of the same instant reads as the
/// same unix second, whatever zone the feed writes it in.
#[test]
fn pinned_1385_rfc2822_zones_all_resolve_to_the_same_instant() {
    for (text, expected) in [
        ("Wed, 22 Jul 2026 10:00:00 +0000", TEN_UTC),
        ("Wed, 22 Jul 2026 10:00:00 -0000", TEN_UTC),
        ("Wed, 22 Jul 2026 10:00:00 GMT", TEN_UTC),
        ("Wed, 22 Jul 2026 10:00:00 UT", TEN_UTC),
        ("Wed, 22 Jul 2026 10:00:00 -0500", TEN_UTC + 5 * 3_600),
        ("Wed, 22 Jul 2026 15:00:00 +0500", TEN_UTC),
        ("Wed, 22 Jul 2026 15:30:00 +0530", TEN_UTC),
        ("Wed, 22 Jul 2026 10:00:00 EST", TEN_UTC + 5 * 3_600),
        ("Wed, 22 Jul 2026 10:00:00 EDT", TEN_UTC + 4 * 3_600),
        ("Wed, 22 Jul 2026 10:00:00 CST", TEN_UTC + 6 * 3_600),
        ("Wed, 22 Jul 2026 10:00:00 MST", TEN_UTC + 7 * 3_600),
        ("Wed, 22 Jul 2026 10:00:00 PST", TEN_UTC + 8 * 3_600),
        ("Wed, 22 Jul 2026 10:00:00 PDT", TEN_UTC + 7 * 3_600),
    ] {
        assert_eq!(parse_published_at(text), Some(expected), "{text:?}");
    }
}

/// Pinned for #1385: the sloppy RFC 2822 forms real feeds publish.
#[test]
fn pinned_1385_rfc2822_accepts_the_sloppy_forms_feeds_publish() {
    for (text, expected) in [
        ("22 Jul 2026 10:00:00 +0000", Some(TEN_UTC)),
        ("Wed, 1 Jul 2026 10:00:00 +0000", Some(1_782_900_000)),
        ("Wed, 22 Jul 2026 10:00 +0000", Some(TEN_UTC)),
        ("Wed, 22 Jul 26 10:00:00 +0000", Some(TEN_UTC)),
        ("Wed, 22 Jul 2026 10:00:00 +0000 (UTC)", Some(TEN_UTC)),
        (" Wed, 22 Jul 2026 10:00:00 +0000", Some(TEN_UTC)),
        ("Wed, 22 Jul 2026 10:00:00 +0000 ", None),
        ("  Wed, 22 Jul 2026 10:00:00 +0000  ", None),
        ("wed, 22 jul 2026 10:00:00 +0000", Some(TEN_UTC)),
        ("Wed, 22 Jul 2026 10:00:00 +00:00", None),
        ("Wed, 22 July 2026 10:00:00 +0000", None),
        ("Wed, 22 Jul 2026 10:00:00 Z", Some(TEN_UTC)),
        ("Wed, 22 Jul 2026 10:00:00", None),
        ("Wed, 22 Jul 2026", None),
    ] {
        assert_eq!(parse_published_at(text), expected, "{text:?}");
    }
}

/// Pinned for #1385: a weekday that does not match the date makes the whole
/// date unknown, it is not ignored.
#[test]
fn pinned_1385_rfc2822_with_a_wrong_weekday_is_unknown() {
    assert_eq!(parse_published_at("Mon, 22 Jul 2026 10:00:00 +0000"), None);
}

#[test]
fn pinned_1385_rfc2822_refuses_non_chrono_zones_and_invalid_numeric_offsets() {
    for text in [
        "Wed, 22 Jul 2026 10:00:00 CEST",
        "Wed, 22 Jul 2026 10:00:00 CET",
        "Wed, 22 Jul 2026 10:00:00 UTC",
        "Wed, 22 Jul 2026 10:00:00 +2400",
    ] {
        assert_eq!(parse_published_at(text), None, "{text:?}");
    }
}

/// Pinned for #1385: a feed that carries RFC 3339 (Atom, YouTube) falls back
/// to that parser, and what that parser refuses stays unknown.
#[test]
fn pinned_1385_rfc3339_is_the_fallback_when_rfc2822_does_not_read() {
    for (text, expected) in [
        ("2026-07-22T10:00:00Z", Some(TEN_UTC)),
        ("2026-07-22T10:00:00+00:00", Some(TEN_UTC)),
        ("2026-07-22T12:00:00+02:00", Some(TEN_UTC)),
        ("2026-07-22T05:00:00-05:00", Some(TEN_UTC)),
        ("2026-07-22T10:00:00.999Z", Some(TEN_UTC)),
        ("2026-07-22t10:00:00z", Some(TEN_UTC)),
        ("2026-07-22 10:00:00Z", Some(TEN_UTC)),
        ("2026-06-30T23:59:60Z", Some(1_782_863_999)),
        ("2026-07-22T10:00:00", None),
        ("2026-07-22", None),
        ("2026-07-22T25:00:00Z", None),
        ("2026-02-30T10:00:00Z", None),
        ("2026-07-22T10:00:00+0200", None),
    ] {
        assert_eq!(parse_published_at(text), expected, "{text:?}");
    }
}

/// Pinned for #1385: text that is no date at all stays unknown, and a
/// timestamp before the epoch is a negative second, not an error.
#[test]
fn pinned_1385_junk_is_unknown_and_the_epoch_is_second_zero() {
    for text in ["", " ", "sometime soon", "0", "1784714400", "Wed"] {
        assert_eq!(parse_published_at(text), None, "{text:?}");
    }
    assert_eq!(parse_published_at("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
    assert_eq!(
        parse_published_at("Wed, 31 Dec 1969 23:59:59 GMT"),
        Some(-1)
    );
}
