//! Mapping from application read models to the UI view models.
//!
//! This is the only place that knows both sides. It formats dates, minutes and short
//! sentences, so the widgets stay free of product strings. User-visible copy comes from
//! [`Text`], which wraps the Fluent bundles and the configured guardian name.

use time::{Month, OffsetDateTime};
use verdant_app::{
    AppError, BlockReadModel, DayReadModel, DaySummary, ExportCopy, ExportSection,
    GuardianReadModel, ParseError, TaskReadModel, WeekReadModel,
};
use verdant_config::Config;
use verdant_domain::{
    BlockId, BlockState, DayId, Interval, IsoWeek, Lane as DomainLane, MinuteOfDay, Minutes, Stage,
    TaskId, MINUTES_PER_DAY,
};
use verdant_i18n::{system_locale, I18nError, Locale, Translations, Value};
use verdant_ui::chrome::{BufferView, KeystoneView};
use verdant_ui::day::{
    ActualEditorView, BacklogAction, BacklogActionView, BlockAction, BlockActionView,
    BlockEditorView, BlockKind, BlockView, CaptureView, DayView, DrawerItemView, DrawerPaneView,
    DrawerTab, DrawerView, EditorView, EstimateChoiceView, GuardianView, NewBlockView, PaletteView,
    PendingPlanView, PromotionView, ShiftDayView, ShortcutEntryView, ShortcutSheetView,
    ShutdownPolicy, ShutdownPolicyView, ShutdownView, ZoomView, DEFAULT_HOUR_HEIGHT,
    MAX_HOUR_HEIGHT, MIN_HOUR_HEIGHT,
};
use verdant_ui::garden::{DayInput, Weather};
use verdant_ui::onboarding::{OnboardingMessage, OnboardingStep, OnboardingView};
use verdant_ui::theme::Lane;
use verdant_ui::week::{
    DayView as WeekDayView, GuardianNoteView, LaneTotalView, WeekSummaryView, WeekView,
};

/// Estimates offered when an idea becomes a mission.
pub const PROMOTION_ESTIMATES: [u16; 6] = [15, 25, 45, 60, 90, 120];

/// UI-only state that lives beside the read models.
///
/// The application owns this while the user types or edits; [`day_view`] turns it into
/// finished rows and labels.
#[derive(Clone, Debug)]
pub struct DayUi {
    /// Text in the backlog capture input.
    pub capture: String,
    /// Idea currently being promoted.
    pub promotion: Option<PromotionDraft>,
    /// Open block form or inspector.
    pub editor: Option<EditorDraft>,
    /// Custom actual interval being edited in the inspector.
    pub actual: Option<ActualDraft>,
    /// Text in the shutdown note input.
    pub shutdown_note: String,
    /// How the shutdown panel resolves unfinished blocks.
    pub shutdown_policy: ShutdownPolicy,
    /// Whether the seeded-plan banner was dismissed for this visit.
    pub draft_hidden: bool,
    /// One finished error line, shown in the drawer.
    pub notice: Option<String>,
    /// Vertical zoom of the timeline, in pixels per hour.
    pub hour_height: f32,
    /// Whether the floating drawer is open in the narrow fallback.
    pub drawer_open: bool,
    /// Whether the keyboard shortcut sheet is open.
    pub shortcuts_open: bool,
    /// Whether the command palette is open.
    pub palette_open: bool,
    /// Text in the palette input.
    pub palette_input: String,
    /// Parse or use-case error shown under the palette.
    pub palette_error: Option<String>,
}

impl Default for DayUi {
    fn default() -> Self {
        Self {
            capture: String::new(),
            promotion: None,
            editor: None,
            actual: None,
            shutdown_note: String::new(),
            shutdown_policy: ShutdownPolicy::default(),
            draft_hidden: false,
            notice: None,
            hour_height: DEFAULT_HOUR_HEIGHT,
            drawer_open: false,
            shortcuts_open: false,
            palette_open: false,
            palette_input: String::new(),
            palette_error: None,
        }
    }
}

/// Draft answers owned by the first-run wizard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnboardingUi {
    /// Step currently shown.
    pub step: OnboardingStep,
    /// Window start, minutes since midnight.
    pub window_start: u16,
    /// Window end, minutes since midnight.
    pub window_end: u16,
    /// Keystone title draft.
    pub keystone: String,
    /// First-mission title draft.
    pub mission: String,
    /// Validation message from the last attempt.
    pub error: Option<String>,
}

impl Default for OnboardingUi {
    fn default() -> Self {
        Self {
            step: OnboardingStep::Window,
            window_start: verdant_domain::DEFAULT_WINDOW_START,
            window_end: verdant_domain::DEFAULT_WINDOW_END,
            keystone: String::new(),
            mission: String::new(),
            error: None,
        }
    }
}

/// The idea currently being promoted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromotionDraft {
    /// Task being promoted.
    pub task: TaskId,
    /// Chosen estimate in minutes.
    pub estimate: u16,
    /// Chosen lane.
    pub lane: DomainLane,
}

/// The open editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditorDraft {
    /// A new block form.
    New(NewBlockDraft),
    /// The inspector for an existing block.
    Existing(BlockId),
}

/// The actual interval being typed in the block inspector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActualDraft {
    /// Block being recorded.
    pub block: BlockId,
    /// Start, minutes since local midnight.
    pub start: u16,
    /// End, minutes since local midnight.
    pub end: u16,
}

/// Fields of the new-block form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewBlockDraft {
    /// Mission assigned to the block, when opened from the backlog.
    pub task: Option<TaskId>,
    /// Free-text title, ignored when a mission is assigned.
    pub title: String,
    /// Chosen lane.
    pub lane: DomainLane,
    /// Start in minutes since midnight.
    pub start: u16,
    /// Duration in minutes.
    pub duration: u16,
    /// Plan or actual.
    pub kind: BlockKind,
}

/// The localized copy and guardian name used to build view models.
///
/// One instance lives in the application state. Every visible string on the pages is
/// produced through it, so the widgets and the read models stay free of English.
pub struct Text {
    translations: Translations,
    guardian: String,
}

impl Text {
    /// Loads the locale named by the config and keeps its guardian name.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError`] when the embedded bundle cannot be parsed. The bundles ship
    /// with the binary, so this only follows a bad edit.
    pub fn new(config: &Config) -> Result<Self, I18nError> {
        let locale = Locale::resolve(config.language(), system_locale().as_deref());

        Self::with_locale(locale, config.guardian.name.clone())
    }

    /// Builds copy for an explicit locale and guardian name.
    ///
    /// This skips config and system-locale detection, which also makes tests deterministic.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError`] when the embedded bundle cannot be parsed.
    pub fn with_locale(locale: Locale, guardian: impl Into<String>) -> Result<Self, I18nError> {
        Ok(Self {
            translations: Translations::load(locale)?,
            guardian: guardian.into(),
        })
    }

    /// Returns the product name from the bundle.
    pub fn app_name(&self) -> String {
        self.translations.text("app-name")
    }

    /// Returns the configured guardian name.
    pub fn guardian(&self) -> &str {
        &self.guardian
    }

    /// Confirms where the Markdown export was written.
    pub fn export_saved(&self, path: &str) -> String {
        self.f("export-saved", &[("path", Value::Text(path))])
    }

    /// Explains why a Markdown export could not be written.
    pub fn export_failed(&self, reason: &str) -> String {
        self.f("export-failed", &[("reason", Value::Text(reason))])
    }

    pub(crate) fn t(&self, key: &str) -> String {
        self.translations.text(key)
    }

