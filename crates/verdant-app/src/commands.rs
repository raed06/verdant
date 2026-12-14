//! Inputs to the use cases.
//!
//! Commands carry only validated value objects. They are plain data so the palette, voice
//! and MCP drivers can construct the same commands later.

use verdant_domain::{
    BlockId, DayId, Interval, IsoWeek, Lane, MinuteOfDay, Minutes, MoveReason, Outcome,
    SuggestionAnswer, SuggestionId, TaskId, UnresolvedPolicy,
};

/// Creates a block in the Plan column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Planned interval.
    pub interval: Interval,
    /// Kind of time.
    pub lane: Lane,
    /// Mission assigned to the block.
    pub task: Option<TaskId>,
    /// Optional title used when the block has no task.
    pub note: Option<String>,
}

/// Records actual work that had no plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogUnplanned {
    /// Day the work happened.
    pub day: DayId,
    /// Interval that actually happened.
    pub interval: Interval,
    /// Kind of time.
    pub lane: Lane,
    /// Mission assigned to the block, if any.
    pub task: Option<TaskId>,
    /// Note used as a title when there is no task.
    pub note: Option<String>,
}

/// Records the actual interval of an existing planned block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordActual {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block being recorded.
    pub block: BlockId,
    /// Interval that actually happened.
    pub interval: Interval,
}

/// Shifts every unstarted planned block by a number of minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShiftDay {
    /// Day being replanned.
    pub day: DayId,
    /// Minutes to add to every shifted interval; negative moves earlier.
    pub delta: i16,
}

/// Changes the planned interval of a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResizeBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block being resized.
    pub block: BlockId,
    /// New planned interval.
    pub interval: Interval,
}

/// Moves a planned block to another time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block being moved.
    pub block: BlockId,
    /// New planned interval.
    pub interval: Interval,
    /// Why it moved.
    pub reason: MoveReason,
}

/// Marks a block done, moved or dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block being marked.
    pub block: BlockId,
    /// How it ended.
    pub outcome: Outcome,
}

/// Changes the title of a block.
///
/// A block with a mission takes its text from the mission, so the same command renames the
/// mission and every block that carries it. A free-text block only rewrites its own note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RetitleBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block being retitled.
    pub block: BlockId,
    /// New title, trimmed by the use case.
    pub title: String,
}

/// Captures a raw idea.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaptureIdea {
    /// Short title.
    pub title: String,
}

/// Promotes an idea to a mission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromoteIdea {
    /// Idea being promoted.
    pub task: TaskId,
    /// Estimated minutes, greater than zero.
    pub estimate: Minutes,
    /// Preferred lane.
    pub lane: Lane,
}

/// Sets the keystone mission of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetKeystone {
    /// Day to anchor.
    pub day: DayId,
    /// Mission.
    pub task: TaskId,
}

/// Completes the first-run setup in one batch.
///
/// The onboarding wizard asks for the day window, today's keystone and a first mission.
/// All three become ordinary events, so the result is indistinguishable from the same
/// choices made later from the day page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompleteOnboarding {
    /// Day whose window is set.
    pub day: DayId,
    /// Reference window for the day.
    pub window: Interval,
    /// Title of the keystone mission.
    pub keystone: String,
    /// Title of the first mission.
    pub mission: String,
}

/// Records a break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakeBreak {
    /// Day the break belongs to.
    pub day: DayId,
    /// Minutes of rest.
    pub minutes: Minutes,
}

/// Closes a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShutdownDay {
    /// Day to close.
    pub day: DayId,
    /// Free-form note.
    pub note: Option<String>,
    /// What happens to blocks that were never finished.
    pub policy: UnresolvedPolicy,
}

/// One explicit policy for one day of a week close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayPolicy {
    /// Day whose unfinished blocks follow this policy.
    pub day: DayId,
    /// What happens to that day's unfinished blocks.
    pub policy: UnresolvedPolicy,
}

/// Closes every open day of one ISO week with a default policy.
///
/// Days without events, days already closed and days after `until` stay open. Unfinished
/// blocks move to the day after the last closed day, so closing the whole week carries
/// them into the next Monday. `policies` overrides `policy` for specific dates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseWeek {
    /// ISO week to close.
    pub week: IsoWeek,
    /// Last date that may close; later days stay open.
    pub until: DayId,
    /// Recorded closing minute for every closed day.
    pub at: Option<MinuteOfDay>,
    /// What happens to blocks that were never finished by default.
    pub policy: UnresolvedPolicy,
    /// Per-day overrides of `policy`.
    pub policies: Vec<DayPolicy>,
}

/// Copies unfinished blocks to the next day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeedTomorrow {
    /// Day whose unfinished blocks are copied.
    pub from: DayId,
}

/// Accepts a seeded plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConfirmMorning {
    /// Day whose plan is accepted.
    pub day: DayId,
}

/// Records the minute at which a block started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block to start.
    pub block: BlockId,
    /// Wall-clock minute.
    pub at: MinuteOfDay,
}

/// Records the minute at which a block stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StopBlock {
    /// Day the block belongs to.
    pub day: DayId,
    /// Block to stop.
    pub block: BlockId,
    /// Wall-clock minute.
    pub at: MinuteOfDay,
}

/// Answers the guardian's current suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnswerSuggestion {
    /// Day the suggestion belongs to.
    pub day: DayId,
    /// Suggestion being answered.
    pub suggestion: SuggestionId,
    /// Accept, dismiss or mute.
    pub answer: SuggestionAnswer,
}
