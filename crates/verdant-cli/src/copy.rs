//! Localized copy for the headless commands.
//!
//! The CLI implements [`ExportCopy`] itself instead of reaching into the graphical
//! composition root. Keys, plural rules and durations stay in the same Fluent bundles,
//! so `verdant-cli export` and the day page produce the same Markdown.

use std::fmt::Write as _;

use time::Month;
use verdant_app::{day_markdown, summarize, DayReadModel, ExportCopy, ExportSection, ParseError};
use verdant_config::Config;
use verdant_domain::{BlockState, DayId, Interval, IsoWeek, Lane, MinuteOfDay, Minutes};
use verdant_i18n::{system_locale, I18nError, Locale, Translations, Value};

use crate::args::Unfinished;

/// Fluent-backed copy and small text helpers.
pub struct Text {
    translations: Translations,
}

impl Text {
    /// Loads the locale named by the config.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError`] when the embedded bundle cannot be parsed.
    pub fn load(config: &Config) -> Result<Self, I18nError> {
        let locale = Locale::resolve(config.language(), system_locale().as_deref());

        Self::with_locale(locale)
    }

    /// Loads one explicit locale, which also makes tests deterministic.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError`] when the embedded bundle cannot be parsed.
    pub fn with_locale(locale: Locale) -> Result<Self, I18nError> {
        Ok(Self {
            translations: Translations::load(locale)?,
        })
    }

    /// Returns the localized help text.
    pub fn help(&self) -> String {
        self.t("cli-help")
    }

    /// Confirms a rebuild and its event count.
    pub fn rebuilt(&self, events: u64) -> String {
        self.f(
            "cli-rebuild-done",
            &[("count", Value::Number(number(events)))],
        )
    }

    /// Confirms where an export was written.
    pub fn saved(&self, path: &str) -> String {
        self.f("export-saved", &[("path", Value::Text(path))])
    }

    /// Prefixes one runtime error.
    pub fn error(&self, reason: &str) -> String {
        self.f("cli-error", &[("reason", Value::Text(reason))])
    }

    /// Confirms an idea captured through `run`.
    pub fn idea_captured(&self, title: &str) -> String {
        self.f("cli-idea-captured", &[("title", Value::Text(title))])
    }

    /// Confirms a block planned through `run`.
    pub fn block_planned(&self, title: &str, interval: Interval) -> String {
        self.f(
            "cli-block-planned",
            &[
                ("title", Value::Text(title)),
                ("start", Value::Text(&interval.start().hhmm())),
                ("end", Value::Text(&interval.end().hhmm())),
            ],
        )
    }

    /// Confirms a moved block.
    pub fn block_moved(&self, interval: Interval) -> String {
        self.f(
            "cli-block-moved",
            &[
                ("start", Value::Text(&interval.start().hhmm())),
                ("end", Value::Text(&interval.end().hhmm())),
            ],
        )
    }

    /// Confirms a retitled block.
    pub fn block_retitled(&self, title: &str) -> String {
        self.f("cli-block-retitled", &[("title", Value::Text(title))])
    }

    /// Confirms a mission completed through `run`.
    pub fn task_done(&self, title: &str) -> String {
        self.f("cli-task-done", &[("title", Value::Text(title))])
    }

    /// Confirms an open task abandoned through `run`.
    pub fn task_dropped(&self, title: &str) -> String {
        self.f("cli-task-dropped", &[("title", Value::Text(title))])
    }

    /// Confirms a recorded break.
    pub fn break_taken(&self, minutes: Minutes) -> String {
        self.f(
            "cli-break-taken",
            &[("duration", Value::Text(&self.format_minutes(minutes.0)))],
        )
    }

    /// Confirms a closed day and when it closed.
    pub fn closed(&self, day: DayId, at: MinuteOfDay) -> String {
        self.f(
            "cli-closed",
            &[
                ("day", Value::Text(&self.day_title(day))),
                ("time", Value::Text(&at.hhmm())),
            ],
        )
    }

