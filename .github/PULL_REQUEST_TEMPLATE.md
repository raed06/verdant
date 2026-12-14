## Summary

<!-- What does this change, and why? Keep it focused. -->

## Related issue

<!-- Use "Closes #123" when this pull request resolves an issue. -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor
- [ ] Documentation
- [ ] Packaging or build
- [ ] Translation
- [ ] Tests only

## How was it tested?

<!-- Commands, manual flows, distributions and sessions (X11/Wayland). -->

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## Checklist

- [ ] The change is scoped to one problem.
- [ ] I added or updated tests for behaviour changes.
- [ ] I ran the checks above, or explained why they could not run.
- [ ] User-facing documentation, CLI help or `CHANGELOG.md` is updated when needed.
- [ ] New or changed UI copy goes through Fluent, with both `en` and `es` keys updated.
- [ ] The change keeps Verdant local-first: no network, accounts or telemetry in v0.1.
- [ ] The event log remains append-only and projections remain rebuildable.
- [ ] No raw colour literals were added outside the theme palette.
- [ ] Screenshots or logs contain no personal task titles or notes.
- [ ] I have read `CONTRIBUTING.md` and agree to the `CODE_OF_CONDUCT.md`.

## Screenshots

<!-- For visual changes only. Remove personal data. -->

## Breaking changes or migrations

<!-- Describe any event, schema, config or packaging change. Write "None" if not applicable. -->
