//! Lazy release-group covers with an immediate, spinner-free fallback tile.

use gtk4::prelude::*;

use crate::ui::{library_views::artist_avatar, one_shot_task};

const INITIALS_CLASS: &str = "reprise-release-cover-initials";
const TILE_CLASS: &str = "reprise-release-cover-tile";
const PICTURE_CLASS: &str = "reprise-release-cover-picture";
const MBID_CLASS: &str = "reprise-release-cover-mbid";
const ARTIST_CLASS: &str = "reprise-release-cover-artist";
const STARTED_CLASS: &str = "reprise-release-cover-started";
const PORTRAIT_STARTED_CLASS: &str = "reprise-release-cover-portrait-started";
const PORTRAIT_REQUEST_CLASS: &str = "reprise-release-cover-portrait-request";

pub(in crate::ui) struct LazyReleaseCover {
    root: gtk4::Overlay,
    tile: gtk4::DrawingArea,
    initials: gtk4::Label,
    picture: gtk4::Picture,
    mbid: gtk4::Label,
    artist: gtk4::Label,
    started: gtk4::Label,
    portrait_started: gtk4::Label,
    portrait_request: gtk4::Label,
}

impl LazyReleaseCover {
    /// Compatibility constructor for the Updates row, which owns one cover
    /// for its whole lifetime. Recycled table cells use [`Self::new_unbound`]
    /// and bind their current row with [`Self::set_release`].
    pub(in crate::ui) fn new(release_group_mbid: &str, artist: &str, edge: i32) -> Self {
        let cover = Self::new_unbound(edge);
        cover.set_release(release_group_mbid, artist);
        cover
    }

    /// Builds an initials tile and, when allowed, replaces it only with an
    /// already-cached artist portrait. The empty release id guarantees the
    /// map handler can never start a cover or portrait network request.
    pub(in crate::ui) fn new_cached_artist(artist: &str, edge: i32, allowed: bool) -> Self {
        let cover = Self::new("", artist, edge);
        if allowed {
            if let reprise_core::artist_portrait::PortraitOutcome::Found(path) =
                reprise_core::artist_portrait::load_cached(artist)
            {
                cover.picture.set_filename(Some(path));
                cover.picture.set_visible(true);
            }
        }
        cover
    }

    /// Builds an empty cover suitable for a recycled `ColumnView` cell.
    pub(in crate::ui) fn new_unbound(edge: i32) -> Self {
        let root = gtk4::Overlay::new();
        root.set_size_request(edge, edge);
        root.set_halign(gtk4::Align::Center);
        root.set_valign(gtk4::Align::Center);
        root.add_css_class("new-release-cover");

        let initials = gtk4::Label::new(None);
        initials.set_visible(false);
        initials.set_can_target(false);
        initials.add_css_class(INITIALS_CLASS);

        let tile = gtk4::DrawingArea::new();
        tile.set_content_width(edge);
        tile.set_content_height(edge);
        tile.add_css_class(TILE_CLASS);
        let tile_initials = initials.clone();
        tile.set_draw_func(move |area, context, width, height| {
            let is_dark = crate::ui::style::accent::is_dark();
            let foreground = area.color();
            let surface = crate::ui::style::accent::window_background_rgb();
            super::release_cover_tile::draw(
                context,
                &area.pango_context(),
                f64::from(width),
                f64::from(height),
                &tile_initials.text(),
                &super::release_cover_tile::Appearance {
                    is_dark,
                    foreground,
                    surface,
                },
            );
        });
        root.set_child(Some(&tile));

        let picture = gtk4::Picture::new();
        picture.set_content_fit(gtk4::ContentFit::Cover);
        picture.set_can_shrink(true);
        picture.set_visible(false);
        picture.add_css_class(PICTURE_CLASS);
        root.add_overlay(&picture);

        // GTK owns these four invisible labels with the cell, so a wrapper
        // reconstructed during bind reaches the same per-cell async state
        // without unsafe qdata or a second GObject subclass.
        let mbid = state_label(MBID_CLASS);
        let artist = state_label(ARTIST_CLASS);
        let started = state_label(STARTED_CLASS);
        let portrait_started = state_label(PORTRAIT_STARTED_CLASS);
        let portrait_request = state_label(PORTRAIT_REQUEST_CLASS);
        root.add_overlay(&initials);
        root.add_overlay(&mbid);
        root.add_overlay(&artist);
        root.add_overlay(&started);
        root.add_overlay(&portrait_started);
        root.add_overlay(&portrait_request);

        wire_lazy_fetch(&root, &picture, &mbid, &artist, &started, &portrait_request);
        Self {
            root,
            tile,
            initials,
            picture,
            mbid,
            artist,
            started,
            portrait_started,
            portrait_request,
        }
    }

