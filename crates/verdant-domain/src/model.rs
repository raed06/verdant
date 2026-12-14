//! Tasks, blocks, days and their lifecycle states.
//!
//! The model is deliberately thin: it carries data and small pure helpers. Validation that
//! needs the whole day, such as overlap detection, belongs to the application layer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::ids::{BlockId, DayId, TaskId};
use crate::time_of_day::{Interval, MinuteOfDay, Minutes};

/// Default start of the reference window, 07:00.
pub const DEFAULT_WINDOW_START: u16 = 7 * 60;

/// Default end of the reference window, 23:00.
pub const DEFAULT_WINDOW_END: u16 = 23 * 60;

/// The kind of time a block represents.
///
/// Lanes are a kind of time, not a track. Two blocks may never overlap, regardless of lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lane {
    /// Deep, deliberate work.
    Focus,
    /// Meetings, reviews and small errands.
    Shallow,
    /// Walks, meals and other recovery.
    Rest,
}

impl Lane {
    /// Lanes in display order.
    pub const ALL: [Self; 3] = [Self::Focus, Self::Shallow, Self::Rest];

    /// Index in [`Self::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Self::Focus => 0,
            Self::Shallow => 1,
            Self::Rest => 2,
        }
    }
}

/// Whether a task is still an idea or has become a mission.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    /// Captured, with no estimate and no block.
    Idea,
    /// Promoted with an estimate; may be planned.
    Mission,
}

/// Lifecycle of a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Open and actionable.
    Open,
    /// Finished.
    Done,
    /// Deliberately abandoned.
    Dropped,
}

/// Lifecycle of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockState {
    /// Planned and not started.
    Planned,
    /// Started; actual time is being recorded.
    Active,
    /// Finished and confirmed.
    Done,
    /// Deliberately abandoned.
    Dropped,
    /// Left for another day.
    Moved,
}

/// How a block ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Completed as planned or close enough.
    Done,
    /// Moved elsewhere in the day or week.
    Moved,
    /// Abandoned.
    Dropped,
}

/// What happens to a block that was never finished when the day closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnresolvedPolicy {
    /// Copy the block to tomorrow and mark the original as moved.
    MoveToTomorrow,
    /// Abandon the block.
    Drop,
    /// Leave the block where it is in the closed day.
    Keep,
}

impl UnresolvedPolicy {
    /// Policies in display order.
    pub const ALL: [Self; 3] = [Self::MoveToTomorrow, Self::Drop, Self::Keep];
}

/// Identifier of a guardian rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleId {
    /// The day has run for a long stretch without rest.
    Break,
    /// The day's window has ended and the day is still open.
    ShutdownTime,
    /// Yesterday still has a plan that was never closed.
    UnclosedDay,
    /// Almost the whole day window is allocated.
    Overload,
    /// Too little unassigned time is left.
    NoBuffer,
    /// A planned block ended and was never marked.
    UnmarkedBlock,
    /// A mission is longer than any free gap left today.
    TaskTooBig,
    /// The open backlog has grown past a useful size.
    BacklogBloat,
    /// The day moved away from the plan several times.
    Drift,
}

impl RuleId {
    /// Stable token used in events and tests.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Break => "break",
            Self::ShutdownTime => "shutdown_time",
            Self::UnclosedDay => "unclosed_day",
            Self::Overload => "overload",
            Self::NoBuffer => "no_buffer",
            Self::UnmarkedBlock => "unmarked_block",
            Self::TaskTooBig => "task_too_big",
            Self::BacklogBloat => "backlog_bloat",
            Self::Drift => "drift",
        }
    }
}

/// What a guardian answer means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionAnswer {
    /// Run the proposed command.
    Accepted,
    /// Hide this suggestion for now.
    Dismissed,
    /// Silence the rule for the rest of the day.
    Muted,
}

