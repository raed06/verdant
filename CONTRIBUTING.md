# Contributing to Verdant

Thanks for taking the time to improve Verdant. Bug reports, translations, packaging
checks, accessibility reviews and focused pull requests are all welcome.

By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- **Small fixes** — typos, documentation corrections, test fixes and obvious bugs can go
  straight to a pull request.
- **Features and refactors** — open an issue first. It keeps the scope small and lets a
  maintainer share the relevant design context before you spend time on implementation.
- **Security issues** — do not open a public issue. Follow [SECURITY.md](SECURITY.md).
- **Large architectural changes** — wait for agreement on the approach. Verdant keeps
  domain, application, storage and UI boundaries deliberately narrow.

Check the [roadmap](ROADMAP.md) for planned work and explicit non-goals before proposing a
new direction.

## Ways to contribute

- Reproduce and report bugs with a minimal case.
- Improve the English or Spanish copy.
- Add tests around the event log, projections, CLI grammar or guardian rules.
- Review keyboard navigation, reduced motion, contrast and narrow-window behaviour.
- Verify the Debian or Nix package on another distribution.
- Improve documentation in the README, CLI help or build instructions.

## Development setup

Verdant targets Linux with X11 or Wayland and uses the current stable Rust toolchain.

On Debian or Ubuntu, the build needs the usual iced/winit libraries:

```bash
sudo apt install build-essential pkg-config libxkbcommon-dev libwayland-dev \
  libx11-dev libx11-xcb-dev libxcb1-dev libxcursor-dev libxrandr-dev \
  libxi-dev libgl1-mesa-dev
```

Build and run from the repository root:

```bash
cargo build --workspace
cargo run -p verdant
```

For a reproducible sample week:

```bash
VERDANT_DEMO=1 cargo run -p verdant
```

The headless CLI shares the same store and config:

```bash
cargo run -p verdant-cli -- status
cargo run -p verdant-cli -- --help
```

Nix users can enter the development shell instead:

```bash
nix develop
```

It provides `cargo`, `cargo-audit`, `cargo-deb`, `clippy`, `dpkg`, `nixpkgs-fmt`, `rustfmt`, `rustc` and `sqlite`.

## Checks

Run these before opening a pull request:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Packaging changes should also be exercised:

```bash
cargo build --release --workspace
cargo deb -p verdant
nix build          # if Nix is available
nix flake check    # if Nix is available
```

If a check cannot run in your environment, say so in the pull request instead of marking
it as passing.

## Project boundaries

The workspace is split so that business rules stay testable and the UI stays replaceable:

- `verdant-domain` is pure. It has no I/O, no clock and no database.
- `verdant-app` contains use cases, ports, event folding and read models. It must not
  import iced.
- `verdant-store-sqlite` is the only crate that knows SQL.
- `verdant-ui` owns semantic design tokens, chrome, the garden scene and the week/day
  pages. It does not open the database.
- `verdant` and `verdant-cli` are composition roots. They join config, storage, i18n and
  the use cases.

Keep changes on the correct side of those boundaries. If a change needs to cross one,
explain why in the pull request.

## Design rules

- **Calm by default.** No streaks, points, rankings, guilt-based prompts or artificial
  urgency.
- **Local-first.** Verdant v0.1 makes no network requests and has no accounts, telemetry
  or cloud sync. Do not add one without an explicit design decision.
- **Plan and actual are separate.** Do not overwrite the planned interval when recording
  what happened.
- **The event log is the source of truth.** Add events; do not rewrite history. Projections
  must remain rebuildable from the log.
- **Semantic tokens only.** A raw colour literal outside the theme palette is a review
  rejection.
- **Copy comes from Fluent.** Add or change keys in both `locales/en/verdant.ftl` and
  `locales/es/verdant.ftl`; widgets must not hardcode visible strings.
- **The garden is a pure function.** Time may affect sway, never geometry.
- **Do not leak personal data into tests or fixtures.** Use synthetic titles and dates.

## Tests

- Add a unit test for new domain rules, guardian rules and parsers.
- Add an application test when a use case changes the event log or read model.
- Add a CLI test when a command, exit code or JSON field changes.
- Keep tests deterministic: no network, no wall-clock dependence where a fixed clock will
  do, and no shared mutable store between tests.
- A bug fix should normally include a regression test.

## Branches and commits

Use a short descriptive branch name:

```text
feature/day-templates
fix/locked-store-message
docs/packaging-notes
refactor/intent-parser
```

Keep commits focused and write imperative messages, for example:

```text
cli: report the write lock while the app is open
guardian: cover the oversized-mission threshold
i18n: add the missing Spanish shutdown string
```

Avoid mixing formatting-only changes with behavioural changes in the same commit.

## Pull requests

A good pull request:

- explains the problem and the chosen solution;
- links the issue it closes, when there is one;
- keeps unrelated changes out;
- includes tests for behaviour changes;
- updates the README, CLI help or changelog when the user-facing surface changes;
- lists the checks you ran;
- includes a screenshot for visual changes, with personal data removed.

The pull request template contains the full checklist.

Maintainers may ask for a smaller change, a different boundary or a design discussion
before merging. That is normal review, not a rejection of the contribution.

## Adding or changing copy

Visible interface strings live in the Fluent bundles:

```text
locales/en/verdant.ftl
locales/es/verdant.ftl
```

Keep the same key in both files. Preserve placeholders exactly. Prefer short, calm,
non-judgemental language. Technical diagnostics in `--help` and `--doctor` remain English;
product copy inside the window is localised.

## License

Verdant is dual-licensed under MIT OR Apache-2.0. By contributing, you agree that your
contributions are licensed under the same terms.
