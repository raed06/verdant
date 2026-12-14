//! The append-only event vocabulary.
//!
//! Every change to a day is an [`Event`] wrapped in an [`EventEnvelope`]. The envelope adds
//! identity, time, the logical day and the actor, so a single day can be replayed cheaply and
//! a 01:20 event can still belong to yesterday.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::ids::{BlockId, DayId, SuggestionId, TaskId};
use crate::model::{GuardianCommand, Lane, MoveReason, Outcome, RuleId, SuggestionAnswer};
use crate::time_of_day::{Interval, MinuteOfDay, Minutes};

/// Who caused an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Actor {
    /// The person using Verdant.
    User,
    /// The guardian, acting on an accepted suggestion.
    Guardian,
    /// The application itself, for migrations and derived work.
    System,
}

impl Actor {
    /// Stable token stored in the `events.actor` column.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Guardian => "guardian",
            Self::System => "system",
        }
    }
}

impl fmt::Display for Actor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Actor {
    type Err = UnknownActor;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "user" => Ok(Self::User),
            "guardian" => Ok(Self::Guardian),
            "system" => Ok(Self::System),
            _ => Err(UnknownActor),
        }
    }
}

/// Text that is not one of the stored actor tokens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown actor")]
pub struct UnknownActor;

/// One change to a day.
///
/// Variants are tagged by `kind` in JSON, and [`Self::kind`] returns the same tag. Unknown
/// kinds are preserved by the store and ignored by projections.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// A day became active with a reference window.
    DayOpened {
        /// Window used for the buffer budget.
        window: Interval,
    },
    /// A day's reference window changed.
    DayWindowChanged {
        /// New window used for the buffer budget.
        window: Interval,
    },
    /// A day's plan was copied from another day.
    DaySeeded {
        /// Day the plan came from.
        from: DayId,
    },
    /// A seeded plan was accepted by the user.
    DayConfirmed,
    /// A block was created in the Plan column.
    BlockPlanned {
        /// New block.
        block: BlockId,
        /// Planned interval.
        interval: Interval,
        /// Kind of time.
        lane: Lane,
        /// Mission assigned to the block.
        task: Option<TaskId>,
        /// Optional title used when the block has no task.
        #[serde(default)]
        note: Option<String>,
    },
    /// Actual work was recorded without a plan.
    BlockLogged {
        /// New block.
        block: BlockId,
        /// Interval that actually happened.
        interval: Interval,
        /// Kind of time.
        lane: Lane,
        /// Mission assigned to the block.
        task: Option<TaskId>,
        /// Note used as a title when there is no task.
        note: Option<String>,
    },
    /// A planned interval changed size.
    BlockResized {
        /// Block being edited.
        block: BlockId,
        /// New planned interval.
        interval: Interval,
    },
    /// A planned block moved to another time.
    BlockMoved {
        /// Block being edited.
        block: BlockId,
        /// New planned interval.
        interval: Interval,
        /// Why it moved.
        reason: MoveReason,
    },
    /// Recording started on a block.
    BlockStarted {
        /// Block being recorded.
        block: BlockId,
        /// Wall-clock minute when recording started.
        at: MinuteOfDay,
    },
    /// Recording stopped on a block.
    BlockStopped {
        /// Block being recorded.
        block: BlockId,
        /// Wall-clock minute when recording stopped.
        at: MinuteOfDay,
    },
    /// A block was marked done, moved or dropped.
    BlockMarked {
        /// Block being marked.
        block: BlockId,
        /// How it ended.
        outcome: Outcome,
    },
    /// A free-text block got a new title.
    BlockRetitled {
        /// Block being retitled.
        block: BlockId,
        /// New note used as the block title.
        note: String,
    },
    /// A mission got a new title.
    ///
    /// Every block that carries the mission shows the new title, because a mission block
    /// takes its text from the task instead of its own note.
    TaskRetitled {
        /// Mission being retitled.
        task: TaskId,
        /// New title.
        title: String,
    },
    /// A raw idea entered the backlog.
    TaskCaptured {
        /// New task.
        task: TaskId,
        /// Short title.
        title: String,
    },
    /// An idea became a mission with an estimate.
    TaskPromoted {
        /// Task being promoted.
        task: TaskId,
        /// Estimated minutes.
        estimate: Minutes,
        /// Preferred lane.
        lane: Lane,
    },
    /// A mission became the keystone of a day.
    TaskKeystoned {
        /// Mission.
        task: TaskId,
        /// Day it anchors.
        day: DayId,
    },
    /// A mission was completed.
    TaskDone {
        /// Mission.
        task: TaskId,
    },
    /// A mission was abandoned.
    TaskDropped {
        /// Mission.
        task: TaskId,
    },
    /// A break was taken.
    BreakTaken {
        /// Minutes of rest.
        minutes: Minutes,
    },
    /// Unplanned work was logged without a block.
    UnplannedWork {
        /// Minutes of unplanned work.
        minutes: Minutes,
        /// Optional note.
        note: Option<String>,
    },
    /// The day closed at shutdown.
    DayShutdown {
        /// Wall-clock minute of the shutdown ritual.
        at: MinuteOfDay,
        /// Free-form note.
        note: Option<String>,
    },
    /// The guardian proposed a command.
    GuardianSuggested {
        /// New suggestion.
        suggestion: SuggestionId,
        /// Rule that produced it.
        rule: RuleId,
        /// Command the user may accept.
        command: GuardianCommand,
        /// Fluent key for the rationale.
        rationale_key: String,
    },
    /// The user accepted, dismissed or muted a suggestion.
    GuardianAnswered {
        /// Suggestion being answered.
        suggestion: SuggestionId,
        /// Rule that produced it.
        rule: RuleId,
        /// What the user decided.
        answer: SuggestionAnswer,
    },
    /// A setting changed.
    SettingsChanged {
        /// Namespaced key.
        key: String,
        /// Serialized value.
        value: String,
    },
}

