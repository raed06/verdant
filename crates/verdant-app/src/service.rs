//! The application service: one entry point for every driver.
//!
//! Each method validates a command, appends one or more events and lets the store update
//! its projections in the same transaction. The UI calls these methods; it never sees SQL.

use time::OffsetDateTime;
use verdant_domain::{
    Actor, BlockId, BlockState, Day, DayId, Event, GuardianCommand, Interval, IsoWeek, Lane,
    MinuteOfDay, Minutes, MoveReason, Outcome, Stage, SuggestionAnswer, SuggestionId, TaskId,
    UnresolvedPolicy, MINUTES_PER_DAY,
};

use crate::commands::{
    AnswerSuggestion, CaptureIdea, CloseWeek, CompleteOnboarding, ConfirmMorning, LogUnplanned,
    MarkBlock, MoveBlock, PlanBlock, PromoteIdea, RecordActual, ResizeBlock, RetitleBlock,
    SeedTomorrow, SetKeystone, ShiftDay, ShutdownDay, StartBlock, StopBlock, TakeBreak,
};
use crate::error::AppError;
use crate::export::{day_markdown, ExportCopy};
use crate::guardian::{Guardian, GuardianContext, GuardianReadModel, NoGuardian, Suggestion};
use crate::ports::{Clock, EventStore, IdGen};
use crate::projection::{BlockReadModel, DayReadModel, TaskReadModel, WeekReadModel};

/// Setting key written once the first-run wizard is finished.
const ONBOARDING_SETTING: &str = "onboarding.completed";

/// Shortest window the wizard accepts, so the garden has room for a real day.
const MINIMUM_WINDOW: Minutes = Minutes(4 * 60);

/// What a week close actually did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedWeek {
    /// Days that were open and are now closed, Monday first.
    pub closed: Vec<DayId>,
    /// Days that had no events, were already closed or came after `until`.
    pub skipped: Vec<DayId>,
    /// Recorded closing minute for the days in `closed`.
    pub at: MinuteOfDay,
    /// Blocks carried to the day after the last closed day.
    pub moved: usize,
    /// Blocks abandoned.
    pub dropped: usize,
    /// Blocks left unfinished in their closed days.
    pub kept: usize,
    /// Day that received the moved blocks, when any moved.
    pub carried_to: Option<DayId>,
}

/// Use cases and read access for the presentation layer.
pub struct AppService {
    store: Box<dyn EventStore>,
    clock: Box<dyn Clock>,
    ids: Box<dyn IdGen>,
    guardian: Box<dyn Guardian>,
}

impl AppService {
    /// Wires the service to a store, a clock and an identifier generator.
    pub fn new(store: Box<dyn EventStore>, clock: Box<dyn Clock>, ids: Box<dyn IdGen>) -> Self {
        Self {
            store,
            clock,
            ids,
            guardian: Box::new(NoGuardian),
        }
    }

    /// Replaces the guardian engine. Used by the composition root and by tests.
    pub fn with_guardian(mut self, guardian: Box<dyn Guardian>) -> Self {
        self.guardian = guardian;
        self
    }

    /// Returns the current instant.
    pub fn now(&self) -> OffsetDateTime {
        self.clock.now()
    }

    /// Returns the current logical day.
    pub fn today(&self) -> DayId {
        self.clock.today()
    }

    /// Loads one day, or `None` when it has no events.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read.
    pub fn load_day(&self, day: DayId) -> Result<Option<DayReadModel>, AppError> {
        Ok(self.store.read_day(day)?)
    }

    /// Loads one ISO week of summaries.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read.
    pub fn load_week(&self, week: IsoWeek) -> Result<WeekReadModel, AppError> {
        Ok(self.store.read_week(week)?)
    }

    /// Renders one day as Markdown through the caller's localized copy.
    ///
    /// A day without events exports as an empty day instead of failing, so the same use
    /// case works for `today`, `tomorrow` and a future draft.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read.
    pub fn export_markdown(&self, day: DayId, copy: &dyn ExportCopy) -> Result<String, AppError> {
        let model = self
            .store
            .read_day(day)?
            .unwrap_or_else(|| DayReadModel::empty(day));

        Ok(day_markdown(&model, copy))
    }

    /// Loads the open backlog, ideas first.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read.
    pub fn load_backlog(&self) -> Result<Vec<TaskReadModel>, AppError> {
        Ok(self.store.read_backlog()?)
    }

    /// Returns the number of stored events.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read.
    pub fn count_events(&self) -> Result<u64, AppError> {
        Ok(self.store.count_events()?)
    }

    /// Whether the first-run wizard has already been completed.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the setting cannot be read.
    pub fn onboarding_completed(&self) -> Result<bool, AppError> {
        Ok(self.store.read_setting(ONBOARDING_SETTING)?.as_deref() == Some("true"))
    }

    /// Turns the wizard's answers into ordinary events.
    ///
    /// The window, the keystone and the first mission are written in one batch. Calling
    /// it again after the wizard is done is a no-op, so a duplicated click cannot create
    /// duplicate missions.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::EmptyTitle`] when a title is blank and
    /// [`AppError::InvalidWindow`] when the window crosses midnight or is too short.
    pub fn complete_onboarding(&mut self, command: CompleteOnboarding) -> Result<(), AppError> {
        if self.onboarding_completed()? {
            return Ok(());
        }

        let keystone = command.keystone.trim();
        let mission = command.mission.trim();

        if keystone.is_empty() || mission.is_empty() {
            return Err(AppError::EmptyTitle);
        }

        if command.window.crosses_midnight() || command.window.duration() < MINIMUM_WINDOW {
            return Err(AppError::InvalidWindow);
        }

        let keystone_id = TaskId(self.ids.next());
        let mission_id = TaskId(self.ids.next());

        self.commit_many(
            command.day,
            vec![
                Event::DayWindowChanged {
                    window: command.window,
                },
                Event::TaskCaptured {
                    task: keystone_id,
                    title: keystone.to_owned(),
                },
                Event::TaskPromoted {
                    task: keystone_id,
                    estimate: Minutes(90),
                    lane: Lane::Focus,
                },
                Event::TaskKeystoned {
                    task: keystone_id,
                    day: command.day,
                },
                Event::TaskCaptured {
                    task: mission_id,
                    title: mission.to_owned(),
                },
                Event::TaskPromoted {
                    task: mission_id,
                    estimate: Minutes(60),
                    lane: Lane::Focus,
                },
                Event::SettingsChanged {
                    key: ONBOARDING_SETTING.to_owned(),
                    value: "true".to_owned(),
                },
            ],
        )
    }

    /// Drops projections and replays the event log.
    ///
    /// The append path already replays on every write, so this is a maintenance command
    /// for the CLI. It does not change the log or any read model.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the rebuild fails.
    pub fn rebuild(&mut self) -> Result<(), AppError> {
        Ok(self.store.rebuild()?)
    }

    /// Opens a day, creating its reference window. Calling it twice is a no-op.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be written.
    pub fn open_day(&mut self, day: DayId) -> Result<(), AppError> {
        if self.store.read_day(day)?.is_some() {
            return Ok(());
        }

        let window = Day::empty(day).window;
        self.commit(day, Event::DayOpened { window })
    }

    /// Plans a new block.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayClosed`] when the day is closed,
    /// [`AppError::Overlap`] when the interval intersects another planned block,
    /// [`AppError::TaskNotMission`] when `task` is still an idea, and
    /// [`AppError::TaskNotFound`] when the task is not open.
    pub fn plan_block(&mut self, command: PlanBlock) -> Result<BlockId, AppError> {
        let day = self.day_for_write(command.day)?;

        if let Some(task) = command.task {
            self.require_mission(task)?;
        }

        if overlaps_planned(&day, command.interval, None) {
            return Err(AppError::Overlap);
        }

        let note = command
            .note
            .map(|note| note.trim().to_owned())
            .filter(|note| !note.is_empty());
        let block = BlockId(self.ids.next());
        self.commit(
            command.day,
            Event::BlockPlanned {
                block,
                interval: command.interval,
                lane: command.lane,
                task: command.task,
                note,
            },
        )?;

        Ok(block)
    }

    /// Records actual work that had no plan.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayClosed`] when the day is closed,
    /// [`AppError::Overlap`] when the interval intersects another actual block, and the task
    /// errors of [`Self::plan_block`].
    pub fn log_unplanned(&mut self, command: LogUnplanned) -> Result<BlockId, AppError> {
        let day = self.day_for_write(command.day)?;

        if let Some(task) = command.task {
            self.require_mission(task)?;
        }

        if overlaps_actual(&day, command.interval, None) {
            return Err(AppError::Overlap);
        }

        let note = command
            .note
            .map(|note| note.trim().to_owned())
            .filter(|note| !note.is_empty());
        let block = BlockId(self.ids.next());
        self.commit(
            command.day,
            Event::BlockLogged {
                block,
                interval: command.interval,
                lane: command.lane,
                task: command.task,
                note,
            },
        )?;

        Ok(block)
    }

