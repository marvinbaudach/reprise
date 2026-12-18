mod auto_apply;
mod jobs;
#[cfg(test)]
mod jobs_tests;
mod navigation;
mod online_gate;
mod progress_card;
pub(in crate::ui) mod remote_toggle;
mod result_pages;
mod review_conflicts;
mod review_css;
mod review_filter_bar;
mod review_header;
mod review_model;
mod review_page;
mod review_row;
mod review_snapshot;
mod review_summary;
mod running_page;
mod slot_monitor;
mod start_page;
mod start_page_css;
mod summary_cards;
mod summary_model;
mod summary_page;
#[cfg(test)]
mod summary_page_tests;
#[cfg(test)]
mod tests;
mod write_jobs;
use gtk4::glib;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::db::Db;
use reprise_core::fingerprint::{FingerprintBackend, FingerprintCapability};
use reprise_core::library_doctor::{
    DoctorScanOutcome, DoctorScanRequest, DoctorScopeRequest, LibraryDoctor,
};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::scan_flow::ScanControls;
use super::sidebar::Sidebar;
use super::track_list::TrackList;
use jobs::run_scan;
use navigation::DoctorNavigation;
use progress_card::{DoctorJobKind, DoctorProgressCard};
use review_page::LibraryDoctorReviewPage;
use summary_page::LibraryDoctorPage;

pub(super) fn selection_scan_request(
    track_ids: Vec<i64>,
    remote_enabled: bool,
) -> Option<DoctorScanRequest> {
    if track_ids.is_empty() {
        return None;
    }
    Some(DoctorScanRequest {
        scope: DoctorScopeRequest::Selection { track_ids },
        options: reprise_core::library_doctor::DoctorScanOptions { remote_enabled },
    })
}

#[cfg(test)]
pub(in crate::ui) fn doctor_job_card_for_test() -> gtk4::Revealer {
    let card = DoctorProgressCard::new();
    card.show_scan(
        reprise_core::library_doctor::DoctorScanPhase::CheckingRemote,
        876,
        2_177,
    );
    card.widget().clone()
}

/// The glyph that stands for the Library Doctor: the first-aid kit the app
/// ships itself as
/// `data/icons/hicolor/symbolic/apps/io.github.marvinbaudach.Reprise-first-aid-symbolic.svg`,
/// drawn by `scripts/build-brand-assets.sh`. Its closed case and cross stay
/// legible at 16 px, unlike the former multi-part medical glyph.
///
/// Resolved here rather than at each call site, so the start page, the result
/// card and the sidebar entry cannot end up asking for different things — they
/// did, and both the card and the sidebar kept drawing the magnifier the
/// first-aid kit replaced. A theme without the app's icon directory in reach
/// falls back to that magnifier; without the guard GTK would render the
/// missing-image box instead.
///
/// The sidebar reaches the same answer through the same two names rather than
/// through `doctor_glyph`: `NavIcon` already owns a name/fallback pair and
/// `nav_icon` already performs this theme check, so the row joins that
/// mechanism instead of adding a second one.
pub(in crate::ui) const DOCTOR_GLYPH: &str = "io.github.marvinbaudach.Reprise-first-aid-symbolic";
pub(in crate::ui) const DOCTOR_GLYPH_FALLBACK: &str = "system-search-symbolic";

pub(in crate::ui) fn doctor_glyph() -> &'static str {
    gtk4::gdk::Display::default().map_or(DOCTOR_GLYPH_FALLBACK, |display| {
        doctor_glyph_for(gtk4::IconTheme::for_display(&display).has_icon(DOCTOR_GLYPH))
    })
}

pub(in crate::ui) const fn doctor_glyph_for(theme_has_first_aid: bool) -> &'static str {
    if theme_has_first_aid {
        DOCTOR_GLYPH
    } else {
        DOCTOR_GLYPH_FALLBACK
    }
}

pub(in crate::ui) const DOCTOR_DONE_GLYPH: &str = crate::ui::icons::DONE;

type SearchQueryChangedSlot = Rc<RefCell<Option<Rc<dyn Fn(&str)>>>>;

