//! End-to-end checks for the headless binary.
//!
//! Each test gets its own database and config under the system temporary directory, so
//! tests stay independent and never touch a real Verdant store.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use time::macros::datetime;
use verdant_app::memory::{FixedClock, SeqIdGen};
use verdant_app::{AppService, CaptureIdea};
use verdant_store_sqlite::SqliteStore;

const BIN: &str = env!("CARGO_BIN_EXE_verdant-cli");
const DAY: &str = "2026-11-19";

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after the epoch")
            .as_nanos();
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("verdant-cli-{}-{nanos}-{id}", std::process::id()));

        fs::create_dir_all(&root).expect("sandbox directory");

        Self { root }
    }

    fn db(&self) -> PathBuf {
        self.root.join("verdant.db")
    }

    fn config(&self, language: &str) -> PathBuf {
        let path = self.root.join(format!("config-{language}.toml"));

        fs::write(&path, format!("[ui]\nlanguage = \"{language}\"\n")).expect("config file");

        path
    }

    fn run(&self, config: &Path, arguments: &[&str]) -> Output {
        Command::new(BIN)
            .arg("--db")
            .arg(self.db())
            .arg("--config")
            .arg(config)
            .args(arguments)
            .output()
            .expect("run verdant-cli")
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn seed(sandbox: &Sandbox, config: &Path) {
    // Seed through the binary, not an in-process store. Parallel tests spawn children,
    // and a fork can briefly inherit a locked descriptor; keeping every store in a child
    // process makes the following writer commands deterministic.
    let planned = sandbox.run(
        config,
        &["--day", DAY, "run", r#"plan "Draft" 1h30m at 09:00"#],
    );

    assert!(planned.status.success(), "stderr: {}", stderr(&planned));

    let captured = sandbox.run(config, &["--day", DAY, "run", r#"add "Read the brief""#]);

    assert!(captured.status.success(), "stderr: {}", stderr(&captured));
}

fn wait_for(path: &Path, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);

    loop {
        let text = fs::read_to_string(path).unwrap_or_default();

        if text.contains(needle) {
            return;
        }

        assert!(
            Instant::now() < deadline,
            "timed out waiting for {needle:?} in {text}"
        );

        thread::sleep(Duration::from_millis(50));
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("utf-8 stdout")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("utf-8 stderr")
}

#[test]
fn status_reports_one_day_with_the_shared_copy() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.starts_with("Thu 19\n"), "{text}");
    assert!(text.contains("November · Week 47\n"), "{text}");
    assert!(text.contains("Open\n"), "{text}");
    assert!(text.contains("No keystone\n"), "{text}");
    assert!(text.contains("Planned 1h 30m\n"), "{text}");
    assert!(text.contains("Actual 0\n"), "{text}");
    assert!(text.contains("Buffer 14h 30m\n"), "{text}");
    assert!(text.contains("Backlog: 1 open\n"), "{text}");
    assert!(text.contains("Events: 3\n"), "{text}");
}

#[test]
fn status_json_is_machine_readable() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "status", "--json"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let document: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("valid JSON");

    assert_eq!(document["date"], DAY);
    assert_eq!(document["week"], 47);
    assert_eq!(document["has_events"], true);
    assert_eq!(document["window"]["start"], 7 * 60);
    assert_eq!(document["window"]["end"], 23 * 60);
    assert_eq!(document["planned_minutes"], 90);
    assert_eq!(document["actual_minutes"], 0);
    assert_eq!(document["buffer_minutes"], 14 * 60 + 30);
    assert_eq!(document["break_minutes"], 0);
    assert_eq!(document["unplanned_minutes"], 0);
    assert_eq!(document["backlog_open"], 1);
    assert_eq!(document["events"], 3);
    assert!(document["keystone"].is_null());
    assert!(document["closed_at"].is_null());
}

#[test]
fn status_follow_redraws_when_the_store_changes() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let mut writer = AppService::new(
        Box::new(SqliteStore::open(sandbox.db()).expect("writer")),
        Box::new(FixedClock::new(datetime!(2026-11-19 14:32 UTC))),
        Box::new(SeqIdGen::new()),
    );

    let log = sandbox.root.join("follow.log");
    let stdout = fs::File::create(&log).expect("follow log");
    let mut child = Command::new(BIN)
        .arg("--db")
        .arg(sandbox.db())
        .arg("--config")
        .arg(&config)
        .arg("--day")
        .arg(DAY)
        .args(["status", "--follow", "--interval", "1"])
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn follow");

    wait_for(&log, "Events: 3\n");

    writer
        .capture_idea(CaptureIdea {
            title: "New idea".to_owned(),
        })
        .expect("captured");

    wait_for(&log, "Events: 4\n");

    child.kill().expect("stop follow");
    let output = child.wait_with_output().expect("follow exit");

    assert!(stderr(&output).is_empty(), "stderr: {}", stderr(&output));

    let text = fs::read_to_string(&log).expect("follow output");

    assert!(text.contains("Backlog: 1 open\n"), "{text}");
    assert!(text.contains("Backlog: 2 open\n"), "{text}");
    assert!(text.contains("Events: 3\n"), "{text}");
    assert!(text.contains("Events: 4\n"), "{text}");
}

