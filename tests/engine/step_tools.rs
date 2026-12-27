//! Tests of the settings file of a role and of the reply of `claude`. They start the
//! real command with a simulated `claude` and `codex`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// A new project with the factory files, and a folder for simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("steptools");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    for args in [
        &["init", "--quiet"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "-m",
            "x",
        ],
    ] {
        let status = Command::new("git").args(args).current_dir(&dir).status();
        assert!(status.unwrap().success());
    }
    dir
}

/// Writes a simulated tool: a shell script in the `bin` folder of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let path = dir.join("bin").join(name);
    let script = script.replace("$PWD/bin", &dir.join("bin").display().to_string());
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Starts the real command with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        env::var("PATH").unwrap()
    );
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// A simulated `claude`. Each call writes its words, one on each line, to its own file.
const CLAUDE: &str = r#"for a in "$@"; do echo "$a"; done > "$PWD/bin/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `codex`. Each call writes its words, one on each line, to its own file.
const CODEX: &str = r#"for a in "$@"; do echo "$a"; done > "$PWD/bin/codex.$$"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2""#;

/// A sheet with two worker steps. `ONE` and `TWO` get the extra lines of each step.
const TWO_STEPS: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
    ONE
    next: two
  two:
    role: builder
    provider: claude
    model: m
    effort: low
    TWO
"#;

/// Puts a sheet into the project. `one` and `two` are the extra lines of the two steps.
fn sheet(dir: &Path, base: &str, one: &str, two: &str) {
    let text = base.replace("ONE", one).replace("TWO", two);
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
}

/// The words of each call of a simulated tool: one list for each call.
fn calls(dir: &Path, name: &str) -> Vec<Vec<String>> {
    let prefix = format!("{name}.");
    let mut all = Vec::new();
    for entry in fs::read_dir(dir.join("bin")).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name().to_string_lossy().starts_with(&prefix) {
            let text = fs::read_to_string(entry.path()).unwrap();
            all.push(text.lines().map(str::to_owned).collect());
        }
    }
    all
}

#[test]
fn the_role_of_a_step_needs_the_settings_file_of_the_tool_that_the_step_uses() {
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "codex", CODEX);
    fs::remove_file(dir.join(".codeumbrella/roles/builder.codex.txt")).unwrap();
    let codex = TWO_STEPS.replace(
        "builder\n    provider: claude",
        "builder\n    provider: codex",
    );
    sheet(&dir, &codex, "", "");
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Stopped"), "{}", out(&run));
    assert!(out(&run).contains("cannot read the settings"));
    assert!(calls(&dir, "codex").is_empty(), "codex started");
    // With the Claude tool for that step, the same role works. A new project
    // gives the run its own id: two runs in one second would share an id.
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "codex", CODEX);
    fs::remove_file(dir.join(".codeumbrella/roles/builder.codex.txt")).unwrap();
    sheet(&dir, TWO_STEPS, "", "");
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Done"), "{}", out(&run));
}

// Which line of the reply of `claude` is the result.

/// A good result line, with its numbers. Its `type` is not the first field.
const GOOD: &str = concat!(
    r#"{"is_error":false,"result":"","type":"result","#,
    r#""structured_output":{"ok":true,"summary":"done"},"#,
    r#""total_cost_usd":1.25,"num_turns":7,"#,
    r#""modelUsage":{"model-b":{}},"#,
    r#""usage":{"input_tokens":10,"#,
    r#""cache_creation_input_tokens":200,"#,
    r#""cache_read_input_tokens":3000,"output_tokens":40}}"#,
);

/// A result line with a bad result and different numbers.
const OTHER: &str = concat!(
    r#"{"type":"result","is_error":false,"result":"","#,
    r#""structured_output":{"ok":false,"summary":"other"},"#,
    r#""total_cost_usd":0.15,"num_turns":3,"#,
    r#""modelUsage":{"model-a":{}},"#,
    r#""usage":{"input_tokens":1,"output_tokens":2}}"#,
);

/// The line that `claude` writes after its result when the disk is full.
const DISK_FULL: &str = concat!(
    r#"{"type":"system","subtype":"session_writes_lost","#,
    r#""error_code":"ENOSPC"}"#,
);

/// A line with all fields of a result, but with a different `type`.
const NOT_A_RESULT: &str = concat!(
    r#"{"type":"system","is_error":false,"result":"","#,
    r#""structured_output":{"ok":true,"summary":"done"},"#,
    r#""content":[{"type":"result"}]}"#,
);

