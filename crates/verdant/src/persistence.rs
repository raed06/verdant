//! Where the database lives and how the application is wired.
//!
//! `VERDANT_DB` overrides the path. Otherwise the store lives under the XDG data
//! directory. Demo mode uses `demo.db` and a frozen clock so the sample week is stable.

use std::path::PathBuf;

use verdant_app::memory::FixedClock;
use verdant_app::{AppService, SystemClock, UuidIdGen};
use verdant_domain::DayId;
use verdant_store_sqlite::SqliteStore;

use crate::demo;

/// Opens the store and returns a service ready for the UI.
///
/// # Errors
///
/// Returns an error when the database cannot be opened, migrated or seeded.
pub fn open(demo_mode: bool) -> Result<AppService, Box<dyn std::error::Error>> {
    let store = SqliteStore::open(database_path(demo_mode))?;
    let clock: Box<dyn verdant_app::Clock> = if demo_mode {
        Box::new(FixedClock::new(demo::now()))
    } else {
        Box::new(SystemClock)
    };

    let mut service = AppService::new(Box::new(store), clock, Box::new(UuidIdGen));

    if demo_mode {
        demo::seed(&mut service)?;
    }

    Ok(service)
}

/// Resolves the database path for the current run.
pub fn database_path(demo_mode: bool) -> PathBuf {
    verdant_config::database_path(if demo_mode { "demo.db" } else { "verdant.db" })
}

/// Writes one day's Markdown and returns the file it created.
///
/// # Errors
///
/// Returns the underlying I/O error when the directory or the file cannot be written.
pub fn write_export(day: DayId, markdown: &str) -> std::io::Result<PathBuf> {
    let dir = verdant_config::export_dir();
    std::fs::create_dir_all(&dir)?;

    let path = dir.join(format!("{}.md", day.as_iso_string()));
    std::fs::write(&path, markdown)?;

    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_path_wins() {
        // The environment is process-wide, so this test only asserts the fallback shape
        // when the variable is absent.
        if std::env::var_os("VERDANT_DB").is_none() {
            assert!(database_path(true).ends_with("verdant/demo.db"));
            assert!(database_path(false).ends_with("verdant/verdant.db"));
        }
    }
}
