//! Verdant's guardian: pure rules over a day read model.
//!
//! A rule never mutates state, reads the clock or touches storage. It returns a
//! [`Suggestion`] carrying a command and a Fluent key; the
//! application layer persists the suggestion and runs the command only when the user
//! accepts it.
//!
//! # Rules in v0.1
//!
//! Sorted by priority; only the first matching suggestion is shown at a time.
//!
//! | Rule | Condition | Proposal |
//! |---|---|---|
//! | `shutdown_time` | the day window ended and the day is open | close the day |
//! | `overload` | more than 85% of the window is planned | defer the smallest open block to tomorrow |
//! | `break` | at least two hours of non-rest work and no logged break | take 10 minutes |
//! | `unmarked_block` | a planned block ended and was never marked | mark it done |
//! | `unclosed_day` | yesterday had a plan and was never closed | close yesterday, keeping its blocks |
//! | `no_buffer` | less than 30 minutes of buffer remain | defer a block that gives the buffer room again |
//! | `task_too_big` | a mission is longer than the largest free gap left today | plan the part that fits |
//! | `drift` | four blocks happened at a different time than planned | shift the rest of the day to now |
//! | `backlog_bloat` | more than a dozen open tasks | open the backlog to prune it |
//!
//! # Example
//!
//! ```no_run
//! use verdant_app::{Guardian, GuardianContext};
//! use verdant_guardian::Rules;
//!
//! let guardian = Rules;
//! // `context` comes from `AppService::evaluate_guardian`.
//! # fn demo(guardian: &Rules, context: &GuardianContext<'_>) {
//! let suggestions = guardian.evaluate(context);
//! # let _ = suggestions;
//! # }
//! ```

#![deny(missing_docs)]

use std::collections::BTreeSet;

use verdant_app::{BlockReadModel, Guardian, GuardianContext, Suggestion};
use verdant_domain::{
    BlockId, BlockState, GuardianCommand, Interval, Lane, MinuteOfDay, Minutes, RuleId, Stage,
    TaskId, TaskStatus, UnresolvedPolicy, MINUTES_PER_DAY,
};

/// Fraction of the day window above which the plan is considered overloaded.
const OVERLOAD_RATIO: f32 = 0.85;

/// Buffer below which the day is considered to have no breathing room.
const MINIMUM_BUFFER: Minutes = Minutes(30);

/// How long after a block ends before the guardian asks whether it happened.
const UNMARKED_GRACE: Minutes = Minutes(30);

/// Shortest block the planner accepts.
const MINIMUM_PLAN: Minutes = Minutes(15);

/// Open tasks above which the backlog is considered bloated.
const BACKLOG_LIMIT: usize = 12;

/// Blocks that happened at a different time than planned before drift is called.
const DRIFT_THRESHOLD: usize = 4;

/// The guardian replans on quarter-hour boundaries.
const REPLAN_STEP: u16 = 15;

/// The guardian rule set.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules;

impl Guardian for Rules {
    fn evaluate(&self, context: &GuardianContext<'_>) -> Vec<Suggestion> {
        let mut suggestions = Vec::new();

        if let Some(command) = break_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::Break,
                command,
                rationale_key: "guardian-rule-break",
                priority: 70,
            });
        }

        if let Some(command) = shutdown_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::ShutdownTime,
                command,
                rationale_key: "guardian-rule-shutdown-time",
                priority: 90,
            });
        }

        if let Some(command) = overload_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::Overload,
                command,
                rationale_key: "guardian-rule-overload",
                priority: 80,
            });
        }

        if let Some(command) = unmarked_block_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::UnmarkedBlock,
                command,
                rationale_key: "guardian-rule-unmarked-block",
                priority: 65,
            });
        }

        if let Some(command) = unclosed_day_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::UnclosedDay,
                command,
                rationale_key: "guardian-rule-unclosed-day",
                priority: 60,
            });
        }

        if let Some(command) = no_buffer_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::NoBuffer,
                command,
                rationale_key: "guardian-rule-no-buffer",
                priority: 50,
            });
        }

        if let Some(command) = task_too_big_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::TaskTooBig,
                command,
                rationale_key: "guardian-rule-task-too-big",
                priority: 45,
            });
        }

        if let Some(command) = drift_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::Drift,
                command,
                rationale_key: "guardian-rule-drift",
                priority: 40,
            });
        }

        if let Some(command) = backlog_bloat_suggestion(context) {
            suggestions.push(Suggestion {
                rule: RuleId::BacklogBloat,
                command,
                rationale_key: "guardian-rule-backlog-bloat",
                priority: 30,
            });
        }

        suggestions.sort_by(|left, right| {
            right
                .priority
                .cmp(&left.priority)
                .then_with(|| left.rule.cmp(&right.rule))
        });

        suggestions
    }
}