pub(in crate::ui) fn css() -> String {
    [
        ".doctor-conflicts-dashed { border: 1px dashed color-mix(in srgb, currentColor 18%, transparent); border-radius: 12px; padding: 20px 22px; background: transparent; }",
        ".doctor-conflicts-warning { color: color-mix(in srgb, currentColor 50%, transparent); }",
        ".doctor-conflicts-optional { font-size: 13px; color: color-mix(in srgb, currentColor 45%, transparent); }",
        ".doctor-conflicts-intro { font-size: 13px; color: color-mix(in srgb, currentColor 52%, transparent); }",
        ".doctor-conflict-row { padding: 12px 0; border-top: 1px solid color-mix(in srgb, currentColor 8%, transparent); }",
        ".doctor-conflict-scope { font-size: 13px; color: color-mix(in srgb, currentColor 55%, transparent); }",
        ".doctor-conflict-choice { padding: 5px 12px; border-radius: 8px; box-shadow: inset 0 0 0 1px color-mix(in srgb, currentColor 14%, transparent); }",
        ".doctor-conflict-choice.selected { color: var(--accent-color); box-shadow: inset 0 0 0 1px var(--accent-bg-color); }",
        &review_css::css(),
        &start_page_css::css(),
    ]
    .join(" ")
}

pub(in crate::ui) struct LibraryDoctorCoordinator {
    conn: Rc<Db>,
    db_path: PathBuf,
    navigation: DoctorNavigation,
    window: adw::ApplicationWindow,
    page: Rc<LibraryDoctorPage>,
    track_list: Rc<TrackList>,
    scan_controls: ScanControls,
    fingerprint: Arc<dyn FingerprintBackend>,
    cancellation: RefCell<Option<Arc<AtomicBool>>>,
    running: Cell<bool>,
    scan_generation: Cell<u64>,
    review: RefCell<Option<Rc<LibraryDoctorReviewPage>>>,
    job_kind: Cell<Option<DoctorJobKind>>,
    progress: DoctorProgressCard,
    toast_overlay: adw::ToastOverlay,
    refresh_views: Rc<dyn Fn()>,
    sidebar: Rc<Sidebar>,
    on_search_query_changed: SearchQueryChangedSlot,
    slot_poll: RefCell<Option<glib::SourceId>>,
    slot_busy: Cell<bool>,
    _doctor_chrome: Rc<crate::ui::window::library_chrome::DoctorChrome>,
}

pub(in crate::ui) struct LibraryDoctorLauncher {
    coordinator: Rc<crate::ui::startup_quiet::Deferred<LibraryDoctorCoordinator>>,
    on_search_query_changed: SearchQueryChangedSlot,
}

pub(in crate::ui) struct LibraryDoctorContext<'a> {
    pub(in crate::ui) conn: &'a Rc<Db>,
    pub(in crate::ui) db_path: &'a Path,
    pub(in crate::ui) content_navigation: &'a adw::NavigationView,
    pub(in crate::ui) content_stack: &'a gtk4::Stack,
    pub(in crate::ui) doctor_navigation: &'a adw::NavigationView,
    pub(in crate::ui) doctor_chrome: &'a Rc<crate::ui::window::library_chrome::DoctorChrome>,
    pub(in crate::ui) window: &'a adw::ApplicationWindow,
    pub(in crate::ui) track_list: &'a Rc<TrackList>,
    pub(in crate::ui) scan_controls: &'a ScanControls,
    pub(in crate::ui) fingerprint: Arc<dyn FingerprintBackend>,
    pub(in crate::ui) sidebar: &'a Rc<Sidebar>,
    pub(in crate::ui) toast_overlay: &'a adw::ToastOverlay,
    pub(in crate::ui) refresh_views: Rc<dyn Fn()>,
}

struct OwnedLibraryDoctorContext {
    conn: Rc<Db>,
    db_path: PathBuf,
    content_navigation: adw::NavigationView,
    content_stack: gtk4::Stack,
    doctor_navigation: adw::NavigationView,
    doctor_chrome: Rc<crate::ui::window::library_chrome::DoctorChrome>,
    window: adw::ApplicationWindow,
    track_list: Rc<TrackList>,
    scan_controls: ScanControls,
    fingerprint: Arc<dyn FingerprintBackend>,
    sidebar: Rc<Sidebar>,
    toast_overlay: adw::ToastOverlay,
    refresh_views: Rc<dyn Fn()>,
}

