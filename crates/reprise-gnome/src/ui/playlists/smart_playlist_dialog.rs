//! The smart playlist editor (NAV-22): one dialog that creates a smart
//! playlist or edits one. The form's rules live in
//! `reprise_view::smart_playlist`; this module only holds the widgets and reads
//! them back on every change, so there is no second copy of the form to drift.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use reprise_core::db::Db;
use reprise_core::library::playlists::{self, SmartPlaylist};
use reprise_core::library::smart_rules::{
    FieldKind, RuleField, RuleValue, SmartDefinition, MAX_SMART_LIMIT, SMART_SORT_FIELDS,
};
use reprise_core::time::{self, TimeZone};
use reprise_core::CoreError;
use reprise_view::smart_playlist::{Draft, RuleInput};

use crate::ui::strings;
use crate::ui::transient_focus::TransientFocusGuard;

const DIALOG_WIDTH: i32 = 640;
const DIALOG_MARGIN: i32 = 16;
const SPACING: i32 = 12;
const ROW_SPACING: i32 = 6;
const RATING_CHOICES: u32 = 6;
const DEFAULT_SORT_FIELD: &str = "artist";
const DEFAULT_LIMIT: f64 = 50.0;

struct RuleRow {
    row: gtk4::ListBoxRow,
    field: gtk4::DropDown,
    op: gtk4::DropDown,
    entry: gtk4::Entry,
    rating: gtk4::DropDown,
    remove: gtk4::Button,
    loaded: Option<(RuleField, RuleValue)>,
}

struct RuleEditor {
    list: gtk4::ListBox,
    rows: RefCell<Vec<Rc<RuleRow>>>,
    add: gtk4::Button,
    empty_hint: gtk4::Label,
    sort: adw::ComboRow,
    order: adw::ComboRow,
    limit_switch: adw::SwitchRow,
    limit: adw::SpinRow,
}

struct Form {
    name: adw::EntryRow,
    /// `None` when the stored definition has no typed form: the playlist can
    /// then only be renamed.
    editor: Option<RuleEditor>,
    save: gtk4::Button,
    error: gtk4::Label,
    zone: TimeZone,
    today: String,
}

fn selected_field(dropdown: &gtk4::DropDown) -> RuleField {
    RuleField::ALL
        .get(dropdown.selected() as usize)
        .copied()
        .unwrap_or(RuleField::Title)
}

fn string_list<S: AsRef<str>>(items: impl IntoIterator<Item = S>) -> gtk4::StringList {
    let list = gtk4::StringList::new(&[]);
    for item in items {
        list.append(item.as_ref());
    }
    list
}

fn operator_list(field: RuleField) -> gtk4::StringList {
    string_list(
        field
            .operators()
            .iter()
            .map(|&op| strings::smart_operator(field, op)),
    )
}

fn named(widget: &impl IsA<gtk4::Accessible>, name: &str) {
    widget.update_property(&[gtk4::accessible::Property::Label(name)]);
}

impl RuleRow {
    fn read(&self) -> RuleInput {
        let field = selected_field(&self.field);
        let op = field
            .operators()
            .get(self.op.selected() as usize)
            .copied()
            .unwrap_or(field.operators()[0]);
        let text = if field.kind() == FieldKind::Rating {
            self.rating.selected().to_string()
        } else {
            self.entry.text().to_string()
        };
        let stored = self
            .loaded
            .as_ref()
            .filter(|(loaded, _)| *loaded == field)
            .map(|(_, value)| value.clone());
        RuleInput {
            field,
            op,
            text,
            stored,
        }
    }

    /// Puts `input`'s value into the widget its field uses.
    fn show_value(&self, input: &RuleInput) {
        let kind = input.field.kind();
        if kind == FieldKind::Rating {
            self.rating.set_selected(input.text.parse().unwrap_or(0));
        } else {
            self.entry.set_text(&input.text);
        }
        let hint = match kind {
            FieldKind::Date => Some(strings::text(strings::SMART_PLAYLIST_DATE_HINT)),
            FieldKind::Duration => Some(strings::text(strings::SMART_PLAYLIST_DURATION_HINT)),
            FieldKind::Text | FieldKind::Number | FieldKind::Rating => None,
        };
        self.entry.set_placeholder_text(hint.as_deref());
    }

