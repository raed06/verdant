//! Test doubles for the ports.
//!
//! These types are small and deterministic, so use-case tests read like a script: fixed
//! clock, sequential identifiers and an in-memory event log.

use time::OffsetDateTime;
use uuid::Uuid;
use verdant_domain::{DayId, EventEnvelope, IsoWeek};

use crate::error::StoreError;
use crate::ports::{Clock, EventStore, IdGen};
use crate::projection::{DayReadModel, Projection, TaskReadModel, WeekReadModel};

/// An event store that keeps everything in a vector.
#[derive(Clone, Debug, Default)]
pub struct InMemoryEventStore {
    events: Vec<EventEnvelope>,
}

impl InMemoryEventStore {
    /// Creates an empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns every stored event, in append order.
    pub fn events(&self) -> &[EventEnvelope] {
        &self.events
    }

    fn projection(&self) -> Projection {
        Projection::replay(&self.events)
    }
}

impl EventStore for InMemoryEventStore {
    fn append(&mut self, events: &[EventEnvelope]) -> Result<(), StoreError> {
        self.events.extend_from_slice(events);
        Ok(())
    }

    fn load_day(&self, day: DayId) -> Result<Vec<EventEnvelope>, StoreError> {
        Ok(self
            .events
            .iter()
            .filter(|event| event.day == day)
            .cloned()
            .collect())
    }

    fn load_range(&self, from: DayId, to: DayId) -> Result<Vec<EventEnvelope>, StoreError> {
        Ok(self
            .events
            .iter()
            .filter(|event| event.day >= from && event.day <= to)
            .cloned()
            .collect())
    }

    fn read_day(&self, day: DayId) -> Result<Option<DayReadModel>, StoreError> {
        Ok(self.projection().day(day))
    }

    fn read_week(&self, week: IsoWeek) -> Result<WeekReadModel, StoreError> {
        Ok(self.projection().week(week))
    }

    fn read_backlog(&self) -> Result<Vec<TaskReadModel>, StoreError> {
        Ok(self.projection().backlog())
    }

    fn count_events(&self) -> Result<u64, StoreError> {
        Ok(u64::try_from(self.events.len()).unwrap_or(u64::MAX))
    }

    fn read_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.projection().setting(key).map(str::to_owned))
    }

    fn rebuild(&mut self) -> Result<(), StoreError> {
        Ok(())
    }
}

/// A clock frozen at one instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedClock {
    at: OffsetDateTime,
}

impl FixedClock {
    /// Freezes time at `at`.
    pub const fn new(at: OffsetDateTime) -> Self {
        Self { at }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        self.at
    }
}

/// Generates increasing UUIDs from a counter.
#[derive(Clone, Copy, Debug, Default)]
pub struct SeqIdGen {
    next: u128,
}

impl SeqIdGen {
    /// Starts at the first identifier.
    pub const fn new() -> Self {
        Self { next: 0 }
    }
}

impl IdGen for SeqIdGen {
    fn next(&mut self) -> Uuid {
        self.next = self.next.saturating_add(1);
        Uuid::from_u128(self.next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;
    use verdant_domain::{Actor, Event, MinuteOfDay};

    #[test]
    fn reads_are_derived_from_the_log() {
        let mut store = InMemoryEventStore::new();
        let day = DayId::parse_iso("2026-11-19").expect("valid date");
        let event = Event::DayShutdown {
            at: MinuteOfDay::from_clock(18, 0).expect("valid"),
            note: None,
        };

        store
            .append(&[EventEnvelope::new(
                Uuid::now_v7(),
                datetime!(2026-11-19 18:00 UTC),
                day,
                Actor::User,
                event,
            )])
            .expect("append");

        assert_eq!(store.count_events().expect("count"), 1);
        assert!(store.read_day(day).expect("read").expect("day").is_closed());
    }
}
