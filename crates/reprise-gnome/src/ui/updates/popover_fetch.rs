//! Fetch orchestration for the Updates popover.

use std::rc::Rc;

use reprise_core::updates::{Feed, FeedRefresh};

use super::{fetch_from_database, news_fetch_allowed, FeedProgress, NewReleasesPopover, NewsFetch};
use crate::ui::concerts::{ConcertsProgress, ConcertsRequest};
use crate::ui::one_shot_task;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FetchTrigger {
    Background,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FetchPlan {
    pub include_concerts: bool,
    pub force: bool,
}

impl FetchPlan {
    pub(super) fn for_trigger(trigger: FetchTrigger) -> Self {
        match trigger {
            FetchTrigger::Background => Self {
                include_concerts: false,
                force: false,
            },
            FetchTrigger::Manual => Self {
                include_concerts: true,
                force: true,
            },
        }
    }
}

/// How one feed's fetch ended. `failed` is what the run and the footer report;
/// `completed` is whether the feed really went to the end. They differ for a
/// fetch the online-sources switch stopped (`NET-1a`): that is no failure, but
/// it must not count as the first full fetch either.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FeedEnd {
    pub failed: bool,
    pub completed: bool,
}

impl FeedEnd {
    pub(super) const FAILED: Self = Self {
        failed: true,
        completed: false,
    };
    const GATE_STOPPED: Self = Self {
        failed: false,
        completed: false,
    };

    fn ran(failed: bool) -> Self {
        Self {
            failed,
            completed: !failed,
        }
    }

    pub(super) fn for_news(
        result: &Result<NewsFetch, reprise_core::artist_news::NewsError>,
    ) -> Self {
        match result {
            // `artists_skipped` is set when the run stopped early: by the
            // switch, or by consecutive failures (which also count in `failed`).
            Ok(NewsFetch::Ran(report)) => Self {
                failed: report.failed > 0,
                completed: report.failed == 0 && report.artists_skipped == 0,
            },
            Ok(NewsFetch::GateClosed) => Self::GATE_STOPPED,
            Err(_) => Self::FAILED,
        }
    }
}

impl NewReleasesPopover {
    pub(super) fn start_fetch(self: &Rc<Self>, trigger: FetchTrigger) {
        if self.fetching.get() {
            return;
        }
        let plan = FetchPlan::for_trigger(trigger);
        self.progress.replace(FeedProgress::default());
        let news_enabled = news_fetch_allowed(&self.conn);
        let concerts_enabled = plan.include_concerts
            && reprise_core::online_sources::network_allowed_or_off(
                &self.conn,
                &reprise_core::modules::CONCERTS_MODULE,
            )
            && reprise_core::concerts::config::credentials(&self.conn)
                .is_ok_and(|credentials| !credentials.is_empty());
        let mut feeds = Vec::new();
        if news_enabled {
            feeds.push(Feed::NewReleases);
        }
        if concerts_enabled {
            feeds.push(Feed::Concerts);
        }
        let run = FeedRefresh::start(&feeds);
        if run.is_complete() {
            self.run.replace(run);
            self.render(false, false);
            self.show_content();
            return;
        }
        // A popover that already holds cached rows — from either feed —
        // keeps them on screen for the whole fetch; the footer's own
        // progress carries the in-flight signal instead (FB-14). Only an
        // empty popover has nothing better to show than the loading row.
        if !self.has_cached_content() {
            self.show_loading();
        }
        self.fetching.set(true);
        self.run.replace(run);
        self.render(false, false);

        if news_enabled {
            self.start_news_fetch(plan.force);
        }
        if concerts_enabled {
            self.start_concerts_fetch();
        }
    }

    fn start_news_fetch(self: &Rc<Self>, force: bool) {
        let database_path = self.database_path.clone();
        let result = one_shot_task::spawn_with_progress("reprise-new-releases", move |publish| {
            fetch_from_database(&database_path, force, publish)
        });
        let Ok((progress, receiver)) = result else {
            self.finish_feed(Feed::NewReleases, FeedEnd::FAILED);
            return;
        };
        let weak = Rc::downgrade(self);
        gtk4::glib::spawn_future_local(async move {
            while let Ok(progress) = progress.recv().await {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                if !state.fetching.get() {
                    return;
                }
                state.progress.borrow_mut().news = (progress.checked, progress.total);
                state.render(false, false);
            }
        });
        let weak = Rc::downgrade(self);
        gtk4::glib::spawn_future_local(async move {
            let end = match receiver.recv().await {
                Ok(result) => {
                    if let Err(error) = &result {
                        tracing::warn!(%error, "could not refresh New Releases");
                    }
                    FeedEnd::for_news(&result)
                }
                Err(error) => {
                    tracing::warn!(%error, "New Releases worker closed without a result");
                    FeedEnd::FAILED
                }
            };
            if let Some(state) = weak.upgrade() {
                state.finish_feed(Feed::NewReleases, end);
            }
        });
    }

    fn start_concerts_fetch(self: &Rc<Self>) {
        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        let (sender, receiver) = async_channel::bounded(1);
        let (progress_sender, progress_receiver) = async_channel::unbounded();
        if !self.concerts_runtime.request_with_progress(
            ConcertsRequest {
                generation,
                force: true,
                response: sender,
            },
            progress_sender,
        ) {
            self.finish_feed(Feed::Concerts, FeedEnd::FAILED);
            return;
        }
        let weak = Rc::downgrade(self);
        gtk4::glib::spawn_future_local(async move {
            while let Ok(ConcertsProgress { checked, total }) = progress_receiver.recv().await {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                if !state.fetching.get() || state.generation.get() != generation {
                    return;
                }
                state.progress.borrow_mut().concerts = (checked, total);
                state.render(false, false);
            }
        });
        let weak = Rc::downgrade(self);
        gtk4::glib::spawn_future_local(async move {
            let failed = match receiver.recv().await {
                Ok(response) if response.generation == generation => match response.result {
                    Ok(summary) => summary.failed > 0,
                    Err(error) => {
                        tracing::warn!(%error, "could not refresh Concerts from Updates");
                        true
                    }
                },
                Ok(_) => true,
                Err(error) => {
                    tracing::warn!(%error, "Concerts worker closed without an Updates result");
                    true
                }
            };
            if let Some(state) = weak.upgrade() {
                state.finish_feed(Feed::Concerts, FeedEnd::ran(failed));
            }
        });
    }

    fn finish_feed(self: &Rc<Self>, feed: Feed, end: FeedEnd) {
        if matches!(feed, Feed::NewReleases) && end.completed {
            let result = {
                let conn = &self.conn;
                reprise_core::library::settings::set_new_releases_fetch_completed(conn, true)
            };
            if let Err(error) = result {
                tracing::warn!(%error, "could not save New Releases fetch state");
            }
        }
        let (complete, news_failed) = {
            let mut run = self.run.borrow_mut();
            run.finish(feed, end.failed);
            (run.is_complete(), run.has_failed(Feed::NewReleases))
        };
        if end.completed {
            match feed {
                Feed::NewReleases => self.news_loaded_this_visit.set(true),
                Feed::Concerts => self.concerts_loaded_this_visit.set(true),
            }
        }
        if !complete {
            return;
        }
        self.fetching.set(false);
        self.progress.replace(FeedProgress::default());
        self.render(false, news_failed);
        self.show_content();
    }
}

#[cfg(test)]
#[path = "popover_gate_tests.rs"]
mod gate_tests;