impl LibraryDoctorContext<'_> {
    fn into_owned(self) -> OwnedLibraryDoctorContext {
        OwnedLibraryDoctorContext {
            conn: self.conn.clone(),
            db_path: self.db_path.to_path_buf(),
            content_navigation: self.content_navigation.clone(),
            content_stack: self.content_stack.clone(),
            doctor_navigation: self.doctor_navigation.clone(),
            doctor_chrome: self.doctor_chrome.clone(),
            window: self.window.clone(),
            track_list: self.track_list.clone(),
            scan_controls: self.scan_controls.clone(),
            fingerprint: self.fingerprint,
            sidebar: self.sidebar.clone(),
            toast_overlay: self.toast_overlay.clone(),
            refresh_views: self.refresh_views,
        }
    }
}

impl LibraryDoctorLauncher {
    pub(in crate::ui) fn new(context: LibraryDoctorContext<'_>) -> Rc<Self> {
        let context = context.into_owned();
        let progress = DoctorProgressCard::new();
        context.sidebar.append_doctor_card(progress.widget());
        let on_search_query_changed = Rc::new(RefCell::new(None));
        let coordinator_search = on_search_query_changed.clone();
        let coordinator = crate::ui::startup_quiet::deferred_after_quiet(move || {
            super::startup_report::mark("LibraryDoctorCoordinator::new begin");
            let coordinator = LibraryDoctorCoordinator::new(context, &progress, coordinator_search);
            super::startup_report::mark("LibraryDoctorCoordinator::new end");
            coordinator
        });
        Rc::new(Self {
            coordinator,
            on_search_query_changed,
        })
    }

    pub(in crate::ui) fn set_on_search_query_changed(&self, callback: impl Fn(&str) + 'static) {
        self.on_search_query_changed
            .replace(Some(Rc::new(callback)));
    }

    pub(in crate::ui) fn set_search_query(&self, query: &str) {
        self.with_review(|review| review.set_search_query(query));
    }

    pub(in crate::ui) fn set_committed_search_query(&self, query: &str) {
        self.with_review(|review| review.set_committed_search_query(query));
    }

    pub(in crate::ui) fn clear_all_filters(&self) {
        self.with_review(|review| review.clear_all_filters());
    }

    fn with_review(&self, apply: impl FnOnce(&Rc<LibraryDoctorReviewPage>)) {
        let Some(coordinator) = self.coordinator.get() else {
            return;
        };
        let review = coordinator.review.borrow().clone();
        if let Some(review) = review.as_ref() {
            apply(review);
        }
    }

    pub(in crate::ui) fn open(&self) {
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.open();
        }
    }

    pub(in crate::ui) fn open_findings(&self) {
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.open_findings();
        }
    }

    pub(in crate::ui) fn open_for_selection(&self, ids: Vec<i64>) {
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.open_for_selection(ids);
        }
    }

    pub(in crate::ui) fn observe_tag_write_start(&self) {
        if let Some(coordinator) = self.coordinator.get() {
            coordinator.observe_tag_write_start();
        }
    }

    pub(in crate::ui) fn observe_tag_writes_from(self: &Rc<Self>, track_list: &TrackList) {
        let launcher = Rc::downgrade(self);
        track_list.set_on_tag_write_started(move || {
            if let Some(launcher) = launcher.upgrade() {
                launcher.observe_tag_write_start();
            }
        });
    }
}

