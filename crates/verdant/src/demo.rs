//! Deterministic sample data for reviews and screenshots.
//!
//! Demo mode seeds week 47 of 2026 through the same use cases the UI uses, so the
//! screenshots exercise the event log, the projections and the read models instead of a
//! hand-built view. Seeding is skipped when the database already has events.

use time::macros::datetime;
use time::OffsetDateTime;
use verdant_app::{
    AppError, AppService, CaptureIdea, LogUnplanned, MarkBlock, PlanBlock, PromoteIdea,
    RecordActual, SetKeystone,
};
use verdant_domain::{DayId, Interval, IsoWeek, Lane, Minutes, Outcome};

/// The instant demo mode freezes the clock at: Thursday, 19 November 2026, 14:32.
pub fn now() -> OffsetDateTime {
    datetime!(2026-11-19 14:32 UTC)
}

/// Seeds the demo database when it is empty.
///
/// # Errors
///
/// Returns the first [`AppError`] raised by a use case while writing the sample events.
pub fn seed(service: &mut AppService) -> Result<(), AppError> {
    if service.count_events()? > 0 {
        return Ok(());
    }

    let days = (IsoWeek {
        year: 2026,
        week: 47,
    })
    .days();
    let Some(days) = days.get(0..7) else {
        return Ok(());
    };

    seed_blocks(service, days[0], MONDAY, None)?;
    seed_blocks(service, days[1], TUESDAY, None)?;
    seed_blocks(service, days[2], WEDNESDAY, Some("Design the store"))?;
    seed_blocks(service, days[3], THURSDAY, Some("Write the garden brief"))?;
    // Thursday is still in progress at 14:32: two blocks are planned and not done yet,
    // so the shutdown pane and tomorrow's draft have something real to resolve.
    seed_open(
        service,
        days[3],
        "Clear the inbox",
        Lane::Shallow,
        1005,
        1035,
    )?;
    seed_open(
        service,
        days[3],
        "Write the shutdown flow",
        Lane::Focus,
        1050,
        1095,
    )?;
    seed_unplanned(
        service,
        days[3],
        "Fix Ana's import bug",
        Lane::Shallow,
        1020,
        1045,
    )?;

    // A few open items so the backlog drawer is not empty during a review.
    mission(service, "Promote the spike notes", 25, Lane::Focus)?;
    mission(service, "Reply to Ana", 15, Lane::Shallow)?;
    mission(service, "Order soil", 10, Lane::Rest)?;
    service.capture_idea(CaptureIdea {
        title: "Sketch the reading nook".to_owned(),
    })?;

    Ok(())
}

#[derive(Clone, Copy)]
struct Seed {
    title: &'static str,
    lane: Lane,
    start: u16,
    end: u16,
    actual: Option<(u16, u16)>,
}

const fn planned(title: &'static str, lane: Lane, start: u16, end: u16) -> Seed {
    Seed {
        title,
        lane,
        start,
        end,
        actual: None,
    }
}

const fn recorded(
    title: &'static str,
    lane: Lane,
    start: u16,
    end: u16,
    actual: (u16, u16),
) -> Seed {
    Seed {
        title,
        lane,
        start,
        end,
        actual: Some(actual),
    }
}

const MONDAY: &[Seed] = &[
    recorded("Draft the garden brief", Lane::Focus, 480, 570, (485, 575)),
    planned("Read the spike notes", Lane::Focus, 600, 660),
    planned("Triage the inbox", Lane::Shallow, 675, 705),
    planned("Walk", Lane::Rest, 780, 800),
    planned("Review pull requests", Lane::Shallow, 840, 870),
];

const TUESDAY: &[Seed] = &[
    recorded("Shape the week", Lane::Focus, 510, 600, (515, 605)),
    planned("Renderer pass", Lane::Focus, 615, 660),
    planned("Write the notes", Lane::Focus, 675, 720),
    planned("Reply to Ana", Lane::Shallow, 780, 810),
    planned("Tea", Lane::Rest, 900, 930),
];

const WEDNESDAY: &[Seed] = &[
    recorded("Design the store", Lane::Focus, 480, 570, (490, 580)),
    planned("Planning sync", Lane::Shallow, 600, 645),
    planned("Walk", Lane::Rest, 780, 810),
];

