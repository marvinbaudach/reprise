//! Worker-backed refresh, YouTube window, and queued-download requests.

use super::super::podcasts_footer::{REFRESH_LABEL_PAGE, REFRESH_SPINNER_PAGE};
use super::super::podcasts_refresh_decision::{
    refresh_button_state, scope_status, tab_open_refresh_allowed, RefreshButtonState,
    RefreshWindow, TAB_OPEN_STALE_SECONDS,
};
use super::*;

struct RefreshFeedbackGuard(std::rc::Weak<PodcastsView>);

impl Drop for RefreshFeedbackGuard {
    fn drop(&mut self) {
        if let Some(view) = self.0.upgrade() {
            view.end_model_wait();
            view.end_refresh_feedback();
        }
    }
}

impl PodcastsView {
    pub(super) fn request_subscription_sync(self: &Rc<Self>, subscription_id: i64) -> bool {
        self.cancel_subscription_sync_without_render(subscription_id);
        let abort = podcasts::pipeline::SyncAbort::new();
        self.syncing
            .borrow_mut()
            .insert(subscription_id, SyncRowState::new(abort.clone()));
        self.render();

        let operation = PodcastsOperation::SyncSubscription {
            subscription_id,
            abort: abort.clone(),
        };
        let generation = request_generation(self.generation.get(), &operation);
        let (response, receiver) = podcasts_response_channel();
        if !self.runtime.request(PodcastsRequest {
            generation,
            operation,
            response,
        }) {
            self.syncing.borrow_mut().remove(&subscription_id);
            self.render();
            return false;
        }

        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(response) = receiver.recv().await {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                match response.result {
                    Ok(PodcastsWorkerResult::SyncProgress {
                        subscription_id: response_id,
                        progress,
                    }) if response_id == subscription_id => {
                        if matches!(progress, podcasts::pipeline::SyncProgress::Done(_)) {
                            view.finish_subscription_sync(subscription_id, &abort);
                            break;
                        }
                        let state = {
                            let mut syncing = view.syncing.borrow_mut();
                            syncing.get_mut(&subscription_id).and_then(|state| {
                                state.abort.is_same_request(&abort).then(|| {
                                    state.apply(&progress);
                                    state.clone()
                                })
                            })
                        };
                        let Some(state) = state else {
                            break;
                        };
                        view.update_subscription_sync(subscription_id, &state);
                        if matches!(progress, podcasts::pipeline::SyncProgress::Failed(_)) {
                            break;
                        }
                    }
                    Ok(PodcastsWorkerResult::SyncProgress { .. }) => {}
                    Ok(
                        PodcastsWorkerResult::Refreshed(_)
                        | PodcastsWorkerResult::LoadedMore { .. }
                        | PodcastsWorkerResult::DownloadState { .. }
                        | PodcastsWorkerResult::Filled(_),
                    ) => {}
                    Err(error) => {
                        let state = {
                            let mut syncing = view.syncing.borrow_mut();
                            syncing.get_mut(&subscription_id).and_then(|state| {
                                state.abort.is_same_request(&abort).then(|| {
                                    state.step = SyncStep::Failed;
                                    tracing::debug!(%error, "podcast subscription sync request failed");
                                    state.clone()
                                })
                            })
                        };
                        if let Some(state) = state {
                            view.update_subscription_sync(subscription_id, &state);
                        }
                        break;
                    }
                }
            }
        });
        true
    }

    fn update_subscription_sync(&self, subscription_id: i64, state: &SyncRowState) {
        let widgets = self.sync_widgets.borrow().get(&subscription_id).cloned();
        if let Some(widgets) = widgets {
            super::super::podcasts_sync_row::update(&widgets, state);
        } else {
            tracing::debug!(
                subscription_id,
                "podcast sync row is outside the rendered filter"
            );
        }
    }

    fn finish_subscription_sync(
        self: &Rc<Self>,
        subscription_id: i64,
        owner: &podcasts::pipeline::SyncAbort,
    ) {
        let still_owned = self
            .syncing
            .borrow()
            .get(&subscription_id)
            .is_some_and(|state| state.abort.is_same_request(owner));
        if !still_owned {
            return;
        }
        let widgets = self.sync_widgets.borrow().get(&subscription_id).cloned();
        let weak = Rc::downgrade(self);
        let owner = owner.clone();
        let finish = move || {
            let Some(view) = weak.upgrade() else {
                return;
            };
            if !remove_subscription_sync_if_owned(
                &mut view.syncing.borrow_mut(),
                subscription_id,
                &owner,
            ) {
                return;
            }
            view.refresh();
            // POD-19: the source has just been reached.
            if view.runtime.failures.forget_subscription(subscription_id) {
                view.show_recorded_failures();
            }
            (view.callbacks.on_sidebar_refresh)();
            view.request_fill_downloads();
        };
        if let Some(widgets) = widgets {
            super::super::podcasts_sync_row::complete(&widgets, finish);
        } else {
            finish();
        }
    }

    pub(super) fn cancel_subscription_sync(&self, subscription_id: i64) -> bool {
        let cancelled = self.cancel_subscription_sync_without_render(subscription_id);
        if cancelled {
            self.render();
        }
        cancelled
    }

    fn cancel_subscription_sync_without_render(&self, subscription_id: i64) -> bool {
        let abort = self
            .syncing
            .borrow()
            .get(&subscription_id)
            .map(|state| state.abort.clone());
        let Some(abort) = abort else {
            return false;
        };
        abort.cancel();
        self.syncing.borrow_mut().remove(&subscription_id);
        true
    }

    pub(in crate::ui) fn request_refresh(self: &Rc<Self>, force: bool) -> bool {
        let policy = if force {
            podcasts::refresh::RefreshPolicy::Force
        } else {
            podcasts::refresh::RefreshPolicy::Due
        };
        self.request_refresh_with(podcasts::refresh::RefreshRequest { policy, kind: None })
    }

    fn request_refresh_with(self: &Rc<Self>, request: podcasts::refresh::RefreshRequest) -> bool {
        let operation = PodcastsOperation::Refresh {
            policy: request.policy,
            kind: request.kind,
        };
        let generation = request_generation(self.generation.get(), &operation);
        self.generation.set(generation);
        let (response, receiver) = podcasts_response_channel();
        let queued = self.runtime.request(PodcastsRequest {
            generation,
            operation,
            response,
        });
        if !queued {
            return false;
        }
        // Total round trip from this request entering the worker's channel to
        // its terminal response reaching this view on the GTK main thread —
        // covers both a slow pipeline (`podcasts::pipeline::refresh`'s own
        // per-subscription log names that) and a main loop too busy to
        // deliver an already-finished response promptly. A refresh that
        // shows a spinner for minutes with nothing else logged is otherwise
        // unreconstructable after the fact.
        let requested_at = std::time::Instant::now();
        // A view without rows has nothing better to show than the loading
        // row. One that already holds a model keeps it on screen for the whole
        // fetch — the tab-open refresh follows `refresh()` immediately, and a
        // YouTube round trip runs yt-dlp per channel, which takes minutes. The
        // footer and the Refresh button carry the in-flight signal instead.
        let has_rows = !self.rows.borrow().is_empty();
        if !has_rows {
            self.begin_model_wait();
        }
        self.begin_refresh_feedback();
        self.footer_spinner.start();
        self.footer_status
            .set_text(&strings::text(strings::PODCAST_REFRESHING));
        let weak = Rc::downgrade(self);
        let feedback_guard = RefreshFeedbackGuard(weak.clone());
        glib::spawn_future_local(async move {
            let _feedback_guard = feedback_guard;
            while let Ok(response) = receiver.recv().await {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                if view.generation.get() != response.generation {
                    // POD-19: a superseded refresh still fetched its sources.
                    // What it learned about their failures counts; nothing
                    // else of it does.
                    match response.result {
                        Ok(PodcastsWorkerResult::Refreshed(summary)) => {
                            view.record_refresh(&summary);
                            break;
                        }
                        Ok(_) => continue,
                        Err(_) => break,
                    }
                }
                match response.result {
                    Ok(PodcastsWorkerResult::DownloadState { episode_id, state }) => {
                        let known = {
                            let rows = view.rows.borrow();
                            rows.iter().any(|row| row.id == episode_id)
                        };
                        if !known {
                            view.refresh();
                            view.footer_status
                                .set_text(&strings::text(strings::PODCAST_REFRESHING));
                        }
                        view.set_download_state(episode_id, &state);
                    }
                    Ok(PodcastsWorkerResult::Refreshed(summary)) => {
                        tracing::info!(
                            elapsed_ms = requested_at.elapsed().as_millis() as u64,
                            "podcast refresh delivered to the view"
                        );
                        view.footer_spinner.stop();
                        let still_failing: Vec<i64> = summary
                            .failures
                            .iter()
                            .map(|failure| failure.subscription_id)
                            .collect();
                        clear_failed_syncs_that_recovered(
                            &mut view.syncing.borrow_mut(),
                            &still_failing,
                        );
                        view.refresh();
                        view.record_refresh(&summary);
                        (view.callbacks.on_sidebar_refresh)();
                        view.request_fill_downloads();
                        break;
                    }
                    Ok(PodcastsWorkerResult::LoadedMore {
                        subscription_id,
                        end,
                    }) => {
                        view.footer_spinner.stop();
                        view.youtube_detail.set_loaded_limit(subscription_id, end);
                        view.refresh();
                        break;
                    }
                    Ok(
                        PodcastsWorkerResult::Filled(_) | PodcastsWorkerResult::SyncProgress { .. },
                    ) => {}
                    Err(error) => {
                        view.footer_spinner.stop();
                        view.refresh();
                        tracing::warn!(
                            %error,
                            elapsed_ms = requested_at.elapsed().as_millis() as u64,
                            "podcast refresh failed"
                        );
                        view.show_unclassified_refresh_failure(error);
                        break;
                    }
                }
            }
        });
        true
    }

    /// Feeds a finished refresh into the store both source pages read.
    fn record_refresh(&self, summary: &podcasts::pipeline::RefreshSummary) {
        let active = match podcasts::store::active_subscriptions(&self.conn) {
            Ok(subscriptions) => Some(subscriptions.iter().map(|source| source.id).collect()),
            Err(error) => {
                tracing::warn!(%error, "could not inspect podcast subscriptions after a refresh");
                None
            }
        };
        self.runtime.failures.record(
            summary,
            self.connectivity.get() == Connectivity::Offline,
            active.as_ref(),
            |kind| self.source_announces(kind),
        );
    }

    /// A switched-off source has no failure to announce.
    fn source_announces(&self, kind: PodcastKind) -> bool {
        podcasts::config::source_network_allowed(&self.conn, kind).unwrap_or(true)
    }

    /// Announces the failures of this page's own kind, also those another
    /// page's refresh found, before or after this page was built (SRC-5).
    pub(super) fn follow_refresh_failures(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.runtime.failures.listen(move |touched| {
            if let Some(view) = weak.upgrade() {
                if touched.contains(&view.kind) {
                    view.show_recorded_failures();
                }
            }
        });
        if !self.runtime.failures.of_kind(self.kind).is_empty() {
            self.show_recorded_failures();
        }
    }

    /// Without any failure left this removes the notice.
    pub(super) fn show_recorded_failures(self: &Rc<Self>) {
        if !self.source_announces(self.kind) {
            self.runtime.failures.forget_kind(self.kind);
        }
        let failures = self.runtime.failures.of_kind(self.kind);
        self.show_refresh_failures(&failures);
    }

    fn request_fill_downloads(self: &Rc<Self>) -> bool {
        if !self.runtime.begin_fill_request() {
            tracing::debug!("podcast download fill-up request deferred while one is running");
            return false;
        }
        let operation = PodcastsOperation::FillDownloads;
        let generation = request_generation(self.generation.get(), &operation);
        let (response, receiver) = podcasts_response_channel();
        if !self.runtime.request(PodcastsRequest {
            generation,
            operation,
            response,
        }) {
            self.runtime.cancel_fill_request();
            return false;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(response) = receiver.recv().await {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                match response.result {
                    Ok(PodcastsWorkerResult::DownloadState { episode_id, state }) => {
                        view.set_download_state(episode_id, &state);
                    }
                    Ok(PodcastsWorkerResult::Filled(summary)) => {
                        view.refresh();
                        (view.callbacks.on_sidebar_refresh)();
                        tracing::debug!(
                            downloaded = summary.downloaded,
                            failed = summary.failed,
                            "podcast download fill-up finished"
                        );
                        break;
                    }
                    Ok(
                        PodcastsWorkerResult::Refreshed(_)
                        | PodcastsWorkerResult::LoadedMore { .. }
                        | PodcastsWorkerResult::SyncProgress { .. },
                    ) => {}
                    Err(error) => {
                        tracing::warn!(%error, "podcast download fill-up failed");
                        break;
                    }
                }
            }
            let Some(view) = weak.upgrade() else {
                return;
            };
            let replay = view.runtime.finish_fill_request();
            if replay {
                view.request_fill_downloads();
            }
        });
        true
    }

    pub(in crate::ui) fn request_tab_open_refresh(self: &Rc<Self>) -> bool {
        let network_allowed = match podcasts::config::source_network_allowed(&self.conn, self.kind)
        {
            Ok(network_allowed) => network_allowed,
            Err(error) => {
                tracing::warn!(%error, "could not inspect podcast network permission for a tab-open refresh");
                return false;
            }
        };
        let metered = gio::NetworkMonitor::default().is_network_metered();
        let subscriptions = match podcasts::store::active_subscriptions(&self.conn) {
            Ok(subscriptions) => subscriptions,
            Err(error) => {
                tracing::warn!(%error, "could not inspect podcast subscriptions for a tab-open refresh");
                return false;
            }
        };
        let status = scope_status(
            &subscriptions,
            Some(self.kind),
            RefreshWindow::Seconds(TAB_OPEN_STALE_SECONDS),
            reprise_core::time::now_unix(),
        );
        if !tab_open_refresh_allowed(
            network_allowed,
            self.connectivity.get(),
            metered,
            self.refresh_in_flight.get() > 0,
            status,
        ) {
            return false;
        }
        self.request_refresh_with(podcasts::refresh::RefreshRequest {
            policy: podcasts::refresh::RefreshPolicy::StaleFor {
                seconds: TAB_OPEN_STALE_SECONDS,
            },
            kind: Some(self.kind),
        })
    }

    pub(super) fn begin_refresh_feedback(&self) {
        self.refresh_in_flight
            .set(self.refresh_in_flight.get().saturating_add(1));
        self.apply_refresh_button_state();
    }

    pub(super) fn end_refresh_feedback(&self) {
        self.refresh_in_flight
            .set(self.refresh_in_flight.get().saturating_sub(1));
        self.apply_refresh_button_state();
    }

    fn apply_refresh_button_state(&self) {
        match refresh_button_state(self.refresh_in_flight.get()) {
            RefreshButtonState::Busy => {
                self.refresh_spinner.start();
                self.refresh_stack
                    .set_visible_child_name(REFRESH_SPINNER_PAGE);
                self.refresh_button.set_sensitive(false);
            }
            RefreshButtonState::Idle => {
                self.refresh_stack
                    .set_visible_child_name(REFRESH_LABEL_PAGE);
                self.refresh_spinner.stop();
                self.refresh_button.set_sensitive(true);
            }
        }
    }

    pub(super) fn request_load_more(self: &Rc<Self>, subscription_id: i64, end: usize) -> bool {
        if self.connectivity.get() == Connectivity::Offline {
            self.deferred_actions
                .borrow_mut()
                .push(DeferredAction::LoadMore {
                    subscription_id,
                    end,
                });
            self.footer_status
                .set_text(&strings::text(strings::PODCAST_QUEUED_OFFLINE));
            return true;
        }
        let operation = PodcastsOperation::LoadMore {
            subscription_id,
            end,
        };
        let generation = request_generation(self.generation.get(), &operation);
        self.generation.set(generation);
        let (response, receiver) = podcasts_response_channel();
        if !self.runtime.request(PodcastsRequest {
            generation,
            operation,
            response,
        }) {
            return false;
        }
        self.footer_spinner.start();
        self.footer_status
            .set_text(&strings::text(strings::YOUTUBE_LOADING_MORE));
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(response) = receiver.recv().await {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                if view.generation.get() != response.generation {
                    return;
                }
                match response.result {
                    Ok(PodcastsWorkerResult::LoadedMore {
                        subscription_id,
                        end,
                    }) => {
                        view.footer_spinner.stop();
                        view.youtube_detail.set_loaded_limit(subscription_id, end);
                        view.refresh();
                        break;
                    }
                    Ok(PodcastsWorkerResult::DownloadState { episode_id, state }) => {
                        view.set_download_state(episode_id, &state);
                    }
                    Ok(PodcastsWorkerResult::Refreshed(_)) => {}
                    Ok(
                        PodcastsWorkerResult::Filled(_) | PodcastsWorkerResult::SyncProgress { .. },
                    ) => {}
                    Err(error) => {
                        view.footer_spinner.stop();
                        view.refresh();
                        view.show_error(&error);
                        break;
                    }
                }
            }
        });
        true
    }
}
