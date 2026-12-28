//! Tests of the command with the lines `provider`, `model` and `effort` of
//! the sheet: the refusals, a run from before the change, and
//! `init --update`. They use a simulated `claude` and `codex`. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The words of the update.
const UPDATE: [&str; 2] = ["init", "--update"];

/// A simulated `claude`. Each start makes a file of its own.
const CLAUDE: &str = r#"echo started > "BIN/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `codex`. Each start makes a file of its own.
const CODEX: &str = r#"echo started > "BIN/codex.$$"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2""#;

/// A question and then a worker step. `LINES` gets the lines of the worker.
const SHEET: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    next: ask
  ask:
    type: person
    next: build
  build:
    role: builder
    LINES
"#;

/// The good lines of the worker step.
const GOOD: &str = "provider: claude\n    model: opus\n    effort: high";

/// The answer of the update for values that stay in the sheet.
const IN_SHEET: &str = "The values of your project are in the sheet.";

/// The answer of the update for values that went into the `.before` file.
const IN_BEFORE: &str = "The values of your project are in the `.before` file of the sheet.";

/// The real command, with the simulated tools first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", format!("{}:{path}", bin.display()))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella")
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Writes a simulated tool into the folder `bin` of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let bin = dir.join("bin");
    let file = bin.join(name);
    let script = script.replace("BIN", &bin.display().to_string());
    fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&file, mode).unwrap();
}

/// A project after `init`, with the two simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("main-providers");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let o = cu(&dir, &["init"]);
    assert!(o.status.success(), "{}", all(&o));
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "codex", CODEX);
    dir
}

fn sheet_path(dir: &Path) -> PathBuf {
    dir.join(".codeumbrella/graph.yaml")
}

fn before_path(dir: &Path) -> PathBuf {
    dir.join(".codeumbrella/graph.yaml.before")
}

/// Writes `SHEET` with these lines of the worker step.
fn sheet(dir: &Path, lines: &str) {
    let text = SHEET.replace("LINES", lines);
    fs::write(sheet_path(dir), text).unwrap();
}

/// The count of the starts of a simulated tool.
fn starts(dir: &Path, name: &str) -> usize {
    let prefix = format!("{name}.");
    let mut found = 0;
    for entry in fs::read_dir(dir.join("bin")).unwrap() {
        let file = entry.unwrap().file_name();
        found += usize::from(file.to_string_lossy().starts_with(&prefix));
    }
    found
}

/// The count of the run folders.
fn runs(dir: &Path) -> usize {
    let folder = dir.join(".codeumbrella/runs");
    fs::read_dir(folder).map_or(0, Iterator::count)
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let text = all(o);
    let line = text.lines().find_map(|l| l.strip_prefix("Run:"));
    line.unwrap_or_else(|| panic!("{text}")).trim().to_owned()
}

fn run_file(dir: &Path, id: &str, name: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id).join(name)
}

fn says(o: &Output, want: &str) {
    assert!(all(o).contains(want), "no {want:?} in:\n{}", all(o));
}

/// Fails if no line of the output is `want`.
fn has(o: &Output, want: &str) {
    let text = all(o);
    let found = text.lines().any(|l| l.trim() == want);
    assert!(found, "no line {want:?} in:\n{text}");
}

/// Fails if a line of the output starts with `start`.
fn has_none(o: &Output, start: &str) {
    let text = all(o);
    let found = text.lines().any(|l| l.trim().starts_with(start));
    assert!(!found, "a line {start:?} in:\n{text}");
}

/// Starts a run that waits at the question `ask`.
fn waiting(dir: &Path) -> String {
    sheet(dir, GOOD);
    let o = cu(dir, &RUN);
    says(&o, "Status:   Waiting");
    id(&o)
}

