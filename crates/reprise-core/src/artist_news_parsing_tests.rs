//! Tests for the MusicBrainz JSON parsing, URL builders, and
//! release-comparison/sorting helpers in `artist_news_parsing.rs`. Split out
//! of `artist_news_tests.rs` purely to keep both files under the project's
//! 800-line rule — a pure move, not a rewrite.

use chrono::NaiveDate;

use crate::artist_news::{
    artist_search_url, parse_artist_mbid, parse_release_group_page, parse_release_groups,
    parse_release_track_count, release_group_detail_url, release_groups_page_url,
    release_groups_url, ArtistMatch, NewsKind,
};

const ARTIST_ID: &str = "83d91898-7763-47d7-b03b-b92132375c47";
const SEARCH_EXACT: &str = r#"{"artists":[{"id":"83d91898-7763-47d7-b03b-b92132375c47","name":"Pink Floyd","score":100}]}"#;
const RELEASES: &str = r#"{"release-groups":[
  {"id":"1","title":"Future Album","first-release-date":"2027-01-10","primary-type":"Album","secondary-types":[]},
  {"id":"2","title":"Recent EP","first-release-date":"2026-06","primary-type":"EP","secondary-types":[]}
]}"#;

fn date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 7, 13).unwrap()
}

#[test]
fn urls_encode_artist_and_bound_release_group_browse() {
    let search = artist_search_url("AC/DC & Friends");
    assert!(search.contains("artist%3A%22AC%2FDC%20%26%20Friends%22"));
    assert!(!search.contains("AC/DC"));
    let hostile = artist_search_url("A\\\" OR id:*");
    assert!(!hostile.contains(" OR "));
    assert!(hostile.contains("%5C%5C%5C%22"));
    assert_eq!(
        release_groups_url(ARTIST_ID),
        format!("https://musicbrainz.org/ws/2/release-group?artist={ARTIST_ID}&type=album%7Cep%7Csingle&release-group-status=website-default&limit=100&inc=url-rels&fmt=json")
    );
}

#[test]
fn dg_3_release_group_pages_report_the_next_musicbrainz_offset() {
    assert_eq!(
        release_groups_page_url(ARTIST_ID, 0),
        release_groups_url(ARTIST_ID)
    );
    assert_eq!(
        release_groups_page_url(ARTIST_ID, 100),
        format!(
            "https://musicbrainz.org/ws/2/release-group?artist={ARTIST_ID}&type=album%7Cep%7Csingle&release-group-status=website-default&limit=100&inc=url-rels&fmt=json&offset=100"
        )
    );

    let page = parse_release_group_page(
        r#"{
          "release-group-count": 102,
          "release-group-offset": 100,
          "release-groups": [
            {"id":"last-1","title":"Older Album","first-release-date":"2020-03-01","primary-type":"Album"},
            {"id":"last-2","title":"Older EP","first-release-date":"2019-02-01","primary-type":"EP"}
          ]
        }"#,
        date(),
    )
    .unwrap();

    assert_eq!(page.items.len(), 2);
    assert_eq!(page.next_offset, None);
}

#[test]
fn dg_3_track_count_uses_the_smallest_complete_official_edition() {
    assert_eq!(
        release_group_detail_url("release/group"),
        "https://musicbrainz.org/ws/2/release-group/release%2Fgroup?inc=releases%2Bmedia&fmt=json"
    );
    let body = r#"{"releases":[
      {"status":"Official","media":[{"track-count":7},{"track-count":3}]},
      {"status":"Official","media":[{"track-count":6}]},
      {"status":"Promotion","media":[{"track-count":1}]},
      {"status":"Bootleg","media":[{"track-count":4}]}
    ]}"#;

    assert_eq!(parse_release_track_count(body), Some(6));
    assert_eq!(
        parse_release_track_count(
            r#"{"releases":[{"status":"Official","media":[{"track-count":1}]}]}"#
        ),
        None,
        "single-sized editions cannot prove Album or EP ownership"
    );
}

#[test]
fn artist_match_requires_one_exact_high_score_candidate() {
    assert_eq!(
        parse_artist_mbid(SEARCH_EXACT, "  pink   floyd "),
        ArtistMatch::Found(ARTIST_ID.to_string())
    );
    let weak = r#"{"artists":[{"id":"weak","name":"Pink Floyd","score":94}]}"#;
    assert_eq!(parse_artist_mbid(weak, "Pink Floyd"), ArtistMatch::NotFound);
    let inexact = r#"{"artists":[{"id":"other","name":"Pink Floyd Tribute","score":100}]}"#;
    assert_eq!(
        parse_artist_mbid(inexact, "Pink Floyd"),
        ArtistMatch::NotFound
    );
}

