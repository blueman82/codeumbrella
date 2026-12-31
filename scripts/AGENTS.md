# Rules for `scripts/`

This file adds to the root `AGENTS.md`.

- `scripts/set-version` sets the next version in the version files, also in `fuzz/Cargo.lock`, and fixes decision numbers and changelog lines. The person copies it to `.codeumbrella/set-version`.
- `scripts/fuzz-repair` starts a run for each open issue `fuzz-crash`, one at a time for each issue. `scripts/fuzz-repair.plist` starts it each hour.
- `scripts/metrics-exporter` reads the run folders of all projects into SQLite and serves `/metrics`.
- `scripts/paper-hook` checks a paper while a Claude worker writes it, and builder `.md` files.
