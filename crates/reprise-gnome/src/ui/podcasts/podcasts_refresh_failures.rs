//! The provider failures the two source pages announce (`POD-19`, `SRC-5`).
//!
//! Kept per subscription until a refresh reaches that source again. They live on
//! the shared runtime rather than on a page: the window builds the YouTube page
//! on first visit, the scheduled pass may be long over by then, and the next
//! refresh skips a source that has just failed, so that page would never hear
//! of it.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use reprise_core::podcasts::pipeline::{RefreshFailure, RefreshSummary, SubscriptionOutcome};
use reprise_core::podcasts::PodcastKind;
use reprise_core::source_error::SourceErrorKind;

#[derive(Clone)]
struct Entry {
    kind: PodcastKind,
    /// Recorded while there was no connection, so reconnecting forgets it.
    offline: bool,
    failure: RefreshFailure,
}

/// Told which kinds of source a recorded refresh said something about.
type Listener = Rc<dyn Fn(&[PodcastKind])>;

#[derive(Default)]
pub(super) struct RefreshFailures {
    entries: RefCell<Vec<Entry>>,
    listeners: RefCell<Vec<Listener>>,
}

impl RefreshFailures {
    pub(super) fn listen(&self, listener: impl Fn(&[PodcastKind]) + 'static) {
        self.listeners.borrow_mut().push(Rc::new(listener));
    }

    /// Merges one finished refresh: adds its failures, and removes only what it
    /// reached again or what is no longer subscribed (`active`, when known). A
    /// source it skipped keeps its failure.
    ///
    /// `announces` is false for a kind whose source is switched off: the
    /// pipeline reports each of its subscriptions as failed, and whatever it
    /// had failed with before is dropped.
    pub(super) fn record(
        &self,
        summary: &RefreshSummary,
        offline: bool,
        active: Option<&BTreeSet<i64>>,
        announces: impl Fn(PodcastKind) -> bool,
    ) {
        let touched = self.merge(summary, offline, active, announces);
        self.notify(&touched);
    }

    /// Lets the page of this kind present what is recorded for it again.
    pub(super) fn announce(&self, kind: PodcastKind) {
        self.notify(&[kind]);
    }

    fn notify(&self, touched: &[PodcastKind]) {
        let listeners = self.listeners.borrow().clone();
        for listener in listeners {
            listener(touched);
        }
    }

    fn merge(
        &self,
        summary: &RefreshSummary,
        offline: bool,
        active: Option<&BTreeSet<i64>>,
        announces: impl Fn(PodcastKind) -> bool,
    ) -> Vec<PodcastKind> {
        let mut touched = Vec::new();
        let mut entries = self.entries.borrow_mut();
        for source in &summary.subscriptions {
            if !announces(source.kind) {
                continue;
            }
            touched.push(source.kind);
            let known = entries
                .iter()
                .position(|entry| entry.failure.subscription_id == source.subscription_id);
            if source.outcome != SubscriptionOutcome::Failed {
                if let Some(index) = known {
                    entries.remove(index);
                }
                continue;
            }
            let Some(failure) = summary
                .failures
                .iter()
                .find(|failure| failure.subscription_id == source.subscription_id)
            else {
                continue;
            };
            let mut failure = failure.clone();
            // The connection is read once, when the whole pass arrives. Only a
            // source that could not be reached failed for lack of it.
            let offline = offline && failure.kind == SourceErrorKind::Unreachable;
            // The cause the user can act on is the missing connection, also on
            // a page that is built later and does not know about it yet.
            if offline {
                failure.kind = SourceErrorKind::Offline;
            }
            let entry = Entry {
                kind: source.kind,
                offline,
                failure,
            };
            match known {
                // A cause learned while online is not replaced by "offline".
                Some(index) if offline && !entries[index].offline => {}
                Some(index) => entries[index] = entry,
                None => entries.push(entry),
            }
        }
        entries.retain(|entry| {
            let subscribed =
                active.is_none_or(|active| active.contains(&entry.failure.subscription_id));
            let keep = subscribed && announces(entry.kind);
            if !keep {
                touched.push(entry.kind);
            }
            keep
        });
        touched
    }

    pub(super) fn of_kind(&self, kind: PodcastKind) -> Vec<RefreshFailure> {
        self.entries
            .borrow()
            .iter()
            .filter(|entry| entry.kind == kind)
            .map(|entry| entry.failure.clone())
            .collect()
    }

    /// The user closed the notice of this kind.
    pub(super) fn forget_kind(&self, kind: PodcastKind) {
        self.entries.borrow_mut().retain(|entry| entry.kind != kind);
    }

    pub(super) fn forget_offline(&self) {
        self.entries.borrow_mut().retain(|entry| !entry.offline);
    }

    /// Returns whether there was a failure to forget.
    pub(super) fn forget_subscription(&self, subscription_id: i64) -> bool {
        let mut entries = self.entries.borrow_mut();
        let before = entries.len();
        entries.retain(|entry| entry.failure.subscription_id != subscription_id);
        entries.len() != before
    }
}

#[cfg(test)]
mod tests {
    use reprise_core::podcasts::pipeline::SubscriptionRefresh;
    use reprise_core::source_error::SourceErrorKind;

    use super::*;