impl LibraryDoctorCoordinator {
    fn new(
        context: OwnedLibraryDoctorContext,
        progress: &DoctorProgressCard,
        on_search_query_changed: SearchQueryChangedSlot,
    ) -> Rc<Self> {
        let OwnedLibraryDoctorContext {
            conn,
            db_path,
            content_navigation,
            content_stack,
            doctor_navigation,
            doctor_chrome,
            window,
            track_list,
            scan_controls,
            fingerprint,
            sidebar,
            toast_overlay,
            refresh_views,
        } = context;
        let navigation =
            DoctorNavigation::new(&content_navigation, &content_stack, &doctor_navigation);
        let coordinator = Rc::new_cyclic(|weak: &std::rc::Weak<Self>| {
            let refresh = {
                let weak = weak.clone();
                Rc::new(move |visible| {
                    if let Some(coordinator) = weak.upgrade() {
                        coordinator.page.refresh_remote_availability();
                        coordinator.page.refresh();
                        if let Some(review) = coordinator.review.borrow().as_ref() {
                            review.set_remote_active(visible);
                        }
                    }
                }) as Rc<dyn Fn(bool)>
            };
            super::startup_report::mark("LibraryDoctorCoordinator::fingerprint.capability begin");
            let fingerprint_available = matches!(
                fingerprint.capability(),
                FingerprintCapability::Available { .. }
            );
            super::startup_report::mark("LibraryDoctorCoordinator::fingerprint.capability end");
            super::startup_report::mark("LibraryDoctorPage::new begin");
            let page = LibraryDoctorPage::new(&conn, &window, fingerprint_available, refresh);
            super::startup_report::mark("LibraryDoctorPage::new end");
            Self {
                conn: conn.clone(),
                db_path: db_path.clone(),
                navigation: navigation.clone(),
                window: window.clone(),
                page,
                track_list: track_list.clone(),
                scan_controls: scan_controls.clone(),
                fingerprint,
                cancellation: RefCell::new(None),
                running: Cell::new(false),
                scan_generation: Cell::new(0),
                review: RefCell::new(None),
                job_kind: Cell::new(None),
                progress: progress.clone(),
                toast_overlay: toast_overlay.clone(),
                refresh_views,
                sidebar: sidebar.clone(),
                on_search_query_changed,
                slot_poll: RefCell::new(None),
                slot_busy: Cell::new(false),
                _doctor_chrome: doctor_chrome,
            }
        });
        super::startup_report::mark("LibraryDoctorCoordinator::load_last_scan begin");
        coordinator.load_last_scan();
        super::startup_report::mark("LibraryDoctorCoordinator::load_last_scan end");
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_run(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.start_whole_library_scan();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.progress.set_on_cancel(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.request_cancel();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_cancel(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.request_cancel();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.progress.set_on_activate(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.open_running_job();
                    coordinator.refresh_tag_write_slot();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_review(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.open_review();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_start_revert(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.start_revert();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_summary_undo(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.start_revert();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_result_undo(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.start_revert();
                }
            });
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_scan_again(Rc::new(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.page.show_start(&coordinator.conn);
                }
            }));
        }
        {
            let weak = Rc::downgrade(&coordinator);
            coordinator.page.connect_done(move || {
                if let Some(coordinator) = weak.upgrade() {
                    coordinator.acknowledge_scan();
                }
            });
        }
        coordinator
            .navigation
            .add_root(coordinator.page.navigation_page());
        coordinator.install_tag_edit_observer();
        coordinator.refresh_tag_write_slot();
        coordinator
    }

    pub(in crate::ui) fn open(self: &Rc<Self>) {
        if self.running.get() {
            self.open_running_job();
            self.refresh_tag_write_slot();
            return;
        }
        self.open_available();
        self.refresh_tag_write_slot();
    }

    /// Opens the findings themselves, for the sidebar's `ISSUES` entry.
    ///
    /// That row exists only while a completed scan has changes nobody has
    /// looked at, so it is a pointer to those changes — not to the page that
    /// summarises them. The ⋮ menu keeps the other door.
    pub(in crate::ui) fn open_findings(self: &Rc<Self>) {
        if self.running.get() {
            self.open_running_job();
            self.refresh_tag_write_slot();
            return;
        }
        self.page.sync_remote_preference(&self.conn);
        self.open_review();
        self.refresh_tag_write_slot();
    }

    pub(in crate::ui) fn open_for_selection(self: &Rc<Self>, ids: Vec<i64>) {
        // Stats resolves the group immediately and invokes this callback only
        // for a non-empty variant group.
        debug_assert!(
            !ids.is_empty(),
            "Stats must not open an empty spelling group"
        );
        if self.running.get() {
            self.open_running_job();
            self.refresh_tag_write_slot();
            return;
        }
        self.page.sync_remote_preference(&self.conn);
        self.start_selection_scan(ids);
        self.refresh_tag_write_slot();
    }

    fn open_available(&self) {
        self.page.sync_remote_preference(&self.conn);
        self.open_root_page();
    }

    fn open_root_page(&self) {
        self.navigation.show_root();
    }

    pub(super) fn load_last_scan(&self) {
        super::startup_report::mark("LibraryDoctorCoordinator::last_complete_scan begin");
        let scan = {
            let conn = &self.conn;
            LibraryDoctor::new(conn)
                .last_complete_scan()
                .unwrap_or_else(|error| {
                    tracing::warn!(%error, "could not load the last Library Doctor result");
                    None
                })
        };
        super::startup_report::mark("LibraryDoctorCoordinator::last_complete_scan end");
        super::startup_report::mark("LibraryDoctorCoordinator::last_cleanup begin");
        let revert_available = self.revert_available();
        super::startup_report::mark("LibraryDoctorCoordinator::last_cleanup end");
        self.page.set_scan(scan, revert_available);
    }

    /// `Undo` is only offered while there is a cleanup left to undo. Without
    /// this the button would be sensitive after a revert and do nothing when
    /// clicked, because `start_revert` bails out on an empty cleanup.
    fn revert_available(&self) -> bool {
        let conn = &self.conn;
        LibraryDoctor::new(conn)
            .cleanup_available()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read the last Library Doctor cleanup");
                false
            })
    }

