//! The ports the application layer needs from the outside world.

use time::OffsetDateTime;
use uuid::Uuid;
use verdant_domain::{DayId, EventEnvelope, IsoWeek};

use crate::error::StoreError;
use crate::projection::{DayReadModel, TaskReadModel, WeekReadModel};

/// Append-only event storage plus the read models projected from it.
///
/// Implementations must append and update projections in one transaction. Reads return
/// read models, never database rows.
pub trait EventStore {
    /// Appends events atomically.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the transaction fails or a payload cannot be encoded.
    fn append(&mut self, events: &[EventEnvelope]) -> Result<(), StoreError>;

    /// Loads the events of one day in append order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails or a known payload is corrupt.
    fn load_day(&self, day: DayId) -> Result<Vec<EventEnvelope>, StoreError>;

    /// Loads the events of an inclusive date range in append order.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails or a known payload is corrupt.
    fn load_range(&self, from: DayId, to: DayId) -> Result<Vec<EventEnvelope>, StoreError>;

    /// Returns the projected day, or `None` when the day has no events.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails.
    fn read_day(&self, day: DayId) -> Result<Option<DayReadModel>, StoreError>;

    /// Returns the projected week. Days without events are empty summaries.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails.
    fn read_week(&self, week: IsoWeek) -> Result<WeekReadModel, StoreError>;

    /// Returns all open tasks, ideas first.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails.
    fn read_backlog(&self) -> Result<Vec<TaskReadModel>, StoreError>;

    /// Returns the number of stored events.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails.
    fn count_events(&self) -> Result<u64, StoreError>;

    /// Returns the last value written for a settings key.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the query fails.
    fn read_setting(&self, key: &str) -> Result<Option<String>, StoreError>;

    /// Drops the projections and replays the event log.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the transaction fails.
    fn rebuild(&mut self) -> Result<(), StoreError>;
}

/// The current time, resolved through a port so tests are deterministic.
pub trait Clock {
    /// Returns the current instant.
    fn now(&self) -> OffsetDateTime;

    /// Returns the current logical day in the local time zone.
    fn today(&self) -> DayId {
        DayId::new(self.now().date())
    }
}

/// Generates identifiers for events, blocks and tasks.
pub trait IdGen {
    /// Returns the next identifier.
    fn next(&mut self) -> Uuid;
}

/// Identifier generator backed by UUIDv7.
#[derive(Clone, Copy, Debug, Default)]
pub struct UuidIdGen;

impl IdGen for UuidIdGen {
    fn next(&mut self) -> Uuid {
        Uuid::now_v7()
    }
}

/// Clock backed by the operating system.
///
/// It prefers the local offset and falls back to UTC when the platform cannot provide one,
/// which keeps the preview usable in containers.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc())
    }
}
