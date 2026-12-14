//! The pure event fold and the read models it produces.
//!
//! A [`Projection`] replays [`EventEnvelope`] values into days and tasks. The UI receives
//! the resulting read models, never the domain aggregates. Replaying the same log twice
//! yields the same projection, so live writes and a rebuild agree.

use std::collections::BTreeMap;

use verdant_domain::{
    Block, BlockId, BlockState, Day, DayId, Event, EventEnvelope, Interval, IsoWeek, Lane,
    MinuteOfDay, Minutes, Shutdown, Stage, Task, TaskId, TaskStatus,
};

/// Snap step used when the palette or the CLI looks for a free slot.
pub const SLOT_MINUTES: u16 = 15;

/// One block as the presentation layer sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockReadModel {
    /// Stable identifier.
    pub id: BlockId,
    /// Task title, or the note of unplanned work.
    pub title: Option<String>,
    /// Short note carried by actual-only blocks.
    pub note: Option<String>,
    /// Planned interval, if any.
    pub planned: Option<verdant_domain::Interval>,
    /// Actual interval, once recording stopped.
    pub actual: Option<verdant_domain::Interval>,
    /// Wall-clock minute when recording started.
    pub started_at: Option<verdant_domain::MinuteOfDay>,
    /// Kind of time.
    pub lane: Lane,
    /// Mission assigned to the block.
    pub task: Option<TaskId>,
    /// Lifecycle state.
    pub state: BlockState,
    /// Whether this block carries the day's keystone.
    pub keystone: bool,
    /// Whether the block exists only in the Actual column.
    pub unplanned: bool,
}

impl BlockReadModel {
    /// Whether the block was planned and never resolved.
    ///
    /// A block is unfinished while it stays planned or active. Done, dropped and moved
    /// blocks are already resolved, and actual-only time never counts.
    #[must_use]
    pub fn is_unfinished(&self) -> bool {
        self.planned.is_some()
            && !matches!(
                self.state,
                BlockState::Done | BlockState::Dropped | BlockState::Moved
            )
    }
}

/// One day for the timeline and the drawer.
#[derive(Clone, Debug, PartialEq)]
pub struct DayReadModel {
    /// Logical day.
    pub date: DayId,
    /// Reference window for the buffer budget.
    pub window: verdant_domain::Interval,
    /// Deterministic garden seed.
    pub seed: u64,
    /// Day this plan was seeded from.
    pub seeded_from: Option<DayId>,
    /// Whether a seeded plan has been accepted. Always true for days that were not seeded.
    pub confirmed: bool,
    /// Blocks, sorted by their earliest interval.
    pub blocks: Vec<BlockReadModel>,
    /// The day's keystone, if one is set.
    pub keystone: Option<TaskId>,
    /// Title of the keystone mission, if one is set.
    pub keystone_title: Option<String>,
    /// Whether the keystone mission is done.
    pub keystone_done: bool,
    /// Shutdown, when the day is closed.
    pub shutdown: Option<Shutdown>,
    /// Minutes logged as breaks.
    pub break_minutes: u16,
    /// Minutes logged as unplanned work.
    pub unplanned_minutes: u16,
}

impl DayReadModel {
    /// An empty day with the default window and no events.
    pub fn empty(day: DayId) -> Self {
        let empty = verdant_domain::Day::empty(day);

        Self {
            date: day,
            window: empty.window,
            seed: empty.garden_seed,
            seeded_from: None,
            confirmed: true,
            blocks: Vec::new(),
            keystone: None,
            keystone_title: None,
            keystone_done: false,
            shutdown: None,
            break_minutes: 0,
            unplanned_minutes: 0,
        }
    }