#[test]
fn follow_notice_reports_a_closed_day_once() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let log = sandbox.root.join("follow.log");
    let stdout = fs::File::create(&log).expect("follow log");
    let mut child = Command::new(BIN)
        .arg("--db")
        .arg(sandbox.db())
        .arg("--config")
        .arg(&config)
        .arg("--day")
        .arg(DAY)
        .args(["status", "--follow", "--notice", "--interval", "1"])
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn follow");

    wait_for(&log, "Events: 3\n");

    let closed = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--at",
            "18:00",
        ],
    );

    assert!(closed.status.success(), "stderr: {}", stderr(&closed));

    wait_for(&log, "The day closed at 18:00.\n");

    child.kill().expect("stop follow");
    let output = child.wait_with_output().expect("follow exit");

    assert!(stderr(&output).is_empty(), "stderr: {}", stderr(&output));

    let text = fs::read_to_string(&log).expect("follow output");

    assert_eq!(
        text.matches("The day closed at 18:00.").count(),
        1,
        "{text}"
    );
}

#[test]
fn follow_notice_reports_an_exhausted_buffer_once() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let log = sandbox.root.join("follow.log");
    let stdout = fs::File::create(&log).expect("follow log");
    let mut child = Command::new(BIN)
        .arg("--db")
        .arg(sandbox.db())
        .arg("--config")
        .arg(&config)
        .arg("--day")
        .arg(DAY)
        .args(["status", "--follow", "--notice", "--interval", "1"])
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn follow");

    wait_for(&log, "Events: 3\n");

    let morning = sandbox.run(
        &config,
        &["--day", DAY, "run", r#"plan "Morning" 2h at 07:00"#],
    );

    assert!(morning.status.success(), "stderr: {}", stderr(&morning));

    let rest = sandbox.run(
        &config,
        &["--day", DAY, "run", r#"plan "Long" 12h30m at 10:30"#],
    );

    assert!(rest.status.success(), "stderr: {}", stderr(&rest));

    wait_for(&log, "The day has no buffer left.\n");

    child.kill().expect("stop follow");
    let output = child.wait_with_output().expect("follow exit");

    assert!(stderr(&output).is_empty(), "stderr: {}", stderr(&output));

    let text = fs::read_to_string(&log).expect("follow output");

    assert_eq!(
        text.matches("The day has no buffer left.").count(),
        1,
        "{text}"
    );
}

#[test]
fn follow_is_status_only_and_interval_needs_follow() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let outside = sandbox.run(&config, &["--day", DAY, "export", "--follow"]);

    assert_eq!(outside.status.code(), Some(2));
    assert!(stderr(&outside).contains("--follow only applies to status"));

    let interval = sandbox.run(&config, &["--day", DAY, "status", "--interval", "2"]);

    assert_eq!(interval.status.code(), Some(2));
    assert!(stderr(&interval).contains("--interval needs --follow"));

    let invalid = sandbox.run(
        &config,
        &["--day", DAY, "status", "--follow", "--interval", "0"],
    );

    assert_eq!(invalid.status.code(), Some(2));
    assert!(stderr(&invalid).contains("invalid interval"));

    let notice = sandbox.run(&config, &["--day", DAY, "status", "--notice"]);

    assert_eq!(notice.status.code(), Some(2));
    assert!(stderr(&notice).contains("--notice needs --follow"));

    let json = sandbox.run(
        &config,
        &["--day", DAY, "status", "--follow", "--notice", "--json"],
    );

    assert_eq!(json.status.code(), Some(2));
    assert!(stderr(&json).contains("--notice cannot be used with --json"));
}