    /// Explains that the day was already closed.
    pub fn already_closed(&self, day: DayId, at: MinuteOfDay) -> String {
        self.f(
            "cli-closed-already",
            &[
                ("day", Value::Text(&self.day_title(day))),
                ("time", Value::Text(&at.hhmm())),
            ],
        )
    }

    /// Reports what the close did with unfinished blocks.
    pub fn unfinished_outcome(
        &self,
        policy: Unfinished,
        kept: usize,
        moved: usize,
        dropped: usize,
    ) -> String {
        if kept + moved + dropped == 0 {
            return self.t("cli-unfinished-none");
        }

        let count = |value: usize| Value::Number(number(value as u64));

        match policy {
            Unfinished::Move if moved > 0 && kept > 0 => {
                self.f("cli-unfinished-moved-some", &[("count", count(moved))])
            }
            Unfinished::Move if moved > 0 => {
                self.f("cli-unfinished-moved", &[("count", count(moved))])
            }
            Unfinished::Move => self.f("cli-unfinished-kept", &[("count", count(kept))]),
            Unfinished::Drop => self.f("cli-unfinished-dropped", &[("count", count(dropped))]),
            Unfinished::Keep => self.f("cli-unfinished-kept", &[("count", count(kept))]),
        }
    }

    /// Reports what a week close did with unfinished blocks.
    ///
    /// A week can mix policies, so each action gets its own line instead of one sentence.
    pub fn week_unfinished_lines(
        &self,
        moved: usize,
        dropped: usize,
        kept: usize,
        carried_to: Option<DayId>,
    ) -> Vec<String> {
        if moved + dropped + kept == 0 {
            return vec![self.t("cli-week-unfinished-none")];
        }

        let count = |value: usize| Value::Number(number(value as u64));
        let mut lines = Vec::new();

        if moved > 0 {
            if let Some(day) = carried_to {
                lines.push(self.f(
                    "cli-week-unfinished-moved",
                    &[
                        ("count", count(moved)),
                        ("day", Value::Text(&self.day_title(day))),
                    ],
                ));
            }
        }

        if dropped > 0 {
            lines.push(self.f("cli-week-unfinished-dropped", &[("count", count(dropped))]));
        }

        if kept > 0 {
            lines.push(self.f("cli-week-unfinished-kept", &[("count", count(kept))]));
        }

        lines
    }

    /// Confirms how many days a week close touched.
    pub fn week_closed(&self, week: u8, count: usize) -> String {
        self.f(
            "cli-week-closed",
            &[
                ("count", Value::Number(number(count as u64))),
                ("week", Value::Number(u32::from(week))),
            ],
        )
    }

    /// Explains that a week had nothing to close.
    pub fn week_nothing(&self, week: u8) -> String {
        self.f(
            "cli-week-nothing",
            &[("week", Value::Number(u32::from(week)))],
        )
    }

    /// Explains how many days were left open.
    pub fn week_skipped(&self, count: usize) -> String {
        self.f(
            "cli-week-skipped",
            &[("count", Value::Number(number(count as u64)))],
        )
    }

    /// Explains that a palette command only changes the window.
    pub fn ui_only(&self) -> String {
        self.t("cli-ui-only")
    }

    /// Footer shown under a live status block on a terminal.
    pub fn follow_hint(&self, seconds: u64) -> String {
        self.f(
            "cli-follow-hint",
            &[(
                "seconds",
                Value::Number(u32::try_from(seconds).unwrap_or(u32::MAX)),
            )],
        )
    }

    /// One-line notice when the followed day closes.
    pub fn notice_closed(&self, at: MinuteOfDay) -> String {
        self.f("cli-notice-closed", &[("time", Value::Text(&at.hhmm()))])
    }

    /// One-line notice when the followed day has no buffer left.
    pub fn notice_no_buffer(&self) -> String {
        self.t("cli-notice-no-buffer")
    }