    /// Minutes of the window allocated to planned blocks.
    pub fn allocated_minutes(&self) -> Minutes {
        let total = self
            .blocks
            .iter()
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

    /// Fraction of the window left unassigned.
    pub fn buffer_ratio(&self) -> f32 {
        let window = f32::from(self.window.duration().0);

        if window <= 0.0 {
            return 0.0;
        }

        (f32::from(self.buffer_minutes().0) / window).clamp(0.0, 1.0)
    }

    /// Returns the first quarter-hour start that fits `duration`.
    ///
    /// Dropped and moved blocks free their slot. The search starts at the first quarter
    /// hour inside the window and falls back to the window start when nothing fits.
    #[must_use]
    pub fn first_free_start(&self, duration: Minutes) -> MinuteOfDay {
        let window_start = self.window.start().minutes();
        let window_end = self.window.end().minutes();
        let duration = duration.0.clamp(
            SLOT_MINUTES,
            window_end.saturating_sub(window_start).max(SLOT_MINUTES),
        );
        let latest = window_end.saturating_sub(duration);
        let mut candidate = window_start.div_ceil(SLOT_MINUTES) * SLOT_MINUTES;

        while candidate <= latest {
            let Ok(interval) = Interval::from_minutes(candidate, candidate + duration) else {
                break;
            };
            let overlaps = self
                .blocks
                .iter()
                .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
                .filter_map(|block| block.planned)
                .any(|planned| planned.overlaps(interval));

            if !overlaps {
                return MinuteOfDay::new(candidate).unwrap_or(MinuteOfDay::MIDNIGHT);
            }

            candidate = candidate.saturating_add(SLOT_MINUTES);
        }

        MinuteOfDay::new(window_start.min(latest)).unwrap_or(MinuteOfDay::MIDNIGHT)
    }

    /// Returns one planned block and its interval, one-based in start order.
    ///
    /// Dropped blocks are skipped, matching the Plan column. The index is not a stable
    /// identifier: moving or adding a block can change which block it points to.
    #[must_use]
    pub fn planned_block(&self, index: usize) -> Option<(&BlockReadModel, Interval)> {
        let mut blocks: Vec<_> = self
            .blocks
            .iter()
            .filter(|block| block.state != BlockState::Dropped)
            .filter_map(|block| block.planned.map(|planned| (block, planned)))
            .collect();

        blocks.sort_by_key(|(block, interval)| {
            (
                interval.start().minutes(),
                interval.end().minutes(),
                block.id,
            )
        });

        blocks.get(index.checked_sub(1)?).copied()
    }

    /// Returns how many planned blocks are still unresolved.
    ///
    /// This is the same set the shutdown flow asks about: blocks that were planned and
    /// never marked done, dropped or moved.
    #[must_use]
    pub fn unfinished_count(&self) -> usize {
        self.blocks
            .iter()
            .filter(|block| block.is_unfinished())
            .count()
    }

    /// Whether the day has been closed.
    pub const fn is_closed(&self) -> bool {
        self.shutdown.is_some()
    }

    /// Whether the day carries a seeded plan that still needs confirmation.
    pub const fn is_draft(&self) -> bool {
        self.seeded_from.is_some() && !self.confirmed
    }
}

/// One task for the backlog drawer.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskReadModel {
    /// Stable identifier.
    pub id: TaskId,
    /// Short title.
    pub title: String,
    /// Idea or mission.
    pub stage: Stage,
    /// Estimated minutes for a mission.
    pub estimate: Option<Minutes>,
    /// Preferred lane.
    pub lane_hint: Option<Lane>,
    /// Day on which this task is the keystone.
    pub keystone_day: Option<DayId>,
    /// Open, done or dropped.
    pub status: TaskStatus,
}

/// Compact numbers for one plot in the weekly garden.
#[derive(Clone, Debug, PartialEq)]
pub struct DaySummary {
    /// Logical day.
    pub date: DayId,
    /// Planned minutes inside the window.
    pub planned_minutes: u16,
    /// Actual minutes per lane, in [`Lane::ALL`] order.
    pub actual_minutes: [u16; 3],
    /// Blocks marked done, per lane.
    pub done: [u16; 3],
    /// Actual-only minutes.
    pub unplanned_minutes: u16,
    /// Whether the day has a keystone.
    pub has_keystone: bool,
    /// Title of the keystone mission, if one is set.
    pub keystone_title: Option<String>,
    /// Whether the keystone mission is done.
    pub keystone_done: bool,
    /// Whether the day has any planned block.
    pub has_plan: bool,
    /// Whether the day closed at shutdown.
    pub closed: bool,
}

