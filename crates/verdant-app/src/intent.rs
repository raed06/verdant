//! Deterministic command palette grammar.
//!
//! The palette is the first driver of the intent protocol described in `DESIGN.md` §10.
//! It turns a short text command into an [`Intent`] and never touches storage. The
//! application layer resolves the intent through the same use cases as the widgets, so a
//! future voice or MCP driver can reuse the same contract.
//!
//! # Grammar (v0.1)
//!
//! Commands are case-insensitive and use English keywords.
//!
//! | Command | Effect |
//! |---|---|
//! | `add "title"` | capture an idea |
//! | `add "title" 30m [lane] [today\|tomorrow]` | plan a block in the first free slot |
//! | `plan "title" 45m [at 09:00] [lane] [today\|tomorrow]` | plan a block |
//! | `move block 3 to 15:00` | move the third planned block |
//! | `rename block 3 to "Review the brief"` | change a block's title |
//! | `done mission 2` | mark a backlog mission as done |
//! | `drop task 4` | abandon an open backlog task |
//! | `start break [10m]` or `break` | record a break |
//! | `open backlog\|guardian\|shutdown` | open a drawer pane |
//! | `close the day` | open the shutdown flow |
//! | `export day` or `export [today\|tomorrow]` | save the day as Markdown |
//!
//! Durations accept `30m`, `1h` and `1h30m`; a bare number means minutes. Times use
//! `HH:MM`. Lanes are `focus`, `shallow` and `rest`, and default to Focus. Days are
//! `today` and `tomorrow`, and default to the day on screen. Backlog numbers are one-based
//! in the order the backlog drawer shows: ideas first, then missions, each by title.
//!
//! # Example
//!
//! ```
//! use verdant_app::{parse_intent, DayRef, Intent};
//! use verdant_domain::{Lane, Minutes};
//!
//! let intent = parse_intent(r#"add "review PR" 30m shallow tomorrow"#)?;
//!
//! assert_eq!(
//!     intent,
//!     Intent::PlanBlock {
//!         title: "review PR".to_owned(),
//!         day: DayRef::Next,
//!         start: None,
//!         duration: Minutes(30),
//!         lane: Lane::Shallow,
//!     }
//! );
//! # Ok::<(), verdant_app::ParseError>(())
//! ```

use verdant_domain::{Lane, MinuteOfDay, Minutes, MINUTES_PER_DAY};

/// Day a palette command refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayRef {
    /// The day currently open in the day page.
    Selected,
    /// The day after the one currently open.
    Next,
}

/// A validated palette command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    /// Capture a new idea in the backlog.
    CaptureIdea {
        /// Idea title.
        title: String,
    },
    /// Plan a block in the Plan column.
    PlanBlock {
        /// Block title, stored as its note.
        title: String,
        /// Day that receives the block.
        day: DayRef,
        /// Start minute, or `None` to use the first free slot.
        start: Option<MinuteOfDay>,
        /// Block duration.
        duration: Minutes,
        /// Lane the block belongs to.
        lane: Lane,
    },
    /// Move a planned block to another start.
    MoveBlock {
        /// One-based index in the day's Plan column.
        block: usize,
        /// New start minute; the duration is preserved.
        start: MinuteOfDay,
    },
    /// Change the title of a planned block.
    RetitleBlock {
        /// One-based index in the day's Plan column.
        block: usize,
        /// New title.
        title: String,
    },
    /// Complete a mission from the backlog.
    CompleteTask {
        /// One-based index in the backlog drawer.
        task: usize,
    },
    /// Abandon an open task from the backlog.
    DropTask {
        /// One-based index in the backlog drawer.
        task: usize,
    },
    /// Record a break.
    StartBreak {
        /// Minutes of rest.
        minutes: Minutes,
    },
    /// Open the backlog pane.
    OpenBacklog,
    /// Open the shutdown pane.
    OpenShutdown,
    /// Open the guardian pane.
    OpenGuardian,
    /// Save a day as Markdown.
    ExportDay {
        /// Day to export.
        day: DayRef,
    },
}

/// Why a palette command could not be parsed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The input was empty.
    Empty,
    /// The first word is not a supported command.
    UnknownCommand,
    /// A command needed a quoted title and found none.
    MissingTitle,
    /// A quoted title never closed.
    UnclosedQuote,
    /// A command needed a duration and found none.
    MissingDuration,
    /// The duration token was not understood.
    InvalidDuration,
    /// The time token was not understood or leaves the day.
    InvalidTime,
    /// The block reference was not a positive number.
    InvalidBlock,
    /// The backlog reference was not a positive number.
    InvalidTask,
    /// A valid command carried trailing words it does not understand.
    UnexpectedToken,
}

