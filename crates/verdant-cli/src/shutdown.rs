//! Closes a day from the command line.
//!
//! Closing is the same use case the shutdown panel calls, but the CLI cannot ask a
//! question, so the policy for unfinished blocks is a required flag. The command reports
//! what actually happened: blocks already waiting tomorrow keep their slot, so a move
//! policy can leave a few behind.

use verdant_app::{AppService, CloseWeek, DayPolicy, DayReadModel, ShutdownDay};
use verdant_domain::{BlockState, DayId, IsoWeek, MinuteOfDay, UnresolvedPolicy};

use crate::args::{DayPolicyOverride, Unfinished};
use crate::copy::Text;
use crate::CliError;

/// Closes `day` and prints the outcome.
pub fn execute(
    service: &mut AppService,
    text: &Text,
    day: DayId,
    policy: Unfinished,
    note: Option<String>,
    at: Option<MinuteOfDay>,
) -> Result<(), CliError> {
    let before = service.load_day(day).map_err(CliError::Read)?;

    if let Some(shutdown) = before.as_ref().and_then(|model| model.shutdown.as_ref()) {
        println!("{}", text.already_closed(day, shutdown.at));

        return Ok(());
    }

    let unfinished = before.as_ref().map_or(0, DayReadModel::unfinished_count);
    let moved_before = state_count(before.as_ref(), BlockState::Moved);
    let dropped_before = state_count(before.as_ref(), BlockState::Dropped);

    let command = ShutdownDay {
        day,
        note,
        policy: domain_policy(policy),
    };

    match at {
        Some(at) => service.shutdown_day_at(command, at),
        None => service.shutdown_day(command),
    }
    .map_err(CliError::Change)?;

    let after = service.load_day(day).map_err(CliError::Read)?;
    let Some(model) = after.as_ref() else {
        return Err(CliError::NotClosed);
    };
    let Some(shutdown) = model.shutdown.as_ref() else {
        return Err(CliError::NotClosed);
    };

    let moved = state_count(Some(model), BlockState::Moved).saturating_sub(moved_before);
    let dropped = state_count(Some(model), BlockState::Dropped).saturating_sub(dropped_before);
    let kept = unfinished.saturating_sub(moved).saturating_sub(dropped);

    println!("{}", text.closed(day, shutdown.at));
    println!("{}", text.unfinished_outcome(policy, kept, moved, dropped));

    Ok(())
}

/// Closes every open day of a week with one default policy and optional day overrides.
pub fn execute_week(
    service: &mut AppService,
    text: &Text,
    week: IsoWeek,
    policy: Unfinished,
    overrides: &[DayPolicyOverride],
    at: Option<MinuteOfDay>,
) -> Result<(), CliError> {
    let until = service.today();
    let days = week.days();
    let mut policies = Vec::with_capacity(overrides.len());

    for override_policy in overrides {
        let day = crate::resolve_day(service, Some(&override_policy.day))?;

        if !days.contains(&day) {
            return Err(CliError::DayPolicyOutsideWeek(day.as_iso_string()));
        }

        if policies
            .iter()
            .any(|existing: &DayPolicy| existing.day == day)
        {
            return Err(CliError::DuplicateDayPolicy(day.as_iso_string()));
        }

        policies.push(DayPolicy {
            day,
            policy: domain_policy(override_policy.policy),
        });
    }

    let outcome = service
        .close_week(CloseWeek {
            week,
            until,
            at,
            policy: domain_policy(policy),
            policies,
        })
        .map_err(CliError::Change)?;

    if outcome.closed.is_empty() {
        println!("{}", text.week_nothing(week.week));

        return Ok(());
    }

    for day in &outcome.closed {
        println!("{}", text.closed(*day, outcome.at));
    }

    for line in text.week_unfinished_lines(
        outcome.moved,
        outcome.dropped,
        outcome.kept,
        outcome.carried_to,
    ) {
        println!("{line}");
    }
    println!("{}", text.week_closed(week.week, outcome.closed.len()));

    if !outcome.skipped.is_empty() {
        println!("{}", text.week_skipped(outcome.skipped.len()));
    }

    Ok(())
}

fn state_count(model: Option<&DayReadModel>, state: BlockState) -> usize {
    model.map_or(0, |model| {
        model
            .blocks
            .iter()
            .filter(|block| block.state == state)
            .count()
    })
}

fn domain_policy(policy: Unfinished) -> UnresolvedPolicy {
    match policy {
        Unfinished::Move => UnresolvedPolicy::MoveToTomorrow,
        Unfinished::Drop => UnresolvedPolicy::Drop,
        Unfinished::Keep => UnresolvedPolicy::Keep,
    }
}