/// A command the guardian may propose.
///
/// The guardian never applies these itself: the user accepts a suggestion and the
/// application layer runs the command with the guardian as the event actor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GuardianCommand {
    /// Take a short break.
    TakeBreak {
        /// Minutes of rest.
        minutes: Minutes,
    },
    /// Close a day through the regular shutdown flow.
    ShutdownDay {
        /// Day to close.
        day: DayId,
        /// What happens to unfinished blocks.
        policy: UnresolvedPolicy,
    },
    /// Move one planned block to the next day's first free slot.
    DeferBlock {
        /// Day the block belongs to.
        day: DayId,
        /// Block to move.
        block: BlockId,
    },
    /// Mark a block that already ended as done.
    MarkBlockDone {
        /// Day the block belongs to.
        day: DayId,
        /// Block to mark.
        block: BlockId,
    },
    /// Shift every remaining unstarted block by a number of minutes.
    ShiftDay {
        /// Day being replanned.
        day: DayId,
        /// Minutes to add; the guardian only proposes positive deltas.
        delta: i16,
    },
    /// Open the backlog so the user can prune it.
    ReviewBacklog,
    /// Open the planner for a mission, pre-filled with a block that fits.
    PlanTask {
        /// Mission to plan.
        task: TaskId,
        /// Start of the block, aligned to a quarter hour.
        start: MinuteOfDay,
        /// Duration that fits the largest free gap left today.
        duration: Minutes,
    },
}

impl GuardianCommand {
    /// Whether the command only opens a surface and changes no day state.
    ///
    /// Advisory commands cannot settle their rule by changing the log, so the application
    /// keeps that rule quiet for the rest of the day after the user accepts one.
    pub const fn is_advisory(self) -> bool {
        matches!(self, Self::ReviewBacklog | Self::PlanTask { .. })
    }
}

/// Why a planned block moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveReason {
    /// Reality drifted from the plan.
    Drift,
    /// The user replanned the rest of the day.
    Replan,
    /// A guardian suggestion was accepted.
    Guardian,
    /// The user moved it directly.
    Manual,
}

/// A task in the backlog or on the timeline.
///
/// An idea never has an estimate. A mission always does; the application layer enforces it.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// Stable identifier.
    pub id: TaskId,
    /// Short title shown in the backlog and on blocks.
    pub title: String,
    /// Idea or mission.
    pub stage: Stage,
    /// Estimated minutes, required for missions.
    pub estimate: Option<Minutes>,
    /// Preferred lane.
    pub lane_hint: Option<Lane>,
    /// Day on which this task is the keystone.
    pub keystone_day: Option<DayId>,
    /// Open, done or dropped.
    pub status: TaskStatus,
    /// When the task was captured.
    pub created_at: OffsetDateTime,
    /// When the task was completed.
    pub done_at: Option<OffsetDateTime>,
    /// Free-form notes.
    pub notes: Option<String>,
}

/// A single time-block on a day.
///
/// A block has an optional planned interval and an optional actual interval. A block with
/// only an actual interval represents unplanned work. Blocks are created by the application
/// layer, never by the UI.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Stable identifier.
    pub id: BlockId,
    /// Day the block belongs to.
    pub day: DayId,
    /// What the user planned. `None` for unplanned work.
    pub planned: Option<Interval>,
    /// What actually happened, once recording stopped.
    pub actual: Option<Interval>,
    /// When recording started, before the actual interval is complete.
    pub started_at: Option<MinuteOfDay>,
    /// Kind of time this block represents.
    pub lane: Lane,
    /// Mission assigned to this block, if any.
    pub task: Option<TaskId>,
    /// Current lifecycle state.
    pub state: BlockState,
    /// Short note for unplanned work that has no task.
    pub note: Option<String>,
}

impl Block {
    /// Whether the block exists only in the Actual column.
    pub const fn is_unplanned(&self) -> bool {
        self.planned.is_none()
    }

    /// Returns the interval the Plan column should draw.
    pub const fn planned_interval(&self) -> Option<Interval> {
        self.planned
    }

    /// Returns the interval the Actual column should draw.
    pub fn actual_interval(&self) -> Option<Interval> {
        if self.actual.is_some() {
            self.actual
        } else {
            None
        }
    }
}

/// The free-form close of a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shutdown {
    /// Wall-clock minute at which the day was closed.
    pub at: MinuteOfDay,
    /// Optional free-form note.
    pub note: Option<String>,
}

/// One day: its window, blocks, tasks and shutdown.
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    /// Logical day.
    pub id: DayId,
    /// Reference span for the buffer budget.
    pub window: Interval,
    /// Deterministic garden seed.
    pub garden_seed: u64,
    /// Day this plan was seeded from, if any.
    pub seeded_from: Option<DayId>,
    /// Whether a seeded plan has been accepted. Always true for days that were not seeded.
    pub confirmed: bool,
    /// Blocks by identifier.
    pub blocks: BTreeMap<BlockId, Block>,
    /// Shutdown, once the day is closed.
    pub shutdown: Option<Shutdown>,
    /// Minutes logged as breaks.
    pub break_minutes: u16,
    /// Minutes logged as unplanned work.
    pub unplanned_minutes: u16,
}

