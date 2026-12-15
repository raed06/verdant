# Changelog

All notable changes to Verdant are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

Target release: **0.1.0 beta**.

### Added

- Weekly plan with three lanes — Focus, Shallow and Rest — and a seven-day garden.
- Day timeline from 00:00 to 24:00 with Plan and Actual columns, 15-minute snapping,
  drag-to-move, drag-to-resize and timeline zoom.
- Three-step onboarding for the day window, today's keystone and the first mission.
- Flat backlog for ideas and missions, including promotion, completion and dropping.
- Block inspector with a custom actual interval and five-minute steppers.
- Shutdown flow that closes the day, records a note and resolves unfinished blocks as
  move, drop or keep. The next day opens as a draft.
- Deterministic procedural garden with keystone emphasis, weather and reduced-motion
  support.
- Local guardian with nine pure rules, one suggestion at a time, and accept, dismiss and
  mute actions.
- Command palette with a deterministic grammar for adding, moving, renaming, completing
  and dropping entries.
- Markdown export for a day, an ISO week, a calendar month or a custom date range.
- `verdant-cli` with `status`, `export`, `rebuild`, `run` and `close`, including stable
  JSON status and a live `--follow` mode.
- SQLite event log with rebuildable projections, WAL reads and a process-level write lock.
- English and Spanish Fluent bundles with system-locale detection and a config override.
- XDG-compliant config, database and export paths, with per-run path overrides.
- `verdant --doctor` for checking config, store, locale and display session without
  creating or migrating anything.
- Debian package metadata via `cargo-deb`, including desktop entry, scalable icon,
  README and both licenses.
- Root Nix flake with package, app, development shell and formatter.

### Changed

- The week and day pages render from read models projected from the event log instead of
  holding state in the UI.
- Shutdown resolves unfinished blocks before closing the day, so the next morning starts
  with a plan instead of a second backlog triage.
- The command palette, CLI and future drivers share the same intent contract.

### Security

- Verdant v0.1 makes no network requests and has no accounts, telemetry or cloud sync.
- The SQLite store and its lock file are created with restrictive permissions on Unix.
- The GUI holds an exclusive write lock; `status` and `export` use read-only connections
  so they remain available while the app is open.

### Notes

- This is beta software: expect rough edges, breaking changes and possible data migrations
  before 1.0. Back up the database before upgrading.
- Pre-release packaging is built locally on Ubuntu 26.04, so the current `.deb` requests
  `libc6 (>= 2.43)`. Build release artifacts on the oldest supported distribution.
- The Debian package is not signed yet.
- `flake.lock` is generated and pinned to nixpkgs rev `a349d4b`, but not yet committed; the
  flake is verified on `x86_64-linux` (`aarch64-linux` not yet tested). Commit `flake.lock`
  before tagging a release.

## How to read this changelog

| Category | Meaning |
|---|---|
| `Added` | New features |
| `Changed` | Changes to existing behaviour |
| `Deprecated` | Features that will be removed soon |
| `Removed` | Features that were removed |
| `Fixed` | Bug fixes |
| `Security` | Security-related changes |