    /// Records the actual interval of an existing planned block.
    ///
    /// This is the manual recorder: the user says "this happened from 09:05 to 09:55".
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotFound`] when the block does not exist,
    /// [`AppError::DayClosed`] when the day is closed, and [`AppError::Overlap`] when the
    /// interval intersects another actual block.
    pub fn record_actual(&mut self, command: RecordActual) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        find_block(&day, command.block)?;

        if overlaps_actual(&day, command.interval, Some(command.block)) {
            return Err(AppError::Overlap);
        }

        self.commit_many(
            command.day,
            vec![
                Event::BlockStarted {
                    block: command.block,
                    at: command.interval.start(),
                },
                Event::BlockStopped {
                    block: command.block,
                    at: command.interval.end(),
                },
            ],
        )
    }

    /// Starts recording a block at the current minute.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotFound`], [`AppError::BlockFinished`] when the block is
    /// already done or dropped, and [`AppError::DayClosed`].
    pub fn start_block(&mut self, command: StartBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;

        if matches!(
            block.state,
            BlockState::Done | BlockState::Dropped | BlockState::Moved
        ) {
            return Err(AppError::BlockFinished);
        }

        self.commit(
            command.day,
            Event::BlockStarted {
                block: block.id,
                at: command.at,
            },
        )
    }

    /// Stops recording a block at the current minute.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotStarted`] when recording never started, and
    /// [`AppError::DayClosed`] when the day is closed.
    pub fn stop_block(&mut self, command: StopBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;
        let started = block.started_at.ok_or(AppError::BlockNotStarted)?;

        if command.at <= started {
            return Err(AppError::InvalidInterval);
        }

        self.commit(
            command.day,
            Event::BlockStopped {
                block: block.id,
                at: command.at,
            },
        )
    }

    /// Marks a block done, moved or dropped.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockFinished`] when the block already ended, and
    /// [`AppError::DayClosed`].
    pub fn mark_block(&mut self, command: MarkBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;

        if matches!(
            block.state,
            BlockState::Done | BlockState::Dropped | BlockState::Moved
        ) {
            return Err(AppError::BlockFinished);
        }

        self.commit(
            command.day,
            Event::BlockMarked {
                block: block.id,
                outcome: command.outcome,
            },
        )
    }

    /// Changes the title of a block.
    ///
    /// A mission-backed block renames the mission, so every block that carries it shows
    /// the new title. A free-text block only rewrites its own note.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotFound`], [`AppError::EmptyTitle`] and
    /// [`AppError::DayClosed`].
    pub fn retitle_block(&mut self, command: RetitleBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;
        let title = command.title.trim().to_owned();

        if title.is_empty() {
            return Err(AppError::EmptyTitle);
        }

        match block.task {
            Some(task) => self.commit(command.day, Event::TaskRetitled { task, title }),
            None => self.commit(
                command.day,
                Event::BlockRetitled {
                    block: block.id,
                    note: title,
                },
            ),
        }
    }

    /// Resizes a planned block.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotFound`], [`AppError::Overlap`], and
    /// [`AppError::DayClosed`].
    pub fn resize_block(&mut self, command: ResizeBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;

        if overlaps_planned(&day, command.interval, Some(block.id)) {
            return Err(AppError::Overlap);
        }

        self.commit(
            command.day,
            Event::BlockResized {
                block: block.id,
                interval: command.interval,
            },
        )
    }

    /// Moves a planned block.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::BlockNotFound`], [`AppError::Overlap`], and
    /// [`AppError::DayClosed`].
    pub fn move_block(&mut self, command: MoveBlock) -> Result<(), AppError> {
        let day = self.day_for_write(command.day)?;
        let block = find_block(&day, command.block)?;

        if overlaps_planned(&day, command.interval, Some(block.id)) {
            return Err(AppError::Overlap);
        }

        self.commit(
            command.day,
            Event::BlockMoved {
                block: block.id,
                interval: command.interval,
                reason: command.reason,
            },
        )
    }

    /// Shifts every unstarted planned block by `delta` minutes in one batch.
    ///
    /// The whole plan moves together, so its internal spacing is preserved. Blocks that
    /// already started, finished or belong to the Actual column stay where they are.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayClosed`] when the day is closed,
    /// [`AppError::InvalidInterval`] when any shifted block would leave the day, and
    /// [`AppError::Overlap`] when a shifted block would intersect a block that stays put.
    pub fn shift_day(&mut self, command: ShiftDay) -> Result<(), AppError> {
        let events = self.shift_events(command.day, command.delta, MoveReason::Replan)?;

        if events.is_empty() {
            return Ok(());
        }

        self.commit_days(events)
    }

    /// Builds the batch that shifts every unstarted planned block.
    fn shift_events(
        &mut self,
        day: DayId,
        delta: i16,
        reason: MoveReason,
    ) -> Result<DayEvents, AppError> {
        let model = self.day_for_write(day)?;

        if delta == 0 {
            return Ok(Vec::new());
        }

        let delta = i32::from(delta);
        let mut shifted = Vec::new();

        for block in &model.blocks {
            if block.state != BlockState::Planned || block.started_at.is_some() {
                continue;
            }
            let Some(planned) = block.planned else {
                continue;
            };
            let start = i32::from(planned.start().minutes()) + delta;
            let end = i32::from(planned.end().minutes()) + delta;

            if start < 0 || end > i32::from(MINUTES_PER_DAY) {
                return Err(AppError::InvalidInterval);
            }

            let interval = Interval::from_minutes(start as u16, end as u16)
                .map_err(|_| AppError::InvalidInterval)?;
            shifted.push((block.id, interval));
        }

        if shifted.is_empty() {
            return Ok(Vec::new());
        }

        // The shifted blocks keep their relative order, so only blocks that stay put can
        // create a new collision.
        for (_, interval) in &shifted {
            let blocked = model.blocks.iter().any(|block| {
                !shifted.iter().any(|(id, _)| *id == block.id)
                    && !matches!(block.state, BlockState::Dropped | BlockState::Moved)
                    && block
                        .planned
                        .is_some_and(|planned| planned.overlaps(*interval))
            });

            if blocked {
                return Err(AppError::Overlap);
            }
        }

        Ok(shifted
            .into_iter()
            .map(|(block, interval)| {
                (
                    day,
                    Event::BlockMoved {
                        block,
                        interval,
                        reason,
                    },
                )
            })
            .collect())
    }

    /// Captures an idea in the backlog.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::EmptyTitle`] when the trimmed title is empty.
    pub fn capture_idea(&mut self, command: CaptureIdea) -> Result<TaskId, AppError> {
        let title = command.title.trim().to_owned();

        if title.is_empty() {
            return Err(AppError::EmptyTitle);
        }

        let task = TaskId(self.ids.next());
        self.commit(self.today(), Event::TaskCaptured { task, title })?;

        Ok(task)
    }

    /// Promotes an idea to a mission.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TaskNotFound`], [`AppError::TaskNotIdea`] when the task is already
    /// a mission, and [`AppError::InvalidEstimate`] when the estimate is zero.
    pub fn promote_idea(&mut self, command: PromoteIdea) -> Result<(), AppError> {
        if command.estimate == Minutes::ZERO {
            return Err(AppError::InvalidEstimate);
        }

        let task = self.open_task(command.task)?;

        if task.stage != Stage::Idea {
            return Err(AppError::TaskNotIdea);
        }

        self.commit(
            self.today(),
            Event::TaskPromoted {
                task: command.task,
                estimate: command.estimate,
                lane: command.lane,
            },
        )
    }

    /// Sets the keystone mission of a day, replacing the previous one.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TaskNotMission`] when the task is an idea, and
    /// [`AppError::DayClosed`].
    pub fn set_keystone(&mut self, command: SetKeystone) -> Result<(), AppError> {
        self.day_for_write(command.day)?;
        self.require_mission(command.task)?;

        self.commit(
            command.day,
            Event::TaskKeystoned {
                task: command.task,
                day: command.day,
            },
        )
    }

    /// Completes a mission.
    ///
    /// Closing a mission is a backlog action, so it is recorded on today whatever day the
    /// day page is showing. The mission leaves the open backlog; its planned blocks keep
    /// their place on the timeline.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TaskNotMission`] when the task is an idea and
    /// [`AppError::TaskNotFound`] when it is not open.
    pub fn complete_task(&mut self, task: TaskId) -> Result<(), AppError> {
        self.require_mission(task)?;
        self.commit(self.today(), Event::TaskDone { task })
    }

    /// Abandons an open task.
    ///
    /// Ideas and missions can both be dropped, which is how the backlog is pruned when an
    /// item no longer matters. Like [`complete_task`](Self::complete_task), it is recorded
    /// on today and does not depend on the selected day being open.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::TaskNotFound`] when the task is not open.
    pub fn drop_task(&mut self, task: TaskId) -> Result<(), AppError> {
        self.open_task(task)?;
        self.commit(self.today(), Event::TaskDropped { task })
    }

    /// Records a break.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayClosed`] when the day is closed.
    pub fn take_break(&mut self, command: TakeBreak) -> Result<(), AppError> {
        self.day_for_write(command.day)?;
        self.commit(
            command.day,
            Event::BreakTaken {
                minutes: command.minutes,
            },
        )
    }

    /// Closes a day at the current minute and seeds tomorrow with the unfinished blocks.
    ///
    /// Closing is idempotent: a closed day accepts no new events. The resolution, the
    /// shutdown note and the draft for tomorrow are appended as one batch.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be written.
    pub fn shutdown_day(&mut self, command: ShutdownDay) -> Result<(), AppError> {
        self.close_day(command, None)
    }

    /// Closes a day at an explicit wall-clock minute.
    ///
    /// This is for reconstructing a close after the fact. The app always uses the
    /// current minute through [`shutdown_day`](Self::shutdown_day); the headless CLI
    /// exposes this variant as `close --at HH:MM`.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be written.
    pub fn shutdown_day_at(
        &mut self,
        command: ShutdownDay,
        at: MinuteOfDay,
    ) -> Result<(), AppError> {
        self.close_day(command, Some(at))
    }

    fn close_day(&mut self, command: ShutdownDay, at: Option<MinuteOfDay>) -> Result<(), AppError> {
        let events = self.shutdown_events(command, at)?;

        if events.is_empty() {
            return Ok(());
        }

        self.commit_days(events)
    }

    /// Closes every open day of one ISO week with a default policy.
    ///
    /// Days without events, days already closed and days after `until` are left
    /// untouched. `command.policies` overrides the default for individual dates.
    /// Unfinished blocks move to the day after the last closed day, which is the
    /// next Monday when the whole week closes. Every resolution and shutdown lands in one
    /// batch, so a week close either happens completely or not at all.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the store cannot be read or written.
    pub fn close_week(&mut self, command: CloseWeek) -> Result<ClosedWeek, AppError> {
        let at = command.at.unwrap_or_else(|| self.now_minute());
        let mut outcome = ClosedWeek {
            closed: Vec::new(),
            skipped: Vec::new(),
            at,
            moved: 0,
            dropped: 0,
            kept: 0,
            carried_to: None,
        };
        let mut open = Vec::new();

        for date in command.week.days() {
            match self.store.read_day(date)? {
                Some(model) if !model.is_closed() && date <= command.until => open.push(model),
                _ => outcome.skipped.push(date),
            }
        }

        let Some(last) = open.last().map(|model| model.date) else {
            return Ok(outcome);
        };

        let carry = last.next();
        let carry_model = match carry {
            Some(date) => self.store.read_day(date)?,
            None => None,
        };
        let carry_open = carry_model.as_ref().is_none_or(|model| !model.is_closed());
        let mut occupied: Vec<Interval> = carry_model
            .as_ref()
            .map(|model| {
                model
                    .blocks
                    .iter()
                    .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
                    .filter_map(|block| block.planned)
                    .collect()
            })
            .unwrap_or_default();
        let carry_planned = carry_model.as_ref().is_some_and(|model| {
            model.seeded_from.is_some()
                || model.blocks.iter().any(|block| {
                    block.planned.is_some()
                        && !matches!(block.state, BlockState::Dropped | BlockState::Moved)
                })
        });

        let mut events: DayEvents = Vec::new();
        let mut seed: DayEvents = Vec::new();

        for model in &open {
            let policy = command
                .policies
                .iter()
                .find(|override_policy| override_policy.day == model.date)
                .map_or(command.policy, |override_policy| override_policy.policy);

            for block in model.blocks.iter().filter(|block| block.is_unfinished()) {
                match policy {
                    UnresolvedPolicy::MoveToTomorrow => {
                        let (Some(date), true) = (carry, carry_open) else {
                            outcome.kept += 1;
                            continue;
                        };
                        let Some(interval) = block.planned else {
                            outcome.kept += 1;
                            continue;
                        };

                        if occupied.iter().any(|planned| planned.overlaps(interval)) {
                            outcome.kept += 1;
                            continue;
                        }

                        events.push((
                            model.date,
                            Event::BlockMarked {
                                block: block.id,
                                outcome: Outcome::Moved,
                            },
                        ));
                        seed.push((
                            date,
                            Event::BlockPlanned {
                                block: BlockId(self.ids.next()),
                                interval,
                                lane: block.lane,
                                task: block.task,
                                note: block.note.clone(),
                            },
                        ));
                        occupied.push(interval);
                        outcome.moved += 1;
                    }
                    UnresolvedPolicy::Drop => {
                        events.push((
                            model.date,
                            Event::BlockMarked {
                                block: block.id,
                                outcome: Outcome::Dropped,
                            },
                        ));
                        outcome.dropped += 1;
                    }
                    UnresolvedPolicy::Keep => outcome.kept += 1,
                }
            }

            events.push((model.date, Event::DayShutdown { at, note: None }));
            outcome.closed.push(model.date);
        }

        if outcome.moved > 0 {
            if !carry_planned {
                if let Some(date) = carry {
                    seed.insert(0, (date, Event::DaySeeded { from: last }));
                    seed.insert(
                        0,
                        (
                            date,
                            Event::DayOpened {
                                window: Day::empty(date).window,
                            },
                        ),
                    );
                }
            }

            events.extend(seed);
            outcome.carried_to = carry;
        }

        if !events.is_empty() {
            self.commit_days(events)?;
        }

        Ok(outcome)
    }

    /// Reads the guardian suggestion waiting for an answer.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the event log cannot be read.
    pub fn load_guardian(&self, day: DayId) -> Result<GuardianReadModel, AppError> {
        let events = self.store.load_day(day)?;
        Ok(crate::guardian::state(&events))
    }

    /// Runs the guardian rules and persists the next suggestion.
    ///
    /// A suggestion that still applies is kept, so repeated calls do not duplicate
    /// events. A suggestion whose rule no longer fires is retired and the next rule may
    /// speak. Rules that are muted for the day, or still cooling down after a dismissal,
    /// are skipped.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::Store`] when the log cannot be read or written.
    pub fn evaluate_guardian(&mut self, day: DayId) -> Result<GuardianReadModel, AppError> {
        let state = self.load_guardian(day)?;
        let active = state.suggestion.clone();
        let model = self
            .store
            .read_day(day)?
            .unwrap_or_else(|| DayReadModel::empty(day));
        let tasks = self.store.read_backlog()?;
        let yesterday = match day.previous() {
            Some(previous) => self.store.read_day(previous)?,
            None => None,
        };
        let now = self.clock.now();
        let context = GuardianContext {
            now: self.now_minute(),
            day: &model,
            yesterday: yesterday.as_ref(),
            tasks: &tasks,
        };
        let mut suggestions: Vec<Suggestion> = self
            .guardian
            .evaluate(&context)
            .into_iter()
            .filter(|suggestion| !state.suppressed.contains(&suggestion.rule))
            .filter(|suggestion| !state.is_cooling_down(suggestion.rule, now))
            .filter(|suggestion| {
                !(suggestion.command.is_advisory() && state.accepted.contains(&suggestion.rule))
            })
            .collect();

        suggestions.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.rule.cmp(&right.rule))
        });

        let still_applies = active.as_ref().is_some_and(|active| {
            suggestions
                .iter()
                .any(|fresh| fresh.rule == active.rule && fresh.command == active.command)
        });

        if still_applies {
            return Ok(state);
        }

        let retired_rule = active.as_ref().map(|active| active.rule);
        let winner = suggestions
            .into_iter()
            .find(|suggestion| Some(suggestion.rule) != retired_rule);
        let mut events = Vec::with_capacity(2);

        if let Some(active) = &active {
            events.push((
                day,
                Event::GuardianAnswered {
                    suggestion: active.id,
                    rule: active.rule,
                    answer: SuggestionAnswer::Dismissed,
                },
            ));
        }

        if let Some(suggestion) = winner {
            events.push((
                day,
                Event::GuardianSuggested {
                    suggestion: SuggestionId(self.ids.next()),
                    rule: suggestion.rule,
                    command: suggestion.command,
                    rationale_key: suggestion.rationale_key.to_owned(),
                },
            ));
        }

        if events.is_empty() {
            return Ok(state);
        }

        self.commit_days_as(Actor::Guardian, events)?;
        self.load_guardian(day)
    }

    /// Records the answer to the active suggestion and runs its command when accepted.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::SuggestionNotFound`] when the suggestion is no longer active,
    /// [`AppError::DayClosed`] when an accepted command needs an open day, and
    /// [`AppError::Store`] when the batch cannot be written.
    pub fn answer_suggestion(&mut self, command: AnswerSuggestion) -> Result<(), AppError> {
        let state = self.load_guardian(command.day)?;
        let suggestion = state.suggestion.ok_or(AppError::SuggestionNotFound)?;

        if suggestion.id != command.suggestion {
            return Err(AppError::SuggestionNotFound);
        }

        let mut events = vec![(
            command.day,
            Event::GuardianAnswered {
                suggestion: suggestion.id,
                rule: suggestion.rule,
                answer: command.answer,
            },
        )];

        if command.answer == SuggestionAnswer::Accepted {
            match suggestion.command {
                GuardianCommand::TakeBreak { minutes } => {
                    self.day_for_write(command.day)?;
                    events.push((command.day, Event::BreakTaken { minutes }));
                }
                GuardianCommand::ShutdownDay { day, policy } => {
                    events.extend(self.shutdown_events(
                        ShutdownDay {
                            day,
                            note: None,
                            policy,
                        },
                        None,
                    )?);
                }
                GuardianCommand::DeferBlock { day, block } => {
                    events.extend(self.defer_events(day, block)?);
                }
                GuardianCommand::MarkBlockDone { day, block } => {
                    let model = self.day_for_write(day)?;
                    let block = find_block(&model, block)?;

                    if matches!(
                        block.state,
                        BlockState::Done | BlockState::Dropped | BlockState::Moved
                    ) {
                        return Err(AppError::BlockFinished);
                    }

                    events.push((
                        day,
                        Event::BlockMarked {
                            block: block.id,
                            outcome: Outcome::Done,
                        },
                    ));
                }
                GuardianCommand::ShiftDay { day, delta } => {
                    events.extend(self.shift_events(day, delta, MoveReason::Drift)?);
                }
                GuardianCommand::ReviewBacklog | GuardianCommand::PlanTask { .. } => {}
            }
        }

        self.commit_days_as(Actor::Guardian, events)
    }

    /// Builds the batch that moves one block to the first free slot of the next day.
    ///
    /// The original block is marked as moved, so today's allocation drops immediately. The
    /// copy keeps the lane, task and note, and is placed in the next day's first gap long
    /// enough for it instead of at the same clock time.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayClosed`] when either day is closed,
    /// [`AppError::BlockFinished`] when the block already started or ended, and
    /// [`AppError::Overlap`] when tomorrow has no gap long enough.
    fn defer_events(&mut self, day: DayId, block: BlockId) -> Result<DayEvents, AppError> {
        let model = self.store.read_day(day)?.ok_or(AppError::DayNotFound)?;

        if model.is_closed() {
            return Err(AppError::DayClosed);
        }

        let block = find_block(&model, block)?;

        if !unfinished(&block) || block.started_at.is_some() {
            return Err(AppError::BlockFinished);
        }

        let planned = block.planned.ok_or(AppError::BlockNotFound)?;
        let tomorrow = day.next().ok_or(AppError::InvalidInterval)?;
        let tomorrow_model = self.store.read_day(tomorrow)?;

        if tomorrow_model
            .as_ref()
            .is_some_and(|model| model.is_closed())
        {
            return Err(AppError::DayClosed);
        }

        let window = tomorrow_model
            .as_ref()
            .map_or_else(|| Day::empty(tomorrow).window, |model| model.window);
        let occupied: Vec<Interval> = tomorrow_model
            .as_ref()
            .map(|model| {
                model
                    .blocks
                    .iter()
                    .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
                    .filter_map(|block| block.planned)
                    .collect()
            })
            .unwrap_or_default();
        let interval =
            first_free_interval(window, planned.duration(), &occupied).ok_or(AppError::Overlap)?;
        let tomorrow_planned = tomorrow_model.as_ref().is_some_and(|model| {
            model.seeded_from.is_some()
                || model.blocks.iter().any(|block| {
                    block.planned.is_some()
                        && !matches!(block.state, BlockState::Dropped | BlockState::Moved)
                })
        });
        let mut events = vec![(
            day,
            Event::BlockMarked {
                block: block.id,
                outcome: Outcome::Moved,
            },
        )];

        if !tomorrow_planned {
            events.push((tomorrow, Event::DayOpened { window }));
            events.push((tomorrow, Event::DaySeeded { from: day }));
        }

        events.push((
            tomorrow,
            Event::BlockPlanned {
                block: BlockId(self.ids.next()),
                interval,
                lane: block.lane,
                task: block.task,
                note: block.note.clone(),
            },
        ));

        Ok(events)
    }

    /// Builds the shutdown batch without writing it.
    fn shutdown_events(
        &mut self,
        command: ShutdownDay,
        at: Option<MinuteOfDay>,
    ) -> Result<Vec<(DayId, Event)>, AppError> {
        let existing = self.store.read_day(command.day)?;

        if existing.as_ref().is_some_and(|day| day.is_closed()) {
            return Ok(Vec::new());
        }

        let mut events = Vec::new();

        if let Some(model) = &existing {
            let (today, tomorrow) = self.resolution_events(model, command.policy)?;
            events.extend(today);
            events.extend(tomorrow);
        } else {
            events.push((
                command.day,
                Event::DayOpened {
                    window: Day::empty(command.day).window,
                },
            ));
        }

        let note = command
            .note
            .map(|note| note.trim().to_owned())
            .filter(|note| !note.is_empty());
        events.push((
            command.day,
            Event::DayShutdown {
                at: at.unwrap_or_else(|| self.now_minute()),
                note,
            },
        ));

        Ok(events)
    }

    /// Copies the day's unfinished blocks to the next day as planned blocks.
    ///
    /// The original blocks are marked as moved. When the next day already has a plan, only
    /// blocks whose interval is still free are copied, so nothing the user placed is
    /// overwritten.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayNotFound`] when the source day has no events.
    pub fn seed_tomorrow(&mut self, command: SeedTomorrow) -> Result<(), AppError> {
        let day = self
            .store
            .read_day(command.from)?
            .ok_or(AppError::DayNotFound)?;
        let (today, tomorrow) = self.resolution_events(&day, UnresolvedPolicy::MoveToTomorrow)?;
        let events: Vec<_> = today.into_iter().chain(tomorrow).collect();

        if events.is_empty() {
            return Ok(());
        }

        self.commit_days(events)
    }

    /// Accepts a seeded plan. Calling it on a day that is not a draft is a no-op.
    ///
    /// # Errors
    ///
    /// Returns [`AppError::DayNotFound`] when the day has no events.
    pub fn confirm_morning(&mut self, command: ConfirmMorning) -> Result<(), AppError> {
        let day = self
            .store
            .read_day(command.day)?
            .ok_or(AppError::DayNotFound)?;

        if !day.is_draft() {
            return Ok(());
        }

        self.commit(command.day, Event::DayConfirmed)
    }

    fn now_minute(&self) -> MinuteOfDay {
        let now = self.clock.now();
        MinuteOfDay::from_clock(now.hour(), now.minute()).unwrap_or(MinuteOfDay::MIDNIGHT)
    }

    /// Builds the events that resolve the day's unfinished blocks.
    ///
    /// The first vector belongs to the closing day, the second to the next day. The next day
    /// is only marked as a draft when at least one block moved into an unplanned day.
    fn resolution_events(
        &mut self,
        day: &DayReadModel,
        policy: UnresolvedPolicy,
    ) -> Result<(DayEvents, DayEvents), AppError> {
        let tomorrow = day.date.next();
        let tomorrow_model = match tomorrow {
            Some(date) => self.store.read_day(date)?,
            None => None,
        };
        let tomorrow_open = tomorrow_model
            .as_ref()
            .is_none_or(|model| !model.is_closed());
        let mut occupied: Vec<Interval> = tomorrow_model
            .as_ref()
            .map(|model| {
                model
                    .blocks
                    .iter()
                    .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
                    .filter_map(|block| block.planned)
                    .collect()
            })
            .unwrap_or_default();
        let tomorrow_planned = tomorrow_model.as_ref().is_some_and(|model| {
            model.seeded_from.is_some()
                || model.blocks.iter().any(|block| {
                    block.planned.is_some()
                        && !matches!(block.state, BlockState::Dropped | BlockState::Moved)
                })
        });

        let mut today = Vec::new();
        let mut seed = Vec::new();
        let mut moved = 0usize;

        for block in day.blocks.iter().filter(|block| unfinished(block)) {
            match policy {
                UnresolvedPolicy::MoveToTomorrow => {
                    let (Some(date), true) = (tomorrow, tomorrow_open) else {
                        continue;
                    };
                    let Some(interval) = block.planned else {
                        continue;
                    };

                    if occupied.iter().any(|planned| planned.overlaps(interval)) {
                        continue;
                    }

                    today.push((
                        day.date,
                        Event::BlockMarked {
                            block: block.id,
                            outcome: Outcome::Moved,
                        },
                    ));
                    seed.push((
                        date,
                        Event::BlockPlanned {
                            block: BlockId(self.ids.next()),
                            interval,
                            lane: block.lane,
                            task: block.task,
                            note: block.note.clone(),
                        },
                    ));
                    occupied.push(interval);
                    moved += 1;
                }
                UnresolvedPolicy::Drop => {
                    today.push((
                        day.date,
                        Event::BlockMarked {
                            block: block.id,
                            outcome: Outcome::Dropped,
                        },
                    ));
                }
                UnresolvedPolicy::Keep => {}
            }
        }

        if moved > 0 && !tomorrow_planned {
            if let Some(date) = tomorrow {
                seed.insert(0, (date, Event::DaySeeded { from: day.date }));
                seed.insert(
                    0,
                    (
                        date,
                        Event::DayOpened {
                            window: Day::empty(date).window,
                        },
                    ),
                );
            }
        }

        Ok((today, seed))
    }

    fn day_for_write(&mut self, day: DayId) -> Result<DayReadModel, AppError> {
        if let Some(model) = self.store.read_day(day)? {
            if model.is_closed() {
                return Err(AppError::DayClosed);
            }

            return Ok(model);
        }

        self.open_day(day)?;
        self.store.read_day(day)?.ok_or(AppError::DayNotFound)
    }

    fn open_task(&self, task: TaskId) -> Result<TaskReadModel, AppError> {
        self.store
            .read_backlog()?
            .into_iter()
            .find(|entry| entry.id == task)
            .ok_or(AppError::TaskNotFound)
    }

    fn require_mission(&self, task: TaskId) -> Result<(), AppError> {
        let task = self.open_task(task)?;

        if task.stage != Stage::Mission {
            return Err(AppError::TaskNotMission);
        }

        Ok(())
    }

    fn commit(&mut self, day: DayId, payload: Event) -> Result<(), AppError> {
        self.commit_many(day, vec![payload])
    }

    fn commit_many(&mut self, day: DayId, payloads: Vec<Event>) -> Result<(), AppError> {
        self.commit_days(payloads.into_iter().map(|payload| (day, payload)).collect())
    }

    fn commit_days(&mut self, payloads: Vec<(DayId, Event)>) -> Result<(), AppError> {
        self.commit_days_as(Actor::User, payloads)
    }

    fn commit_days_as(
        &mut self,
        actor: Actor,
        payloads: Vec<(DayId, Event)>,
    ) -> Result<(), AppError> {
        let at = self.clock.now();
        let mut events = Vec::with_capacity(payloads.len());

        for (day, payload) in payloads {
            let id = self.ids.next();
            events.push(verdant_domain::EventEnvelope::new(
                id, at, day, actor, payload,
            ));
        }

        self.store.append(&events)?;

        Ok(())
    }
}

