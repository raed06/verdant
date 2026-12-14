//! Markdown export for one day.
//!
//! The template is fixed for v0.1: a title, a keystone line, the Plan and Actual lists,
//! and a short Notes section. The renderer is pure and deterministic; every localized word
//! arrives through [`ExportCopy`], so the application crate keeps no product strings.
//!
//! # Example
//!
//! ```
//! use verdant_app::export::{day_markdown, ExportCopy, ExportSection};
//! use verdant_app::DayReadModel;
//! use verdant_domain::{BlockState, DayId, Lane, MinuteOfDay, Minutes};
//!
//! struct English;
//!
//! impl ExportCopy for English {
//!     fn day_title(&self, _: DayId) -> String { "Thursday 19".to_owned() }
//!     fn day_subtitle(&self, _: DayId) -> String { "November · Week 47".to_owned() }
//!     fn keystone_label(&self) -> String { "Keystone".to_owned() }
//!     fn heading(&self, section: ExportSection) -> String {
//!         match section {
//!             ExportSection::Plan => "Plan",
//!             ExportSection::Actual => "Actual",
//!             ExportSection::Notes => "Notes",
//!         }.to_owned()
//!     }
//!     fn no_plan(&self) -> String { "No blocks planned.".to_owned() }
//!     fn no_actual(&self) -> String { "No time recorded.".to_owned() }
//!     fn lane(&self, _: Lane) -> String { "Focus".to_owned() }
//!     fn state(&self, _: BlockState) -> String { "Done".to_owned() }
//!     fn untitled(&self) -> String { "Untitled block".to_owned() }
//!     fn unplanned_tag(&self) -> String { "(unplanned)".to_owned() }
//!     fn buffer_line(&self, _: Minutes) -> String { "Buffer: 0".to_owned() }
//!     fn breaks_line(&self, _: Minutes) -> String { "Breaks: 0".to_owned() }
//!     fn unplanned_line(&self, _: Minutes) -> String { "Unplanned: 0".to_owned() }
//!     fn closed(&self, _: MinuteOfDay) -> String { "Closed".to_owned() }
//!     fn closing_note_label(&self) -> String { "Closing note".to_owned() }
//! }
//!
//! let day = DayReadModel::empty(DayId::parse_iso("2026-11-19")?);
//! let markdown = day_markdown(&day, &English);
//!
//! assert!(markdown.starts_with("# Thursday 19\n"));
//! assert!(markdown.contains("## Plan"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::fmt::Write as _;

use verdant_domain::{BlockState, DayId, Interval, Lane, MinuteOfDay, Minutes};

use crate::projection::{BlockReadModel, DayReadModel};

/// A section of the exported day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportSection {
    /// What the user intended.
    Plan,
    /// What actually happened.
    Actual,
    /// Buffer, breaks, unplanned work and the closing note.
    Notes,
}

/// Localized words and formatting used by [`day_markdown`].
///
/// The composition root implements this trait with the Fluent bundle. Keeping the strings
/// behind a trait means the application layer never hardcodes English and a CLI can reuse
/// the same template with its own copy.
pub trait ExportCopy {
    /// Human title of the day, for example `Thursday 19`.
    fn day_title(&self, day: DayId) -> String;

    /// Month and ISO week line, for example `November · Week 47`.
    fn day_subtitle(&self, day: DayId) -> String;

    /// Label for the day's keystone mission.
    fn keystone_label(&self) -> String;

    /// Heading of a section.
    fn heading(&self, section: ExportSection) -> String;

    /// Sentence shown when the Plan list is empty.
    fn no_plan(&self) -> String;

    /// Sentence shown when the Actual list is empty.
    fn no_actual(&self) -> String;

    /// Localized lane name.
    fn lane(&self, lane: Lane) -> String;

    /// Localized block state, used as a suffix on moved or active blocks.
    fn state(&self, state: BlockState) -> String;

    /// Title used when a block has no note or task.
    fn untitled(&self) -> String;

    /// Suffix marking a block recorded only in the Actual column.
    fn unplanned_tag(&self) -> String;

    /// Buffer line, with its duration already localized.
    fn buffer_line(&self, minutes: Minutes) -> String;

    /// Breaks line, with its duration already localized.
    fn breaks_line(&self, minutes: Minutes) -> String;

    /// Unplanned-work line, with its duration already localized.
    fn unplanned_line(&self, minutes: Minutes) -> String;

    /// Sentence marking when the day was closed.
    fn closed(&self, at: MinuteOfDay) -> String;