#[test]
fn follow_survives_a_store_that_is_not_ready_yet() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    // A zero-byte file is a valid SQLite database with no schema. A monitor started before
    // the app sees it, reports the read failure once, and recovers when the writer migrates.
    fs::write(sandbox.db(), b"").expect("empty database");

    let log = sandbox.root.join("follow.log");
    let errors = sandbox.root.join("follow.err");
    let stdout = fs::File::create(&log).expect("follow log");
    let stderr_file = fs::File::create(&errors).expect("follow stderr");
    let mut child = Command::new(BIN)
        .arg("--db")
        .arg(sandbox.db())
        .arg("--config")
        .arg(&config)
        .arg("--day")
        .arg(DAY)
        .args(["status", "--follow", "--interval", "1"])
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .expect("spawn follow");

    wait_for(&errors, "verdant-cli:");

    seed(&sandbox, &config);

    wait_for(&log, "Events: 3\n");

    child.kill().expect("stop follow");
    child.wait().expect("follow exit");

    let text = fs::read_to_string(&log).expect("follow output");
    let errors = fs::read_to_string(&errors).expect("follow stderr");

    assert!(text.contains("Planned 1h 30m\n"), "{text}");
    assert!(text.contains("Backlog: 1 open\n"), "{text}");
    assert!(errors.contains("verdant-cli:"), "{errors}");
}

#[test]
fn export_prints_the_fixed_markdown_template() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "export"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.starts_with("# Thu 19\n"), "{text}");
    assert!(
        text.contains("## Plan\n\n- [ ] 09:00 – 10:30 · Focus · Draft\n"),
        "{text}"
    );
    assert!(
        text.contains("## Actual\n\n_No time recorded._\n"),
        "{text}"
    );
    assert!(text.contains("- Buffer: 14h 30m\n"), "{text}");
}

#[test]
fn export_writes_a_file_and_creates_its_directory() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");
    let destination = sandbox.root.join("nested").join("day.md");

    seed(&sandbox, &config);

    let output = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "export",
            "--out",
            destination.to_str().expect("utf-8 path"),
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Saved to "));

    let markdown = fs::read_to_string(destination).expect("export file");

    assert!(markdown.starts_with("# Thu 19\n"), "{markdown}");
}

#[test]
fn rebuild_replays_the_log_and_keeps_the_day_readable() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let rebuild = sandbox.run(&config, &["rebuild"]);

    assert!(rebuild.status.success(), "stderr: {}", stderr(&rebuild));
    assert!(stdout(&rebuild).contains("Projections rebuilt from 3 events."));

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(status.status.success(), "stderr: {}", stderr(&status));
    assert!(stdout(&status).contains("Planned 1h 30m\n"));
}

#[test]
fn run_captures_an_idea_from_the_palette_grammar() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "run", r#"add "Sketch the nook""#]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains(r#"Captured "Sketch the nook" in the backlog."#));

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(stdout(&status).contains("Backlog: 2 open\n"));
}

#[test]
fn run_plans_and_moves_with_the_same_use_cases() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let plan = sandbox.run(
        &config,
        &["--day", DAY, "run", r#"add "Review PR" 30m tomorrow"#],
    );

    assert!(plan.status.success(), "stderr: {}", stderr(&plan));
    assert!(stdout(&plan).contains(r#"Planned "Review PR""#));

    let tomorrow = sandbox.run(&config, &["--day", "2026-11-20", "status"]);

    assert!(stdout(&tomorrow).contains("Planned 30m\n"));

    let moved = sandbox.run(&config, &["--day", DAY, "run", "move block 1 to 11:00"]);
    let renamed = sandbox.run(
        &config,
        &["--day", DAY, "run", r#"rename block 1 to "Final draft""#],
    );

    assert!(moved.status.success(), "stderr: {}", stderr(&moved));
    assert!(stdout(&moved).contains("Moved the block to 11:00–12:30."));
    assert!(renamed.status.success(), "stderr: {}", stderr(&renamed));

    let export = sandbox.run(&config, &["--day", DAY, "export"]);

    assert!(stdout(&export).contains("- [ ] 11:00 – 12:30 · Focus · Final draft\n"));
}

#[test]
fn run_drops_backlog_tasks_and_reports_missing_ones() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let not_a_mission = sandbox.run(&config, &["--day", DAY, "run", "done mission 1"]);

    assert_eq!(not_a_mission.status.code(), Some(1));
    assert!(
        stderr(&not_a_mission).contains("task is not a mission"),
        "{}",
        stderr(&not_a_mission)
    );

    let dropped = sandbox.run(&config, &["--day", DAY, "run", "drop idea 1"]);

    assert!(dropped.status.success(), "stderr: {}", stderr(&dropped));
    assert!(
        stdout(&dropped).contains(r#"Dropped "Read the brief"."#),
        "{}",
        stdout(&dropped)
    );

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(stdout(&status).contains("Backlog: 0 open\n"));

    let missing = sandbox.run(&config, &["--day", DAY, "run", "done mission 9"]);

    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).contains("that task is not in the backlog"),
        "{}",
        stderr(&missing)
    );
}

#[test]
fn run_records_a_break_and_reports_it_in_json() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "run", "start break 10m"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Recorded a 10m break."));

    let status = sandbox.run(&config, &["--day", DAY, "status", "--json"]);
    let document: serde_json::Value = serde_json::from_str(&stdout(&status)).expect("valid JSON");

    assert_eq!(document["break_minutes"], 10);
}

