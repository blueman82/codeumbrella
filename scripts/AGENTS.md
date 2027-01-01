# Rules for `scripts/`

This file adds to the root `AGENTS.md`.

- `scripts/set-version` sets the next version in the version files, also in `fuzz/Cargo.lock`, and fixes decision numbers and changelog lines. The person copies it to `.codeumbrella/set-version`.
- `scripts/fuzz-repair` starts a run for each open issue `fuzz-crash`, one at a time for each issue. `scripts/fuzz-repair.plist` starts it each hour.
- `scripts/metrics-exporter` reads the run folders of all projects into SQLite and serves `/metrics`.
- `scripts/paper-hook` checks a paper while a Claude worker writes it, and builder `.md` files.
- `scripts/measure-rules` runs the saved tasks through the factory, one time each. It writes the result, the cost and the time, and compares them with an earlier result. A person starts it.
- `scripts/measure-tasks/` is a folder with the saved tasks of `measure-rules`. Each task has its text, its project, a solution and a hidden check.
- `scripts/test-cover` shows the supervisor if test runs together are one full part of the test command. The person copies it to `.codeumbrella/test-cover`.
- `scripts/test-kept` lets a run skip `test_before` after a good one of the last 24 hours. The key of the two runs must be the same. The person copies it to `.codeumbrella/test-kept`.