/// Parses one palette command.
///
/// # Errors
///
/// Returns a [`ParseError`] when the text does not match the v0.1 grammar. The error is a
/// stable variant, so the interface layer can translate it without parsing prose.
pub fn parse(input: &str) -> Result<Intent, ParseError> {
    let input = input.trim();

    if input.is_empty() {
        return Err(ParseError::Empty);
    }

    let (command, rest) = split_word(input);

    match command.to_ascii_lowercase().as_str() {
        "add" => parse_add(rest),
        "plan" => parse_plan(rest),
        "move" => parse_move(rest),
        "rename" => parse_rename(rest),
        "done" => parse_done(rest),
        "drop" => parse_drop(rest),
        "start" => parse_start(rest),
        "break" => parse_break(rest),
        "open" => parse_open(rest),
        "close" => parse_close(rest),
        "export" => parse_export(rest),
        "backlog" => empty_then(rest, Intent::OpenBacklog),
        "guardian" => empty_then(rest, Intent::OpenGuardian),
        "shutdown" => empty_then(rest, Intent::OpenShutdown),
        _ => Err(ParseError::UnknownCommand),
    }
}

fn parse_add(rest: &str) -> Result<Intent, ParseError> {
    let (title, rest) = quoted_title(rest)?;

    if rest.is_empty() {
        return Ok(Intent::CaptureIdea { title });
    }

    let (token, rest) = split_word(rest);
    let duration = duration(token).ok_or(ParseError::InvalidDuration)?;

    parse_plan_tail(title, duration, rest)
}

fn parse_plan(rest: &str) -> Result<Intent, ParseError> {
    let (title, rest) = quoted_title(rest)?;

    if rest.is_empty() {
        return Err(ParseError::MissingDuration);
    }

    let (token, rest) = split_word(rest);
    let duration = duration(token).ok_or(ParseError::InvalidDuration)?;

    parse_plan_tail(title, duration, rest)
}

fn parse_plan_tail(title: String, duration: Minutes, rest: &str) -> Result<Intent, ParseError> {
    let mut rest = rest.trim();
    let mut start = None;
    let mut lane = Lane::Focus;
    let mut day = DayRef::Selected;

    if !rest.is_empty() {
        let (token, remaining) = split_word(rest);

        if token.eq_ignore_ascii_case("at") {
            if remaining.is_empty() {
                return Err(ParseError::InvalidTime);
            }

            let (time, remaining) = split_word(remaining);
            start = Some(time_of_day(time).ok_or(ParseError::InvalidTime)?);
            rest = remaining;
        }
    }

    if !rest.is_empty() {
        let (token, remaining) = split_word(rest);

        if let Some(parsed) = lane_of(token) {
            lane = parsed;
            rest = remaining;
        }
    }

    if !rest.is_empty() {
        let (token, remaining) = split_word(rest);

        if let Some(parsed) = day_of(token) {
            day = parsed;
            rest = remaining;
        }
    }

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    if let Some(start) = start {
        let end = u32::from(start.minutes()) + u32::from(duration.0);

        if end > u32::from(MINUTES_PER_DAY) {
            return Err(ParseError::InvalidTime);
        }
    }

    Ok(Intent::PlanBlock {
        title,
        day,
        start,
        duration,
        lane,
    })
}

fn parse_move(rest: &str) -> Result<Intent, ParseError> {
    let (block, rest) = split_word(rest);

    if !block.eq_ignore_ascii_case("block") {
        return Err(ParseError::InvalidBlock);
    }

    let (number, rest) = split_word(rest);
    let block = number
        .parse::<usize>()
        .ok()
        .filter(|index| *index > 0)
        .ok_or(ParseError::InvalidBlock)?;
    let (to, rest) = split_word(rest);

    if !to.eq_ignore_ascii_case("to") {
        return Err(ParseError::InvalidBlock);
    }

    let (time, rest) = split_word(rest);

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    Ok(Intent::MoveBlock {
        block,
        start: time_of_day(time).ok_or(ParseError::InvalidTime)?,
    })
}