impl Day {
    /// Creates an empty day with the default 07:00–23:00 window.
    pub fn empty(id: DayId) -> Self {
        let window = Interval::from_minutes(DEFAULT_WINDOW_START, DEFAULT_WINDOW_END)
            .unwrap_or_else(|_| Interval::full_day());

        Self {
            id,
            window,
            garden_seed: garden_seed(id),
            seeded_from: None,
            confirmed: true,
            blocks: BTreeMap::new(),
            shutdown: None,
            break_minutes: 0,
            unplanned_minutes: 0,
        }
    }

    /// Whether the day has been closed at shutdown.
    pub const fn is_closed(&self) -> bool {
        self.shutdown.is_some()
    }

    /// Whether the day carries a seeded plan that still needs confirmation.
    pub const fn is_draft(&self) -> bool {
        self.seeded_from.is_some() && !self.confirmed
    }

    /// Minutes of the window already allocated to planned blocks.
    pub fn allocated_minutes(&self) -> Minutes {
        let total = self
            .blocks
            .values()
            .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
            .filter_map(|block| block.planned)
            .map(|interval| interval.overlap(self.window).0)
            .fold(0u16, u16::saturating_add);

        Minutes(total.min(self.window.duration().0))
    }

    /// Minutes of the window left unassigned.
    pub fn buffer_minutes(&self) -> Minutes {
        Minutes(
            self.window
                .duration()
                .0
                .saturating_sub(self.allocated_minutes().0),
        )
    }

    /// Fraction of the window left unassigned, in `0.0..=1.0`.
    pub fn buffer_ratio(&self) -> f32 {
        let window = f32::from(self.window.duration().0);

        if window <= 0.0 {
            return 0.0;
        }

        (f32::from(self.buffer_minutes().0) / window).clamp(0.0, 1.0)
    }
}

/// Derives a stable garden seed from the logical day.
///
/// FNV-1a over the ISO date keeps the same day identical across machines and replays.
pub fn garden_seed(day: DayId) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;

    for byte in day.as_iso_string().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }

    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> DayId {
        DayId::parse_iso(text).expect("valid date")
    }

    fn block(start: u16, end: u16) -> Block {
        Block {
            id: BlockId::now(),
            day: day("2026-11-19"),
            planned: Some(Interval::from_minutes(start, end).expect("valid interval")),
            actual: None,
            started_at: None,
            lane: Lane::Focus,
            task: None,
            state: BlockState::Planned,
            note: None,
        }
    }

    #[test]
    fn buffer_is_the_window_minus_allocated_time() {
        let mut day = Day::empty(day("2026-11-19"));
        day.blocks.insert(BlockId::now(), block(540, 630));

        assert_eq!(day.allocated_minutes(), Minutes(90));
        assert_eq!(day.buffer_minutes(), Minutes(870));
    }

    #[test]
    fn dropped_and_moved_blocks_free_the_buffer() {
        let mut day = Day::empty(day("2026-11-19"));
        let dropped = BlockId::now();
        let moved = BlockId::now();
        let mut dropped_block = block(540, 630);
        dropped_block.state = BlockState::Dropped;
        let mut moved_block = block(660, 690);
        moved_block.state = BlockState::Moved;
        day.blocks.insert(dropped, dropped_block);
        day.blocks.insert(moved, moved_block);

        assert_eq!(day.allocated_minutes(), Minutes(0));
        assert_eq!(day.buffer_minutes(), Minutes(960));
    }

    #[test]
    fn buffer_ignores_time_outside_the_window() {
        let mut day = Day::empty(day("2026-11-19"));
        day.blocks.insert(BlockId::now(), block(360, 480));

        assert_eq!(day.allocated_minutes(), Minutes(60));
        assert_eq!(day.buffer_minutes(), Minutes(900));
    }

    #[test]
    fn seed_is_stable_and_day_specific() {
        let first = garden_seed(day("2026-11-19"));
        let second = garden_seed(day("2026-11-19"));
        let other = garden_seed(day("2026-11-20"));

        assert_eq!(first, second);
        assert_ne!(first, other);
    }
}