    /// Maps a palette parse error to the same calm copy the drawer uses.
    pub fn intent_error(&self, error: ParseError) -> String {
        self.t(match error {
            ParseError::Empty => "palette-error-empty",
            ParseError::UnknownCommand => "palette-error-command",
            ParseError::MissingTitle => "palette-error-title",
            ParseError::UnclosedQuote => "palette-error-quote",
            ParseError::MissingDuration => "palette-error-duration",
            ParseError::InvalidDuration => "palette-error-invalid-duration",
            ParseError::InvalidTime => "palette-error-time",
            ParseError::InvalidBlock => "palette-error-block",
            ParseError::InvalidTask => "palette-error-task",
            ParseError::UnexpectedToken => "palette-error-trailing",
        })
    }

    /// Builds one Markdown digest for an ISO week.
    ///
    /// `days` holds only the dates with stored events, Monday first. Each entry reuses the
    /// fixed daily template, so the weekly file and `verdant-cli export` agree line by line.
    #[must_use]
    pub fn week_markdown(&self, week: IsoWeek, days: &[(DayId, DayReadModel)]) -> String {
        let mut out = String::new();

        writeln!(out, "# {}", self.week_heading(week)).ok();
        writeln!(out).ok();
        writeln!(out, "{}", self.week_range(week)).ok();
        writeln!(out).ok();
        self.append_digest_days(&mut out, days, "export-week-empty");

        out
    }

    /// Builds one Markdown digest for the calendar month that contains `anchor`.
    ///
    /// `days` holds only the dates with stored events, first of the month first. Each entry
    /// reuses the fixed daily template, so the monthly file and `verdant-cli export` agree
    /// line by line.
    #[must_use]
    pub fn month_markdown(&self, anchor: DayId, days: &[(DayId, DayReadModel)]) -> String {
        let mut out = String::new();

        writeln!(out, "# {}", self.month_heading(anchor)).ok();
        writeln!(out).ok();
        self.append_digest_days(&mut out, days, "export-month-empty");

        out
    }

    /// Builds one Markdown digest for an inclusive custom range.
    ///
    /// `days` holds only the dates with stored events, in ascending order. Each entry reuses
    /// the fixed daily template, so the range file and `verdant-cli export` agree line by
    /// line. The caller resolves the endpoints and guarantees `from <= to`.
    #[must_use]
    pub fn range_markdown(&self, from: DayId, to: DayId, days: &[(DayId, DayReadModel)]) -> String {
        let mut out = String::new();

        writeln!(out, "# {}", self.range_heading(from, to)).ok();
        writeln!(out).ok();
        self.append_digest_days(&mut out, days, "export-range-empty");

        out
    }

    fn append_digest_days(
        &self,
        out: &mut String,
        days: &[(DayId, DayReadModel)],
        empty_key: &str,
    ) {
        if days.is_empty() {
            writeln!(out, "_{}_", self.t(empty_key)).ok();

            return;
        }

        for (_, day) in days {
            writeln!(out, "---").ok();
            writeln!(out).ok();
            out.push_str(&day_markdown(day, self));
            writeln!(out).ok();
        }
    }

    /// Builds the plain-text status block for one day.
    ///
    /// `day` is `None` when the selected date has no events yet.
    #[must_use]
    pub fn status(
        &self,
        day: Option<&DayReadModel>,
        date: DayId,
        events: u64,
        backlog: usize,
    ) -> String {
        let mut out = String::new();

        writeln!(out, "{}", self.day_title(date)).ok();
        writeln!(out, "{}", self.day_subtitle(date)).ok();

        match day {
            None => {
                writeln!(out, "{}", self.t("cli-status-empty")).ok();
            }
            Some(day) => {
                self.write_state(&mut out, day);
                self.write_keystone(&mut out, day);

                let summary = summarize(day);
                let actual = summary
                    .actual_minutes
                    .iter()
                    .copied()
                    .fold(0u16, u16::saturating_add);

                writeln!(
                    out,
                    "{}",
                    self.f(
                        "cli-status-planned",
                        &[(
                            "duration",
                            Value::Text(&self.format_minutes(summary.planned_minutes)),
                        )],
                    )
                )
                .ok();
                writeln!(
                    out,
                    "{}",
                    self.f(
                        "cli-status-actual",
                        &[("duration", Value::Text(&self.format_minutes(actual)),)],
                    )
                )
                .ok();
                writeln!(
                    out,
                    "{}",
                    self.f(
                        "cli-status-buffer",
                        &[(
                            "duration",
                            Value::Text(&self.format_minutes(day.buffer_minutes().0)),
                        )],
                    )
                )
                .ok();
            }
        }

        writeln!(
            out,
            "{}",
            self.f(
                "cli-status-backlog",
                &[("count", Value::Number(number(backlog as u64)))],
            )
        )
        .ok();
        writeln!(
            out,
            "{}",
            self.f(
                "cli-status-events",
                &[("count", Value::Number(number(events)))],
            )
        )
        .ok();

        out
    }

