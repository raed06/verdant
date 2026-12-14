//! Responsive geometry for the weekly garden.
//!
//! The week page shows seven plots in one row when there is room, and falls back to a
//! four-column grid with a centred last row when the window is narrow. The plots keep the
//! same aspect as the visual spike (`200 × 280`) so a week reads the same on every window
//! size.

use iced::Size;

/// Width divided by height for one plot.
pub const PLOT_ASPECT: f32 = 200.0 / 280.0;

/// Smallest comfortable plot width in one row of seven.
pub const MIN_CANVAS_WIDTH: f32 = 112.0;

/// Largest plot width, so a very wide window does not turn plots into posters.
pub const MAX_CANVAS_WIDTH: f32 = 220.0;

/// Height reserved for the weekday/date label above a plot.
pub const LABEL_HEIGHT: f32 = 16.0;

/// Gap between the label and its plot.
pub const LABEL_GAP: f32 = 4.0;

/// Resolved geometry for the week grid.
#[derive(Clone, Debug, PartialEq)]
pub struct GridLayout {
    /// Number of columns in a full row.
    pub columns: usize,
    /// Number of cells in each row, top to bottom. The last row may be shorter.
    pub rows: Vec<usize>,
    /// Size of one plot canvas.
    pub cell: Size,
    /// Gap between plots, horizontally and vertically.
    pub gap: f32,
    /// Total height of the grid, including labels and gaps.
    pub total_height: f32,
}

impl GridLayout {
    /// Chooses the column count and fits the plots into `available`.
    ///
    /// The returned size never exceeds `available`, except when the caller passes a size
    /// smaller than one readable plot; in that case the plots stay at their minimum and the
    /// page clips them rather than shrinking them into noise.
    pub fn compute(available: Size, gap: f32) -> Self {
        let width = available.width.max(1.0);
        let height = available.height.max(1.0);
        let gap = gap.max(0.0);

        let columns = if width >= 7.0 * MIN_CANVAS_WIDTH + 6.0 * gap {
            7
        } else if width >= 4.0 * MIN_CANVAS_WIDTH + 3.0 * gap {
            4
        } else {
            2
        };

        let row_count = 7usize.div_ceil(columns);
        let rows = (0..row_count)
            .map(|row| (7 - row * columns).min(columns))
            .collect::<Vec<_>>();

        let gaps_width = columns.saturating_sub(1) as f32 * gap;
        let mut cell_width = ((width - gaps_width) / columns as f32).min(MAX_CANVAS_WIDTH);
        cell_width = cell_width.max(MIN_CANVAS_WIDTH.min(width));

        let natural_height = cell_width / PLOT_ASPECT;
        let label_and_gap = LABEL_HEIGHT + LABEL_GAP;
        let grid_overhead =
            row_count as f32 * label_and_gap + rows.len().saturating_sub(1) as f32 * gap;
        let available_for_canvas = (height - grid_overhead).max(1.0);
        let max_height = available_for_canvas / row_count as f32;

        let cell_height = natural_height.min(max_height);
        let scale = cell_height / natural_height;
        cell_width *= scale;

        let total_height = row_count as f32 * (label_and_gap + cell_height)
            + rows.len().saturating_sub(1) as f32 * gap;

        Self {
            columns,
            rows,
            cell: Size::new(cell_width, cell_height),
            gap,
            total_height,
        }
    }

    /// Width of a full row.
    pub fn row_width(&self) -> f32 {
        self.columns as f32 * self.cell.width + self.columns.saturating_sub(1) as f32 * self.gap
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_window_uses_seven_columns() {
        let layout = GridLayout::compute(Size::new(1200.0, 600.0), 12.0);

        assert_eq!(layout.columns, 7);
        assert_eq!(layout.rows, vec![7]);
        assert!((layout.cell.width / layout.cell.height - PLOT_ASPECT).abs() < 1e-4);
        assert!(layout.total_height <= 600.0);
        assert!(layout.row_width() <= 1200.0);
    }

    #[test]
    fn narrow_window_falls_back_to_four_columns_with_centred_last_row() {
        let layout = GridLayout::compute(Size::new(760.0, 640.0), 12.0);

        assert_eq!(layout.columns, 4);
        assert_eq!(layout.rows, vec![4, 3]);
        assert!((layout.cell.width / layout.cell.height - PLOT_ASPECT).abs() < 1e-4);
        assert!(layout.total_height <= 640.0);
    }

    #[test]
    fn very_narrow_window_uses_two_columns() {
        let layout = GridLayout::compute(Size::new(460.0, 900.0), 12.0);

        assert_eq!(layout.columns, 2);
        assert_eq!(layout.rows, vec![2, 2, 2, 1]);
    }

    #[test]
    fn height_constrains_the_plot_before_width_does() {
        let short = GridLayout::compute(Size::new(1200.0, 200.0), 12.0);
        let tall = GridLayout::compute(Size::new(1200.0, 900.0), 12.0);

        assert!(short.cell.height < tall.cell.height);
        assert!((short.cell.width / short.cell.height - PLOT_ASPECT).abs() < 1e-4);
        assert!(short.total_height <= 200.0);
    }

    #[test]
    fn degenerate_size_does_not_panic() {
        let layout = GridLayout::compute(Size::new(0.0, 0.0), 12.0);

        assert!(layout.cell.width > 0.0);
        assert!(layout.cell.height > 0.0);
        assert_eq!(layout.rows.iter().sum::<usize>(), 7);
    }
}