    fn summary(sources: &[(i64, PodcastKind, SubscriptionOutcome)]) -> RefreshSummary {
        RefreshSummary {
            subscriptions: sources
                .iter()
                .map(|&(subscription_id, kind, outcome)| SubscriptionRefresh {
                    subscription_id,
                    kind,
                    elapsed_ms: 0,
                    outcome,
                })
                .collect(),
            failures: sources
                .iter()
                .filter(|(_, _, outcome)| *outcome == SubscriptionOutcome::Failed)
                .map(|&(subscription_id, ..)| RefreshFailure {
                    subscription_id,
                    title: format!("Source {subscription_id}"),
                    kind: SourceErrorKind::Unreachable,
                    classified_cause: "cause",
                })
                .collect(),
            ..RefreshSummary::default()
        }
    }

    fn ids(failures: &RefreshFailures, kind: PodcastKind) -> Vec<i64> {
        failures
            .of_kind(kind)
            .iter()
            .map(|failure| failure.subscription_id)
            .collect()
    }

    fn record(failures: &RefreshFailures, summary: &RefreshSummary, offline: bool) {
        failures.record(summary, offline, None, |_| true);
    }

    const FAILED: SubscriptionOutcome = SubscriptionOutcome::Failed;

    #[test]
    fn pod_19_only_a_source_reached_again_loses_its_failure() {
        let failures = RefreshFailures::default();
        record(
            &failures,
            &summary(&[
                (1, PodcastKind::Rss, FAILED),
                (2, PodcastKind::Rss, FAILED),
                (3, PodcastKind::Rss, FAILED),
                (4, PodcastKind::Youtube, FAILED),
            ]),
            false,
        );

        record(&failures, &summary(&[]), false);
        assert_eq!(ids(&failures, PodcastKind::Rss), [1, 2, 3]);

        record(
            &failures,
            &summary(&[
                (1, PodcastKind::Rss, SubscriptionOutcome::Refreshed),
                (2, PodcastKind::Rss, SubscriptionOutcome::NotModified),
            ]),
            false,
        );
        assert_eq!(ids(&failures, PodcastKind::Rss), [3]);
        assert_eq!(ids(&failures, PodcastKind::Youtube), [4]);
    }

    #[test]
    fn pod_19_a_removed_subscription_leaves_no_failure() {
        let failures = RefreshFailures::default();
        let both = summary(&[(1, PodcastKind::Rss, FAILED), (2, PodcastKind::Rss, FAILED)]);
        record(&failures, &both, false);

        failures.record(&summary(&[]), false, Some(&BTreeSet::from([2])), |_| true);

        assert_eq!(ids(&failures, PodcastKind::Rss), [2]);
        assert!(failures.forget_subscription(2));
        assert!(!failures.forget_subscription(2));
    }

    /// The user can unsubscribe while the refresh that will report the source
    /// as failed is still running.
    #[test]
    fn pod_19_a_late_failure_of_a_removed_subscription_is_not_recorded() {
        let failures = RefreshFailures::default();
        let both = summary(&[(1, PodcastKind::Rss, FAILED), (2, PodcastKind::Rss, FAILED)]);

        failures.record(&both, false, Some(&BTreeSet::from([2])), |_| true);

        assert_eq!(ids(&failures, PodcastKind::Rss), [2]);
    }

    #[test]
    fn src_5_a_switched_off_kind_records_nothing() {
        let failures = RefreshFailures::default();

        failures.record(
            &summary(&[
                (1, PodcastKind::Rss, FAILED),
                (2, PodcastKind::Youtube, FAILED),
            ]),
            false,
            None,
            |kind| kind == PodcastKind::Rss,
        );

        assert_eq!(ids(&failures, PodcastKind::Rss), [1]);
        assert!(ids(&failures, PodcastKind::Youtube).is_empty());
    }

    #[test]
    fn src_5_switching_a_source_off_drops_what_it_had_failed_with() {
        let failures = RefreshFailures::default();
        record(
            &failures,
            &summary(&[
                (1, PodcastKind::Rss, FAILED),
                (2, PodcastKind::Youtube, FAILED),
            ]),
            false,
        );

        failures.record(&summary(&[]), false, None, |kind| kind == PodcastKind::Rss);

        assert_eq!(ids(&failures, PodcastKind::Rss), [1]);
        assert!(ids(&failures, PodcastKind::Youtube).is_empty());
    }

    /// The connection is read once, when the whole pass arrives. A source that
    /// answered before it dropped did not fail for lack of it.
    #[test]
    fn pod_19_an_answer_from_the_source_is_not_blamed_on_the_connection() {
        let failures = RefreshFailures::default();
        let mut gone = summary(&[(1, PodcastKind::Rss, FAILED)]);
        gone.failures[0].kind = SourceErrorKind::SourceGone;

        record(&failures, &gone, true);
        failures.forget_offline();

        let kept = failures.of_kind(PodcastKind::Rss);
        assert_eq!(
            kept.iter().map(|failure| &failure.kind).collect::<Vec<_>>(),
            [&SourceErrorKind::SourceGone]
        );
    }

    #[test]
    fn net_3_reconnecting_forgets_only_what_failed_for_lack_of_a_connection() {
        let failures = RefreshFailures::default();
        record(&failures, &summary(&[(1, PodcastKind::Rss, FAILED)]), false);
        record(
            &failures,
            &summary(&[(1, PodcastKind::Rss, FAILED), (2, PodcastKind::Rss, FAILED)]),
            true,
        );

        failures.forget_offline();

        assert_eq!(ids(&failures, PodcastKind::Rss), [1]);
    }
}
