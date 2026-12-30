//! Tests of a marked test command that ends with one `&`. The shell does not
//! wait for such a command, so its exit code tells nothing about the tests.
//!
//! The first part has a simulated checker. The second part runs the built
//! command with a simulated builder, which is `worker.py`. It prints one line
//! and ends good if `python3` cannot run. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The mark at the start of each test command.
const MARK: &str = ": test_command; ";

/// The start of the line for a command that hides its exit code.
const HIDDEN: &str = "Hidden exit code: ";

/// The summary of the two simulated workers.
const SAID: &str = "I am done.";

/// A test command of two parts.
const PARTS: &str = "cargo fmt --check && cargo test";

/// A task line and a marked command that the shell does not wait for.
const NO_WAIT: [(&str, &str); 6] = [
    (PARTS, "cargo fmt --check &"),
    (PARTS, "cargo fmt --check &  "),
    (PARTS, "cargo fmt --check  &"),
    ("cargo test && echo ok", "cargo test &"),
    ("cargo test &", "cargo test &"),
    ("sleep 1 & cargo test &", "sleep 1 & cargo test &"),
];

/// A task line and a marked command whose last part the shell waits for.
const WAITS: [(&str, &str); 5] = [
    (PARTS, PARTS),
    (PARTS, "cargo fmt --check"),
    (PARTS, "cargo test"),
    ("sleep 1 & cargo test", "sleep 1 & cargo test"),
    ("cargo test 2>&1 | tail", "cargo test 2>&1 | tail"),
];

/// One worker step with the check of the exit codes.
const CHECK: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// A simulated checker with a good summary and one shell command.
struct Checker(Shell);

impl Worker for Checker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, _job: &Job) -> (Result<Outcome>, Numbers) {
        let numbers = Numbers {
            shells: Some(vec![self.0.clone()]),
            ..Numbers::default()
        };
        let summary = SAID.to_owned();
        (Ok(Outcome { ok: true, summary }), numbers)
    }
}