#[test]
fn run_rejects_interface_only_commands_and_bad_grammar() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let interface = sandbox.run(&config, &["--day", DAY, "run", "open backlog"]);
    let grammar = sandbox.run(&config, &["--day", DAY, "run", "add"]);

    assert_eq!(interface.status.code(), Some(1));
    assert!(stderr(&interface).contains("That command only works in the app."));

    assert_eq!(grammar.status.code(), Some(1));
    assert!(stderr(&grammar).contains("Put the title in quotes."));
}

#[test]
fn read_only_commands_run_while_the_app_holds_the_store() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    // Seed through the binary so no descriptor for this database survives in the test
    // process. Parallel tests spawn children, and a fork can briefly inherit a locked
    // descriptor from another test, which would make the writer open below flaky.
    let planned = sandbox.run(
        &config,
        &["--day", DAY, "run", r#"plan "Draft" 1h30m at 09:00"#],
    );

    assert!(planned.status.success(), "stderr: {}", stderr(&planned));

    let _writer = SqliteStore::open(sandbox.db()).expect("app holds the store");

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(status.status.success(), "stderr: {}", stderr(&status));
    assert!(stdout(&status).contains("Planned 1h 30m\n"));

    let export = sandbox.run(&config, &["--day", DAY, "export", "--week"]);

    assert!(export.status.success(), "stderr: {}", stderr(&export));
    assert!(stdout(&export).contains("# Thu 19\n"));

    let write = sandbox.run(&config, &["--day", DAY, "run", r#"add "Blocked""#]);

    assert_eq!(write.status.code(), Some(1));
    assert!(stderr(&write).contains("already open in another process"));
}

#[test]
fn status_on_a_missing_database_stays_read_only() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let output = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("No events for this day.\n"));
    assert!(!sandbox.db().exists(), "status must not create the store");
}