fn parse_rename(rest: &str) -> Result<Intent, ParseError> {
    let (block, rest) = split_word(rest);

    if !block.eq_ignore_ascii_case("block") {
        return Err(ParseError::InvalidBlock);
    }

    let (number, rest) = split_word(rest);
    let block = number
        .parse::<usize>()
        .ok()
        .filter(|index| *index > 0)
        .ok_or(ParseError::InvalidBlock)?;
    let (to, rest) = split_word(rest);

    if !to.eq_ignore_ascii_case("to") {
        return Err(ParseError::InvalidBlock);
    }

    let (title, rest) = quoted_title(rest)?;

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    Ok(Intent::RetitleBlock { block, title })
}

fn parse_done(rest: &str) -> Result<Intent, ParseError> {
    let (stage, rest) = split_word(rest);

    if !stage.eq_ignore_ascii_case("mission") {
        return Err(ParseError::InvalidTask);
    }

    Ok(Intent::CompleteTask {
        task: task_index(rest)?,
    })
}

fn parse_drop(rest: &str) -> Result<Intent, ParseError> {
    let (stage, rest) = split_word(rest);
    let stage = stage.to_ascii_lowercase();

    if stage != "task" && stage != "mission" && stage != "idea" {
        return Err(ParseError::InvalidTask);
    }

    Ok(Intent::DropTask {
        task: task_index(rest)?,
    })
}

fn task_index(input: &str) -> Result<usize, ParseError> {
    let (number, rest) = split_word(input);

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    number
        .parse::<usize>()
        .ok()
        .filter(|index| *index > 0)
        .ok_or(ParseError::InvalidTask)
}

fn parse_start(rest: &str) -> Result<Intent, ParseError> {
    let (command, rest) = split_word(rest);

    if command.eq_ignore_ascii_case("break") {
        parse_break(rest)
    } else {
        Err(ParseError::UnknownCommand)
    }
}

fn parse_break(rest: &str) -> Result<Intent, ParseError> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Ok(Intent::StartBreak {
            minutes: Minutes(10),
        });
    }

    let (token, rest) = split_word(rest);

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    Ok(Intent::StartBreak {
        minutes: duration(token).ok_or(ParseError::InvalidDuration)?,
    })
}

fn parse_open(rest: &str) -> Result<Intent, ParseError> {
    let (pane, rest) = split_word(rest);

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    match pane.to_ascii_lowercase().as_str() {
        "backlog" => Ok(Intent::OpenBacklog),
        "shutdown" => Ok(Intent::OpenShutdown),
        "guardian" => Ok(Intent::OpenGuardian),
        _ => Err(ParseError::UnknownCommand),
    }
}

fn parse_close(rest: &str) -> Result<Intent, ParseError> {
    let rest = rest.trim();

    if rest.is_empty() || rest.eq_ignore_ascii_case("day") || rest.eq_ignore_ascii_case("the day") {
        Ok(Intent::OpenShutdown)
    } else {
        Err(ParseError::UnexpectedToken)
    }
}

fn parse_export(rest: &str) -> Result<Intent, ParseError> {
    let rest = rest.trim();

    if rest.is_empty() {
        return Ok(Intent::ExportDay {
            day: DayRef::Selected,
        });
    }

    let (token, rest) = split_word(rest);

    if !rest.is_empty() {
        return Err(ParseError::UnexpectedToken);
    }

    if token.eq_ignore_ascii_case("day") {
        return Ok(Intent::ExportDay {
            day: DayRef::Selected,
        });
    }

    day_of(token)
        .map(|day| Intent::ExportDay { day })
        .ok_or(ParseError::UnexpectedToken)
}

fn empty_then(rest: &str, intent: Intent) -> Result<Intent, ParseError> {
    if rest.trim().is_empty() {
        Ok(intent)
    } else {
        Err(ParseError::UnexpectedToken)
    }
}

fn quoted_title(input: &str) -> Result<(String, &str), ParseError> {
    let input = input.trim();

    if !input.starts_with('"') {
        return Err(ParseError::MissingTitle);
    }

    let rest = &input[1..];
    let end = rest.find('"').ok_or(ParseError::UnclosedQuote)?;
    let title = rest[..end].trim();

    if title.is_empty() {
        return Err(ParseError::MissingTitle);
    }

    Ok((title.to_owned(), rest[end + 1..].trim()))
}

fn split_word(input: &str) -> (&str, &str) {
    let input = input.trim();

    match input.find(char::is_whitespace) {
        Some(index) => (&input[..index], input[index..].trim()),
        None => (input, ""),
    }
}

