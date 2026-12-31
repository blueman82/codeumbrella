# Rules for `src/`

This file adds to the root `AGENTS.md`.

## The files

- `claude.rs` starts one `claude -p` worker.
- `codex.rs` starts one `codex exec` worker.
- `log.rs` has `print_line`, the one function for each printed line.

## Limits for lines of code

- The supervisor (`src/graph.rs`, `src/engine.rs`, `src/main.rs`, `src/log.rs`, `src/lib.rs`): 10000 lines of code.
- Each provider part: 400 lines of code.
- Empty lines, comment lines and tests do not count.
- Count with: `grep -v -E '^\s*(//|$)' <file> | wc -l`

`tests/project_rules/supervisor_lines.rs` tests these limits.