#[test]
fn export_week_joins_each_day_with_events() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let planned = sandbox.run(
        &config,
        &["--day", "2026-11-18", "run", r#"add "Prep the brief" 30m"#],
    );

    assert!(planned.status.success(), "stderr: {}", stderr(&planned));

    let output = sandbox.run(&config, &["--day", DAY, "export", "--week"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let markdown = stdout(&output);

    assert!(
        markdown.starts_with("# Week 47 · 2026\n\n16 – 22 November\n\n"),
        "{markdown}"
    );
    assert!(markdown.contains("---\n\n# Wed 18\n"), "{markdown}");
    assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
    assert!(!markdown.contains("# Fri 20"), "{markdown}");
    assert!(markdown.contains("- [ ] 07:00 – 07:30 · Focus · Prep the brief\n"));
    assert!(markdown.contains("- [ ] 09:00 – 10:30 · Focus · Draft\n"));
}

#[test]
fn export_week_writes_a_digest_and_handles_an_empty_week() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let empty = sandbox.run(&config, &["--day", DAY, "export", "--week"]);

    assert!(empty.status.success(), "stderr: {}", stderr(&empty));
    assert!(stdout(&empty).contains("_Nothing was recorded this week._"));

    seed(&sandbox, &config);

    let path = sandbox.root.join("notes").join("week-47.md");
    let output = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "export",
            "--week",
            "--out",
            path.to_str().expect("utf-8 path"),
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Saved to "));

    let markdown = fs::read_to_string(&path).expect("weekly digest");

    assert!(markdown.starts_with("# Week 47 · 2026\n"), "{markdown}");
    assert!(markdown.contains("# Thu 19\n"), "{markdown}");
}

#[test]
fn export_month_joins_each_day_with_events() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let november = sandbox.run(
        &config,
        &[
            "--day",
            "2026-11-02",
            "run",
            r#"plan "Prep the brief" 30m at 07:00"#,
        ],
    );

    assert!(november.status.success(), "stderr: {}", stderr(&november));

    let december = sandbox.run(
        &config,
        &[
            "--day",
            "2026-12-01",
            "run",
            r#"plan "December work" 30m at 09:00"#,
        ],
    );

    assert!(december.status.success(), "stderr: {}", stderr(&december));

    let output = sandbox.run(&config, &["--day", DAY, "export", "--month"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let markdown = stdout(&output);

    assert!(markdown.starts_with("# November 2026\n\n"), "{markdown}");
    assert!(markdown.contains("---\n\n# Mon 2\n"), "{markdown}");
    assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
    assert!(!markdown.contains("December work"), "{markdown}");
    assert!(markdown.contains("- [ ] 07:00 – 07:30 · Focus · Prep the brief\n"));
    assert!(markdown.contains("- [ ] 09:00 – 10:30 · Focus · Draft\n"));
}

#[test]
fn export_month_writes_a_digest_and_handles_an_empty_month() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let empty = sandbox.run(&config, &["--day", "2026-02-10", "export", "--month"]);

    assert!(empty.status.success(), "stderr: {}", stderr(&empty));
    assert!(stdout(&empty).starts_with("# February 2026\n\n"));
    assert!(stdout(&empty).contains("_Nothing was recorded this month._"));

    let last = sandbox.run(
        &config,
        &[
            "--day",
            "2026-12-31",
            "run",
            r#"plan "Year end" 30m at 09:00"#,
        ],
    );

    assert!(last.status.success(), "stderr: {}", stderr(&last));

    let path = sandbox.root.join("notes").join("month.md");
    let output = sandbox.run(
        &config,
        &[
            "--day",
            "2026-12-01",
            "export",
            "--month",
            "--out",
            path.to_str().expect("utf-8 path"),
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Saved to "));

    let markdown = fs::read_to_string(&path).expect("monthly digest");

    assert!(markdown.starts_with("# December 2026\n"), "{markdown}");
    assert!(markdown.contains("# Thu 31\n"), "{markdown}");
    assert!(markdown.contains("Year end"), "{markdown}");
}

#[test]
fn month_is_export_only_and_cannot_be_combined_with_week() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let outside = sandbox.run(&config, &["--day", DAY, "status", "--month"]);

    assert_eq!(outside.status.code(), Some(2));
    assert!(stderr(&outside).contains("--month only applies to export"));

    let both = sandbox.run(&config, &["--day", DAY, "export", "--week", "--month"]);

    assert_eq!(both.status.code(), Some(2));
    assert!(stderr(&both).contains("--week and --month cannot be used together"));
}

#[test]
fn export_range_joins_each_day_with_events_and_honors_endpoints() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let before = sandbox.run(
        &config,
        &["--day", "2026-11-18", "run", r#"add "Prep the brief" 30m"#],
    );

    assert!(before.status.success(), "stderr: {}", stderr(&before));

    let outside = sandbox.run(
        &config,
        &["--day", "2026-11-22", "run", r#"add "Later work" 30m"#],
    );

    assert!(outside.status.success(), "stderr: {}", stderr(&outside));

    let output = sandbox.run(
        &config,
        &["export", "--from", "2026-11-18", "--to", "2026-11-20"],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let markdown = stdout(&output);

    assert!(
        markdown.starts_with("# 18 November 2026 – 20 November 2026\n\n"),
        "{markdown}"
    );
    assert!(markdown.contains("---\n\n# Wed 18\n"), "{markdown}");
    assert!(markdown.contains("---\n\n# Thu 19\n"), "{markdown}");
    assert!(!markdown.contains("# Fri 20"), "{markdown}");
    assert!(!markdown.contains("Later work"), "{markdown}");
    assert!(markdown.contains("- [ ] 07:00 – 07:30 · Focus · Prep the brief\n"));
    assert!(markdown.contains("- [ ] 09:00 – 10:30 · Focus · Draft\n"));
}

#[test]
fn export_range_accepts_today_and_tomorrow_and_writes_a_file() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let empty = sandbox.run(&config, &["export", "--from", "today", "--to", "tomorrow"]);

    assert!(empty.status.success(), "stderr: {}", stderr(&empty));

    let markdown = stdout(&empty);

    assert!(markdown.starts_with("# "), "{markdown}");
    assert!(markdown.contains(" – "), "{markdown}");
    assert!(
        markdown.contains("_Nothing was recorded in this range._"),
        "{markdown}"
    );

    seed(&sandbox, &config);

    let path = sandbox.root.join("notes").join("range.md");
    let output = sandbox.run(
        &config,
        &[
            "export",
            "--from",
            "2026-11-18",
            "--to",
            "2026-11-20",
            "--out",
            path.to_str().expect("utf-8 path"),
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Saved to "));

    let markdown = fs::read_to_string(&path).expect("range digest");

    assert!(
        markdown.starts_with("# 18 November 2026 – 20 November 2026\n"),
        "{markdown}"
    );
    assert!(markdown.contains("# Thu 19\n"), "{markdown}");
}

#[test]
fn export_range_validates_its_endpoints_and_scope() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let reversed = sandbox.run(
        &config,
        &["export", "--from", "2026-11-20", "--to", "2026-11-18"],
    );

    assert_eq!(reversed.status.code(), Some(1));
    assert!(
        stderr(&reversed).contains("range ends before it starts"),
        "{}",
        stderr(&reversed)
    );

    let incomplete = sandbox.run(&config, &["export", "--from", "today"]);

    assert_eq!(incomplete.status.code(), Some(2));
    assert!(
        stderr(&incomplete).contains("--from and --to must be used together"),
        "{}",
        stderr(&incomplete)
    );

    let outside = sandbox.run(&config, &["status", "--from", "today", "--to", "tomorrow"]);

    assert_eq!(outside.status.code(), Some(2));
    assert!(
        stderr(&outside).contains("--from and --to only apply to export"),
        "{}",
        stderr(&outside)
    );

    let conflict = sandbox.run(
        &config,
        &["export", "--from", "today", "--to", "tomorrow", "--week"],
    );

    assert_eq!(conflict.status.code(), Some(2));
    assert!(
        stderr(&conflict).contains("--from and --to cannot be combined with --week or --month"),
        "{}",
        stderr(&conflict)
    );

    let too_long = sandbox.run(
        &config,
        &["export", "--from", "2020-01-01", "--to", "2022-01-01"],
    );

    assert_eq!(too_long.status.code(), Some(1));
    assert!(
        stderr(&too_long).contains("range is longer than 366 days"),
        "{}",
        stderr(&too_long)
    );
}

#[test]
fn export_range_uses_spanish_copy() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("es");

    let output = sandbox.run(
        &config,
        &["export", "--from", "2026-11-18", "--to", "2026-11-20"],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let markdown = stdout(&output);

    assert!(
        markdown.starts_with("# 18 de noviembre de 2026 – 20 de noviembre de 2026\n"),
        "{markdown}"
    );
    assert!(
        markdown.contains("_Este intervalo no tiene nada registrado._"),
        "{markdown}"
    );
}

#[test]
fn close_keeps_unfinished_blocks_and_records_the_note() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--note",
            "Finished the draft",
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.starts_with("Closed Thu 19 at "), "{text}");
    assert!(
        text.contains("Left one unfinished block in the closed day."),
        "{text}"
    );

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(stdout(&status).contains("Closed at "));

    let export = sandbox.run(&config, &["--day", DAY, "export"]);

    assert!(stdout(&export).contains("Finished the draft"));
}

#[test]
fn close_at_records_the_given_time() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--at",
            "23:30",
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        stdout(&output).starts_with("Closed Thu 19 at 23:30."),
        "{}",
        stdout(&output)
    );

    let status = sandbox.run(&config, &["--day", DAY, "status", "--json"]);
    let document: serde_json::Value = serde_json::from_str(&stdout(&status)).expect("valid JSON");

    assert_eq!(document["closed_at"], "23:30");

    let again = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--at",
            "08:00",
        ],
    );

    assert!(again.status.success(), "stderr: {}", stderr(&again));
    assert!(
        stdout(&again).contains("already closed at 23:30"),
        "{}",
        stdout(&again)
    );
}

