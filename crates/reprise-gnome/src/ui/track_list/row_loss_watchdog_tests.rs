use super::{row_widget_counts_from_observations, RowWidgetCounts};

#[test]
fn zero_height_rows_are_present_but_not_allocated() {
    let observations = std::iter::repeat_n(("row", 0), 206);

    assert_eq!(
        row_widget_counts_from_observations(observations),
        RowWidgetCounts {
            present: 206,
            allocated: 0,
        }
    );
}

#[test]
fn row_loss_filename_uses_the_fixed_width_zoned_stamp() {
    let at = reprise_core::time::Timestamp::from_second(1_786_103_340).unwrap_or_default();
    let stamp = reprise_core::time::local_file_stamp(&reprise_core::time::UTC, at);

    assert_eq!(
        format!("row-loss-{stamp}.log"),
        "row-loss-20260807-114900.log"
    );
}

#[test]
fn an_allocated_row_ends_the_healthy_probe() {
    let observations = [("box", 0), ("row", 0), ("row", 53), ("row", 0)];

    assert_eq!(
        row_widget_counts_from_observations(observations),
        RowWidgetCounts {
            present: 2,
            allocated: 1,
        }
    );
}

#[test]
fn the_dump_directory_hangs_below_the_isolated_data_root() {
    assert!(reprise_core::data_root::is_isolated());
    let root = reprise_core::data_root::user_data_root().expect("an isolated data root");

    assert_eq!(
        super::diagnostics_directory(),
        root.join("reprise/diagnostics")
    );
}
