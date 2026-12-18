//! `NET-1a`: the Library Doctor follows the global online-sources switch while
//! its start page is shown.

use super::{LibraryDoctorCoordinator, LibraryDoctorLauncher};

impl LibraryDoctorLauncher {
    /// The online-sources switch changed. A Doctor that has not been built yet
    /// has nothing to update and is not built for this.
    pub(in crate::ui) fn online_sources_changed(&self) {
        if let Some(coordinator) = self.coordinator.peek() {
            coordinator.online_sources_changed();
        }
    }
}

impl LibraryDoctorCoordinator {
    /// The remote row follows the switch while the start page is shown. A
    /// running job keeps the page locked and re-reads the switch when it ends.
    fn online_sources_changed(&self) {
        if self.running.get() {
            return;
        }
        self.page.sync_remote_preference(&self.conn);
    }
}
