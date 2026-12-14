//! SQLite adapter for the event log and its projections.
//!
//! The `events` table is the truth. Every commit inserts events and rewrites the projection
//! tables (`days`, `blocks`, `tasks`) in the same transaction, so a read never sees a
//! half-applied change. [`SqliteStore::rebuild`] throws the projections away and replays the
//! log, which is also how the store proves that live writes and a rebuild agree.
//!
//! # Opening
//!
//! ```no_run
//! use verdant_store_sqlite::SqliteStore;
//!
//! let store = SqliteStore::open("verdant.db")?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! The database uses WAL, foreign keys and an exclusive file lock. On Unix both the
//! database and the lock file are created with mode `0600`. Read-only consumers can
//! bypass the lock with [`SqliteStore::open_read_only`] and read committed events while a
//! writer is active.

#![deny(missing_docs)]

mod migrations;

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

use fs2::FileExt;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Params, Transaction};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;
use uuid::Uuid;

use verdant_app::{
    summarize, BlockReadModel, DayReadModel, DaySummary, EventStore, Projection, StoreError,
    TaskReadModel, WeekReadModel,
};
use verdant_domain::{
    Actor, Block, BlockId, BlockState, Day, DayId, Event, EventEnvelope, Interval, IsoWeek, Lane,
    MinuteOfDay, Minutes, Shutdown, Stage, Task, TaskId, TaskStatus,
};

/// A SQLite-backed event store.
pub struct SqliteStore {
    connection: Connection,
    _lock: Option<File>,
    path: Option<PathBuf>,
}

impl SqliteStore {
    /// Opens or creates the database at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Locked`] when another process holds the lock,
    /// [`StoreError::Io`] when the directory cannot be created, and
    /// [`StoreError::Migration`] when the schema cannot be applied.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref().to_path_buf();

        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(io)?;
            }
        }

        let lock_path = lock_path(&path);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(io)?;

        private_file(&lock_path)?;

        match lock.try_lock_exclusive() {
            Ok(()) => {}
            Err(_) => return Err(StoreError::Locked),
        }

        let mut connection = Connection::open(&path).map_err(sql_error)?;
        private_file(&path)?;
        configure(&connection)?;
        migrations::migrations()
            .to_latest(&mut connection)
            .map_err(|error| StoreError::Migration(error.to_string()))?;

        Ok(Self {
            connection,
            _lock: Some(lock),
            path: Some(path),
        })
    }

    /// Opens an existing database for reading next to another process.
    ///
    /// This path takes no file lock. SQLite's WAL mode lets a reader coexist with the
    /// writer, so `verdant-cli status` and `verdant-cli export` keep working while the
    /// graphical app holds the exclusive lock. The connection is opened read-only and
    /// `query_only`, so no migration or write can slip through.
    ///
    /// A missing database yields an empty in-memory store instead of an error, matching
    /// the way `status` treats a date without events. A database behind the current schema
    /// must be opened once by the app (or `verdant-cli rebuild`) before it can be read.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Io`] when the file cannot be inspected, and
    /// [`StoreError::Sql`] when the connection cannot be opened or configured.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let path = path.as_ref();

        if !path.exists() {
            return Self::open_in_memory();
        }

        if !path.is_file() {
            return Err(StoreError::Io(format!(
                "{} is not a database file",
                path.display()
            )));
        }

        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(sql_error)?;
        configure_reader(&connection)?;

        Ok(Self {
            connection,
            _lock: None,
            path: Some(path.to_path_buf()),
        })
    }

    /// Opens a private in-memory database. Used by tests and previews.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::Migration`] when the schema cannot be applied.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let mut connection = Connection::open_in_memory().map_err(sql_error)?;
        configure(&connection)?;
        migrations::migrations()
            .to_latest(&mut connection)
            .map_err(|error| StoreError::Migration(error.to_string()))?;

        Ok(Self {
            connection,
            _lock: None,
            path: None,
        })
    }

    /// Returns the database path, or `None` for an in-memory store.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

impl EventStore for SqliteStore {
    fn append(&mut self, events: &[EventEnvelope]) -> Result<(), StoreError> {
        let transaction = self.connection.transaction().map_err(sql_error)?;

        for event in events {
            insert_event(&transaction, event)?;
        }

        // Replaying the whole log keeps live writes indistinguishable from a rebuild. The
        // log is tiny in v0.1; incremental folds can arrive with a profiling need.
        let all = query_events(&transaction, ALL_EVENTS, params![])?;
        let projection = Projection::replay(&all);
        write_projection(&transaction, &projection)?;

        transaction.commit().map_err(sql_error)
    }

