//! Verdant's composition root.
//!
//! The binary opens the SQLite event store, composes the week and day pages from read
//! models and renders them with iced. Every visible string is produced by [`compose`], so
//! widgets never hardcode copy.
//!
//! Command line flags:
//!
//! - `--db PATH` uses another database file for this run.
//! - `--config PATH` uses another config file for this run.
//! - `--doctor` checks the config, store, locale and session, then exits without a window.
//! - `--help` and `--version` print and exit before the window opens.
//!
//! Environment variables used while reviewing:
//!
//! - `VERDANT_DEMO=1` seeds and opens the fixed sample week (16–22 November 2026) in
//!   `demo.db`.
//! - `VERDANT_DB=/path/to/file.db` overrides the database location.
//! - `VERDANT_PAGE=day` boots into the day page.
//! - `VERDANT_DAY=2026-11-20` selects the day shown first. Used for review screenshots.
//! - `VERDANT_TAB=guardian` selects the drawer tab shown first (`backlog`, `shutdown`,
//!   `guardian`). Opening the guardian tab evaluates the rules.
//! - `VERDANT_CLOSE_DAY=2026-11-19` closes a day before the first frame. Review only.
//! - `VERDANT_WINDOW=760x640` sets the initial window size.
//! - `VERDANT_ZOOM=72` sets the timeline zoom, in pixels per hour, before the first frame.
//! - `VERDANT_DRAWER=1` opens the floating drawer in the narrow fallback before the first frame.
//! - `VERDANT_BLOCK=0` opens the inspector for a block by list index. Review only.
//! - `VERDANT_SHORTCUTS=1` opens the keyboard shortcut sheet before the first frame.
//! - `VERDANT_PALETTE=1` opens the command palette before the first frame.
//! - `VERDANT_PALETTE_RUN='add "review" 30m tomorrow'` runs one palette command first.
//! - `VERDANT_ONBOARDING=1`/`2`/`3` shows the first-run wizard on that step even in demo
//!   mode. Review only.
//! - `VERDANT_REDUCED_MOTION=1` disables sway, as the product setting will.
//! - `VERDANT_SCREENSHOT=docs/week-page.png` captures the window after a few frames and
//!   exits. Used to produce review images without a screenshot tool.
//! - `VERDANT_CONFIG=/path/to/config.toml` overrides the config file. On first run the
//!   binary writes a commented default under `$XDG_CONFIG_HOME/verdant/config.toml`.

mod compose;
mod demo;
mod persistence;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use iced::advanced::widget::operation::{Focusable, Outcome as WidgetOutcome};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{keyboard, window, Element, Rectangle, Size, Subscription, Task, Theme as IcedTheme};

use verdant_app::{
    parse_intent, AnswerSuggestion, AppError, AppService, CaptureIdea, CompleteOnboarding,
    ConfirmMorning, DayReadModel, DayRef, GuardianReadModel, Intent, LogUnplanned, MarkBlock,
    MoveBlock, PlanBlock, PromoteIdea, RecordActual, ResizeBlock, RetitleBlock, SetKeystone,
    ShiftDay, ShutdownDay, StartBlock, StopBlock, TakeBreak, TaskReadModel, WeekReadModel,
};
use verdant_config::Config;
use verdant_domain::{
    BlockId, BlockState, DayId, GuardianCommand, Interval, IsoWeek, Lane, MinuteOfDay, Minutes,
    MoveReason, Outcome, SuggestionAnswer, TaskId, UnresolvedPolicy, MINUTES_PER_DAY,
};
use verdant_store_sqlite::SqliteStore;
use verdant_ui::day::{
    next_zoom, BacklogAction, BlockAction, BlockDragKind, BlockKind, DayMessage, DayPage, DayView,
    DrawerTab, GuardianAnswer, ShutdownPolicy, EDITOR_TITLE_INPUT_ID, PALETTE_INPUT_ID,
    SNAP_MINUTES, TIMELINE_SCROLL_ID,
};
use verdant_ui::onboarding::{OnboardingMessage, OnboardingPage, OnboardingStep, OnboardingView};
use verdant_ui::theme::Theme;
use verdant_ui::week::{WeekMessage, WeekPage, WeekView};

fn main() -> iced::Result {
    let startup = match parse_args(std::env::args().skip(1)) {
        Ok(startup) => startup,
        Err(message) => {
            eprintln!("verdant: {message}");
            eprintln!("Try 'verdant --help'.");
            std::process::exit(2);
        }
    };

    match startup {
        Startup::Help => {
            print_help();
            return Ok(());
        }
        Startup::Version => {
            println!("verdant {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Startup::Doctor { db, config } => {
            apply_paths(db, config);
            std::process::exit(run_doctor());
        }
        Startup::Run { db, config } => apply_paths(db, config),
    }

    let settings = window::Settings {
        size: window_size(),
        min_size: min_size(),
        // iced passes this value straight to winit; without it WM_CLASS and the
        // Wayland app_id are empty and the desktop entry cannot group the window.
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: "verdant".to_owned(),
            ..Default::default()
        },
        ..Default::default()
    };
    let text = Rc::new(load_text());
    let demo_mode = env_flag("VERDANT_DEMO");
    let service = match persistence::open(demo_mode) {
        Ok(service) => service.with_guardian(Box::new(verdant_guardian::Rules)),
        Err(error) => {
            if error
                .downcast_ref::<verdant_app::StoreError>()
                .is_some_and(|error| matches!(error, verdant_app::StoreError::Locked))
            {
                eprintln!("{}", text.t("startup-store-locked"));
            } else {
                eprintln!(
                    "{}",
                    text.f(
                        "startup-store-error",
                        &[("reason", verdant_i18n::Value::Text(&error.to_string()))]
                    )
                );
            }

            std::process::exit(1);
        }
    };
    let service = Rc::new(std::cell::RefCell::new(Some(service)));

    iced::application(
        move || {
            let Some(service) = service.borrow_mut().take() else {
                eprintln!("verdant: the application cannot boot twice");
                std::process::exit(1);
            };

            App::new(Rc::clone(&text), service)
        },
        App::update,
        App::view,
    )
    .title(|app: &App| app.text.app_name())
    .theme(App::theme)
    .window(settings)
    .subscription(App::subscription)
    .antialiasing(true)
    .run()
}

/// A parsed command line. Only the flags below are product surface; the review helpers
/// stay environment variables.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Startup {
    Help,
    Version,
    Doctor {
        db: Option<PathBuf>,
        config: Option<PathBuf>,
    },
    Run {
        db: Option<PathBuf>,
        config: Option<PathBuf>,
    },
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Startup, String> {
    let mut db = None;
    let mut config = None;
    let mut doctor = false;
    let mut args = args.into_iter();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Startup::Help),
            "-V" | "--version" => return Ok(Startup::Version),
            "--doctor" => doctor = true,
            "--db" => db = Some(path_value("--db", &next_value(&mut args, "--db")?)?),
            "--config" => {
                config = Some(path_value("--config", &next_value(&mut args, "--config")?)?)
            }
            _ => {
                if let Some(value) = arg.strip_prefix("--db=") {
                    db = Some(path_value("--db", value)?);
                } else if let Some(value) = arg.strip_prefix("--config=") {
                    config = Some(path_value("--config", value)?);
                } else {
                    return Err(format!("unexpected argument: {arg}"));
                }
            }
        }
    }

    if doctor {
        Ok(Startup::Doctor { db, config })
    } else {
        Ok(Startup::Run { db, config })
    }
}

/// Applies the per-run path overrides the rest of the composition root reads.
fn apply_paths(db: Option<PathBuf>, config: Option<PathBuf>) {
    if let Some(path) = db {
        std::env::set_var("VERDANT_DB", path);
    }

    if let Some(path) = config {
        std::env::set_var("VERDANT_CONFIG", path);
    }
}

fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("{flag} needs a path"))
}

fn path_value(flag: &str, value: &str) -> Result<PathBuf, String> {
    if value.is_empty() {
        Err(format!("{flag} needs a path"))
    } else {
        Ok(PathBuf::from(value))
    }
}

fn print_help() {
    println!(
        "\
Verdant — a calm time-block planner.

Usage: verdant [options]

Options:
  --db PATH      use another database file
  --config PATH  use another config file
  --doctor       check config, store, locale and session, then exit
  -h, --help     show this help
  -V, --version  show the version

Review helpers such as VERDANT_DEMO and VERDANT_SCREENSHOT are environment variables."
    );
}