#[test]
fn artist_match_rejects_ambiguous_exact_candidates_and_bad_json() {
    let ambiguous = r#"{"artists":[
      {"id":"one","name":"Same Name","score":100},
      {"id":"two","name":"same name","score":99}
    ]}"#;
    assert_eq!(
        parse_artist_mbid(ambiguous, "Same Name"),
        ArtistMatch::Ambiguous
    );
    assert_eq!(
        parse_artist_mbid("not json", "Artist"),
        ArtistMatch::NotFound
    );
}

#[test]
fn release_parser_keeps_regular_albums_eps_and_owned_titles() {
    let items = parse_release_groups(RELEASES, date());
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title, "Future Album");
    assert_eq!(items[0].kind, NewsKind::Upcoming);
    assert_eq!(items[1].title, "Recent EP");
}

#[test]
fn release_parser_excludes_secondary_types_but_keeps_primary_singles() {
    let json = r#"{"release-groups":[
      {"id":"1","title":"Live Album","first-release-date":"2026-07-01","primary-type":"Album","secondary-types":["Live"]},
      {"id":"2","title":"Remix EP","first-release-date":"2026-07-01","primary-type":"EP","secondary-types":["Remix"]},
      {"id":"3","title":"Single","first-release-date":"2026-07-01","primary-type":"Single","secondary-types":[]},
      {"id":"4","title":"Regular","first-release-date":"2026-07-01","primary-type":"Album","secondary-types":[]}
    ]}"#;
    let items = parse_release_groups(json, date());
    assert_eq!(
        items
            .iter()
            .map(|item| item.title.as_str())
            .collect::<Vec<_>>(),
        ["Regular", "Single"]
    );
}

#[test]
fn date_filter_keeps_current_albums_and_catalogues_missing_dates() {
    let json = r#"{"release-groups":[
      {"id":"today","title":"Today","first-release-date":"2026-07-13","primary-type":"Album"},
      {"id":"future","title":"Future Edge","first-release-date":"2027-07-13","primary-type":"Album"},
      {"id":"recent","title":"Recent","first-release-date":"2026-04-15","primary-type":"Album"},
      {"id":"too-old","title":"Too Old","first-release-date":"2026-04-13","primary-type":"Album"},
      {"id":"unknown","title":"Unknown","primary-type":"Album"}
    ]}"#;
    let items = parse_release_groups(json, date());
    assert_eq!(items.len(), 5);
    assert!(items
        .iter()
        .any(|item| item.title == "Today" && item.kind == NewsKind::Upcoming));
    assert!(items.iter().any(|item| item.title == "Future Edge"));
    assert!(items.iter().any(|item| item.title == "Recent"));
    assert!(items
        .iter()
        .any(|item| item.title == "Too Old" && item.kind == NewsKind::Catalog));
    assert!(items
        .iter()
        .any(|item| item.title == "Unknown" && item.kind == NewsKind::Catalog));
}

#[test]
fn dg_3_undated_albums_and_eps_remain_catalog_but_singles_stay_out() {
    let json = r#"{"release-groups":[
      {"id":"album","title":"Undated Album","primary-type":"Album"},
      {"id":"ep","title":"Undated EP","first-release-date":"unknown","primary-type":"EP"},
      {"id":"single","title":"Undated Single","primary-type":"Single"}
    ]}"#;

    let items = parse_release_groups(json, date());

    assert_eq!(
        items
            .iter()
            .map(|item| (item.title.as_str(), item.kind))
            .collect::<Vec<_>>(),
        [
            ("Undated Album", NewsKind::Catalog),
            ("Undated EP", NewsKind::Catalog),
        ]
    );
}

#[test]
fn album_and_ep_window_starts_ninety_days_ago() {
    let json = r#"{"release-groups":[
      {"id":"album-edge","title":"Album Edge","first-release-date":"2026-04-14","primary-type":"Album"},
      {"id":"ep-edge","title":"EP Edge","first-release-date":"2026-04-14","primary-type":"EP"},
      {"id":"too-old","title":"Too Old","first-release-date":"2026-04-13","primary-type":"Album"},
      {"id":"future","title":"Distant Future","first-release-date":"2028-01-01","primary-type":"Album"}
    ]}"#;

    let items = parse_release_groups(json, date());
    let titles = items
        .iter()
        .filter(|item| item.kind != NewsKind::Catalog)
        .map(|item| item.title.as_str())
        .collect::<Vec<_>>();

    assert_eq!(titles, ["Distant Future", "Album Edge", "EP Edge"]);
    assert!(items
        .into_iter()
        .any(|item| item.title == "Too Old" && item.kind == NewsKind::Catalog));
}