fn time_of_day(token: &str) -> Option<MinuteOfDay> {
    let (hour, minute) = token.split_once(':')?;

    if minute.contains(':') {
        return None;
    }

    let hour = hour.parse::<u8>().ok()?;
    let minute = minute.parse::<u8>().ok()?;

    MinuteOfDay::from_clock(hour, minute)
}

fn duration(token: &str) -> Option<Minutes> {
    let token = token.to_ascii_lowercase();

    if token.is_empty() {
        return None;
    }

    let total = if let Some((hours, rest)) = token.split_once('h') {
        let hours = if hours.is_empty() {
            0
        } else {
            hours.parse::<u16>().ok()?
        };
        let minutes = if rest.is_empty() {
            0
        } else {
            let rest = rest.trim_end_matches("min").trim_end_matches('m');
            rest.parse::<u16>().ok()?
        };

        hours.checked_mul(60)?.checked_add(minutes)?
    } else {
        let minutes = token.trim_end_matches("min").trim_end_matches('m');

        minutes.parse::<u16>().ok()?
    };

    (total > 0 && total <= MINUTES_PER_DAY).then_some(Minutes(total))
}

fn lane_of(token: &str) -> Option<Lane> {
    match token.to_ascii_lowercase().as_str() {
        "focus" => Some(Lane::Focus),
        "shallow" => Some(Lane::Shallow),
        "rest" => Some(Lane::Rest),
        _ => None,
    }
}

