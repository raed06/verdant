//! Identifiers and calendar helpers.
//!
//! Days are logical calendar dates in the user's local time. Blocks and tasks use UUIDv7 so
//! their identifiers sort by creation time, which keeps event logs readable.

use std::fmt;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::macros::format_description;
use time::{Date, Weekday};

/// A logical day, identified by its local calendar date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DayId(Date);

impl DayId {
    /// Wraps a calendar date.
    pub const fn new(date: Date) -> Self {
        Self(date)
    }

    /// Returns the calendar date.
    pub const fn date(self) -> Date {
        self.0
    }

    /// Parses an ISO date (`YYYY-MM-DD`).
    ///
    /// # Errors
    ///
    /// Returns an error when the text is not a valid ISO date.
    pub fn parse_iso(text: &str) -> Result<Self, time::error::Parse> {
        let format = format_description!("[year]-[month]-[day]");
        Date::parse(text, format).map(Self)
    }

    /// Formats the day as an ISO date (`YYYY-MM-DD`).
    pub fn as_iso_string(self) -> String {
        let format = format_description!("[year]-[month]-[day]");
        self.0
            .format(format)
            .unwrap_or_else(|_| String::from("0000-00-00"))
    }

    /// Returns the next day, or `None` on the last representable date.
    pub const fn next(self) -> Option<Self> {
        match self.0.next_day() {
            Some(date) => Some(Self(date)),
            None => None,
        }
    }

    /// Returns the previous day, or `None` on the first representable date.
    pub const fn previous(self) -> Option<Self> {
        match self.0.previous_day() {
            Some(date) => Some(Self(date)),
            None => None,
        }
    }

    /// Returns every day of the calendar month that contains this day.
    ///
    /// The vector is never empty and starts on day 1. Leap years follow the calendar, so
    /// February 2028 has 29 days and February 2026 has 28.
    pub fn month_days(self) -> Vec<Self> {
        let date = self.0;
        let length = time::util::days_in_month(date.month(), date.year());

        (1..=length)
            .filter_map(|day| date.replace_day(day).ok())
            .map(Self)
            .collect()
    }
}

impl fmt::Display for DayId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.as_iso_string())
    }
}

impl Serialize for DayId {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.as_iso_string())
    }
}

impl<'de> Deserialize<'de> for DayId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = String::deserialize(deserializer)?;
        Self::parse_iso(&text).map_err(|error| D::Error::custom(error.to_string()))
    }
}

/// An ISO week, used by the garden page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IsoWeek {
    /// ISO year, which can differ from the calendar year around New Year.
    pub year: i32,
    /// Week number, `1..=53`.
    pub week: u8,
}

impl IsoWeek {
    /// Returns the ISO week that contains a date.
    pub fn of(day: DayId) -> Self {
        let (year, week, _) = day.date().to_iso_week_date();
        Self { year, week }
    }

    /// Returns the Monday that starts the week.
    ///
    /// # Errors
    ///
    /// Returns an error only when the stored week is not a valid ISO week.
    pub fn monday(self) -> Result<DayId, time::error::ComponentRange> {
        Date::from_iso_week_date(self.year, self.week, Weekday::Monday).map(DayId)
    }

    /// Returns the seven days of the week, Monday first.
    ///
    /// The vector is empty when the stored week is invalid.
    pub fn days(self) -> Vec<DayId> {
        let Ok(monday) = self.monday() else {
            return Vec::new();
        };

        std::iter::successors(Some(monday), |day| day.next())
            .take(7)
            .collect()
    }
}

impl fmt::Display for IsoWeek {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-W{:02}", self.year, self.week)
    }
}

/// Stable identifier for a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlockId(pub uuid::Uuid);

impl BlockId {
    /// Creates a new time-ordered identifier.
    pub fn now() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl fmt::Display for BlockId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Stable identifier for a task, either an idea or a mission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaskId(pub uuid::Uuid);

impl TaskId {
    /// Creates a new time-ordered identifier.
    pub fn now() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Stable identifier for a guardian suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SuggestionId(pub uuid::Uuid);

impl SuggestionId {
    /// Creates a new time-ordered identifier.
    pub fn now() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl fmt::Display for SuggestionId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_round_trips_through_iso_text() {
        let day = DayId::parse_iso("2026-11-19").expect("valid date");

        assert_eq!(day.as_iso_string(), "2026-11-19");
        assert_eq!(day.to_string(), "2026-11-19");
    }

    #[test]
    fn iso_week_returns_seven_days_starting_on_monday() {
        let day = DayId::parse_iso("2026-11-19").expect("valid date");
        let week = IsoWeek::of(day);
        let days = week.days();

        assert_eq!(
            week,
            IsoWeek {
                year: 2026,
                week: 47
            }
        );
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].as_iso_string(), "2026-11-16");
        assert_eq!(days[6].as_iso_string(), "2026-11-22");
    }

    #[test]
    fn month_days_follow_the_calendar() {
        let november = DayId::parse_iso("2026-11-19").expect("valid date");
        let days = november.month_days();

        assert_eq!(days.len(), 30);
        assert_eq!(days[0].as_iso_string(), "2026-11-01");
        assert_eq!(days[29].as_iso_string(), "2026-11-30");

        let leap = DayId::parse_iso("2028-02-10").expect("valid date");
        let common = DayId::parse_iso("2026-02-10").expect("valid date");

        assert_eq!(leap.month_days().len(), 29);
        assert_eq!(common.month_days().len(), 28);
    }

    #[test]
    fn iso_week_handles_the_year_boundary() {
        let day = DayId::parse_iso("2021-01-01").expect("valid date");
        let week = IsoWeek::of(day);

        assert_eq!(
            week,
            IsoWeek {
                year: 2020,
                week: 53
            }
        );
        assert_eq!(
            week.monday().expect("valid week").as_iso_string(),
            "2020-12-28"
        );
    }
}