/// One ISO week of summaries.
#[derive(Clone, Debug, PartialEq)]
pub struct WeekReadModel {
    /// Week these summaries belong to.
    pub week: IsoWeek,
    /// Seven summaries, Monday first.
    pub days: Vec<DaySummary>,
}

impl WeekReadModel {
    /// Adds the actual minutes of every lane, in [`Lane::ALL`] order.
    pub fn lane_minutes(&self) -> [u16; 3] {
        let mut totals = [0u16; 3];

        for day in &self.days {
            for (total, minutes) in totals.iter_mut().zip(day.actual_minutes) {
                *total = total.saturating_add(minutes);
            }
        }

        totals
    }

    /// Adds the planned minutes of every day.
    pub fn planned_minutes(&self) -> u16 {
        self.days
            .iter()
            .fold(0u16, |total, day| total.saturating_add(day.planned_minutes))
    }

    /// Returns the number of days that already have events.
    pub fn active_days(&self) -> usize {
        self.days
            .iter()
            .filter(|day| day.has_plan || day.actual_minutes.iter().any(|minutes| *minutes > 0))
            .count()
    }
}

/// The whole projected state: days and tasks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Projection {
    days: BTreeMap<DayId, Day>,
    tasks: BTreeMap<TaskId, Task>,
    settings: BTreeMap<String, String>,
}

impl Projection {
    /// Replays a log into a projection.
    pub fn replay(events: &[EventEnvelope]) -> Self {
        let mut projection = Self::default();

        for envelope in events {
            projection.apply(envelope);
        }

        projection
    }