    fn load_day(&self, day: DayId) -> Result<Vec<EventEnvelope>, StoreError> {
        query_events(&self.connection, DAY_EVENTS, params![day.as_iso_string()])
    }

    fn load_range(&self, from: DayId, to: DayId) -> Result<Vec<EventEnvelope>, StoreError> {
        query_events(
            &self.connection,
            RANGE_EVENTS,
            params![from.as_iso_string(), to.as_iso_string()],
        )
    }

    fn read_day(&self, day: DayId) -> Result<Option<DayReadModel>, StoreError> {
        read_day(&self.connection, day)
    }

    fn read_week(&self, week: IsoWeek) -> Result<WeekReadModel, StoreError> {
        let mut days = Vec::with_capacity(7);

        for date in week.days() {
            let summary = match read_day(&self.connection, date)? {
                Some(day) => summarize(&day),
                None => empty_summary(date),
            };

            days.push(summary);
        }

        Ok(WeekReadModel { week, days })
    }

    fn read_backlog(&self) -> Result<Vec<TaskReadModel>, StoreError> {
        read_tasks(&self.connection, OPEN_TASKS)
    }

    fn count_events(&self) -> Result<u64, StoreError> {
        let count: i64 = self
            .connection
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .map_err(sql_error)?;

        Ok(u64::try_from(count).unwrap_or(0))
    }

    fn read_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        self.connection
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![format!("setting:{key}")],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_error)
    }

    fn rebuild(&mut self) -> Result<(), StoreError> {
        let transaction = self.connection.transaction().map_err(sql_error)?;
        let all = query_events(&transaction, ALL_EVENTS, params![])?;
        let projection = Projection::replay(&all);
        write_projection(&transaction, &projection)?;
        transaction.commit().map_err(sql_error)
    }
}

const ALL_EVENTS: &str = "
SELECT id, at, day, actor, kind, version, payload
FROM events
ORDER BY seq";

const DAY_EVENTS: &str = "
SELECT id, at, day, actor, kind, version, payload
FROM events
WHERE day = ?1
ORDER BY seq";

const RANGE_EVENTS: &str = "
SELECT id, at, day, actor, kind, version, payload
FROM events
WHERE day >= ?1 AND day <= ?2
ORDER BY seq";

const OPEN_TASKS: &str = "
SELECT id, title, stage, estimate_min, lane_hint, keystone_day, status
FROM tasks
WHERE status = 'open'
ORDER BY stage, title";

const ALL_TASKS: &str = "
SELECT id, title, stage, estimate_min, lane_hint, keystone_day, status
FROM tasks
ORDER BY stage, title";

fn configure(connection: &Connection) -> Result<(), StoreError> {
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(sql_error)?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;
             PRAGMA journal_mode = WAL;",
        )
        .map_err(sql_error)?;

    Ok(())
}

fn configure_reader(connection: &Connection) -> Result<(), StoreError> {
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(sql_error)?;
    connection
        .execute_batch(
            "PRAGMA foreign_keys = ON;
             PRAGMA query_only = ON;",
        )
        .map_err(sql_error)?;

    Ok(())
}

fn lock_path(path: &Path) -> PathBuf {
    let mut lock = path.to_path_buf();
    lock.set_extension("lock");
    lock
}

fn private_file(path: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).map_err(io)?;
    }

    Ok(())
}

fn insert_event(transaction: &Transaction<'_>, event: &EventEnvelope) -> Result<(), StoreError> {
    let at = event
        .at
        .format(&Rfc3339)
        .map_err(|error| StoreError::Sql(error.to_string()))?;
    let payload = serde_json::to_string(&event.payload)
        .map_err(|error| StoreError::Sql(format!("serialize event: {error}")))?;

    transaction
        .execute(
            "INSERT INTO events (id, at, day, actor, kind, version, payload)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                event.id.to_string(),
                at,
                event.day.as_iso_string(),
                event.actor.as_str(),
                event.payload.kind(),
                event.payload.version(),
                payload,
            ],
        )
        .map_err(sql_error)?;

    Ok(())
}

struct RawEvent {
    id: String,
    at: String,
    day: String,
    actor: String,
    kind: String,
    payload: String,
}