    /// Label for the optional shutdown note.
    fn closing_note_label(&self) -> String;
}

/// Renders one day as Markdown.
///
/// Blocks marked `Dropped` are left out of the Plan list, matching the timeline. The
/// Actual list includes every recorded interval, including unplanned work. Blocks are
/// sorted by start time, so the output is stable regardless of insertion order.
pub fn day_markdown(day: &DayReadModel, copy: &dyn ExportCopy) -> String {
    let mut out = String::new();

    writeln!(out, "# {}", escape(&copy.day_title(day.date))).ok();
    writeln!(out).ok();
    writeln!(out, "{}", escape(&copy.day_subtitle(day.date))).ok();
    writeln!(out).ok();

    if let Some(title) = day
        .keystone_title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
    {
        write!(
            out,
            "**{}:** {}",
            escape(&copy.keystone_label()),
            escape(title)
        )
        .ok();

        if day.keystone_done {
            write!(out, " · {}", escape(&copy.state(BlockState::Done))).ok();
        }

        writeln!(out).ok();
        writeln!(out).ok();
    }

    section(&mut out, &copy.heading(ExportSection::Plan));

    let planned = planned_blocks(day);
    if planned.is_empty() {
        writeln!(out, "_{}_", escape(&copy.no_plan())).ok();
        writeln!(out).ok();
    } else {
        for (block, interval) in planned {
            writeln!(out, "{}", planned_line(block, interval, copy)).ok();
        }
        writeln!(out).ok();
    }

    section(&mut out, &copy.heading(ExportSection::Actual));

    let actual = actual_blocks(day);
    if actual.is_empty() {
        writeln!(out, "_{}_", escape(&copy.no_actual())).ok();
        writeln!(out).ok();
    } else {
        for (block, interval) in actual {
            writeln!(out, "{}", actual_line(block, interval, copy)).ok();
        }
        writeln!(out).ok();
    }

    section(&mut out, &copy.heading(ExportSection::Notes));
    writeln!(out, "- {}", escape(&copy.buffer_line(day.buffer_minutes()))).ok();

    if day.break_minutes > 0 {
        writeln!(
            out,
            "- {}",
            escape(&copy.breaks_line(Minutes(day.break_minutes)))
        )
        .ok();
    }

    if day.unplanned_minutes > 0 {
        writeln!(
            out,
            "- {}",
            escape(&copy.unplanned_line(Minutes(day.unplanned_minutes)))
        )
        .ok();
    }

    if let Some(shutdown) = &day.shutdown {
        writeln!(out, "- {}", escape(&copy.closed(shutdown.at))).ok();
    }

    if let Some(note) = day
        .shutdown
        .as_ref()
        .and_then(|shutdown| shutdown.note.as_deref())
        .filter(|note| !note.trim().is_empty())
    {
        writeln!(out).ok();
        writeln!(
            out,
            "**{}:** {}",
            escape(&copy.closing_note_label()),
            escape(note)
        )
        .ok();
    }

    out
}

fn section(out: &mut String, heading: &str) {
    writeln!(out, "## {}", escape(heading)).ok();
    writeln!(out).ok();
}

fn planned_blocks(day: &DayReadModel) -> Vec<(&BlockReadModel, Interval)> {
    let mut blocks: Vec<_> = day
        .blocks
        .iter()
        .filter(|block| block.state != BlockState::Dropped)
        .filter_map(|block| block.planned.map(|interval| (block, interval)))
        .collect();

    blocks.sort_by_key(|(block, interval)| {
        (
            interval.start().minutes(),
            interval.end().minutes(),
            block.id,
        )
    });

    blocks
}

fn actual_blocks(day: &DayReadModel) -> Vec<(&BlockReadModel, Interval)> {
    let mut blocks: Vec<_> = day
        .blocks
        .iter()
        .filter_map(|block| block.actual.map(|interval| (block, interval)))
        .collect();

    blocks.sort_by_key(|(block, interval)| {
        (
            interval.start().minutes(),
            interval.end().minutes(),
            block.id,
        )
    });

    blocks
}

fn planned_line(block: &BlockReadModel, interval: Interval, copy: &dyn ExportCopy) -> String {
    let check = if block.state == BlockState::Done {
        "[x]"
    } else {
        "[ ]"
    };
    let mut line = format!(
        "- {check} {} · {} · {}",
        interval.label(),
        escape(&copy.lane(block.lane)),
        title(block, copy)
    );

    if matches!(block.state, BlockState::Active | BlockState::Moved) {
        write!(line, " · {}", escape(&copy.state(block.state))).ok();
    }

    line
}