fn break_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() || day.break_minutes > 0 {
        return None;
    }

    (worked_minutes(context) >= 120).then_some(GuardianCommand::TakeBreak {
        minutes: Minutes(10),
    })
}

fn shutdown_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    (!day.is_closed() && context.now >= day.window.end()).then_some(GuardianCommand::ShutdownDay {
        day: day.date,
        policy: UnresolvedPolicy::MoveToTomorrow,
    })
}

fn overload_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() {
        return None;
    }

    let window = day.window.duration().0;

    if window == 0 || f32::from(day.allocated_minutes().0) <= f32::from(window) * OVERLOAD_RATIO {
        return None;
    }

    defer_candidate(context)
}

fn no_buffer_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() {
        return None;
    }

    let buffer = day.buffer_minutes().0;

    if buffer >= MINIMUM_BUFFER.0 {
        return None;
    }

    let (block, interval) = smallest_open_block(context)?;

    (buffer.saturating_add(interval.duration().0) >= MINIMUM_BUFFER.0).then_some(
        GuardianCommand::DeferBlock {
            day: day.date,
            block: block.id,
        },
    )
}

/// Defers the shortest open block that is still unstarted.
fn defer_candidate(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    smallest_open_block(context).map(|(block, _)| GuardianCommand::DeferBlock {
        day: context.day.date,
        block: block.id,
    })
}

fn unmarked_block_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() {
        return None;
    }

    let now = context.now.minutes();

    day.blocks
        .iter()
        .filter(|block| block.state == BlockState::Planned)
        .filter(|block| block.started_at.is_none() && block.actual.is_none())
        .filter(|block| !block.unplanned && block.lane != Lane::Rest)
        .filter_map(|block| block.planned.map(|interval| (block, interval)))
        .filter(|(_, interval)| interval.end().minutes().saturating_add(UNMARKED_GRACE.0) <= now)
        .max_by_key(|(block, interval)| (interval.end().minutes(), block.id))
        .map(|(block, _)| GuardianCommand::MarkBlockDone {
            day: day.date,
            block: block.id,
        })
}

fn task_too_big_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() {
        return None;
    }

    let gap = largest_free_gap(day.window, &day.blocks, context.now)?;
    let start = MinuteOfDay::new(next_quarter(gap.start().minutes()))?;
    let room = gap.end().minutes().saturating_sub(start.minutes());
    let duration = Minutes((room / REPLAN_STEP) * REPLAN_STEP);

    if duration.0 < MINIMUM_PLAN.0 {
        return None;
    }

    let planned: BTreeSet<TaskId> = day
        .blocks
        .iter()
        .filter(|block| block.planned.is_some())
        .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
        .filter_map(|block| block.task)
        .collect();

    context
        .tasks
        .iter()
        .filter(|task| task.stage == Stage::Mission && task.status == TaskStatus::Open)
        .filter(|task| !planned.contains(&task.id))
        .filter(|task| {
            task.estimate
                .is_some_and(|estimate| estimate.0 > gap.duration().0)
        })
        .max_by_key(|task| (task.estimate.map_or(0, |estimate| estimate.0), task.id))
        .map(|task| GuardianCommand::PlanTask {
            task: task.id,
            start,
            duration,
        })
}

fn backlog_bloat_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    (context.tasks.len() > BACKLOG_LIMIT).then_some(GuardianCommand::ReviewBacklog)
}