#[test]
fn at_is_close_only_and_must_be_a_valid_time() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let invalid = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--at",
            "24:00",
        ],
    );

    assert_eq!(invalid.status.code(), Some(2));
    assert!(stderr(&invalid).contains("invalid close time"));

    let outside = sandbox.run(&config, &["--day", DAY, "status", "--at", "10:00"]);

    assert_eq!(outside.status.code(), Some(2));
    assert!(stderr(&outside).contains("--at only applies to close"));
}

#[test]
fn close_moves_unfinished_blocks_to_tomorrow() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "close", "--unfinished", "move"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Moved one unfinished block to tomorrow."));

    let today = sandbox.run(&config, &["--day", DAY, "status"]);
    let tomorrow = sandbox.run(&config, &["--day", "2026-11-20", "status"]);

    assert!(stdout(&today).contains("Closed at "));
    assert!(stdout(&tomorrow).contains("Planned 1h 30m\n"));
    assert!(stdout(&tomorrow).contains("Buffer 14h 30m\n"));
}

#[test]
fn close_drops_unfinished_blocks_without_seeding_tomorrow() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "close", "--unfinished", "drop"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Dropped one unfinished block."));

    let tomorrow = sandbox.run(&config, &["--day", "2026-11-20", "status"]);

    assert!(stdout(&tomorrow).contains("No events for this day.\n"));
}