    fn start_whole_library_scan(self: &Rc<Self>) {
        self.start_scan(DoctorScanRequest {
            scope: DoctorScopeRequest::WholeLibrary,
            options: reprise_core::library_doctor::DoctorScanOptions {
                remote_enabled: self.page.remote_active(),
            },
        });
    }

    fn start_selection_scan(self: &Rc<Self>, track_ids: Vec<i64>) {
        let Some(request) = selection_scan_request(track_ids, self.page.remote_active()) else {
            return;
        };
        self.start_scan(request);
    }

    fn start_scan(self: &Rc<Self>, request: DoctorScanRequest) {
        if self.running.get() || self.scan_controls.is_scanning() {
            return;
        }
        let cancellation = Arc::new(AtomicBool::new(false));
        let generation = self.scan_generation.get().wrapping_add(1);
        self.scan_generation.set(generation);
        self.cancellation.borrow_mut().replace(cancellation.clone());
        self.running.set(true);
        self.job_kind.set(Some(DoctorJobKind::Scan));
        self.page.set_controls_locked(true);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_running(true);
        }
        self.page.begin_job(DoctorJobKind::Scan, 0);
        self.open_root_page();
        self.progress.show_scan(
            reprise_core::library_doctor::DoctorScanPhase::ReadingTags,
            0,
            0,
        );
        self.scan_controls.button.set_sensitive(false);
        let db_path = self.db_path.clone();
        let fingerprint = self.fingerprint.clone();
        let spawned = super::one_shot_task::spawn_with_progress(
            "reprise-library-doctor-scan",
            move |publish| {
                run_scan(
                    &db_path,
                    &request,
                    fingerprint.as_ref(),
                    &cancellation,
                    publish,
                )
            },
        );
        let (progress, result) = match spawned {
            Ok(channels) => channels,
            Err(error) => {
                self.finish_scan();
                tracing::error!(%error, "could not start Library Doctor scan worker");
                self.track_list.toast(&error.to_string());
                return;
            }
        };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            while let Ok(progress) = progress.recv().await {
                if let Some(coordinator) = weak.upgrade() {
                    if !accepts_scan_progress(
                        coordinator.scan_generation.get(),
                        generation,
                        coordinator.running.get(),
                        coordinator.job_kind.get(),
                    ) {
                        break;
                    }
                    coordinator.page.set_live_summary(progress.summary);
                    coordinator.page.update_scan_job(
                        progress.phase,
                        progress.completed_tracks,
                        progress.total_tracks,
                    );
                    coordinator.progress.show_scan(
                        progress.phase,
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
            coordinator.finish_scan();
            match received {
                Ok(Ok(DoctorScanOutcome::Completed(scan))) => {
                    coordinator.review.borrow_mut().take();
                    // No `end_job` here: `start_auto_apply` keeps the page on
                    // the running screen until the quiet write is done, so the
                    // summary never appears before the fixes it reports.
                    coordinator.start_auto_apply(scan);
                }
                Ok(Ok(DoctorScanOutcome::Cancelled { .. })) => coordinator.page.end_job(),
                Ok(Ok(DoctorScanOutcome::ScopeFallbackRequired)) => {
                    coordinator.page.end_job();
                    coordinator.track_list.toast(&crate::ui::strings::text(
                        crate::ui::strings::DOCTOR_SCOPE_FALLBACK,
                    ));
                }
                Ok(Err(error)) => {
                    tracing::error!(%error, "Library Doctor scan failed");
                    coordinator.page.end_job();
                    coordinator.track_list.toast(&error);
                }
                Err(error) => {
                    tracing::error!(%error, "Library Doctor scan worker disappeared");
                    coordinator.page.end_job();
                    coordinator.track_list.toast(&error.to_string());
                }
            }
        });
    }

    fn request_cancel(&self) {
        if let Some(cancellation) = self.cancellation.borrow().as_ref() {
            cancellation.store(true, Ordering::Relaxed);
        }
    }