/// Events grouped by the logical day they belong to.
type DayEvents = Vec<(DayId, Event)>;

/// Returns the earliest gap inside `window` long enough for `duration`.
///
/// Occupied intervals are swept in start order; intervals outside the window are ignored.
/// The result starts on a whole minute and never crosses the window end.
fn first_free_interval(
    window: Interval,
    duration: Minutes,
    occupied: &[Interval],
) -> Option<Interval> {
    let mut busy: Vec<Interval> = occupied
        .iter()
        .copied()
        .filter(|interval| interval.overlaps(window))
        .collect();
    busy.sort_by_key(|interval| interval.start().minutes());

    let end = window.end().minutes();
    let duration = duration.0;
    let mut cursor = window.start().minutes();

    for interval in busy {
        let start = interval.start().minutes();

        if start >= cursor.saturating_add(duration) {
            return Interval::from_minutes(cursor, cursor + duration).ok();
        }

        cursor = cursor.max(interval.end().minutes().min(end));
    }

    (cursor.saturating_add(duration) <= end)
        .then(|| Interval::from_minutes(cursor, cursor + duration).ok())
        .flatten()
}

fn unfinished(block: &BlockReadModel) -> bool {
    block.is_unfinished()
}

fn find_block(day: &DayReadModel, block: BlockId) -> Result<BlockReadModel, AppError> {
    day.blocks
        .iter()
        .find(|entry| entry.id == block)
        .cloned()
        .ok_or(AppError::BlockNotFound)
}

