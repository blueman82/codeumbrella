//! Runs of the built command with a simulated `claude` and `codex`. The
//! worker says good, but its `trace` can have exit code 1. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

/// The task of each run, with a test command.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// A sheet with a copy and one worker step with the check.
const SHEET: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: check
  check:
    role: checker
    provider: claude
    model: m
    effort: low
    exit_codes: true
"#;

/// A sheet with a copy and the step `test_before` of the default sheet.
const BEFORE: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: test_before
  test_before:
    role: checker
    provider: claude
    model: m
    effort: low
    exit_codes: true
    on_bad: test_before
    max_tries: 2
"#;

/// The bad result line of a checker in `test_before`.
const BASELINE: &str = concat!(
    r#"{"type":"result","is_error":false,"result":"","#,
    r#""structured_output":{"ok":false,"#,
    r#""summary":"Sandbox baseline: 2 bad tests: a, b"}}"#,
);

/// The Bash command of the checker, as a line of a Claude `trace`.
const CALL: &str = concat!(
    r#"{"type":"assistant","message":{"content":[{"type":"tool_use","#,
    r#""id":"toolu_1","name":"Bash","input":{"#,
    r#""command":": test_command; cargo test","timeout":1200000}}]}}"#,
);

/// The result of that Bash command with exit code 1.
const FAILED: &str = concat!(
    r#"{"type":"user","message":{"content":[{"type":"tool_result","#,
    r#""tool_use_id":"toolu_1","content":"Exit code 1\nerror: 2 tests failed","#,
    r#""is_error":true}]},"tool_use_result":"Error: Exit code 1"}"#,
);

/// The result of that Bash command with exit code 0.
const PASSED: &str = concat!(
    r#"{"type":"user","message":{"content":[{"type":"tool_result","#,
    r#""tool_use_id":"toolu_1","content":"test result: ok","is_error":false}]},"#,
    r#""tool_use_result":{"stdout":"test result: ok","stderr":"","interrupted":false}}"#,
);

/// The summary of each simulated worker.
const SAID: &str = "All tests are good.";

/// The good result line of the Claude worker.
const RESULT: &str = concat!(
    r#"{"type":"result","is_error":false,"result":"","#,
    r#""structured_output":{"ok":true,"summary":"All tests are good."}}"#,
);

/// A Codex `trace` line of the test command with exit code 1.
const CODEX_FAILED: &str = concat!(
    r#"{"type":"item.completed","item":{"id":"item_1","#,
    r#""type":"command_execution","command":": test_command; cargo test","#,
    r#""aggregated_output":"error","exit_code":1,"status":"failed"}}"#,
);

/// A Codex `trace` line of the test command with exit code 0.
const CODEX_PASSED: &str = concat!(
    r#"{"type":"item.completed","item":{"id":"item_1","#,
    r#""type":"command_execution","command":": test_command; cargo test","#,
    r#""aggregated_output":"ok","exit_code":0,"status":"completed"}}"#,
);