    fn sync_value_visibility(&self) {
        let input = self.read();
        let takes_value = input.op.takes_value();
        let rating = input.field.kind() == FieldKind::Rating;
        self.rating.set_visible(takes_value && rating);
        self.entry.set_visible(takes_value && !rating);
    }
}

impl Form {
    fn rows(&self) -> Vec<Rc<RuleRow>> {
        // Cloned out so that no borrow is held while widgets emit signals.
        self.editor
            .as_ref()
            .map_or_else(Vec::new, |editor| editor.rows.borrow().clone())
    }

    fn draft(&self, editor: &RuleEditor) -> Draft {
        let sort_field = SMART_SORT_FIELDS
            .get(editor.sort.selected() as usize)
            .copied()
            .unwrap_or(DEFAULT_SORT_FIELD);
        Draft {
            name: self.name.text().to_string(),
            rules: self.rows().iter().map(|row| row.read()).collect(),
            sort_field,
            descending: editor.order.selected() == 1,
            limit: editor
                .limit_switch
                .is_active()
                .then(|| editor.limit.value() as u32),
        }
    }

    /// What Save would store, or `None` while the form is not complete. The
    /// inner `None` keeps the stored rules.
    fn result(&self) -> Option<(String, Option<SmartDefinition>)> {
        match &self.editor {
            Some(editor) => {
                let (name, definition) = self.draft(editor).validate(&self.zone).ok()?;
                Some((name, Some(definition)))
            }
            None => {
                let name = self.name.text().trim().to_string();
                (!name.is_empty()).then_some((name, None))
            }
        }
    }

    fn refresh(&self) {
        for row in self.rows() {
            let input = row.read();
            let invalid = !input.text.trim().is_empty() && input.to_rule(&self.zone).is_none();
            if invalid {
                row.entry.add_css_class("error");
                row.entry.update_state(&[gtk4::accessible::State::Invalid(
                    gtk4::AccessibleInvalidState::True,
                )]);
            } else {
                row.entry.remove_css_class("error");
                row.entry.reset_state(gtk4::AccessibleState::Invalid);
            }
        }
        if let Some(editor) = &self.editor {
            let empty = editor.rows.borrow().is_empty();
            editor.list.set_visible(!empty);
            editor.empty_hint.set_visible(empty);
            editor.limit.set_sensitive(editor.limit_switch.is_active());
        }
        self.error.set_visible(false);
        self.save.set_sensitive(self.result().is_some());
    }

    fn show_error(&self, message: &str) {
        self.error.set_label(&strings::text(message));
        self.error.set_visible(true);
    }
}

fn on_change(form: &Rc<Form>) -> impl Fn() + Clone + 'static {
    let form: Weak<Form> = Rc::downgrade(form);
    move || {
        if let Some(form) = form.upgrade() {
            form.refresh();
        }
    }
}

fn add_rule(form: &Rc<Form>, input: &RuleInput, loaded: Option<RuleValue>) -> Option<Rc<RuleRow>> {
    let editor = form.editor.as_ref()?;
    let field = gtk4::DropDown::builder()
        .model(&string_list(
            RuleField::ALL.into_iter().map(strings::smart_field),
        ))
        .build();
    named(&field, &strings::text(strings::SMART_PLAYLIST_RULE_FIELD));
    let position = RuleField::ALL
        .iter()
        .position(|&candidate| candidate == input.field)
        .unwrap_or(0);
    field.set_selected(position as u32);
    let op = gtk4::DropDown::builder()
        .model(&operator_list(input.field))
        .build();
    named(&op, &strings::text(strings::SMART_PLAYLIST_RULE_CONDITION));
    let position = input
        .field
        .operators()
        .iter()
        .position(|&candidate| candidate == input.op)
        .unwrap_or(0);
    op.set_selected(position as u32);
    let entry = gtk4::Entry::builder().hexpand(true).build();
    named(&entry, &strings::text(strings::SMART_PLAYLIST_RULE_VALUE));
    let rating = gtk4::DropDown::builder()
        .model(&string_list((0..RATING_CHOICES).map(strings::smart_rating)))
        .hexpand(true)
        .build();
    named(&rating, &strings::text(strings::SMART_PLAYLIST_RULE_VALUE));
    let remove = gtk4::Button::from_icon_name("list-remove-symbolic");
    remove.add_css_class("flat");
    let remove_name = strings::text(strings::SMART_PLAYLIST_REMOVE_RULE);
    remove.set_tooltip_text(Some(&remove_name));
    named(&remove, &remove_name);

    let content = gtk4::Box::new(gtk4::Orientation::Horizontal, ROW_SPACING);
    content.set_margin_top(ROW_SPACING);
    content.set_margin_bottom(ROW_SPACING);
    content.set_margin_start(ROW_SPACING);
    content.set_margin_end(ROW_SPACING);
    content.append(&field);
    content.append(&op);
    content.append(&entry);
    content.append(&rating);
    // Keeps the remove button at the row's end when no value is shown.
    let filler = gtk4::Box::new(gtk4::Orientation::Horizontal, 0);
    filler.set_hexpand(true);
    content.append(&filler);
    content.append(&remove);
    let row = gtk4::ListBoxRow::builder()
        .child(&content)
        .activatable(false)
        .selectable(false)
        .focusable(false)
        .build();

    let rule = Rc::new(RuleRow {
        row,
        field,
        op,
        entry,
        rating,
        remove,
        loaded: loaded.map(|value| (input.field, value)),
    });
    rule.show_value(input);
    rule.sync_value_visibility();
    filler.set_visible(!input.op.takes_value());
    editor.list.append(&rule.row);
    editor.rows.borrow_mut().push(rule.clone());
    wire_rule(form, &rule, &filler);
    Some(rule)
}

