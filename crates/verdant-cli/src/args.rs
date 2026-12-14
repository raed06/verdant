//! A small, deterministic argument parser.
//!
//! The grammar is intentionally tiny: one command, a handful of value options and a few
//! flags. It keeps the CLI free of a dependency while remaining easy to test.

use std::path::PathBuf;

use thiserror::Error;
use verdant_domain::MinuteOfDay;

/// Command requested on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Show one day's plan, actual time and backlog.
    Status,
    /// Replay the event log into the projection tables.
    Rebuild,
    /// Print or write one day as Markdown.
    Export,
    /// Run one command from the palette grammar.
    Run,
    /// Close one day at the current minute.
    Close,
}

impl Command {
    fn parse(name: &str) -> Result<Self, ArgError> {
        match name {
            "status" => Ok(Self::Status),
            "rebuild" => Ok(Self::Rebuild),
            "export" => Ok(Self::Export),
            "run" => Ok(Self::Run),
            "close" => Ok(Self::Close),
            other => Err(ArgError::UnknownCommand(other.to_owned())),
        }
    }
}

/// What a headless close does with blocks that were never finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfinished {
    /// Copy them to tomorrow and mark them moved.
    Move,
    /// Abandon them.
    Drop,
    /// Leave them in the closed day.
    Keep,
}

impl Unfinished {
    fn parse(value: &str) -> Result<Self, ArgError> {
        match value.to_ascii_lowercase().as_str() {
            "move" => Ok(Self::Move),
            "drop" => Ok(Self::Drop),
            "keep" => Ok(Self::Keep),
            other => Err(ArgError::UnknownUnfinished(other.to_owned())),
        }
    }
}

/// One `--day-policy DATE=POLICY` override for a week close.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DayPolicyOverride {
    /// Day selector: `today`, `tomorrow` or `YYYY-MM-DD`.
    pub day: String,
    /// Policy for that day's unfinished blocks.
    pub policy: Unfinished,
}

/// Parsed command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Args {
    /// Command to run, if one was given.
    pub command: Option<Command>,
    /// Explicit database path.
    pub db: Option<PathBuf>,
    /// Explicit config file.
    pub config: Option<PathBuf>,
    /// Day selector: `today`, `tomorrow` or `YYYY-MM-DD`.
    pub day: Option<String>,
    /// Palette command passed to `run`, kept as one shell argument.
    pub payload: Option<String>,
    /// What `close` does with blocks that never finished.
    pub unfinished: Option<Unfinished>,
    /// Per-day overrides for a week close.
    pub day_policies: Vec<DayPolicyOverride>,
    /// Optional note written into the closed day.
    pub note: Option<String>,
    /// Explicit closing minute for `close`, instead of the current time.
    pub at: Option<MinuteOfDay>,
    /// Export destination; stdout when absent.
    pub out: Option<PathBuf>,
    /// Whether `export` should print the whole ISO week.
    pub week: bool,
    /// Whether `export` should print the whole calendar month.
    pub month: bool,
    /// First date of a custom export range.
    pub from: Option<String>,
    /// Last date of a custom export range.
    pub to: Option<String>,
    /// Whether `status` should print stable JSON.
    pub json: bool,
    /// Whether `status` should keep refreshing as the store changes.
    pub follow: bool,
    /// Whether `--follow` should print a one-line notice on a day transition.
    pub notice: bool,
    /// Refresh period for `--follow`, in seconds.
    pub interval: Option<u64>,
    /// Whether `--help` was requested.
    pub help: bool,
    /// Whether `--version` was requested.
    pub version: bool,
}

