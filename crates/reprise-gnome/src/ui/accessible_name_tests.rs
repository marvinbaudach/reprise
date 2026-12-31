use gtk4::prelude::*;
use reprise_view::filter_chip::{ChipLead, ChipRemoveLabel, FilterChipModel};

use crate::ui::filter_bar_chip::{build_chip, child_with_css_class, CHIP_REMOVE_CSS_CLASS};
use crate::ui::test_accessible_label::{accessible_label_mismatch, has_labelled_by_relation};

fn assert_announced_as(widget: &impl IsA<gtk4::Accessible>, name: &str) {
    assert_eq!(accessible_label_mismatch(widget, name), None);
    assert!(
        !has_labelled_by_relation(widget),
        "{name:?} must not lose to the glyph through a labelled-by relation"
    );
}

/// `FIL-1d`: the × names what it removes, not the glyph it draws.
#[test]
#[ignore = "requires a display; run via xvfb-run"]
fn fil_1d_the_remove_button_is_announced_by_its_full_name() {
    let _main_context = crate::ui::test_main_context::lock_main_context();
    gtk4::init().unwrap();
    let chip = build_chip(
        &FilterChipModel {
            lead: ChipLead::Search,
            value: "falling".into(),
            accessible_remove_label: ChipRemoveLabel::Resolved("Remove search: falling".into()),
        },
        || {},
    );
    let remove = child_with_css_class(&chip, CHIP_REMOVE_CSS_CLASS).expect("the chip has a ×");
    assert_announced_as(&remove, "Remove search: falling");
}