/// A simulated `codex`. It prints `LINE` and writes a good result.
const CODEX: &str = r#"printf '%s\n' 'LINE'
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"All tests are good."}' > "$2""#;

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the built command in the project `p` of `top`, with the
/// simulated tools first on the `PATH`. `HOME` and the config are in `top`.
fn cu(top: &Path, args: &[&str]) -> Output {
    let tools = top.join("p/bin");
    common::simulated_muninn(&tools);
    let path = format!("{}:{}", tools.display(), env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(top.join("p"))
        .env("PATH", path)
        .env("HOME", top.join("home"))
        .env("XDG_CONFIG_HOME", top.join("config"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("start codeumbrella")
}

/// Runs git with `args` in the folder `dir`, with no config of the person.
fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}: {status}");
}

/// Writes a simulated tool: a shell script in the folder `p/bin` of `top`.
fn tool(top: &Path, name: &str, script: &str) {
    let path = top.join("p/bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
}

/// A simulated `claude` that prints the lines `lines` of a `trace`.
fn claude(top: &Path, lines: &[&str]) {
    let words = lines.join("' '");
    tool(top, "claude", &format!("printf '%s\\n' '{words}'"));
}

/// A simulated `codex` that prints the line `line` of a `trace`.
fn codex(top: &Path, line: &str) {
    tool(top, "codex", &CODEX.replace("LINE", line));
}

/// A temp folder with the project `p`, with the factory files in one
/// commit. The sheet of the project is `SHEET`.
fn project() -> common::TempDir {
    let top = common::temp_folder("exit-code-run");
    fs::create_dir_all(top.join("p/bin")).unwrap();
    fs::create_dir_all(top.join("home")).unwrap();
    let init = cu(&top, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    let dir = top.join("p");
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    top
}

/// What one run gives: the notebook, and the summary of the step `check`
/// in `log.jsonl`. The note of `status` cuts a long line, but the log
/// keeps the full line.
struct Ran {
    id: String,
    state: Value,
    check: String,
}

/// Runs `TASK` with the tool `name`.
fn run_task(top: &Path, name: &str) -> Ran {
    let sheet = top.join("p/.codeumbrella/graph.yaml");
    let text = fs::read_to_string(&sheet).expect("the sheet");
    let text = text.replace("provider: claude", &format!("provider: {name}"));
    fs::write(sheet, text).expect("write the sheet");
    let args = ["--min-free-gb", "0", "run", TASK];
    let output = cu(top, &args);
    let said = out(&output);
    let runs = top.join("p/.codeumbrella/runs");
    let mut found = fs::read_dir(&runs).expect("a folder of runs");
    let entry = found.next().expect("one run").expect("a run folder");
    let dir = entry.path();
    let id = entry.file_name().to_string_lossy().into_owned();
    let path = dir.join("state.json");
    let text = fs::read_to_string(&path).expect("a notebook");
    let read = serde_json::from_str::<Value>(&text);
    let state = read.unwrap_or_else(|e| panic!("{e}: {said}"));
    let path = dir.join("log.jsonl");
    let log = fs::read_to_string(&path).expect("a log");
    let parse = |l: &str| serde_json::from_str::<Value>(l).ok();
    let mut lines = log.lines().filter_map(parse);
    let line = lines.rfind(|v| v["step"] == "check");
    let line = line.unwrap_or_else(|| panic!("no check: {log}"));
    let check = line["summary"].as_str().unwrap_or_default().to_owned();
    Ran { id, state, check }
}

/// Checks that the run stopped at the step `check`, with a first line
/// that starts with `head` in `log.jsonl`.
fn stopped_with(ran: &Ran, head: &str) {
    let state = &ran.state;
    assert_eq!(state["status"], "Stopped", "{state}");
    let first = ran.check.lines().next().unwrap_or_default();
    assert!(first.starts_with(head), "{}", ran.check);
    assert_eq!(ran.check.lines().nth(1), Some(SAID), "{}", ran.check);
}

/// Checks that the run stopped for exit code 1 of `cargo test`.
fn stopped_for_exit_code_1(ran: &Ran) {
    stopped_with(ran, "Exit code 1: ");
    assert!(ran.check.contains("`cargo test`"), "{}", ran.check);
}

#[test]
fn a_good_claude_summary_with_exit_code_1_gives_a_bad_step() {
    let top = project();
    claude(&top, &[CALL, FAILED, RESULT]);
    stopped_for_exit_code_1(&run_task(&top, "claude"));
}

#[test]
fn a_good_claude_summary_with_exit_code_0_gives_a_good_step() {
    let top = project();
    claude(&top, &[CALL, PASSED, RESULT]);
    let ran = run_task(&top, "claude");
    assert_eq!(ran.state["status"], "Done", "{}", ran.state);
    assert_eq!(ran.check, SAID);
}

#[test]
fn a_good_codex_summary_with_exit_code_1_gives_a_bad_step() {
    let top = project();
    codex(&top, CODEX_FAILED);
    stopped_for_exit_code_1(&run_task(&top, "codex"));
}

#[test]
fn a_good_codex_summary_with_exit_code_0_gives_a_good_step() {
    let top = project();
    codex(&top, CODEX_PASSED);
    let ran = run_task(&top, "codex");
    assert_eq!(ran.state["status"], "Done", "{}", ran.state);
    assert_eq!(ran.check, SAID);
}

#[test]
fn the_note_line_of_status_names_resume_after_no_test_run() {
    let top = project();
    claude(&top, &[RESULT]);
    let ran = run_task(&top, "claude");
    stopped_with(&ran, "No test run: ");
    let status = cu(&top, &["status", &ran.id]);
    let said = out(&status);
    assert!(status.status.success(), "{said}");
    let note = said.lines().find(|l| l.starts_with("Note:"));
    let note = note.unwrap_or_else(|| panic!("no note: {said}"));
    assert!(note.contains("No test run: "), "{said}");
    assert!(note.contains("codeumbrella resume"), "{said}");
    assert!(note.contains("says yes."), "{said}");
}

#[test]
fn exit_code_1_at_test_before_two_times_shows_the_baseline() {
    let top = project();
    let sheet = top.join("p/.codeumbrella/graph.yaml");
    fs::write(sheet, BEFORE).unwrap();
    claude(&top, &[CALL, FAILED, BASELINE]);
    let args = ["--min-free-gb", "0", "run", TASK];
    let said = out(&cu(&top, &args));
    let runs = top.join("p/.codeumbrella/runs");
    let mut found = fs::read_dir(&runs).expect("a folder of runs");
    let dir = found.next().expect("one run").expect("a run").path();
    let text = fs::read_to_string(dir.join("state.json")).expect(&said);
    let state: Value = serde_json::from_str(&text).expect(&said);
    assert_eq!(state["status"], "Stopped", "{state}");
    let note = state["note"].as_str().unwrap_or_default();
    assert!(note.contains("maximum of 2 tries"), "{note}");
    let shown: String = note.chars().take(300).collect();
    assert!(shown.contains("Sandbox baseline:"), "{note}");
    assert!(!note.contains("codeumbrella resume"), "{note}");
}

#[test]
fn a_codex_trace_with_no_readable_line_gives_no_test_run() {
    let top = project();
    codex(&top, "plain words");
    stopped_with(&run_task(&top, "codex"), "No test run: ");
}