    fn write_state(&self, out: &mut String, day: &DayReadModel) {
        match &day.shutdown {
            Some(shutdown) => {
                writeln!(
                    out,
                    "{}",
                    self.f(
                        "cli-status-closed",
                        &[("time", Value::Text(&shutdown.at.hhmm()))],
                    )
                )
                .ok();
            }
            None => {
                writeln!(out, "{}", self.t("cli-status-open")).ok();
            }
        }
    }

    fn write_keystone(&self, out: &mut String, day: &DayReadModel) {
        match day
            .keystone_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
        {
            Some(title) => {
                writeln!(
                    out,
                    "{}",
                    self.f("cli-status-keystone", &[("title", Value::Text(title))])
                )
                .ok();
            }
            None => {
                writeln!(out, "{}", self.t("cli-status-no-keystone")).ok();
            }
        }
    }

    fn t(&self, key: &str) -> String {
        self.translations.text(key)
    }

    fn f(&self, key: &str, args: &[(&str, Value<'_>)]) -> String {
        self.translations.format(key, args)
    }

    fn weekday(&self, index: usize) -> String {
        self.t(&format!("weekday-{index}"))
    }

    fn month_name(&self, month: Month) -> String {
        self.t(&format!("month-{}", month as u8))
    }

    fn lane_label(&self, lane: Lane) -> String {
        self.t(match lane {
            Lane::Focus => "lane-focus",
            Lane::Shallow => "lane-shallow",
            Lane::Rest => "lane-rest",
        })
    }

    fn state_label(&self, state: BlockState) -> String {
        self.t(match state {
            BlockState::Planned => "block-state-planned",
            BlockState::Active => "block-state-active",
            BlockState::Done => "block-state-done",
            BlockState::Dropped => "block-state-dropped",
            BlockState::Moved => "block-state-moved",
        })
    }

    fn day_title(&self, day: DayId) -> String {
        let weekday = self.weekday(usize::from(day.date().weekday().number_days_from_monday()));

        self.f(
            "day-title",
            &[
                ("weekday", Value::Text(&weekday)),
                ("day", Value::Number(u32::from(day.date().day()))),
            ],
        )
    }

    fn day_subtitle(&self, day: DayId) -> String {
        let week = IsoWeek::of(day);

        self.f(
            "day-subtitle",
            &[
                ("month", Value::Text(&self.month_name(day.date().month()))),
                ("week", Value::Number(u32::from(week.week))),
            ],
        )
    }

    fn week_heading(&self, week: IsoWeek) -> String {
        self.f(
            "export-week-title",
            &[
                ("number", Value::Number(u32::from(week.week))),
                (
                    "year",
                    Value::Number(u32::try_from(week.year).unwrap_or_default()),
                ),
            ],
        )
    }

    fn month_heading(&self, day: DayId) -> String {
        let date = day.date();

        self.f(
            "export-month-title",
            &[
                ("month", Value::Text(&self.month_name(date.month()))),
                (
                    "year",
                    Value::Number(u32::try_from(date.year()).unwrap_or_default()),
                ),
            ],
        )
    }

    fn range_heading(&self, from: DayId, to: DayId) -> String {
        self.f(
            "export-range-title",
            &[
                ("start", Value::Text(&self.full_date(from))),
                ("end", Value::Text(&self.full_date(to))),
            ],
        )
    }

    fn full_date(&self, day: DayId) -> String {
        let date = day.date();

        self.f(
            "export-date",
            &[
                ("day", Value::Number(u32::from(date.day()))),
                ("month", Value::Text(&self.month_name(date.month()))),
                (
                    "year",
                    Value::Number(u32::try_from(date.year()).unwrap_or_default()),
                ),
            ],
        )
    }

    fn week_range(&self, week: IsoWeek) -> String {
        let Ok(monday) = week.monday() else {
            return String::new();
        };
        let sunday = monday
            .date()
            .checked_add(time::Duration::days(6))
            .unwrap_or(monday.date());
        let sunday = DayId::new(sunday);
        let start = u32::from(monday.date().day());
        let end = u32::from(sunday.date().day());

        if monday.date().month() == sunday.date().month() {
            self.f(
                "week-range-same-month",
                &[
                    ("start", Value::Number(start)),
                    ("end", Value::Number(end)),
                    (
                        "month",
                        Value::Text(&self.month_name(monday.date().month())),
                    ),
                ],
            )
        } else {
            self.f(
                "week-range-two-months",
                &[
                    ("startDay", Value::Number(start)),
                    (
                        "startMonth",
                        Value::Text(&self.month_name(monday.date().month())),
                    ),
                    ("endDay", Value::Number(end)),
                    (
                        "endMonth",
                        Value::Text(&self.month_name(sunday.date().month())),
                    ),
                ],
            )
        }
    }

    fn format_minutes(&self, minutes: u16) -> String {
        match minutes {
            0 => self.t("duration-zero"),
            1..=59 => self.f(
                "duration-minutes",
                &[("minutes", Value::Number(u32::from(minutes)))],
            ),
            _ if minutes.is_multiple_of(60) => self.f(
                "duration-hours",
                &[("hours", Value::Number(u32::from(minutes / 60)))],
            ),
            _ => self.f(
                "duration-hours-minutes",
                &[
                    ("hours", Value::Number(u32::from(minutes / 60))),
                    ("minutes", Value::Number(u32::from(minutes % 60))),
                ],
            ),
        }
    }
}

fn number(value: u64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

impl ExportCopy for Text {
    fn day_title(&self, day: DayId) -> String {
        Self::day_title(self, day)
    }

    fn day_subtitle(&self, day: DayId) -> String {
        Self::day_subtitle(self, day)
    }

    fn keystone_label(&self) -> String {
        self.t("keystone-label")
    }

    fn heading(&self, section: ExportSection) -> String {
        self.t(match section {
            ExportSection::Plan => "day-plan-label",
            ExportSection::Actual => "day-actual-label",
            ExportSection::Notes => "export-notes",
        })
    }

    fn no_plan(&self) -> String {
        self.t("export-no-plan")
    }

    fn no_actual(&self) -> String {
        self.t("export-no-actual")
    }

    fn lane(&self, lane: Lane) -> String {
        self.lane_label(lane)
    }

    fn state(&self, state: BlockState) -> String {
        self.state_label(state)
    }

    fn untitled(&self) -> String {
        self.t("block-untitled")
    }

    fn unplanned_tag(&self) -> String {
        self.t("export-unplanned-tag")
    }

    fn buffer_line(&self, minutes: Minutes) -> String {
        let duration = self.format_minutes(minutes.0);

        self.f("export-buffer", &[("duration", Value::Text(&duration))])
    }

    fn breaks_line(&self, minutes: Minutes) -> String {
        let duration = self.format_minutes(minutes.0);

        self.f("export-breaks", &[("duration", Value::Text(&duration))])
    }

    fn unplanned_line(&self, minutes: Minutes) -> String {
        let duration = self.format_minutes(minutes.0);

        self.f("export-unplanned", &[("duration", Value::Text(&duration))])
    }

    fn closed(&self, at: MinuteOfDay) -> String {
        self.f("export-closed", &[("time", Value::Text(&at.hhmm()))])
    }

    fn closing_note_label(&self) -> String {
        self.t("export-closing-note")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verdant_app::day_markdown;

    fn day() -> DayId {
        DayId::parse_iso("2026-11-19").expect("valid date")
    }

    fn text(locale: Locale) -> Text {
        Text::with_locale(locale).expect("bundle")
    }

    #[test]
    fn status_uses_the_shared_duration_keys() {
        let english = text(Locale::En);
        let model = DayReadModel::empty(day());
        let status = english.status(Some(&model), day(), 3, 2);

        assert!(status.starts_with("Thu 19\n"));
        assert!(status.contains("November · Week 47\n"));
        assert!(status.contains("Open\n"));
        assert!(status.contains("No keystone\n"));
        assert!(status.contains("Planned 0\n"));
        assert!(status.contains("Actual 0\n"));
        assert!(status.contains("Backlog: 2 open\n"));
        assert!(status.contains("Events: 3\n"));
    }

    #[test]
    fn spanish_copy_keeps_the_same_shape() {
        let spanish = text(Locale::Es);
        let model = DayReadModel::empty(day());
        let status = spanish.status(Some(&model), day(), 3, 0);

        assert!(status.starts_with("jue 19\n"));
        assert!(status.contains("noviembre · Semana 47\n"));
        assert!(status.contains("Abierto\n"));
        assert!(status.contains("Backlog: 0 abiertas\n"));
    }

    #[test]
    fn a_week_close_reports_counts_and_days() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);
        let friday = DayId::parse_iso("2026-11-20").expect("valid date");

        assert_eq!(
            english.week_unfinished_lines(2, 0, 0, Some(friday)),
            vec!["Moved 2 unfinished blocks to Fri 20.".to_owned()]
        );
        assert_eq!(
            english.week_unfinished_lines(1, 2, 3, Some(friday)),
            vec![
                "Moved one unfinished block to Fri 20.".to_owned(),
                "Dropped 2 unfinished blocks.".to_owned(),
                "Left 3 unfinished blocks in their closed days.".to_owned(),
            ]
        );
        assert_eq!(
            english.week_unfinished_lines(0, 1, 0, None),
            vec!["Dropped one unfinished block.".to_owned()]
        );
        assert_eq!(
            english.week_unfinished_lines(0, 0, 2, None),
            vec!["Left 2 unfinished blocks in their closed days.".to_owned()]
        );
        assert_eq!(
            english.week_unfinished_lines(0, 0, 0, None),
            vec!["No unfinished blocks in the week.".to_owned()]
        );
        assert_eq!(english.week_closed(47, 2), "Closed 2 days in week 47.");
        assert_eq!(english.week_closed(47, 1), "Closed one day in week 47.");
        assert_eq!(english.week_nothing(47), "Nothing to close in week 47.");
        assert_eq!(english.week_skipped(5), "Left 5 days untouched.");
        assert_eq!(english.week_skipped(1), "Left one day untouched.");

        assert_eq!(
            spanish.week_unfinished_lines(2, 0, 0, Some(friday)),
            vec!["2 bloques sin terminar movidos a vie 20.".to_owned()]
        );
        assert_eq!(
            spanish.week_closed(47, 2),
            "Cerrados 2 días de la semana 47."
        );
        assert_eq!(spanish.week_skipped(6), "Quedaron 6 días sin tocar.");
    }

    #[test]
    fn a_week_digest_uses_the_daily_template_for_each_day() {
        let english = text(Locale::En);
        let week = IsoWeek::of(day());
        let days = vec![
            (
                DayId::parse_iso("2026-11-18").expect("valid date"),
                DayReadModel::empty(DayId::parse_iso("2026-11-18").expect("valid date")),
            ),
            (day(), DayReadModel::empty(day())),
        ];

        let markdown = english.week_markdown(week, &days);

        assert!(
            markdown.starts_with("# Week 47 · 2026\n\n16 – 22 November\n\n"),
            "{markdown}"
        );
        assert!(markdown.contains("---\n\n# Wed 18\n"), "{markdown}");
        assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
        assert_eq!(markdown.matches("\n---\n").count(), 2, "{markdown}");
    }

    #[test]
    fn an_empty_week_says_so_in_both_languages() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);
        let week = IsoWeek::of(day());

        assert!(english
            .week_markdown(week, &[])
            .contains("_Nothing was recorded this week._"));
        assert!(spanish
            .week_markdown(week, &[])
            .contains("Semana 47 · 2026"));
        assert!(spanish
            .week_markdown(week, &[])
            .contains("_Esta semana no tiene nada registrado._"));
    }

