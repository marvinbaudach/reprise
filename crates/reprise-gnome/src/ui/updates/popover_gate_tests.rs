//! `NET-1a` for the Updates popover: New Releases fetches need the module
//! **and** the global online-sources gate.

use crate::ui::updates::news_fetch_allowed;
use reprise_core::modules::{self, NEW_RELEASES_MODULE};

#[test]
fn net_1a_new_releases_fetch_needs_the_gate_and_the_module() {
    let db = crate::test_db::open_fresh().unwrap();
    reprise_core::online_sources::set_enabled(&db, false).unwrap();
    modules::set_enabled(&db, &NEW_RELEASES_MODULE, true).unwrap();
    assert!(
        !news_fetch_allowed(&db),
        "the module alone must not start a fetch while the gate is shut"
    );

    reprise_core::online_sources::set_enabled(&db, true).unwrap();
    assert!(news_fetch_allowed(&db));

    modules::set_enabled(&db, &NEW_RELEASES_MODULE, false).unwrap();
    assert!(
        !news_fetch_allowed(&db),
        "an open gate must not override a module that is off"
    );
}

mod feed_end {
    use super::super::super::tests::test_popover;
    use super::super::super::{fetch_from_database, NewsFetch};
    use super::super::FeedEnd;
    use reprise_core::artist_news::{NewsError, RefreshReport};
    use reprise_core::updates::Feed;
    use std::rc::Rc;

    fn ran(failed: usize, artists_skipped: usize) -> Result<NewsFetch, NewsError> {
        Ok(NewsFetch::Ran(RefreshReport {
            failed,
            artists_skipped,
            ..RefreshReport::default()
        }))
    }

    #[test]
    fn net_1a_a_refresh_that_reached_every_artist_completes_the_first_fetch() {
        assert_eq!(
            FeedEnd::for_news(&ran(0, 0)),
            FeedEnd {
                failed: false,
                completed: true
            }
        );
    }

    #[test]
    fn net_1a_a_refresh_the_switch_stopped_midway_is_not_a_completed_fetch() {
        assert_eq!(
            FeedEnd::for_news(&ran(0, 2)),
            FeedEnd {
                failed: false,
                completed: false
            },
            "stopped by the switch: no failure, and no completed first fetch"
        );
    }

    #[test]
    fn net_1a_a_refresh_skipped_by_the_switch_is_not_a_completed_fetch() {
        assert_eq!(
            FeedEnd::for_news(&Ok(NewsFetch::GateClosed)),
            FeedEnd {
                failed: false,
                completed: false
            }
        );
    }

    #[test]
    fn a_refresh_with_failures_or_an_error_is_failed_and_not_completed() {
        let failed = FeedEnd {
            failed: true,
            completed: false,
        };
        assert_eq!(FeedEnd::for_news(&ran(1, 0)), failed);
        assert_eq!(FeedEnd::for_news(&ran(3, 4)), failed);
        assert_eq!(
            FeedEnd::for_news(&Err(NewsError::Database("gone".into()))),
            failed
        );
    }

    #[test]
    fn net_1a_only_a_run_that_reached_every_artist_counts_as_completed() {
        let completed = |result: Result<NewsFetch, NewsError>| result.is_ok_and(|f| f.completed());
        assert!(completed(ran(0, 0)));
        assert!(!completed(ran(0, 1)), "cut short by the gate");
        assert!(!completed(ran(1, 0)), "an artist failed");
        assert!(!completed(Ok(NewsFetch::GateClosed)));
    }

    #[test]
    fn net_1a_the_worker_reports_a_shut_switch_instead_of_an_empty_report() {
        let db = crate::test_db::open().unwrap();
        reprise_core::online_sources::set_enabled(&db, false).unwrap();
        let path = db.path().unwrap().to_path_buf();

        let outcome = fetch_from_database(&path, true, &mut |_| {}).unwrap();

        assert!(matches!(outcome, NewsFetch::GateClosed));
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn net_1a_finish_feed_persists_the_first_fetch_only_when_it_completed() {
        let _main_context = crate::ui::test_main_context::lock_main_context();
        if gtk4::init().is_err() {
            return;
        }
        let conn = Rc::new(crate::test_db::open().unwrap());
        let state = test_popover(conn.clone(), std::path::PathBuf::from("unused.db"));
        let completed =
            || reprise_core::library::settings::get_new_releases_fetch_completed(&conn).unwrap();
        assert!(!completed(), "the fixture starts without a completed fetch");

        state.finish_feed(Feed::NewReleases, FeedEnd::for_news(&ran(0, 2)));
        state.finish_feed(
            Feed::NewReleases,
            FeedEnd::for_news(&Ok(NewsFetch::GateClosed)),
        );
        assert!(
            !completed(),
            "a fetch the switch stopped must not be recorded as the first full fetch"
        );

        state.finish_feed(Feed::NewReleases, FeedEnd::for_news(&ran(0, 0)));
        assert!(completed());
    }
}