impl Args {
    /// Parses arguments in order.
    ///
    /// # Errors
    ///
    /// Returns an [`ArgError`] for an unknown flag, a missing value, a repeated command or
    /// `--out` used outside `export`.
    pub fn parse<I>(arguments: I) -> Result<Self, ArgError>
    where
        I: IntoIterator<Item = String>,
    {
        let mut args = Self::default();
        let mut iter = arguments.into_iter();

        while let Some(argument) = iter.next() {
            if let Some((name, inline)) = split_option(&argument) {
                match name {
                    "-h" | "--help" => args.help = true,
                    "-V" | "--version" => args.version = true,
                    "--json" => args.json = true,
                    "--follow" => args.follow = true,
                    "--notice" => args.notice = true,
                    "--interval" => {
                        let value = take_value(name, inline, &mut iter)?;
                        let seconds = value
                            .parse::<u64>()
                            .ok()
                            .filter(|seconds| (1..=60).contains(seconds))
                            .ok_or_else(|| ArgError::InvalidInterval(value.clone()))?;

                        args.interval = Some(seconds);
                    }
                    "--week" => args.week = true,
                    "--month" => args.month = true,
                    "--from" => args.from = Some(take_value(name, inline, &mut iter)?),
                    "--to" => args.to = Some(take_value(name, inline, &mut iter)?),
                    "--db" => args.db = Some(PathBuf::from(take_value(name, inline, &mut iter)?)),
                    "--config" => {
                        args.config = Some(PathBuf::from(take_value(name, inline, &mut iter)?));
                    }
                    "--day" => args.day = Some(take_value(name, inline, &mut iter)?),
                    "--unfinished" => {
                        args.unfinished =
                            Some(Unfinished::parse(&take_value(name, inline, &mut iter)?)?);
                    }
                    "--day-policy" => {
                        let value = take_value(name, inline, &mut iter)?;
                        args.day_policies.push(parse_day_policy(&value)?);
                    }
                    "--note" => args.note = Some(take_value(name, inline, &mut iter)?),
                    "--at" => args.at = Some(parse_at(&take_value(name, inline, &mut iter)?)?),
                    "--out" => args.out = Some(PathBuf::from(take_value(name, inline, &mut iter)?)),
                    other => return Err(ArgError::UnknownOption(other.to_owned())),
                }
            } else if argument.starts_with('-') {
                return Err(ArgError::UnknownOption(argument));
            } else if let Some(command) = args.command {
                if command == Command::Run && args.payload.is_none() {
                    args.payload = Some(argument);
                } else {
                    return Err(ArgError::UnexpectedArgument(argument));
                }
            } else {
                args.command = Some(Command::parse(&argument)?);
            }
        }

        if args.out.is_some() && !matches!(args.command, None | Some(Command::Export)) {
            return Err(ArgError::OutWithoutExport);
        }

        if args.week && !matches!(args.command, Some(Command::Export) | Some(Command::Close)) {
            return Err(ArgError::WeekWithoutExportOrClose);
        }

        if args.month && args.command != Some(Command::Export) {
            return Err(ArgError::MonthWithoutExport);
        }

        if args.week && args.month {
            return Err(ArgError::WeekAndMonth);
        }

        let range = args.from.is_some() || args.to.is_some();

        if range && args.command != Some(Command::Export) {
            return Err(ArgError::RangeWithoutExport);
        }

        if range && (args.week || args.month) {
            return Err(ArgError::RangeWithWeekOrMonth);
        }

        if args.from.is_some() != args.to.is_some() {
            return Err(ArgError::IncompleteRange);
        }

        if args.json && !matches!(args.command, None | Some(Command::Status)) {
            return Err(ArgError::JsonWithoutStatus);
        }

        if args.follow && args.command != Some(Command::Status) {
            return Err(ArgError::FollowWithoutStatus);
        }

        if args.interval.is_some() && !args.follow {
            return Err(ArgError::IntervalWithoutFollow);
        }

        if args.notice && !args.follow {
            return Err(ArgError::NoticeWithoutFollow);
        }

        if args.notice && args.json {
            return Err(ArgError::NoticeWithJson);
        }

        if args.unfinished.is_some() && args.command != Some(Command::Close) {
            return Err(ArgError::UnfinishedWithoutClose);
        }

        if args.note.is_some() && args.command != Some(Command::Close) {
            return Err(ArgError::NoteWithoutClose);
        }

        if args.week && args.note.is_some() {
            return Err(ArgError::NoteWithWeek);
        }

        if !args.day_policies.is_empty() && args.command != Some(Command::Close) {
            return Err(ArgError::DayPolicyWithoutClose);
        }

        if !args.day_policies.is_empty() && !args.week {
            return Err(ArgError::DayPolicyWithoutWeek);
        }

        if args.at.is_some() && args.command != Some(Command::Close) {
            return Err(ArgError::AtWithoutClose);
        }

        if args.command == Some(Command::Close)
            && args.unfinished.is_none()
            && !args.help
            && !args.version
        {
            return Err(ArgError::MissingUnfinished);
        }

        if args.command == Some(Command::Run)
            && args.payload.is_none()
            && !args.help
            && !args.version
        {
            return Err(ArgError::MissingPayload);
        }

        Ok(args)
    }
}

