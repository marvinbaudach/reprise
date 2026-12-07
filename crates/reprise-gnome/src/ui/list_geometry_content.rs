use crate::ui::list_geometry::RowHeight;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) enum ContentHeight {
    Known(f64),
    Unknown,
}

impl ContentHeight {
    /// GTK refuses any range shorter than its page and keeps the old one
    /// (`gtk_adjustment_configure`: `lower + page_size <= upper`), so content
    /// that does not fill the viewport still needs a range as tall as it.
    pub(in crate::ui) fn at_least(self, floor: f64) -> Self {
        match self {
            Self::Known(height) => Self::Known(height.max(floor)),
            Self::Unknown => Self::Unknown,
        }
    }
}

pub(in crate::ui) fn content_height(
    n_rows: usize,
    n_sections: usize,
    row_height: RowHeight,
    section_header_height: Option<RowHeight>,
) -> ContentHeight {
    if n_sections == 0 {
        return ContentHeight::Known(rows_content_height(n_rows, row_height));
    }
    section_header_height.map_or(ContentHeight::Unknown, |header| {
        ContentHeight::Known(sectioned_content_height(
            n_rows, n_sections, row_height, header,
        ))
    })
}

pub(in crate::ui) fn rows_content_height(n_rows: usize, row_height: RowHeight) -> f64 {
    n_rows as f64 * row_height.pixels()
}

pub(in crate::ui) fn sectioned_content_height(
    n_rows: usize,
    n_sections: usize,
    row_height: RowHeight,
    header: RowHeight,
) -> f64 {
    (n_sections as f64).mul_add(header.pixels(), rows_content_height(n_rows, row_height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_shorter_than_the_floor_is_raised_to_it() {
        assert_eq!(
            ContentHeight::Known(180.0).at_least(563.0),
            ContentHeight::Known(563.0)
        );
    }

    #[test]
    fn content_taller_than_the_floor_and_unknown_content_are_left_alone() {
        assert_eq!(
            ContentHeight::Known(3_400.0).at_least(563.0),
            ContentHeight::Known(3_400.0)
        );
        assert_eq!(
            ContentHeight::Unknown.at_least(563.0),
            ContentHeight::Unknown
        );
    }
}