fn query_events(
    connection: &Connection,
    sql: &str,
    parameters: impl Params,
) -> Result<Vec<EventEnvelope>, StoreError> {
    let mut statement = connection.prepare(sql).map_err(sql_error)?;
    let rows = statement
        .query_map(parameters, |row| {
            Ok(RawEvent {
                id: row.get(0)?,
                at: row.get(1)?,
                day: row.get(2)?,
                actor: row.get(3)?,
                kind: row.get(4)?,
                payload: row.get(6)?,
            })
        })
        .map_err(sql_error)?;

    let mut events = Vec::new();

    for row in rows {
        let raw = row.map_err(sql_error)?;

        if let Some(event) = decode_event(raw)? {
            events.push(event);
        }
    }

    Ok(events)
}

fn decode_event(raw: RawEvent) -> Result<Option<EventEnvelope>, StoreError> {
    let id = Uuid::parse_str(&raw.id).map_err(|error| corrupt("events.id", error))?;
    let at =
        OffsetDateTime::parse(&raw.at, &Rfc3339).map_err(|error| corrupt("events.at", error))?;
    let day = DayId::parse_iso(&raw.day).map_err(|error| corrupt("events.day", error))?;
    let actor = Actor::from_str(&raw.actor).map_err(|error| corrupt("events.actor", error))?;

    if !Event::is_known_kind(&raw.kind) {
        return Ok(None);
    }

    let payload: Event =
        serde_json::from_str(&raw.payload).map_err(|error| StoreError::Corrupt {
            kind: raw.kind,
            message: error.to_string(),
        })?;

    Ok(Some(EventEnvelope::new(id, at, day, actor, payload)))
}

fn write_projection(
    transaction: &Transaction<'_>,
    projection: &Projection,
) -> Result<(), StoreError> {
    transaction
        .execute_batch(
            "DELETE FROM blocks; DELETE FROM days; DELETE FROM tasks;
             DELETE FROM meta WHERE key LIKE 'setting:%';",
        )
        .map_err(sql_error)?;

    for (key, value) in projection.setting_entries() {
        transaction
            .execute(
                "INSERT INTO meta (key, value) VALUES (?1, ?2)",
                params![format!("setting:{key}"), value],
            )
            .map_err(sql_error)?;
    }

    for day in projection.day_entries() {
        write_day(transaction, day)?;

        for block in day.blocks.values() {
            write_block(transaction, block)?;
        }
    }

    for task in projection.task_entries() {
        write_task(transaction, task)?;
    }

    Ok(())
}

fn write_day(transaction: &Transaction<'_>, day: &Day) -> Result<(), StoreError> {
    let (shutdown_at, shutdown_note) = match &day.shutdown {
        Some(shutdown) => (
            Some(i64::from(shutdown.at.minutes())),
            shutdown.note.clone(),
        ),
        None => (None, None),
    };

    transaction
        .execute(
            "INSERT INTO days (date, window_start, window_end, garden_seed, shutdown_at,
                               shutdown_note, seeded_from, break_minutes, unplanned_minutes,
                               confirmed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                day.id.as_iso_string(),
                i64::from(day.window.start().minutes()),
                i64::from(day.window.end().minutes()),
                seed_to_i64(day.garden_seed),
                shutdown_at,
                shutdown_note,
                day.seeded_from.map(DayId::as_iso_string),
                i64::from(day.break_minutes),
                i64::from(day.unplanned_minutes),
                i64::from(day.confirmed),
            ],
        )
        .map_err(sql_error)?;

    Ok(())
}

fn write_block(transaction: &Transaction<'_>, block: &Block) -> Result<(), StoreError> {
    let (planned_start, planned_end) = columns(block.planned);
    let (actual_start, actual_end) = columns(block.actual);

    transaction
        .execute(
            "INSERT INTO blocks (id, day, planned_start, planned_end, actual_start, actual_end,
                                 started_at, lane, task, state, note, unplanned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                block.id.to_string(),
                block.day.as_iso_string(),
                planned_start,
                planned_end,
                actual_start,
                actual_end,
                block.started_at.map(|at| i64::from(at.minutes())),
                lane_str(block.lane),
                block.task.map(|task| task.to_string()),
                state_str(block.state),
                block.note,
                i64::from(block.is_unplanned()),
            ],
        )
        .map_err(sql_error)?;

    Ok(())
}