/// Runs the two steps with a `claude` that prints `lines` and ends with `code`.
/// Gives the project folder and the output of the command.
fn reply(lines: &[&str], code: i32) -> (common::TempDir, String) {
    let dir = project();
    let words = lines.join("' '");
    let script = format!("printf '%s\\n' '{words}'\nexit {code}");
    tool(&dir, "claude", &script);
    sheet(&dir, TWO_STEPS, "", "");
    let text = out(&cu(&dir, &["--min-free-gb", "0", "run", "a task"]));
    (dir, text)
}

/// The line of the step `one` in the log of the only run of the project.
fn log_of_one(dir: &Path) -> Value {
    let mut runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    let run = runs.next().unwrap().unwrap().path();
    let text = fs::read_to_string(run.join("log.jsonl")).unwrap();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    let mut all = text.lines().map(parse);
    all.find(|v| v["step"] == "one").expect("a line of one")
}

/// Checks that the log line of the step `one` has the numbers of `GOOD`.
fn has_the_numbers_of_good(dir: &Path) {
    let line = log_of_one(dir);
    assert_eq!(line["dollars"], 1.25, "{line}");
    assert_eq!(line["turns"], 7, "{line}");
    assert_eq!(line["model"], "model-b", "{line}");
    assert_eq!(line["tokens_in"], 3210, "{line}");
    assert_eq!(line["tokens_out"], 40, "{line}");
}

/// Checks that the run stopped with the error for a reply with no result.
fn has_no_result(text: &str) {
    assert!(text.contains("Status:   Stopped"), "{text}");
    assert!(text.contains("claude gave no result; see "), "{text}");
    assert!(text.contains("one.1.err.txt"), "{text}");
}

#[test]
fn a_line_after_the_result_does_not_remove_the_result() {
    let (dir, text) = reply(&[GOOD, DISK_FULL], 0);
    assert!(text.contains("Status:   Done"), "{text}");
    has_the_numbers_of_good(&dir);
}

#[test]
fn a_line_that_is_not_json_after_the_result_does_not_count() {
    let half = r#"{"type":"system","subty"#;
    let (dir, text) = reply(&[GOOD, half, "plain words", ""], 0);
    assert!(text.contains("Status:   Done"), "{text}");
    has_the_numbers_of_good(&dir);
}

#[test]
fn of_two_result_lines_the_step_uses_the_last_one() {
    let (dir, text) = reply(&[OTHER, GOOD, DISK_FULL], 0);
    assert!(text.contains("Status:   Done"), "{text}");
    has_the_numbers_of_good(&dir);
}

#[test]
fn a_reply_with_no_result_line_gives_no_result() {
    let (_, text) = reply(&[DISK_FULL, NOT_A_RESULT], 0);
    has_no_result(&text);
}

#[test]
fn a_line_with_no_type_is_not_a_result_line() {
    let untyped = concat!(
        r#"{"is_error":false,"result":"","#,
        r#""structured_output":{"ok":true,"summary":"done"}}"#,
    );
    let (_, text) = reply(&[DISK_FULL, untyped], 0);
    has_no_result(&text);
}

#[test]
fn no_result_line_comes_before_the_exit_status() {
    let (_, text) = reply(&[NOT_A_RESULT], 1);
    has_no_result(&text);
}

#[test]
fn a_last_result_line_that_cannot_be_read_gives_no_result() {
    let bare = r#"{"type":"result"}"#;
    let (_, text) = reply(&[GOOD, bare, DISK_FULL], 0);
    has_no_result(&text);
}

#[test]
fn a_result_line_with_an_error_gives_that_error() {
    let bad = r#"{"type":"result","is_error":true,"result":"boom"}"#;
    let (_, text) = reply(&[bad, DISK_FULL], 1);
    assert!(text.contains("Status:   Stopped"), "{text}");
    assert!(text.contains("claude reported an error: boom"), "{text}");
}

#[test]
fn a_good_result_with_exit_status_1_stays_an_error() {
    let (_, text) = reply(&[GOOD, DISK_FULL], 1);
    assert!(text.contains("Status:   Stopped"), "{text}");
    assert!(text.contains("claude ended with an error"), "{text}");
}

#[test]
fn each_claude_seed_of_the_fuzzer_is_a_result_line() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let seeds = root.join("fuzz/seeds/fuzz_claude_reply");
    for entry in fs::read_dir(seeds).unwrap() {
        let text = fs::read_to_string(entry.unwrap().path()).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["type"], "result", "{text}");
        let mut numbers = codeumbrella::engine::Numbers::default();
        let read = codeumbrella::claude::read_reply(&text, &mut numbers);
        assert!(read.is_ok(), "{text}");
    }
}
