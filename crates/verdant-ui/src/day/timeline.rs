//! Vertical geometry for the day timeline.
//!
//! All positions are minutes since local midnight. The mapping is pure and independent of
//! iced so the page can be tested without a renderer, and so a future zoom control only has
//! to change one number.

/// Minutes in a full day.
pub const MINUTES_PER_DAY: u16 = 1440;

/// Snap step for a dragged block.
pub const SNAP_MINUTES: u16 = 15;

/// Default height of one hour in the timeline.
pub const DEFAULT_HOUR_HEIGHT: f32 = 52.0;

/// Lowest zoom level. Below this the hour labels collide.
pub const MIN_HOUR_HEIGHT: f32 = 32.0;

/// Highest zoom level.
pub const MAX_HOUR_HEIGHT: f32 = 96.0;

/// Zoom stops in pixels per hour, from the tightest to the widest.
pub const ZOOM_STOPS: [f32; 12] = [
    32.0, 36.0, 40.0, 44.0, 48.0, 52.0, 58.0, 64.0, 72.0, 80.0, 88.0, 96.0,
];

/// Returns the next zoom stop above or below `hour_height`.
///
/// `direction` is positive to widen the timeline and negative to tighten it. The result is
/// clamped to [`MIN_HOUR_HEIGHT`] and [`MAX_HOUR_HEIGHT`], so repeated calls stop at the ends.
pub fn next_zoom(hour_height: f32, direction: i8) -> f32 {
    if direction > 0 {
        ZOOM_STOPS
            .iter()
            .copied()
            .find(|stop| *stop > hour_height)
            .unwrap_or(MAX_HOUR_HEIGHT)
    } else if direction < 0 {
        ZOOM_STOPS
            .iter()
            .rev()
            .copied()
            .find(|stop| *stop < hour_height)
            .unwrap_or(MIN_HOUR_HEIGHT)
    } else {
        hour_height.clamp(MIN_HOUR_HEIGHT, MAX_HOUR_HEIGHT)
    }
}

/// Width of the hour-label column.
pub const AXIS_WIDTH: f32 = 56.0;

/// Width of the docked drawer at a wide window.
pub const DRAWER_WIDTH: f32 = 336.0;

/// Resolved vertical geometry for one day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelineLayout {
    hour_height: f32,
}

impl Default for TimelineLayout {
    fn default() -> Self {
        Self::new(DEFAULT_HOUR_HEIGHT)
    }
}

impl TimelineLayout {
    /// Creates a layout, clamping the zoom to the supported range.
    pub fn new(hour_height: f32) -> Self {
        Self {
            hour_height: hour_height.clamp(MIN_HOUR_HEIGHT, MAX_HOUR_HEIGHT),
        }
    }

    /// Height of one hour, in logical pixels.
    pub const fn hour_height(self) -> f32 {
        self.hour_height
    }

    /// Height of the entire 00:00–24:00 axis.
    pub fn height(self) -> f32 {
        f32::from(MINUTES_PER_DAY) / 60.0 * self.hour_height
    }

    /// Vertical offset of a minute, clamped to the day.
    pub fn y(self, minute: u16) -> f32 {
        f32::from(minute.min(MINUTES_PER_DAY)) / 60.0 * self.hour_height
    }

    /// Height of a block, never negative.
    ///
    /// A block that crosses midnight is clamped to the end of the day here; splitting it is
    /// the application layer's job.
    pub fn block_height(self, start: u16, end: u16) -> f32 {
        let start = start.min(MINUTES_PER_DAY);
        let end = end.min(MINUTES_PER_DAY).max(start);

        self.y(end) - self.y(start)
    }

    /// Minute under a vertical offset, clamped and snapped to [`SNAP_MINUTES`].
    pub fn snapped_minute(self, y: f32) -> u16 {
        let raw = (y / self.hour_height * 60.0).max(0.0);
        let minute = raw.round() as u16;
        let snapped = minute.div_ceil(SNAP_MINUTES) * SNAP_MINUTES;

        snapped.min(MINUTES_PER_DAY)
    }

    /// Whether a block is tall enough to show its second line.
    pub fn shows_detail(self, start: u16, end: u16) -> bool {
        self.block_height(start, end) >= 34.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_axis_spans_a_full_day() {
        let layout = TimelineLayout::default();

        assert_eq!(layout.y(0), 0.0);
        assert_eq!(layout.height(), 24.0 * DEFAULT_HOUR_HEIGHT);
        assert_eq!(layout.y(MINUTES_PER_DAY), layout.height());
    }

    #[test]
    fn minutes_map_to_proportional_offsets() {
        let layout = TimelineLayout::new(60.0);

        assert_eq!(layout.y(60), 60.0);
        assert_eq!(layout.y(90), 90.0);
        assert_eq!(layout.y(720), 720.0);
    }

    #[test]
    fn block_height_is_the_duration_and_never_negative() {
        let layout = TimelineLayout::new(60.0);

        assert_eq!(layout.block_height(540, 630), 90.0);
        assert_eq!(layout.block_height(600, 540), 0.0);
        assert_eq!(layout.block_height(1400, 1500), 40.0);
    }

    #[test]
    fn zoom_is_clamped_to_the_legible_range() {
        assert_eq!(TimelineLayout::new(1.0).hour_height(), MIN_HOUR_HEIGHT);
        assert_eq!(TimelineLayout::new(500.0).hour_height(), MAX_HOUR_HEIGHT);
    }

    #[test]
    fn zoom_walks_the_stops_and_stops_at_the_ends() {
        assert_eq!(next_zoom(DEFAULT_HOUR_HEIGHT, 1), 58.0);
        assert_eq!(next_zoom(DEFAULT_HOUR_HEIGHT, -1), 48.0);
        assert_eq!(next_zoom(MAX_HOUR_HEIGHT, 1), MAX_HOUR_HEIGHT);
        assert_eq!(next_zoom(MIN_HOUR_HEIGHT, -1), MIN_HOUR_HEIGHT);
        assert_eq!(next_zoom(35.0, 1), 36.0);
        assert_eq!(next_zoom(35.0, -1), 32.0);
        assert_eq!(next_zoom(DEFAULT_HOUR_HEIGHT, 0), DEFAULT_HOUR_HEIGHT);
    }

    #[test]
    fn dragging_snaps_to_fifteen_minutes() {
        let layout = TimelineLayout::new(60.0);

        assert_eq!(layout.snapped_minute(0.0), 0);
        assert_eq!(layout.snapped_minute(7.0), 15);
        assert_eq!(layout.snapped_minute(16.0), 30);
        assert_eq!(layout.snapped_minute(59.0), 60);
        assert_eq!(layout.snapped_minute(100_000.0), MINUTES_PER_DAY);
    }
}