#[test]
fn nr_24_catalog_keeps_historical_albums_eps_and_singles() {
    let json = r#"{"release-groups":[
      {"id":"album","title":"Older Album","first-release-date":"2020-03-01","primary-type":"Album"},
      {"id":"ep","title":"Older EP","first-release-date":"2024-10-18","primary-type":"EP"},
      {"id":"single","title":"Older Single","first-release-date":"2024-09-01","primary-type":"Single"}
    ]}"#;

    let items = parse_release_groups(json, date());

    assert_eq!(
        items
            .iter()
            .map(|item| (item.title.as_str(), item.kind))
            .collect::<Vec<_>>(),
        [
            ("Older EP", NewsKind::Catalog),
            ("Older Single", NewsKind::Catalog),
            ("Older Album", NewsKind::Catalog),
        ]
    );
}

#[test]
fn nr_24_only_an_exact_future_single_is_upcoming() {
    let json = r#"{"release-groups":[
      {"id":"future","title":"Future Single","first-release-date":"2026-07-14","primary-type":"Single"},
      {"id":"today","title":"Today Single","first-release-date":"2026-07-13","primary-type":"Single"},
      {"id":"past","title":"Past Single","first-release-date":"2026-07-12","primary-type":"Single"},
      {"id":"month","title":"Month Single","first-release-date":"2026-08","primary-type":"Single"},
      {"id":"year","title":"Year Single","first-release-date":"2027","primary-type":"Single"}
    ]}"#;

    let rows = parse_release_groups(json, date())
        .into_iter()
        .map(|item| (item.title, item.kind))
        .collect::<Vec<_>>();

    assert_eq!(
        rows,
        [
            ("Future Single".to_string(), NewsKind::Upcoming),
            ("Year Single".to_string(), NewsKind::Catalog),
            ("Month Single".to_string(), NewsKind::Catalog),
            ("Today Single".to_string(), NewsKind::Catalog),
            ("Past Single".to_string(), NewsKind::Catalog),
        ]
    );
}

#[test]
fn nr_24_released_singles_are_catalog_data_regardless_of_news_age() {
    let json = r#"{"release-groups":[
      {"id":"single-edge","title":"Single Edge","first-release-date":"2026-04-14","primary-type":"Single"},
      {"id":"too-old","title":"Too Old Single","first-release-date":"2026-04-13","primary-type":"Single"}
    ]}"#;

    let rows = parse_release_groups(json, date())
        .into_iter()
        .map(|item| (item.title, item.kind))
        .collect::<Vec<_>>();

    assert_eq!(
        rows,
        [
            ("Single Edge".to_string(), NewsKind::Catalog),
            ("Too Old Single".to_string(), NewsKind::Catalog),
        ]
    );
}

#[test]
fn secondary_types_are_excluded_before_query_time_news_cap() {
    let mut groups = vec![
        r#"{"id":"live","title":"Live","first-release-date":"2026-08-01","primary-type":"Album","secondary-types":["Live"]}"#
            .to_string(),
    ];
    for index in 0..21 {
        groups.push(format!(
            r#"{{"id":"item-{index:02}","title":"Item {index:02}","first-release-date":"2026-08-{day:02}","primary-type":"Album"}}"#,
            index = index,
            day = 2 + index
        ));
    }
    let json = format!(r#"{{"release-groups":[{}]}}"#, groups.join(","));

    let items = parse_release_groups(&json, date());

    assert_eq!(items.len(), 21);
    assert!(items.iter().all(|item| item.title != "Live"));
    assert!(items.iter().any(|item| item.title == "Item 00"));
    assert!(items.iter().any(|item| item.title == "Item 20"));
    assert!(items.iter().any(|item| item.title == "Item 19"));
}

#[test]
fn releases_sort_upcoming_ascending_then_new_descending() {
    let json = r#"{"release-groups":[
      {"id":"u3","title":"Upcoming 3","first-release-date":"2026-10-01","primary-type":"Album"},
      {"id":"n1","title":"New 1","first-release-date":"2026-06-01","primary-type":"Album"},
      {"id":"u1","title":"Upcoming 1","first-release-date":"2026-08-01","primary-type":"Album"},
      {"id":"n3","title":"New 3","first-release-date":"2026-04-01","primary-type":"Album"},
      {"id":"u2","title":"Upcoming 2","first-release-date":"2026-09-01","primary-type":"Album"},
      {"id":"n2","title":"New 2","first-release-date":"2026-05-01","primary-type":"Album"}
    ]}"#;
    let titles = parse_release_groups(json, date())
        .into_iter()
        .map(|item| item.title)
        .collect::<Vec<_>>();
    assert_eq!(
        titles,
        [
            "Upcoming 1",
            "Upcoming 2",
            "Upcoming 3",
            "New 1",
            "New 2",
            "New 3",
        ]
    );
}