fn day_of(token: &str) -> Option<DayRef> {
    match token.to_ascii_lowercase().as_str() {
        "today" => Some(DayRef::Selected),
        "tomorrow" => Some(DayRef::Next),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_without_a_duration_captures_an_idea() {
        assert_eq!(
            parse(r#"add "review PR""#),
            Ok(Intent::CaptureIdea {
                title: "review PR".to_owned(),
            })
        );
    }

    #[test]
    fn add_with_a_duration_plans_the_first_free_slot() {
        assert_eq!(
            parse(r#"add "review PR" 30m shallow tomorrow"#),
            Ok(Intent::PlanBlock {
                title: "review PR".to_owned(),
                day: DayRef::Next,
                start: None,
                duration: Minutes(30),
                lane: Lane::Shallow,
            })
        );
    }

    #[test]
    fn plan_accepts_a_time_lane_and_day() {
        assert_eq!(
            parse(r#"plan "Write section 3" 1h30m at 09:15 rest tomorrow"#),
            Ok(Intent::PlanBlock {
                title: "Write section 3".to_owned(),
                day: DayRef::Next,
                start: MinuteOfDay::from_clock(9, 15),
                duration: Minutes(90),
                lane: Lane::Rest,
            })
        );
    }

    #[test]
    fn plan_defaults_to_focus_today() {
        assert_eq!(
            parse(r#"plan "Read the brief" 45m"#),
            Ok(Intent::PlanBlock {
                title: "Read the brief".to_owned(),
                day: DayRef::Selected,
                start: None,
                duration: Minutes(45),
                lane: Lane::Focus,
            })
        );
    }

    #[test]
    fn move_reads_a_one_based_block_index() {
        assert_eq!(
            parse("move block 3 to 15:00"),
            Ok(Intent::MoveBlock {
                block: 3,
                start: MinuteOfDay::from_clock(15, 0).expect("time"),
            })
        );
    }

    #[test]
    fn break_defaults_to_ten_minutes_and_accepts_a_duration() {
        assert_eq!(
            parse("start break"),
            Ok(Intent::StartBreak {
                minutes: Minutes(10),
            })
        );
        assert_eq!(
            parse("break 15m"),
            Ok(Intent::StartBreak {
                minutes: Minutes(15),
            })
        );
    }

    #[test]
    fn panes_and_the_shutdown_flow_have_short_forms() {
        assert_eq!(parse("open backlog"), Ok(Intent::OpenBacklog));
        assert_eq!(parse("guardian"), Ok(Intent::OpenGuardian));
        assert_eq!(parse("shutdown"), Ok(Intent::OpenShutdown));
        assert_eq!(parse("close the day"), Ok(Intent::OpenShutdown));
        assert_eq!(parse("close day"), Ok(Intent::OpenShutdown));
    }

    #[test]
    fn rename_reads_a_one_based_block_and_a_quoted_title() {
        assert_eq!(
            parse(r#"rename block 2 to "Review the brief""#),
            Ok(Intent::RetitleBlock {
                block: 2,
                title: "Review the brief".to_owned(),
            })
        );
    }

    #[test]
    fn rename_rejects_bad_references_and_missing_titles() {
        assert_eq!(
            parse(r#"rename task 1 to "Review""#),
            Err(ParseError::InvalidBlock)
        );
        assert_eq!(
            parse(r#"rename block 0 to "Review""#),
            Err(ParseError::InvalidBlock)
        );
        assert_eq!(
            parse("rename block 1 to Review"),
            Err(ParseError::MissingTitle)
        );
        assert_eq!(
            parse(r#"rename block 1 to "Review"#),
            Err(ParseError::UnclosedQuote)
        );
        assert_eq!(
            parse(r#"rename block 1 to "Review" later"#),
            Err(ParseError::UnexpectedToken)
        );
    }

    #[test]
    fn backlog_commands_read_a_one_based_task_index() {
        assert_eq!(
            parse("done mission 2"),
            Ok(Intent::CompleteTask { task: 2 })
        );
        assert_eq!(parse("drop task 4"), Ok(Intent::DropTask { task: 4 }));
        assert_eq!(parse("drop mission 1"), Ok(Intent::DropTask { task: 1 }));
        assert_eq!(parse("drop idea 3"), Ok(Intent::DropTask { task: 3 }));
    }

    #[test]
    fn backlog_commands_reject_bad_references() {
        assert_eq!(parse("done idea 1"), Err(ParseError::InvalidTask));
        assert_eq!(parse("done mission 0"), Err(ParseError::InvalidTask));
        assert_eq!(parse("done mission"), Err(ParseError::InvalidTask));
        assert_eq!(parse("drop task one"), Err(ParseError::InvalidTask));
        assert_eq!(parse("drop block 1"), Err(ParseError::InvalidTask));
        assert_eq!(parse("drop task 1 later"), Err(ParseError::UnexpectedToken));
    }

    #[test]
    fn export_defaults_to_the_selected_day_and_accepts_a_relative_day() {
        assert_eq!(
            parse("export day"),
            Ok(Intent::ExportDay {
                day: DayRef::Selected,
            })
        );
        assert_eq!(
            parse("export"),
            Ok(Intent::ExportDay {
                day: DayRef::Selected,
            })
        );
        assert_eq!(
            parse("export tomorrow"),
            Ok(Intent::ExportDay { day: DayRef::Next })
        );
        assert_eq!(
            parse("export today"),
            Ok(Intent::ExportDay {
                day: DayRef::Selected,
            })
        );
        assert_eq!(parse("export soon"), Err(ParseError::UnexpectedToken));
        assert_eq!(
            parse("export day tomorrow"),
            Err(ParseError::UnexpectedToken)
        );
    }

    #[test]
    fn errors_are_stable_variants() {
        assert_eq!(parse(""), Err(ParseError::Empty));
        assert_eq!(parse("dance"), Err(ParseError::UnknownCommand));
        assert_eq!(parse("add review"), Err(ParseError::MissingTitle));
        assert_eq!(parse(r#"add "review"#), Err(ParseError::UnclosedQuote));
        assert_eq!(parse(r#"plan "review""#), Err(ParseError::MissingDuration));
        assert_eq!(
            parse(r#"plan "review" soon"#),
            Err(ParseError::InvalidDuration)
        );
        assert_eq!(
            parse("move block 0 to 10:00"),
            Err(ParseError::InvalidBlock)
        );
        assert_eq!(parse("move block 1 to 25:00"), Err(ParseError::InvalidTime));
        assert_eq!(
            parse(r#"plan "review" 30m at 23:45"#),
            Err(ParseError::InvalidTime)
        );
        assert_eq!(
            parse(r#"plan "review" 30m focus later"#),
            Err(ParseError::UnexpectedToken)
        );
    }

    #[test]
    fn duration_forms_share_one_parser() {
        assert_eq!(duration("45"), Some(Minutes(45)));
        assert_eq!(duration("45m"), Some(Minutes(45)));
        assert_eq!(duration("45min"), Some(Minutes(45)));
        assert_eq!(duration("1h"), Some(Minutes(60)));
        assert_eq!(duration("1h30"), Some(Minutes(90)));
        assert_eq!(duration("1h30m"), Some(Minutes(90)));
        assert_eq!(duration("0m"), None);
        assert_eq!(duration("25h"), None);
    }
}