/// Checks the same paths the window would use without creating or migrating anything.
///
/// Returns `0` when the config parses, the store is readable (or absent) and a display
/// session is visible, and `1` otherwise.
fn run_doctor() -> i32 {
    let mut healthy = true;
    println!("Verdant {}", env!("CARGO_PKG_VERSION"));

    let config_path = verdant_config::config_path();
    let config = if config_path.exists() {
        match Config::load(&config_path) {
            Ok(config) => {
                println!("config     {} (readable)", config_path.display());
                config
            }
            Err(error) => {
                let reason = error
                    .to_string()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                println!(
                    "config     {} (unreadable: {reason})",
                    config_path.display()
                );
                healthy = false;
                Config::default()
            }
        }
    } else {
        println!(
            "config     {} (absent; defaults will be written on first launch)",
            config_path.display()
        );
        Config::default()
    };

    let system_locale = verdant_i18n::system_locale();
    let locale = verdant_i18n::Locale::resolve(config.language(), system_locale.as_deref());
    println!(
        "language   {} -> {} (system locale: {})",
        config.language(),
        locale.tag(),
        system_locale.as_deref().unwrap_or("none")
    );
    println!("guardian   {}", config.guardian.name);

    let file_name = if env_flag("VERDANT_DEMO") {
        "demo.db"
    } else {
        "verdant.db"
    };
    let database = verdant_config::database_path(file_name);
    if database.exists() {
        match SqliteStore::open_read_only(&database) {
            Ok(_) => {
                let size = std::fs::metadata(&database).map(|m| m.len()).unwrap_or(0);
                println!("store      {} (readable, {size} bytes)", database.display());
            }
            Err(error) => {
                println!("store      {} (unreadable: {error})", database.display());
                healthy = false;
            }
        }
    } else {
        println!(
            "store      {} (absent; the first launch will create it)",
            database.display()
        );
    }
    let lock = lock_state(&database);
    let lock_held = matches!(lock, LockState::Held);
    println!("lock       {lock}");

    let session = session_label();
    if session.starts_with("none") {
        healthy = false;
    }
    println!("session    {session}");
    println!("renderer   automatic (GPU when available, software fallback)");

    if !healthy {
        println!("\nFix the entries marked above before launching.");
        1
    } else if lock_held {
        println!("\nThe store is already in use; close the other window before launching.");
        1
    } else {
        println!("\nEverything looks ready.");
        0
    }
}

/// State of the store's advisory lock.
#[derive(Clone, Debug, PartialEq, Eq)]
enum LockState {
    Free,
    Held,
    Missing,
    Unknown(String),
}

impl std::fmt::Display for LockState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Free => formatter.write_str("free"),
            Self::Held => formatter.write_str("held by another process"),
            Self::Missing => formatter.write_str("no lock file (not running)"),
            Self::Unknown(reason) => write!(formatter, "unknown ({reason})"),
        }
    }
}

/// Reports whether another process holds the store's advisory lock.
fn lock_state(database: &Path) -> LockState {
    let mut lock = database.to_path_buf();
    lock.set_extension("lock");

    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock)
    {
        Ok(file) => match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => LockState::Free,
            Err(_) => LockState::Held,
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => LockState::Missing,
        Err(error) => LockState::Unknown(error.to_string()),
    }
}

/// Names the display protocol the window will try first.
fn session_label() -> String {
    if let Ok(display) = std::env::var("WAYLAND_DISPLAY") {
        if !display.is_empty() {
            return format!("wayland (WAYLAND_DISPLAY={display})");
        }
    }

    if let Ok(display) = std::env::var("DISPLAY") {
        if !display.is_empty() {
            return format!("x11 (DISPLAY={display})");
        }
    }

    "none (no WAYLAND_DISPLAY or DISPLAY; the window cannot open)".to_owned()
}

/// Where the preview opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Garden,
    Day,
}

/// Window stepper size in the first-run wizard.
const ONBOARDING_STEP: u16 = 30;

/// Shortest window the wizard accepts, matching the application rule.
const ONBOARDING_MINIMUM_WINDOW: u16 = 4 * 60;

/// Applies one press of a window stepper, keeping the window at least four hours long.
fn adjust_window(start: u16, end: u16, move_start: bool, earlier: bool) -> (u16, u16) {
    match (move_start, earlier) {
        (true, true) => (start.saturating_sub(ONBOARDING_STEP), end),
        (true, false) => (
            (start + ONBOARDING_STEP).min(end.saturating_sub(ONBOARDING_MINIMUM_WINDOW)),
            end,
        ),
        (false, true) => (
            start,
            end.saturating_sub(ONBOARDING_STEP)
                .max(start.saturating_add(ONBOARDING_MINIMUM_WINDOW)),
        ),
        (false, false) => (start, (end + ONBOARDING_STEP).min(MINUTES_PER_DAY)),
    }
}

struct App {
    text: Rc<compose::Text>,
    service: AppService,
    today: DayId,
    selected: DayId,
    drawer_tab: DrawerTab,
    ui: compose::DayUi,
    onboarding: Option<compose::OnboardingUi>,
    onboarding_view: Option<OnboardingView>,
    backlog: Vec<TaskReadModel>,
    guardian: GuardianReadModel,
    week_model: WeekReadModel,
    week: WeekView,
    week_guardian_open: bool,
    day_model: DayReadModel,
    day: DayView,
    theme: Theme,
    page: Page,
    timeline_scrolled: bool,
    day_scroll: f32,
    time: f32,
    reduced_motion: bool,
    focused: bool,
    last_tick: Instant,
    ticks: u32,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
}

#[derive(Debug, Clone)]
enum Message {
    Tick,
    Week(WeekMessage),
    Day(DayMessage),
    Onboarding(OnboardingMessage),
    Keyboard(keyboard::Event),
    KeyAction(KeyAction),
    ScrollTimeline,
    Window(iced::window::Event),
    Screenshot(iced::window::Screenshot),
    ScreenshotFailed(String),
}

/// The models and views needed after a write.
struct Snapshot {
    backlog: Vec<TaskReadModel>,
    guardian: GuardianReadModel,
    week_model: WeekReadModel,
    week: WeekView,
    day_model: DayReadModel,
    day: DayView,
}

impl Snapshot {
    fn load(
        text: &compose::Text,
        service: &AppService,
        today: DayId,
        selected: DayId,
        tab: DrawerTab,
        week_guardian_open: bool,
        ui: &compose::DayUi,
    ) -> Result<Self, AppError> {
        let backlog = service.load_backlog()?;
        let guardian = service.load_guardian(selected)?;
        let week_model = service.load_week(IsoWeek::of(today))?;
        let today_model = service.load_day(today)?;
        let week = compose::week_view(
            text,
            &week_model,
            today,
            today_model.as_ref(),
            &backlog,
            &guardian,
            week_guardian_open,
        );
        let day_model = service
            .load_day(selected)?
            .unwrap_or_else(|| compose::empty_day(selected));
        let day = compose::day_view(
            text,
            &day_model,
            tab,
            compose::DayData {
                today,
                now: service.now(),
                backlog: &backlog,
                guardian: &guardian,
                ui,
            },
        );

        Ok(Self {
            backlog,
            guardian,
            week_model,
            week,
            day_model,
            day,
        })
    }
}

impl App {
    fn new(text: Rc<compose::Text>, mut service: AppService) -> Self {
        let reduced_motion = env_flag("VERDANT_REDUCED_MOTION");
        let demo_mode = env_flag("VERDANT_DEMO");
        let today = service.today();
        let mut selected = std::env::var("VERDANT_DAY")
            .ok()
            .and_then(|value| DayId::parse_iso(&value).ok())
            .unwrap_or(today);

        // Review-only helper: close a day before the first frame so a screenshot can show
        // tomorrow's seeded draft.
        if let Some(day) = std::env::var("VERDANT_CLOSE_DAY")
            .ok()
            .and_then(|value| DayId::parse_iso(&value).ok())
        {
            service
                .shutdown_day(ShutdownDay {
                    day,
                    note: None,
                    policy: UnresolvedPolicy::MoveToTomorrow,
                })
                .expect("close the review day");
            selected = day.next().unwrap_or(selected);
        }
        let drawer_tab = match std::env::var("VERDANT_TAB").as_deref() {
            Ok("shutdown") => DrawerTab::Shutdown,
            Ok("guardian") => DrawerTab::Guardian,
            _ => DrawerTab::Backlog,
        };
        let mut ui = compose::DayUi::default();

        // Review-only: pick a starting zoom for screenshots. The page itself zooms through
        // the two controls above the Actual column.
        if let Some(px) = std::env::var("VERDANT_ZOOM")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
        {
            ui.hour_height = next_zoom(px, 0);
        }

        // Review-only: open the floating drawer before the first frame. It only shows when
        // the body is narrow, so the wide page stays docked.
        ui.drawer_open = std::env::var_os("VERDANT_DRAWER").is_some();

        // Review-only: open the keyboard shortcut sheet before the first frame.
        ui.shortcuts_open = env_flag("VERDANT_SHORTCUTS");

        // Review-only: open the command palette before the first frame.
        ui.palette_open = env_flag("VERDANT_PALETTE");
        if ui.palette_open {
            ui.drawer_open = true;
        }

        if drawer_tab == DrawerTab::Guardian {
            if let Err(error) = service.evaluate_guardian(selected) {
                eprintln!("could not evaluate the guardian: {error}");
            }
        }

        let page = if std::env::var("VERDANT_PAGE").as_deref() == Ok("day") {
            Page::Day
        } else {
            Page::Garden
        };
        // `VERDANT_TAB=guardian` opens the guardian wherever the preview starts: the day
        // drawer on the day page, the floating drawer on the garden page.
        let week_guardian_open = page == Page::Garden && drawer_tab == DrawerTab::Guardian;

        // The wizard replaces the calendar on a real first run. Demo mode is already a
        // finished week, so it stays out of the way unless a review asks for it.
        let onboarding_request = std::env::var("VERDANT_ONBOARDING").ok();
        let mut onboarding = if onboarding_request.is_some()
            || (!demo_mode && !service.onboarding_completed().unwrap_or(false))
        {
            Some(compose::OnboardingUi::default())
        } else {
            None
        };

        if let Some(ui) = onboarding.as_mut() {
            ui.step = match onboarding_request.as_deref() {
                Some("2") => OnboardingStep::Keystone,
                Some("3") => OnboardingStep::Mission,
                _ => OnboardingStep::Window,
            };
        }

        let onboarding_view = onboarding
            .as_ref()
            .map(|ui| compose::onboarding_view(&text, ui));

        let snapshot = Snapshot::load(
            &text,
            &service,
            today,
            selected,
            drawer_tab,
            week_guardian_open,
            &ui,
        )
        .expect("load read models");

        let mut app = Self {
            text,
            service,
            today,
            selected,
            drawer_tab,
            ui,
            onboarding,
            onboarding_view,
            backlog: snapshot.backlog,
            guardian: snapshot.guardian,
            week_model: snapshot.week_model,
            week: snapshot.week,
            week_guardian_open,
            day_model: snapshot.day_model,
            day: snapshot.day,
            theme: Theme::calm_day(),
            page,
            timeline_scrolled: false,
            day_scroll: 7.5 * 60.0,
            time: 0.0,
            reduced_motion,
            focused: true,
            last_tick: Instant::now(),
            ticks: 0,
            screenshot: std::env::var_os("VERDANT_SCREENSHOT").map(PathBuf::from),
            screenshot_requested: false,
        };

        // Review-only: open a block inspector by list index before the first frame.
        if let Some(index) = std::env::var("VERDANT_BLOCK")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
        {
            app.select_block(index);
        }

        // Review-only: run one palette command before the first frame. It goes through the
        // same parser and use cases as the live palette, so it is also a small smoke test.
        if let Ok(command) = std::env::var("VERDANT_PALETTE_RUN") {
            app.open_palette();
            app.ui.palette_input = command;
            app.run_palette();
        }

        app
    }

