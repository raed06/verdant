//! Verdant's headless command line.
//!
//! `verdant-cli` is a small composition root for scripts and tests. It opens the same
//! SQLite event log and the same config file as the graphical app, then renders one day
//! with the shared Markdown template or runs the same palette intents as the drawer.
//!
//! ```text
//! verdant-cli status
//! verdant-cli status --json
//! verdant-cli status --follow
//! verdant-cli status --follow --notice
//! verdant-cli export --day 2026-11-19
//! verdant-cli export --day 2026-11-19 --week
//! verdant-cli export --day 2026-11-19 --month
//! verdant-cli export --from 2026-11-16 --to 2026-11-29
//! verdant-cli export --day tomorrow --out /tmp/tomorrow.md
//! verdant-cli run 'add "review PR" 30m tomorrow'
//! verdant-cli close --unfinished keep --note "Finished the draft"
//! verdant-cli close --week --unfinished move --day-policy 2026-11-17=drop
//! verdant-cli rebuild
//! ```
//!
//! A day selector accepts `today`, `tomorrow` or an ISO date. Exports go to stdout unless
//! `--out` names a file. `run` takes the whole palette command as one shell argument.
//! `VERDANT_DB`, `VERDANT_CONFIG` and `VERDANT_EXPORT_DIR` are honored like they are in the
//! graphical app.

mod args;
mod copy;
mod follow;
mod intents;
mod json;
mod shutdown;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use thiserror::Error;

use verdant_app::{AppError, AppService, DayReadModel, ParseError, SystemClock, UuidIdGen};
use verdant_config::Config;
use verdant_domain::{DayId, IsoWeek};
use verdant_store_sqlite::SqliteStore;

use crate::args::{Args, Command};

use std::path::Path;