fn parse_day_policy(value: &str) -> Result<DayPolicyOverride, ArgError> {
    let invalid = || ArgError::InvalidDayPolicy(value.to_owned());
    let (day, policy) = value.split_once('=').ok_or_else(invalid)?;

    if day.is_empty() || policy.is_empty() {
        return Err(invalid());
    }

    Ok(DayPolicyOverride {
        day: day.to_owned(),
        policy: Unfinished::parse(policy)?,
    })
}

fn parse_at(value: &str) -> Result<MinuteOfDay, ArgError> {
    let invalid = || ArgError::InvalidAt(value.to_owned());
    let (hour, minute) = value.split_once(':').ok_or_else(invalid)?;

    if minute.contains(':') {
        return Err(invalid());
    }

    let hour = hour.parse::<u8>().map_err(|_| invalid())?;
    let minute = minute.parse::<u8>().map_err(|_| invalid())?;

    if hour > 23 || minute > 59 {
        return Err(invalid());
    }

    MinuteOfDay::from_clock(hour, minute).ok_or_else(invalid)
}

fn split_option(argument: &str) -> Option<(&str, Option<String>)> {
    if !argument.starts_with('-') {
        return None;
    }

    match argument.split_once('=') {
        Some((name, value)) => Some((name, Some(value.to_owned()))),
        None => Some((argument, None)),
    }
}

fn take_value<I>(name: &str, inline: Option<String>, iter: &mut I) -> Result<String, ArgError>
where
    I: Iterator<Item = String>,
{
    let value = match inline {
        Some(value) => value,
        None => iter
            .next()
            .ok_or_else(|| ArgError::MissingValue(name.to_owned()))?,
    };

    if value.is_empty() {
        return Err(ArgError::MissingValue(name.to_owned()));
    }

    Ok(value)
}

