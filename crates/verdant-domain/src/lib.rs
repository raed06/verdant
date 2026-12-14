//! Verdant's pure domain.
//!
//! Value objects, tasks, blocks, days and the event vocabulary. The crate performs no I/O
//! and knows nothing about storage, the UI or the guardian.
//!
//! # Structure
//!
//! - [`ids`] — day, block and task identifiers, plus ISO weeks.
//! - [`time_of_day`] — wall-clock minutes and intervals.
//! - [`model`] — lanes, tasks, blocks, days and their states.
//! - [`events`] — the append-only event set.
//!
//! # Example
//!
//! ```
//! use verdant_domain::{DayId, Interval, MinuteOfDay};
//!
//! let interval = Interval::from_minutes(540, 630)?;
//! assert_eq!(interval.duration().0, 90);
//!
//! let day = DayId::parse_iso("2026-11-19")?;
//! assert_eq!(day.as_iso_string(), "2026-11-19");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![deny(missing_docs)]

pub mod events;
pub mod ids;
pub mod model;
pub mod time_of_day;

pub use events::{Actor, Event, EventEnvelope};
pub use ids::{BlockId, DayId, IsoWeek, SuggestionId, TaskId};
pub use model::{
    garden_seed, Block, BlockState, Day, GuardianCommand, Lane, MoveReason, Outcome, RuleId,
    Shutdown, Stage, SuggestionAnswer, Task, TaskStatus, UnresolvedPolicy, DEFAULT_WINDOW_END,
    DEFAULT_WINDOW_START,
};
pub use time_of_day::{Interval, InvalidInterval, MinuteOfDay, Minutes, MINUTES_PER_DAY};
