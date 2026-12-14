//! Plot geometry for the weekly garden.
//!
//! Seven plots in a row on wide screens, a 2×4 grid on narrow ones. Plot height is capped
//! at 1.35× its width so a plot never becomes a tall, empty strip; the remaining vertical
//! space is left as calm margin.

/// One plot rectangle in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlotRect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// Day labels, Monday first.
pub const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const PADDING: f32 = 28.0;
const GAP: f32 = 14.0;
const ASPECT: f32 = 1.35;

/// Returns the seven plot rectangles for the given canvas size.
///
/// The layout switches from one row to two rows below 900 px. The last row is centred
/// horizontally when it has fewer than four plots.
pub fn week_plots(width: f32, height: f32) -> Vec<PlotRect> {
    let columns = if width >= 900.0 { 7 } else { 4 };
    let rows = 7_usize.div_ceil(columns);

    let available_w = (width - PADDING * 2.0 - GAP * (columns - 1) as f32).max(1.0);
    let available_h = (height - PADDING * 2.0 - GAP * (rows - 1) as f32).max(1.0);

    let cell_w = available_w / columns as f32;
    let cell_h = available_h / rows as f32;

    let plot_w = cell_w;
    let plot_h = cell_h.min(plot_w * ASPECT);

    let mut plots = Vec::with_capacity(7);

    for index in 0..7 {
        let row = index / columns;
        let column = index % columns;
        let in_row = (7 - row * columns).min(columns);

        let row_w = in_row as f32 * plot_w + (in_row.saturating_sub(1)) as f32 * GAP;
        let start_x = PADDING + (width - PADDING * 2.0 - row_w) / 2.0;

        plots.push(PlotRect {
            x: start_x + column as f32 * (plot_w + GAP),
            y: PADDING + row as f32 * (cell_h + GAP) + (cell_h - plot_h) / 2.0,
            w: plot_w,
            h: plot_h,
        });
    }

    plots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_layout_is_one_row() {
        let plots = week_plots(1280.0, 800.0);
        assert_eq!(plots.len(), 7);
        assert!(plots.iter().all(|p| (p.y - plots[0].y).abs() < 0.01));
        assert!(plots.windows(2).all(|w| w[0].x < w[1].x));
    }

    #[test]
    fn narrow_layout_is_two_rows() {
        let plots = week_plots(700.0, 800.0);
        assert_eq!(plots.len(), 7);
        assert!((plots[4].y - plots[0].y).abs() > 1.0);
    }

    #[test]
    fn plots_stay_inside_the_canvas() {
        for (w, h) in [(1280.0, 800.0), (700.0, 900.0), (500.0, 600.0)] {
            for plot in week_plots(w, h) {
                assert!(plot.x >= 0.0 && plot.y >= 0.0);
                assert!(plot.x + plot.w <= w + 0.01);
                assert!(plot.y + plot.h <= h + 0.01);
            }
        }
    }
}