    pub(in crate::ui) fn from_widget(root: &gtk4::Overlay) -> Option<Self> {
        Some(Self {
            root: root.clone(),
            tile: child_with_class(root, TILE_CLASS)?,
            initials: child_with_class(root, INITIALS_CLASS)?,
            picture: child_with_class(root, PICTURE_CLASS)?,
            mbid: child_with_class(root, MBID_CLASS)?,
            artist: child_with_class(root, ARTIST_CLASS)?,
            started: child_with_class(root, STARTED_CLASS)?,
            portrait_started: child_with_class(root, PORTRAIT_STARTED_CLASS)?,
            portrait_request: child_with_class(root, PORTRAIT_REQUEST_CLASS)?,
        })
    }

    pub(in crate::ui) fn set_release(&self, release_group_mbid: &str, artist: &str) {
        self.mbid.set_text(release_group_mbid);
        self.artist.set_text(artist);
        self.started.set_text("");
        self.portrait_started.set_text("");
        self.portrait_request.set_text("");
        self.initials.set_text(&artist_avatar::initials(artist));
        self.tile.queue_draw();
        self.picture.set_filename(None::<&std::path::Path>);
        self.picture.set_visible(false);
        // A recycled cell must not carry the previous artist's portrait credit
        // onto a release cover that never asks the portrait tiles for one.
        crate::ui::artist_portrait_credit::apply_credit(&self.root, None);
        if release_group_mbid.is_empty() {
            return;
        }
        match cover_state(release_group_mbid) {
            reprise_core::cover_download::CoverState::Cached(path) => {
                self.picture.set_filename(Some(path));
                self.picture.set_visible(true);
                self.started.set_text(release_group_mbid);
                return;
            }
            reprise_core::cover_download::CoverState::KnownMissing => {
                self.started.set_text(release_group_mbid);
                self.request_portrait();
                return;
            }
            reprise_core::cover_download::CoverState::Unknown => {}
        }
        // Updates rows bind once before their first map, while ColumnView
        // cells can be rebound without an intervening unmap/map cycle.
        // Starting here only for an already-mapped widget serves the latter;
        // the map handler below remains the former's explicit trigger.
        if self.root.is_mapped() {
            start_fetch(
                &self.picture,
                &self.mbid,
                &self.artist,
                &self.started,
                &self.portrait_request,
            );
        }
    }

    /// Binds this cell to an artist instead of a release: initials tile,
    /// no image, and the artist as the cell's key. The MBID label stays
    /// empty, so neither `set_release` nor the map handler can ever start
    /// a release-cover fetch from a concert cell.
    pub(in crate::ui) fn set_artist_key(&self, artist: &str) {
        self.mbid.set_text("");
        self.artist.set_text(artist);
        self.started.set_text("");
        self.portrait_started.set_text("");
        self.portrait_request.set_text("");
        self.initials.set_text(&artist_avatar::initials(artist));
        self.tile.queue_draw();
        self.picture.set_paintable(None::<&gtk4::gdk::Paintable>);
        self.picture.set_visible(false);
        crate::ui::artist_portrait_credit::apply_credit(&self.root, None);
    }

    pub(in crate::ui) fn artist_key(&self) -> String {
        self.artist.text().to_string()
    }

    pub(in crate::ui) fn portrait_key(&self) -> String {
        let mbid = self.mbid.text();
        if mbid.is_empty() {
            self.artist_key()
        } else {
            format!("{mbid}\u{1f}{}", self.artist.text())
        }
    }

    pub(in crate::ui) fn portrait_is_requested(&self) -> bool {
        (self.mbid.text().is_empty() && !self.artist.text().is_empty())
            || !self.portrait_request.text().is_empty()
    }

    pub(in crate::ui) fn show_paintable(&self, paintable: Option<&gtk4::gdk::Paintable>) {
        self.picture.set_paintable(paintable);
        self.picture.set_visible(paintable.is_some());
    }

    pub(in crate::ui) fn has_image(&self) -> bool {
        self.picture.is_visible()
    }