    pub(crate) fn f(&self, key: &str, args: &[(&str, Value<'_>)]) -> String {
        self.translations.format(key, args)
    }

    fn weekday(&self, index: usize) -> String {
        self.t(&format!("weekday-{index}"))
    }

    fn month_name(&self, month: Month) -> String {
        self.t(&format!("month-{}", month as u8))
    }

    fn lane_label(&self, lane: DomainLane) -> String {
        self.t(match lane {
            DomainLane::Focus => "lane-focus",
            DomainLane::Shallow => "lane-shallow",
            DomainLane::Rest => "lane-rest",
        })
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

    fn percent(&self, ratio: f32) -> String {
        let value = (ratio.clamp(0.0, 1.0) * 100.0).round() as u32;

        self.f("percent", &[("value", Value::Number(value))])
    }
}

impl ExportCopy for Text {
    fn day_title(&self, day: DayId) -> String {
        day_label(self, day)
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

    fn lane(&self, lane: DomainLane) -> String {
        self.lane_label(lane)
    }

    fn state(&self, state: BlockState) -> String {
        block_state_label(self, state)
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

/// Builds the first-run wizard.
pub fn onboarding_view(text: &Text, ui: &OnboardingUi) -> OnboardingView {
    let (title, body) = match ui.step {
        OnboardingStep::Window => (
            text.t("onboarding-window-title"),
            text.t("onboarding-window-body"),
        ),
        OnboardingStep::Keystone => (
            text.t("onboarding-keystone-title"),
            text.t("onboarding-keystone-body"),
        ),
        OnboardingStep::Mission => (
            text.t("onboarding-mission-title"),
            text.t("onboarding-mission-body"),
        ),
    };
    let primary = if ui.step == OnboardingStep::Mission {
        text.t("onboarding-finish")
    } else {
        text.t("onboarding-next")
    };
    let submit = if ui.step == OnboardingStep::Mission {
        OnboardingMessage::Finish
    } else {
        OnboardingMessage::Next
    };

    OnboardingView {
        brand: text.app_name(),
        step: ui.step,
        progress: text.f(
            "onboarding-progress",
            &[(
                "step",
                Value::Number(u32::try_from(ui.step.index() + 1).unwrap_or(1)),
            )],
        ),
        title,
        body,
        window_label: text.t("onboarding-window-label"),
        start_label: text.t("onboarding-start"),
        start_value: hhmm(ui.window_start),
        end_label: text.t("onboarding-end"),
        end_value: hhmm(ui.window_end),
        duration_label: text.f(
            "onboarding-duration",
            &[(
                "duration",
                Value::Text(&text.format_minutes(ui.window_end.saturating_sub(ui.window_start))),
            )],
        ),
        keystone_label: text.t("onboarding-keystone-label"),
        keystone_placeholder: text.t("onboarding-keystone-placeholder"),
        keystone_value: ui.keystone.clone(),
        keystone_hint: text.t("onboarding-keystone-hint"),
        mission_label: text.t("onboarding-mission-label"),
        mission_placeholder: text.t("onboarding-mission-placeholder"),
        mission_value: ui.mission.clone(),
        mission_hint: text.t("onboarding-mission-hint"),
        back: text.t("onboarding-back"),
        primary,
        error: ui.error.clone(),
        can_go_back: ui.step != OnboardingStep::Window,
        submit,
    }
}

/// Builds the weekly garden page.
pub fn week_view(
    text: &Text,
    week: &WeekReadModel,
    today: DayId,
    today_day: Option<&DayReadModel>,
    backlog: &[TaskReadModel],
    guardian: &GuardianReadModel,
    guardian_open: bool,
) -> WeekView {
    let dates: Vec<DayId> = week.days.iter().map(|day| day.date).collect();
    let today_index = dates.iter().position(|date| *date == today).unwrap_or(0);
    let monday = week.week.monday().unwrap_or(today);
    let lane_minutes = week.lane_minutes();
    let planned = week.planned_minutes();
    let capacity = u16::try_from(week.days.len()).unwrap_or(7) * 16 * 60;
    let buffer_minutes = capacity.saturating_sub(planned);
    let buffer_ratio = if capacity == 0 {
        0.0
    } else {
        (f32::from(buffer_minutes) / f32::from(capacity)).clamp(0.0, 1.0)
    };

    let keystone = today_day
        .and_then(|day| keystone_view(text, day, backlog))
        .or_else(|| {
            week.days
                .iter()
                .find_map(|day| day.keystone_title.clone())
                .map(|title| KeystoneView {
                    label: text.t("keystone-label"),
                    title,
                })
        });

    WeekView {
        brand: text.app_name(),
        title: text.f(
            "week-title",
            &[("number", Value::Number(u32::from(week.week.week)))],
        ),
        range: week_range(text, monday),
        days: std::array::from_fn(|index| {
            let day = &week.days[index];

            WeekDayView {
                label: text.weekday(index),
                date: day.date.date().day().to_string(),
                input: garden_input(day),
            }
        }),
        today: today_index,
        seed: verdant_domain::garden_seed(monday),
        buffer: BufferView {
            label: text.t("buffer-label"),
            value: text.percent(buffer_ratio),
            ratio: buffer_ratio,
        },
        keystone,
        summary: WeekSummaryView {
            title: text.t("week-summary-title"),
            lanes: [
                LaneTotalView {
                    label: text.t("lane-focus"),
                    value: text.format_minutes(lane_minutes[0]),
                },
                LaneTotalView {
                    label: text.t("lane-shallow"),
                    value: text.format_minutes(lane_minutes[1]),
                },
                LaneTotalView {
                    label: text.t("lane-rest"),
                    value: text.format_minutes(lane_minutes[2]),
                },
            ],
            note: Some(GuardianNoteView {
                name: text.guardian().to_owned(),
                text: week_note(text, week),
            }),
        },
        guardian: text.guardian().to_owned(),
        guardian_open,
        guardian_card: guardian_card(text, guardian),
        guardian_empty: text.t("guardian-empty"),
        guardian_close: text.t("guardian-close"),
        day_tab: text.t("day-tab"),
        garden_tab: text.t("garden-tab"),
        legend: [
            text.t("lane-focus"),
            text.t("lane-shallow"),
            text.t("lane-rest"),
        ],
        hint: text.t("week-hint"),
    }
}

/// Read models and transient state a day page needs beyond its own day.
pub struct DayData<'a> {
    /// The day shown as "today".
    pub today: DayId,
    /// Current instant, used for the now-line and shutdown copy.
    pub now: OffsetDateTime,
    /// Open tasks for the backlog drawer.
    pub backlog: &'a [TaskReadModel],
    /// Guardian state for the selected day.
    pub guardian: &'a GuardianReadModel,
    /// Transient drafts owned by the composition root.
    pub ui: &'a DayUi,
}

/// Builds the day timeline and its drawer.
pub fn day_view(text: &Text, day: &DayReadModel, tab: DrawerTab, data: DayData<'_>) -> DayView {
    let DayData {
        today,
        now,
        backlog,
        guardian,
        ui,
    } = data;
    let week = IsoWeek::of(day.date);
    let plan = day
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(source, block)| {
            block
                .planned
                .filter(|_| block.state != BlockState::Dropped)
                .map(|interval| (source, block, interval))
        })
        .map(|(source, block, interval)| {
            let finished = matches!(
                block.state,
                BlockState::Done | BlockState::Dropped | BlockState::Moved
            );
            let draggable = !day.is_closed() && !finished;

            block_view(text, block, interval, false, source, draggable)
        })
        .collect();
    let actual = day
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(source, block)| block.actual.map(|interval| (source, block, interval)))
        .map(|(source, block, interval)| block_view(text, block, interval, true, source, false))
        .collect();

    DayView {
        brand: text.app_name(),
        title: day_label(text, day.date),
        subtitle: text.f(
            "day-subtitle",
            &[
                (
                    "month",
                    Value::Text(&text.month_name(day.date.date().month())),
                ),
                ("week", Value::Number(u32::from(week.week))),
            ],
        ),
        plan_label: text.t("day-plan-label"),
        plan_hint: text.t("day-plan-hint"),
        actual_label: text.t("day-actual-label"),
        actual_hint: text.t("day-actual-hint"),
        zoom: ZoomView {
            label: text.f(
                "day-zoom-level",
                &[(
                    "percent",
                    Value::Number((ui.hour_height / DEFAULT_HOUR_HEIGHT * 100.0).round() as u32),
                )],
            ),
            can_zoom_in: ui.hour_height < MAX_HOUR_HEIGHT,
            can_zoom_out: ui.hour_height > MIN_HOUR_HEIGHT,
        },
        axis: (0..=24).map(|hour| format!("{hour:02}:00")).collect(),
        plan,
        actual,
        now_line: (day.date == today).then(|| minute_of(now)),
        keystone: keystone_view(text, day, backlog),
        buffer: BufferView {
            label: text.t("buffer-label"),
            value: text.percent(day.buffer_ratio()),
            ratio: day.buffer_ratio(),
        },
        guardian: text.guardian().to_owned(),
        day_tab: text.t("day-tab"),
        garden_tab: text.t("garden-tab"),
        drawer: DrawerView {
            tabs: [
                text.t("drawer-backlog"),
                text.t("drawer-shutdown"),
                text.t("drawer-guardian"),
            ],
            active: tab,
            pane: drawer_pane(text, tab, Some(day), backlog, guardian, ui),
            hint: drawer_hint(text, tab),
            close: text.t("day-drawer-close"),
        },
        drawer_open: ui.drawer_open,
        promotion: promotion_view(text, ui.promotion, backlog),
        editor: editor_view(text, day, backlog, ui),
        shutdown: (!day.is_closed()).then(|| shutdown_view(text, day, ui)),
        guardian_card: guardian_card(text, guardian),
        shortcuts: ui.shortcuts_open.then(|| shortcut_sheet_view(text)),
        palette: ui.palette_open.then(|| palette_view(text, ui)),
        pending_plan: (day.is_draft() && !ui.draft_hidden).then(|| PendingPlanView {
            message: text.t("draft-pending"),
            confirm: text.t("draft-confirm"),
            edit: text.t("draft-edit"),
        }),
        notice: ui.notice.clone(),
    }
}

fn drawer_pane(
    text: &Text,
    tab: DrawerTab,
    day: Option<&DayReadModel>,
    backlog: &[TaskReadModel],
    guardian: &GuardianReadModel,
    ui: &DayUi,
) -> DrawerPaneView {
    match tab {
        DrawerTab::Backlog => DrawerPaneView {
            items: backlog
                .iter()
                .enumerate()
                .take(6)
                .map(|(source, task)| drawer_item(text, source, task, day))
                .collect(),
            message: String::new(),
            action: None,
            capture: Some(CaptureView {
                placeholder: text.t("drawer-capture-placeholder"),
                value: ui.capture.clone(),
                action: text.t("drawer-capture-add"),
            }),
            shift: shift_day_view(text, day),
            secondary_action: day
                .is_none_or(|day| !day.is_closed())
                .then(|| text.t("drawer-new-block")),
        },
        DrawerTab::Shutdown => match day {
            Some(day) if day.is_closed() => DrawerPaneView {
                items: Vec::new(),
                message: text.t("drawer-shutdown-closed"),
                action: None,
                capture: None,
                shift: None,
                secondary_action: None,
            },
            _ => DrawerPaneView {
                items: Vec::new(),
                message: String::new(),
                action: None,
                capture: None,
                shift: None,
                secondary_action: None,
            },
        },
        DrawerTab::Guardian => DrawerPaneView {
            items: Vec::new(),
            message: if guardian.suggestion.is_some() {
                String::new()
            } else {
                text.t("guardian-empty")
            },
            action: None,
            capture: None,
            shift: None,
            secondary_action: None,
        },
    }
}

/// Builds the bulk shift controls when the day still has unstarted planned blocks.
fn shift_day_view(text: &Text, day: Option<&DayReadModel>) -> Option<ShiftDayView> {
    let day = day.filter(|day| !day.is_closed())?;
    let shiftable: Vec<_> = day
        .blocks
        .iter()
        .filter(|block| block.state == BlockState::Planned && block.started_at.is_none())
        .filter_map(|block| block.planned)
        .collect();

    if shiftable.is_empty() {
        return None;
    }

    let step = verdant_ui::day::SNAP_MINUTES;

    Some(ShiftDayView {
        label: text.t("day-shift-label"),
        earlier: text.t("day-shift-earlier"),
        later: text.t("day-shift-later"),
        can_earlier: shiftable
            .iter()
            .all(|interval| interval.start().minutes() >= step),
        can_later: shiftable
            .iter()
            .all(|interval| interval.end().minutes() <= MINUTES_PER_DAY - step),
    })
}

/// Builds the command palette from the localized copy and the current draft.
fn palette_view(text: &Text, ui: &DayUi) -> PaletteView {
    PaletteView {
        heading: text.t("palette-heading"),
        hint: text.t("palette-hint"),
        placeholder: text.t("palette-placeholder"),
        value: ui.palette_input.clone(),
        action: text.t("palette-action"),
        error: ui.palette_error.clone(),
        close: text.t("palette-close"),
    }
}

/// Translates a palette parse error into one calm line.
pub fn parse_error_text(text: &Text, error: ParseError) -> String {
    let key = match error {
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
    };

    text.t(key)
}

/// Builds the keyboard shortcut sheet from the localized copy.
fn shortcut_sheet_view(text: &Text) -> ShortcutSheetView {
    let rows = [
        ("?", "shortcuts-sheet"),
        ("/", "shortcuts-palette"),
        ("n", "shortcuts-new-block"),
        ("b", "shortcuts-backlog"),
        ("s", "shortcuts-shutdown"),
        ("g", "shortcuts-guardian"),
        ("+ / −", "shortcuts-zoom"),
        ("0", "shortcuts-zoom-reset"),
        ("Esc", "shortcuts-escape"),
        ("Tab", "shortcuts-tab"),
        ("↑ / ↓", "shortcuts-nudge"),
    ];

    ShortcutSheetView {
        heading: text.t("shortcuts-heading"),
        hint: text.t("shortcuts-hint"),
        entries: rows
            .iter()
            .map(|(keys, label)| ShortcutEntryView {
                keys: (*keys).to_owned(),
                label: text.t(label),
            })
            .collect(),
        close: text.t("shortcuts-close"),
    }
}

fn guardian_card(text: &Text, guardian: &GuardianReadModel) -> Option<GuardianView> {
    let suggestion = guardian.suggestion.as_ref()?;

    Some(GuardianView {
        heading: text.t("guardian-card-title"),
        message: text.t(&suggestion.rationale_key),
        accept: text.t("guardian-accept"),
        dismiss: text.t("guardian-dismiss"),
        mute: text.t("guardian-mute"),
    })
}

fn shutdown_view(text: &Text, day: &DayReadModel, ui: &DayUi) -> ShutdownView {
    let unfinished = day.unfinished_count();
    let summary = match unfinished {
        0 => text.t("shutdown-summary-none"),
        1 => text.t("shutdown-summary-one"),
        count => text.f(
            "shutdown-summary-many",
            &[(
                "count",
                Value::Number(u32::try_from(count).unwrap_or(u32::MAX)),
            )],
        ),
    };

    ShutdownView {
        heading: text.t("shutdown-title"),
        summary,
        note_label: text.t("shutdown-note-label"),
        note_placeholder: text.t("shutdown-note-placeholder"),
        note: ui.shutdown_note.clone(),
        policies: ShutdownPolicy::ALL
            .iter()
            .map(|policy| ShutdownPolicyView {
                policy: *policy,
                label: text.t(shutdown_policy_key(*policy)),
                selected: *policy == ui.shutdown_policy,
            })
            .collect(),
        action: text.t("drawer-shutdown-action"),
    }
}

fn shutdown_policy_key(policy: ShutdownPolicy) -> &'static str {
    match policy {
        ShutdownPolicy::MoveToTomorrow => "shutdown-policy-move",
        ShutdownPolicy::Drop => "shutdown-policy-drop",
        ShutdownPolicy::Keep => "shutdown-policy-keep",
    }
}

/// Returns the small hint pinned to the bottom of a drawer pane.
pub fn drawer_hint(text: &Text, tab: DrawerTab) -> String {
    match tab {
        DrawerTab::Backlog => text.t("drawer-backlog-hint"),
        DrawerTab::Shutdown => text.t("drawer-shutdown-hint"),
        DrawerTab::Guardian => text.f(
            "drawer-guardian-hint",
            &[("name", Value::Text(text.guardian()))],
        ),
    }
}

/// Returns the localized line for an application error.
pub fn error_text(text: &Text, error: &AppError) -> String {
    let key = match error {
        AppError::Overlap => "error-overlap",
        AppError::InvalidInterval => "error-invalid-interval",
        AppError::DayClosed => "error-day-closed",
        AppError::TaskNotFound => "error-task-not-found",
        AppError::TaskNotMission => "error-task-not-mission",
        AppError::TaskNotIdea => "error-task-not-idea",
        AppError::DayNotFound => "error-day-not-found",
        AppError::BlockNotFound => "error-block-not-found",
        AppError::SuggestionNotFound => "error-suggestion-not-found",
        AppError::BlockNotStarted => "error-block-not-started",
        AppError::BlockFinished => "error-block-finished",
        AppError::EmptyTitle => "error-empty-title",
        AppError::InvalidEstimate => "error-invalid-estimate",
        AppError::InvalidWindow => "error-invalid-window",
        AppError::Store(_) => "error-store",
    };

    text.t(key)
}

fn block_view(
    text: &Text,
    block: &BlockReadModel,
    interval: Interval,
    actual: bool,
    source: usize,
    draggable: bool,
) -> BlockView {
    BlockView {
        source,
        title: block
            .title
            .clone()
            .unwrap_or_else(|| text.t("block-untitled")),
        lane: ui_lane(block.lane),
        start: interval.start().minutes(),
        end: interval.end().minutes(),
        time: interval.label(),
        keystone: block.keystone,
        unplanned: actual && block.unplanned,
        draggable,
    }
}

fn drawer_item(
    text: &Text,
    source: usize,
    task: &TaskReadModel,
    day: Option<&DayReadModel>,
) -> DrawerItemView {
    let meta = match (task.stage, task.estimate, task.lane_hint) {
        (Stage::Mission, Some(estimate), Some(lane)) => text.f(
            "task-meta-mission",
            &[
                ("duration", Value::Text(&text.format_minutes(estimate.0))),
                ("lane", Value::Text(&text.lane_label(lane))),
            ],
        ),
        (Stage::Mission, Some(estimate), None) => text.f(
            "task-meta-mission-no-lane",
            &[("duration", Value::Text(&text.format_minutes(estimate.0)))],
        ),
        _ => text.t("task-meta-idea"),
    };
    let keystone = day.is_some_and(|day| task.keystone_day == Some(day.date));
    let open = day.is_none_or(|day| !day.is_closed());
    let mut actions = Vec::new();

    match task.stage {
        Stage::Idea => actions.push(BacklogActionView {
            action: BacklogAction::Promote,
            label: text.t("backlog-promote"),
        }),
        Stage::Mission => {
            if open {
                actions.push(BacklogActionView {
                    action: BacklogAction::Plan,
                    label: text.t("backlog-plan"),
                });

                if !keystone {
                    actions.push(BacklogActionView {
                        action: BacklogAction::Keystone,
                        label: text.t("backlog-keystone"),
                    });
                }
            }

            actions.push(BacklogActionView {
                action: BacklogAction::Done,
                label: text.t("backlog-done"),
            });
        }
    }

    actions.push(BacklogActionView {
        action: BacklogAction::Drop,
        label: text.t("backlog-drop"),
    });

    DrawerItemView {
        source,
        title: task.title.clone(),
        meta,
        lane: task.lane_hint.map(ui_lane),
        keystone,
        actions,
    }
}

fn promotion_view(
    text: &Text,
    draft: Option<PromotionDraft>,
    backlog: &[TaskReadModel],
) -> Option<PromotionView> {
    let draft = draft?;
    let task = backlog.iter().find(|task| task.id == draft.task)?;

    Some(PromotionView {
        heading: text.t("promotion-title"),
        title: task.title.clone(),
        estimates: PROMOTION_ESTIMATES
            .iter()
            .map(|minutes| EstimateChoiceView {
                minutes: *minutes,
                label: text.format_minutes(*minutes),
                selected: *minutes == draft.estimate,
            })
            .collect(),
        lanes: [
            text.t("lane-focus"),
            text.t("lane-shallow"),
            text.t("lane-rest"),
        ],
        lane: ui_lane(draft.lane),
        action: text.t("promotion-confirm"),
        cancel: text.t("promotion-cancel"),
    })
}

fn editor_view(
    text: &Text,
    day: &DayReadModel,
    backlog: &[TaskReadModel],
    ui: &DayUi,
) -> Option<EditorView> {
    match ui.editor.as_ref()? {
        EditorDraft::New(draft) => Some(EditorView::New(Box::new(new_block_view(
            text, backlog, draft,
        )))),
        EditorDraft::Existing(id) => day
            .blocks
            .iter()
            .find(|block| block.id == *id)
            .map(|block| {
                EditorView::Existing(Box::new(block_editor_view(text, day, block, ui.actual)))
            }),
    }
}

fn new_block_view(text: &Text, backlog: &[TaskReadModel], draft: &NewBlockDraft) -> NewBlockView {
    let task_title = draft.task.and_then(|id| {
        backlog
            .iter()
            .find(|task| task.id == id)
            .map(|task| task.title.clone())
    });

    NewBlockView {
        heading: text.t("editor-new-title"),
        task_title,
        title: draft.title.clone(),
        title_placeholder: text.t("editor-title-placeholder"),
        editable_title: draft.task.is_none(),
        lanes: [
            text.t("lane-focus"),
            text.t("lane-shallow"),
            text.t("lane-rest"),
        ],
        lane: ui_lane(draft.lane),
        start_label: text.t("editor-start-label"),
        start: hhmm(draft.start),
        duration_label: text.t("editor-duration-label"),
        duration: text.format_minutes(draft.duration),
        kind: draft.kind,
        plan_label: text.t("block-kind-plan"),
        actual_label: text.t("block-kind-actual"),
        primary: text.t(match draft.kind {
            BlockKind::Planned => "editor-save-plan",
            BlockKind::Actual => "editor-save-actual",
        }),
        cancel: text.t("editor-cancel"),
    }
}

fn block_editor_view(
    text: &Text,
    day: &DayReadModel,
    block: &BlockReadModel,
    actual: Option<ActualDraft>,
) -> BlockEditorView {
    let title = block
        .title
        .clone()
        .unwrap_or_else(|| text.t("block-untitled"));
    let interval = block.planned.or(block.actual);
    let time = interval.map(Interval::label).unwrap_or_default();
    let state = if block.state == BlockState::Active && block.actual.is_some() {
        text.t("block-state-recorded")
    } else {
        block_state_label(text, block.state)
    };
    let meta = text.f(
        "block-meta",
        &[
            ("time", Value::Text(&time)),
            ("lane", Value::Text(&text.lane_label(block.lane))),
            ("state", Value::Text(&state)),
        ],
    );
    let mut actions = Vec::new();
    let finished = matches!(
        block.state,
        BlockState::Done | BlockState::Dropped | BlockState::Moved
    );

    if !finished && !day.is_closed() {
        if block.state == BlockState::Planned && block.started_at.is_none() {
            actions.push(action(
                text,
                BlockAction::StartNow,
                "block-start-now",
                false,
            ));
        }

        if block.started_at.is_some() && block.actual.is_none() {
            actions.push(action(text, BlockAction::StopNow, "block-stop-now", false));
        }

        if let Some(planned) = block.planned.filter(|_| block.started_at.is_none()) {
            let start = planned.start().minutes();
            let end = planned.end().minutes();

            if start >= verdant_ui::day::SNAP_MINUTES {
                actions.push(action(
                    text,
                    BlockAction::MoveEarlier,
                    "block-move-earlier",
                    false,
                ));
            }

            if end <= verdant_domain::MINUTES_PER_DAY - verdant_ui::day::SNAP_MINUTES {
                actions.push(action(
                    text,
                    BlockAction::MoveLater,
                    "block-move-later",
                    false,
                ));
                actions.push(action(text, BlockAction::Longer, "block-longer", false));
            }

            if end - start > verdant_ui::day::SNAP_MINUTES {
                actions.push(action(text, BlockAction::Shorter, "block-shorter", false));
            }
        }

        actions.push(action(text, BlockAction::MarkDone, "block-mark-done", true));
        actions.push(action(text, BlockAction::Drop, "block-drop", false));
    }

    let actual = if finished || day.is_closed() {
        None
    } else {
        actual
            .filter(|draft| draft.block == block.id)
            .map(|draft| (draft.start, draft.end))
            .or_else(|| {
                block
                    .actual
                    .or(block.planned)
                    .map(|interval| (interval.start().minutes(), interval.end().minutes()))
            })
            .map(|(start, end)| ActualEditorView {
                label: text.t("editor-actual-label"),
                start_label: text.t("editor-start-label"),
                end_label: text.t("editor-end-label"),
                start: hhmm(start),
                end: hhmm(end),
                action: text.t(if block.actual.is_some() {
                    "editor-update-actual"
                } else {
                    "editor-record-actual"
                }),
            })
    };

    BlockEditorView {
        heading: text.t("editor-edit-title"),
        title,
        meta,
        actual,
        actions,
        back: text.t("editor-back"),
    }
}

fn action(text: &Text, value: BlockAction, key: &str, primary: bool) -> BlockActionView {
    BlockActionView {
        action: value,
        label: text.t(key),
        primary,
    }
}

fn block_state_label(text: &Text, state: BlockState) -> String {
    text.t(match state {
        BlockState::Planned => "block-state-planned",
        BlockState::Active => "block-state-active",
        BlockState::Done => "block-state-done",
        BlockState::Dropped => "block-state-dropped",
        BlockState::Moved => "block-state-moved",
    })
}

fn keystone_view(
    text: &Text,
    day: &DayReadModel,
    backlog: &[TaskReadModel],
) -> Option<KeystoneView> {
    let id = day.keystone?;
    let title = day
        .keystone_title
        .clone()
        .or_else(|| {
            backlog
                .iter()
                .find(|task| task.id == id)
                .map(|task| task.title.clone())
        })
        .unwrap_or_else(|| text.t("keystone-fallback"));

    Some(KeystoneView {
        label: text.t("keystone-label"),
        title,
    })
}

fn garden_input(day: &DaySummary) -> DayInput {
    let completions = day.done.map(|count| u8::try_from(count).unwrap_or(u8::MAX));

    DayInput::new(completions, day.has_keystone, weather(day))
}

fn weather(day: &DaySummary) -> Weather {
    let actual = day.actual_minutes.iter().sum::<u16>();

    if actual == 0 && !day.has_plan {
        Weather::Dusk
    } else if day.closed {
        Weather::Sunny
    } else if day.unplanned_minutes > 0 || (day.actual_minutes[0] == 0 && day.has_plan) {
        Weather::Cloudy
    } else {
        Weather::Sunny
    }
}

fn week_note(text: &Text, week: &WeekReadModel) -> String {
    let kept = week
        .days
        .iter()
        .filter(|day| day.has_keystone && day.keystone_done)
        .count();
    let closed = week.days.iter().filter(|day| day.closed).count();
    let kept = u32::try_from(kept).unwrap_or(u32::MAX);
    let closed = u32::try_from(closed).unwrap_or(u32::MAX);

    match (kept, closed) {
        (0, 0) => text.t("week-kept-none"),
        (1, 0) => text.t("week-kept-one"),
        (count, 0) => text.f("week-kept-many", &[("count", Value::Number(count))]),
        (kept, closed) => text.f(
            "week-kept-and-closed",
            &[
                ("kept", Value::Number(kept)),
                ("closed", Value::Number(closed)),
            ],
        ),
    }
}

fn day_label(text: &Text, day: DayId) -> String {
    let weekday = text.weekday(usize::from(day.date().weekday().number_days_from_monday()));

    text.f(
        "day-title",
        &[
            ("weekday", Value::Text(&weekday)),
            ("day", Value::Number(u32::from(day.date().day()))),
        ],
    )
}

fn week_range(text: &Text, monday: DayId) -> String {
    let sunday = monday
        .date()
        .checked_add(time::Duration::days(6))
        .unwrap_or(monday.date());
    let sunday = DayId::new(sunday);
    let start = u32::from(monday.date().day());
    let end = u32::from(sunday.date().day());

    if monday.date().month() == sunday.date().month() {
        let month = text.month_name(monday.date().month());

        text.f(
            "week-range-same-month",
            &[
                ("start", Value::Number(start)),
                ("end", Value::Number(end)),
                ("month", Value::Text(&month)),
            ],
        )
    } else {
        let start_month = text.month_name(monday.date().month());
        let end_month = text.month_name(sunday.date().month());

        text.f(
            "week-range-two-months",
            &[
                ("startDay", Value::Number(start)),
                ("startMonth", Value::Text(&start_month)),
                ("endDay", Value::Number(end)),
                ("endMonth", Value::Text(&end_month)),
            ],
        )
    }
}

fn minute_of(now: OffsetDateTime) -> u16 {
    u16::from(now.hour()) * 60 + u16::from(now.minute())
}

fn hhmm(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn ui_lane(lane: DomainLane) -> Lane {
    match lane {
        DomainLane::Focus => Lane::Focus,
        DomainLane::Shallow => Lane::Shallow,
        DomainLane::Rest => Lane::Rest,
    }
}

/// Returns an empty day read model, used before a day has events.
pub fn empty_day(date: DayId) -> DayReadModel {
    DayReadModel::empty(date)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> Text {
        Text::with_locale(Locale::En, "Hortelado").expect("english bundle")
    }

    #[test]
    fn the_wizard_walks_through_its_three_steps() {
        let text = english();
        let mut ui = OnboardingUi::default();

        let view = onboarding_view(&text, &ui);

        assert_eq!(ui.step, OnboardingStep::Window);
        assert_eq!(view.progress, "Step 1 of 3");
        assert_eq!(view.title, "When does your day begin?");
        assert_eq!(view.start_value, "07:00");
        assert_eq!(view.end_value, "23:00");
        assert_eq!(view.duration_label, "16h available");
        assert_eq!(view.primary, "Continue");
        assert_eq!(view.submit, OnboardingMessage::Next);
        assert!(!view.can_go_back);

        ui.step = OnboardingStep::Keystone;
        ui.keystone = "Write the proposal".to_owned();
        let view = onboarding_view(&text, &ui);

        assert_eq!(view.progress, "Step 2 of 3");
        assert_eq!(view.keystone_value, "Write the proposal");
        assert_eq!(view.title, "Choose one keystone");
        assert!(view.can_go_back);

        ui.step = OnboardingStep::Mission;
        let view = onboarding_view(&text, &ui);

        assert_eq!(view.progress, "Step 3 of 3");
        assert_eq!(view.title, "Plant a first mission");
        assert_eq!(view.primary, "Start the day");
        assert_eq!(view.submit, OnboardingMessage::Finish);
    }

    #[test]
    fn the_wizard_carries_a_validation_message() {
        let text = english();
        let ui = OnboardingUi {
            error: Some("Give the keystone a name before continuing.".to_owned()),
            ..OnboardingUi::default()
        };

        assert_eq!(
            onboarding_view(&text, &ui).error.as_deref(),
            Some("Give the keystone a name before continuing.")
        );
    }

    #[test]
    fn the_wizard_speaks_spanish_when_configured() {
        let text = Text::with_locale(Locale::Es, "Hortelado").expect("spanish bundle");
        let view = onboarding_view(&text, &OnboardingUi::default());

        assert_eq!(view.progress, "Paso 1 de 3");
        assert_eq!(view.title, "¿Cuándo empieza tu día?");
        assert_eq!(view.primary, "Continuar");
        assert_eq!(view.back, "Atrás");
    }

    #[test]
    fn minutes_are_formatted_for_the_drawer() {
        let text = english();

        assert_eq!(text.format_minutes(0), "0");
        assert_eq!(text.format_minutes(25), "25m");
        assert_eq!(text.format_minutes(60), "1h");
        assert_eq!(text.format_minutes(90), "1h 30m");
    }

    #[test]
    fn week_range_stays_inside_one_month_when_it_can() {
        let monday = DayId::parse_iso("2026-11-16").expect("date");

        assert_eq!(week_range(&english(), monday), "16 – 22 November");
    }

    #[test]
    fn week_range_crosses_months_with_both_names() {
        let monday = DayId::parse_iso("2026-11-30").expect("date");

        assert_eq!(week_range(&english(), monday), "30 November – 6 December");
    }

    #[test]
    fn text_reads_language_and_guardian_from_config() {
        let mut config = Config::default();
        config.ui.language = "es".to_owned();
        config.guardian.name = "Jardinero".to_owned();

        let text = Text::new(&config).expect("config bundle");

        assert_eq!(text.guardian(), "Jardinero");
        assert_eq!(text.app_name(), "Verdant");
        assert_eq!(text.t("garden-tab"), "Jardín");
    }

    #[test]
    fn guardian_name_comes_from_the_text_bundle() {
        let text = Text::with_locale(Locale::Es, "Jardinero").expect("spanish bundle");

        assert_eq!(text.guardian(), "Jardinero");
        assert_eq!(
            drawer_hint(&text, DrawerTab::Guardian),
            "Jardinero habla solo cuando se lo pides."
        );
    }

    #[test]
    fn application_errors_map_to_localized_lines() {
        let text = english();

        assert_eq!(
            error_text(&text, &AppError::Overlap),
            "That block overlaps another one."
        );
        assert_eq!(
            error_text(&text, &AppError::DayClosed),
            "The day is closed."
        );
    }

    fn task(stage: Stage, estimate: Option<u16>, lane: Option<DomainLane>) -> TaskReadModel {
        TaskReadModel {
            id: TaskId::now(),
            title: "Write the brief".to_owned(),
            stage,
            estimate: estimate.map(verdant_domain::Minutes),
            lane_hint: lane,
            keystone_day: None,
            status: verdant_domain::TaskStatus::Open,
        }
    }

    #[test]
    fn backlog_rows_offer_the_actions_that_fit_their_stage() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let idea = task(Stage::Idea, None, None);
        let mission = task(Stage::Mission, Some(25), Some(DomainLane::Shallow));
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[idea, mission],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );
        let items = &view.drawer.pane.items;

        assert_eq!(items[0].actions.len(), 2);
        assert_eq!(items[0].actions[0].action, BacklogAction::Promote);
        assert_eq!(items[0].actions[1].action, BacklogAction::Drop);
        assert_eq!(items[0].meta, "No estimate · Idea");
        assert_eq!(items[1].meta, "25m · Shallow");
        assert_eq!(
            items[1]
                .actions
                .iter()
                .map(|action| action.action)
                .collect::<Vec<_>>(),
            vec![
                BacklogAction::Plan,
                BacklogAction::Keystone,
                BacklogAction::Done,
                BacklogAction::Drop,
            ]
        );
    }

    #[test]
    fn a_closed_day_keeps_backlog_actions_but_drops_planning() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let mut day = empty_day(date);
        day.shutdown = Some(verdant_domain::Shutdown {
            at: verdant_domain::MinuteOfDay::MIDNIGHT,
            note: None,
        });
        let idea = task(Stage::Idea, None, None);
        let mission = task(Stage::Mission, Some(45), Some(DomainLane::Focus));
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[idea, mission],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );
        let items = &view.drawer.pane.items;