fn write_task(transaction: &Transaction<'_>, task: &Task) -> Result<(), StoreError> {
    let created_at = format_time(task.created_at)?;
    let done_at = task.done_at.map(format_time).transpose()?;

    transaction
        .execute(
            "INSERT INTO tasks (id, title, stage, estimate_min, lane_hint, keystone_day, status,
                                created_at, done_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                task.id.to_string(),
                task.title,
                stage_str(task.stage),
                task.estimate.map(|estimate| i64::from(estimate.0)),
                task.lane_hint.map(lane_str),
                task.keystone_day.map(DayId::as_iso_string),
                status_str(task.status),
                created_at,
                done_at,
            ],
        )
        .map_err(sql_error)?;

    Ok(())
}

struct DayRow {
    window_start: i64,
    window_end: i64,
    garden_seed: i64,
    shutdown_at: Option<i64>,
    shutdown_note: Option<String>,
    seeded_from: Option<String>,
    break_minutes: i64,
    unplanned_minutes: i64,
    confirmed: i64,
}

fn read_day(connection: &Connection, date: DayId) -> Result<Option<DayReadModel>, StoreError> {
    let row = connection
        .query_row(
            "SELECT window_start, window_end, garden_seed, shutdown_at, shutdown_note, seeded_from,
                    break_minutes, unplanned_minutes, confirmed
             FROM days WHERE date = ?1",
            params![date.as_iso_string()],
            |row| {
                Ok(DayRow {
                    window_start: row.get(0)?,
                    window_end: row.get(1)?,
                    garden_seed: row.get(2)?,
                    shutdown_at: row.get(3)?,
                    shutdown_note: row.get(4)?,
                    seeded_from: row.get(5)?,
                    break_minutes: row.get(6)?,
                    unplanned_minutes: row.get(7)?,
                    confirmed: row.get(8)?,
                })
            },
        )
        .optional()
        .map_err(sql_error)?;

    let Some(row) = row else {
        return Ok(None);
    };

    let tasks = read_task_map(connection)?;
    let keystone_task = tasks.values().find(|task| task.keystone_day == Some(date));
    let keystone = keystone_task.map(|task| task.id);
    let keystone_title = keystone_task.map(|task| task.title.clone());
    let keystone_done = keystone_task
        .map(|task| task.status == TaskStatus::Done)
        .unwrap_or(false);

    let window = Interval::from_minutes(
        minute_u16(row.window_start, "days.window_start")?,
        minute_u16(row.window_end, "days.window_end")?,
    )
    .map_err(|error| corrupt("days.window", error))?;

    let shutdown = row
        .shutdown_at
        .map(|at| {
            Ok::<_, StoreError>(Shutdown {
                at: MinuteOfDay::new(minute_u16(at, "days.shutdown_at")?)
                    .ok_or_else(|| corrupt("days.shutdown_at", "outside the day"))?,
                note: row.shutdown_note.clone(),
            })
        })
        .transpose()?;

    let seeded_from = row
        .seeded_from
        .as_deref()
        .map(DayId::parse_iso)
        .transpose()
        .map_err(|error| corrupt("days.seeded_from", error))?;

    let mut blocks = read_blocks(connection, date, &tasks, keystone)?;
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

    Ok(Some(DayReadModel {
        date,
        window,
        seed: i64_to_seed(row.garden_seed),
        seeded_from,
        confirmed: row.confirmed != 0,
        blocks,
        keystone,
        keystone_title,
        keystone_done,
        shutdown,
        break_minutes: minute_u16(row.break_minutes, "days.break_minutes")?,
        unplanned_minutes: minute_u16(row.unplanned_minutes, "days.unplanned_minutes")?,
    }))
}