#[test]
fn upcoming_album_survives_a_local_title_match() {
    // The lead single is tagged with the forthcoming album's name. An album
    // that has not been released yet cannot be owned, so the match must be
    // ignored entirely — this is the case the whole change exists for.
    let json = r#"{"release-groups":[
      {"id":"1","title":"Eclipse","first-release-date":"2026-09-01","primary-type":"Album","secondary-types":[]}
    ]}"#;
    let items = parse_release_groups(json, date());
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Eclipse");
    assert_eq!(items[0].kind, NewsKind::Upcoming);
}

#[test]
fn released_owned_album_is_retained_for_query_time_presence() {
    let json = r#"{"release-groups":[
      {"id":"1","title":"Owned Album","first-release-date":"2026-07-01","primary-type":"Album","secondary-types":[]},
      {"id":"2","title":"Single Only","first-release-date":"2026-07-01","primary-type":"Album","secondary-types":[]}
    ]}"#;
    let items = parse_release_groups(json, date());
    let titles = items
        .iter()
        .map(|item| item.title.as_str())
        .collect::<Vec<_>>();
    assert_eq!(titles, ["Owned Album", "Single Only"]);
}

#[test]
fn upcoming_album_is_retained_without_fetch_time_library_input() {
    let json = r#"{"release-groups":[
      {"id":"1","title":"Eclipse","first-release-date":"2026-09-01","primary-type":"Album","secondary-types":[]}
    ]}"#;
    let items = parse_release_groups(json, date());

    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Eclipse");
    assert_eq!(items[0].kind, NewsKind::Upcoming);
}

const SINGLES: &str = r#"{"release-groups":[
  {"id":"1","title":"Released Single","first-release-date":"2026-07-01","primary-type":"Single","secondary-types":[]},
  {"id":"2","title":"Announced Single","first-release-date":"2026-08-20","primary-type":"Single","secondary-types":[]},
  {"id":"3","title":"Old Single","first-release-date":"2025-01-01","primary-type":"Single","secondary-types":[]}
]}"#;

#[test]
fn nr_24_released_singles_become_catalog_rows() {
    let items = parse_release_groups(SINGLES, date());
    let kinds = items
        .iter()
        .map(|item| (item.title.as_str(), item.kind))
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            ("Announced Single", NewsKind::Upcoming),
            ("Released Single", NewsKind::Catalog),
            ("Old Single", NewsKind::Catalog),
        ]
    );
}

/// Pinned for #1385: MusicBrainz dates are `YYYY`, `YYYY-MM` or `YYYY-MM-DD`;
/// a missing month or day reads as the first, and anything else is unknown.
#[test]
fn pinned_1385_partial_dates_fill_a_missing_month_and_day_with_the_first() {
    for (text, expected) in [
        ("2026", Some("2026-01-01")),
        ("2026-07", Some("2026-07-01")),
        ("2026-07-04", Some("2026-07-04")),
        ("2026-12-31", Some("2026-12-31")),
        ("2024-02-29", Some("2024-02-29")),
        ("1999", Some("1999-01-01")),
        ("0001-01-01", Some("0001-01-01")),
        ("2025-02-29", None),
        ("2026-02-30", None),
        ("2026-13", None),
        ("2026-00", None),
        ("2026-07-00", None),
        ("2026-07-32", None),
        ("2026-7-4", None),
        ("2026-07-4", None),
        ("2026-7", None),
        ("2026/07/04", None),
        ("20260704", None),
        ("26", None),
        ("abcd", None),
        ("", None),
        (" 2026", None),
        ("2026-07-04T", None),
    ] {
        assert_eq!(
            crate::artist_news_parsing::parse_partial_date(text).map(|date| date.to_string()),
            expected.map(str::to_owned),
            "{text:?}"
        );
    }
}