/// Runs a checker with the marked command `text`. It ended with exit code 0.
/// Gives the status of the run and the summary of the step.
fn checked(given: &str, text: &str) -> (Status, String) {
    let top = common::temp_folder("background-run");
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(CHECK).unwrap();
    let task = format!("Fix the parser.\nTest command: {given}");
    let mut run = Run::start(top.join("run-1"), &task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    let shell = Shell {
        command: format!("{MARK}{text}"),
        exit: Some(0),
        hidden: None,
    };
    run.go(&graph, &roles, &Checker(shell)).unwrap();
    (run.state.status, summary(&run.dir))
}

/// The summary of the last line of the log of a run.
fn summary(run: &Path) -> String {
    let text = fs::read_to_string(run.join("log.jsonl")).unwrap();
    let line = text.lines().last().expect("a line of the log");
    let line: Value = serde_json::from_str(line).unwrap();
    line["summary"].as_str().unwrap_or_default().to_owned()
}

#[test]
fn a_checker_command_that_the_shell_does_not_wait_for_is_no_test_run() {
    for (given, text) in NO_WAIT {
        let (status, summary) = checked(given, text);
        assert_eq!(status, Status::Stopped, "{given}: {text}: {summary}");
        assert!(summary.starts_with(HIDDEN), "{given}: {text}: {summary}");
    }
}

/// This behaviour is there before the change, and it stays.
#[test]
fn a_checker_command_that_the_shell_waits_for_stays_good() {
    for (given, text) in WAITS {
        let (status, summary) = checked(given, text);
        assert_eq!(status, Status::Done, "{given}: {text}: {summary}");
        assert_eq!(summary, SAID, "{given}: {text}");
    }
}

// ---------------------------------------------------------------------
// The builder
// ---------------------------------------------------------------------

/// The simulated tool. The file `worker.py` does its work.
const TOOL: &str = r#"#!/bin/sh
exec python3 -I "$CU_WORKER" "${0##*/}" "$CU_TOP" "$@"
"#;

/// A sheet with a copy and one builder. `TOOL` is its provider.
const BUILD: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: build
  build: {role: builder, provider: TOOL, model: m, effort: low}
"#;

/// Tells if `python3` cannot run here. With the value `CI` in the
/// environment, the test is bad and does not skip.
#[allow(clippy::print_stderr)]
fn no_python() -> bool {
    let mut python = Command::new("python3");
    let out = python.args(["-I", "-c", "import json"]).output();
    if out.is_ok_and(|o| o.status.success()) {
        return false;
    }
    assert!(env::var_os("CI").is_none(), "python3 cannot run");
    eprintln!("skipped: python3 cannot run here");
    true
}

/// Runs `name` with `args` in the project `p` of `top`, with no settings of
/// the computer. The command must be good.
fn start(top: &Path, name: &str, args: &[&str]) -> Output {
    let worker = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/engine/worker.py");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(name);
    command.args(args).current_dir(top.join("p"));
    command.env("PATH", format!("{}:{path}", top.join("bin").display()));
    command.env("CU_WORKER", worker).env("CU_TOP", top);
    command.env("HOME", top.join("home"));
    command.env("XDG_CONFIG_HOME", top.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = common::output(&mut command);
    assert!(out.status.success(), "{name} {args:?}: {out:?}");
    out
}

/// Runs a builder with `tool`. It does an edit, then the marked commands
/// `texts` with exit code 0. Gives the summary of its step.
fn built(tool: &str, no_hooks: bool, given: &str, texts: &[&str]) -> String {
    let top = common::temp_folder("background-build");
    for name in ["bin", "home", "p"] {
        fs::create_dir_all(top.join(name)).unwrap();
    }
    common::simulated_muninn(&top.join("bin"));
    common::put_tool(&top.join("bin"), tool, TOOL);
    let mut items = vec![json!({"edit": "src.txt"})];
    for text in texts {
        items.push(json!({"run": format!("{MARK}{text}"), "exit": 0}));
    }
    items.push(json!({"end": true}));
    let plan = json!({"no_hooks": no_hooks, "items": items});
    fs::write(top.join("plan.json"), plan.to_string()).unwrap();

    let command = env!("CARGO_BIN_EXE_codeumbrella");
    start(&top, command, &["init"]);
    let dir = top.join("p");
    let sheet = BUILD.replace("TOOL", tool);
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    fs::write(dir.join("src.txt"), "first\n").unwrap();
    start(&top, "git", &["init", "--quiet"]);
    start(&top, "git", &["add", "src.txt"]);
    let user = ["-c", "user.name=t", "-c", "user.email=t@t"];
    let commit = [&user[..], &["commit", "--quiet", "-m", "x"]].concat();
    start(&top, "git", &commit);
    let task = format!("Fix the parser.\nTest command: {given}");
    let args = ["--min-free-gb", "0", "run", task.as_str()];
    start(&top, command, &args);
    let mut runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    summary(&runs.next().expect("a run").unwrap().path())
}

/// The hook of the builder and the check after its end use the same rule.
/// Code marks around the test command change nothing.
#[test]
fn a_builder_cannot_end_with_a_test_command_that_the_shell_does_not_wait_for() {
    if no_python() {
        return;
    }
    let texts = ["cargo fmt --check &", "cargo test"];
    let marks = format!("`{PARTS}`");
    for tool in ["claude", "codex"] {
        for (no_hooks, given) in [(false, PARTS), (true, PARTS), (true, marks.as_str())] {
            let summary = built(tool, no_hooks, given, &texts);
            assert!(
                summary.starts_with(HIDDEN),
                "{tool} {no_hooks} {given}: {summary}"
            );
        }
    }
}

/// This behaviour is there before the change, and it stays.
#[test]
fn a_builder_with_test_commands_that_the_shell_waits_for_stays_good() {
    if no_python() {
        return;
    }
    let texts = ["cargo fmt --check", "cargo test"];
    for tool in ["claude", "codex"] {
        assert_eq!(built(tool, false, PARTS, &texts), SAID, "{tool}");
        assert_eq!(built(tool, false, PARTS, &[PARTS]), SAID, "{tool}");
    }
}