fn actual_line(block: &BlockReadModel, interval: Interval, copy: &dyn ExportCopy) -> String {
    let mut line = format!(
        "- {} · {} · {}",
        interval.label(),
        escape(&copy.lane(block.lane)),
        title(block, copy)
    );

    if block.unplanned {
        write!(line, " {}", escape(&copy.unplanned_tag())).ok();
    }

    line
}

fn title(block: &BlockReadModel, copy: &dyn ExportCopy) -> String {
    block
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .map_or_else(|| escape(&copy.untitled()), escape)
}

/// Escapes inline Markdown and folds every run of whitespace into one space.
///
/// Titles come from user input, so a newline must not break the list and an asterisk must
/// not turn the rest of the line into emphasis.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut spaced = false;

    for character in text.chars() {
        if character.is_whitespace() {
            spaced = !out.is_empty();

            continue;
        }

        if spaced {
            out.push(' ');
            spaced = false;
        }

        match character {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#' | '|' => {
                out.push('\\');
                out.push(character);
            }
            _ => out.push(character),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use verdant_domain::{
        BlockId, BlockState, DayId, Interval, Lane, MinuteOfDay, Minutes, Shutdown,
    };

    use super::{day_markdown, ExportCopy, ExportSection};
    use crate::projection::{BlockReadModel, DayReadModel};

    struct English;

    impl ExportCopy for English {
        fn day_title(&self, _: DayId) -> String {
            "Thursday 19".to_owned()
        }

        fn day_subtitle(&self, _: DayId) -> String {
            "November · Week 47".to_owned()
        }

        fn keystone_label(&self) -> String {
            "Keystone".to_owned()
        }

        fn heading(&self, section: ExportSection) -> String {
            match section {
                ExportSection::Plan => "Plan",
                ExportSection::Actual => "Actual",
                ExportSection::Notes => "Notes",
            }
            .to_owned()
        }

        fn no_plan(&self) -> String {
            "No blocks planned.".to_owned()
        }

        fn no_actual(&self) -> String {
            "No time recorded.".to_owned()
        }

        fn lane(&self, lane: Lane) -> String {
            match lane {
                Lane::Focus => "Focus",
                Lane::Shallow => "Shallow",
                Lane::Rest => "Rest",
            }
            .to_owned()
        }

        fn state(&self, state: BlockState) -> String {
            match state {
                BlockState::Planned => "Planned",
                BlockState::Active => "Recording",
                BlockState::Done => "Done",
                BlockState::Dropped => "Dropped",
                BlockState::Moved => "Moved",
            }
            .to_owned()
        }

        fn untitled(&self) -> String {
            "Untitled block".to_owned()
        }

        fn unplanned_tag(&self) -> String {
            "(unplanned)".to_owned()
        }

        fn buffer_line(&self, minutes: Minutes) -> String {
            format!("Buffer: {}m", minutes.0)
        }

        fn breaks_line(&self, minutes: Minutes) -> String {
            format!("Breaks: {}m", minutes.0)
        }

        fn unplanned_line(&self, minutes: Minutes) -> String {
            format!("Unplanned: {}m", minutes.0)
        }

        fn closed(&self, at: MinuteOfDay) -> String {
            format!("Closed at {}", at.hhmm())
        }

        fn closing_note_label(&self) -> String {
            "Closing note".to_owned()
        }
    }

    fn interval(start: u16, end: u16) -> Interval {
        Interval::from_minutes(start, end).expect("valid interval")
    }

    fn block(start: u16, end: u16, lane: Lane, title: &str, state: BlockState) -> BlockReadModel {
        BlockReadModel {
            id: BlockId::now(),
            title: Some(title.to_owned()),
            note: None,
            planned: Some(interval(start, end)),
            actual: None,
            started_at: None,
            lane,
            task: None,
            state,
            keystone: false,
            unplanned: false,
        }
    }

    fn day() -> DayReadModel {
        let mut day = DayReadModel::empty(DayId::parse_iso("2026-11-19").expect("date"));
        day.window = interval(8 * 60, 18 * 60);
        day.keystone_title = Some("Write the shutdown flow".to_owned());
        day.keystone_done = true;
        day.break_minutes = 10;
        day.unplanned_minutes = 25;
        day.shutdown = Some(Shutdown {
            at: MinuteOfDay::from_clock(17, 30).expect("time"),
            note: Some("Ask Ana about the import bug.".to_owned()),
        });
        day
    }

    #[test]
    fn full_day_has_stable_sections() {
        let mut day = day();
        day.blocks = vec![
            block(
                9 * 60 + 45,
                10 * 60 + 30,
                Lane::Shallow,
                "Clear the inbox",
                BlockState::Planned,
            ),
            block(
                8 * 60,
                9 * 60 + 30,
                Lane::Focus,
                "Write the shutdown flow",
                BlockState::Done,
            ),
            block(
                13 * 60 + 30,
                14 * 60 + 15,
                Lane::Rest,
                "Lunch",
                BlockState::Moved,
            ),
        ];
        day.blocks[1].actual = Some(interval(8 * 60 + 10, 9 * 60 + 35));
        let mut unplanned = block(
            10 * 60 + 20,
            10 * 60 + 45,
            Lane::Shallow,
            "Fix Ana's import bug",
            BlockState::Done,
        );
        unplanned.planned = None;
        unplanned.actual = Some(interval(10 * 60 + 20, 10 * 60 + 45));
        unplanned.unplanned = true;
        day.blocks.push(unplanned);

        let markdown = day_markdown(&day, &English);

        assert_eq!(
            markdown,
            "# Thursday 19\n\
             \n\
             November · Week 47\n\
             \n\
             **Keystone:** Write the shutdown flow · Done\n\
             \n\
             ## Plan\n\
             \n\
             - [x] 08:00 – 09:30 · Focus · Write the shutdown flow\n\
             - [ ] 09:45 – 10:30 · Shallow · Clear the inbox\n\
             - [ ] 13:30 – 14:15 · Rest · Lunch · Moved\n\
             \n\
             ## Actual\n\
             \n\
             - 08:10 – 09:35 · Focus · Write the shutdown flow\n\
             - 10:20 – 10:45 · Shallow · Fix Ana's import bug (unplanned)\n\
             \n\
             ## Notes\n\
             \n\
             - Buffer: 465m\n\
             - Breaks: 10m\n\
             - Unplanned: 25m\n\
             - Closed at 17:30\n\
             \n\
             **Closing note:** Ask Ana about the import bug.\n"
        );
    }

    #[test]
    fn empty_day_still_reads_calmly() {
        let day = DayReadModel::empty(DayId::parse_iso("2026-11-19").expect("date"));
        let markdown = day_markdown(&day, &English);

        assert!(markdown.contains("## Plan"));
        assert!(markdown.contains("_No blocks planned._"));
        assert!(markdown.contains("_No time recorded._"));
        assert!(!markdown.contains("**Keystone:**"));
        assert!(!markdown.contains("Breaks:"));
        assert!(!markdown.contains("Closing note"));
    }

    #[test]
    fn dropped_blocks_leave_the_plan_but_not_memory() {
        let mut day = day();
        let mut dropped = block(
            8 * 60,
            9 * 60,
            Lane::Focus,
            "Abandoned",
            BlockState::Dropped,
        );
        dropped.actual = Some(interval(8 * 60, 8 * 60 + 30));
        day.blocks = vec![dropped];

        let markdown = day_markdown(&day, &English);
        let plan = markdown
            .split("## Plan")
            .nth(1)
            .and_then(|rest| rest.split("## Actual").next())
            .expect("plan section");

        assert!(!plan.contains("Abandoned"));
        assert!(markdown.contains("## Actual"));
        assert!(markdown.contains("08:00 – 08:30 · Focus · Abandoned"));
    }

    #[test]
    fn titles_are_escaped_and_folded_to_one_line() {
        let mut day = day();
        day.keystone_title = None;
        day.blocks = vec![block(
            8 * 60,
            9 * 60,
            Lane::Focus,
            "Plan *next* week\nand [link]",
            BlockState::Planned,
        )];

        let markdown = day_markdown(&day, &English);

        assert!(markdown.contains("Plan \\*next\\* week and \\[link\\]"));
        let plan = markdown
            .split("## Plan")
            .nth(1)
            .and_then(|rest| rest.split("## Actual").next())
            .expect("plan section");
        assert_eq!(
            plan.lines().filter(|line| line.starts_with("- ")).count(),
            1
        );
    }

    #[test]
    fn untitled_blocks_use_the_localized_fallback() {
        let mut day = day();
        day.keystone_title = None;
        let mut item = block(8 * 60, 9 * 60, Lane::Focus, "", BlockState::Planned);
        item.title = None;
        day.blocks = vec![item];

        let markdown = day_markdown(&day, &English);

        assert!(markdown.contains("· Untitled block"));
    }
}