fn read_blocks(
    connection: &Connection,
    date: DayId,
    tasks: &BTreeMap<TaskId, TaskReadModel>,
    keystone: Option<TaskId>,
) -> Result<Vec<BlockReadModel>, StoreError> {
    let mut statement = connection
        .prepare(
            "SELECT id, planned_start, planned_end, actual_start, actual_end, started_at, lane,
                    task, state, note, unplanned
             FROM blocks WHERE day = ?1",
        )
        .map_err(sql_error)?;

    let rows = statement
        .query_map(params![date.as_iso_string()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<i64>>(4)?,
                row.get::<_, Option<i64>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, String>(8)?,
                row.get::<_, Option<String>>(9)?,
                row.get::<_, i64>(10)?,
            ))
        })
        .map_err(sql_error)?;

    let mut blocks = Vec::new();

    for row in rows {
        let (
            id,
            planned_start,
            planned_end,
            actual_start,
            actual_end,
            started_at,
            lane,
            task,
            state,
            note,
            unplanned,
        ) = row.map_err(sql_error)?;

        let id = Uuid::parse_str(&id)
            .map(BlockId)
            .map_err(|error| corrupt("blocks.id", error))?;
        let task = task
            .as_deref()
            .map(Uuid::parse_str)
            .transpose()
            .map_err(|error| corrupt("blocks.task", error))?
            .map(TaskId);
        let title = task
            .and_then(|id| tasks.get(&id))
            .map(|task| task.title.clone())
            .or_else(|| note.clone());

        blocks.push(BlockReadModel {
            id,
            title,
            note,
            planned: interval(planned_start, planned_end, "blocks.planned")?,
            actual: interval(actual_start, actual_end, "blocks.actual")?,
            started_at: started_at
                .map(|at| {
                    MinuteOfDay::new(minute_u16(at, "blocks.started_at")?)
                        .ok_or_else(|| corrupt("blocks.started_at", "outside the day"))
                })
                .transpose()?,
            lane: parse_lane(&lane)?,
            task,
            state: parse_state(&state)?,
            keystone: task.is_some() && task == keystone,
            unplanned: unplanned != 0,
        });
    }

    Ok(blocks)
}

fn read_task_map(connection: &Connection) -> Result<BTreeMap<TaskId, TaskReadModel>, StoreError> {
    Ok(read_tasks(connection, ALL_TASKS)?
        .into_iter()
        .map(|task| (task.id, task))
        .collect())
}

fn read_tasks(connection: &Connection, sql: &str) -> Result<Vec<TaskReadModel>, StoreError> {
    let mut statement = connection.prepare(sql).map_err(sql_error)?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<i64>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
            ))
        })
        .map_err(sql_error)?;

    let mut tasks = Vec::new();

    for row in rows {
        let (id, title, stage, estimate, lane_hint, keystone_day, status) =
            row.map_err(sql_error)?;
        let id = Uuid::parse_str(&id)
            .map(TaskId)
            .map_err(|error| corrupt("tasks.id", error))?;
        let keystone_day = keystone_day
            .as_deref()
            .map(DayId::parse_iso)
            .transpose()
            .map_err(|error| corrupt("tasks.keystone_day", error))?;
        let estimate = estimate
            .map(|minutes| minute_u16(minutes, "tasks.estimate_min"))
            .transpose()?
            .map(Minutes);

        tasks.push(TaskReadModel {
            id,
            title,
            stage: parse_stage(&stage)?,
            estimate,
            lane_hint: lane_hint.as_deref().map(parse_lane).transpose()?,
            keystone_day,
            status: parse_status(&status)?,
        });
    }

    Ok(tasks)
}

fn interval(
    start: Option<i64>,
    end: Option<i64>,
    field: &str,
) -> Result<Option<Interval>, StoreError> {
    match (start, end) {
        (Some(start), Some(end)) => {
            let interval =
                Interval::from_minutes(minute_u16(start, field)?, minute_u16(end, field)?)
                    .map_err(|error| corrupt(field, error))?;

            Ok(Some(interval))
        }
        _ => Ok(None),
    }
}

fn minute_u16(value: i64, field: &str) -> Result<u16, StoreError> {
    u16::try_from(value).map_err(|error| corrupt(field, error))
}

fn columns(interval: Option<Interval>) -> (Option<i64>, Option<i64>) {
    match interval {
        Some(interval) => (
            Some(i64::from(interval.start().minutes())),
            Some(i64::from(interval.end().minutes())),
        ),
        None => (None, None),
    }
}

fn seed_to_i64(seed: u64) -> i64 {
    i64::from_ne_bytes(seed.to_ne_bytes())
}

fn i64_to_seed(seed: i64) -> u64 {
    u64::from_ne_bytes(seed.to_ne_bytes())
}

fn format_time(at: OffsetDateTime) -> Result<String, StoreError> {
    at.format(&Rfc3339)
        .map_err(|error| StoreError::Sql(error.to_string()))
}

fn lane_str(lane: Lane) -> &'static str {
    match lane {
        Lane::Focus => "focus",
        Lane::Shallow => "shallow",
        Lane::Rest => "rest",
    }
}