/// Gives the run the notebook and the event of an earlier version.
fn make_earlier(dir: &Path, id: &str) {
    let path = run_file(dir, id, "state.json");
    let text = fs::read_to_string(&path).unwrap();
    let mut state: Value = serde_json::from_str(&text).unwrap();
    state["tool"] = Value::from("codex");
    fs::write(&path, state.to_string()).unwrap();
    let path = run_file(dir, id, "events.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let mut first: Value = serde_json::from_str(&lines[0]).unwrap();
    first["tool"] = Value::from("codex");
    lines[0] = first.to_string();
    fs::write(&path, lines.join("\n") + "\n").unwrap();
}

/// The bytes of the notebook, the events and the log of a run.
fn record(dir: &Path, id: &str) -> Vec<Vec<u8>> {
    let names = ["state.json", "events.jsonl", "log.jsonl"];
    let read = |name| fs::read(run_file(dir, id, name)).unwrap();
    names.into_iter().map(read).collect()
}

#[test]
fn a_missing_line_starts_no_run_and_keeps_the_queue_task() {
    let dir = project();
    sheet(&dir, "model: opus");
    let queue = dir.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join("01-a.txt"), "a queue task").unwrap();
    for args in [RUN, NEXT] {
        let o = cu(&dir, &args);
        assert!(!o.status.success(), "{}", all(&o));
        has(&o, "step build: add `provider:`, `effort:`");
        assert_eq!(runs(&dir), 0, "{}", all(&o));
    }
    let task = fs::read_to_string(queue.join("01-a.txt")).unwrap();
    assert_eq!(task, "a queue task");
    assert_eq!((starts(&dir, "claude"), starts(&dir, "codex")), (0, 0));
}

#[test]
fn each_command_refuses_the_option_tool() {
    let dir = project();
    let id = waiting(&dir);
    let kept = record(&dir, &id);
    let all_args: [&[&str]; 7] = [
        &["--tool", "codex", "--min-free-gb", "0", "run", "a task"],
        &["--tool", "claude", "status"],
        &["--tool", "claude", "answer", &id, "ask", "yes"],
        &["--tool", "claude", "resume", &id],
        &["--tool", "claude", "stop", &id],
        &["--tool", "claude", "queue"],
        &["--tool", "claude", "init", "--update"],
    ];
    for args in all_args {
        let o = cu(&dir, args);
        assert!(!o.status.success(), "{args:?}: {}", all(&o));
        says(&o, "--tool");
    }
    assert_eq!(record(&dir, &id), kept);
    assert_eq!(runs(&dir), 1);
    assert_eq!((starts(&dir, "claude"), starts(&dir, "codex")), (0, 0));
}

#[test]
fn a_new_notebook_and_the_event_started_have_no_provider() {
    let dir = project();
    let first = waiting(&dir);
    let queue = dir.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join("01-a.txt"), "a queue task").unwrap();
    let second = id(&cu(&dir, &NEXT));
    for (id, file) in [(first, Value::Null), (second, "01-a.txt".into())] {
        let text = fs::read_to_string(run_file(&dir, &id, "state.json"));
        let state: Value = serde_json::from_str(&text.unwrap()).unwrap();
        let text = fs::read_to_string(run_file(&dir, &id, "events.jsonl"));
        let text = text.unwrap();
        let line = text.lines().next().expect("an event");
        let started: Value = serde_json::from_str(line).unwrap();
        for value in [&state, &started] {
            assert!(value.get("tool").is_none(), "{value}");
            assert!(value.get("provider").is_none(), "{value}");
        }
        assert_eq!(started["event"], "started", "{started}");
        let map = started.as_object().expect("an object");
        assert_eq!(map.len(), 4, "{started}");
        assert_eq!(map.get("queue_file"), Some(&file), "{started}");
        assert_eq!(started["seq"], 1, "{started}");
        assert!(started["time"].is_string(), "{started}");
    }
}