        assert_eq!(items[0].actions.len(), 2);
        assert_eq!(
            items[1]
                .actions
                .iter()
                .map(|action| action.action)
                .collect::<Vec<_>>(),
            vec![BacklogAction::Done, BacklogAction::Drop]
        );
        assert!(view.drawer.pane.secondary_action.is_none());
    }

    #[test]
    fn a_new_block_form_resolves_the_mission_and_the_labels() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let mission = task(Stage::Mission, Some(45), Some(DomainLane::Focus));
        let task_id = mission.id;
        let ui = DayUi {
            editor: Some(EditorDraft::New(NewBlockDraft {
                task: Some(task_id),
                title: String::new(),
                lane: DomainLane::Focus,
                start: 540,
                duration: 45,
                kind: BlockKind::Planned,
            })),
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[mission],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let Some(EditorView::New(editor)) = view.editor else {
            panic!("expected a new block form");
        };

        assert_eq!(editor.task_title.as_deref(), Some("Write the brief"));
        assert_eq!(editor.heading, "New block");
        assert_eq!(editor.start_label, "Start");
        assert_eq!(editor.start, "09:00");
        assert_eq!(editor.duration_label, "Duration");
        assert_eq!(editor.duration, "45m");
        assert_eq!(editor.primary, "Plan block");
    }

    #[test]
    fn the_inspector_offers_only_the_moves_that_fit_the_day() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let block = BlockId::now();
        let interval = Interval::from_minutes(540, 630).expect("interval");
        let mut day = empty_day(date);
        day.blocks.push(BlockReadModel {
            id: block,
            title: Some("Write the brief".to_owned()),
            note: None,
            planned: Some(interval),
            actual: None,
            started_at: None,
            lane: DomainLane::Focus,
            task: None,
            state: BlockState::Planned,
            keystone: false,
            unplanned: false,
        });
        let ui = DayUi {
            editor: Some(EditorDraft::Existing(block)),
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let Some(EditorView::Existing(editor)) = view.editor else {
            panic!("expected the block inspector");
        };
        let actions: Vec<BlockAction> = editor.actions.iter().map(|action| action.action).collect();
        let actual = editor.actual.expect("actual interval form");

        assert_eq!(editor.meta, "09:00 – 10:30 · Focus · Planned");
        assert_eq!(actual.label, "Actual interval");
        assert_eq!(actual.start, "09:00");
        assert_eq!(actual.end, "10:30");
        assert_eq!(actual.action, "Record actual");
        assert_eq!(
            actions,
            vec![
                BlockAction::StartNow,
                BlockAction::MoveEarlier,
                BlockAction::MoveLater,
                BlockAction::Longer,
                BlockAction::Shorter,
                BlockAction::MarkDone,
                BlockAction::Drop,
            ]
        );
    }

    #[test]
    fn the_inspector_prefers_the_custom_actual_draft() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let block = BlockId::now();
        let mut day = empty_day(date);
        day.blocks.push(BlockReadModel {
            id: block,
            title: Some("Write the brief".to_owned()),
            note: None,
            planned: Some(Interval::from_minutes(540, 630).expect("interval")),
            actual: Some(Interval::from_minutes(540, 630).expect("interval")),
            started_at: None,
            lane: DomainLane::Focus,
            task: None,
            state: BlockState::Active,
            keystone: false,
            unplanned: false,
        });
        let ui = DayUi {
            editor: Some(EditorDraft::Existing(block)),
            actual: Some(ActualDraft {
                block,
                start: 545,
                end: 625,
            }),
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let Some(EditorView::Existing(editor)) = view.editor else {
            panic!("expected the block inspector");
        };
        let actual = editor.actual.expect("actual interval form");

        assert_eq!(actual.start, "09:05");
        assert_eq!(actual.end, "10:25");
        assert_eq!(actual.action, "Update actual");
    }

    #[test]
    fn the_backlog_offers_a_bulk_shift_when_planned_blocks_remain() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let mut day = empty_day(date);
        day.blocks.push(BlockReadModel {
            id: BlockId::now(),
            title: Some("Write the brief".to_owned()),
            note: None,
            planned: Some(Interval::from_minutes(540, 630).expect("interval")),
            actual: None,
            started_at: None,
            lane: DomainLane::Focus,
            task: None,
            state: BlockState::Planned,
            keystone: false,
            unplanned: false,
        });
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );
        let shift = view.drawer.pane.shift.expect("bulk shift controls");

        assert_eq!(shift.label, "Shift the plan");
        assert_eq!(shift.earlier, "15 min earlier");
        assert_eq!(shift.later, "15 min later");
        assert!(shift.can_earlier);
        assert!(shift.can_later);
    }

    #[test]
    fn the_shutdown_panel_counts_unfinished_blocks_and_marks_the_policy() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let mut day = empty_day(date);
        day.blocks.push(BlockReadModel {
            id: BlockId::now(),
            title: Some("Write the brief".to_owned()),
            note: None,
            planned: Some(Interval::from_minutes(540, 630).expect("interval")),
            actual: None,
            started_at: None,
            lane: DomainLane::Focus,
            task: None,
            state: BlockState::Planned,
            keystone: false,
            unplanned: false,
        });
        day.blocks.push(BlockReadModel {
            id: BlockId::now(),
            title: Some("Walk".to_owned()),
            note: None,
            planned: Some(Interval::from_minutes(780, 810).expect("interval")),
            actual: None,
            started_at: None,
            lane: DomainLane::Rest,
            task: None,
            state: BlockState::Done,
            keystone: false,
            unplanned: false,
        });
        let ui = DayUi {
            shutdown_note: "Carry on".to_owned(),
            shutdown_policy: ShutdownPolicy::Drop,
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Shutdown,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let panel = view.shutdown.expect("shutdown panel");

        assert_eq!(panel.heading, "Close the day");
        assert_eq!(panel.summary, "One block was left unfinished.");
        assert_eq!(panel.note, "Carry on");
        assert_eq!(
            panel
                .policies
                .iter()
                .filter(|policy| policy.selected)
                .map(|policy| policy.policy)
                .collect::<Vec<_>>(),
            vec![ShutdownPolicy::Drop]
        );
        assert_eq!(panel.action, "Close the day");
        assert!(view.pending_plan.is_none());
    }

    #[test]
    fn the_shortcut_sheet_lists_the_page_keys() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let ui = DayUi {
            shortcuts_open: true,
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let sheet = view.shortcuts.expect("shortcut sheet");

        assert_eq!(sheet.heading, "Keyboard");
        assert_eq!(sheet.hint, "Press ? again to close");
        assert_eq!(sheet.close, "Close");
        assert_eq!(
            sheet
                .entries
                .iter()
                .map(|entry| (entry.keys.as_str(), entry.label.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("?", "Show this sheet"),
                ("/", "Command palette"),
                ("n", "New block"),
                ("b", "Backlog"),
                ("s", "Shutdown"),
                ("g", "Guardian"),
                ("+ / −", "Zoom in or out"),
                ("0", "Reset zoom"),
                ("Esc", "Close a panel"),
                ("Tab", "Move between fields"),
                ("↑ / ↓", "Move block 15 minutes"),
            ]
        );
    }

    #[test]
    fn the_shortcut_sheet_starts_closed() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );

        assert!(view.shortcuts.is_none());
    }

    #[test]
    fn the_palette_carries_its_copy_and_current_command() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let ui = DayUi {
            palette_open: true,
            palette_input: "add \"review PR\" 30m tomorrow".to_owned(),
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let palette = view.palette.expect("palette");

        assert_eq!(palette.heading, "Command");
        assert_eq!(palette.action, "Run");
        assert_eq!(palette.close, "Close");
        assert_eq!(palette.value, "add \"review PR\" 30m tomorrow");
        assert!(palette.error.is_none());
    }

    #[test]
    fn the_palette_speaks_spanish_when_configured() {
        let text = Text::with_locale(Locale::Es, "Hortelado").expect("spanish bundle");
        let view = palette_view(
            &text,
            &DayUi {
                palette_open: true,
                ..DayUi::default()
            },
        );

        assert_eq!(view.heading, "Comando");
        assert_eq!(view.action, "Ejecutar");
        assert_eq!(view.placeholder, "Escribe un comando");
        assert_eq!(
            parse_error_text(&text, ParseError::Empty),
            "Escribe un comando, como add \"review PR\" 30m tomorrow."
        );
    }

    #[test]
    fn the_markdown_export_speaks_the_configured_locale() {
        let text = Text::with_locale(Locale::Es, "Hortelado").expect("spanish bundle");
        let mut day = empty_day(DayId::parse_iso("2026-11-19").expect("date"));
        day.keystone_title = Some("Cerrar el día".to_owned());
        day.break_minutes = 10;

        let markdown = verdant_app::day_markdown(&day, &text);

        assert!(markdown.starts_with("# jue 19\n"));
        assert!(markdown.contains("**Misión clave:** Cerrar el día"));
        assert!(markdown.contains("_No hay bloques planificados._"));
        assert!(markdown.contains("_No hay tiempo registrado._"));
        assert!(markdown.contains("- Margen: "));
        assert!(markdown.contains("- Descansos: 10 min"));
        assert!(markdown.contains("## Notas"));
    }

    #[test]
    fn parse_errors_become_calm_lines() {
        let text = english();

        assert_eq!(
            parse_error_text(&text, ParseError::Empty),
            "Type a command, like add \"review PR\" 30m tomorrow."
        );
        assert_eq!(
            parse_error_text(&text, ParseError::UnclosedQuote),
            "Close the title with a quote."
        );
        assert_eq!(
            parse_error_text(&text, ParseError::InvalidTime),
            "Use a time between 00:00 and 24:00."
        );
    }

    #[test]
    fn a_draft_day_shows_the_confirmation_banner_until_it_is_dismissed() {
        let date = DayId::parse_iso("2026-11-20").expect("date");
        let mut day = empty_day(date);
        day.seeded_from = Some(DayId::parse_iso("2026-11-19").expect("date"));
        day.confirmed = false;
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-20 08:00 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );
        let pending = view.pending_plan.expect("pending plan banner");

        assert_eq!(
            pending.message,
            "Tomorrow's plan is waiting. Confirm it when you are ready."
        );
        assert_eq!(pending.confirm, "Confirm plan");
        assert_eq!(pending.edit, "Edit first");

        let ui = DayUi {
            draft_hidden: true,
            ..DayUi::default()
        };
        let dismissed = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-20 08:00 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );

        assert!(dismissed.pending_plan.is_none());
    }

    #[test]
    fn a_closed_day_has_no_shutdown_panel() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let mut day = empty_day(date);
        day.shutdown = Some(verdant_domain::Shutdown {
            at: verdant_domain::MinuteOfDay::MIDNIGHT,
            note: None,
        });
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Shutdown,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 19:00 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );

        assert!(view.shutdown.is_none());
        assert_eq!(
            view.drawer.pane.message,
            "The day is closed. Tomorrow can wait until morning."
        );
    }

    #[test]
    fn a_dropped_plan_leaves_the_timeline() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let interval = Interval::from_minutes(540, 630).expect("interval");
        let mut day = empty_day(date);
        day.blocks.push(BlockReadModel {
            id: BlockId::now(),
            title: Some("Let it go".to_owned()),
            note: None,
            planned: Some(interval),
            actual: None,
            started_at: None,
            lane: DomainLane::Shallow,
            task: None,
            state: BlockState::Dropped,
            keystone: false,
            unplanned: false,
        });
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );

        assert!(view.plan.is_empty());
    }

    #[test]
    fn a_promotion_form_marks_the_current_estimate() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let idea = task(Stage::Idea, None, None);
        let task_id = idea.id;
        let ui = DayUi {
            promotion: Some(PromotionDraft {
                task: task_id,
                estimate: 45,
                lane: DomainLane::Shallow,
            }),
            ..DayUi::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[idea],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );
        let promotion = view.promotion.expect("promotion form");
        let selected: Vec<u16> = promotion
            .estimates
            .iter()
            .filter(|estimate| estimate.selected)
            .map(|estimate| estimate.minutes)
            .collect();

        assert_eq!(promotion.heading, "Make it a mission");
        assert_eq!(selected, vec![45]);
        assert_eq!(promotion.lane, Lane::Shallow);
    }

    #[test]
    fn empty_days_have_the_default_window() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);

        assert_eq!(day.window.start().minutes(), 420);
        assert_eq!(day.window.end().minutes(), 1380);
        assert!(day.blocks.is_empty());
    }

    #[test]
    fn a_guardian_suggestion_becomes_a_card_in_the_drawer() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let guardian = GuardianReadModel {
            suggestion: Some(verdant_app::SuggestionReadModel {
                id: verdant_domain::SuggestionId::now(),
                rule: verdant_domain::RuleId::Break,
                command: verdant_domain::GuardianCommand::TakeBreak {
                    minutes: verdant_domain::Minutes(10),
                },
                rationale_key: "guardian-rule-break".to_owned(),
            }),
            ..Default::default()
        };
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Guardian,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &guardian,
                ui: &DayUi::default(),
            },
        );

        let card = view.guardian_card.expect("guardian card");

        assert_eq!(card.heading, "A gentle suggestion");
        assert_eq!(
            card.message,
            "You have been working for a while. Ten minutes away would help."
        );
        assert_eq!(card.accept, "Do it");
        assert_eq!(card.dismiss, "Not now");
        assert_eq!(card.mute, "Mute today");
        assert!(view.drawer.pane.message.is_empty());
    }

    #[test]
    fn a_guardian_suggestion_reaches_the_week_drawer() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let monday = IsoWeek::of(date).monday().expect("monday");
        let mut days = Vec::new();
        let mut cursor = Some(monday);

        for _ in 0..7 {
            let day = cursor.expect("day");
            days.push(DaySummary {
                date: day,
                planned_minutes: 0,
                actual_minutes: [0; 3],
                done: [0; 3],
                unplanned_minutes: 0,
                has_keystone: false,
                keystone_title: None,
                keystone_done: false,
                has_plan: false,
                closed: false,
            });
            cursor = day.next();
        }

        let week = WeekReadModel {
            week: IsoWeek::of(date),
            days,
        };
        let guardian = GuardianReadModel {
            suggestion: Some(verdant_app::SuggestionReadModel {
                id: verdant_domain::SuggestionId::now(),
                rule: verdant_domain::RuleId::Break,
                command: verdant_domain::GuardianCommand::TakeBreak {
                    minutes: verdant_domain::Minutes(10),
                },
                rationale_key: "guardian-rule-break".to_owned(),
            }),
            ..Default::default()
        };

        let view = week_view(&english(), &week, date, None, &[], &guardian, true);
        let card = view.guardian_card.expect("guardian card");

        assert!(view.guardian_open);
        assert_eq!(card.heading, "A gentle suggestion");
        assert_eq!(
            card.message,
            "You have been working for a while. Ten minutes away would help."
        );
        assert_eq!(
            view.guardian_empty,
            "Quiet for now. Nothing needs your attention."
        );
        assert_eq!(view.guardian_close, "Close");
    }

    #[test]
    fn a_quiet_guardian_says_so() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Guardian,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );

        assert!(view.guardian_card.is_none());
        assert_eq!(
            view.drawer.pane.message,
            "Quiet for now. Nothing needs your attention."
        );
    }

    #[test]
    fn the_floating_drawer_is_closed_by_default_and_has_a_close_label() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let view = day_view(
            &english(),
            &day,
            DrawerTab::Backlog,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &DayUi::default(),
            },
        );

        assert!(!view.drawer_open);
        assert_eq!(view.drawer.close, "Close");
    }

    #[test]
    fn the_narrow_drawer_follows_the_ui_state() {
        let date = DayId::parse_iso("2026-11-19").expect("date");
        let day = empty_day(date);
        let ui = DayUi {
            drawer_open: true,
            ..DayUi::default()
        };

        let view = day_view(
            &english(),
            &day,
            DrawerTab::Shutdown,
            DayData {
                today: date,
                now: time::macros::datetime!(2026-11-19 14:32 UTC),
                backlog: &[],
                guardian: &GuardianReadModel::default(),
                ui: &ui,
            },
        );

        assert!(view.drawer_open);
        assert_eq!(view.drawer.active, DrawerTab::Shutdown);
    }
}
