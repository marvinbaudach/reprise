//! Apply and revert: the two write jobs the user starts on purpose.
//!
//! The quiet write that follows a scan lives in `auto_apply.rs`. What these
//! share with it is the coordinator's bookkeeping — the write gate, the
//! cancellation flag, the sidebar card — and the rule that the page's screen is
//! decided by the branch that knows what the job produced, never by the
//! bookkeeping itself.

use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::library_doctor::{
    DoctorApplyPlan, DoctorCleanupReport, DoctorWriteProgress, DoctorWriteReport, LibraryDoctor,
};

use super::jobs::{run_apply, run_revert, JobFailure};
use super::progress_card::DoctorJobKind;
use super::LibraryDoctorCoordinator;

impl LibraryDoctorCoordinator {
    pub(super) fn start_apply(self: &Rc<Self>, plan: DoctorApplyPlan) {
        if plan.track_count() == 0 || self.running.get() || self.scan_controls.is_scanning() {
            return;
        }
        let total = plan.track_count();
        let cancellation = Arc::new(AtomicBool::new(false));
        self.cancellation.borrow_mut().replace(cancellation.clone());
        self.running.set(true);
        self.job_kind.set(Some(DoctorJobKind::Apply));
        self.page.set_controls_locked(true);
        self.page.begin_job(DoctorJobKind::Apply, total);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_running(true);
        }
        self.scan_controls.button.set_sensitive(false);
        self.progress.show(DoctorJobKind::Apply, 0, total);
        let db_path = self.db_path.clone();
        let spawned = crate::ui::one_shot_task::spawn_with_progress(
            "reprise-library-doctor-apply",
            move |publish| run_apply(&db_path, &plan, &cancellation, publish),
        );
        let (progress, result) = match spawned {
            Ok(channels) => channels,
            Err(error) => {
                self.finish_write_job();
                tracing::error!(%error, "could not start Library Doctor apply worker");
                crate::ui::toasts::show(
                    &self.toast_overlay,
                    &crate::ui::strings::text(crate::ui::strings::DOCTOR_JOB_FAILED),
                );
                return;
            }
        };
        self.watch_write_job(DoctorJobKind::Apply, progress, result);
    }

    pub(super) fn start_revert(self: &Rc<Self>) {
        if self.running.get() || self.scan_controls.is_scanning() {
            return;
        }
        let total = {
            let conn = &self.conn;
            LibraryDoctor::new(conn)
                .last_cleanup()
                .ok()
                .flatten()
                .map(|cleanup| cleanup.track_count)
        };
        let Some(total) = total else {
            return;
        };
        let cancellation = Arc::new(AtomicBool::new(false));
        self.cancellation.borrow_mut().replace(cancellation.clone());
        self.running.set(true);
        self.job_kind.set(Some(DoctorJobKind::Revert));
        self.open_root_page();
        self.page.set_controls_locked(true);
        self.page.begin_job(DoctorJobKind::Revert, total);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_running(true);
        }
        self.scan_controls.button.set_sensitive(false);
        self.progress.show(DoctorJobKind::Revert, 0, total);
        let db_path = self.db_path.clone();
        let spawned = crate::ui::one_shot_task::spawn_with_progress(
            "reprise-library-doctor-revert",
            move |publish| {
                run_revert(&db_path, &cancellation, publish)
                    .map(|report| report.map(combined_cleanup_report))
            },
        );
        let (progress, result) = match spawned {
            Ok(channels) => channels,
            Err(error) => {
                self.finish_write_job();
                tracing::error!(%error, "could not start Library Doctor revert worker");
                crate::ui::toasts::show(
                    &self.toast_overlay,
                    &crate::ui::strings::text(crate::ui::strings::DOCTOR_JOB_FAILED),
                );
                return;
            }
        };
        self.watch_write_job(DoctorJobKind::Revert, progress, result);
    }

    fn watch_write_job(
        self: &Rc<Self>,
        kind: DoctorJobKind,
        progress: async_channel::Receiver<DoctorWriteProgress>,
        result: async_channel::Receiver<Result<Option<DoctorWriteReport>, JobFailure>>,
    ) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(progress) = progress.recv().await {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.progress.show(
                        kind,
                        progress.completed_tracks,
                        progress.total_tracks,
                    );
                }
            }
        });
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let received = result.recv().await;
            let Some(coordinator) = weak.upgrade() else {
                return;
            };
            coordinator.finish_write_job();
            match received {
                Ok(Ok(Some(report))) => coordinator.handle_write_report(kind, &report),
                Ok(Ok(None)) => coordinator.page.end_job(),
                Ok(Err(failure)) => {
                    tracing::error!(error = %failure.detail, "Library Doctor write failed");
                    // A busy slot refused the Undo before it touched a file.
                    // Any other failure may come after files were already
                    // taken back, so only the journal knows what is left.
                    if kind == DoctorJobKind::Revert && !failure.busy {
                        coordinator.show_failed_revert();
                    } else {
                        coordinator.page.end_job();
                    }
                    if failure.busy {
                        coordinator.refresh_tag_write_slot();
                    }
                    crate::ui::toasts::show(&coordinator.toast_overlay, &failure.user_message());
                }
                Err(error) => {
                    tracing::error!(%error, "Library Doctor write worker disappeared");
                    if kind == DoctorJobKind::Revert {
                        coordinator.show_failed_revert();
                    } else {
                        coordinator.page.end_job();
                    }
                    crate::ui::toasts::show(
                        &coordinator.toast_overlay,
                        &crate::ui::strings::text(crate::ui::strings::DOCTOR_JOB_FAILED),
                    );
                }
            }
        });
    }

    pub(super) fn finish_write_job(&self) {
        self.cancellation.borrow_mut().take();
        self.running.set(false);
        self.job_kind.set(None);
        self.page.set_controls_locked(false);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_running(false);
        }
        self.scan_controls.button.set_sensitive(true);
        self.progress.hide();
    }

    fn handle_write_report(self: &Rc<Self>, kind: DoctorJobKind, report: &DoctorWriteReport) {
        tracing::info!(
            ?kind,
            updated = report.updated_tracks,
            cancelled = report.cancelled_tracks,
            failed = report.failed_tracks,
            conflicts = report.conflict_tracks,
            unavailable = report.unavailable_tracks,
            "Library Doctor write completed"
        );
        self.refresh_written_paths(report);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_write_report(report);
        }
        self.sidebar.refresh("Library Doctor write completed");
        if kind == DoctorJobKind::Apply {
            let (albums, conflicts) = self.page.scan().map_or((0, 0), |scan| {
                let session = reprise_core::library_doctor::DoctorReviewSession::from_scan(
                    scan.clone(),
                    reprise_core::library_doctor::DoctorReviewFilter::NeedsReview,
                );
                (
                    reprise_core::library_doctor::count_review_groups(&scan, &session),
                    scan.unresolved_groups.len(),
                )
            });
            self.page.show_post_apply(report, albums, conflicts);
            self.open_root_page();
        } else {
            self.show_reverted_result();
        }
        self.show_write_toasts(kind, report);
    }

    /// What the Doctor shows once an Undo has taken fixes off disk, whether it
    /// ran to the end, was cancelled or failed half way.
    fn show_reverted_result(&self) {
        // A review page built before the Undo lists the rows as they were then.
        // Taken in its own statement: tearing the page down can re-enter GTK.
        let outdated_review = self.review.borrow_mut().take();
        drop(outdated_review);
        // The findings the revert reopened are not in the scan the page holds:
        // it was loaded while those proposals were finished and therefore
        // filtered out. Only a reload sees them come back. Without this the
        // page claims "Nothing to fix" while the tags on disk are unfixed, and
        // says so until the next restart.
        self.load_last_scan();
        let still_applied = self.page.scan().map_or_else(Vec::new, |scan| {
            LibraryDoctor::new(&self.conn)
                .fields_still_applied(scan.id)
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "could not read what the revert left applied");
                    Vec::new()
                })
        });
        // …and the applied block and `Undo` speak only for what is left on disk.
        self.page.mark_reverted_keeping(&still_applied);
    }

    fn show_failed_revert(self: &Rc<Self>) {
        // The job that failed is still marked as running. Recovering it first
        // brings the journal in line with what is on disk.
        self.refresh_tag_write_slot();
        self.show_reverted_result();
        self.sidebar.refresh("Library Doctor revert failed");
    }

    pub(super) fn refresh_written_paths(&self, report: &DoctorWriteReport) {
        let paths = report
            .rows
            .iter()
            .filter(|row| row.file_written)
            .map(|row| row.path.clone())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let ids = report
            .rows
            .iter()
            .filter(|row| row.file_written)
            .map(|row| row.track_id)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if !paths.is_empty() {
            self.track_list.refresh_after_tag_mutation(&ids, &paths);
            (self.refresh_views)();
        }
    }

    fn show_write_toasts(self: &Rc<Self>, kind: DoctorJobKind, report: &DoctorWriteReport) {
        if report.updated_tracks > 0 && kind == DoctorJobKind::Revert {
            let title = if report.cancelled_tracks > 0 {
                crate::ui::strings::doctor_write_cancelled(
                    report.updated_tracks,
                    report.cancelled_tracks,
                )
            } else {
                crate::ui::strings::doctor_tags_reverted(report.updated_tracks)
            };
            let toast = crate::ui::toasts::plain(&title);
            toast.set_priority(adw::ToastPriority::High);
            self.toast_overlay.add_toast(toast);
        }
        let failed = report.failed_tracks + report.conflict_tracks + report.unavailable_tracks;
        if failed > 0 {
            let toast = crate::ui::toasts::plain(&crate::ui::strings::doctor_write_failures(
                report.updated_tracks,
                failed,
            ));
            toast.set_priority(adw::ToastPriority::High);
            // An Undo has no review page that could list its failures.
            if kind != DoctorJobKind::Revert {
                toast.set_button_label(Some(&crate::ui::strings::text(
                    crate::ui::strings::DOCTOR_DETAILS,
                )));
                let weak = Rc::downgrade(self);
                toast.connect_button_clicked(move |_| {
                    if let Some(coordinator) = weak.upgrade() {
                        coordinator.open_review_page();
                    }
                });
            }
            self.toast_overlay.add_toast(toast);
        }
    }
}

fn combined_cleanup_report(cleanup: DoctorCleanupReport) -> DoctorWriteReport {
    let job_id = cleanup
        .reports
        .first()
        .map(|report| report.job_id)
        .unwrap_or_default();
    let cancelled_tracks = cleanup
        .reports
        .iter()
        .map(|report| report.cancelled_tracks)
        .sum();
    let rows = cleanup
        .reports
        .into_iter()
        .flat_map(|report| report.rows)
        .collect();
    DoctorWriteReport {
        job_id,
        source_job_id: None,
        updated_tracks: cleanup.reverted_tracks,
        cancelled_tracks,
        failed_tracks: cleanup.failed_tracks,
        conflict_tracks: cleanup.conflict_tracks,
        unavailable_tracks: cleanup.unavailable_tracks,
        rows,
    }
}
