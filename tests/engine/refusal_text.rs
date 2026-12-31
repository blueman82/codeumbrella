//! Tests of the text that a builder gets after a good result with no good
//! test run. The worker is simulated and writes its `trace` as Claude does.
//! The built command does the work of the hook. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Mutex;

/// The summary of the simulated worker.
const SAID: &str = "I am done.";

/// A marked run of one test target.
const TARGET: &str = ": test_command; cargo test --test queue";

/// The middle of the line of the check.
const EDIT: &str = concat!(
    "after its last edit. An edit of an earlier try with no good test run ",
    "counts too.",
);

/// The end of the line of the check.
const SELECT: &str = concat!(
    "If this part has test targets, run only the test targets that your ",
    "change can break, each one in full.",
);

/// The full text of the refusal after the line of the check.
const MORE: &str = concat!(
    "The supervisor does not accept this good result. Run the test targets ",
    "that your change can break, each one in full, and each other part of ",
    "the test command. If your change can break no target of a test part, ",
    "run one target of that part. If it can break all targets, or if you ",
    "cannot tell which ones, run the targets nearest to your changed files. ",
    "A later step runs all tests. Run all tests only if no language page ",
    "names the targets, or after an incorrect target name. Run each one as ",
    "one command, with the mark `: test_command; ` at its start. Then give ",
    "your result again. If a part gets no good run, give `ok: false` and ",
    "name the part.",
);

/// A simulated builder. It changes a file and then runs `commands`, each with
/// its exit code. It tries to give a good result before the first command and
/// after each command.
struct Sim<'a> {
    commands: &'a [(&'a str, i64)],
    refusals: Mutex<Vec<Option<String>>>,
}

impl Sim<'_> {
    /// Tries to give a good result, and keeps the refusal of the hook.
    fn try_to_end(&self, trace: &Path) {
        self.refusals.lock().unwrap().push(refusal(trace));
    }
}

impl Worker for Sim<'_> {
    fn run(&self, job: &Job) -> Result<Outcome> {
        fs::write(job.dir.join("work/file"), "changed")?;
        let trace = job.dir.join(format!("{}.1.trace.jsonl", job.step));
        fs::write(&trace, "")?;
        self.try_to_end(&trace);
        for (n, (command, exit)) in self.commands.iter().enumerate() {
            add_command(&trace, n, command, *exit)?;
            self.try_to_end(&trace);
        }
        Ok(Outcome {
            ok: true,
            summary: SAID.to_owned(),
        })
    }
}

/// Adds a shell command and its result to the file `trace`.
fn add_command(trace: &Path, n: usize, command: &str, exit: i64) -> Result<()> {
    let call = json!({
        "type": "tool_use",
        "id": format!("toolu_{n}"),
        "name": "Bash",
        "input": { "command": command },
    });
    let back = json!({
        "type": "tool_result",
        "tool_use_id": format!("toolu_{n}"),
        "content": format!("Exit code {exit}"),
        "is_error": exit != 0,
    });
    let lines = [
        json!({ "type": "assistant", "message": { "content": [call] } }),
        json!({ "type": "user", "message": { "content": [back] } }),
    ];
    let mut all = fs::read_to_string(trace)?;
    for line in lines {
        all.push_str(&line.to_string());
        all.push('\n');
    }
    fs::write(trace, all)?;
    Ok(())
}