#[test]
fn close_is_idempotent_and_needs_a_policy() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let first = sandbox.run(&config, &["--day", DAY, "close", "--unfinished", "keep"]);
    let second = sandbox.run(&config, &["--day", DAY, "close", "--unfinished", "keep"]);

    assert!(first.status.success(), "stderr: {}", stderr(&first));
    assert!(second.status.success(), "stderr: {}", stderr(&second));
    assert!(stdout(&second).contains("Thu 19 is already closed at "));

    let missing = sandbox.run(&config, &["close"]);

    assert_eq!(missing.status.code(), Some(2));
    assert!(stderr(&missing).contains("close needs --unfinished"));
}

#[test]
fn close_reports_finished_days_and_spanish_copy() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("es");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", DAY, "close", "--unfinished", "keep"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.starts_with("Cerrado jue 19 a las "), "{text}");
    assert!(
        text.contains("Un bloque sin terminar se quedó en el día cerrado."),
        "{text}"
    );

    let empty = sandbox.run(
        &config,
        &["--day", "2026-11-20", "close", "--unfinished", "move"],
    );

    assert!(empty.status.success(), "stderr: {}", stderr(&empty));
    assert!(stdout(&empty).contains("No quedaban bloques sin terminar."));
}

#[test]
fn close_week_closes_every_open_day_and_reports_them() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let tuesday = sandbox.run(
        &config,
        &["--day", "2026-11-17", "run", r#"plan "Review" 1h at 11:00"#],
    );

    assert!(tuesday.status.success(), "stderr: {}", stderr(&tuesday));

    let output = sandbox.run(
        &config,
        &["--day", DAY, "close", "--week", "--unfinished", "keep"],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.contains("Closed Tue 17 at "), "{text}");
    assert!(text.contains("Closed Thu 19 at "), "{text}");
    assert!(
        text.contains("Left 2 unfinished blocks in their closed days."),
        "{text}"
    );
    assert!(text.contains("Closed 2 days in week 47."), "{text}");
    assert!(text.contains("Left 5 days untouched."), "{text}");

    let status = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(stdout(&status).contains("Closed at "));

    let note = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--week",
            "--unfinished",
            "keep",
            "--note",
            "hi",
        ],
    );

    assert_eq!(note.status.code(), Some(2));
    assert!(stderr(&note).contains("--note cannot be combined with --week"));

    let empty = sandbox.run(
        &config,
        &[
            "--day",
            "2026-10-05",
            "close",
            "--week",
            "--unfinished",
            "keep",
        ],
    );

    assert!(empty.status.success(), "stderr: {}", stderr(&empty));
    assert!(
        stdout(&empty).contains("Nothing to close in week "),
        "{}",
        stdout(&empty)
    );
}

#[test]
fn close_week_moves_unfinished_past_the_last_open_day() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let tuesday = sandbox.run(
        &config,
        &["--day", "2026-11-17", "run", r#"plan "Review" 1h at 11:00"#],
    );

    assert!(tuesday.status.success(), "stderr: {}", stderr(&tuesday));

    let output = sandbox.run(
        &config,
        &["--day", DAY, "close", "--week", "--unfinished", "move"],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        stdout(&output).contains("Moved 2 unfinished blocks to Fri 20."),
        "{}",
        stdout(&output)
    );

    let friday = sandbox.run(&config, &["--day", "2026-11-20", "status"]);

    assert!(
        stdout(&friday).contains("Planned 2h 30m\n"),
        "{}",
        stdout(&friday)
    );

    let thursday = sandbox.run(&config, &["--day", DAY, "status"]);

    assert!(stdout(&thursday).contains("Closed at "));
}

