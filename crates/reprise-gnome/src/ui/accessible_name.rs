//! The accessible name of a control whose visible text says something else.

use gtk4::prelude::*;

/// Announces `widget` as `name` instead of the text it draws, such as a `×`.
///
/// GTK links a button to the label child it builds for its own text with a
/// labelled-by relation, and a name read through that relation wins over the
/// label property. Setting the property alone leaves the glyph as the name.
pub(crate) fn override_visible_text(widget: &impl IsA<gtk4::Accessible>, name: &str) {
    widget.reset_relation(gtk4::AccessibleRelation::LabelledBy);
    widget.update_property(&[gtk4::accessible::Property::Label(name)]);
}

#[cfg(test)]
#[path = "accessible_name_tests.rs"]
mod tests;