#[test]
fn a_run_from_before_goes_on_after_the_person_corrects_the_sheet() {
    let dir = project();
    let id = waiting(&dir);
    make_earlier(&dir, &id);
    sheet(&dir, "tool: codex");
    let kept = record(&dir, &id);
    let o = cu(&dir, &["answer", &id, "ask", "yes"]);
    assert!(!o.status.success(), "{}", all(&o));
    has(&o, "step build: write `provider:`, not `tool:`");
    has(&o, "step build: add `model:`, `effort:`");
    assert_eq!(record(&dir, &id), kept);
    assert!(!run_file(&dir, &id, "lock").exists(), "the lock stays");
    sheet(&dir, GOOD);
    let o = cu(&dir, &["answer", &id, "ask", "yes"]);
    says(&o, "Status:   Done");
    // The sheet sets the provider, not the notebook.
    assert_eq!((starts(&dir, "claude"), starts(&dir, "codex")), (1, 0));
}

#[test]
fn a_refused_resume_does_not_change_a_stopped_run_from_before() {
    let dir = project();
    let id = waiting(&dir);
    let o = cu(&dir, &["answer", &id, "ask", "no"]);
    says(&o, "Status:   Stopped");
    make_earlier(&dir, &id);
    sheet(&dir, "");
    let kept = record(&dir, &id);
    let o = cu(&dir, &["resume", &id]);
    assert!(!o.status.success(), "{}", all(&o));
    has(&o, "step build: add `provider:`, `model:`, `effort:`");
    assert_eq!(record(&dir, &id), kept);
    assert!(!run_file(&dir, &id, "lock").exists(), "the lock stays");
    sheet(&dir, GOOD);
    let o = cu(&dir, &["resume", &id]);
    says(&o, "Status:   Waiting");
}

/// This test is good before the code. Its sheet has no worker step, so the
/// command of before can read it.
#[test]
fn status_and_stop_read_a_run_from_before_with_no_sheet() {
    let dir = project();
    let (text, _) = SHEET.split_once("    next: build").unwrap();
    fs::write(sheet_path(&dir), text).unwrap();
    let o = cu(&dir, &RUN);
    says(&o, "Status:   Waiting");
    let id = id(&o);
    make_earlier(&dir, &id);
    fs::remove_file(sheet_path(&dir)).unwrap();
    let kept = record(&dir, &id);
    let o = cu(&dir, &["status", &id]);
    assert!(o.status.success(), "{}", all(&o));
    says(&o, "Status:   Waiting");
    assert_eq!(record(&dir, &id), kept);
    let o = cu(&dir, &["stop", &id]);
    assert!(o.status.success(), "{}", all(&o));
    says(&o, "Status:   Stopped");
}

/// The default sheet of a version before: no line of the three.
fn earlier_default(new: &str) -> String {
    let gone = ["provider:", "model:", "effort:"];
    let stays = |l: &&str| !gone.iter().any(|g| l.trim_start().starts_with(g));
    new.split_inclusive('\n').filter(stays).collect()
}

/// Runs the update in a project with the default sheet `base` of before and
/// its own sheet `mine`. Gives the output.
fn update(base: &str, mine: &str, dir: &Path) -> Output {
    let copy = dir.join(".codeumbrella/defaults/graph.yaml");
    fs::write(copy, base).unwrap();
    fs::write(sheet_path(dir), mine).unwrap();
    let o = cu(dir, &UPDATE);
    assert!(o.status.success(), "{}", all(&o));
    o
}

/// The default sheet of this version.
fn default_sheet(dir: &Path) -> String {
    fs::read_to_string(sheet_path(dir)).unwrap()
}

#[test]
fn the_update_prints_the_changes_of_the_sheet() {
    let dir = project();
    let o = cu(&dir, &UPDATE);
    assert!(o.status.success(), "{}", all(&o));
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let start = "Sheet change:";
    let found: Vec<&str> = text.lines().filter(|l| l.starts_with(start)).collect();
    assert_eq!(found.len(), 3, "{text}");
    for word in ["`provider:`", "`tool:`"] {
        assert!(found[0].contains(word), "{word}: {text}");
    }
    assert!(found[1].contains("`--tool`"), "{text}");
    for word in ["`provider:`", "`model:`", "`effort:`", "`inspector`"] {
        assert!(found[2].contains(word), "{word}: {text}");
    }
    // The default sheet has all lines and no value of the project.
    has_none(&o, "step ");
    has_none(&o, "the inspector line:");
    has_none(&o, "The values of your project");
}

