//! Wall-clock minutes and intervals.
//!
//! Planning is wall-clock: `09:00–10:30` must stay `09:00` across a daylight-saving change.
//! Event timestamps are UTC and live on the envelope, not here.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of minutes in a day.
pub const MINUTES_PER_DAY: u16 = 1440;

/// A minute since local midnight, in `0..=1440`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MinuteOfDay(u16);

impl MinuteOfDay {
    /// Midnight, `00:00`.
    pub const MIDNIGHT: Self = Self(0);

    /// Creates a minute of day, rejecting values above 24:00.
    pub const fn new(minutes: u16) -> Option<Self> {
        if minutes <= MINUTES_PER_DAY {
            Some(Self(minutes))
        } else {
            None
        }
    }

    /// Creates a minute of day from an hour and minute.
    pub const fn from_clock(hour: u8, minute: u8) -> Option<Self> {
        if hour > 24 || minute > 59 {
            return None;
        }

        let total = (hour as u16) * 60 + (minute as u16);

        if total <= MINUTES_PER_DAY {
            Some(Self(total))
        } else {
            None
        }
    }

    /// Returns the minutes since midnight.
    pub const fn minutes(self) -> u16 {
        self.0
    }

    /// Formats the minute as `HH:MM`.
    pub fn hhmm(self) -> String {
        format!("{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl fmt::Display for MinuteOfDay {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.hhmm())
    }
}

/// A duration in minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Minutes(pub u16);

impl Minutes {
    /// Zero minutes.
    pub const ZERO: Self = Self(0);

    /// Adds two non-negative durations.
    pub const fn saturating_add(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// Why an interval could not be created.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum InvalidInterval {
    /// One of the endpoints is outside `00:00..=24:00`.
    #[error("interval endpoint is outside the day")]
    OutOfRange,
}

/// A wall-clock interval inside one day.
///
/// An interval whose end is before its start crosses midnight; `end == start` represents a
/// full day. The empty interval is not representable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Interval {
    start: MinuteOfDay,
    end: MinuteOfDay,
}

impl Interval {
    /// Creates an interval from two minutes of day.
    ///
    /// # Errors
    ///
    /// Both endpoints must already be valid [`MinuteOfDay`] values.
    pub fn new(start: MinuteOfDay, end: MinuteOfDay) -> Result<Self, InvalidInterval> {
        if start.minutes() > MINUTES_PER_DAY || end.minutes() > MINUTES_PER_DAY {
            return Err(InvalidInterval::OutOfRange);
        }

        Ok(Self { start, end })
    }

    /// Creates an interval from raw minutes.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidInterval::OutOfRange`] when an endpoint is above 24:00.
    pub fn from_minutes(start: u16, end: u16) -> Result<Self, InvalidInterval> {
        let start = MinuteOfDay::new(start).ok_or(InvalidInterval::OutOfRange)?;
        let end = MinuteOfDay::new(end).ok_or(InvalidInterval::OutOfRange)?;

        Self::new(start, end)
    }

    /// Creates the full-day interval, `00:00–24:00`.
    pub const fn full_day() -> Self {
        Self {
            start: MinuteOfDay(0),
            end: MinuteOfDay(MINUTES_PER_DAY),
        }
    }

    /// Start of the interval.
    pub const fn start(self) -> MinuteOfDay {
        self.start
    }

    /// End of the interval.
    pub const fn end(self) -> MinuteOfDay {
        self.end
    }

    /// Whether the interval wraps past midnight.
    pub const fn crosses_midnight(self) -> bool {
        self.end.minutes() < self.start.minutes()
    }

    /// Duration in minutes, always in `1..=1440`.
    pub const fn duration(self) -> Minutes {
        let start = self.start.minutes();
        let end = self.end.minutes();

        if end > start {
            Minutes(end - start)
        } else if end < start {
            Minutes(MINUTES_PER_DAY - start + end)
        } else {
            Minutes(MINUTES_PER_DAY)
        }
    }

    /// Returns the pieces of the interval on `00:00–24:00`, ignoring empty pieces.
    fn segments(self) -> [(u16, u16); 2] {
        let start = self.start.minutes();
        let end = self.end.minutes();

        if end > start {
            [(start, end), (0, 0)]
        } else {
            [(start, MINUTES_PER_DAY), (0, end)]
        }
    }

    /// Whether two intervals share at least one minute.
    pub fn overlaps(self, other: Self) -> bool {
        self.overlap(other).0 > 0
    }

    /// Returns the shared duration, or zero when the intervals are disjoint.
    pub fn overlap(self, other: Self) -> Minutes {
        let mut total = 0u16;

        for (start, end) in self.segments() {
            for (other_start, other_end) in other.segments() {
                let lower = start.max(other_start);
                let upper = end.min(other_end);

                if upper > lower {
                    total = total.saturating_add(upper - lower);
                }
            }
        }

        Minutes(total)
    }

    /// Formats the interval as `HH:MM – HH:MM`.
    pub fn label(self) -> String {
        format!("{} – {}", self.start.hhmm(), self.end.hhmm())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interval(start: u16, end: u16) -> Interval {
        Interval::from_minutes(start, end).expect("valid interval")
    }

    #[test]
    fn duration_is_the_difference_within_a_day() {
        assert_eq!(interval(540, 630).duration(), Minutes(90));
        assert_eq!(interval(0, 1440).duration(), Minutes(1440));
    }

    #[test]
    fn intervals_can_cross_midnight() {
        let night = interval(1380, 120);

        assert!(night.crosses_midnight());
        assert_eq!(night.duration(), Minutes(180));
    }

    #[test]
    fn touching_intervals_do_not_overlap() {
        assert!(!interval(540, 600).overlaps(interval(600, 660)));
        assert_eq!(interval(540, 600).overlap(interval(600, 660)), Minutes(0));
    }

    #[test]
    fn overlapping_intervals_report_the_shared_minutes() {
        assert!(interval(540, 630).overlaps(interval(600, 660)));
        assert_eq!(interval(540, 630).overlap(interval(600, 660)), Minutes(30));
    }

    #[test]
    fn crossing_intervals_overlap_on_both_sides_of_midnight() {
        let night = interval(1380, 120);

        assert_eq!(night.overlap(interval(1400, 1440)), Minutes(40));
        assert_eq!(night.overlap(interval(0, 60)), Minutes(60));
        assert!(!night.overlaps(interval(600, 660)));
    }

    #[test]
    fn minutes_are_bounded_and_formatted() {
        assert!(MinuteOfDay::new(1440).is_some());
        assert!(MinuteOfDay::new(1441).is_none());
        assert_eq!(
            MinuteOfDay::from_clock(9, 5).expect("valid").hhmm(),
            "09:05"
        );
        assert!(MinuteOfDay::from_clock(24, 1).is_none());
    }
}