    /// Applies one envelope.
    pub fn apply(&mut self, envelope: &EventEnvelope) {
        match &envelope.payload {
            Event::DayOpened { window } => {
                let day = self.day_mut(envelope.day);
                day.window = *window;
            }
            Event::DayWindowChanged { window } => {
                let day = self.day_mut(envelope.day);
                day.window = *window;
            }
            Event::DaySeeded { from } => {
                let day = self.day_mut(envelope.day);
                day.seeded_from = Some(*from);
                day.confirmed = false;
            }
            Event::DayConfirmed => {
                self.day_mut(envelope.day).confirmed = true;
            }
            Event::BlockPlanned {
                block,
                interval,
                lane,
                task,
                note,
            } => {
                let day = self.day_mut(envelope.day);
                let entry = day.blocks.entry(*block).or_insert_with(|| Block {
                    id: *block,
                    day: envelope.day,
                    planned: None,
                    actual: None,
                    started_at: None,
                    lane: *lane,
                    task: *task,
                    state: BlockState::Planned,
                    note: note.clone(),
                });

                entry.planned = Some(*interval);
                entry.lane = *lane;
                entry.task = *task;
                entry.note = note.clone();
            }
            Event::BlockLogged {
                block,
                interval,
                lane,
                task,
                note,
            } => {
                let day = self.day_mut(envelope.day);
                day.blocks.insert(
                    *block,
                    Block {
                        id: *block,
                        day: envelope.day,
                        planned: None,
                        actual: Some(*interval),
                        started_at: None,
                        lane: *lane,
                        task: *task,
                        state: BlockState::Done,
                        note: note.clone(),
                    },
                );
            }
            Event::BlockResized { block, interval }
            | Event::BlockMoved {
                block, interval, ..
            } => {
                if let Some(entry) = self
                    .days
                    .get_mut(&envelope.day)
                    .and_then(|day| day.blocks.get_mut(block))
                {
                    entry.planned = Some(*interval);
                }
            }
            Event::BlockStarted { block, at } => {
                if let Some(entry) = self
                    .days
                    .get_mut(&envelope.day)
                    .and_then(|day| day.blocks.get_mut(block))
                {
                    entry.started_at = Some(*at);
                    entry.state = BlockState::Active;
                }
            }
            Event::BlockStopped { block, at } => {
                if let Some(entry) = self
                    .days
                    .get_mut(&envelope.day)
                    .and_then(|day| day.blocks.get_mut(block))
                {
                    if let Some(start) = entry.started_at {
                        if start != *at {
                            entry.actual = verdant_domain::Interval::new(start, *at).ok();
                        }
                    }
                }
            }
            Event::BlockMarked { block, outcome } => {
                if let Some(entry) = self
                    .days
                    .get_mut(&envelope.day)
                    .and_then(|day| day.blocks.get_mut(block))
                {
                    entry.state = match outcome {
                        verdant_domain::Outcome::Done => BlockState::Done,
                        verdant_domain::Outcome::Moved => BlockState::Moved,
                        verdant_domain::Outcome::Dropped => BlockState::Dropped,
                    };
                }
            }
            Event::BlockRetitled { block, note } => {
                if let Some(entry) = self
                    .days
                    .get_mut(&envelope.day)
                    .and_then(|day| day.blocks.get_mut(block))
                {
                    entry.note = Some(note.clone());
                }
            }
            Event::TaskRetitled { task, title } => {
                if let Some(entry) = self.tasks.get_mut(task) {
                    entry.title = title.clone();
                }
            }
            Event::TaskCaptured { task, title } => {
                self.tasks.insert(
                    *task,
                    Task {
                        id: *task,
                        title: title.clone(),
                        stage: Stage::Idea,
                        estimate: None,
                        lane_hint: None,
                        keystone_day: None,
                        status: TaskStatus::Open,
                        created_at: envelope.at,
                        done_at: None,
                        notes: None,
                    },
                );
            }
            Event::TaskPromoted {
                task,
                estimate,
                lane,
            } => {
                if let Some(entry) = self.tasks.get_mut(task) {
                    entry.stage = Stage::Mission;
                    entry.estimate = Some(*estimate);
                    entry.lane_hint = Some(*lane);
                }
            }
            Event::TaskKeystoned { task, day } => {
                self.day_mut(*day);

                for entry in self.tasks.values_mut() {
                    if entry.keystone_day == Some(*day) {
                        entry.keystone_day = None;
                    }
                }

                if let Some(entry) = self.tasks.get_mut(task) {
                    entry.keystone_day = Some(*day);
                }
            }
            Event::TaskDone { task } => {
                if let Some(entry) = self.tasks.get_mut(task) {
                    entry.status = TaskStatus::Done;
                    entry.done_at = Some(envelope.at);
                }
            }
            Event::TaskDropped { task } => {
                if let Some(entry) = self.tasks.get_mut(task) {
                    entry.status = TaskStatus::Dropped;
                    entry.done_at = Some(envelope.at);
                    // A dropped mission cannot anchor the day anymore.
                    entry.keystone_day = None;
                }
            }
            Event::BreakTaken { minutes } => {
                let day = self.day_mut(envelope.day);
                day.break_minutes = day.break_minutes.saturating_add(minutes.0);
            }
            Event::UnplannedWork { minutes, .. } => {
                let day = self.day_mut(envelope.day);
                day.unplanned_minutes = day.unplanned_minutes.saturating_add(minutes.0);
            }
            Event::DayShutdown { at, note } => {
                let day = self.day_mut(envelope.day);

                if day.shutdown.is_none() {
                    day.shutdown = Some(Shutdown {
                        at: *at,
                        note: note.clone(),
                    });
                }
            }
            Event::GuardianSuggested { .. } | Event::GuardianAnswered { .. } => {}
            Event::SettingsChanged { key, value } => {
                self.settings.insert(key.clone(), value.clone());
            }
        }
    }

    /// Returns the projected day, or `None` when no event mentions it.
    pub fn day(&self, date: DayId) -> Option<DayReadModel> {
        let day = self.days.get(&date)?;
        let keystone_task = self
            .tasks
            .values()
            .find(|task| task.keystone_day == Some(date));
        let keystone = keystone_task.map(|task| task.id);
        let keystone_title = keystone_task.map(|task| task.title.clone());
        let keystone_done = keystone_task
            .map(|task| task.status == TaskStatus::Done)
            .unwrap_or(false);

        let mut blocks: Vec<BlockReadModel> = day
            .blocks
            .values()
            .map(|block| self.block(block, keystone))
            .collect();

        blocks.sort_by_key(|block| {
            (
                block
                    .planned
                    .or(block.actual)
                    .map(|interval| interval.start().minutes())
                    .unwrap_or(0),
                block.id,
            )
        });

        Some(DayReadModel {
            date,
            window: day.window,
            seed: day.garden_seed,
            seeded_from: day.seeded_from,
            confirmed: day.confirmed,
            blocks,
            keystone,
            keystone_title,
            keystone_done,
            shutdown: day.shutdown.clone(),
            break_minutes: day.break_minutes,
            unplanned_minutes: day.unplanned_minutes,
        })
    }