impl Event {
    /// Stable tag stored in the `events.kind` column and in the JSON payload.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::DayOpened { .. } => "day_opened",
            Self::DayWindowChanged { .. } => "day_window_changed",
            Self::DaySeeded { .. } => "day_seeded",
            Self::DayConfirmed => "day_confirmed",
            Self::BlockPlanned { .. } => "block_planned",
            Self::BlockLogged { .. } => "block_logged",
            Self::BlockResized { .. } => "block_resized",
            Self::BlockMoved { .. } => "block_moved",
            Self::BlockStarted { .. } => "block_started",
            Self::BlockStopped { .. } => "block_stopped",
            Self::BlockMarked { .. } => "block_marked",
            Self::BlockRetitled { .. } => "block_retitled",
            Self::TaskRetitled { .. } => "task_retitled",
            Self::TaskCaptured { .. } => "task_captured",
            Self::TaskPromoted { .. } => "task_promoted",
            Self::TaskKeystoned { .. } => "task_keystoned",
            Self::TaskDone { .. } => "task_done",
            Self::TaskDropped { .. } => "task_dropped",
            Self::BreakTaken { .. } => "break_taken",
            Self::UnplannedWork { .. } => "unplanned_work",
            Self::DayShutdown { .. } => "day_shutdown",
            Self::GuardianSuggested { .. } => "guardian_suggested",
            Self::GuardianAnswered { .. } => "guardian_answered",
            Self::SettingsChanged { .. } => "settings_changed",
        }
    }

    /// Schema version of this event kind.
    pub const fn version(&self) -> u16 {
        1
    }

    /// Whether `kind` is a tag this build understands.
    pub fn is_known_kind(kind: &str) -> bool {
        matches!(
            kind,
            "day_opened"
                | "day_window_changed"
                | "day_seeded"
                | "day_confirmed"
                | "block_planned"
                | "block_logged"
                | "block_resized"
                | "block_moved"
                | "block_started"
                | "block_stopped"
                | "block_marked"
                | "block_retitled"
                | "task_retitled"
                | "task_captured"
                | "task_promoted"
                | "task_keystoned"
                | "task_done"
                | "task_dropped"
                | "break_taken"
                | "unplanned_work"
                | "day_shutdown"
                | "guardian_suggested"
                | "guardian_answered"
                | "settings_changed"
        )
    }
}

/// An event plus the metadata the store needs.
#[derive(Clone, Debug, PartialEq)]
pub struct EventEnvelope {
    /// Unique identifier, a UUIDv7.
    pub id: Uuid,
    /// UTC timestamp of the change.
    pub at: OffsetDateTime,
    /// Logical day the event belongs to.
    pub day: DayId,
    /// Who caused it.
    pub actor: Actor,
    /// The event itself.
    pub payload: Event,
}

impl EventEnvelope {
    /// Creates an envelope.
    pub const fn new(
        id: Uuid,
        at: OffsetDateTime,
        day: DayId,
        actor: Actor,
        payload: Event,
    ) -> Self {
        Self {
            id,
            at,
            day,
            actor,
            payload,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_through_tagged_json() {
        let event = Event::BlockPlanned {
            block: BlockId::now(),
            interval: Interval::from_minutes(540, 630).expect("valid interval"),
            lane: Lane::Focus,
            task: None,
            note: None,
        };

        let json = serde_json::to_string(&event).expect("serializable");
        let back: Event = serde_json::from_str(&json).expect("deserializable");

        assert_eq!(event, back);
        assert!(json.contains("\"kind\":\"block_planned\""));
        assert!(Event::is_known_kind(event.kind()));
    }

    #[test]
    fn retitle_events_round_trip_and_are_known() {
        let block = Event::BlockRetitled {
            block: BlockId::now(),
            note: "Review the brief".to_owned(),
        };
        let task = Event::TaskRetitled {
            task: TaskId::now(),
            title: "Write the brief".to_owned(),
        };

        for event in [block, task] {
            let json = serde_json::to_string(&event).expect("serializable");
            let back: Event = serde_json::from_str(&json).expect("deserializable");

            assert_eq!(event, back);
            assert!(Event::is_known_kind(event.kind()));
        }
    }

    #[test]
    fn a_planned_event_without_a_note_still_deserializes() {
        let json = r#"{"kind":"block_planned","block":"00000000-0000-0000-0000-000000000001","interval":{"start":540,"end":630},"lane":"focus","task":null}"#;
        let event: Event = serde_json::from_str(json).expect("old payload");

        let Event::BlockPlanned { note, .. } = event else {
            panic!("expected a planned block");
        };

        assert_eq!(note, None);
    }

    #[test]
    fn unknown_kinds_are_not_claimed() {
        assert!(!Event::is_known_kind("legacy_note"));
        assert!(Event::is_known_kind("guardian_suggested"));
        assert!(Event::is_known_kind("guardian_answered"));
    }

    #[test]
    fn actors_round_trip_through_their_tokens() {
        for actor in [Actor::User, Actor::Guardian, Actor::System] {
            assert_eq!(actor.as_str().parse::<Actor>(), Ok(actor));
        }
    }
}