fn wire_rule(form: &Rc<Form>, rule: &Rc<RuleRow>, filler: &gtk4::Box) {
    let weak_rule = Rc::downgrade(rule);
    let weak_form = Rc::downgrade(form);
    let filler = filler.downgrade();
    let sync = move || {
        let (Some(rule), Some(filler)) = (weak_rule.upgrade(), filler.upgrade()) else {
            return;
        };
        rule.sync_value_visibility();
        filler.set_visible(!rule.read().op.takes_value());
    };
    {
        let weak_rule = Rc::downgrade(rule);
        let weak_form = weak_form.clone();
        let sync = sync.clone();
        rule.field.connect_selected_notify(move |dropdown| {
            let (Some(rule), Some(form)) = (weak_rule.upgrade(), weak_form.upgrade()) else {
                return;
            };
            let field = selected_field(dropdown);
            rule.op.set_model(Some(&operator_list(field)));
            rule.op.set_selected(0);
            rule.show_value(&RuleInput::new(field, &form.today));
            sync();
            form.refresh();
        });
    }
    let changed = on_change(form);
    {
        let changed = changed.clone();
        rule.op.connect_selected_notify(move |_| {
            sync();
            changed();
        });
    }
    {
        let changed = changed.clone();
        rule.entry.connect_changed(move |_| changed());
    }
    {
        let changed = changed.clone();
        rule.rating.connect_selected_notify(move |_| changed());
    }
    {
        let weak_form = weak_form.clone();
        rule.entry.connect_activate(move |_| {
            if let Some(form) = weak_form.upgrade() {
                form.save.emit_clicked();
            }
        });
    }
    let weak_rule = Rc::downgrade(rule);
    rule.remove.connect_clicked(move |_| {
        let (Some(rule), Some(form)) = (weak_rule.upgrade(), weak_form.upgrade()) else {
            return;
        };
        let Some(editor) = &form.editor else {
            return;
        };
        editor
            .rows
            .borrow_mut()
            .retain(|candidate| !Rc::ptr_eq(candidate, &rule));
        // Move focus first: it must not die with the row.
        editor.add.grab_focus();
        editor.list.remove(&rule.row);
        form.refresh();
    });
}

fn boxed_list() -> gtk4::ListBox {
    let list = gtk4::ListBox::new();
    list.add_css_class("boxed-list");
    list.set_selection_mode(gtk4::SelectionMode::None);
    list
}