    /// Returns compact numbers for one plot, zeroed when the day has no events.
    pub fn summary(&self, date: DayId) -> DaySummary {
        self.day(date)
            .as_ref()
            .map(summarize)
            .unwrap_or_else(|| DaySummary {
                date,
                planned_minutes: 0,
                actual_minutes: [0; 3],
                done: [0; 3],
                unplanned_minutes: 0,
                has_keystone: false,
                keystone_title: None,
                keystone_done: false,
                has_plan: false,
                closed: false,
            })
    }

    /// Returns the week summaries, Monday first. Days without events stay empty.
    pub fn week(&self, week: IsoWeek) -> WeekReadModel {
        let days = week
            .days()
            .into_iter()
            .map(|day| self.summary(day))
            .collect();

        WeekReadModel { week, days }
    }

    /// Returns every open task, ideas before missions.
    pub fn backlog(&self) -> Vec<TaskReadModel> {
        let mut tasks: Vec<TaskReadModel> = self
            .tasks
            .values()
            .filter(|task| task.status == TaskStatus::Open)
            .map(|task| TaskReadModel {
                id: task.id,
                title: task.title.clone(),
                stage: task.stage,
                estimate: task.estimate,
                lane_hint: task.lane_hint,
                keystone_day: task.keystone_day,
                status: task.status,
            })
            .collect();

        tasks.sort_by(|left, right| {
            left.stage
                .cmp(&right.stage)
                .then_with(|| left.title.cmp(&right.title))
        });

        tasks
    }

    /// Returns the number of days with at least one event.
    pub fn day_count(&self) -> usize {
        self.days.len()
    }

    /// Iterates the projected days.
    pub fn day_entries(&self) -> impl Iterator<Item = &Day> {
        self.days.values()
    }

    /// Iterates the projected tasks.
    pub fn task_entries(&self) -> impl Iterator<Item = &Task> {
        self.tasks.values()
    }

    /// Returns the last value written for a setting key.
    pub fn setting(&self, key: &str) -> Option<&str> {
        self.settings.get(key).map(String::as_str)
    }

    /// Iterates the projected settings.
    pub fn setting_entries(&self) -> impl Iterator<Item = (&String, &String)> {
        self.settings.iter()
    }

    fn block(&self, block: &Block, keystone: Option<TaskId>) -> BlockReadModel {
        let title = block
            .task
            .and_then(|id| self.tasks.get(&id))
            .map(|task| task.title.clone())
            .or_else(|| block.note.clone());

        BlockReadModel {
            id: block.id,
            title,
            note: block.note.clone(),
            planned: block.planned,
            actual: block.actual,
            started_at: block.started_at,
            lane: block.lane,
            task: block.task,
            state: block.state,
            keystone: block.task.is_some() && block.task == keystone,
            unplanned: block.is_unplanned(),
        }
    }

    fn day_mut(&mut self, date: DayId) -> &mut Day {
        self.days.entry(date).or_insert_with(|| Day::empty(date))
    }
}