    fn theme(_state: &Self) -> IcedTheme {
        IcedTheme::Light
    }

    fn subscription(&self) -> Subscription<Message> {
        let frames = if self.animating() || self.screenshot.is_some() {
            window::frames().map(|_| Message::Tick)
        } else {
            Subscription::none()
        };

        Subscription::batch([
            frames,
            window::events().map(|(_id, event)| Message::Window(event)),
            keyboard::listen().map(Message::Keyboard),
        ])
    }

    fn animating(&self) -> bool {
        self.page == Page::Garden
            && (!self.reduced_motion || self.screenshot.is_some())
            && (self.focused || self.screenshot.is_some())
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tick => self.tick(),
            Message::Week(message) => match message {
                WeekMessage::OpenDay(index) => {
                    let Some(day) = self.week_model.days.get(index) else {
                        return Task::none();
                    };
                    let date = day.date;

                    self.selected = date;
                    self.page = Page::Day;
                    self.week_guardian_open = false;
                    self.ui.editor = None;
                    self.ui.promotion = None;
                    self.ui.notice = None;
                    self.ui.shutdown_note.clear();
                    self.ui.shutdown_policy = ShutdownPolicy::MoveToTomorrow;
                    self.ui.draft_hidden = false;
                    self.open_day(date);
                    self.refresh();
                    self.timeline_scrolled = false;
                    Task::done(Message::ScrollTimeline)
                }
                WeekMessage::OpenGarden => {
                    self.page = Page::Garden;
                    Task::none()
                }
                WeekMessage::Guardian => {
                    self.week_guardian_open = !self.week_guardian_open;
                    self.refresh();
                    Task::none()
                }
                WeekMessage::CloseGuardian => {
                    self.week_guardian_open = false;
                    self.refresh();
                    Task::none()
                }
                WeekMessage::AnswerGuardian(answer) => {
                    self.answer_guardian(answer);
                    Task::none()
                }
            },
            Message::Day(message) => self.handle_day(message),
            Message::Onboarding(message) => self.handle_onboarding(message),
            Message::Keyboard(event) => self.handle_keyboard(event),
            Message::KeyAction(action) => self.handle_key_action(action),
            Message::ScrollTimeline => {
                self.timeline_scrolled = true;
                self.scroll_timeline()
            }
            Message::Window(event) => match event {
                window::Event::Focused => {
                    self.focused = true;
                    Task::none()
                }
                window::Event::Unfocused => {
                    self.focused = false;
                    Task::none()
                }
                window::Event::CloseRequested => iced::exit(),
                _ => Task::none(),
            },
            Message::Screenshot(screenshot) => {
                if let Some(path) = self.screenshot.clone() {
                    match save_screenshot(&path, &screenshot) {
                        Ok(()) => println!("wrote {}", path.display()),
                        Err(error) => eprintln!("screenshot failed: {error}"),
                    }
                }

                iced::exit()
            }
            Message::ScreenshotFailed(reason) => {
                eprintln!("screenshot failed: {reason}");
                iced::exit()
            }
        }
    }

    fn tick(&mut self) -> Task<Message> {
        let now = Instant::now();
        let delta = now.duration_since(self.last_tick).as_secs_f32().min(0.1);
        self.last_tick = now;
        self.time += delta;
        self.ticks += 1;

        if self.onboarding.is_none() && self.page != Page::Garden && !self.timeline_scrolled {
            self.timeline_scrolled = true;
            return self.scroll_timeline();
        }

        if self.screenshot.is_some() && !self.screenshot_requested && self.ticks >= 20 {
            self.screenshot_requested = true;

            return window::latest().then(|id| match id {
                Some(id) => window::screenshot(id).map(Message::Screenshot),
                None => Task::done(Message::ScreenshotFailed("no window".to_owned())),
            });
        }

        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        if let Some(wizard) = &self.onboarding_view {
            return OnboardingPage::new(wizard, &self.theme)
                .view()
                .map(Message::Onboarding);
        }

        match self.page {
            Page::Garden => WeekPage::new(&self.week, &self.theme, self.time, self.reduced_motion)
                .view()
                .map(Message::Week),
            Page::Day => DayPage::new(&self.day, &self.theme)
                .with_hour_height(self.ui.hour_height)
                .view()
                .map(Message::Day),
        }
    }

    fn handle_onboarding(&mut self, message: OnboardingMessage) -> Task<Message> {
        let keystone_error = self.text.t("onboarding-error-keystone");
        let Some(ui) = self.onboarding.as_mut() else {
            return Task::none();
        };

        match message {
            OnboardingMessage::StartEarlier => {
                (ui.window_start, ui.window_end) =
                    adjust_window(ui.window_start, ui.window_end, true, true);
            }
            OnboardingMessage::StartLater => {
                (ui.window_start, ui.window_end) =
                    adjust_window(ui.window_start, ui.window_end, true, false);
            }
            OnboardingMessage::EndEarlier => {
                (ui.window_start, ui.window_end) =
                    adjust_window(ui.window_start, ui.window_end, false, true);
            }
            OnboardingMessage::EndLater => {
                (ui.window_start, ui.window_end) =
                    adjust_window(ui.window_start, ui.window_end, false, false);
            }
            OnboardingMessage::KeystoneChanged(value) => {
                ui.keystone = value;
                ui.error = None;
            }
            OnboardingMessage::MissionChanged(value) => {
                ui.mission = value;
                ui.error = None;
            }
            OnboardingMessage::Back => {
                if let Some(previous) = ui.step.previous() {
                    ui.step = previous;
                    ui.error = None;
                }
            }
            OnboardingMessage::Next => match ui.step {
                OnboardingStep::Window => {
                    ui.step = OnboardingStep::Keystone;
                    ui.error = None;
                }
                OnboardingStep::Keystone => {
                    if ui.keystone.trim().is_empty() {
                        ui.error = Some(keystone_error);
                    } else {
                        ui.step = OnboardingStep::Mission;
                        ui.error = None;
                    }
                }
                OnboardingStep::Mission => return self.finish_onboarding(),
            },
            OnboardingMessage::Finish => return self.finish_onboarding(),
        }

        self.rebuild_onboarding_view();
        Task::none()
    }

    fn finish_onboarding(&mut self) -> Task<Message> {
        let Some(ui) = self.onboarding.clone() else {
            return Task::none();
        };

        if ui.mission.trim().is_empty() {
            if let Some(current) = self.onboarding.as_mut() {
                current.step = OnboardingStep::Mission;
                current.error = Some(self.text.t("onboarding-error-mission"));
            }
            self.rebuild_onboarding_view();

            return Task::none();
        }

        let window = match Interval::from_minutes(ui.window_start, ui.window_end) {
            Ok(window) => window,
            Err(_) => {
                if let Some(current) = self.onboarding.as_mut() {
                    current.step = OnboardingStep::Window;
                    current.error = Some(self.text.t("error-invalid-window"));
                }
                self.rebuild_onboarding_view();

                return Task::none();
            }
        };

        match self.service.complete_onboarding(CompleteOnboarding {
            day: self.today,
            window,
            keystone: ui.keystone,
            mission: ui.mission,
        }) {
            Ok(()) => {
                self.onboarding = None;
                self.onboarding_view = None;
                self.selected = self.today;
                self.page = Page::Day;
                self.timeline_scrolled = false;
                self.open_day(self.today);
                self.refresh();

                Task::done(Message::ScrollTimeline)
            }
            Err(error) => {
                if let Some(current) = self.onboarding.as_mut() {
                    current.error = Some(compose::error_text(&self.text, &error));
                }
                self.rebuild_onboarding_view();

                Task::none()
            }
        }
    }

    fn rebuild_onboarding_view(&mut self) {
        self.onboarding_view = self
            .onboarding
            .as_ref()
            .map(|ui| compose::onboarding_view(&self.text, ui));
    }

    fn handle_day(&mut self, message: DayMessage) -> Task<Message> {
        match message {
            DayMessage::OpenDay => {}
            DayMessage::OpenGarden => self.page = Page::Garden,
            DayMessage::Guardian => self.open_drawer(DrawerTab::Guardian),
            DayMessage::SelectDrawer(tab) => self.set_drawer(tab),
            DayMessage::OpenDrawer(tab) => self.open_drawer(tab),
            DayMessage::CloseDrawer => {
                self.ui.drawer_open = false;
                self.rebuild_day();
            }
            DayMessage::ZoomIn => {
                self.zoom(1);

                return self.scroll_timeline();
            }
            DayMessage::ZoomOut => {
                self.zoom(-1);

                return self.scroll_timeline();
            }
            DayMessage::ZoomReset => {
                if (self.ui.hour_height - verdant_ui::day::DEFAULT_HOUR_HEIGHT).abs() > f32::EPSILON
                {
                    self.ui.hour_height = verdant_ui::day::DEFAULT_HOUR_HEIGHT;
                    self.rebuild_day();
                }

                return self.scroll_timeline();
            }
            DayMessage::ToggleShortcuts => {
                self.ui.shortcuts_open = !self.ui.shortcuts_open;
                if self.ui.shortcuts_open {
                    self.ui.drawer_open = true;
                    self.dismiss_palette();
                }
                self.rebuild_day();
            }
            DayMessage::TogglePalette => {
                if self.ui.palette_open {
                    self.close_palette();
                    return Task::none();
                }

                self.open_palette();

                return iced::widget::operation::focus(PALETTE_INPUT_ID);
            }
            DayMessage::PaletteChanged(value) => {
                self.ui.palette_input = value;
                self.ui.palette_error = None;
                self.rebuild_day();
            }
            DayMessage::PaletteSubmit => self.run_palette(),
            DayMessage::PaletteClose => self.close_palette(),
            DayMessage::TimelineScrolled(offset) => {
                if self.timeline_scrolled {
                    self.day_scroll = (offset as f32 / self.ui.hour_height * 60.0)
                        .clamp(0.0, f32::from(MINUTES_PER_DAY));
                }
            }
            DayMessage::DrawerAction => {
                if self.drawer_tab == DrawerTab::Shutdown && !self.day_model.is_closed() {
                    self.shutdown_day();
                }
            }
            DayMessage::SelectBlock { source } => self.select_block(source),
            DayMessage::CaptureChanged(value) => {
                self.ui.capture = value;
                self.rebuild_day();
            }
            DayMessage::CaptureSubmit => self.capture_idea(),
            DayMessage::BacklogAction { source, action } => {
                self.backlog_action(source, action);
            }
            DayMessage::SelectPromotionEstimate(minutes) => {
                if let Some(draft) = &mut self.ui.promotion {
                    draft.estimate = minutes;
                    self.rebuild_day();
                }
            }
            DayMessage::SelectPromotionLane(lane) => {
                if let Some(draft) = &mut self.ui.promotion {
                    draft.lane = domain_lane(lane);
                    self.rebuild_day();
                }
            }
            DayMessage::ConfirmPromotion => self.confirm_promotion(),
            DayMessage::CancelPromotion => {
                self.ui.promotion = None;
                self.rebuild_day();
            }
            DayMessage::BeginNewBlock => {
                self.begin_new_block();

                // The form opens with a free-text title, so put the caret there. Widget
                // operations run after the new view is built, so the input exists.
                return iced::widget::operation::focus(EDITOR_TITLE_INPUT_ID);
            }
            DayMessage::EditorTitleChanged(title) => {
                if let Some(compose::EditorDraft::New(draft)) = &mut self.ui.editor {
                    draft.title = title;
                    self.rebuild_day();
                }
            }
            DayMessage::EditorSelectLane(lane) => {
                if let Some(compose::EditorDraft::New(draft)) = &mut self.ui.editor {
                    draft.lane = domain_lane(lane);
                    self.rebuild_day();
                }
            }
            DayMessage::EditorSelectKind(kind) => {
                if let Some(compose::EditorDraft::New(draft)) = &mut self.ui.editor {
                    draft.kind = kind;
                    self.rebuild_day();
                }
            }
            DayMessage::EditorStartDelta(delta) => self.adjust_start(delta),
            DayMessage::EditorDurationDelta(delta) => self.adjust_duration(delta),
            DayMessage::EditorActualStartDelta(delta) => self.adjust_actual_start(delta),
            DayMessage::EditorActualEndDelta(delta) => self.adjust_actual_end(delta),
            DayMessage::EditorRecordActual => self.record_actual(),
            DayMessage::ShiftDayEarlier => self.shift_day(-15),
            DayMessage::ShiftDayLater => self.shift_day(15),
            DayMessage::EditorSubmit => self.submit_editor(),
            DayMessage::EditorClose => {
                self.ui.editor = None;
                self.ui.actual = None;
                self.ui.notice = None;
                self.rebuild_day();
            }
            DayMessage::EditorAction(action) => self.handle_block_action(action),
            DayMessage::ShutdownNoteChanged(value) => {
                self.ui.shutdown_note = value;
                self.rebuild_day();
            }
            DayMessage::SelectShutdownPolicy(policy) => {
                self.ui.shutdown_policy = policy;
                self.rebuild_day();
            }
            DayMessage::ConfirmMorning => self.confirm_morning(),
            DayMessage::DismissDraft => {
                self.ui.draft_hidden = true;
                self.rebuild_day();
            }
            DayMessage::CommitBlockDrag {
                source,
                kind,
                start,
                end,
            } => self.commit_block_drag(source, kind, start, end),
            DayMessage::AnswerGuardian(answer) => self.answer_guardian(answer),
        }

        Task::none()
    }

    fn handle_keyboard(&mut self, event: keyboard::Event) -> Task<Message> {
        if self.onboarding.is_some() {
            return Task::none();
        }

        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
            return Task::none();
        };

        match shortcut(&key, modifiers) {
            Some(Shortcut::Escape) => self.escape(),
            Some(Shortcut::FocusNext) => iced::widget::operation::focus_next(),
            Some(Shortcut::FocusPrevious) => iced::widget::operation::focus_previous(),
            Some(Shortcut::NudgeEarlier) => {
                self.nudge_selected(true);
                Task::none()
            }
            Some(Shortcut::NudgeLater) => {
                self.nudge_selected(false);
                Task::none()
            }
            None => match single_key(&key, modifiers) {
                Some(action) => guarded(action),
                None => Task::none(),
            },
        }
    }

    /// Runs a single-key action once the page is sure no text field has focus.
    fn handle_key_action(&mut self, action: KeyAction) -> Task<Message> {
        if self.page != Page::Day {
            return Task::none();
        }

        match action {
            KeyAction::ToggleShortcuts => {
                self.ui.shortcuts_open = !self.ui.shortcuts_open;
                if self.ui.shortcuts_open {
                    self.ui.drawer_open = true;
                    self.dismiss_palette();
                }
                self.rebuild_day();
                Task::none()
            }
            KeyAction::Palette => {
                if self.ui.palette_open {
                    self.close_palette();
                    Task::none()
                } else {
                    self.open_palette();
                    iced::widget::operation::focus(PALETTE_INPUT_ID)
                }
            }
            KeyAction::NewBlock => {
                if self.day_model.is_closed() {
                    return Task::none();
                }

                self.ui.shortcuts_open = false;
                self.begin_new_block();

                iced::widget::operation::focus(EDITOR_TITLE_INPUT_ID)
            }
            KeyAction::Backlog => {
                self.open_drawer(DrawerTab::Backlog);
                Task::none()
            }
            KeyAction::Shutdown => {
                self.open_drawer(DrawerTab::Shutdown);
                Task::none()
            }
            KeyAction::Guardian => {
                self.open_drawer(DrawerTab::Guardian);
                Task::none()
            }
            KeyAction::ZoomIn => {
                self.zoom(1);

                self.scroll_timeline()
            }
            KeyAction::ZoomOut => {
                self.zoom(-1);

                self.scroll_timeline()
            }
            KeyAction::ZoomReset => {
                if (self.ui.hour_height - verdant_ui::day::DEFAULT_HOUR_HEIGHT).abs() > f32::EPSILON
                {
                    self.ui.hour_height = verdant_ui::day::DEFAULT_HOUR_HEIGHT;
                    self.rebuild_day();
                }

                self.scroll_timeline()
            }
        }
    }

    /// Returns one step towards the resting page: closes the editor, the promotion form,
    /// the notice, or the drawer pane, in that order.
    fn escape(&mut self) -> Task<Message> {
        if self.page == Page::Garden {
            if self.week_guardian_open {
                self.week_guardian_open = false;
                self.refresh();
            }

            return Task::none();
        }

        if self.ui.palette_open {
            self.close_palette();

            return Task::none();
        }

        if self.ui.shortcuts_open {
            self.ui.shortcuts_open = false;
            self.rebuild_day();

            return Task::none();
        }

        if self.ui.editor.take().is_some() {
            self.ui.actual = None;
            self.ui.notice = None;
            self.rebuild_day();

            return Task::none();
        }

        if self.ui.promotion.take().is_some() || self.ui.notice.take().is_some() {
            self.rebuild_day();

            return Task::none();
        }

        if self.ui.drawer_open {
            self.ui.drawer_open = false;
            self.rebuild_day();

            return Task::none();
        }

        if self.drawer_tab != DrawerTab::Backlog {
            self.set_drawer(DrawerTab::Backlog);
        }

        Task::none()
    }

    /// Moves the block open in the inspector by one 15-minute step.
    fn nudge_selected(&mut self, earlier: bool) {
        if self.page != Page::Day || self.day_model.is_closed() {
            return;
        }

        let Some(compose::EditorDraft::Existing(id)) = self.ui.editor else {
            return;
        };
        let Some(block) = self.day_model.blocks.iter().find(|block| block.id == id) else {
            return;
        };
        let Some(planned) = block.planned else {
            return;
        };

        if matches!(
            block.state,
            BlockState::Done | BlockState::Dropped | BlockState::Moved
        ) {
            return;
        }

        let start = planned.start().minutes();
        let end = planned.end().minutes();

        if earlier && start < SNAP_MINUTES {
            return;
        }

        if !earlier && end > MINUTES_PER_DAY - SNAP_MINUTES {
            return;
        }

        self.handle_block_action(if earlier {
            BlockAction::MoveEarlier
        } else {
            BlockAction::MoveLater
        });
    }

    /// Steps the timeline zoom and keeps the top minute under the same place.
    fn zoom(&mut self, direction: i8) {
        let next = next_zoom(self.ui.hour_height, direction);

        if (next - self.ui.hour_height).abs() > f32::EPSILON {
            self.ui.hour_height = next;
            self.rebuild_day();
        }
    }

    fn scroll_timeline(&self) -> Task<Message> {
        let y = self.day_scroll / 60.0 * self.ui.hour_height;

        iced::widget::operation::scroll_to(
            iced::widget::Id::new(TIMELINE_SCROLL_ID),
            AbsoluteOffset {
                x: Some(0.0),
                y: Some(y),
            },
        )
    }

    fn answer_guardian(&mut self, answer: GuardianAnswer) {
        let Some(suggestion) = &self.guardian.suggestion else {
            return;
        };
        let suggestion_id = suggestion.id;
        let command = suggestion.command;
        let closes_selected = matches!(
            command,
            GuardianCommand::ShutdownDay { day, .. } if day == self.selected
        );
        let answer = match answer {
            GuardianAnswer::Accept => SuggestionAnswer::Accepted,
            GuardianAnswer::Dismiss => SuggestionAnswer::Dismissed,
            GuardianAnswer::Mute => SuggestionAnswer::Muted,
        };

        match self.service.answer_suggestion(AnswerSuggestion {
            day: self.selected,
            suggestion: suggestion_id,
            answer,
        }) {
            Ok(()) => {
                self.ui.notice = None;

                if closes_selected {
                    if let Some(next) = self.selected.next() {
                        self.selected = next;
                        self.ui.draft_hidden = false;
                        self.drawer_tab = DrawerTab::Backlog;
                        self.week_guardian_open = false;
                        self.page = Page::Day;
                        self.open_day(next);
                    }
                }

                match command {
                    GuardianCommand::ReviewBacklog => {
                        self.page = Page::Day;
                        self.drawer_tab = DrawerTab::Backlog;
                        self.ui.drawer_open = true;
                        self.week_guardian_open = false;
                    }
                    GuardianCommand::PlanTask {
                        task,
                        start,
                        duration,
                    } => {
                        self.page = Page::Day;
                        self.drawer_tab = DrawerTab::Backlog;
                        self.ui.drawer_open = true;
                        self.week_guardian_open = false;
                        self.plan_task(task, Some(duration.0), Some(start));
                    }
                    _ => {}
                }

                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn open_palette(&mut self) {
        self.ui.palette_open = true;
        self.ui.palette_input.clear();
        self.ui.palette_error = None;
        self.ui.drawer_open = true;
        self.ui.shortcuts_open = false;
        self.ui.editor = None;
        self.ui.actual = None;
        self.ui.promotion = None;
        self.ui.notice = None;
        self.rebuild_day();
    }

    fn close_palette(&mut self) {
        if !self.ui.palette_open && self.ui.palette_input.is_empty() {
            return;
        }

        self.dismiss_palette();
        self.rebuild_day();
    }

    fn dismiss_palette(&mut self) {
        self.ui.palette_open = false;
        self.ui.palette_input.clear();
        self.ui.palette_error = None;
    }

    fn run_palette(&mut self) {
        match parse_intent(&self.ui.palette_input) {
            Ok(intent) => self.execute_intent(intent),
            Err(error) => {
                self.ui.palette_error = Some(compose::parse_error_text(&self.text, error));
                self.rebuild_day();
            }
        }
    }

    fn execute_intent(&mut self, intent: Intent) {
        match intent {
            Intent::CaptureIdea { title } => {
                let result = self.service.capture_idea(CaptureIdea { title });

                self.finish_intent(result.map(|_| ()));
            }
            Intent::PlanBlock {
                title,
                day,
                start,
                duration,
                lane,
            } => {
                let Some(day) = self.resolve_day(day) else {
                    self.fail_intent(AppError::DayNotFound);

                    return;
                };
                let start =
                    start.map_or_else(|| self.palette_start(day, duration.0), MinuteOfDay::minutes);
                let Ok(interval) = Interval::from_minutes(start, start.saturating_add(duration.0))
                else {
                    self.fail_intent(AppError::InvalidInterval);

                    return;
                };
                let result = self.service.plan_block(PlanBlock {
                    day,
                    interval,
                    lane,
                    task: None,
                    note: Some(title),
                });

                if result.is_ok() && day != self.selected {
                    self.selected = day;
                    self.ui.draft_hidden = false;
                }

                self.finish_intent(result.map(|_| ()));
            }
            Intent::MoveBlock { block, start } => {
                let Some((block, planned)) = self.planned_block(block) else {
                    self.fail_intent(AppError::BlockNotFound);

                    return;
                };
                let start = start.minutes();
                let Ok(interval) =
                    Interval::from_minutes(start, start.saturating_add(planned.duration().0))
                else {
                    self.fail_intent(AppError::InvalidInterval);

                    return;
                };
                let result = self.service.move_block(MoveBlock {
                    day: self.selected,
                    block,
                    interval,
                    reason: MoveReason::Manual,
                });

                self.finish_intent(result);
            }
            Intent::RetitleBlock { block, title } => {
                let Some((block, _)) = self.planned_block(block) else {
                    self.fail_intent(AppError::BlockNotFound);

                    return;
                };
                let result = self.service.retitle_block(RetitleBlock {
                    day: self.selected,
                    block,
                    title,
                });

                self.finish_intent(result);
            }
            Intent::CompleteTask { task } => {
                let Some(task) = task
                    .checked_sub(1)
                    .and_then(|index| self.backlog.get(index))
                    .map(|entry| entry.id)
                else {
                    self.fail_intent(AppError::TaskNotFound);

                    return;
                };
                let result = self.service.complete_task(task);

                self.finish_intent(result);
            }
            Intent::DropTask { task } => {
                let Some(task) = task
                    .checked_sub(1)
                    .and_then(|index| self.backlog.get(index))
                    .map(|entry| entry.id)
                else {
                    self.fail_intent(AppError::TaskNotFound);

                    return;
                };
                let result = self.service.drop_task(task);

                self.finish_intent(result);
            }
            Intent::StartBreak { minutes } => {
                let result = self.service.take_break(TakeBreak {
                    day: self.selected,
                    minutes,
                });

                self.finish_intent(result);
            }
            Intent::OpenBacklog => {
                self.close_palette();
                self.open_drawer(DrawerTab::Backlog);
            }
            Intent::OpenShutdown => {
                self.close_palette();
                self.open_drawer(DrawerTab::Shutdown);
            }
            Intent::OpenGuardian => {
                self.close_palette();
                self.open_drawer(DrawerTab::Guardian);
            }
            Intent::ExportDay { day } => {
                let Some(day) = self.resolve_day(day) else {
                    self.fail_intent(AppError::DayNotFound);

                    return;
                };
                let markdown = match self.service.export_markdown(day, &*self.text) {
                    Ok(markdown) => markdown,
                    Err(error) => {
                        self.fail_intent(error);

                        return;
                    }
                };

                match persistence::write_export(day, &markdown) {
                    Ok(path) => {
                        self.dismiss_palette();
                        self.ui.notice = Some(self.text.export_saved(&path.display().to_string()));
                        self.refresh();
                    }
                    Err(error) => {
                        self.ui.palette_error = Some(self.text.export_failed(&error.to_string()));
                        self.rebuild_day();
                    }
                }
            }
        }
    }

    fn finish_intent(&mut self, result: Result<(), AppError>) {
        match result {
            Ok(()) => {
                self.dismiss_palette();
                self.ui.notice = None;
                self.refresh();
            }
            Err(error) => self.fail_intent(error),
        }
    }

    fn fail_intent(&mut self, error: AppError) {
        self.ui.palette_error = Some(compose::error_text(&self.text, &error));
        self.rebuild_day();
    }

    fn resolve_day(&self, day: DayRef) -> Option<DayId> {
        match day {
            DayRef::Selected => Some(self.selected),
            DayRef::Next => self.selected.next(),
        }
    }

    fn planned_block(&self, index: usize) -> Option<(BlockId, Interval)> {
        self.day_model
            .planned_block(index)
            .map(|(block, interval)| (block.id, interval))
    }

    fn palette_start(&self, day: DayId, duration: u16) -> u16 {
        let model = if day == self.selected {
            self.day_model.clone()
        } else {
            self.service
                .load_day(day)
                .ok()
                .flatten()
                .unwrap_or_else(|| DayReadModel::empty(day))
        };

        model.first_free_start(Minutes(duration)).minutes()
    }

    fn capture_idea(&mut self) {
        let title = self.ui.capture.trim().to_owned();

        match self.service.capture_idea(CaptureIdea { title }) {
            Ok(_) => {
                self.ui.capture.clear();
                self.ui.notice = None;
                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn backlog_action(&mut self, source: usize, action: BacklogAction) {
        let Some(task) = self.backlog.get(source).cloned() else {
            return;
        };

        match action {
            BacklogAction::Promote => {
                self.ui.promotion = Some(compose::PromotionDraft {
                    task: task.id,
                    estimate: 25,
                    lane: task.lane_hint.unwrap_or(Lane::Focus),
                });
                self.ui.editor = None;
                self.ui.notice = None;
                self.rebuild_day();
            }
            BacklogAction::Plan => {
                self.plan_task(task.id, None, None);
            }
            BacklogAction::Keystone => {
                let command = SetKeystone {
                    day: self.selected,
                    task: task.id,
                };

                match self.service.set_keystone(command) {
                    Ok(()) => {
                        self.ui.notice = None;
                        self.refresh();
                    }
                    Err(error) => self.show_error(error),
                }
            }
            BacklogAction::Done => match self.service.complete_task(task.id) {
                Ok(()) => {
                    self.ui.notice = None;
                    self.refresh();
                }
                Err(error) => self.show_error(error),
            },
            BacklogAction::Drop => match self.service.drop_task(task.id) {
                Ok(()) => {
                    self.ui.notice = None;
                    self.refresh();
                }
                Err(error) => self.show_error(error),
            },
        }
    }

    fn plan_task(&mut self, task: TaskId, duration: Option<u16>, start: Option<MinuteOfDay>) {
        let Some(task) = self.backlog.iter().find(|entry| entry.id == task).cloned() else {
            return;
        };
        let duration = duration
            .or_else(|| task.estimate.map(|estimate| estimate.0))
            .filter(|minutes| *minutes > 0)
            .unwrap_or(45);
        let duration = duration.clamp(15, self.day_model.window.duration().0.max(15));
        let start = start.map_or_else(|| self.default_start(duration), MinuteOfDay::minutes);

        self.ui.editor = Some(compose::EditorDraft::New(compose::NewBlockDraft {
            task: Some(task.id),
            title: String::new(),
            lane: task.lane_hint.unwrap_or(Lane::Focus),
            start,
            duration,
            kind: BlockKind::Planned,
        }));
        self.ui.promotion = None;
        self.ui.actual = None;
        self.ui.notice = None;
        self.dismiss_palette();
        self.rebuild_day();
    }

    fn begin_new_block(&mut self) {
        let duration = 45;
        let start = self.default_start(duration);

        self.ui.editor = Some(compose::EditorDraft::New(compose::NewBlockDraft {
            task: None,
            title: String::new(),
            lane: Lane::Focus,
            start,
            duration,
            kind: BlockKind::Planned,
        }));
        self.ui.actual = None;
        self.ui.promotion = None;
        self.ui.notice = None;
        self.dismiss_palette();
        self.rebuild_day();
    }

    fn confirm_promotion(&mut self) {
        let Some(draft) = self.ui.promotion else {
            return;
        };
        let command = PromoteIdea {
            task: draft.task,
            estimate: Minutes(draft.estimate),
            lane: draft.lane,
        };

        match self.service.promote_idea(command) {
            Ok(()) => {
                self.ui.promotion = None;
                self.ui.notice = None;
                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn adjust_start(&mut self, delta: i16) {
        if let Some(compose::EditorDraft::New(draft)) = &mut self.ui.editor {
            let maximum = MINUTES_PER_DAY.saturating_sub(draft.duration);
            let step = i32::from(delta) * i32::from(SNAP_MINUTES);
            let next = i32::from(draft.start) + step;

            draft.start = next.clamp(0, i32::from(maximum)) as u16;
            self.rebuild_day();
        }
    }

    fn adjust_duration(&mut self, delta: i16) {
        if let Some(compose::EditorDraft::New(draft)) = &mut self.ui.editor {
            let maximum = MINUTES_PER_DAY.saturating_sub(draft.start);
            let step = i32::from(delta) * i32::from(SNAP_MINUTES);
            let next = i32::from(draft.duration) + step;

            draft.duration = next.clamp(15, i32::from(maximum)) as u16;
            self.rebuild_day();
        }
    }

    /// Opens the inspector for a block and seeds its actual-interval draft.
    fn select_block(&mut self, source: usize) {
        let Some(block) = self.day_model.blocks.get(source) else {
            return;
        };
        let id = block.id;

        self.ui.editor = Some(compose::EditorDraft::Existing(id));
        self.ui.promotion = None;
        self.ui.notice = None;
        self.dismiss_palette();
        self.sync_actual_draft();
        self.rebuild_day();
    }

    /// Refreshes the actual draft from the block's recorded or planned interval.
    fn sync_actual_draft(&mut self) {
        let Some(compose::EditorDraft::Existing(id)) = self.ui.editor else {
            self.ui.actual = None;
            return;
        };
        let interval = self
            .day_model
            .blocks
            .iter()
            .find(|block| block.id == id)
            .and_then(|block| block.actual.or(block.planned));

        self.ui.actual = interval.map(|interval| compose::ActualDraft {
            block: id,
            start: interval.start().minutes(),
            end: interval.end().minutes(),
        });
    }

    fn adjust_actual_start(&mut self, delta: i16) {
        if let Some(draft) = &mut self.ui.actual {
            let step = i32::from(delta) * 5;
            let maximum = draft.end.saturating_sub(5);
            let next = i32::from(draft.start) + step;

            draft.start = next.clamp(0, i32::from(maximum)) as u16;
            self.rebuild_day();
        }
    }

    fn adjust_actual_end(&mut self, delta: i16) {
        if let Some(draft) = &mut self.ui.actual {
            let step = i32::from(delta) * 5;
            let minimum = draft.start.saturating_add(5).min(MINUTES_PER_DAY);
            let next = i32::from(draft.end) + step;

            draft.end = next.clamp(i32::from(minimum), i32::from(MINUTES_PER_DAY)) as u16;
            self.rebuild_day();
        }
    }

    fn record_actual(&mut self) {
        let Some(compose::EditorDraft::Existing(id)) = self.ui.editor else {
            return;
        };
        let Some(draft) = self.ui.actual.filter(|draft| draft.block == id) else {
            return;
        };
        let Ok(interval) = Interval::from_minutes(draft.start, draft.end) else {
            self.show_error(AppError::InvalidInterval);
            return;
        };

        let result = self.service.record_actual(RecordActual {
            day: self.selected,
            block: id,
            interval,
        });

        self.after_block_action(result, false);
    }

    fn shift_day(&mut self, delta: i16) {
        let result = self.service.shift_day(ShiftDay {
            day: self.selected,
            delta,
        });

        self.after_block_action(result, false);
    }

    fn submit_editor(&mut self) {
        let Some(compose::EditorDraft::New(draft)) = self.ui.editor.clone() else {
            return;
        };
        let note = match draft.task {
            Some(_) => None,
            None => {
                let title = draft.title.trim().to_owned();

                if title.is_empty() {
                    self.show_error(AppError::EmptyTitle);
                    return;
                }

                Some(title)
            }
        };
        let end = draft.start.saturating_add(draft.duration);
        let Ok(interval) = Interval::from_minutes(draft.start, end) else {
            self.show_error(AppError::InvalidInterval);
            return;
        };

        let result = match draft.kind {
            BlockKind::Planned => self
                .service
                .plan_block(PlanBlock {
                    day: self.selected,
                    interval,
                    lane: draft.lane,
                    task: draft.task,
                    note,
                })
                .map(|_| ()),
            BlockKind::Actual => self
                .service
                .log_unplanned(LogUnplanned {
                    day: self.selected,
                    interval,
                    lane: draft.lane,
                    task: draft.task,
                    note,
                })
                .map(|_| ()),
        };

        match result {
            Ok(()) => {
                self.ui.editor = None;
                self.ui.notice = None;
                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn handle_block_action(&mut self, action: BlockAction) {
        let Some(compose::EditorDraft::Existing(id)) = self.ui.editor else {
            return;
        };
        let Some(block) = self
            .day_model
            .blocks
            .iter()
            .find(|block| block.id == id)
            .cloned()
        else {
            return;
        };

        match action {
            BlockAction::StartNow => {
                let result = self.service.start_block(StartBlock {
                    day: self.selected,
                    block: id,
                    at: self.now_minute(),
                });

                self.after_block_action(result, false);
            }
            BlockAction::StopNow => {
                let result = self.service.stop_block(StopBlock {
                    day: self.selected,
                    block: id,
                    at: self.now_minute(),
                });

                self.after_block_action(result, false);
            }
            BlockAction::MoveEarlier
            | BlockAction::MoveLater
            | BlockAction::Longer
            | BlockAction::Shorter => {
                let Some(planned) = block.planned else {
                    self.show_error(AppError::BlockNotFound);
                    return;
                };
                let start = i32::from(planned.start().minutes());
                let end = i32::from(planned.end().minutes());
                let bounds = match action {
                    BlockAction::MoveEarlier if start >= i32::from(SNAP_MINUTES) => Some((
                        start - i32::from(SNAP_MINUTES),
                        end - i32::from(SNAP_MINUTES),
                    )),
                    BlockAction::MoveLater if end <= i32::from(MINUTES_PER_DAY - SNAP_MINUTES) => {
                        Some((
                            start + i32::from(SNAP_MINUTES),
                            end + i32::from(SNAP_MINUTES),
                        ))
                    }
                    BlockAction::Longer if end <= i32::from(MINUTES_PER_DAY - SNAP_MINUTES) => {
                        Some((start, end + i32::from(SNAP_MINUTES)))
                    }
                    BlockAction::Shorter if end - start > i32::from(SNAP_MINUTES) => {
                        Some((start, end - i32::from(SNAP_MINUTES)))
                    }
                    _ => None,
                };
                let Some((new_start, new_end)) = bounds else {
                    self.show_error(AppError::InvalidInterval);
                    return;
                };
                let Ok(interval) = Interval::from_minutes(new_start as u16, new_end as u16) else {
                    self.show_error(AppError::InvalidInterval);
                    return;
                };

                let result = match action {
                    BlockAction::Longer | BlockAction::Shorter => {
                        self.service.resize_block(ResizeBlock {
                            day: self.selected,
                            block: id,
                            interval,
                        })
                    }
                    _ => self.service.move_block(MoveBlock {
                        day: self.selected,
                        block: id,
                        interval,
                        reason: MoveReason::Manual,
                    }),
                };

                self.after_block_action(result, false);
            }
            BlockAction::MarkDone => {
                let result = self.service.mark_block(MarkBlock {
                    day: self.selected,
                    block: id,
                    outcome: Outcome::Done,
                });

                self.after_block_action(result, true);
            }
            BlockAction::Drop => {
                let result = self.service.mark_block(MarkBlock {
                    day: self.selected,
                    block: id,
                    outcome: Outcome::Dropped,
                });

                self.after_block_action(result, true);
            }
        }
    }

    fn commit_block_drag(&mut self, source: usize, kind: BlockDragKind, start: u16, end: u16) {
        let Some(block) = self.day_model.blocks.get(source) else {
            return;
        };
        let block = block.id;
        let Ok(interval) = Interval::from_minutes(start, end) else {
            return;
        };

        let result = match kind {
            BlockDragKind::Move => self.service.move_block(MoveBlock {
                day: self.selected,
                block,
                interval,
                reason: MoveReason::Manual,
            }),
            BlockDragKind::ResizeStart | BlockDragKind::ResizeEnd => {
                self.service.resize_block(ResizeBlock {
                    day: self.selected,
                    block,
                    interval,
                })
            }
        };

        self.after_block_action(result, false);
    }

    fn after_block_action(&mut self, result: Result<(), AppError>, close: bool) {
        match result {
            Ok(()) => {
                if close {
                    self.ui.editor = None;
                }

                self.ui.notice = None;
                self.refresh();
                self.sync_actual_draft();
                self.rebuild_day();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn show_error(&mut self, error: AppError) {
        self.ui.notice = Some(compose::error_text(&self.text, &error));
        self.rebuild_day();
    }

    fn rebuild_day(&mut self) {
        self.day = compose::day_view(
            &self.text,
            &self.day_model,
            self.drawer_tab,
            compose::DayData {
                today: self.today,
                now: self.service.now(),
                backlog: &self.backlog,
                guardian: &self.guardian,
                ui: &self.ui,
            },
        );
    }

    fn default_start(&self, duration: u16) -> u16 {
        self.day_model.first_free_start(Minutes(duration)).minutes()
    }

    fn now_minute(&self) -> MinuteOfDay {
        let now = self.service.now();

        MinuteOfDay::from_clock(now.hour(), now.minute()).unwrap_or(MinuteOfDay::MIDNIGHT)
    }

    fn open_day(&mut self, day: DayId) {
        if let Err(error) = self.service.open_day(day) {
            eprintln!("could not open {day}: {error}");
        }
    }

    fn shutdown_day(&mut self) {
        let command = ShutdownDay {
            day: self.selected,
            note: Some(self.ui.shutdown_note.clone()),
            policy: domain_policy(self.ui.shutdown_policy),
        };

        match self.service.shutdown_day(command) {
            Ok(()) => {
                self.ui.shutdown_note.clear();
                self.ui.shutdown_policy = ShutdownPolicy::MoveToTomorrow;
                self.ui.editor = None;
                self.ui.promotion = None;
                self.ui.notice = None;

                if let Some(next) = self.selected.next() {
                    self.selected = next;
                    self.ui.draft_hidden = false;
                    self.drawer_tab = DrawerTab::Backlog;
                    self.open_day(next);
                }

                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    fn confirm_morning(&mut self) {
        match self
            .service
            .confirm_morning(ConfirmMorning { day: self.selected })
        {
            Ok(()) => {
                self.ui.draft_hidden = false;
                self.ui.notice = None;
                self.refresh();
            }
            Err(error) => self.show_error(error),
        }
    }

    /// Opens the floating drawer on `tab`.
    ///
    /// The docked drawer ignores the open flag, so the same message works on every width.
    fn open_drawer(&mut self, tab: DrawerTab) {
        self.ui.drawer_open = true;
        self.drawer_tab = tab;
        self.ui.shortcuts_open = false;
        self.dismiss_palette();
        self.ui.editor = None;
        self.ui.actual = None;
        self.ui.promotion = None;
        self.ui.notice = None;
        self.rebuild_day();
    }

    fn set_drawer(&mut self, tab: DrawerTab) {
        if self.drawer_tab == tab
            && tab != DrawerTab::Guardian
            && self.ui.editor.is_none()
            && self.ui.promotion.is_none()
            && !self.ui.shortcuts_open
            && !self.ui.palette_open
        {
            return;
        }

        self.drawer_tab = tab;
        self.ui.shortcuts_open = false;
        self.dismiss_palette();
        self.ui.editor = None;
        self.ui.actual = None;
        self.ui.promotion = None;
        self.ui.notice = None;
        self.refresh();
    }

    fn refresh(&mut self) {
        if self.drawer_tab == DrawerTab::Guardian || self.week_guardian_open {
            if let Err(error) = self.service.evaluate_guardian(self.selected) {
                eprintln!("could not evaluate the guardian: {error}");
            }
        }

        match Snapshot::load(
            &self.text,
            &self.service,
            self.today,
            self.selected,
            self.drawer_tab,
            self.week_guardian_open,
            &self.ui,
        ) {
            Ok(snapshot) => {
                self.backlog = snapshot.backlog;
                self.guardian = snapshot.guardian;
                self.week_model = snapshot.week_model;
                self.week = snapshot.week;
                self.day_model = snapshot.day_model;
                self.day = snapshot.day;
            }
            Err(error) => eprintln!("could not reload the read models: {error}"),
        }
    }
}

fn load_text() -> compose::Text {
    let path = verdant_config::config_path();

    if let Err(error) = verdant_config::install_default(&path) {
        eprintln!("could not write the default config: {error}");
    }

    let config = match Config::load(&path) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("could not read {}: {error}", path.display());
            Config::default()
        }
    };

    compose::Text::new(&config).expect("load the embedded translations")
}

fn window_size() -> Size {
    std::env::var("VERDANT_WINDOW")
        .ok()
        .and_then(|value| parse_size(&value))
        .unwrap_or(Size::new(1280.0, 800.0))
}

fn min_size() -> Option<Size> {
    // A screenshot request may deliberately use a narrow window to review the 2×4
    // fallback; the product minimum only applies to the interactive preview.
    if std::env::var_os("VERDANT_WINDOW").is_some() {
        None
    } else {
        Some(Size::new(1024.0, 680.0))
    }
}

fn parse_size(value: &str) -> Option<Size> {
    let (width, height) = value.split_once('x')?;

    Some(Size::new(
        width.trim().parse().ok()?,
        height.trim().parse().ok()?,
    ))
}

/// A keyboard shortcut the composition root understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shortcut {
    /// Close the topmost surface or return to the resting pane.
    Escape,
    /// Move focus to the next text field.
    FocusNext,
    /// Move focus to the previous text field.
    FocusPrevious,
    /// Move the inspected block 15 minutes earlier.
    NudgeEarlier,
    /// Move the inspected block 15 minutes later.
    NudgeLater,
}

/// A single-key action that must wait until no text field owns the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyAction {
    /// Show or hide the shortcut sheet.
    ToggleShortcuts,
    /// Show or hide the command palette.
    Palette,
    /// Open the new-block form.
    NewBlock,
    /// Open the backlog pane.
    Backlog,
    /// Open the shutdown pane.
    Shutdown,
    /// Open the guardian pane.
    Guardian,
    /// Widen the timeline by one zoom stop.
    ZoomIn,
    /// Tighten the timeline by one zoom stop.
    ZoomOut,
    /// Return the timeline to the default zoom.
    ZoomReset,
}

fn shortcut(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<Shortcut> {
    match key.as_ref() {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Shortcut::Escape),
        keyboard::Key::Named(keyboard::key::Named::Tab)
            if !modifiers.control() && !modifiers.alt() =>
        {
            Some(if modifiers.shift() {
                Shortcut::FocusPrevious
            } else {
                Shortcut::FocusNext
            })
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Some(Shortcut::NudgeEarlier),
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => Some(Shortcut::NudgeLater),
        _ => None,
    }
}

/// Maps a printable key to a page action that must not fire while typing.
fn single_key(key: &keyboard::Key, modifiers: keyboard::Modifiers) -> Option<KeyAction> {
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }

    let keyboard::Key::Character(value) = key.as_ref() else {
        return None;
    };

    match value {
        "?" => Some(KeyAction::ToggleShortcuts),
        "/" => Some(KeyAction::Palette),
        "n" => Some(KeyAction::NewBlock),
        "b" => Some(KeyAction::Backlog),
        "s" => Some(KeyAction::Shutdown),
        "g" => Some(KeyAction::Guardian),
        "+" | "=" => Some(KeyAction::ZoomIn),
        "-" => Some(KeyAction::ZoomOut),
        "0" => Some(KeyAction::ZoomReset),
        _ => None,
    }
}

/// Whether a text field currently owns the keyboard.
///
/// Text inputs are the only focusable widgets in the day page, so a single traversal is
/// enough to keep letter keys from becoming shortcuts while the user types.
struct AnyFieldFocused {
    focused: bool,
}

impl iced::advanced::widget::operation::Operation<bool> for AnyFieldFocused {
    fn traverse(
        &mut self,
        operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::operation::Operation<bool>),
    ) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&iced::widget::Id>,
        _bounds: Rectangle,
        state: &mut dyn Focusable,
    ) {
        self.focused |= state.is_focused();
    }

    fn finish(&self) -> WidgetOutcome<bool> {
        WidgetOutcome::Some(self.focused)
    }
}

fn any_field_focused() -> Task<bool> {
    iced::advanced::widget::operate(AnyFieldFocused { focused: false })
}

/// Runs a single-key action only when no text field has focus.
fn guarded(action: KeyAction) -> Task<Message> {
    any_field_focused().then(move |focused| {
        if focused {
            Task::none()
        } else {
            Task::done(Message::KeyAction(action))
        }
    })
}

fn domain_lane(lane: verdant_ui::theme::Lane) -> Lane {
    match lane {
        verdant_ui::theme::Lane::Focus => Lane::Focus,
        verdant_ui::theme::Lane::Shallow => Lane::Shallow,
        verdant_ui::theme::Lane::Rest => Lane::Rest,
    }
}

fn domain_policy(policy: ShutdownPolicy) -> UnresolvedPolicy {
    match policy {
        ShutdownPolicy::MoveToTomorrow => UnresolvedPolicy::MoveToTomorrow,
        ShutdownPolicy::Drop => UnresolvedPolicy::Drop,
        ShutdownPolicy::Keep => UnresolvedPolicy::Keep,
    }
}

fn env_flag(name: &str) -> bool {
    std::env::var(name)
        .map(|value| matches!(value.as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

fn save_screenshot(path: &Path, screenshot: &window::Screenshot) -> Result<(), String> {
    let size = tiny_skia::IntSize::from_wh(screenshot.size.width, screenshot.size.height)
        .ok_or_else(|| "empty screenshot".to_owned())?;

    let pixmap = tiny_skia::Pixmap::from_vec(screenshot.rgba.to_vec(), size)
        .ok_or_else(|| "screenshot buffer has the wrong length".to_owned())?;

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
    }

    pixmap.save_png(path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::keyboard::key::Named;

    fn named(key: Named) -> keyboard::Key {
        keyboard::Key::Named(key)
    }

    #[test]
    fn startup_flags_parse_and_reject_missing_values() {
        assert_eq!(parse_args(["--help".to_owned()]), Ok(Startup::Help));
        assert_eq!(parse_args(["-V".to_owned()]), Ok(Startup::Version));
        assert_eq!(
            parse_args([
                "--db".to_owned(),
                "/tmp/a.db".to_owned(),
                "--config=/tmp/a.toml".to_owned(),
            ]),
            Ok(Startup::Run {
                db: Some(PathBuf::from("/tmp/a.db")),
                config: Some(PathBuf::from("/tmp/a.toml")),
            })
        );
        assert_eq!(
            parse_args(Vec::<String>::new()),
            Ok(Startup::Run {
                db: None,
                config: None,
            })
        );
        assert_eq!(
            parse_args(["--doctor".to_owned()]),
            Ok(Startup::Doctor {
                db: None,
                config: None,
            })
        );
        assert_eq!(
            parse_args([
                "--doctor".to_owned(),
                "--db=/tmp/a.db".to_owned(),
                "--config".to_owned(),
                "/tmp/a.toml".to_owned(),
            ]),
            Ok(Startup::Doctor {
                db: Some(PathBuf::from("/tmp/a.db")),
                config: Some(PathBuf::from("/tmp/a.toml")),
            })
        );
        assert!(parse_args(["--db".to_owned()]).is_err());
        assert!(parse_args(["--unknown".to_owned()]).is_err());
        assert!(parse_args(["--config".to_owned()]).is_err());
        assert!(parse_args(["--db=".to_owned()]).is_err());
        assert!(parse_args(["--config=".to_owned()]).is_err());
    }

    #[test]
    fn onboarding_window_steps_clamp_to_midnight() {
        // Start earlier may lengthen the window and stops at midnight.
        assert_eq!(adjust_window(420, 1380, true, true), (390, 1380));
        assert_eq!(adjust_window(0, 1380, true, true), (0, 1380));
        // Start later keeps at least four hours.
        assert_eq!(adjust_window(420, 1380, true, false), (450, 1380));
        assert_eq!(adjust_window(1140, 1380, true, false), (1140, 1380));
        // End earlier keeps at least four hours.
        assert_eq!(adjust_window(420, 1380, false, true), (420, 1350));
        assert_eq!(adjust_window(420, 660, false, true), (420, 660));
        // End later stops at the end of the day.
        assert_eq!(adjust_window(420, 1380, false, false), (420, 1410));
        assert_eq!(adjust_window(420, 1440, false, false), (420, 1440));
    }

    #[test]
    fn escape_always_maps() {
        assert_eq!(
            shortcut(&named(Named::Escape), keyboard::Modifiers::default()),
            Some(Shortcut::Escape)
        );
    }

    #[test]
    fn tab_moves_focus_and_shift_reverses_it() {
        assert_eq!(
            shortcut(&named(Named::Tab), keyboard::Modifiers::default()),
            Some(Shortcut::FocusNext)
        );
        assert_eq!(
            shortcut(&named(Named::Tab), keyboard::Modifiers::SHIFT),
            Some(Shortcut::FocusPrevious)
        );
    }

    #[test]
    fn tab_with_a_command_modifier_is_left_to_the_system() {
        assert_eq!(
            shortcut(&named(Named::Tab), keyboard::Modifiers::CTRL),
            None
        );
        assert_eq!(shortcut(&named(Named::Tab), keyboard::Modifiers::ALT), None);
    }

    #[test]
    fn arrows_nudge_the_inspected_block() {
        assert_eq!(
            shortcut(&named(Named::ArrowUp), keyboard::Modifiers::default()),
            Some(Shortcut::NudgeEarlier)
        );
        assert_eq!(
            shortcut(&named(Named::ArrowDown), keyboard::Modifiers::default()),
            Some(Shortcut::NudgeLater)
        );
    }

    #[test]
    fn ordinary_typing_is_not_a_shortcut() {
        assert_eq!(
            shortcut(
                &keyboard::Key::Character("a".into()),
                keyboard::Modifiers::default()
            ),
            None
        );
    }

    fn character(value: &str) -> keyboard::Key {
        keyboard::Key::Character(value.into())
    }

    #[test]
    fn single_letters_map_to_page_actions() {
        let plain = keyboard::Modifiers::default();

        assert_eq!(
            single_key(&character("?"), plain),
            Some(KeyAction::ToggleShortcuts)
        );
        assert_eq!(single_key(&character("/"), plain), Some(KeyAction::Palette));
        assert_eq!(
            single_key(&character("n"), plain),
            Some(KeyAction::NewBlock)
        );
        assert_eq!(single_key(&character("b"), plain), Some(KeyAction::Backlog));
        assert_eq!(
            single_key(&character("s"), plain),
            Some(KeyAction::Shutdown)
        );
        assert_eq!(
            single_key(&character("g"), plain),
            Some(KeyAction::Guardian)
        );
    }

    #[test]
    fn zoom_keys_map_to_zoom_actions() {
        let plain = keyboard::Modifiers::default();

        assert_eq!(single_key(&character("+"), plain), Some(KeyAction::ZoomIn));
        assert_eq!(single_key(&character("="), plain), Some(KeyAction::ZoomIn));
        assert_eq!(single_key(&character("-"), plain), Some(KeyAction::ZoomOut));
        assert_eq!(
            single_key(&character("0"), plain),
            Some(KeyAction::ZoomReset)
        );
    }

    #[test]
    fn command_letters_are_left_to_the_system() {
        let modified = keyboard::Modifiers::CTRL;

        assert_eq!(single_key(&character("n"), modified), None);
        assert_eq!(single_key(&character("+"), modified), None);
    }

    #[test]
    fn uppercase_letters_do_not_trigger_shortcuts() {
        assert_eq!(
            single_key(&character("N"), keyboard::Modifiers::SHIFT),
            None
        );
    }
}
