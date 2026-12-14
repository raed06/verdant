//! Executes the palette grammar against the application service.
//!
//! The CLI does not invent a second grammar: `run` passes one argument to
//! `verdant_app::parse_intent` and then calls the same use cases as the widgets. Commands
//! that only open a pane in the app return a clear, localized error.

use verdant_app::{
    parse_intent, AppService, CaptureIdea, DayReadModel, DayRef, Intent, MoveBlock, PlanBlock,
    RetitleBlock, TakeBreak, TaskReadModel,
};
use verdant_domain::{DayId, Interval, MinuteOfDay, MoveReason};

use crate::copy::Text;
use crate::CliError;

/// Parses and runs one palette command against `selected`.
pub fn execute(
    service: &mut AppService,
    text: &Text,
    selected: DayId,
    payload: &str,
) -> Result<(), CliError> {
    let intent = parse_intent(payload).map_err(CliError::Intent)?;

    match intent {
        Intent::CaptureIdea { title } => {
            service
                .capture_idea(CaptureIdea {
                    title: title.clone(),
                })
                .map_err(CliError::Change)?;
            println!("{}", text.idea_captured(&title));
        }
        Intent::PlanBlock {
            title,
            day,
            start,
            duration,
            lane,
        } => {
            let day = resolve_day(selected, day)?;
            let model = load_model(service, day)?;
            let start = start.unwrap_or_else(|| model.first_free_start(duration));
            let interval = interval(start, duration.0)?;

            service
                .plan_block(PlanBlock {
                    day,
                    interval,
                    lane,
                    task: None,
                    note: Some(title.clone()),
                })
                .map_err(CliError::Change)?;
            println!("{}", text.block_planned(&title, interval));
        }
        Intent::MoveBlock { block, start } => {
            let model = load_model(service, selected)?;
            let (entry, planned) = model.planned_block(block).ok_or(CliError::BlockNotFound)?;
            let id = entry.id;
            let interval = interval(start, planned.duration().0)?;

            service
                .move_block(MoveBlock {
                    day: selected,
                    block: id,
                    interval,
                    reason: MoveReason::Manual,
                })
                .map_err(CliError::Change)?;
            println!("{}", text.block_moved(interval));
        }
        Intent::RetitleBlock { block, title } => {
            let model = load_model(service, selected)?;
            let id = model
                .planned_block(block)
                .map(|(entry, _)| entry.id)
                .ok_or(CliError::BlockNotFound)?;

            service
                .retitle_block(RetitleBlock {
                    day: selected,
                    block: id,
                    title: title.clone(),
                })
                .map_err(CliError::Change)?;
            println!("{}", text.block_retitled(&title));
        }
        Intent::CompleteTask { task } => {
            let entry = backlog_entry(service, task)?;

            service.complete_task(entry.id).map_err(CliError::Change)?;
            println!("{}", text.task_done(&entry.title));
        }
        Intent::DropTask { task } => {
            let entry = backlog_entry(service, task)?;

            service.drop_task(entry.id).map_err(CliError::Change)?;
            println!("{}", text.task_dropped(&entry.title));
        }
        Intent::StartBreak { minutes } => {
            service
                .take_break(TakeBreak {
                    day: selected,
                    minutes,
                })
                .map_err(CliError::Change)?;
            println!("{}", text.break_taken(minutes));
        }
        Intent::ExportDay { day } => {
            let day = resolve_day(selected, day)?;
            let markdown = service.export_markdown(day, text).map_err(CliError::Read)?;

            print!("{markdown}");
        }
        Intent::OpenBacklog | Intent::OpenShutdown | Intent::OpenGuardian => {
            return Err(CliError::UiOnly);
        }
    }

    Ok(())
}

fn resolve_day(selected: DayId, day: DayRef) -> Result<DayId, CliError> {
    match day {
        DayRef::Selected => Ok(selected),
        DayRef::Next => selected.next().ok_or(CliError::DayOutOfRange),
    }
}

fn load_model(service: &AppService, day: DayId) -> Result<DayReadModel, CliError> {
    Ok(service
        .load_day(day)
        .map_err(CliError::Read)?
        .unwrap_or_else(|| DayReadModel::empty(day)))
}

fn backlog_entry(service: &AppService, index: usize) -> Result<TaskReadModel, CliError> {
    let index = index.checked_sub(1).ok_or(CliError::TaskNotFound)?;

    service
        .load_backlog()
        .map_err(CliError::Read)?
        .into_iter()
        .nth(index)
        .ok_or(CliError::TaskNotFound)
}

fn interval(start: MinuteOfDay, duration: u16) -> Result<Interval, CliError> {
    Interval::from_minutes(start.minutes(), start.minutes().saturating_add(duration))
        .map_err(|_| CliError::InvalidInterval)
}