fn hint_label(text: &str) -> gtk4::Label {
    let label = gtk4::Label::new(Some(&strings::text(text)));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

fn build_editor(content: &gtk4::Box, definition: Option<&SmartDefinition>) -> RuleEditor {
    let heading = hint_label(strings::SMART_PLAYLIST_RULES);
    heading.add_css_class("heading");
    content.append(&heading);
    let list = boxed_list();
    content.append(&list);
    let empty_hint = hint_label(strings::SMART_PLAYLIST_NO_RULES);
    empty_hint.add_css_class("dim-label");
    content.append(&empty_hint);
    let add = gtk4::Button::with_label(&strings::text(strings::SMART_PLAYLIST_ADD_RULE));
    add.set_halign(gtk4::Align::Start);
    content.append(&add);

    let sort_field = definition.map_or(DEFAULT_SORT_FIELD, |definition| definition.sort_field);
    let sort = crate::ui::rows::combo_row()
        .title(strings::text(strings::SMART_PLAYLIST_SORT))
        .model(&string_list(
            SMART_SORT_FIELDS.into_iter().map(strings::smart_sort_field),
        ))
        .selected(
            SMART_SORT_FIELDS
                .iter()
                .position(|&field| field == sort_field)
                .unwrap_or(0) as u32,
        )
        .build();
    let order = crate::ui::rows::combo_row()
        .title(strings::text(strings::SMART_PLAYLIST_ORDER))
        .model(&string_list([
            strings::text(strings::SMART_PLAYLIST_ASCENDING),
            strings::text(strings::SMART_PLAYLIST_DESCENDING),
        ]))
        .selected(u32::from(
            definition.is_some_and(|definition| definition.descending),
        ))
        .build();
    let limit_value = definition.and_then(|definition| definition.limit);
    let limit_switch = crate::ui::rows::switch_row()
        .title(strings::text(strings::SMART_PLAYLIST_LIMIT))
        .active(limit_value.is_some())
        .build();
    let limit = adw::SpinRow::with_range(1.0, f64::from(MAX_SMART_LIMIT), 1.0);
    limit.set_use_markup(false);
    limit.set_title(&strings::text(strings::SMART_PLAYLIST_MAX_TRACKS));
    limit.set_value(limit_value.map_or(DEFAULT_LIMIT, f64::from));
    let options = boxed_list();
    options.append(&sort);
    options.append(&order);
    options.append(&limit_switch);
    options.append(&limit);
    content.append(&options);

    RuleEditor {
        list,
        rows: RefCell::new(Vec::new()),
        add,
        empty_hint,
        sort,
        order,
        limit_switch,
        limit,
    }
}

/// Stores the form. `Ok(None)` means the row is no longer what was edited.
fn store(
    conn: &Db,
    original: Option<&SmartPlaylist>,
    name: &str,
    definition: Option<&SmartDefinition>,
) -> Result<Option<i64>, CoreError> {
    match (original, definition) {
        (Some(original), definition) => {
            Ok(playlists::update_smart(conn, original, name, definition)?.then_some(original.id))
        }
        (None, Some(definition)) => playlists::create_smart(
            conn,
            name,
            &definition.rules_json(),
            definition.sort_field,
            definition.sort_dir(),
            definition.limit.map(i64::from),
        )
        .map(Some)
        .map_err(CoreError::from),
        (None, None) => Ok(None),
    }
}

/// Shows the editor over `parent`: empty for a new smart playlist, or filled
/// with `original`. `on_saved` receives the stored row's id and name.
pub(in crate::ui) fn present(
    parent: &impl IsA<gtk4::Widget>,
    conn: Rc<Db>,
    original: Option<SmartPlaylist>,
    on_saved: impl Fn(i64, &str) + 'static,
) -> adw::Dialog {
    let zone = time::system_zone();
    let definition = original.as_ref().and_then(|row| {
        SmartDefinition::from_stored(
            &row.rules_json,
            &row.sort_field,
            &row.sort_dir,
            row.limit_count,
        )
    });
    let name = crate::ui::rows::entry_row()
        .title(strings::text(strings::SMART_PLAYLIST_NAME))
        .text(
            original
                .as_ref()
                .map_or("", |original| original.name.as_str()),
        )
        .build();
    let content = gtk4::Box::new(gtk4::Orientation::Vertical, SPACING);
    content.set_margin_top(DIALOG_MARGIN);
    content.set_margin_bottom(DIALOG_MARGIN);
    content.set_margin_start(DIALOG_MARGIN);
    content.set_margin_end(DIALOG_MARGIN);
    let name_list = boxed_list();
    name_list.append(&name);
    content.append(&name_list);

    let supported = original.is_none() || definition.is_some();
    let editor = supported.then(|| build_editor(&content, definition.as_ref()));
    if !supported {
        content.append(&hint_label(strings::SMART_PLAYLIST_UNSUPPORTED));
    }
    let error = gtk4::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .accessible_role(gtk4::AccessibleRole::Alert)
        .build();
    error.add_css_class("error");
    content.append(&error);

    let cancel = gtk4::Button::with_label(&strings::text(strings::CANCEL));
    let save = gtk4::Button::with_label(&strings::text(if original.is_some() {
        strings::TAG_SAVE
    } else {
        strings::CREATE
    }));
    save.add_css_class("suggested-action");
    let buttons = gtk4::Box::new(gtk4::Orientation::Horizontal, ROW_SPACING);
    buttons.set_halign(gtk4::Align::End);
    buttons.set_margin_top(ROW_SPACING);
    buttons.set_margin_bottom(DIALOG_MARGIN);
    buttons.set_margin_end(DIALOG_MARGIN);
    buttons.append(&cancel);
    buttons.append(&save);

    let scroller = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&content)
        .build();
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&adw::WindowTitle::new(
        &strings::text(if original.is_some() {
            strings::EDIT_SMART_PLAYLIST_HEADING
        } else {
            strings::NEW_SMART_PLAYLIST
        }),
        "",
    )));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    toolbar.add_bottom_bar(&buttons);
    let dialog = adw::Dialog::builder()
        .child(&toolbar)
        .content_width(DIALOG_WIDTH)
        .build();

    let form = Rc::new(Form {
        name,
        editor,
        save: save.clone(),
        error,
        zone,
        today: time::date_key(time::local_today()),
    });
    wire_form(&form);
    match (&definition, original.is_some()) {
        (Some(definition), _) => {
            let draft = Draft::from_definition("", definition, &form.zone);
            for input in draft.rules {
                add_rule(&form, &input, input.stored.clone());
            }
        }
        (None, false) => {
            add_rule(&form, &RuleInput::new(RuleField::Genre, &form.today), None);
        }
        (None, true) => {}
    }
    form.refresh();

    {
        let dialog = dialog.downgrade();
        cancel.connect_clicked(move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        });
    }
    {
        let dialog = dialog.downgrade();
        let form = Rc::downgrade(&form);
        save.connect_clicked(move |_| {
            let Some(form) = form.upgrade() else {
                return;
            };
            let Some((name, definition)) = form.result() else {
                return;
            };
            match store(&conn, original.as_ref(), &name, definition.as_ref()) {
                Ok(Some(id)) => {
                    on_saved(id, &name);
                    if let Some(dialog) = dialog.upgrade() {
                        dialog.close();
                    }
                }
                Ok(None) => form.show_error(strings::SMART_PLAYLIST_STALE),
                Err(error) => {
                    tracing::error!(%error, "could not save smart playlist");
                    form.show_error(strings::SMART_PLAYLIST_SAVE_FAILED);
                }
            }
        });
    }
    // The dialog keeps the form alive; every other holder is weak.
    let keep = form.clone();
    dialog.connect_closed(move |_| {
        let _ = &keep;
    });
    // Focus restore stays with the sidebar, whose rows are rebuilt on save.
    TransientFocusGuard::capture(parent).close_on_control_w(&dialog);
    dialog.set_focus(Some(&form.name));
    dialog.present(Some(parent));
    dialog
}

fn wire_form(form: &Rc<Form>) {
    let changed = on_change(form);
    {
        let changed = changed.clone();
        form.name.connect_changed(move |_| changed());
    }
    {
        let form_weak = Rc::downgrade(form);
        form.name.connect_entry_activated(move |_| {
            if let Some(form) = form_weak.upgrade() {
                form.save.emit_clicked();
            }
        });
    }
    let Some(editor) = &form.editor else {
        return;
    };
    {
        let changed = changed.clone();
        editor
            .limit_switch
            .connect_active_notify(move |_| changed());
    }
    {
        let changed = changed.clone();
        editor.limit.connect_value_notify(move |_| changed());
    }
    let form_weak = Rc::downgrade(form);
    editor.add.connect_clicked(move |_| {
        let Some(form) = form_weak.upgrade() else {
            return;
        };
        let input = RuleInput::new(RuleField::Genre, &form.today);
        if let Some(rule) = add_rule(&form, &input, None) {
            rule.field.grab_focus();
        }
        form.refresh();
    });
}

#[cfg(test)]
#[path = "smart_playlist_dialog_display_tests.rs"]
pub(in crate::ui) mod display_tests;