#[test]
fn the_update_names_each_step_with_a_missing_line_or_a_tool_line() {
    let dir = project();
    let new = default_sheet(&dir);
    let mine = r"start: a
inspector: {role: inspector, tool: codex, max_starts: 3, max_dollars: 2}
steps:
  a: {role: planner, tool: codex, model: opus, effort: low, next: b}
  b: {role: builder, model: opus, next: c}
  c: {role: builder, provider: codex, model: m, effort: low}
";
    // The default did not change, so the sheet stays as it is.
    let o = update(&new, mine, &dir);
    assert_eq!(default_sheet(&dir), mine);
    has(&o, "step a: write `provider:`, not `tool:`");
    has(&o, "step b: add `provider:`, `effort:`");
    has(&o, "the inspector line: write `provider:`, not `tool:`");
    has(&o, "the inspector line: add `model:`, `effort:`");
    has_none(&o, "step c:");
    has(&o, IN_SHEET);
}

#[test]
fn the_update_names_a_step_of_the_project_after_a_merge() {
    let dir = project();
    let new = default_sheet(&dir);
    let base = earlier_default(&new);
    assert_ne!(base, new, "the default sheet has no such lines");
    let step = "  extra:\n    role: builder\n    tool: codex\n";
    let o = update(&base, &format!("{base}{step}"), &dir);
    says(&o, "Merged .codeumbrella/graph.yaml");
    assert_eq!(default_sheet(&dir), format!("{new}{step}"));
    has(&o, "step extra: write `provider:`, not `tool:`");
    has(&o, "step extra: add `model:`, `effort:`");
    has(&o, IN_SHEET);
}

#[test]
fn the_update_keeps_the_values_of_the_project_in_the_sheet() {
    let dir = project();
    let new = default_sheet(&dir);
    let line = "    model: sonnet\n";
    assert!(new.contains(line), "no line {line:?}");
    let own = new.replacen(line, "    model: haiku\n", 1);
    // The sheet with no change of the default, and then with a merge.
    for base in [new.clone(), format!("# a dead line\n{new}")] {
        let mine = base.replacen(line, "    model: haiku\n", 1);
        let o = update(&base, &mine, &dir);
        assert_eq!(default_sheet(&dir), own);
        assert!(!before_path(&dir).exists(), "{}", all(&o));
        has(&o, IN_SHEET);
        has_none(&o, "step ");
    }
}

/// The two positions are near the new lines and away from them. In the
/// second one, git merges the texts, and the step then has `model:` two times.
#[test]
fn the_update_keeps_own_model_lines_in_the_before_file() {
    for at in [
        "\n  plan:\n",
        "\n    max_tries: &plan_tries 3\n    next: attack_plan\n",
    ] {
        let dir = project();
        let new = default_sheet(&dir);
        let base = earlier_default(&new);
        assert_eq!(base.matches(at).count(), 1, "{at:?}");
        let (first, rest) = at[1..].split_once('\n').unwrap();
        let own = format!("\n{first}\n    model: haiku\n{rest}");
        let mine = base.replace(at, &own);
        let o = update(&base, &mine, &dir);
        says(&o, "Kept as .before .codeumbrella/graph.yaml");
        assert_eq!(default_sheet(&dir), new, "{at:?}");
        let kept = fs::read_to_string(before_path(&dir)).unwrap();
        assert_eq!(kept, mine, "{at:?}");
        has(&o, IN_BEFORE);
        has_none(&o, "step ");
    }
}

#[test]
fn the_update_says_that_it_cannot_read_a_bad_sheet() {
    let dir = project();
    let new = default_sheet(&dir);
    let mine = "start: a\nsteps:\n  a: {role: builder, provider: gemini}\n";
    let o = update(&new, mine, &dir);
    assert_eq!(default_sheet(&dir), mine);
    says(&o, "cannot read the sheet");
    says(&o, "gemini");
}
