//! `status --follow`: redraw a day while the store changes.
//!
//! Each tick opens the database read-only and drops it again, so the command survives the
//! app creating, migrating or closing the store while it runs. On a terminal the block is
//! redrawn in place; when piped, changed blocks are appended. `--json` emits one compact
//! document per change, suitable for newline-delimited JSON.

use std::io::{self, IsTerminal, Write};
use std::path::Path;
use std::thread;
use std::time::Duration;

use verdant_app::{AppService, SystemClock, UuidIdGen};
use verdant_domain::MinuteOfDay;
use verdant_store_sqlite::SqliteStore;

use crate::copy::Text;
use crate::{json, CliError};

const CLEAR: &[u8] = b"\x1b[2J\x1b[H";

/// State that drives the optional one-line notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Observed {
    closed: bool,
    closed_at: Option<MinuteOfDay>,
    buffer_minutes: u16,
}

/// One rendered tick plus the state used to detect transitions.
struct Snapshot {
    body: String,
    observed: Option<Observed>,
}

/// Polls the store until interrupted, printing a block whenever the day changes.
pub fn execute(
    database: &Path,
    text: &Text,
    day: Option<&str>,
    json: bool,
    notice: bool,
    interval: Duration,
) -> Result<(), CliError> {
    let terminal = io::stdout().is_terminal() && !json;
    let mut previous: Option<String> = None;
    let mut observed: Option<Observed> = None;
    let mut reported: Option<String> = None;

    loop {
        match render(database, text, day, json) {
            Ok(snapshot) => {
                // A monitor started before the app may see a store that is not readable yet.
                // Once it recovers, redraw the terminal so the last error is gone.
                if reported.take().is_some() && terminal {
                    previous = None;
                }

                let line = if notice {
                    notice_line(observed, snapshot.observed, text)
                } else {
                    None
                };

                if previous.as_deref() != Some(snapshot.body.as_str()) {
                    let emitted = emit(
                        &snapshot.body,
                        line.as_deref(),
                        text,
                        interval,
                        terminal,
                        previous.is_some(),
                        json,
                    );

                    match emitted {
                        Ok(()) => previous = Some(snapshot.body),
                        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
                        Err(error) => return Err(CliError::Stdout(error)),
                    }
                }

                observed = snapshot.observed;
            }
            Err(error @ CliError::InvalidDay(_)) => return Err(error),
            Err(error) => {
                // The app may be creating or migrating the store between ticks. Report the
                // reason once and keep polling, so a monitor started first survives.
                let reason = error.to_string();

                if reported.as_deref() != Some(reason.as_str()) {
                    eprintln!("{}", text.error(&reason));
                    reported = Some(reason);
                }
            }
        }

        thread::sleep(interval);
    }
}

/// Announces only the edges the user asked to hear about: a day that closes, or a day
/// whose window becomes fully planned while the monitor is running.
fn notice_line(
    previous: Option<Observed>,
    current: Option<Observed>,
    text: &Text,
) -> Option<String> {
    let previous = previous?;
    let current = current?;

    if !previous.closed && current.closed {
        return current.closed_at.map(|at| text.notice_closed(at));
    }

    if previous.buffer_minutes > 0 && current.buffer_minutes == 0 {
        return Some(text.notice_no_buffer());
    }

    None
}

fn render(
    database: &Path,
    text: &Text,
    day: Option<&str>,
    json: bool,
) -> Result<Snapshot, CliError> {
    let store = SqliteStore::open_read_only(database).map_err(|source| CliError::Open {
        path: database.to_path_buf(),
        source,
    })?;
    let service = AppService::new(Box::new(store), Box::new(SystemClock), Box::new(UuidIdGen));
    let date = crate::resolve_day(&service, day)?;
    let model = service.load_day(date).map_err(CliError::Read)?;
    let events = service.count_events().map_err(CliError::Read)?;
    let backlog = service.load_backlog().map_err(CliError::Read)?.len();
    let body = if json {
        json::status_line(model.as_ref(), date, events, backlog)
    } else {
        text.status(model.as_ref(), date, events, backlog)
    };
    let observed = model.as_ref().map(|day| Observed {
        closed: day.shutdown.is_some(),
        closed_at: day.shutdown.as_ref().map(|shutdown| shutdown.at),
        buffer_minutes: day.buffer_minutes().0,
    });

    Ok(Snapshot { body, observed })
}

fn emit(
    body: &str,
    notice: Option<&str>,
    text: &Text,
    interval: Duration,
    terminal: bool,
    repeated: bool,
    json: bool,
) -> io::Result<()> {
    let mut stdout = io::stdout().lock();

    if terminal {
        stdout.write_all(CLEAR)?;
    } else if repeated && !json {
        // Separate appended text blocks; JSON stays one document per line.
        stdout.write_all(b"\n")?;
    }

    stdout.write_all(body.as_bytes())?;

    if let Some(notice) = notice {
        writeln!(stdout, "{notice}")?;
    }

    if terminal {
        writeln!(stdout, "{}", text.follow_hint(interval.as_secs()))?;
    }

    stdout.flush()
}