const THURSDAY: &[Seed] = &[
    recorded("Write the garden brief", Lane::Focus, 480, 570, (490, 575)),
    recorded("Review pull requests", Lane::Shallow, 585, 630, (590, 625)),
    recorded("Renderer: drift pass", Lane::Focus, 645, 735, (640, 740)),
    recorded("Walk", Lane::Rest, 810, 855, (820, 850)),
    recorded("Planning sync", Lane::Shallow, 900, 990, (910, 965)),
    recorded("Read", Lane::Rest, 1110, 1155, (1115, 1150)),
];

fn seed_blocks(
    service: &mut AppService,
    day: DayId,
    seeds: &[Seed],
    keystone: Option<&str>,
) -> Result<(), AppError> {
    for seed in seeds {
        let task = mission(
            service,
            seed.title,
            seed.end.saturating_sub(seed.start),
            seed.lane,
        )?;

        if keystone == Some(seed.title) {
            service.set_keystone(SetKeystone { day, task })?;
        }

        let block = service.plan_block(PlanBlock {
            day,
            interval: interval(seed.start, seed.end)?,
            lane: seed.lane,
            task: Some(task),
            note: None,
        })?;

        if let Some((start, end)) = seed.actual {
            service.record_actual(RecordActual {
                day,
                block,
                interval: interval(start, end)?,
            })?;
        }

        service.mark_block(MarkBlock {
            day,
            block,
            outcome: Outcome::Done,
        })?;
        service.complete_task(task)?;
    }

    Ok(())
}

fn seed_open(
    service: &mut AppService,
    day: DayId,
    title: &str,
    lane: Lane,
    start: u16,
    end: u16,
) -> Result<(), AppError> {
    service.plan_block(PlanBlock {
        day,
        interval: interval(start, end)?,
        lane,
        task: None,
        note: Some(title.to_owned()),
    })?;
    Ok(())
}

fn seed_unplanned(
    service: &mut AppService,
    day: DayId,
    title: &str,
    lane: Lane,
    start: u16,
    end: u16,
) -> Result<(), AppError> {
    // `BlockLogged` already projects the block as done; it has no plan to confirm.
    service
        .log_unplanned(LogUnplanned {
            day,
            interval: interval(start, end)?,
            lane,
            task: None,
            note: Some(title.to_owned()),
        })
        .map(|_block| ())
}

fn mission(
    service: &mut AppService,
    title: &str,
    estimate: u16,
    lane: Lane,
) -> Result<verdant_domain::TaskId, AppError> {
    let task = service.capture_idea(CaptureIdea {
        title: title.to_owned(),
    })?;

    service.promote_idea(PromoteIdea {
        task,
        estimate: Minutes(estimate),
        lane,
    })?;

    Ok(task)
}

fn interval(start: u16, end: u16) -> Result<Interval, AppError> {
    Interval::from_minutes(start, end).map_err(|_| AppError::InvalidInterval)
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdant_app::memory::{FixedClock, InMemoryEventStore, SeqIdGen};

    fn service() -> AppService {
        AppService::new(
            Box::new(InMemoryEventStore::new()),
            Box::new(FixedClock::new(now())),
            Box::new(SeqIdGen::new()),
        )
    }

    #[test]
    fn seeding_builds_the_sample_week_once() {
        let mut service = service();
        seed(&mut service).expect("seed");

        let days = (IsoWeek {
            year: 2026,
            week: 47,
        })
        .days();
        let week = service
            .load_week(IsoWeek {
                year: 2026,
                week: 47,
            })
            .expect("week");
        let thursday = &week.days[3];

        assert!(thursday.has_keystone);
        assert!(thursday.keystone_done);
        assert_eq!(thursday.done, [2, 3, 2]);

        let day = service
            .load_day(days[3])
            .expect("read")
            .expect("seeded day");

        assert_eq!(day.blocks.len(), 9);
        assert!(!day.is_closed());

        let events = service.count_events().expect("count");
        assert!(events > 40);

        seed(&mut service).expect("seed again");
        assert_eq!(service.count_events().expect("count"), events);
    }
}