fn parse_lane(text: &str) -> Result<Lane, StoreError> {
    match text {
        "focus" => Ok(Lane::Focus),
        "shallow" => Ok(Lane::Shallow),
        "rest" => Ok(Lane::Rest),
        _ => Err(corrupt("blocks.lane", text)),
    }
}

fn state_str(state: BlockState) -> &'static str {
    match state {
        BlockState::Planned => "planned",
        BlockState::Active => "active",
        BlockState::Done => "done",
        BlockState::Dropped => "dropped",
        BlockState::Moved => "moved",
    }
}

fn parse_state(text: &str) -> Result<BlockState, StoreError> {
    match text {
        "planned" => Ok(BlockState::Planned),
        "active" => Ok(BlockState::Active),
        "done" => Ok(BlockState::Done),
        "dropped" => Ok(BlockState::Dropped),
        "moved" => Ok(BlockState::Moved),
        _ => Err(corrupt("blocks.state", text)),
    }
}

fn stage_str(stage: Stage) -> &'static str {
    match stage {
        Stage::Idea => "idea",
        Stage::Mission => "mission",
    }
}

fn parse_stage(text: &str) -> Result<Stage, StoreError> {
    match text {
        "idea" => Ok(Stage::Idea),
        "mission" => Ok(Stage::Mission),
        _ => Err(corrupt("tasks.stage", text)),
    }
}

fn status_str(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Open => "open",
        TaskStatus::Done => "done",
        TaskStatus::Dropped => "dropped",
    }
}

fn parse_status(text: &str) -> Result<TaskStatus, StoreError> {
    match text {
        "open" => Ok(TaskStatus::Open),
        "done" => Ok(TaskStatus::Done),
        "dropped" => Ok(TaskStatus::Dropped),
        _ => Err(corrupt("tasks.status", text)),
    }
}

fn empty_summary(date: DayId) -> DaySummary {
    DaySummary {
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
    }
}

fn sql_error(error: rusqlite::Error) -> StoreError {
    StoreError::Sql(error.to_string())
}

fn io(error: std::io::Error) -> StoreError {
    StoreError::Io(error.to_string())
}

