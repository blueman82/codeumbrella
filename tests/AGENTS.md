# Rules for `tests/`

This file adds to the root `AGENTS.md`.

## Test layout

The folders of `tests/` follow the code, with one folder for each file of `src/`, with its name. Other areas are `sheet`, `roles`, `skills`, `scripts`, `monitoring`, `install`, `fuzz`, `temp_folders`, and `project_rules` for these rules. A test goes into the area of its code, and a test of a default sheet step into `sheet`. Each folder is one test target, made for its first test, with one line `mod <file>;` in `main.rs` for each file. `tests/project_rules/test_layout.rs` enforces this layout (D104). A test waits with `wait_for`, and gets the default sheet and its tools from `tests/common/mod.rs` (D150).

## Helpers and workers

- `tests/common/mod.rs` holds `temp_folder`, the one source of a temp folder, which `tests/project_rules/temp_cleanup.rs` tests.
- A test that needs `ps` gets `simulated_ps` on `PATH`.
- Tests use a simulated worker, not Claude or Codex.
- A test that starts the command with its own `TMPDIR` sets `XDG_CONFIG_HOME` and `HOME` to folders of the test. `tests/main/registry.rs` tests this.

## Plain files

The only plain files in `tests/` are `AGENTS.md` and `CLAUDE.md`.