/// Why a command line could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ArgError {
    /// A flag the CLI does not know.
    #[error("unknown option {0}")]
    UnknownOption(String),
    /// A command the CLI does not know.
    #[error("unknown command {0}")]
    UnknownCommand(String),
    /// A flag that needs a value did not get one.
    #[error("{0} needs a value")]
    MissingValue(String),
    /// A second command or a stray word.
    #[error("unexpected argument {0}")]
    UnexpectedArgument(String),
    /// `--out` only makes sense with `export`.
    #[error("--out only applies to export")]
    OutWithoutExport,
    /// `--json` only makes sense with `status`.
    #[error("--json only applies to status")]
    JsonWithoutStatus,
    /// `--follow` only makes sense with `status`.
    #[error("--follow only applies to status")]
    FollowWithoutStatus,
    /// `--interval` only makes sense with `--follow`.
    #[error("--interval needs --follow")]
    IntervalWithoutFollow,
    /// The refresh period is outside the supported range.
    #[error("invalid interval {0:?}; use 1-60 seconds")]
    InvalidInterval(String),
    /// `--notice` only makes sense with `--follow`.
    #[error("--notice needs --follow")]
    NoticeWithoutFollow,
    /// A notice line would break the newline-delimited JSON stream.
    #[error("--notice cannot be used with --json")]
    NoticeWithJson,
    /// `--week` only makes sense with `export` or `close`.
    #[error("--week only applies to export or close")]
    WeekWithoutExportOrClose,
    /// `--month` only makes sense with `export`.
    #[error("--month only applies to export")]
    MonthWithoutExport,
    /// Two export ranges were requested at once.
    #[error("--week and --month cannot be used together")]
    WeekAndMonth,
    /// `--from` and `--to` must be given together.
    #[error("--from and --to must be used together")]
    IncompleteRange,
    /// A custom range only makes sense with `export`.
    #[error("--from and --to only apply to export")]
    RangeWithoutExport,
    /// A custom range cannot be combined with the fixed digests.
    #[error("--from and --to cannot be combined with --week or --month")]
    RangeWithWeekOrMonth,
    /// A week close has no single day to attach a note to.
    #[error("--note cannot be combined with --week")]
    NoteWithWeek,
    /// `run` needs one palette command.
    #[error("run needs a palette command in one argument")]
    MissingPayload,
    /// An unfinished policy the CLI does not know.
    #[error("unknown unfinished policy {0:?}; use move, drop or keep")]
    UnknownUnfinished(String),
    /// A per-day override that is not `DATE=POLICY`.
    #[error("invalid day policy {0:?}; use DATE=move|drop|keep")]
    InvalidDayPolicy(String),
    /// `--day-policy` only makes sense with `close`.
    #[error("--day-policy only applies to close")]
    DayPolicyWithoutClose,
    /// Per-day policies only make sense for a week close.
    #[error("--day-policy needs --week")]
    DayPolicyWithoutWeek,
    /// `--unfinished` only makes sense with `close`.
    #[error("--unfinished only applies to close")]
    UnfinishedWithoutClose,
    /// `--note` only makes sense with `close`.
    #[error("--note only applies to close")]
    NoteWithoutClose,
    /// `--at` only makes sense with `close`.
    #[error("--at only applies to close")]
    AtWithoutClose,
    /// A closing time that is not inside the day.
    #[error("invalid close time {0:?}; use HH:MM between 00:00 and 23:59")]
    InvalidAt(String),
    /// Closing needs an explicit policy for unfinished blocks.
    #[error("close needs --unfinished move, drop or keep")]
    MissingUnfinished,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Result<Args, ArgError> {
        Args::parse(arguments.iter().map(|argument| (*argument).to_owned()))
    }

    #[test]
    fn parses_a_command_with_every_value_option() {
        let args = parse(&[
            "--db",
            "/tmp/verdant.db",
            "--config=/tmp/config.toml",
            "--day",
            "2026-11-19",
            "export",
            "--out",
            "/tmp/day.md",
        ])
        .expect("valid arguments");

        assert_eq!(args.command, Some(Command::Export));
        assert_eq!(args.db, Some(PathBuf::from("/tmp/verdant.db")));
        assert_eq!(args.config, Some(PathBuf::from("/tmp/config.toml")));
        assert_eq!(args.day.as_deref(), Some("2026-11-19"));
        assert_eq!(args.out, Some(PathBuf::from("/tmp/day.md")));
    }

    #[test]
    fn help_and_version_do_not_need_a_command() {
        assert!(parse(&["--help"]).expect("help").help);
        assert!(parse(&["-V"]).expect("version").version);
    }

    #[test]
    fn json_is_a_status_flag() {
        assert!(parse(&["status", "--json"]).expect("json").json);
        assert_eq!(
            parse(&["export", "--json"]),
            Err(ArgError::JsonWithoutStatus)
        );
    }

    #[test]
    fn week_is_an_export_or_close_flag() {
        let export = parse(&["--day", "2026-11-19", "export", "--week"]).expect("week export");
        let close = parse(&["close", "--week", "--unfinished", "keep"]).expect("week close");

        assert_eq!(export.command, Some(Command::Export));
        assert!(export.week);
        assert_eq!(close.command, Some(Command::Close));
        assert!(close.week);
        assert_eq!(
            parse(&["status", "--week"]),
            Err(ArgError::WeekWithoutExportOrClose)
        );
        assert_eq!(
            parse(&["close", "--week", "--unfinished", "keep", "--note", "hi"]),
            Err(ArgError::NoteWithWeek)
        );
        assert_eq!(
            parse(&["close", "--week"]),
            Err(ArgError::MissingUnfinished)
        );
        assert_eq!(
            parse(&["close", "--week", "--unfinished", "move", "--at", "18:00"])
                .expect("week close at")
                .at,
            MinuteOfDay::from_clock(18, 0)
        );
    }

    #[test]
    fn month_is_an_export_flag() {
        let args = parse(&["--day", "2026-11-19", "export", "--month"]).expect("month export");

        assert_eq!(args.command, Some(Command::Export));
        assert!(args.month);
        assert_eq!(
            parse(&["status", "--month"]),
            Err(ArgError::MonthWithoutExport)
        );
        assert_eq!(
            parse(&["export", "--week", "--month"]),
            Err(ArgError::WeekAndMonth)
        );
    }

    #[test]
    fn from_and_to_form_an_export_only_range() {
        let args = parse(&["export", "--from", "today", "--to", "tomorrow"]).expect("range export");

        assert_eq!(args.command, Some(Command::Export));
        assert_eq!(args.from.as_deref(), Some("today"));
        assert_eq!(args.to.as_deref(), Some("tomorrow"));
        assert_eq!(
            parse(&["export", "--from", "today"]),
            Err(ArgError::IncompleteRange)
        );
        assert_eq!(
            parse(&["export", "--to", "today"]),
            Err(ArgError::IncompleteRange)
        );
        assert_eq!(
            parse(&["status", "--from", "today", "--to", "tomorrow"]),
            Err(ArgError::RangeWithoutExport)
        );
        assert_eq!(
            parse(&["export", "--from", "today", "--to", "tomorrow", "--week"]),
            Err(ArgError::RangeWithWeekOrMonth)
        );
        assert_eq!(
            parse(&["export", "--from", "today", "--to", "tomorrow", "--month"]),
            Err(ArgError::RangeWithWeekOrMonth)
        );
    }

    #[test]
    fn follow_is_a_status_flag_with_a_bounded_interval() {
        let args = parse(&["status", "--follow", "--interval", "3"]).expect("follow");

        assert_eq!(args.command, Some(Command::Status));
        assert!(args.follow);
        assert_eq!(args.interval, Some(3));
        assert!(!args.notice);
        assert_eq!(
            parse(&["export", "--follow"]),
            Err(ArgError::FollowWithoutStatus)
        );
        assert_eq!(
            parse(&["status", "--interval", "3"]),
            Err(ArgError::IntervalWithoutFollow)
        );
        assert_eq!(
            parse(&["status", "--follow", "--interval", "0"]),
            Err(ArgError::InvalidInterval("0".to_owned()))
        );
        assert_eq!(
            parse(&["status", "--follow", "--interval", "61"]),
            Err(ArgError::InvalidInterval("61".to_owned()))
        );
        assert_eq!(
            parse(&["status", "--follow", "--interval", "soon"]),
            Err(ArgError::InvalidInterval("soon".to_owned()))
        );
    }

    #[test]
    fn notice_is_an_opt_in_follow_flag() {
        let args = parse(&["status", "--follow", "--notice"]).expect("notice");

        assert!(args.follow);
        assert!(args.notice);
        assert_eq!(
            parse(&["status", "--notice"]),
            Err(ArgError::NoticeWithoutFollow)
        );
        assert_eq!(
            parse(&["status", "--follow", "--notice", "--json"]),
            Err(ArgError::NoticeWithJson)
        );
    }

    #[test]
    fn rejects_unknown_commands_options_and_missing_values() {
        assert_eq!(
            parse(&["later"]),
            Err(ArgError::UnknownCommand("later".to_owned()))
        );
        assert_eq!(
            parse(&["--wat"]),
            Err(ArgError::UnknownOption("--wat".to_owned()))
        );
        assert_eq!(
            parse(&["--day"]),
            Err(ArgError::MissingValue("--day".to_owned()))
        );
        assert_eq!(
            parse(&["export", "status"]),
            Err(ArgError::UnexpectedArgument("status".to_owned()))
        );
    }

    #[test]
    fn out_is_export_only() {
        assert_eq!(
            parse(&["status", "--out", "day.md"]),
            Err(ArgError::OutWithoutExport)
        );
    }

    #[test]
    fn day_policies_override_a_week_close() {
        let args = parse(&[
            "close",
            "--week",
            "--unfinished",
            "keep",
            "--day-policy",
            "2026-11-16=move",
            "--day-policy=2026-11-17=drop",
        ])
        .expect("day policies");

        assert_eq!(
            args.day_policies,
            vec![
                DayPolicyOverride {
                    day: "2026-11-16".to_owned(),
                    policy: Unfinished::Move,
                },
                DayPolicyOverride {
                    day: "2026-11-17".to_owned(),
                    policy: Unfinished::Drop,
                },
            ]
        );
        assert_eq!(
            parse(&[
                "close",
                "--unfinished",
                "keep",
                "--day-policy",
                "2026-11-16=move"
            ]),
            Err(ArgError::DayPolicyWithoutWeek)
        );
        assert_eq!(
            parse(&["export", "--week", "--day-policy", "2026-11-16=move"]),
            Err(ArgError::DayPolicyWithoutClose)
        );
        assert_eq!(
            parse(&[
                "close",
                "--week",
                "--unfinished",
                "keep",
                "--day-policy",
                "2026-11-16"
            ]),
            Err(ArgError::InvalidDayPolicy("2026-11-16".to_owned()))
        );
        assert_eq!(
            parse(&[
                "close",
                "--week",
                "--unfinished",
                "keep",
                "--day-policy",
                "2026-11-16=later"
            ]),
            Err(ArgError::UnknownUnfinished("later".to_owned()))
        );
    }

    #[test]
    fn close_requires_an_explicit_policy_and_accepts_a_note() {
        let args = parse(&[
            "--day",
            "2026-11-19",
            "close",
            "--unfinished",
            "keep",
            "--note",
            "Finished the draft",
        ])
        .expect("valid close");

        assert_eq!(args.command, Some(Command::Close));
        assert_eq!(args.unfinished, Some(Unfinished::Keep));
        assert_eq!(args.note.as_deref(), Some("Finished the draft"));
        assert_eq!(parse(&["close"]), Err(ArgError::MissingUnfinished));
        assert_eq!(
            parse(&["close", "--unfinished", "later"]),
            Err(ArgError::UnknownUnfinished("later".to_owned()))
        );
    }

    #[test]
    fn close_accepts_an_explicit_time() {
        let args = parse(&["close", "--unfinished", "keep", "--at", "23:30"]).expect("valid close");

        assert_eq!(args.at, MinuteOfDay::from_clock(23, 30));
        assert_eq!(
            parse(&["close", "--unfinished", "keep", "--at=7:05"])
                .expect("short hour")
                .at,
            MinuteOfDay::from_clock(7, 5)
        );
    }

    #[test]
    fn at_is_close_only_and_must_be_a_wall_clock_minute() {
        assert_eq!(
            parse(&["status", "--at", "10:00"]),
            Err(ArgError::AtWithoutClose)
        );
        assert_eq!(
            parse(&["close", "--unfinished", "keep", "--at", "24:00"]),
            Err(ArgError::InvalidAt("24:00".to_owned()))
        );
        assert_eq!(
            parse(&["close", "--unfinished", "keep", "--at", "10:60"]),
            Err(ArgError::InvalidAt("10:60".to_owned()))
        );
        assert_eq!(
            parse(&["close", "--unfinished", "keep", "--at", "ten"]),
            Err(ArgError::InvalidAt("ten".to_owned()))
        );
    }

    #[test]
    fn close_options_reject_other_commands() {
        assert_eq!(
            parse(&["status", "--unfinished", "move"]),
            Err(ArgError::UnfinishedWithoutClose)
        );
        assert_eq!(
            parse(&["export", "--note", "hi"]),
            Err(ArgError::NoteWithoutClose)
        );
    }

    #[test]
    fn run_takes_the_whole_palette_command_as_one_argument() {
        let args = parse(&["run", r#"add "Review PR" 30m tomorrow"#]).expect("valid run");

        assert_eq!(args.command, Some(Command::Run));
        assert_eq!(
            args.payload.as_deref(),
            Some(r#"add "Review PR" 30m tomorrow"#)
        );
        assert_eq!(parse(&["run"]), Err(ArgError::MissingPayload));
    }
}
