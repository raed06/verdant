# Security Policy

## Supported versions

| Version | Supported |
|---|---|
| 0.1.x | Yes, beta |

Verdant is beta software. Security fixes are applied to the latest beta line; older beta
builds may not receive patches.

## Reporting a vulnerability

**Do not open a public issue for a security vulnerability.**

Use GitHub's private vulnerability reporting:

1. Open the repository's **Security** tab.
2. Choose **Report a vulnerability**.
3. Include enough detail to reproduce and assess the issue.

If private reporting is not available, contact the maintainer through the contact options
on their GitHub profile and ask for a private channel before sending sensitive details.

Please include:

- a description of the issue;
- steps to reproduce it;
- the affected version or commit;
- the potential impact, especially whether local data, the event log or package
  installation is involved;
- a suggested fix, if you have one.

Never include real task titles, personal notes, database dumps or screenshots containing
personal data. Use a synthetic store when a proof of concept needs a database.

## What happens next

- We aim to acknowledge a report within **72 hours**.
- We will investigate, keep you informed and agree on a disclosure timeline.
- Once a fix is available, we will publish it with credit unless you prefer to remain
  anonymous.
- We may ask you to test the fix in a scratch data directory.

Verdant does not currently operate a bug bounty programme.

## Areas of special concern

- **Local data privacy** — the SQLite store, exports, config and lock files can contain
  personal plans and notes.
- **File permissions** — the store and lock file are created with restrictive permissions
  on Unix; a regression there is security-relevant.
- **Store integrity** — event-log corruption, projection bugs or a bypass of the
  process-level write lock.
- **Path handling** — `--db`, `--config`, `VERDANT_DB`, `VERDANT_CONFIG` and
  `VERDANT_EXPORT_DIR` must not write outside the paths the user requested.
- **Packaging** — incorrect Debian dependencies, unsafe install paths, missing desktop
  entry metadata or a package that runs with unexpected privileges.
- **Configuration parsing** — malformed TOML or unexpected fallback behaviour that causes
  data loss.

## Data handling

Verdant v0.1 is a local desktop application:

- it makes no network requests;
- it has no accounts, telemetry, analytics or cloud sync;
- it stores data under `$XDG_DATA_HOME/verdant` and configuration under
  `$XDG_CONFIG_HOME/verdant`, unless the user overrides those paths.

Users are responsible for the security of their machine, disk encryption, backups and
access to their home directory. The project cannot protect data from a compromised local
account or from backups copied elsewhere.

## Disclosure

Please give us a reasonable opportunity to fix the issue before public disclosure. We will
coordinate the release notes and credit with you. If a report affects users immediately,
we may publish a mitigation before a complete fix is available.