const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{error}");
            eprintln!("Usage: verdant-cli --help");
            return ExitCode::from(EXIT_USAGE);
        }
    };

    if args.version {
        println!("verdant-cli {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }

    let config_path = args
        .config
        .clone()
        .unwrap_or_else(verdant_config::config_path);
    let config = match Config::load(&config_path) {
        Ok(config) => config,
        Err(error) if args.config.is_some() => {
            eprintln!("could not read {}: {error}", config_path.display());
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("could not read {}: {error}", config_path.display());
            Config::default()
        }
    };
    let text = copy::Text::load(&config).expect("load the embedded translations");

    if args.help {
        println!("{}", text.help());
        return ExitCode::SUCCESS;
    }

    if args.command.is_none() {
        eprintln!("{}", text.help());
        return ExitCode::from(EXIT_USAGE);
    }

    match run(&args, &text) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let reason = match &error {
                CliError::Intent(parse) => text.intent_error(*parse),
                CliError::UiOnly => text.ui_only(),
                _ => error.to_string(),
            };

            eprintln!("{}", text.error(&reason));
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args, text: &copy::Text) -> Result<(), CliError> {
    let database = args
        .db
        .clone()
        .unwrap_or_else(|| verdant_config::database_path("verdant.db"));
    let command = args.command.expect("checked before running");

    if command == Command::Status && args.follow {
        return follow::execute(
            &database,
            text,
            args.day.as_deref(),
            args.json,
            args.notice,
            Duration::from_secs(args.interval.unwrap_or(2)),
        );
    }

    let read_only = matches!(command, Command::Status | Command::Export);
    let store = if read_only {
        // Readers coexist with the open app through SQLite's WAL; writes still need the
        // exclusive file lock.
        SqliteStore::open_read_only(&database)
    } else {
        SqliteStore::open(&database)
    }
    .map_err(|source| CliError::Open {
        path: database.clone(),
        source,
    })?;
    let mut service = AppService::new(Box::new(store), Box::new(SystemClock), Box::new(UuidIdGen));

    if command == Command::Rebuild {
        service.rebuild().map_err(CliError::Rebuild)?;
        let events = service.count_events().map_err(CliError::Read)?;

        println!("{}", text.rebuilt(events));

        return Ok(());
    }

    let day = if command == Command::Export && args.from.is_some() {
        // A custom range ignores `--day`; the parser already requires `--to` too.
        service.today()
    } else {
        resolve_day(&service, args.day.as_deref())?
    };

    match command {
        Command::Status => {
            let model = service.load_day(day).map_err(CliError::Read)?;
            let events = service.count_events().map_err(CliError::Read)?;
            let backlog = service.load_backlog().map_err(CliError::Read)?.len();

            if args.json {
                print!("{}", json::status(model.as_ref(), day, events, backlog));
            } else {
                print!("{}", text.status(model.as_ref(), day, events, backlog));
            }
        }
        Command::Export => {
            let markdown =
                if let (Some(from), Some(to)) = (args.from.as_deref(), args.to.as_deref()) {
                    let from = resolve_day(&service, Some(from))?;
                    let to = resolve_day(&service, Some(to))?;
                    let dates = range_days(from, to)?;
                    let days = days_with_events(&service, dates)?;

                    text.range_markdown(from, to, &days)
                } else if args.week {
                    let week = IsoWeek::of(day);

                    text.week_markdown(week, &days_with_events(&service, week.days())?)
                } else if args.month {
                    text.month_markdown(day, &days_with_events(&service, day.month_days())?)
                } else {
                    service.export_markdown(day, text).map_err(CliError::Read)?
                };

            emit_markdown(text, &markdown, args.out.as_deref())?;
        }
        Command::Run => {
            let payload = args.payload.as_deref().expect("parser requires a payload");

            intents::execute(&mut service, text, day, payload)?;
        }
        Command::Close => {
            let policy = args.unfinished.expect("parser requires a policy");

            if args.week {
                shutdown::execute_week(
                    &mut service,
                    text,
                    IsoWeek::of(day),
                    policy,
                    &args.day_policies,
                    args.at,
                )?;
            } else {
                shutdown::execute(&mut service, text, day, policy, args.note.clone(), args.at)?;
            }
        }
        Command::Rebuild => unreachable!("handled above"),
    }

    Ok(())
}

fn days_with_events(
    service: &AppService,
    dates: impl IntoIterator<Item = DayId>,
) -> Result<Vec<(DayId, DayReadModel)>, CliError> {
    let mut days = Vec::new();

    for date in dates {
        if let Some(model) = service.load_day(date).map_err(CliError::Read)? {
            days.push((date, model));
        }
    }

    Ok(days)
}

/// Largest custom export, kept bounded so a typo cannot scan decades of days.
const MAX_RANGE_DAYS: usize = 366;

fn range_days(from: DayId, to: DayId) -> Result<Vec<DayId>, CliError> {
    if to < from {
        return Err(CliError::ReversedRange {
            from: from.as_iso_string(),
            to: to.as_iso_string(),
        });
    }

    let mut days = Vec::new();
    let mut cursor = Some(from);

    while let Some(day) = cursor {
        days.push(day);

        if days.len() > MAX_RANGE_DAYS {
            return Err(CliError::RangeTooLong);
        }

        if day == to {
            break;
        }

        cursor = day.next();
    }

    Ok(days)
}

fn emit_markdown(text: &copy::Text, markdown: &str, out: Option<&Path>) -> Result<(), CliError> {
    match out {
        Some(path) => {
            if let Some(parent) = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
            {
                std::fs::create_dir_all(parent).map_err(|source| CliError::Write {
                    path: path.to_path_buf(),
                    source,
                })?;
            }

            std::fs::write(path, markdown).map_err(|source| CliError::Write {
                path: path.to_path_buf(),
                source,
            })?;
            println!("{}", text.saved(&path.display().to_string()));
        }
        None => print!("{markdown}"),
    }

    Ok(())
}

pub(crate) fn resolve_day(service: &AppService, spec: Option<&str>) -> Result<DayId, CliError> {
    let Some(spec) = spec else {
        return Ok(service.today());
    };

    if spec.eq_ignore_ascii_case("today") {
        return Ok(service.today());
    }

    if spec.eq_ignore_ascii_case("tomorrow") {
        return Ok(DayId::new(service.today().date() + time::Duration::days(1)));
    }

    DayId::parse_iso(spec).map_err(|_| CliError::InvalidDay(spec.to_owned()))
}

/// Failures that keep the command from completing.
#[derive(Debug, Error)]
enum CliError {
    /// The database could not be opened, migrated or read.
    #[error("could not open the database at {path}: {source}")]
    Open {
        /// Path the CLI tried.
        path: PathBuf,
        /// Store failure.
        #[source]
        source: verdant_app::StoreError,
    },
    /// A read or projection failed.
    #[error("could not read the store: {0}")]
    Read(#[source] AppError),
    /// The rebuild could not be written.
    #[error("could not rebuild the projections: {0}")]
    Rebuild(#[source] AppError),
    /// The export file could not be written.
    #[error("could not write {path}: {source}")]
    Write {
        /// Destination path.
        path: PathBuf,
        /// I/O failure.
        #[source]
        source: std::io::Error,
    },
    /// The palette intent could not be parsed.
    #[error("the command could not be parsed")]
    Intent(ParseError),
    /// A write use case rejected the command.
    #[error("could not write the change: {0}")]
    Change(#[source] AppError),
    /// The palette index does not match a planned block.
    #[error("that block is not in the plan")]
    BlockNotFound,
    /// The palette index does not match an open backlog task.
    #[error("that task is not in the backlog")]
    TaskNotFound,
    /// The new interval leaves the day.
    #[error("that interval does not fit the day")]
    InvalidInterval,
    /// The next day cannot be represented.
    #[error("that day is out of range")]
    DayOutOfRange,
    /// The intent only changes the graphical interface.
    #[error("that command only works in the app")]
    UiOnly,
    /// The shutdown batch was written but the day did not read back as closed.
    #[error("the day could not be closed")]
    NotClosed,
    /// The day selector was not a supported form.
    #[error("invalid day {0:?}; use today, tomorrow or YYYY-MM-DD")]
    InvalidDay(String),
    /// A per-day policy named a day outside the week being closed.
    #[error("day policy {0} is not in the week being closed")]
    DayPolicyOutsideWeek(String),
    /// The same date received more than one per-day policy.
    #[error("day policy {0} was given more than once")]
    DuplicateDayPolicy(String),
    /// The custom range ends before it starts.
    #[error("range ends before it starts: {from} to {to}")]
    ReversedRange {
        /// First requested day.
        from: String,
        /// Last requested day.
        to: String,
    },
    /// The custom range is wider than the safety cap.
    #[error("range is longer than {MAX_RANGE_DAYS} days")]
    RangeTooLong,
    /// Writing the follow stream to stdout failed.
    #[error("could not write to stdout: {0}")]
    Stdout(#[source] std::io::Error),
}