fn drift_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let day = context.day;

    if day.is_closed() {
        return None;
    }

    let drifted = day
        .blocks
        .iter()
        .filter(|block| match (block.planned, block.actual) {
            (Some(planned), Some(actual)) => planned != actual,
            _ => false,
        })
        .count();

    if drifted < DRIFT_THRESHOLD {
        return None;
    }

    let aligned = next_quarter(context.now.minutes());

    if aligned >= day.window.end().minutes() {
        return None;
    }

    let remaining: Vec<(BlockId, Interval)> = day
        .blocks
        .iter()
        .filter(|block| block.state == BlockState::Planned && block.started_at.is_none())
        .filter_map(|block| block.planned.map(|interval| (block.id, interval)))
        .collect();
    let earliest = remaining
        .iter()
        .map(|(_, interval)| interval.start().minutes())
        .min()?;
    let latest_end = remaining
        .iter()
        .map(|(_, interval)| interval.end().minutes())
        .max()?;

    if earliest >= aligned {
        return None;
    }

    let delta = (aligned - earliest).min(MINUTES_PER_DAY.saturating_sub(latest_end));

    if delta == 0 {
        return None;
    }

    let shifted: Vec<(BlockId, Interval)> = remaining
        .iter()
        .map(|(id, interval)| {
            Interval::from_minutes(
                interval.start().minutes() + delta,
                interval.end().minutes() + delta,
            )
            .map(|shifted| (*id, shifted))
        })
        .collect::<Result<_, _>>()
        .ok()?;
    let clear = shifted.iter().all(|(_, interval)| {
        day.blocks.iter().all(|block| {
            shifted
                .iter()
                .any(|(shifted_id, _)| shifted_id == &block.id)
                || matches!(block.state, BlockState::Dropped | BlockState::Moved)
                || !block
                    .planned
                    .is_some_and(|planned| planned.overlaps(*interval))
        })
    });

    clear.then_some(GuardianCommand::ShiftDay {
        day: day.date,
        delta: delta as i16,
    })
}

/// Longest unassigned stretch between `now` and the window end.
fn largest_free_gap(
    window: Interval,
    blocks: &[BlockReadModel],
    now: MinuteOfDay,
) -> Option<Interval> {
    let start = window.start().minutes().max(now.minutes());
    let end = window.end().minutes();

    if start >= end {
        return None;
    }

    let mut busy: Vec<Interval> = blocks
        .iter()
        .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
        .filter_map(|block| block.planned)
        .filter(|interval| interval.overlaps(window))
        .collect();
    busy.sort_by_key(|interval| interval.start().minutes());

    let mut best = None;
    let mut cursor = start;

    for interval in busy {
        let block_start = interval.start().minutes().min(end);

        if block_start > cursor {
            best = longest(best, cursor, block_start);
        }

        cursor = cursor.max(interval.end().minutes().min(end));
    }

    longest(best, cursor, end)
}

/// Keeps the longer of `best` and `start..end`.
fn longest(best: Option<Interval>, start: u16, end: u16) -> Option<Interval> {
    if start >= end {
        return best;
    }

    let candidate = Interval::from_minutes(start, end).ok()?;

    match best {
        Some(interval) if interval.duration() >= candidate.duration() => Some(interval),
        _ => Some(candidate),
    }
}

fn next_quarter(minute: u16) -> u16 {
    minute.div_ceil(REPLAN_STEP) * REPLAN_STEP
}

/// Picks the least disruptive block to move: the shortest open one.
///
/// Keystones and blocks that already started are left alone, so the proposal never touches
/// the day's one important thing or rewrites history.
fn smallest_open_block<'a>(
    context: &'a GuardianContext<'_>,
) -> Option<(&'a BlockReadModel, Interval)> {
    context
        .day
        .blocks
        .iter()
        .filter(|block| block.state == BlockState::Planned)
        .filter(|block| block.started_at.is_none() && !block.keystone)
        .filter_map(|block| block.planned.map(|interval| (block, interval)))
        .min_by_key(|(block, interval)| {
            (interval.duration().0, interval.start().minutes(), block.id)
        })
}

