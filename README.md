# Verdant

**A calm, local-first time-block planner for one week at a time.**

Verdant helps you plan a week in three lanes — **Focus**, **Shallow** and **Rest** —
and then compare the plan with what actually happened. The rest of the time stays as
buffer. A small procedural garden grows from the work you finish, and a local guardian
named **Hortelado** offers at most one calm suggestion.

No accounts. No cloud. No streaks, points, rankings or scolding. Everything lives in a
SQLite file on your machine.

![Status](https://img.shields.io/badge/status-0.1.0%20beta-f59e0b)
![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)
![Platform](https://img.shields.io/badge/platform-Linux-2ea44f)
![Rust](https://img.shields.io/badge/rust-edition%202021-6366f1)
![Iced](https://img.shields.io/badge/iced-0.14-2ea44f)

<div align="center">
  <a href="https://youtube.com/shorts/Oxiu_pui9sg?feature=share">
    <img src="https://img.youtube.com/vi/Oxiu_pui9sg/maxresdefault.jpg" alt="Verdant demo" width="560" />
  </a>
</div>


## Table of contents

- [Why Verdant](#why-verdant)
- [Status](#status)
- [A week with Verdant](#a-week-with-verdant)
- [Features](#features)
- [Install](#install)
- [First run](#first-run)
- [Using the app](#using-the-app)
- [Data and privacy](#data-and-privacy)
- [Build, test and package](#build-test-and-package)
- [Architecture overview](#architecture-overview)
- [Project layout](#project-layout)
- [Contributing](#contributing)
- [License](#license)

## Why Verdant

- **Plan versus actual, side by side.** The day has two columns, so a moved block reads
  as a shift instead of a lost intention.
- **One week, three lanes.** Focus, Shallow and Rest keep the timeline honest without
  turning every hour into a priority matrix.
- **A deliberate close.** Shutdown resolves unfinished blocks with one explicit choice:
  move, drop or keep. Tomorrow opens as a draft.
- **A garden, not a scoreboard.** The week grows from completed work, never decays, and
  has no points or streak to protect.
- **A guardian, not a coach.** Hortelado runs nine deterministic rules and suggests at
  most one command. It is silent by default and accepts dismissal.
- **Local-first by construction.** No network access in v0.1, no telemetry, and no data
  directory hidden behind a service.
- **English and Spanish from day one.** Interface copy comes from Fluent bundles; the
  guardian's name is configuration, not product copy.

<p align="center">
  <img src="images/01-day-wide.png" alt="Day Wide" width="45%" />
  &nbsp;&nbsp;&nbsp;&nbsp;
  <img src="images/04-week-guardian.png" alt="Guardian" width="45%" />
</p>


## Status

Verdant is at **0.1.0 beta**. The desktop app, headless CLI, SQLite event store,
English/Spanish interface, Debian package and Nix flake are implemented. Expect rough
edges, breaking changes and possible data migrations before 1.0; back up your database
before upgrading. See [`ROADMAP.md`](ROADMAP.md) for the current checklist
and [`CHANGELOG.md`](CHANGELOG.md) for the feature history.

## A week with Verdant

1. **Open the app.** A fresh store starts a three-step onboarding: choose the day window,
   name today's keystone, and plant a first mission.
2. **Plan the week.** Add missions and ideas to the backlog, then place blocks on the day
   timeline. Drag or resize a block with the mouse, or use the inspector for exact times.
3. **Work and record.** Start the recorder when a block begins and stop it when it ends.
   The Actual column keeps the real interval next to the plan.
4. **Close the day.** Review what moved, write a short note, capture loose ends and choose
   what happens to unfinished blocks.
5. **Watch the week grow.** Complete work blooms in the garden. The keystone grows larger,
   and the guardian may point at one thing worth adjusting.

## Features

| Area | What it does |
|---|---|
| **Week page** | Seven day plots, a summary card and the garden. Wide screens show one row; narrow screens wrap to 4 + 3. |
| **Day timeline** | Full 00:00–24:00 axis, Plan and Actual columns, three lanes, 15-minute snapping, zoom from 32 to 96 px/hour. |
| **Backlog** | Ideas and missions in one flat list. Promote an idea to a mission, complete it, drop it, or shift an unstarted plan by 15 minutes. |
| **Shutdown** | Review the day, record a closing note, resolve unfinished blocks as move/drop/keep, and plant tomorrow as a draft. |
| **Garden** | Deterministic procedural scenes derived from the event log. Growth is based on completion, not on perfect adherence. |
| **Guardian** | Nine pure rules, one suggestion at a time. Accept, dismiss or mute. No chat, no LLM and no network in v0.1. |
| **Command palette** | A deterministic grammar for adding, moving, renaming, completing and dropping entries. |
| **Markdown export** | Export a day, an ISO week, a calendar month or a custom date range. |
| **Headless CLI** | `status`, `export`, `rebuild`, `run` and `close` share the same store and use cases as the window. |
| **Localisation** | English and Spanish bundles, system-locale detection and a per-run config override. |
| **Event log** | SQLite is the source of truth; projections can be rebuilt from the log at any time. |

## Install

### Debian or Ubuntu package

`cargo-deb` builds a package that installs both `verdant` and `verdant-cli`, the desktop
entry, the scalable icon, the README and both licenses.

```bash
cargo install cargo-deb
cargo deb -p verdant
sudo apt install ./target/debian/verdant_0.1.0-1_amd64.deb
```

The package targets the libc of the machine that builds it. Build on the oldest
distribution you intend to support when preparing a release. The current local artifact
was built on Ubuntu 26.04 and requires `libc6 (>= 2.43)`.

### Nix

The flake exposes the package, an app and a development shell for `x86_64-linux` and
`aarch64-linux`.

```bash
nix build
./result/bin/verdant
nix run .
nix develop
```

The package installs the same two binaries, desktop entry, icon, README and licenses as
the Debian archive.

### From source

Verdant needs a working X11 or Wayland session and the usual iced/winit build
dependencies. On Debian or Ubuntu:

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxcursor-dev libxrandr-dev \
  libxi-dev libgl1-mesa-dev

cargo build --release --workspace
cargo install --path crates/verdant
cargo install --path crates/verdant-cli
```

For development, run directly from the workspace:

```bash
cargo run -p verdant
```

The window defaults to 1280×800 with a 1024×680 minimum. The renderer uses wgpu when an
adapter is available and falls back to tiny-skia when it is not.

## First run

On a fresh store, the onboarding wizard writes the first day window and keystone. The
normal database is created under:

```text
$XDG_DATA_HOME/verdant/verdant.db
```

The default config lives under:

```text
$XDG_CONFIG_HOME/verdant/config.toml
```

The config is intentionally small:

```toml
[ui]
language = "auto"   # auto | en | es

[guardian]
name = "Hortelado"
```

Unknown keys are ignored, and a missing file uses these defaults. `VERDANT_CONFIG`,
`VERDANT_DB` and `VERDANT_EXPORT_DIR` override the paths for one run.

Before opening a window, check the paths, locale, store and display session:

```bash
verdant --doctor
```

The doctor reports the effective config and store paths, language, guardian name, lock
state and display session. It exits `0` when everything is ready and `1` when the config
cannot be parsed, the store cannot be read, or no display is visible. It does not create
or migrate anything.

For a reproducible review with a fixed sample week:

```bash
VERDANT_DEMO=1 cargo run -p verdant
```

Demo mode uses `demo.db`, a fixed clock and a seeded week, so screenshots and reviews are
repeatable. It never touches the normal store.

## Using the app

### Week page

Seven plots show the days of the current ISO week. The garden is a pure function of the
week's input: completion grows plants, the keystone gets a larger tree and a halo, and
weather reflects the shape of the week. The summary card gives the row meaning without
turning the garden into a chart.

### Day page

The timeline runs from 00:00 to 24:00 with three lanes. Each block has a planned interval
and, once recorded, an actual interval. Drag a block to move it, drag its edge to resize
it, or open the inspector to set precise times and record a custom actual interval.

The backlog keeps ideas and missions in one list. Ideas can be promoted to missions;
missions can be completed or dropped. The day drawer also exposes the shutdown panel and
the guardian card.

### Shutdown

Shutdown is one calm decision, not a second triage session. Review the day, add a note,
capture loose ends, and choose what happens to unfinished blocks:

- **Move** copies them to tomorrow and marks them as moved.
- **Drop** abandons them.
- **Keep** leaves them in the closed day.

The next day opens as a draft until you confirm the morning plan.

### Keyboard

Shortcuts work when no text field has focus.

| Key | Action |
|---|---|
| `Esc` | Close the topmost surface |
| `Tab` | Cycle text fields |
| `↑` / `↓` | Move the inspected block 15 minutes earlier or later |
| `n` | New block |
| `b` / `s` / `g` | Open backlog, shutdown or guardian drawer |
| `+` / `-` / `0` | Zoom in, zoom out, reset zoom |
| `?` | Open the shortcut sheet |
| `/` | Open the command palette |

Palette examples:

```text
add "review PR" 30m tomorrow
move block 3 to 15:00
rename block 3 to "Review the brief"
done mission 2
drop task 4
export day
```

`export day` writes the day as Markdown under the data directory when run from the app.
Through `verdant-cli`, `run 'export day'` prints the same Markdown to stdout; use
`verdant-cli export --day ... --out ...` to write a file.

## CLI

`verdant-cli` is a headless composition root over the same store, config and use cases.
It is useful for scripts, status bars, reviews and shutdown from a terminal.

| Command | Purpose |
|---|---|
| `status` | Show one day's plan, actual time and backlog. |
| `export` | Print Markdown for a day, ISO week, calendar month or date range. |
| `rebuild` | Replay the event log into the projection tables. |
| `run CMD` | Execute one palette command. |
| `close` | Close a day or an ISO week with an explicit unfinished-block policy. |

```bash
verdant-cli status
verdant-cli status --json
verdant-cli status --follow --notice
verdant-cli export --day today
verdant-cli export --day 2026-11-19 --week --out /tmp/week-47.md
verdant-cli export --from 2026-11-16 --to 2026-11-29 --out /tmp/two-weeks.md
verdant-cli run 'add "review PR" 30m tomorrow'
verdant-cli run 'done mission 2'
verdant-cli close --unfinished move --note "Stopped early"
verdant-cli close --week --unfinished move --day-policy 2026-11-17=drop
verdant-cli rebuild
```

`status` and `export` open the database read-only, so they keep working while the app is
open. `run`, `close` and `rebuild` need the write lock and report the lock while the
graphical app is open. Run `verdant-cli --help` for every option, including `--at`,
`--json`, `--interval` and `--day-policy`.

## Data and privacy

- **Database:** `$XDG_DATA_HOME/verdant/verdant.db`
- **Config:** `$XDG_CONFIG_HOME/verdant/config.toml`
- **Exports:** `$XDG_DATA_HOME/verdant/exports`
- **Overrides:** `VERDANT_DB`, `VERDANT_CONFIG`, `VERDANT_EXPORT_DIR`
- **Review helpers:** `VERDANT_DEMO`, `VERDANT_PAGE`, `VERDANT_REDUCED_MOTION`,
  `VERDANT_SCREENSHOT`, `VERDANT_WINDOW`

Verdant does not open a network connection in v0.1 and has no accounts, telemetry,
analytics or cloud sync. The SQLite file is the complete planning state. Back it up while
the app is closed; leaving `-wal` and `-shm` files behind is harmless, but copying the
whole data directory is simpler.

The store is an append-only event log with rebuildable projections. If a projection ever
disagrees with the log, `verdant-cli rebuild` replays it. The GUI holds an exclusive lock;
read-only commands still work while it is open.

## Build, test and package

```bash
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

cargo build --release --workspace
cargo deb -p verdant
nix build
nix flake check
```

The workspace has no network-dependent tests. The Nix derivation pins `Cargo.lock` and
runs the test suite; the Debian package installs the desktop entry and icon at the paths
the application expects.

## Project layout

```text
Cargo.toml                # workspace and shared dependencies
flake.nix                 # Nix package, app, dev shell and formatter
nix/package.nix           # buildRustPackage derivation
crates/
├── verdant-domain/       # pure model, events and value objects
├── verdant-app/          # use cases, ports, projections and read models
├── verdant-store-sqlite/ # event log, migrations and rebuildable projections
├── verdant-cli/          # headless status, export, rebuild, run and close
├── verdant-config/       # config file, XDG paths and defaults
├── verdant-guardian/     # pure guardian rules and suggestion engine
├── verdant-i18n/         # embedded Fluent bundles and locale negotiation
├── verdant-ui/           # iced design system, garden, week and day pages
└── verdant/              # composition root and graphical binary
locales/
├── en/verdant.ftl        # English copy
└── es/verdant.ftl        # Spanish copy
```

The boundaries are deliberate:

- `verdant-domain` has no I/O.
- `verdant-app` validates commands, folds events and returns read models without importing
  iced.
- `verdant-store-sqlite` is the only crate that knows SQL.
- `verdant-ui` owns semantic tokens, the shared chrome, the renderer-agnostic garden and
  the two pages.
- `verdant` and `verdant-cli` are the only crates that join config, i18n, storage and the
  use cases.

Widgets never use raw colours; a hex literal outside the theme palette is a review
rejection. The garden scene is a pure function of its input: time affects sway, never
geometry.

## Architecture overview

Verdant is layered so the core never touches UI or SQL:

<p align="center">
  <img src="images/architecture.png" alt="Architecture" width="500" />
</p>


Cross-cutting crates sit beside the stack: `verdant-config` (XDG paths, defaults),
`verdant-guardian` (nine pure rules, one suggestion), `verdant-i18n` (Fluent bundles),
and `verdant-ui` (iced design system, garden, week and day pages).

Data flow is an append-only event log: commands validate against the domain, fold into
events, persist to SQLite, and projections rebuild read models on demand. The GUI holds
an exclusive lock; read-only commands (`status`, `export`) keep working while it is open.

## Contributing

Contributions are welcome, especially bug reports, translations, packaging checks,
accessibility improvements and tests.

- Read [`CONTRIBUTING.md`](CONTRIBUTING.md) for the development setup and review
  checklist.
- Read [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) before participating.
- Check [`ROADMAP.md`](ROADMAP.md) for planned work and explicit non-goals.
- Report bugs and request features through the GitHub issue templates.

For security issues, do **not** open a public issue. Follow [`SECURITY.md`](SECURITY.md).

## License

Verdant is dual-licensed under the [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE)
license, at your option. Contributions are accepted under the same terms.