    pub(in crate::ui) fn portrait_started(&self) -> String {
        self.portrait_started.text().to_string()
    }

    pub(in crate::ui) fn mark_portrait_started(&self, artist: &str) {
        self.portrait_started.set_text(artist);
    }

    fn request_portrait(&self) {
        self.portrait_request.set_text(&self.artist.text());
    }

    pub(in crate::ui) fn connect_artist_portrait_tiles(
        &self,
        image: std::rc::Rc<crate::ui::artist_portrait_tiles::ArtistPortraitTiles>,
    ) {
        let root = self.root.clone();
        let notify_image = image.clone();
        self.portrait_request
            .connect_notify_local(Some("label"), move |request, _| {
                if request.text().is_empty() {
                    return;
                }
                if let Some(tile) = LazyReleaseCover::from_widget(&root) {
                    notify_image.show(&tile);
                }
            });
        self.root.connect_map(move |root| {
            let Some(tile) = LazyReleaseCover::from_widget(root) else {
                return;
            };
            if tile.portrait_is_requested() {
                image.show(&tile);
            }
        });
    }

    pub(in crate::ui) fn widget(&self) -> &gtk4::Overlay {
        &self.root
    }

    #[cfg(test)]
    pub(in crate::ui) fn initials_text(&self) -> String {
        self.initials.text().to_string()
    }

    #[cfg(test)]
    pub(in crate::ui) fn shows_image(&self) -> bool {
        self.has_image()
    }

    #[cfg(test)]
    pub(in crate::ui) fn picture_source_path(&self) -> Option<std::path::PathBuf> {
        self.picture.file().and_then(|file| file.path())
    }
}

fn state_label(class: &str) -> gtk4::Label {
    let label = gtk4::Label::new(None);
    label.set_visible(false);
    label.set_can_target(false);
    label.add_css_class(class);
    label
}

fn child_with_class<T: IsA<gtk4::Widget> + Clone + 'static>(
    root: &gtk4::Overlay,
    class: &str,
) -> Option<T> {
    let mut child = root.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if widget.has_css_class(class) {
            if let Ok(widget) = widget.downcast::<T>() {
                return Some(widget);
            }
        }
        child = next;
    }
    None
}

fn wire_lazy_fetch(
    root: &gtk4::Overlay,
    picture: &gtk4::Picture,
    mbid: &gtk4::Label,
    artist: &gtk4::Label,
    started: &gtk4::Label,
    portrait_request: &gtk4::Label,
) {
    let picture = picture.clone();
    let mbid = mbid.clone();
    let artist = artist.clone();
    let started = started.clone();
    let portrait_request = portrait_request.clone();
    root.connect_map(move |_| {
        start_fetch(&picture, &mbid, &artist, &started, &portrait_request);
    });
}

fn start_fetch(
    picture: &gtk4::Picture,
    mbid: &gtk4::Label,
    artist: &gtk4::Label,
    started: &gtk4::Label,
    portrait_request: &gtk4::Label,
) {
    let release_group_mbid = mbid.text().to_string();
    if release_group_mbid.is_empty() || started.text() == release_group_mbid {
        return;
    }
    if !super::release_cover_gate::network_allowed() {
        return; // `NET-1a`; `started` stays clear so a later open gate can fetch.
    }
    started.set_text(&release_group_mbid);
    if let Some(result) = test_fetch(&release_group_mbid) {
        apply_fetch_result(
            picture,
            mbid,
            artist,
            portrait_request,
            &release_group_mbid,
            result,
        );
        return;
    }
    let fetch_mbid = release_group_mbid.clone();
    let Ok(receiver) = one_shot_task::spawn("reprise-release-cover", move || {
        reprise_core::cover_download::fetch_release_group_cover(&fetch_mbid)
    }) else {
        return;
    };
    let picture = picture.clone();
    let mbid = mbid.clone();
    let artist = artist.clone();
    let portrait_request = portrait_request.clone();
    gtk4::glib::spawn_future_local(async move {
        if let Ok(result) = receiver.recv().await {
            apply_fetch_result(
                &picture,
                &mbid,
                &artist,
                &portrait_request,
                &release_group_mbid,
                result,
            );
        }
    });
}