fn unclosed_day_suggestion(context: &GuardianContext<'_>) -> Option<GuardianCommand> {
    let yesterday = context.yesterday?;

    if yesterday.is_closed() || !yesterday.blocks.iter().any(|block| block.planned.is_some()) {
        return None;
    }

    Some(GuardianCommand::ShutdownDay {
        day: yesterday.date,
        policy: UnresolvedPolicy::Keep,
    })
}

/// Minutes of non-rest work that have already started, capped at the current minute.
fn worked_minutes(context: &GuardianContext<'_>) -> u16 {
    let now = context.now.minutes();

    context
        .day
        .blocks
        .iter()
        .filter(|block| block.lane != Lane::Rest)
        .filter(|block| !matches!(block.state, BlockState::Dropped | BlockState::Moved))
        .filter_map(|block| block.actual.or(block.planned))
        .filter(|interval| interval.start().minutes() < now)
        .map(|interval| {
            let end = interval.end().minutes().min(now);
            end.saturating_sub(interval.start().minutes())
        })
        .fold(0u16, u16::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdant_app::{BlockReadModel, DayReadModel, TaskReadModel};
    use verdant_domain::{BlockId, BlockState, DayId, Interval, MinuteOfDay, Shutdown};

    fn day(date: &str) -> DayId {
        DayId::parse_iso(date).expect("valid date")
    }

    fn minute(hour: u8, minute: u8) -> MinuteOfDay {
        MinuteOfDay::from_clock(hour, minute).expect("valid minute")
    }

    fn block(lane: Lane, start: u16, end: u16) -> BlockReadModel {
        BlockReadModel {
            id: BlockId::now(),
            title: Some("Work".to_owned()),
            note: None,
            planned: Some(Interval::from_minutes(start, end).expect("interval")),
            actual: None,
            started_at: None,
            lane,
            task: None,
            state: BlockState::Planned,
            keystone: false,
            unplanned: false,
        }
    }

    fn read_model(date: DayId, blocks: Vec<BlockReadModel>) -> DayReadModel {
        DayReadModel {
            date,
            window: Interval::from_minutes(420, 1380).expect("window"),
            seed: 0,
            seeded_from: None,
            confirmed: true,
            blocks,
            keystone: None,
            keystone_title: None,
            keystone_done: false,
            shutdown: None,
            break_minutes: 0,
            unplanned_minutes: 0,
        }
    }

    fn context<'a>(day: &'a DayReadModel, now: MinuteOfDay) -> GuardianContext<'a> {
        GuardianContext {
            now,
            day,
            yesterday: None,
            tasks: &[],
        }
    }

    fn task(title: &str, stage: Stage, estimate: Option<Minutes>) -> TaskReadModel {
        TaskReadModel {
            id: TaskId::now(),
            title: title.to_owned(),
            stage,
            estimate,
            lane_hint: Some(Lane::Focus),
            keystone_day: None,
            status: TaskStatus::Open,
        }
    }

    #[test]
    fn break_fires_at_two_hours_and_not_before() {
        let two_hours = read_model(day("2026-11-19"), vec![block(Lane::Focus, 480, 600)]);
        let one_minute_less = read_model(day("2026-11-19"), vec![block(Lane::Focus, 481, 600)]);

        assert_eq!(
            Rules.evaluate(&context(&two_hours, minute(10, 0))),
            vec![Suggestion {
                rule: RuleId::Break,
                command: GuardianCommand::TakeBreak {
                    minutes: Minutes(10)
                },
                rationale_key: "guardian-rule-break",
                priority: 70,
            }]
        );
        assert!(Rules
            .evaluate(&context(&one_minute_less, minute(10, 0)))
            .is_empty());
    }

    #[test]
    fn a_break_or_a_closed_day_silences_the_break_rule() {
        let mut day = read_model(day("2026-11-19"), vec![block(Lane::Focus, 480, 600)]);
        day.break_minutes = 10;

        assert!(Rules.evaluate(&context(&day, minute(10, 0))).is_empty());

        day.break_minutes = 0;
        day.shutdown = Some(Shutdown {
            at: minute(10, 0),
            note: None,
        });

        assert!(Rules.evaluate(&context(&day, minute(10, 0))).is_empty());
    }

    #[test]
    fn only_started_work_counts() {
        let day = read_model(day("2026-11-19"), vec![block(Lane::Focus, 900, 1080)]);

        assert!(Rules.evaluate(&context(&day, minute(14, 32))).is_empty());
    }

    #[test]
    fn dropped_and_moved_work_does_not_count() {
        let mut dropped = block(Lane::Focus, 480, 600);
        dropped.state = BlockState::Dropped;
        let mut moved = block(Lane::Focus, 480, 600);
        moved.state = BlockState::Moved;

        let day = read_model(day("2026-11-19"), vec![dropped, moved]);

        assert!(Rules.evaluate(&context(&day, minute(10, 0))).is_empty());
    }

    #[test]
    fn shutdown_time_fires_at_the_window_end() {
        let day = read_model(day("2026-11-19"), Vec::new());

        assert!(Rules.evaluate(&context(&day, minute(22, 59))).is_empty());
        assert_eq!(
            Rules.evaluate(&context(&day, minute(23, 0))),
            vec![Suggestion {
                rule: RuleId::ShutdownTime,
                command: GuardianCommand::ShutdownDay {
                    day: day.date,
                    policy: UnresolvedPolicy::MoveToTomorrow,
                },
                rationale_key: "guardian-rule-shutdown-time",
                priority: 90,
            }]
        );
    }

    #[test]
    fn unclosed_day_ignores_empty_or_closed_yesterday() {
        let today = read_model(day("2026-11-19"), Vec::new());
        let mut yesterday = read_model(day("2026-11-18"), vec![block(Lane::Focus, 480, 570)]);
        let now = minute(9, 0);

        let open = GuardianContext {
            now,
            day: &today,
            yesterday: Some(&yesterday),
            tasks: &[],
        };

        assert_eq!(
            Rules.evaluate(&open),
            vec![Suggestion {
                rule: RuleId::UnclosedDay,
                command: GuardianCommand::ShutdownDay {
                    day: yesterday.date,
                    policy: UnresolvedPolicy::Keep,
                },
                rationale_key: "guardian-rule-unclosed-day",
                priority: 60,
            }]
        );

        yesterday.shutdown = Some(Shutdown {
            at: minute(17, 0),
            note: None,
        });
        let closed = GuardianContext {
            now,
            day: &today,
            yesterday: Some(&yesterday),
            tasks: &[],
        };

        assert!(Rules.evaluate(&closed).is_empty());
    }

    #[test]
    fn break_wins_over_an_unclosed_yesterday() {
        let today = read_model(day("2026-11-19"), vec![block(Lane::Focus, 480, 600)]);
        let yesterday = read_model(day("2026-11-18"), vec![block(Lane::Focus, 480, 570)]);
        let context = GuardianContext {
            now: minute(10, 0),
            day: &today,
            yesterday: Some(&yesterday),
            tasks: &[],
        };

        let suggestions = Rules.evaluate(&context);

        assert_eq!(suggestions.len(), 2);
        assert_eq!(suggestions[0].rule, RuleId::Break);
        assert_eq!(suggestions[1].rule, RuleId::UnclosedDay);
    }

    #[test]
    fn overload_defers_the_smallest_open_block() {
        let day = read_model(
            day("2026-11-19"),
            vec![
                block(Lane::Focus, 420, 1100),
                block(Lane::Shallow, 1100, 1200),
                block(Lane::Shallow, 1200, 1297),
            ],
        );
        let smallest = day.blocks[2].id;

        assert_eq!(
            Rules.evaluate(&context(&day, minute(8, 0))),
            vec![Suggestion {
                rule: RuleId::Overload,
                command: GuardianCommand::DeferBlock {
                    day: day.date,
                    block: smallest,
                },
                rationale_key: "guardian-rule-overload",
                priority: 80,
            }]
        );
    }

    #[test]
    fn overload_leaves_the_keystone_and_started_blocks_alone() {
        let mut day = read_model(
            day("2026-11-19"),
            vec![
                block(Lane::Focus, 420, 1100),
                block(Lane::Shallow, 1100, 1200),
                block(Lane::Shallow, 1200, 1297),
            ],
        );
        day.blocks[2].keystone = true;
        day.blocks[1].started_at = Some(minute(9, 0));
        day.blocks[1].state = BlockState::Active;
        let remaining = day.blocks[0].id;

        assert_eq!(
            Rules.evaluate(&context(&day, minute(8, 0))),
            vec![Suggestion {
                rule: RuleId::Overload,
                command: GuardianCommand::DeferBlock {
                    day: day.date,
                    block: remaining,
                },
                rationale_key: "guardian-rule-overload",
                priority: 80,
            }]
        );
    }

    #[test]
    fn overload_waits_for_eight_five_percent() {
        let exactly = read_model(day("2026-11-19"), vec![block(Lane::Focus, 420, 1236)]);
        let over = read_model(
            day("2026-11-19"),
            vec![
                block(Lane::Focus, 420, 1236),
                block(Lane::Shallow, 1236, 1237),
            ],
        );

        assert!(Rules.evaluate(&context(&exactly, minute(8, 0))).is_empty());
        assert_eq!(
            Rules
                .evaluate(&context(&over, minute(8, 0)))
                .first()
                .map(|suggestion| suggestion.rule),
            Some(RuleId::Overload)
        );
    }

    #[test]
    fn no_buffer_fires_only_when_a_deferral_restores_thirty_minutes() {
        let mut short_window = read_model(
            day("2026-11-19"),
            vec![block(Lane::Focus, 420, 450), block(Lane::Shallow, 450, 460)],
        );
        short_window.window = Interval::from_minutes(420, 480).expect("window");
        let smallest = short_window.blocks[1].id;

        assert_eq!(
            Rules.evaluate(&context(&short_window, minute(7, 50))),
            vec![Suggestion {
                rule: RuleId::NoBuffer,
                command: GuardianCommand::DeferBlock {
                    day: short_window.date,
                    block: smallest,
                },
                rationale_key: "guardian-rule-no-buffer",
                priority: 50,
            }]
        );

        let mut still_tight = read_model(
            day("2026-11-19"),
            vec![
                block(Lane::Focus, 420, 445),
                block(Lane::Shallow, 445, 455),
                block(Lane::Shallow, 455, 460),
            ],
        );
        still_tight.window = Interval::from_minutes(420, 480).expect("window");

        assert!(Rules
            .evaluate(&context(&still_tight, minute(7, 50)))
            .is_empty());
    }

    #[test]
    fn unmarked_block_waits_thirty_minutes_and_skips_rest() {
        let focus = block(Lane::Focus, 480, 570);
        let focus_id = focus.id;
        let rest = block(Lane::Rest, 480, 570);
        let day = read_model(day("2026-11-19"), vec![focus, rest]);

        assert!(Rules.evaluate(&context(&day, minute(9, 59))).is_empty());
        assert_eq!(
            Rules.evaluate(&context(&day, minute(10, 0))),
            vec![Suggestion {
                rule: RuleId::UnmarkedBlock,
                command: GuardianCommand::MarkBlockDone {
                    day: day.date,
                    block: focus_id,
                },
                rationale_key: "guardian-rule-unmarked-block",
                priority: 65,
            }]
        );
    }

    #[test]
    fn task_too_big_plans_the_part_that_fits() {
        let mut day = read_model(day("2026-11-19"), vec![block(Lane::Focus, 420, 480)]);
        day.window = Interval::from_minutes(420, 540).expect("window");
        let big = task("Write the proposal", Stage::Mission, Some(Minutes(90)));
        let small = task("Read the brief", Stage::Mission, Some(Minutes(60)));
        let guardian_context = GuardianContext {
            now: minute(8, 0),
            day: &day,
            yesterday: None,
            tasks: std::slice::from_ref(&big),
        };

        assert_eq!(
            Rules.evaluate(&guardian_context),
            vec![Suggestion {
                rule: RuleId::TaskTooBig,
                command: GuardianCommand::PlanTask {
                    task: big.id,
                    start: minute(8, 0),
                    duration: Minutes(60),
                },
                rationale_key: "guardian-rule-task-too-big",
                priority: 45,
            }]
        );

        let fits = GuardianContext {
            now: minute(8, 0),
            day: &day,
            yesterday: None,
            tasks: std::slice::from_ref(&small),
        };

        assert!(Rules.evaluate(&fits).is_empty());
    }

    #[test]
    fn task_too_big_starts_on_the_next_quarter_hour() {
        let mut day = read_model(day("2026-11-19"), Vec::new());
        day.window = Interval::from_minutes(480, 570).expect("window");
        let task = task("Write the proposal", Stage::Mission, Some(Minutes(90)));
        let guardian_context = GuardianContext {
            now: minute(8, 5),
            day: &day,
            yesterday: None,
            tasks: std::slice::from_ref(&task),
        };

        assert_eq!(
            Rules.evaluate(&guardian_context),
            vec![Suggestion {
                rule: RuleId::TaskTooBig,
                command: GuardianCommand::PlanTask {
                    task: task.id,
                    start: minute(8, 15),
                    duration: Minutes(75),
                },
                rationale_key: "guardian-rule-task-too-big",
                priority: 45,
            }]
        );
    }

    #[test]
    fn backlog_bloat_waits_for_more_than_a_dozen_tasks() {
        let day = read_model(day("2026-11-19"), Vec::new());
        let tasks: Vec<TaskReadModel> = (0..12)
            .map(|index| task(&format!("Idea {index}"), Stage::Idea, None))
            .collect();
        let at_limit = GuardianContext {
            now: minute(10, 0),
            day: &day,
            yesterday: None,
            tasks: &tasks,
        };

        assert!(Rules.evaluate(&at_limit).is_empty());

        let tasks: Vec<TaskReadModel> = (0..13)
            .map(|index| task(&format!("Idea {index}"), Stage::Idea, None))
            .collect();
        let over = GuardianContext {
            now: minute(10, 0),
            day: &day,
            yesterday: None,
            tasks: &tasks,
        };

        assert_eq!(
            Rules.evaluate(&over),
            vec![Suggestion {
                rule: RuleId::BacklogBloat,
                command: GuardianCommand::ReviewBacklog,
                rationale_key: "guardian-rule-backlog-bloat",
                priority: 30,
            }]
        );
    }

    #[test]
    fn drift_shifts_the_rest_of_the_day_to_the_next_quarter_hour() {
        let mut blocks = Vec::new();

        for (start, end) in [(480, 570), (570, 660), (660, 750), (750, 840)] {
            let mut block = block(Lane::Focus, start, end);
            block.actual = Some(Interval::from_minutes(start + 10, end + 10).expect("actual"));
            block.state = BlockState::Done;
            blocks.push(block);
        }

        blocks.push(block(Lane::Focus, 840, 900));

        let mut day = read_model(day("2026-11-19"), blocks);
        day.break_minutes = 10;

        assert_eq!(
            Rules.evaluate(&context(&day, minute(14, 32))),
            vec![Suggestion {
                rule: RuleId::Drift,
                command: GuardianCommand::ShiftDay {
                    day: day.date,
                    delta: 45,
                },
                rationale_key: "guardian-rule-drift",
                priority: 40,
            }]
        );
    }

    #[test]
    fn drift_stays_quiet_when_the_shift_would_collide() {
        let mut blocks = Vec::new();

        for (start, end) in [(480, 570), (570, 660), (660, 750), (750, 840)] {
            let mut block = block(Lane::Focus, start, end);
            block.actual = Some(Interval::from_minutes(start + 10, end + 10).expect("actual"));
            block.state = BlockState::Done;
            blocks.push(block);
        }

        blocks.push(block(Lane::Focus, 840, 900));
        let mut active = block(Lane::Shallow, 900, 960);
        active.state = BlockState::Active;
        active.started_at = Some(minute(15, 0));
        blocks.push(active);

        let mut day = read_model(day("2026-11-19"), blocks);
        day.break_minutes = 10;

        assert!(Rules.evaluate(&context(&day, minute(14, 32))).is_empty());
    }

    #[test]
    fn evaluation_is_deterministic() {
        let today = read_model(day("2026-11-19"), vec![block(Lane::Focus, 480, 600)]);
        let context = context(&today, minute(10, 0));

        assert_eq!(Rules.evaluate(&context), Rules.evaluate(&context));
    }
}