    /// Coordinator bookkeeping only. Which screen the page lands on is decided
    /// by the branch that knows what the scan produced — see `start_scan`.
    fn finish_scan(&self) {
        self.cancellation.borrow_mut().take();
        self.running.set(false);
        self.job_kind.set(None);
        self.page.set_controls_locked(false);
        if let Some(review) = self.review.borrow().as_ref() {
            review.set_running(false);
        }
        self.progress.hide();
        self.scan_controls.button.set_sensitive(true);
    }

    fn acknowledge_scan(&self) {
        let Some(scan) = self.page.scan() else {
            return;
        };
        if let Err(error) = LibraryDoctor::new(&self.conn).set_reviewed_scan(scan.id) {
            tracing::error!(%error, scan_id = scan.id, "failed to acknowledge Library Doctor scan");
            crate::ui::toasts::show(&self.toast_overlay, &error.to_string());
            return;
        }
        self.sidebar.refresh("Library Doctor scan acknowledged");
        self.page.show_start(&self.conn);
    }

    fn open_review(self: &Rc<Self>) {
        let Some(scan) = self.page.scan() else {
            return;
        };
        let existing = self.review.borrow().clone();
        if existing.is_none() {
            let remote_weak = Rc::downgrade(self);
            let reviewed_weak = Rc::downgrade(self);
            let track_list = self.track_list.clone();
            let on_edit = Rc::new(move |track_ids: &[i64]| track_list.edit_tags_for_ids(track_ids))
                as Rc<dyn Fn(&[i64])>;
            let page = LibraryDoctorReviewPage::new(
                &self.conn,
                &self.window,
                &scan,
                Rc::new(move |_| {
                    if let Some(coordinator) = remote_weak.upgrade() {
                        coordinator.page.sync_remote_preference(&coordinator.conn);
                    }
                }),
                Rc::new(move || {
                    if let Some(coordinator) = reviewed_weak.upgrade() {
                        coordinator
                            .sidebar
                            .refresh("Library Doctor scan acknowledged");
                    }
                }),
                &on_edit,
            );
            let on_search_query_changed = self.on_search_query_changed.clone();
            page.set_on_search_query_changed(Rc::new(move |query| {
                if let Some(callback) = on_search_query_changed.borrow().as_ref() {
                    callback(query);
                }
            }));
            {
                let weak = Rc::downgrade(self);
                page.connect_apply(move |plan| {
                    if let Some(coordinator) = weak.upgrade() {
                        coordinator.start_apply(plan);
                    }
                });
            }
            {
                let weak = Rc::downgrade(self);
                let rescan_scope = scan.scope_kind.clone();
                let rescan_track_ids = scan.track_ids.clone();
                page.connect_rescan(move || {
                    if let Some(coordinator) = weak.upgrade() {
                        if rescan_scope == "whole_library" {
                            coordinator.start_whole_library_scan();
                        } else {
                            coordinator.start_selection_scan(rescan_track_ids.clone());
                        }
                    }
                });
            }
            self.review.borrow_mut().replace(page.clone());
        }
        self.open_review_page();
    }

    fn install_tag_edit_observer(self: &Rc<Self>) {
        let prior = self.track_list.shared.on_tags_mutated.borrow().clone();
        let weak = Rc::downgrade(self);
        self.track_list.set_on_tags_mutated(move |paths| {
            if let Some(prior) = &prior {
                prior(paths);
            }
            if let Some(coordinator) = weak.upgrade() {
                if let Some(review) = coordinator.review.borrow().as_ref() {
                    review.mark_paths_stale(paths);
                }
            }
        });
    }

    fn open_running_job(&self) {
        match self.job_kind.get() {
            Some(DoctorJobKind::Apply) => self.open_review_page(),
            Some(DoctorJobKind::Revert | DoctorJobKind::Scan | DoctorJobKind::TagEditor) | None => {
                self.open_root_page();
            }
        }
    }

    fn open_review_page(&self) {
        let review = self.review.borrow().as_ref().cloned();
        self.navigation.show_review_or_root(review);
    }
}

fn accepts_scan_progress(
    current_generation: u64,
    expected_generation: u64,
    running: bool,
    job_kind: Option<DoctorJobKind>,
) -> bool {
    current_generation == expected_generation && running && job_kind == Some(DoctorJobKind::Scan)
}