fn apply_fetch_result(
    picture: &gtk4::Picture,
    mbid: &gtk4::Label,
    artist: &gtk4::Label,
    portrait_request: &gtk4::Label,
    release_group_mbid: &str,
    result: reprise_core::cover_download::ReleaseGroupCover,
) {
    if mbid.text() != release_group_mbid {
        return;
    }
    match result {
        reprise_core::cover_download::ReleaseGroupCover::Image(path) => {
            picture.set_filename(Some(path));
            picture.set_visible(true);
        }
        reprise_core::cover_download::ReleaseGroupCover::Fallback => {
            if !picture.is_visible() {
                portrait_request.set_text(&artist.text());
            }
        }
    }
}

#[cfg(not(test))]
fn cover_state(release_group_mbid: &str) -> reprise_core::cover_download::CoverState {
    reprise_core::cover_download::release_group_cover_state(release_group_mbid)
}

#[cfg(test)]
fn cover_state(release_group_mbid: &str) -> reprise_core::cover_download::CoverState {
    TEST_COVER_STATE.with(|slot| {
        slot.borrow().as_ref().map_or_else(
            || reprise_core::cover_download::release_group_cover_state(release_group_mbid),
            |resolver| resolver(release_group_mbid),
        )
    })
}

#[cfg(not(test))]
fn test_fetch(
    _release_group_mbid: &str,
) -> Option<reprise_core::cover_download::ReleaseGroupCover> {
    None
}

#[cfg(test)]
type TestFetchResolver =
    std::rc::Rc<dyn Fn(&str) -> reprise_core::cover_download::ReleaseGroupCover>;
#[cfg(test)]
type TestCoverStateResolver = std::rc::Rc<dyn Fn(&str) -> reprise_core::cover_download::CoverState>;

#[cfg(test)]
thread_local! {
    static TEST_FETCH_OBSERVER: std::cell::RefCell<Option<TestFetchResolver>> =
        std::cell::RefCell::new(None);
    static TEST_COVER_STATE: std::cell::RefCell<Option<TestCoverStateResolver>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
fn test_fetch(release_group_mbid: &str) -> Option<reprise_core::cover_download::ReleaseGroupCover> {
    TEST_FETCH_OBSERVER.with(|slot| {
        let observer = slot.borrow().clone();
        observer.map(|observer| observer(release_group_mbid))
    })
}

#[cfg(test)]
pub(in crate::ui) struct CoverOverrideGuard {
    slot: OverrideSlot,
    /// The gate mirror a fetch override opened, to put back on drop.
    previous_gate: Option<bool>,
}

#[cfg(test)]
enum OverrideSlot {
    State,
    Fetch,
}

#[cfg(test)]
impl Drop for CoverOverrideGuard {
    fn drop(&mut self) {
        if let Some(allowed) = self.previous_gate {
            super::release_cover_gate::set_network_allowed(allowed);
        }
        match self.slot {
            OverrideSlot::State => TEST_COVER_STATE.with(|slot| {
                slot.replace(None);
            }),
            OverrideSlot::Fetch => TEST_FETCH_OBSERVER.with(|slot| {
                slot.replace(None);
            }),
        }
    }
}

#[cfg(test)]
pub(in crate::ui) fn override_cover_state(
    resolver: impl Fn(&str) -> reprise_core::cover_download::CoverState + 'static,
) -> CoverOverrideGuard {
    TEST_COVER_STATE.with(|slot| slot.replace(Some(std::rc::Rc::new(resolver))));
    CoverOverrideGuard {
        slot: OverrideSlot::State,
        previous_gate: None,
    }
}

#[cfg(test)]
/// Installs a stand-in for the network fetch. A cell asks the `NET-1a` gate
/// before it fetches, so the override opens that gate for as long as it lives;
/// a test of the gate itself shuts it again after installing.
pub(in crate::ui) fn override_cover_fetch(
    resolver: impl Fn(&str) -> reprise_core::cover_download::ReleaseGroupCover + 'static,
) -> CoverOverrideGuard {
    TEST_FETCH_OBSERVER.with(|slot| slot.replace(Some(std::rc::Rc::new(resolver))));
    let previous_gate = super::release_cover_gate::network_allowed();
    super::release_cover_gate::set_network_allowed(true);
    CoverOverrideGuard {
        slot: OverrideSlot::Fetch,
        previous_gate: Some(previous_gate),
    }
}

#[cfg(test)]
#[path = "release_cover_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "release_cover_gate_tests.rs"]
mod gate_tests;
