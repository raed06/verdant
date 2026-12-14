//! Typed errors for the application and the store ports.

use thiserror::Error;

/// Failure of a use case.
#[derive(Debug, Error)]
pub enum AppError {
    /// The store could not be reached.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The interval intersects another block in the same column.
    #[error("the interval overlaps another block")]
    Overlap,
    /// The interval is empty or outside the day.
    #[error("the interval is invalid")]
    InvalidInterval,
    /// The day has already been closed at shutdown.
    #[error("the day is closed")]
    DayClosed,
    /// A referenced task does not exist or is no longer open.
    #[error("task not found")]
    TaskNotFound,
    /// A block referenced a task that is still an idea.
    #[error("task is not a mission")]
    TaskNotMission,
    /// The day has no events and could not be opened.
    #[error("day not found")]
    DayNotFound,
    /// Promotion was attempted on a mission.
    #[error("task is not an idea")]
    TaskNotIdea,
    /// A referenced block does not exist.
    #[error("block not found")]
    BlockNotFound,
    /// The guardian suggestion is no longer waiting for an answer.
    #[error("suggestion not found")]
    SuggestionNotFound,
    /// Recording stopped before it started.
    #[error("block recording has not started")]
    BlockNotStarted,
    /// The block is already done or dropped.
    #[error("block is already finished")]
    BlockFinished,
    /// A task title was empty after trimming.
    #[error("title cannot be empty")]
    EmptyTitle,
    /// An estimate was zero.
    #[error("estimate must be greater than zero")]
    InvalidEstimate,
    /// The reference window crosses midnight or is shorter than four hours.
    #[error("the day window is invalid")]
    InvalidWindow,
}

/// Failure inside an [`EventStore`](crate::ports::EventStore) implementation.
#[derive(Debug, Error)]
pub enum StoreError {
    /// Opening the database or its lock failed.
    #[error("could not open the store: {0}")]
    Open(String),
    /// A filesystem operation failed.
    #[error("store I/O failed: {0}")]
    Io(String),
    /// A SQL statement failed.
    #[error("store query failed: {0}")]
    Sql(String),
    /// A known event kind carried a payload that could not be parsed.
    #[error("event payload for {kind} is corrupt: {message}")]
    Corrupt {
        /// Event kind from the `events.kind` column.
        kind: String,
        /// Parser message.
        message: String,
    },
    /// Another process already holds the database.
    #[error("the store is already open in another process")]
    Locked,
    /// A schema migration failed.
    #[error("migration failed: {0}")]
    Migration(String),
}
