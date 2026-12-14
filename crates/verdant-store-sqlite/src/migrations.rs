//! Embedded schema migrations.
//!
//! The migrations create the append-only event log, the rebuildable projection tables and
//! the small `meta` table. `rusqlite_migration` records the applied version in SQLite's
//! `user_version`, so running them twice is safe.

use rusqlite_migration::{Migrations, M};

/// Version 1 of the schema.
const V1: &str = r#"
CREATE TABLE events (
  seq     INTEGER PRIMARY KEY AUTOINCREMENT,
  id      TEXT NOT NULL UNIQUE,
  at      TEXT NOT NULL,
  day     TEXT NOT NULL,
  actor   TEXT NOT NULL,
  kind    TEXT NOT NULL,
  version INTEGER NOT NULL,
  payload TEXT NOT NULL
);
CREATE INDEX events_day_seq ON events(day, seq);

CREATE TABLE days (
  date          TEXT PRIMARY KEY,
  window_start  INTEGER NOT NULL,
  window_end    INTEGER NOT NULL,
  garden_seed   INTEGER NOT NULL,
  shutdown_at   INTEGER,
  shutdown_note TEXT,
  seeded_from   TEXT,
  break_minutes     INTEGER NOT NULL DEFAULT 0,
  unplanned_minutes INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE blocks (
  id            TEXT PRIMARY KEY,
  day           TEXT NOT NULL REFERENCES days(date),
  planned_start INTEGER,
  planned_end   INTEGER,
  actual_start  INTEGER,
  actual_end    INTEGER,
  started_at    INTEGER,
  lane          TEXT NOT NULL,
  task          TEXT,
  state         TEXT NOT NULL,
  note          TEXT,
  unplanned     INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX blocks_day ON blocks(day);

CREATE TABLE tasks (
  id           TEXT PRIMARY KEY,
  title        TEXT NOT NULL,
  stage        TEXT NOT NULL,
  estimate_min INTEGER,
  lane_hint    TEXT,
  keystone_day TEXT,
  status       TEXT NOT NULL,
  created_at   TEXT NOT NULL,
  done_at      TEXT
);

CREATE TABLE suggestions (
  id         TEXT PRIMARY KEY,
  day        TEXT NOT NULL,
  rule       TEXT NOT NULL,
  command    TEXT NOT NULL,
  state      TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE plants (
  id       TEXT PRIMARY KEY,
  day      TEXT NOT NULL,
  bed      TEXT NOT NULL,
  species  TEXT NOT NULL,
  growth   REAL NOT NULL,
  keystone INTEGER NOT NULL
);

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO meta (key, value) VALUES ('schema_version', '1');
"#;

/// Version 2 of the schema.
const V2: &str = r#"
ALTER TABLE days ADD COLUMN confirmed INTEGER NOT NULL DEFAULT 1;
"#;

/// Returns the migration set used at startup.
pub(crate) fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(V1).comment("initial event log and projections"),
        M::up(V2).comment("remember whether a seeded plan was confirmed"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    #[test]
    fn migrations_apply_once() {
        let mut connection = Connection::open_in_memory().expect("in-memory database");
        let migrations = migrations();

        migrations.to_latest(&mut connection).expect("first run");
        migrations.to_latest(&mut connection).expect("second run");

        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("version");

        assert_eq!(version, 2);
    }
}