/// Gives a good result to the hook of the built command, as Claude does. It
/// gives the text of the refusal, or `None` if the hook accepts the result.
fn refusal(trace: &Path) -> Option<String> {
    let input = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "StructuredOutput",
        "tool_input": { "ok": true, "summary": SAID },
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .arg("hook")
        .env("CODEUMBRELLA_TRACE", trace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the hook");
    let mut pipe = child.stdin.take().expect("the input of the hook");
    let input = input.to_string();
    pipe.write_all(input.as_bytes()).expect("write the input");
    drop(pipe);
    let output = common::finish(child);
    assert!(output.status.success(), "{output:?}");
    let answer = serde_json::from_slice::<Value>(&output.stdout);
    let answer = answer.unwrap_or_default();
    let reason = &answer["hookSpecificOutput"]["permissionDecisionReason"];
    reason.as_str().map(str::to_owned)
}

/// What one builder step gives. It has the status of the run and the summary
/// of the step in the log. It also has the refusal of each try to end.
struct Ran {
    status: Status,
    summary: String,
    refusals: Vec<Option<String>>,
}

impl Ran {
    /// The line of the check and the lines after it, from the refusal with
    /// the number `n`.
    fn refused(&self, n: usize) -> (&str, &str) {
        let all = self.refusals[n].as_deref().expect("a refusal");
        all.split_once('\n').expect("two lines")
    }
}

/// Runs one builder step of a task with the line `Test command:`.
fn run(given: &str, commands: &[(&str, i64)]) -> Ran {
    let top = common::temp_folder("refusal-text");
    let sheet = "start: w\nsteps:\n  w: {role: builder}\n";
    let graph: Graph = yaml_serde::from_str(sheet).unwrap();
    let dir = top.join(".codeumbrella/runs/run-1796000000-0001");
    let task = format!("Fix the parser.\nTest command: {given}");
    let mut run = Run::start(dir.clone(), &task, &graph).unwrap();
    let work = dir.join("work");
    fs::write(work.join("file"), "x").unwrap();
    let git = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&work)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status();
    assert!(git.expect("start git").success(), "git init");
    let sim = Sim {
        commands,
        refusals: Mutex::new(Vec::new()),
    };
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    run.go(&graph, &roles, &sim).unwrap();
    let log = fs::read_to_string(dir.join("log.jsonl")).expect("a log");
    let last = log.lines().next_back().expect("a line in the log");
    let last: Value = serde_json::from_str(last).unwrap();
    Ran {
        status: run.state.status,
        summary: last["summary"].as_str().unwrap_or_default().to_owned(),
        refusals: sim.refusals.into_inner().unwrap(),
    }
}

/// The full line of the check for a `part` with no good run.
fn check_line(part: &str) -> String {
    let start = format!("No test run: the builder has no complete run of `{part}`");
    let next = format!("Next: run `: test_command; {part}`.");
    format!("{start} {EDIT} {next} {SELECT}")
}

#[test]
fn the_line_of_the_check_names_the_part_and_the_selected_targets() {
    let ran = run("cargo test", &[]);
    let (line, _) = ran.refused(0);
    assert_eq!(line, check_line("cargo test"));
    // The supervisor gives the same line with no hook.
    assert_eq!(ran.status, Status::Stopped, "{}", ran.summary);
    assert_eq!(ran.summary, format!("{line}\n{SAID}"));
}

#[test]
fn the_refusal_tells_each_test_run_that_is_necessary() {
    let ran = run("cargo test", &[]);
    let (_, more) = ran.refused(0);
    assert_eq!(more, MORE);
}

#[test]
fn the_refusal_after_an_incorrect_target_name_tells_to_run_all_tests() {
    let bad = ": test_command; cargo test --test nope";
    let ran = run("cargo test", &[(bad, 101)]);
    let (line, more) = ran.refused(1);
    assert!(line.starts_with("Exit code 101:"), "{line}");
    assert_eq!(more, MORE);
}

#[test]
fn a_selected_target_and_each_other_part_are_sufficient() {
    let fmt = ": test_command; cargo fmt --check";
    let given = "cargo fmt --check && cargo test";
    let ran = run(given, &[(TARGET, 0), (fmt, 0)]);
    // The run of the target does not replace the layout check.
    let (line, _) = ran.refused(1);
    let missing = "`: test_command; cargo fmt --check`";
    assert!(line.starts_with("No test run:"), "{line}");
    assert!(line.contains(missing), "{line}");
    assert_eq!(ran.refusals[2], None);
    assert_eq!(ran.status, Status::Done, "{}", ran.summary);
    assert_eq!(ran.summary, SAID);
}