    #[test]
    fn a_month_digest_uses_the_daily_template_for_each_day() {
        let english = text(Locale::En);
        let second = DayId::parse_iso("2026-11-02").expect("valid date");
        let days = vec![
            (second, DayReadModel::empty(second)),
            (day(), DayReadModel::empty(day())),
        ];

        let markdown = english.month_markdown(day(), &days);

        assert!(markdown.starts_with("# November 2026\n\n"), "{markdown}");
        assert!(markdown.contains("---\n\n# Mon 2\n"), "{markdown}");
        assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
        assert_eq!(markdown.matches("\n---\n").count(), 2, "{markdown}");
    }

    #[test]
    fn an_empty_month_says_so_in_both_languages() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);

        assert!(english
            .month_markdown(day(), &[])
            .starts_with("# November 2026\n"));
        assert!(english
            .month_markdown(day(), &[])
            .contains("_Nothing was recorded this month._"));
        assert!(spanish
            .month_markdown(day(), &[])
            .starts_with("# noviembre de 2026\n"));
        assert!(spanish
            .month_markdown(day(), &[])
            .contains("_Este mes no tiene nada registrado._"));
    }

    #[test]
    fn a_range_digest_uses_the_daily_template_for_each_day() {
        let english = text(Locale::En);
        let first = DayId::parse_iso("2026-11-18").expect("valid date");
        let days = vec![
            (first, DayReadModel::empty(first)),
            (day(), DayReadModel::empty(day())),
        ];

        let markdown = english.range_markdown(first, day(), &days);

        assert!(
            markdown.starts_with("# 18 November 2026 – 19 November 2026\n\n"),
            "{markdown}"
        );
        assert!(markdown.contains("---\n\n# Wed 18\n"), "{markdown}");
        assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
        assert_eq!(markdown.matches("\n---\n").count(), 2, "{markdown}");
    }

    #[test]
    fn an_empty_range_says_so_in_both_languages() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);
        let first = DayId::parse_iso("2026-11-18").expect("valid date");

        assert!(english
            .range_markdown(first, day(), &[])
            .starts_with("# 18 November 2026 – 19 November 2026\n"));
        assert!(english
            .range_markdown(first, day(), &[])
            .contains("_Nothing was recorded in this range._"));
        assert!(spanish
            .range_markdown(first, day(), &[])
            .starts_with("# 18 de noviembre de 2026 – 19 de noviembre de 2026\n"));
        assert!(spanish
            .range_markdown(first, day(), &[])
            .contains("_Este intervalo no tiene nada registrado._"));
    }

    #[test]
    fn notices_name_the_close_time_and_an_exhausted_buffer() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);
        let at = MinuteOfDay::from_clock(18, 5).expect("valid minute");

        assert_eq!(english.notice_closed(at), "The day closed at 18:05.");
        assert_eq!(english.notice_no_buffer(), "The day has no buffer left.");
        assert_eq!(spanish.notice_closed(at), "El día se cerró a las 18:05.");
        assert_eq!(spanish.notice_no_buffer(), "El día se quedó sin margen.");
    }

    #[test]
    fn task_lifecycle_copy_is_localized() {
        let english = text(Locale::En);
        let spanish = text(Locale::Es);

        assert_eq!(english.task_done("Write"), r#"Marked "Write" as done."#);
        assert_eq!(english.task_dropped("Read"), r#"Dropped "Read"."#);
        assert_eq!(spanish.task_done("Write"), "«Write» marcada como hecha.");
        assert_eq!(spanish.task_dropped("Read"), "«Read» descartada.");
    }

    #[test]
    fn empty_days_export_the_fixed_template() {
        let english = text(Locale::En);
        let markdown = day_markdown(&DayReadModel::empty(day()), &english);

        assert!(markdown.starts_with("# Thu 19\n"));
        assert!(markdown.contains("## Plan\n\n_No blocks planned._\n"));
        assert!(markdown.contains("## Actual\n\n_No time recorded._\n"));
        assert!(markdown.contains("- Buffer: 16h\n"));
    }
}