#[test]
fn close_week_applies_a_day_policy_override() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let tuesday = sandbox.run(
        &config,
        &["--day", "2026-11-17", "run", r#"plan "Review" 1h at 11:00"#],
    );

    assert!(tuesday.status.success(), "stderr: {}", stderr(&tuesday));

    let output = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--week",
            "--unfinished",
            "keep",
            "--day-policy",
            "2026-11-17=drop",
            "--day-policy",
            "2026-11-19=move",
        ],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.contains("Closed Tue 17 at "), "{text}");
    assert!(text.contains("Closed Thu 19 at "), "{text}");
    assert!(
        text.contains("Moved one unfinished block to Fri 20."),
        "{text}"
    );
    assert!(text.contains("Dropped one unfinished block."), "{text}");
    assert!(text.contains("Closed 2 days in week 47."), "{text}");

    let friday = sandbox.run(&config, &["--day", "2026-11-20", "status"]);

    assert!(
        stdout(&friday).contains("Planned 1h 30m\n"),
        "{}",
        stdout(&friday)
    );
}

#[test]
fn day_policy_must_belong_to_the_week_and_cannot_repeat() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let outside = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--week",
            "--unfinished",
            "keep",
            "--day-policy",
            "2026-11-01=move",
        ],
    );

    assert_eq!(outside.status.code(), Some(1));
    assert!(
        stderr(&outside).contains("day policy 2026-11-01 is not in the week being closed"),
        "{}",
        stderr(&outside)
    );

    let repeated = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--week",
            "--unfinished",
            "keep",
            "--day-policy",
            "2026-11-17=move",
            "--day-policy",
            "2026-11-17=drop",
        ],
    );

    assert_eq!(repeated.status.code(), Some(1));
    assert!(
        stderr(&repeated).contains("day policy 2026-11-17 was given more than once"),
        "{}",
        stderr(&repeated)
    );

    let without_week = sandbox.run(
        &config,
        &[
            "--day",
            DAY,
            "close",
            "--unfinished",
            "keep",
            "--day-policy",
            "2026-11-17=move",
        ],
    );

    assert_eq!(without_week.status.code(), Some(2));
    assert!(
        stderr(&without_week).contains("--day-policy needs --week"),
        "{}",
        stderr(&without_week)
    );

    let outside_close = sandbox.run(
        &config,
        &["--day", DAY, "export", "--day-policy", "2026-11-17=move"],
    );

    assert_eq!(outside_close.status.code(), Some(2));
    assert!(
        stderr(&outside_close).contains("--day-policy only applies to close"),
        "{}",
        stderr(&outside_close)
    );
}

#[test]
fn close_week_uses_spanish_copy() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("es");

    seed(&sandbox, &config);

    let output = sandbox.run(
        &config,
        &["--day", DAY, "close", "--week", "--unfinished", "keep"],
    );

    assert!(output.status.success(), "stderr: {}", stderr(&output));

    let text = stdout(&output);

    assert!(text.contains("Cerrado jue 19 a las "), "{text}");
    assert!(
        text.contains("Un bloque sin terminar se quedó en su día cerrado."),
        "{text}"
    );
    assert!(text.contains("Cerrado un día de la semana 47."), "{text}");
    assert!(text.contains("Quedaron 6 días sin tocar."), "{text}");
}

#[test]
fn spanish_help_uses_the_spanish_bundle() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("es");

    let output = sandbox.run(&config, &["--help"]);

    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(stdout(&output).contains("Uso: verdant-cli"));
    assert!(stdout(&output).contains("Comandos:"));
}

#[test]
fn an_invalid_day_fails_with_a_localized_error() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    seed(&sandbox, &config);

    let output = sandbox.run(&config, &["--day", "someday", "status"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("verdant-cli: invalid day"));
}

#[test]
fn a_missing_command_prints_help_and_exits_two() {
    let sandbox = Sandbox::new();
    let config = sandbox.config("en");

    let output = sandbox.run(&config, &[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("Usage: verdant-cli"));
}
