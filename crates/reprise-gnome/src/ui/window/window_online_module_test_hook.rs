//! Test-only handle publication for the fully composed online-module seam.

use std::cell::RefCell;
use std::rc::Rc;

pub(super) struct OnlineModuleTestHandles {
    pub(super) preferences: Rc<crate::ui::preferences::PreferencesContext>,
    pub(super) cover_batch: Rc<crate::ui::cover_download_batch::CoverDownloadBatch>,
    pub(super) lyrics_batch: Rc<crate::ui::lyrics_batch::LyricsBatch>,
    pub(super) sidebar: Rc<crate::ui::sidebar::Sidebar>,
    pub(super) track_list: Rc<crate::ui::track_list::TrackList>,
    pub(super) device_sync: Rc<crate::ui::device_sync::device_sync_runtime::DeviceSyncRuntime>,
    pub(super) stats: super::content_stack::DeferredPage<crate::ui::stats::stats_view::StatsView>,
    pub(super) podcasts: super::content_stack::DeferredPage<crate::ui::podcasts::PodcastsView>,
    pub(super) youtube: super::content_stack::DeferredPage<crate::ui::podcasts::PodcastsView>,
    pub(super) radio: super::content_stack::DeferredPage<crate::ui::radio::RadioView>,
}

impl OnlineModuleTestHandles {
    pub(super) fn radio(&self) -> crate::ui::radio::RadioTestHandle {
        crate::ui::radio::RadioTestHandle::new(
            &self
                .radio
                .materialize()
                .expect("the radio page materializes"),
        )
    }

    pub(super) fn materialize_artwork_surfaces(&self) {
        self.stats.materialize();
        self.podcasts.materialize();
        self.youtube.materialize();
        self.radio.materialize();
    }
}

thread_local! {
    static HANDLES: RefCell<Option<OnlineModuleTestHandles>> = const { RefCell::new(None) };
}

pub(super) fn publish(published: OnlineModuleTestHandles) {
    HANDLES.with(|handles| {
        handles.replace(Some(published));
    });
}

pub(super) fn take() -> Option<OnlineModuleTestHandles> {
    HANDLES.with(|handles| handles.borrow_mut().take())
}
