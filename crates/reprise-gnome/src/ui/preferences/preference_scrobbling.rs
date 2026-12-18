//! Shared Scrobbling entry and provider detail page.

use std::rc::Rc;

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::ui::scrobble_runtime::ScrobbleRuntime;
use crate::ui::strings;

use super::PreferencesContext;

pub(in crate::ui) struct ScrobblingSurface {
    pub(in crate::ui) entry: adw::ActionRow,
    pub(in crate::ui) open: gtk4::Button,
    pub(in crate::ui) page: adw::NavigationPage,
}

pub(in crate::ui) fn scrobbling_summary(listenbrainz: bool) -> String {
    let message = if listenbrainz {
        strings::SCROBBLING_LISTENBRAINZ_ENABLED
    } else {
        strings::SCROBBLING_CONNECT_SERVICES
    };
    strings::text(message)
}

pub(in crate::ui) fn build_surface(
    listenbrainz: &adw::ExpanderRow,
    summary: &str,
) -> ScrobblingSurface {
    let entry = crate::ui::rows::action_row()
        .title(strings::text(strings::SCROBBLING))
        .subtitle(summary)
        .activatable(true)
        .build();
    let open = gtk4::Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text(strings::text(strings::SCROBBLING_OPEN_SETTINGS))
        .valign(gtk4::Align::Center)
        .css_classes(["flat"])
        .build();
    open.update_property(&[gtk4::accessible::Property::Label(&strings::text(
        strings::SCROBBLING_OPEN_SETTINGS,
    ))]);
    entry.add_suffix(&open);
    entry.set_activatable_widget(Some(&open));

    let group = adw::PreferencesGroup::new();
    group.add(listenbrainz);
    let detail = adw::PreferencesPage::new();
    detail.add(&group);
    let header = adw::HeaderBar::new();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&detail));
    let page = adw::NavigationPage::new(&toolbar, &strings::text(strings::SCROBBLING));

    ScrobblingSurface { entry, open, page }
}

pub(in crate::ui) fn present_scrobbling(
    parent: &impl IsA<gtk4::Widget>,
    page: &adw::NavigationPage,
) {
    let Some(navigation) = parent
        .ancestor(adw::NavigationView::static_type())
        .and_downcast::<adw::NavigationView>()
    else {
        tracing::warn!("scrobbling entry activated outside the preferences navigation");
        return;
    };
    navigation.push(page);
}

pub(in crate::ui) fn build(context: &Rc<PreferencesContext>) -> adw::ActionRow {
    let listenbrainz = context.build_listenbrainz_row();
    let summary = scrobbling_summary(context.listenbrainz.is_active());
    let surface = build_surface(&listenbrainz, &summary);
    let page = surface.page.clone();
    surface
        .open
        .connect_clicked(move |button| present_scrobbling(button, &page));
    subscribe_summary(&context.listenbrainz, context, &surface.entry);
    surface.entry
}

fn subscribe_summary(
    runtime: &Rc<ScrobbleRuntime>,
    context: &Rc<PreferencesContext>,
    entry: &adw::ActionRow,
) {
    let context = Rc::downgrade(context);
    let entry = entry.downgrade();
    runtime.subscribe(Rc::new(move |_| {
        let (Some(context), Some(entry)) = (context.upgrade(), entry.upgrade()) else {
            return;
        };
        let summary = scrobbling_summary(context.listenbrainz.is_active());
        entry.set_subtitle(&summary);
    }));
}

#[cfg(test)]
mod tests {
    use libadwaita as adw;

    use super::*;

    #[test]
    fn scrobbling_entry_summarizes_whether_listenbrainz_is_enabled() {
        assert_eq!(scrobbling_summary(false), "Connect ListenBrainz");
        assert_eq!(scrobbling_summary(true), "ListenBrainz enabled");
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn set_6c_scrobbling_detail_offers_listenbrainz_alone() {
        gtk4::init().unwrap();
        let listenbrainz = crate::ui::rows::expander_row()
            .title("ListenBrainz")
            .show_enable_switch(true)
            .enable_expansion(true)
            .build();

        let surface = build_surface(&listenbrainz, "ListenBrainz enabled");

        assert_eq!(surface.entry.type_(), adw::ActionRow::static_type());
        assert_eq!(surface.entry.title(), "Scrobbling");
        assert_eq!(
            surface.open.tooltip_text().as_deref(),
            Some("Open Scrobbling Settings")
        );
        assert_eq!(surface.page.title(), "Scrobbling");
        assert!(listenbrainz.is_ancestor(&surface.page));
        assert!(listenbrainz.enables_expansion());
    }

    #[test]
    #[ignore = "requires a display; run via xvfb-run"]
    fn set_10_scrobbling_detail_stays_inside_preferences_navigation() {
        gtk4::init().unwrap();
        let listenbrainz = crate::ui::rows::expander_row()
            .title("ListenBrainz")
            .build();
        let surface = build_surface(&listenbrainz, "Not connected");
        let group = adw::PreferencesGroup::new();
        group.add(&surface.entry);
        let root_content = adw::PreferencesPage::new();
        root_content.add(&group);
        let root = adw::NavigationPage::new(&root_content, "Plugins");
        let navigation = adw::NavigationView::new();
        navigation.add(&root);

        present_scrobbling(&surface.entry, &surface.page);

        assert_eq!(navigation.visible_page().as_ref(), Some(&surface.page));
        assert!(navigation.pop());
        assert_eq!(navigation.visible_page().as_ref(), Some(&root));
    }
}
