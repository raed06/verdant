//! Verdant's application layer.
//!
//! Use cases validate commands against the day, append events through the [`EventStore`]
//! port and return read models to the presentation layer. The crate depends on
//! [`verdant_domain`] and on no concrete adapter.
//!
//! # Structure
//!
//! - [`ports`] — the traits the adapters implement and the small system adapters.
//! - [`projection`] — the pure event fold and the read models it produces.
//! - [`commands`] — inputs to the use cases.
//! - [`export`] — the fixed Markdown template for one day.
//! - [`intent`] — the deterministic command-palette grammar.
//! - [`service`] — [`AppService`], the entry point for the UI.
//! - [`memory`] — in-memory test doubles.
//!
//! # Example
//!
//! ```
//! use verdant_app::memory::{FixedClock, InMemoryEventStore, SeqIdGen};
//! use verdant_app::{AppService, CaptureIdea};
//! use time::macros::datetime;
//!
//! let clock = FixedClock::new(datetime!(2026-11-19 14:32 UTC));
//! let store = InMemoryEventStore::new();
//! let mut app = AppService::new(Box::new(store), Box::new(clock), Box::new(SeqIdGen::new()));
//!
//! let task = app.capture_idea(CaptureIdea { title: "Sketch the reading nook".to_owned() })?;
//! assert_eq!(app.load_backlog()?.len(), 1);
//! # let _ = task;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![deny(missing_docs)]

pub mod commands;
pub mod error;
pub mod export;
pub mod guardian;
pub mod intent;
pub mod memory;
pub mod ports;
pub mod projection;
pub mod service;

pub use commands::{
    AnswerSuggestion, CaptureIdea, CloseWeek, CompleteOnboarding, ConfirmMorning, DayPolicy,
    LogUnplanned, MarkBlock, MoveBlock, PlanBlock, PromoteIdea, RecordActual, ResizeBlock,
    RetitleBlock, SeedTomorrow, SetKeystone, ShiftDay, ShutdownDay, StartBlock, StopBlock,
    TakeBreak,
};
pub use error::{AppError, StoreError};
pub use export::{day_markdown, ExportCopy, ExportSection};
pub use guardian::{
    Guardian, GuardianContext, GuardianReadModel, NoGuardian, Suggestion, SuggestionReadModel,
};
pub use intent::{parse as parse_intent, DayRef, Intent, ParseError};
pub use ports::{Clock, EventStore, IdGen, SystemClock, UuidIdGen};
pub use projection::{
    summarize, BlockReadModel, DayReadModel, DaySummary, Projection, TaskReadModel, WeekReadModel,
    SLOT_MINUTES,
};
pub use service::{AppService, ClosedWeek};