/// Builds compact plot numbers from a day read model.
pub fn summarize(day: &DayReadModel) -> DaySummary {
    let mut actual_minutes = [0u16; 3];
    let mut done = [0u16; 3];
    let mut unplanned = 0u16;

    for block in &day.blocks {
        let lane = block.lane.index();

        if let Some(actual) = block.actual {
            actual_minutes[lane] = actual_minutes[lane].saturating_add(actual.duration().0);

            if block.unplanned {
                unplanned = unplanned.saturating_add(actual.duration().0);
            }
        }

        if block.state == BlockState::Done {
            done[lane] = done[lane].saturating_add(1);
        }
    }

    DaySummary {
        date: day.date,
        planned_minutes: day.allocated_minutes().0,
        actual_minutes,
        done,
        unplanned_minutes: unplanned,
        has_keystone: day.keystone.is_some(),
        keystone_title: day.keystone_title.clone(),
        keystone_done: day.keystone_done,
        has_plan: day.blocks.iter().any(|block| block.planned.is_some()),
        closed: day.is_closed(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::OffsetDateTime;
    use uuid::Uuid;
    use verdant_domain::{Event, Interval};

    fn day(text: &str) -> DayId {
        DayId::parse_iso(text).expect("valid date")
    }

    fn envelope(date: DayId, payload: Event) -> EventEnvelope {
        EventEnvelope::new(
            Uuid::now_v7(),
            OffsetDateTime::now_utc(),
            date,
            verdant_domain::Actor::User,
            payload,
        )
    }

    fn interval(start: u16, end: u16) -> Interval {
        Interval::from_minutes(start, end).expect("valid interval")
    }

    #[test]
    fn planned_and_actual_blocks_are_projected() {
        let date = day("2026-11-19");
        let block = BlockId::now();
        let task = TaskId::now();

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::TaskCaptured {
                    task,
                    title: "Write".to_owned(),
                },
            ),
            envelope(
                date,
                Event::TaskPromoted {
                    task,
                    estimate: Minutes(90),
                    lane: Lane::Focus,
                },
            ),
            envelope(
                date,
                Event::BlockPlanned {
                    block,
                    interval: interval(540, 630),
                    lane: Lane::Focus,
                    task: Some(task),
                    note: None,
                },
            ),
            envelope(
                date,
                Event::BlockPlanned {
                    block: BlockId::now(),
                    interval: interval(660, 690),
                    lane: Lane::Shallow,
                    task: None,
                    note: None,
                },
            ),
        ]);

        let model = projection.day(date).expect("day exists");

        assert_eq!(model.blocks.len(), 2);
        assert_eq!(model.blocks[0].title.as_deref(), Some("Write"));
        assert_eq!(model.allocated_minutes(), Minutes(120));
        assert_eq!(model.buffer_minutes(), Minutes(840));
    }

    #[test]
    fn a_dropped_block_returns_its_minutes_to_the_buffer() {
        let date = day("2026-11-19");
        let block = BlockId::now();

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::BlockPlanned {
                    block,
                    interval: interval(540, 630),
                    lane: Lane::Focus,
                    task: None,
                    note: None,
                },
            ),
            envelope(
                date,
                Event::BlockMarked {
                    block,
                    outcome: verdant_domain::Outcome::Dropped,
                },
            ),
        ]);

        let model = projection.day(date).expect("day exists");

        assert_eq!(model.allocated_minutes(), Minutes(0));
        assert_eq!(model.buffer_minutes(), Minutes(960));
    }

    #[test]
    fn the_first_free_start_skips_planned_blocks() {
        let date = day("2026-11-19");

        let projection = Projection::replay(&[envelope(
            date,
            Event::BlockPlanned {
                block: BlockId::now(),
                interval: interval(420, 540),
                lane: Lane::Focus,
                task: None,
                note: None,
            },
        )]);

        let model = projection.day(date).expect("day exists");

        assert_eq!(
            model.first_free_start(Minutes(60)),
            MinuteOfDay::from_clock(9, 0).expect("valid time")
        );
    }

    #[test]
    fn dropped_blocks_free_their_slot_and_leave_the_index() {
        let date = day("2026-11-19");
        let dropped = BlockId::now();
        let first = BlockId::now();
        let second = BlockId::now();

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::BlockPlanned {
                    block: dropped,
                    interval: interval(420, 480),
                    lane: Lane::Focus,
                    task: None,
                    note: None,
                },
            ),
            envelope(
                date,
                Event::BlockMarked {
                    block: dropped,
                    outcome: verdant_domain::Outcome::Dropped,
                },
            ),
            envelope(
                date,
                Event::BlockPlanned {
                    block: first,
                    interval: interval(540, 600),
                    lane: Lane::Focus,
                    task: None,
                    note: None,
                },
            ),
            envelope(
                date,
                Event::BlockPlanned {
                    block: second,
                    interval: interval(600, 660),
                    lane: Lane::Focus,
                    task: None,
                    note: None,
                },
            ),
        ]);

        let model = projection.day(date).expect("day exists");

        assert_eq!(
            model.first_free_start(Minutes(60)),
            MinuteOfDay::from_clock(7, 0).expect("valid time")
        );
        assert_eq!(
            model.planned_block(1).map(|(block, _)| block.id),
            Some(first)
        );
        assert_eq!(
            model.planned_block(2).map(|(block, _)| block.id),
            Some(second)
        );
        assert!(model.planned_block(3).is_none());
        assert!(model.planned_block(0).is_none());
    }

    #[test]
    fn keystone_is_unique_per_day() {
        let date = day("2026-11-19");
        let first = TaskId::now();
        let second = TaskId::now();

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::TaskCaptured {
                    task: first,
                    title: "First".to_owned(),
                },
            ),
            envelope(
                date,
                Event::TaskCaptured {
                    task: second,
                    title: "Second".to_owned(),
                },
            ),
            envelope(
                date,
                Event::TaskKeystoned {
                    task: first,
                    day: date,
                },
            ),
            envelope(
                date,
                Event::TaskKeystoned {
                    task: second,
                    day: date,
                },
            ),
        ]);

        let model = projection.day(date).expect("day exists");

        assert_eq!(model.keystone, Some(second));
    }

    #[test]
    fn a_seeded_day_stays_a_draft_until_it_is_confirmed() {
        let date = day("2026-11-20");
        let from = day("2026-11-19");
        let seeded = Projection::replay(&[envelope(date, Event::DaySeeded { from })]);

        assert!(seeded.day(date).expect("day exists").is_draft());

        let mut confirmed = seeded.clone();
        confirmed.apply(&envelope(date, Event::DayConfirmed));
        let model = confirmed.day(date).expect("day exists");

        assert!(!model.is_draft());
        assert!(model.confirmed);
        assert_eq!(model.seeded_from, Some(from));
    }

    #[test]
    fn shutdown_is_idempotent() {
        let date = day("2026-11-19");
        let at = verdant_domain::MinuteOfDay::from_clock(18, 0).expect("valid minute");

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::DayShutdown {
                    at,
                    note: Some("Enough for today.".to_owned()),
                },
            ),
            envelope(
                date,
                Event::DayShutdown {
                    at,
                    note: Some("Second attempt.".to_owned()),
                },
            ),
        ]);

        let model = projection.day(date).expect("day exists");

        assert!(model.is_closed());
        assert_eq!(
            model
                .shutdown
                .as_ref()
                .and_then(|shutdown| shutdown.note.as_deref()),
            Some("Enough for today.")
        );
    }

    #[test]
    fn week_summary_counts_actual_minutes_per_lane() {
        let monday = day("2026-11-16");
        let week = IsoWeek::of(monday);
        let focus = BlockId::now();
        let rest = BlockId::now();

        let projection = Projection::replay(&[
            envelope(
                monday,
                Event::BlockLogged {
                    block: focus,
                    interval: interval(540, 630),
                    lane: Lane::Focus,
                    task: None,
                    note: None,
                },
            ),
            envelope(
                monday,
                Event::BlockLogged {
                    block: rest,
                    interval: interval(720, 750),
                    lane: Lane::Rest,
                    task: None,
                    note: None,
                },
            ),
        ]);

        let model = projection.week(week);
        let lanes = model.lane_minutes();

        assert_eq!(model.days.len(), 7);
        assert_eq!(lanes, [90, 0, 30]);
        assert_eq!(model.days[0].done, [1, 0, 1]);
    }

    #[test]
    fn backlog_lists_ideas_before_missions() {
        let date = day("2026-11-19");
        let idea = TaskId::now();
        let mission = TaskId::now();

        let projection = Projection::replay(&[
            envelope(
                date,
                Event::TaskCaptured {
                    task: mission,
                    title: "Mission".to_owned(),
                },
            ),
            envelope(
                date,
                Event::TaskPromoted {
                    task: mission,
                    estimate: Minutes(25),
                    lane: Lane::Shallow,
                },
            ),
            envelope(
                date,
                Event::TaskCaptured {
                    task: idea,
                    title: "Idea".to_owned(),
                },
            ),
        ]);

        let tasks = projection.backlog();

        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].stage, Stage::Idea);
        assert_eq!(tasks[1].stage, Stage::Mission);
    }
}