fn corrupt(field: &str, detail: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt {
        kind: field.to_owned(),
        message: detail.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;
    use verdant_domain::{GuardianCommand, Outcome, RuleId, SuggestionAnswer, SuggestionId};

    fn day(text: &str) -> DayId {
        DayId::parse_iso(text).expect("valid date")
    }

    fn interval(start: u16, end: u16) -> Interval {
        Interval::from_minutes(start, end).expect("valid interval")
    }

    fn envelope(date: DayId, payload: Event) -> EventEnvelope {
        EventEnvelope::new(
            Uuid::now_v7(),
            datetime!(2026-11-19 09:15 UTC),
            date,
            Actor::User,
            payload,
        )
    }

    fn store_with_events() -> SqliteStore {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-19");
        let block = BlockId::now();

        store
            .append(&[
                envelope(
                    date,
                    Event::DayOpened {
                        window: interval(420, 1380),
                    },
                ),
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
                    Event::BlockStarted {
                        block,
                        at: MinuteOfDay::from_clock(9, 5).expect("valid"),
                    },
                ),
                envelope(
                    date,
                    Event::BlockStopped {
                        block,
                        at: MinuteOfDay::from_clock(10, 20).expect("valid"),
                    },
                ),
            ])
            .expect("append");

        store
    }

    #[test]
    fn append_reload_and_read_a_day() {
        let store = store_with_events();
        let date = day("2026-11-19");

        assert_eq!(store.count_events().expect("count"), 4);
        assert_eq!(store.load_day(date).expect("events").len(), 4);

        let model = store.read_day(date).expect("read").expect("day");

        assert_eq!(model.blocks.len(), 1);
        assert_eq!(model.blocks[0].actual, Some(interval(545, 620)));
        assert_eq!(model.buffer_minutes(), Minutes(870));
    }

    #[test]
    fn logged_work_round_trips_with_its_note() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-19");
        let block = BlockId::now();

        store
            .append(&[
                envelope(
                    date,
                    Event::DayOpened {
                        window: interval(420, 1380),
                    },
                ),
                envelope(
                    date,
                    Event::BlockLogged {
                        block,
                        interval: interval(1020, 1045),
                        lane: Lane::Shallow,
                        task: None,
                        note: Some("Fix Ana's import bug".to_owned()),
                    },
                ),
            ])
            .expect("append");

        let model = store.read_day(date).expect("read").expect("day");
        let entry = &model.blocks[0];

        assert_eq!(entry.title.as_deref(), Some("Fix Ana's import bug"));
        assert!(entry.unplanned);
        assert_eq!(entry.state, BlockState::Done);
        assert_eq!(entry.actual, Some(interval(1020, 1045)));
    }

    #[test]
    fn a_moved_block_round_trips_its_state() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-19");
        let block = BlockId::now();

        store
            .append(&[
                envelope(
                    date,
                    Event::DayOpened {
                        window: interval(420, 1380),
                    },
                ),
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
                        outcome: Outcome::Moved,
                    },
                ),
            ])
            .expect("append");

        let model = store.read_day(date).expect("read").expect("day");

        assert_eq!(model.blocks[0].state, BlockState::Moved);
    }

    #[test]
    fn a_seeded_plan_round_trips_its_confirmation_state() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-20");
        let from = day("2026-11-19");

        store
            .append(&[
                envelope(
                    date,
                    Event::DayOpened {
                        window: interval(420, 1380),
                    },
                ),
                envelope(date, Event::DaySeeded { from }),
            ])
            .expect("append");

        let draft = store.read_day(date).expect("read").expect("day");

        assert!(draft.is_draft());
        assert_eq!(draft.seeded_from, Some(from));

        store
            .append(&[envelope(date, Event::DayConfirmed)])
            .expect("confirm");

        let confirmed = store.read_day(date).expect("read").expect("day");

        assert!(!confirmed.is_draft());
        assert!(confirmed.confirmed);
    }

    #[test]
    fn live_projection_matches_rebuild() {
        let mut store = store_with_events();
        let date = day("2026-11-19");
        let before = store.read_day(date).expect("read");

        store.rebuild().expect("rebuild");
        let after = store.read_day(date).expect("read");

        assert_eq!(before, after);
    }

    #[test]
    fn settings_round_trip_and_survive_a_rebuild() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-19");

        store
            .append(&[
                envelope(
                    date,
                    Event::DayOpened {
                        window: interval(420, 1380),
                    },
                ),
                envelope(
                    date,
                    Event::SettingsChanged {
                        key: "onboarding.completed".to_owned(),
                        value: "true".to_owned(),
                    },
                ),
            ])
            .expect("append");

        assert_eq!(
            store
                .read_setting("onboarding.completed")
                .expect("read setting")
                .as_deref(),
            Some("true")
        );
        assert_eq!(store.read_setting("missing").expect("read missing"), None);

        store.rebuild().expect("rebuild");

        assert_eq!(
            store
                .read_setting("onboarding.completed")
                .expect("read setting")
                .as_deref(),
            Some("true")
        );
    }

    #[test]
    fn unknown_events_are_preserved_and_ignored() {
        let mut store = store_with_events();
        let date = day("2026-11-19");

        store
            .connection
            .execute(
                "INSERT INTO events (id, at, day, actor, kind, version, payload)
                 VALUES (?1, ?2, ?3, 'guardian', 'legacy_note', 1, '{}')",
                params![
                    Uuid::now_v7().to_string(),
                    "2026-11-19T10:00:00Z",
                    date.as_iso_string()
                ],
            )
            .expect("unknown event");

        assert_eq!(store.count_events().expect("count"), 5);
        assert_eq!(store.load_day(date).expect("events").len(), 4);

        store.rebuild().expect("rebuild");

        assert_eq!(store.count_events().expect("count"), 5);
    }

    #[test]
    fn guardian_events_round_trip_with_the_guardian_actor() {
        let mut store = SqliteStore::open_in_memory().expect("in-memory store");
        let date = day("2026-11-19");
        let suggestion = SuggestionId::now();
        let suggested = Event::GuardianSuggested {
            suggestion,
            rule: RuleId::Break,
            command: GuardianCommand::TakeBreak {
                minutes: Minutes(10),
            },
            rationale_key: "guardian-rule-break".to_owned(),
        };
        let answered = Event::GuardianAnswered {
            suggestion,
            rule: RuleId::Break,
            answer: SuggestionAnswer::Dismissed,
        };

        store
            .append(&[
                EventEnvelope::new(
                    Uuid::now_v7(),
                    datetime!(2026-11-19 14:32 UTC),
                    date,
                    Actor::Guardian,
                    suggested.clone(),
                ),
                EventEnvelope::new(
                    Uuid::now_v7(),
                    datetime!(2026-11-19 14:33 UTC),
                    date,
                    Actor::Guardian,
                    answered.clone(),
                ),
            ])
            .expect("append");

        let events = store.load_day(date).expect("events");

        assert_eq!(events.len(), 2);
        assert_eq!(events[0].actor, Actor::Guardian);
        assert_eq!(events[0].payload, suggested);
        assert_eq!(events[1].payload, answered);
    }

    #[test]
    fn backlog_reads_open_tasks() {
        let mut store = store_with_events();
        let date = day("2026-11-19");
        let task = TaskId::now();

        store
            .append(&[
                envelope(
                    date,
                    Event::TaskCaptured {
                        task,
                        title: "Sketch".to_owned(),
                    },
                ),
                envelope(
                    date,
                    Event::TaskPromoted {
                        task,
                        estimate: Minutes(25),
                        lane: Lane::Shallow,
                    },
                ),
            ])
            .expect("append");

        let backlog = store.read_backlog().expect("backlog");

        assert_eq!(backlog.len(), 1);
        assert_eq!(backlog[0].title, "Sketch");
        assert_eq!(backlog[0].stage, Stage::Mission);
    }

    #[test]
    fn read_only_sees_live_commits_next_to_the_writer() {
        let path = std::env::temp_dir().join(format!("verdant-read-{}.db", Uuid::now_v7()));
        let mut writer = SqliteStore::open(&path).expect("writer");
        let date = day("2026-11-19");

        writer
            .append(&[envelope(
                date,
                Event::DayOpened {
                    window: interval(420, 1380),
                },
            )])
            .expect("first append");

        let reader = SqliteStore::open_read_only(&path).expect("reader");

        assert_eq!(reader.count_events().expect("count"), 1);

        writer
            .append(&[envelope(
                date,
                Event::BreakTaken {
                    minutes: Minutes(5),
                },
            )])
            .expect("second append");

        assert_eq!(reader.count_events().expect("fresh count"), 2);
        assert!(matches!(SqliteStore::open(&path), Err(StoreError::Locked)));

        drop(reader);
        drop(writer);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(lock_path(&path));
    }

    #[test]
    fn read_only_rejects_a_path_that_is_not_a_file() {
        let directory = std::env::temp_dir().join(format!("verdant-read-dir-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&directory).expect("directory");

        assert!(matches!(
            SqliteStore::open_read_only(&directory),
            Err(StoreError::Io(_))
        ));

        let _ = std::fs::remove_dir_all(&directory);
    }

    #[test]
    fn read_only_refuses_writes() {
        let path = std::env::temp_dir().join(format!("verdant-read-write-{}.db", Uuid::now_v7()));
        let writer = SqliteStore::open(&path).expect("writer");
        let date = day("2026-11-19");
        let mut reader = SqliteStore::open_read_only(&path).expect("reader");

        assert!(reader
            .append(&[envelope(
                date,
                Event::DayOpened {
                    window: interval(420, 1380),
                },
            )])
            .is_err());

        drop(reader);
        drop(writer);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(lock_path(&path));
    }

    #[test]
    fn read_only_on_a_missing_database_stays_empty() {
        let path = std::env::temp_dir().join(format!("verdant-read-empty-{}.db", Uuid::now_v7()));
        let store = SqliteStore::open_read_only(&path).expect("empty reader");

        assert_eq!(store.count_events().expect("count"), 0);
        assert!(store.path().is_none());
        assert!(!path.exists());
        assert!(!lock_path(&path).exists());
    }

    #[test]
    fn second_process_is_locked_out() {
        let path = std::env::temp_dir().join(format!("verdant-lock-{}.db", Uuid::now_v7()));
        let first = SqliteStore::open(&path).expect("first open");

        assert!(matches!(SqliteStore::open(&path), Err(StoreError::Locked)));

        drop(first);

        let second = SqliteStore::open(&path).expect("reopen after drop");
        drop(second);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(lock_path(&path));
    }

    #[cfg(unix)]
    #[test]
    fn database_file_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let path = std::env::temp_dir().join(format!("verdant-perm-{}.db", Uuid::now_v7()));
        let store = SqliteStore::open(&path).expect("open");
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;

        assert_eq!(mode, 0o600);

        drop(store);

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(lock_path(&path));
    }
}