fn overlaps_planned(day: &DayReadModel, interval: Interval, exclude: Option<BlockId>) -> bool {
    day.blocks
        .iter()
        .filter(|block| Some(block.id) != exclude)
        .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
        .filter_map(|block| block.planned)
        .any(|planned| planned.overlaps(interval))
}

fn overlaps_actual(day: &DayReadModel, interval: Interval, exclude: Option<BlockId>) -> bool {
    day.blocks
        .iter()
        .filter(|block| Some(block.id) != exclude)
        .filter_map(|block| block.actual)
        .any(|actual| actual.overlaps(interval))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guardian::{Guardian, GuardianContext, Suggestion};
    use crate::memory::{FixedClock, InMemoryEventStore, SeqIdGen};
    use time::macros::datetime;
    use verdant_domain::{Lane, RuleId};

    struct FixedGuardian {
        rule: RuleId,
        command: GuardianCommand,
    }

    impl Guardian for FixedGuardian {
        fn evaluate(&self, _context: &GuardianContext<'_>) -> Vec<Suggestion> {
            vec![Suggestion {
                rule: self.rule,
                command: self.command,
                rationale_key: "guardian-test",
                priority: 10,
            }]
        }
    }

    struct ToggleGuardian {
        active: std::rc::Rc<std::cell::Cell<bool>>,
    }

    impl Guardian for ToggleGuardian {
        fn evaluate(&self, _context: &GuardianContext<'_>) -> Vec<Suggestion> {
            if self.active.get() {
                vec![Suggestion {
                    rule: RuleId::Break,
                    command: GuardianCommand::TakeBreak {
                        minutes: Minutes(10),
                    },
                    rationale_key: "guardian-test",
                    priority: 10,
                }]
            } else {
                Vec::new()
            }
        }
    }

    fn app() -> AppService {
        AppService::new(
            Box::new(InMemoryEventStore::new()),
            Box::new(FixedClock::new(datetime!(2026-11-19 14:32 UTC))),
            Box::new(SeqIdGen::new()),
        )
    }

    fn app_with_guardian(rule: RuleId, command: GuardianCommand) -> AppService {
        app().with_guardian(Box::new(FixedGuardian { rule, command }))
    }

    fn day() -> DayId {
        DayId::parse_iso("2026-11-19").expect("valid date")
    }

    fn tomorrow() -> DayId {
        DayId::parse_iso("2026-11-20").expect("valid date")
    }

    fn yesterday() -> DayId {
        DayId::parse_iso("2026-11-18").expect("valid date")
    }

    fn on(iso: &str) -> DayId {
        DayId::parse_iso(iso).expect("valid date")
    }

    fn interval(start: u16, end: u16) -> Interval {
        Interval::from_minutes(start, end).expect("valid interval")
    }

    fn mission(app: &mut AppService, title: &str) -> TaskId {
        let task = app
            .capture_idea(CaptureIdea {
                title: title.to_owned(),
            })
            .expect("captured");

        app.promote_idea(PromoteIdea {
            task,
            estimate: Minutes(60),
            lane: Lane::Focus,
        })
        .expect("promoted");

        task
    }

    #[test]
    fn open_day_is_idempotent() {
        let mut app = app();

        app.open_day(day()).expect("opened");
        app.open_day(day()).expect("opened again");

        assert_eq!(app.count_events().expect("count"), 1);
    }

    #[test]
    fn plan_block_rejects_overlap() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: Some(task),
            note: None,
        })
        .expect("planned");

        let result = app.plan_block(PlanBlock {
            day: day(),
            interval: interval(600, 660),
            lane: Lane::Shallow,
            task: None,
            note: None,
        });

        assert!(matches!(result, Err(AppError::Overlap)));
    }

    #[test]
    fn retitle_rewrites_a_free_text_block() {
        let mut app = app();

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: Some("Draft".to_owned()),
        })
        .expect("planned");

        let block = app
            .load_day(day())
            .expect("loaded")
            .expect("open day")
            .blocks[0]
            .id;

        app.retitle_block(RetitleBlock {
            day: day(),
            block,
            title: "  Review the brief  ".to_owned(),
        })
        .expect("retitled");

        let model = app.load_day(day()).expect("loaded").expect("open day");

        assert_eq!(model.blocks[0].title.as_deref(), Some("Review the brief"));
        assert_eq!(model.blocks[0].note.as_deref(), Some("Review the brief"));
    }

    #[test]
    fn retitle_of_a_mission_block_renames_the_mission_everywhere() {
        let mut app = app();
        let task = mission(&mut app, "Draft");

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: Some(task),
            note: None,
        })
        .expect("planned");

        let block = app
            .load_day(day())
            .expect("loaded")
            .expect("open day")
            .blocks[0]
            .id;

        app.retitle_block(RetitleBlock {
            day: day(),
            block,
            title: "Write the brief".to_owned(),
        })
        .expect("retitled");

        let model = app.load_day(day()).expect("loaded").expect("open day");
        let backlog = app.load_backlog().expect("backlog");

        assert_eq!(model.blocks[0].title.as_deref(), Some("Write the brief"));
        assert_eq!(backlog[0].title, "Write the brief");
    }

    #[test]
    fn retitle_rejects_an_empty_title_and_a_closed_day() {
        let mut app = app();

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: Some("Draft".to_owned()),
        })
        .expect("planned");

        let block = app
            .load_day(day())
            .expect("loaded")
            .expect("open day")
            .blocks[0]
            .id;

        assert!(matches!(
            app.retitle_block(RetitleBlock {
                day: day(),
                block,
                title: "   ".to_owned(),
            }),
            Err(AppError::EmptyTitle)
        ));

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::Keep,
        })
        .expect("closed");

        assert!(matches!(
            app.retitle_block(RetitleBlock {
                day: day(),
                block,
                title: "Review".to_owned(),
            }),
            Err(AppError::DayClosed)
        ));
    }

    #[test]
    fn rebuild_keeps_the_log_and_the_read_models() {
        let mut app = app();

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: Some("Draft".to_owned()),
        })
        .expect("planned");

        let before = app.count_events().expect("count");
        app.rebuild().expect("rebuilt");

        let model = app.load_day(day()).expect("loaded").expect("open day");

        assert_eq!(app.count_events().expect("count"), before);
        assert_eq!(model.blocks.len(), 1);
        assert_eq!(model.blocks[0].title.as_deref(), Some("Draft"));
    }

    #[test]
    fn a_dropped_block_frees_its_slot() {
        let mut app = app();

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: Some("Draft".to_owned()),
        })
        .expect("planned");

        let block = app
            .load_day(day())
            .expect("loaded")
            .expect("open day")
            .blocks[0]
            .id;

        app.mark_block(MarkBlock {
            day: day(),
            block,
            outcome: Outcome::Dropped,
        })
        .expect("dropped");

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("the slot is free");
    }

    #[test]
    fn keystone_replaces_the_previous_one() {
        let mut app = app();
        let first = mission(&mut app, "First");
        let second = mission(&mut app, "Second");

        app.set_keystone(SetKeystone {
            day: day(),
            task: first,
        })
        .expect("first keystone");
        app.set_keystone(SetKeystone {
            day: day(),
            task: second,
        })
        .expect("second keystone");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert_eq!(model.keystone, Some(second));
    }

    #[test]
    fn stopping_without_starting_is_rejected() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        let result = app.stop_block(StopBlock {
            day: day(),
            block,
            at: MinuteOfDay::from_clock(10, 30).expect("valid"),
        });

        assert!(matches!(result, Err(AppError::BlockNotStarted)));
    }

    #[test]
    fn record_actual_records_the_interval() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        app.record_actual(RecordActual {
            day: day(),
            block,
            interval: interval(545, 625),
        })
        .expect("recorded");

        let model = app.load_day(day()).expect("day").expect("exists");
        let entry = model
            .blocks
            .iter()
            .find(|entry| entry.id == block)
            .expect("block");

        assert_eq!(entry.actual, Some(interval(545, 625)));
    }

    #[test]
    fn shift_day_moves_unstarted_planned_blocks_together() {
        let mut app = app();
        let first = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: Some("Write".to_owned()),
            })
            .expect("planned");
        let second = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(660, 720),
                lane: Lane::Shallow,
                task: None,
                note: Some("Review".to_owned()),
            })
            .expect("planned");
        let started = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(780, 840),
                lane: Lane::Rest,
                task: None,
                note: Some("Walk".to_owned()),
            })
            .expect("planned");

        app.start_block(StartBlock {
            day: day(),
            block: started,
            at: MinuteOfDay::from_clock(13, 0).expect("valid"),
        })
        .expect("started");

        app.shift_day(ShiftDay {
            day: day(),
            delta: 15,
        })
        .expect("shifted");

        let model = app.load_day(day()).expect("day").expect("exists");
        let planned = |id| {
            model
                .blocks
                .iter()
                .find(|block| block.id == id)
                .and_then(|block| block.planned)
                .expect("planned block")
        };

        assert_eq!(planned(first), interval(555, 645));
        assert_eq!(planned(second), interval(675, 735));
        assert_eq!(planned(started), interval(780, 840));
    }

    #[test]
    fn shift_day_rejects_a_shift_that_leaves_the_day() {
        let mut app = app();

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(0, 60),
            lane: Lane::Focus,
            task: None,
            note: None,
        })
        .expect("planned");

        let result = app.shift_day(ShiftDay {
            day: day(),
            delta: -15,
        });

        assert!(matches!(result, Err(AppError::InvalidInterval)));
    }

    #[test]
    fn shift_day_rejects_a_collision_with_a_block_that_stays_put() {
        let mut app = app();
        let fixed = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(600, 660),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(660, 720),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("planned");
        app.start_block(StartBlock {
            day: day(),
            block: fixed,
            at: MinuteOfDay::from_clock(10, 0).expect("valid"),
        })
        .expect("started");

        let result = app.shift_day(ShiftDay {
            day: day(),
            delta: -15,
        });

        assert!(matches!(result, Err(AppError::Overlap)));
    }

    #[test]
    fn shutdown_is_idempotent_and_closes_the_day() {
        let mut app = app();

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: Some("Enough.".to_owned()),
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: Some("Again.".to_owned()),
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed again");

        let model = app.load_day(day()).expect("day").expect("exists");
        let count = app.count_events().expect("count");

        assert!(model.is_closed());
        assert_eq!(count, 2);
        assert_eq!(
            model.shutdown.as_ref().map(|shutdown| shutdown.at),
            MinuteOfDay::from_clock(14, 32)
        );
    }

    #[test]
    fn shutdown_at_records_the_given_minute() {
        let mut app = app();
        let at = MinuteOfDay::from_clock(23, 30).expect("valid minute");

        app.shutdown_day_at(
            ShutdownDay {
                day: day(),
                note: None,
                policy: UnresolvedPolicy::Keep,
            },
            at,
        )
        .expect("closed");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert_eq!(
            model.shutdown.as_ref().map(|shutdown| shutdown.at),
            Some(at)
        );
    }

    #[test]
    fn shutdown_moves_unfinished_blocks_into_a_draft_for_tomorrow() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: Some("Write the brief".to_owned()),
            })
            .expect("planned");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: Some("  Enough for today.  ".to_owned()),
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        let today = app.load_day(day()).expect("day").expect("today");
        let tomorrow = app.load_day(tomorrow()).expect("day").expect("tomorrow");

        assert!(today.is_closed());
        assert_eq!(
            today.shutdown.as_ref().and_then(|s| s.note.as_deref()),
            Some("Enough for today.")
        );
        assert_eq!(
            today
                .blocks
                .iter()
                .find(|entry| entry.id == block)
                .map(|entry| entry.state),
            Some(BlockState::Moved)
        );
        assert_eq!(tomorrow.seeded_from, Some(day()));
        assert!(tomorrow.is_draft());
        assert_eq!(tomorrow.blocks.len(), 1);
        assert_eq!(tomorrow.blocks[0].planned, Some(interval(540, 630)));
        assert_eq!(tomorrow.blocks[0].state, BlockState::Planned);
        assert_eq!(tomorrow.blocks[0].actual, None);
        assert_eq!(tomorrow.blocks[0].title.as_deref(), Some("Write the brief"));
    }

    #[test]
    fn moving_to_tomorrow_never_copies_actual_time() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.record_actual(RecordActual {
            day: day(),
            block,
            interval: interval(545, 620),
        })
        .expect("recorded");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        let tomorrow = app.load_day(tomorrow()).expect("day").expect("tomorrow");

        assert_eq!(tomorrow.blocks[0].actual, None);
        assert_eq!(tomorrow.blocks[0].started_at, None);
        assert_eq!(tomorrow.blocks[0].planned, Some(interval(540, 630)));
    }

    #[test]
    fn shutdown_drop_resolves_without_seeding_tomorrow() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::Drop,
        })
        .expect("closed");

        let today = app.load_day(day()).expect("day").expect("today");

        assert_eq!(
            today
                .blocks
                .iter()
                .find(|entry| entry.id == block)
                .map(|entry| entry.state),
            Some(BlockState::Dropped)
        );
        assert!(app.load_day(tomorrow()).expect("day").is_none());
    }

    #[test]
    fn shutdown_keep_leaves_blocks_unresolved() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::Keep,
        })
        .expect("closed");

        let today = app.load_day(day()).expect("day").expect("today");

        assert!(today.is_closed());
        assert_eq!(
            today
                .blocks
                .iter()
                .find(|entry| entry.id == block)
                .map(|entry| entry.state),
            Some(BlockState::Planned)
        );
        assert!(app.load_day(tomorrow()).expect("day").is_none());
    }

    #[test]
    fn shutdown_does_not_overwrite_a_plan_already_waiting_tomorrow() {
        let mut app = app();
        let today_block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: tomorrow(),
            interval: interval(540, 630),
            lane: Lane::Shallow,
            task: None,
            note: Some("Already planned".to_owned()),
        })
        .expect("tomorrow planned");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        let today = app.load_day(day()).expect("day").expect("today");
        let tomorrow = app.load_day(tomorrow()).expect("day").expect("tomorrow");

        assert_eq!(tomorrow.blocks.len(), 1);
        assert_eq!(tomorrow.blocks[0].title.as_deref(), Some("Already planned"));
        assert!(!tomorrow.is_draft());
        assert_eq!(
            today
                .blocks
                .iter()
                .find(|entry| entry.id == today_block)
                .map(|entry| entry.state),
            Some(BlockState::Planned)
        );
    }

    #[test]
    fn close_week_keeps_open_days_and_reports_what_it_saw() {
        let mut app = app();
        let monday = on("2026-11-16");
        let tuesday = on("2026-11-17");
        let sunday = on("2026-11-22");
        let at = MinuteOfDay::from_clock(18, 0).expect("valid minute");
        let first = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: tuesday,
            interval: interval(600, 660),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: sunday,
                at: Some(at),
                policy: UnresolvedPolicy::Keep,
                policies: Vec::new(),
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![monday, tuesday]);
        assert_eq!(outcome.skipped.len(), 5);
        assert_eq!(outcome.at, at);
        assert_eq!(outcome.kept, 2);
        assert_eq!(outcome.moved, 0);
        assert_eq!(outcome.dropped, 0);
        assert_eq!(outcome.carried_to, None);

        let monday_model = app.load_day(monday).expect("day").expect("exists");
        let tuesday_model = app.load_day(tuesday).expect("day").expect("exists");

        assert!(monday_model.is_closed());
        assert!(tuesday_model.is_closed());
        assert_eq!(
            monday_model.shutdown.as_ref().map(|shutdown| shutdown.at),
            Some(at)
        );
        assert_eq!(
            monday_model
                .blocks
                .iter()
                .find(|entry| entry.id == first)
                .map(|entry| entry.state),
            Some(BlockState::Planned)
        );
    }

    #[test]
    fn close_week_drops_unfinished_blocks() {
        let mut app = app();
        let monday = on("2026-11-16");
        let wednesday = on("2026-11-18");
        let block = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: wednesday,
            interval: interval(600, 660),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: on("2026-11-22"),
                at: None,
                policy: UnresolvedPolicy::Drop,
                policies: Vec::new(),
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![monday, wednesday]);
        assert_eq!(outcome.dropped, 2);
        assert_eq!(outcome.kept, 0);
        assert_eq!(outcome.moved, 0);
        assert_eq!(
            app.load_day(monday)
                .expect("day")
                .expect("exists")
                .blocks
                .iter()
                .find(|entry| entry.id == block)
                .map(|entry| entry.state),
            Some(BlockState::Dropped)
        );
        assert!(app.load_day(on("2026-11-19")).expect("day").is_none());
    }

    #[test]
    fn close_week_moves_unfinished_blocks_past_the_last_closed_day() {
        let mut app = app();
        let monday = on("2026-11-16");
        let tuesday = on("2026-11-17");
        let wednesday = on("2026-11-18");
        let first = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: Some("Write the brief".to_owned()),
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: tuesday,
            interval: interval(660, 720),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: on("2026-11-22"),
                at: None,
                policy: UnresolvedPolicy::MoveToTomorrow,
                policies: Vec::new(),
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![monday, tuesday]);
        assert_eq!(outcome.moved, 2);
        assert_eq!(outcome.kept, 0);
        assert_eq!(outcome.carried_to, Some(wednesday));
        assert_eq!(
            app.load_day(monday)
                .expect("day")
                .expect("exists")
                .blocks
                .iter()
                .find(|entry| entry.id == first)
                .map(|entry| entry.state),
            Some(BlockState::Moved)
        );

        let carried = app.load_day(wednesday).expect("day").expect("seeded");
        let mut planned: Vec<_> = carried
            .blocks
            .iter()
            .filter_map(|block| block.planned)
            .collect();

        planned.sort_by_key(|interval| interval.start().minutes());

        assert_eq!(carried.seeded_from, Some(tuesday));
        assert!(carried.is_draft());
        assert_eq!(planned, vec![interval(540, 630), interval(660, 720)]);
        assert!(carried
            .blocks
            .iter()
            .any(|block| block.title.as_deref() == Some("Write the brief")));
    }

    #[test]
    fn close_week_skips_closed_empty_and_future_days() {
        let mut app = app();
        let monday = on("2026-11-16");
        let tuesday = on("2026-11-17");
        let wednesday = on("2026-11-18");

        app.shutdown_day(ShutdownDay {
            day: monday,
            note: None,
            policy: UnresolvedPolicy::Keep,
        })
        .expect("closed");
        app.plan_block(PlanBlock {
            day: tuesday,
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: None,
        })
        .expect("planned");
        app.plan_block(PlanBlock {
            day: wednesday,
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: None,
        })
        .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: tuesday,
                at: None,
                policy: UnresolvedPolicy::Keep,
                policies: Vec::new(),
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![tuesday]);
        assert_eq!(
            outcome.skipped,
            vec![
                monday,
                wednesday,
                on("2026-11-19"),
                on("2026-11-20"),
                on("2026-11-21"),
                on("2026-11-22")
            ]
        );
        assert!(!app
            .load_day(wednesday)
            .expect("day")
            .expect("exists")
            .is_closed());
    }

    #[test]
    fn close_week_moves_only_blocks_that_fit_the_carry_day() {
        let mut app = app();
        let monday = on("2026-11-16");
        let tuesday = on("2026-11-17");
        let blocked = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        let free = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(700, 760),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: tuesday,
            interval: interval(600, 660),
            lane: Lane::Shallow,
            task: None,
            note: None,
        })
        .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: monday,
                at: None,
                policy: UnresolvedPolicy::MoveToTomorrow,
                policies: Vec::new(),
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![monday]);
        assert_eq!(outcome.moved, 1);
        assert_eq!(outcome.kept, 1);
        assert_eq!(outcome.carried_to, Some(tuesday));

        let monday_model = app.load_day(monday).expect("day").expect("exists");
        let state = |id| {
            monday_model
                .blocks
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| entry.state)
        };

        assert_eq!(state(blocked), Some(BlockState::Planned));
        assert_eq!(state(free), Some(BlockState::Moved));
        assert_eq!(
            app.load_day(tuesday)
                .expect("day")
                .expect("exists")
                .blocks
                .len(),
            2
        );
    }

    #[test]
    fn close_week_applies_a_different_policy_per_day() {
        let mut app = app();
        let monday = on("2026-11-16");
        let tuesday = on("2026-11-17");

        let dropped_a = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(540, 600),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        let dropped_b = app
            .plan_block(PlanBlock {
                day: monday,
                interval: interval(700, 760),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        let moved = app
            .plan_block(PlanBlock {
                day: tuesday,
                interval: interval(600, 660),
                lane: Lane::Shallow,
                task: None,
                note: None,
            })
            .expect("planned");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: on("2026-11-22"),
                at: None,
                policy: UnresolvedPolicy::Keep,
                policies: vec![
                    crate::commands::DayPolicy {
                        day: monday,
                        policy: UnresolvedPolicy::Drop,
                    },
                    crate::commands::DayPolicy {
                        day: tuesday,
                        policy: UnresolvedPolicy::MoveToTomorrow,
                    },
                ],
            })
            .expect("closed");

        assert_eq!(outcome.closed, vec![monday, tuesday]);
        assert_eq!(outcome.moved, 1);
        assert_eq!(outcome.dropped, 2);
        assert_eq!(outcome.kept, 0);
        assert_eq!(outcome.carried_to, Some(on("2026-11-18")));

        let monday_model = app.load_day(monday).expect("day").expect("exists");
        let state = |id| {
            monday_model
                .blocks
                .iter()
                .find(|entry| entry.id == id)
                .map(|entry| entry.state)
        };

        assert_eq!(state(dropped_a), Some(BlockState::Dropped));
        assert_eq!(state(dropped_b), Some(BlockState::Dropped));

        let tuesday_model = app.load_day(tuesday).expect("day").expect("exists");
        assert_eq!(
            tuesday_model
                .blocks
                .iter()
                .find(|entry| entry.id == moved)
                .map(|entry| entry.state),
            Some(BlockState::Moved)
        );

        let wednesday = app
            .load_day(on("2026-11-18"))
            .expect("day")
            .expect("exists");
        assert_eq!(wednesday.blocks.len(), 1);
    }

    #[test]
    fn close_week_without_events_writes_nothing() {
        let mut app = app();
        let before = app.count_events().expect("count");
        let monday = on("2026-11-16");

        let outcome = app
            .close_week(CloseWeek {
                week: IsoWeek::of(monday),
                until: on("2026-11-22"),
                at: None,
                policy: UnresolvedPolicy::MoveToTomorrow,
                policies: Vec::new(),
            })
            .expect("closed");

        assert!(outcome.closed.is_empty());
        assert_eq!(outcome.skipped, IsoWeek::of(monday).days());
        assert_eq!(app.count_events().expect("count"), before);
    }

    #[test]
    fn confirming_a_draft_is_idempotent() {
        let mut app = app();
        app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: None,
        })
        .expect("planned");
        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        app.confirm_morning(ConfirmMorning { day: tomorrow() })
            .expect("confirmed");
        let count = app.count_events().expect("count");
        app.confirm_morning(ConfirmMorning { day: tomorrow() })
            .expect("confirmed again");

        let tomorrow = app.load_day(tomorrow()).expect("day").expect("tomorrow");

        assert!(!tomorrow.is_draft());
        assert_eq!(app.count_events().expect("count"), count);
    }

    #[test]
    fn seed_tomorrow_moves_blocks_without_closing_the_day() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");

        app.seed_tomorrow(SeedTomorrow { from: day() })
            .expect("seeded");

        let today = app.load_day(day()).expect("day").expect("today");
        let tomorrow = app.load_day(tomorrow()).expect("day").expect("tomorrow");

        assert!(!today.is_closed());
        assert_eq!(
            today
                .blocks
                .iter()
                .find(|entry| entry.id == block)
                .map(|entry| entry.state),
            Some(BlockState::Moved)
        );
        assert_eq!(tomorrow.blocks.len(), 1);
        assert!(tomorrow.is_draft());
    }

    #[test]
    fn a_closed_day_rejects_new_blocks() {
        let mut app = app();
        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::MoveToTomorrow,
        })
        .expect("closed");

        let result = app.plan_block(PlanBlock {
            day: day(),
            interval: interval(540, 630),
            lane: Lane::Focus,
            task: None,
            note: None,
        });

        assert!(matches!(result, Err(AppError::DayClosed)));
    }

    #[test]
    fn a_free_text_plan_keeps_its_trimmed_note() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: Some("  Read the brief  ".to_owned()),
            })
            .expect("planned");

        let model = app.load_day(day()).expect("day").expect("exists");
        let entry = model
            .blocks
            .iter()
            .find(|entry| entry.id == block)
            .expect("block");

        assert_eq!(entry.title.as_deref(), Some("Read the brief"));
        assert_eq!(entry.note.as_deref(), Some("Read the brief"));
    }

    #[test]
    fn an_unplanned_block_keeps_its_trimmed_note() {
        let mut app = app();
        let block = app
            .log_unplanned(LogUnplanned {
                day: day(),
                interval: interval(600, 645),
                lane: Lane::Shallow,
                task: None,
                note: Some(" Fix the import ".to_owned()),
            })
            .expect("logged");

        let model = app.load_day(day()).expect("day").expect("exists");
        let entry = model
            .blocks
            .iter()
            .find(|entry| entry.id == block)
            .expect("block");

        assert_eq!(entry.title.as_deref(), Some("Fix the import"));
        assert!(entry.unplanned);
    }

    #[test]
    fn ideas_promote_into_the_backlog() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        let backlog = app.load_backlog().expect("backlog");

        assert_eq!(backlog.len(), 1);
        assert_eq!(backlog[0].id, task);
        assert_eq!(backlog[0].stage, Stage::Mission);
    }

    #[test]
    fn completing_a_mission_removes_it_from_the_open_backlog() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        app.complete_task(task).expect("completed");

        assert!(app.load_backlog().expect("backlog").is_empty());
        assert!(matches!(
            app.complete_task(task),
            Err(AppError::TaskNotFound)
        ));
    }

    #[test]
    fn a_mission_can_be_dropped_without_completing_it() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        app.drop_task(task).expect("dropped");

        assert!(app.load_backlog().expect("backlog").is_empty());
        assert!(matches!(app.drop_task(task), Err(AppError::TaskNotFound)));
    }

    #[test]
    fn ideas_can_be_dropped_but_not_completed() {
        let mut app = app();
        let idea = app
            .capture_idea(CaptureIdea {
                title: "Maybe later".to_owned(),
            })
            .expect("captured");

        assert!(matches!(
            app.complete_task(idea),
            Err(AppError::TaskNotMission)
        ));

        app.drop_task(idea).expect("dropped");

        assert!(app.load_backlog().expect("backlog").is_empty());
    }

    #[test]
    fn dropping_the_keystone_clears_the_day_chip() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        app.set_keystone(SetKeystone { day: day(), task })
            .expect("keystone");
        app.drop_task(task).expect("dropped");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert_eq!(model.keystone, None);
        assert_eq!(model.keystone_title, None);
    }

    #[test]
    fn closing_a_task_does_not_need_an_open_day() {
        let mut app = app();
        let task = mission(&mut app, "Write");

        app.shutdown_day(ShutdownDay {
            day: day(),
            note: None,
            policy: UnresolvedPolicy::Keep,
        })
        .expect("closed");

        app.complete_task(task).expect("completed after shutdown");

        assert!(app.load_backlog().expect("backlog").is_empty());
    }

    #[test]
    fn the_guardian_can_evaluate_a_day_without_events() {
        let mut app = app_with_guardian(
            RuleId::UnclosedDay,
            GuardianCommand::ShutdownDay {
                day: yesterday(),
                policy: UnresolvedPolicy::Keep,
            },
        );

        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        assert_eq!(suggestion.rule, RuleId::UnclosedDay);
    }

    #[test]
    fn a_quiet_guardian_writes_nothing() {
        let mut app = app();
        app.open_day(day()).expect("open");
        let before = app.count_events().expect("count");

        let state = app.evaluate_guardian(day()).expect("evaluate");

        assert!(state.suggestion.is_none());
        assert_eq!(app.count_events().expect("count"), before);
    }

    #[test]
    fn the_guardian_persists_one_suggestion_until_it_is_answered() {
        let mut app = app_with_guardian(
            RuleId::Break,
            GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
        );
        app.open_day(day()).expect("open");

        let first = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");
        let events = app.count_events().expect("count");
        let again = app
            .evaluate_guardian(day())
            .expect("evaluate again")
            .suggestion
            .expect("same suggestion");

        assert_eq!(first.id, again.id);
        assert_eq!(app.count_events().expect("count"), events);

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: first.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert_eq!(model.break_minutes, 10);
        assert!(app
            .load_guardian(day())
            .expect("guardian")
            .suggestion
            .is_none());
    }

    #[test]
    fn a_stale_suggestion_is_retired_and_cannot_be_answered() {
        let active = std::rc::Rc::new(std::cell::Cell::new(true));
        let mut app = app().with_guardian(Box::new(ToggleGuardian {
            active: std::rc::Rc::clone(&active),
        }));
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");
        let before = app.count_events().expect("count");

        active.set(false);
        let state = app.evaluate_guardian(day()).expect("evaluate again");
        let error = app
            .answer_suggestion(AnswerSuggestion {
                day: day(),
                suggestion: suggestion.id,
                answer: SuggestionAnswer::Accepted,
            })
            .expect_err("stale suggestion");

        assert!(state.suggestion.is_none());
        assert_eq!(app.count_events().expect("count"), before + 1);
        assert!(matches!(error, AppError::SuggestionNotFound));
    }

    #[test]
    fn dismissing_a_suggestion_cools_the_rule_down() {
        let mut app = app_with_guardian(
            RuleId::Break,
            GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
        );
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Dismissed,
        })
        .expect("dismiss");

        let state = app.evaluate_guardian(day()).expect("evaluate again");

        assert!(state.suggestion.is_none());
        assert!(state.suppressed.is_empty());
        assert!(state.is_cooling_down(RuleId::Break, app.now()));
    }

    #[test]
    fn muting_a_suggestion_suppresses_its_rule_for_the_day() {
        let mut app = app_with_guardian(
            RuleId::Break,
            GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
        );
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Muted,
        })
        .expect("mute");

        let state = app.evaluate_guardian(day()).expect("evaluate again");

        assert!(state.suggestion.is_none());
        assert_eq!(state.suppressed, vec![RuleId::Break]);
    }

    #[test]
    fn accepting_a_deferral_moves_one_block_into_tomorrows_first_gap() {
        let mut app = app();
        let task = mission(&mut app, "Write");
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: Some(task),
                note: None,
            })
            .expect("planned");
        let mut app = app.with_guardian(Box::new(FixedGuardian {
            rule: RuleId::Overload,
            command: GuardianCommand::DeferBlock { day: day(), block },
        }));
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let today = app.load_day(day()).expect("today").expect("exists");
        let tomorrow = app.load_day(tomorrow()).expect("tomorrow").expect("seeded");

        assert_eq!(today.blocks[0].state, BlockState::Moved);
        assert_eq!(tomorrow.seeded_from, Some(day()));
        assert_eq!(tomorrow.blocks.len(), 1);
        assert_eq!(tomorrow.blocks[0].planned, Some(interval(420, 510)));
        assert_eq!(tomorrow.blocks[0].task, Some(task));
        assert_eq!(tomorrow.blocks[0].lane, Lane::Focus);
    }

    #[test]
    fn a_deferral_skips_the_slots_tomorrow_already_uses() {
        let mut app = app();
        let task = mission(&mut app, "Write");
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: Some(task),
                note: None,
            })
            .expect("planned");
        app.plan_block(PlanBlock {
            day: tomorrow(),
            interval: interval(420, 500),
            lane: Lane::Shallow,
            task: None,
            note: Some("Standup".to_owned()),
        })
        .expect("tomorrow planned");
        let mut app = app.with_guardian(Box::new(FixedGuardian {
            rule: RuleId::Overload,
            command: GuardianCommand::DeferBlock { day: day(), block },
        }));
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let tomorrow = app.load_day(tomorrow()).expect("tomorrow").expect("exists");
        let deferred = tomorrow
            .blocks
            .iter()
            .find(|block| block.task == Some(task))
            .expect("deferred block");

        assert_eq!(deferred.planned, Some(interval(500, 590)));
    }

    #[test]
    fn a_started_block_cannot_be_deferred() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        app.start_block(StartBlock {
            day: day(),
            block,
            at: interval(540, 630).start(),
        })
        .expect("started");
        let mut app = app.with_guardian(Box::new(FixedGuardian {
            rule: RuleId::Overload,
            command: GuardianCommand::DeferBlock { day: day(), block },
        }));
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        let error = app
            .answer_suggestion(AnswerSuggestion {
                day: day(),
                suggestion: suggestion.id,
                answer: SuggestionAnswer::Accepted,
            })
            .expect_err("started block");

        assert!(matches!(error, AppError::BlockFinished));
    }

    #[test]
    fn accepting_a_marked_block_suggestion_marks_it_done() {
        let mut app = app();
        let block = app
            .plan_block(PlanBlock {
                day: day(),
                interval: interval(540, 630),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        let mut app = app.with_guardian(Box::new(FixedGuardian {
            rule: RuleId::UnmarkedBlock,
            command: GuardianCommand::MarkBlockDone { day: day(), block },
        }));
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert_eq!(model.blocks[0].state, BlockState::Done);
    }

    #[test]
    fn accepting_a_drift_suggestion_shifts_the_rest_of_the_day() {
        let mut app = app();

        for start in [540, 660] {
            app.plan_block(PlanBlock {
                day: day(),
                interval: interval(start, start + 90),
                lane: Lane::Focus,
                task: None,
                note: None,
            })
            .expect("planned");
        }

        let mut app = app.with_guardian(Box::new(FixedGuardian {
            rule: RuleId::Drift,
            command: GuardianCommand::ShiftDay {
                day: day(),
                delta: 60,
            },
        }));
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let model = app.load_day(day()).expect("day").expect("exists");
        let planned: Vec<_> = model
            .blocks
            .iter()
            .filter_map(|block| block.planned)
            .collect();

        assert_eq!(planned, vec![interval(600, 690), interval(720, 810)]);

        let reasons: Vec<_> = app
            .store
            .load_day(day())
            .expect("events")
            .into_iter()
            .filter_map(|envelope| match envelope.payload {
                Event::BlockMoved { reason, .. } => Some(reason),
                _ => None,
            })
            .collect();

        assert_eq!(reasons, vec![MoveReason::Drift, MoveReason::Drift]);
    }

    #[test]
    fn an_accepted_advisory_suggestion_is_quiet_for_the_day() {
        let mut app = app_with_guardian(RuleId::BacklogBloat, GuardianCommand::ReviewBacklog);
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let state = app.evaluate_guardian(day()).expect("evaluate again");

        assert!(state.suggestion.is_none());
        assert_eq!(state.accepted, vec![RuleId::BacklogBloat]);
    }

    #[test]
    fn accepting_a_shutdown_suggestion_closes_the_day() {
        let mut app = app_with_guardian(
            RuleId::ShutdownTime,
            GuardianCommand::ShutdownDay {
                day: day(),
                policy: UnresolvedPolicy::MoveToTomorrow,
            },
        );
        app.open_day(day()).expect("open");
        let suggestion = app
            .evaluate_guardian(day())
            .expect("evaluate")
            .suggestion
            .expect("suggestion");

        app.answer_suggestion(AnswerSuggestion {
            day: day(),
            suggestion: suggestion.id,
            answer: SuggestionAnswer::Accepted,
        })
        .expect("accept");

        let model = app.load_day(day()).expect("day").expect("exists");

        assert!(model.is_closed());
        assert!(model.shutdown.is_some());
    }

    #[test]
    fn onboarding_sets_the_window_and_plants_the_first_missions() {
        let mut app = app();

        app.complete_onboarding(CompleteOnboarding {
            day: day(),
            window: interval(8 * 60, 20 * 60),
            keystone: "  Write the proposal  ".to_owned(),
            mission: "Read the brief".to_owned(),
        })
        .expect("onboarded");

        let model = app.load_day(day()).expect("day").expect("exists");
        let backlog = app.load_backlog().expect("backlog");

        assert_eq!(model.window, interval(8 * 60, 20 * 60));
        assert_eq!(model.keystone_title.as_deref(), Some("Write the proposal"));
        assert_eq!(
            backlog
                .iter()
                .map(|task| (task.title.as_str(), task.stage, task.keystone_day))
                .collect::<Vec<_>>(),
            vec![
                ("Read the brief", Stage::Mission, None),
                ("Write the proposal", Stage::Mission, Some(day())),
            ]
        );
        assert!(app.onboarding_completed().expect("read setting"));
    }

    #[test]
    fn onboarding_is_a_one_time_batch() {
        let mut app = app();
        let command = CompleteOnboarding {
            day: day(),
            window: interval(8 * 60, 20 * 60),
            keystone: "Write".to_owned(),
            mission: "Read".to_owned(),
        };

        app.complete_onboarding(command.clone()).expect("onboarded");
        let count = app.count_events().expect("count");
        app.complete_onboarding(command).expect("no-op");

        assert_eq!(app.count_events().expect("count"), count);
    }

    #[test]
    fn onboarding_rejects_blank_titles() {
        let mut app = app();

        let error = app
            .complete_onboarding(CompleteOnboarding {
                day: day(),
                window: interval(8 * 60, 20 * 60),
                keystone: "  ".to_owned(),
                mission: "Read".to_owned(),
            })
            .expect_err("blank keystone");

        assert!(matches!(error, AppError::EmptyTitle));
        assert_eq!(app.count_events().expect("count"), 0);
    }

    #[test]
    fn onboarding_rejects_a_window_that_cannot_hold_a_day() {
        let mut app = app();

        let error = app
            .complete_onboarding(CompleteOnboarding {
                day: day(),
                window: interval(22 * 60, 2 * 60),
                keystone: "Write".to_owned(),
                mission: "Read".to_owned(),
            })
            .expect_err("crosses midnight");

        assert!(matches!(error, AppError::InvalidWindow));
    }

    #[test]
    fn a_stale_guardian_answer_is_rejected() {
        let mut app = app_with_guardian(
            RuleId::Break,
            GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
        );
        app.open_day(day()).expect("open");

        let error = app
            .answer_suggestion(AnswerSuggestion {
                day: day(),
                suggestion: SuggestionId::now(),
                answer: SuggestionAnswer::Accepted,
            })
            .expect_err("stale suggestion");

        assert!(matches!(error, AppError::SuggestionNotFound));
    }
}
