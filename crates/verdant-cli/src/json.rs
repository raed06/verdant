//! Stable JSON for `status --json`.
//!
//! Field names are part of the CLI contract and stay in English even when the interface
//! language is Spanish. Values are minutes since local midnight; `date` is ISO-8601.

use serde_json::{json, Value};
use verdant_app::{summarize, DayReadModel};
use verdant_domain::{DayId, IsoWeek};

/// Builds the machine-readable status document.
///
/// A date without events still produces every field, with `has_events: false` and zeroed
/// minutes, so a script can rely on a fixed shape.
pub fn status(day: Option<&DayReadModel>, date: DayId, events: u64, backlog: usize) -> String {
    format!("{}\n", pretty(&document(day, date, events, backlog)))
}

/// Builds one compact status document for `status --follow --json`.
///
/// Each call returns exactly one line, so a long-running follow stream can be consumed as
/// newline-delimited JSON.
pub fn status_line(day: Option<&DayReadModel>, date: DayId, events: u64, backlog: usize) -> String {
    format!("{}\n", compact(&document(day, date, events, backlog)))
}

fn document(day: Option<&DayReadModel>, date: DayId, events: u64, backlog: usize) -> Value {
    let summary = day.map(summarize);
    let actual = summary.as_ref().map_or(0, |summary| {
        summary
            .actual_minutes
            .iter()
            .copied()
            .fold(0u16, u16::saturating_add)
    });

    json!({
        "date": date.as_iso_string(),
        "week": IsoWeek::of(date).week,
        "has_events": day.is_some(),
        "window": day.map(|day| {
            json!({
                "start": day.window.start().minutes(),
                "end": day.window.end().minutes(),
            })
        }),
        "closed_at": day.and_then(|day| {
            day.shutdown
                .as_ref()
                .map(|shutdown| shutdown.at.hhmm())
        }),
        "keystone": day.and_then(|day| {
            day.keystone_title
                .as_deref()
                .filter(|title| !title.trim().is_empty())
                .map(str::to_owned)
        }),
        "planned_minutes": summary.as_ref().map_or(0, |summary| summary.planned_minutes),
        "actual_minutes": actual,
        "buffer_minutes": day.map_or(0, |day| day.buffer_minutes().0),
        "break_minutes": day.map_or(0, |day| day.break_minutes),
        "unplanned_minutes": day.map_or(0, |day| day.unplanned_minutes),
        "backlog_open": backlog,
        "events": events,
    })
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| String::from("{}"))
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| String::from("{}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day() -> DayId {
        DayId::parse_iso("2026-11-19").expect("valid date")
    }

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).expect("valid JSON")
    }

    #[test]
    fn empty_days_keep_the_same_shape() {
        let document = parsed(&status(None, day(), 4, 2));

        assert_eq!(document["date"], "2026-11-19");
        assert_eq!(document["week"], 47);
        assert_eq!(document["has_events"], false);
        assert!(document["window"].is_null());
        assert!(document["closed_at"].is_null());
        assert!(document["keystone"].is_null());
        assert_eq!(document["planned_minutes"], 0);
        assert_eq!(document["actual_minutes"], 0);
        assert_eq!(document["buffer_minutes"], 0);
        assert_eq!(document["break_minutes"], 0);
        assert_eq!(document["unplanned_minutes"], 0);
        assert_eq!(document["backlog_open"], 2);
        assert_eq!(document["events"], 4);
    }

    #[test]
    fn the_follow_stream_uses_one_line_per_document() {
        let line = status_line(Some(&DayReadModel::empty(day())), day(), 3, 1);

        assert!(line.ends_with('\n'));
        assert_eq!(line.trim_end().lines().count(), 1);
        assert_eq!(parsed(&line)["events"], 3);
    }

    #[test]
    fn an_open_day_reports_the_default_window_and_key_set() {
        let model = DayReadModel::empty(day());
        let document = parsed(&status(Some(&model), day(), 9, 3));

        assert_eq!(document["has_events"], true);
        assert_eq!(document["window"]["start"], 7 * 60);
        assert_eq!(document["window"]["end"], 23 * 60);
        assert_eq!(document["planned_minutes"], 0);
        assert_eq!(document["buffer_minutes"], 16 * 60);
        assert_eq!(document["backlog_open"], 3);
    }
}
