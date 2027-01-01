//! Tests of the step `test_before`: the test command runs in the sandbox
//! of the workers, before `plan`. A bad result gets one second try. A
//! simulated worker runs the steps. No Claude, no Codex, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const TASK: &str = "Fix it.\nTest command: pytest tests/";

const CAUSE: &str = "tests/test_net.py::test_install needs pypi.org";

/// The start of the summary of a bad `test_before`.
const PREFIX: &str = "Sandbox baseline:";

/// The test command of `TASK` with the mark of the checker first.
const MARKED: &str = ": test_command; pytest tests/";

/// The count of characters of a note that `codeumbrella status` shows.
const NOTE_CHARS: usize = 300;

/// The number of tries of `test_before` in the default sheet.
const TRIES: u32 = 2;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn folder() -> common::TempDir {
    common::temp_folder("test-before")
}

/// The default sheet, with a command that does nothing in each command step.
fn sheet() -> (Graph, PathBuf) {
    let roles = root().join("roles");
    let mut graph = common::default_sheet();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    (graph, roles)
}

/// A simulated worker. The first `bad` runs of `test_before` give a bad
/// result with a cause. Each other run gives a good result.
struct Script {
    bad: u32,
    calls: Mutex<Vec<String>>,
    tasks: Mutex<Vec<String>>,
}

impl Script {
    fn new(bad: u32) -> Self {
        Self {
            bad,
            calls: Mutex::default(),
            tasks: Mutex::default(),
        }
    }

    /// The steps called, without the inspector that the default sheet has.
    fn calls(&self) -> Vec<String> {
        let all = self.calls.lock().unwrap().clone();
        all.into_iter().filter(|s| s != "inspect").collect()
    }
}

impl Worker for Script {
    /// The `trace` of `test_before` has the marked test command.
    /// Its exit code is 1 for a bad try and 0 for a good try.
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let result = self.run(job);
        let mut numbers = Numbers::default();
        if job.step == "test_before" {
            let bad = result.as_ref().is_ok_and(|o| !o.ok);
            let shell = Shell {
                command: MARKED.to_owned(),
                exit: Some(i64::from(bad)),
                hidden: None,
            };
            numbers.shells = Some(vec![shell]);
        }
        (result, numbers)
    }

    fn run(&self, job: &Job) -> Result<Outcome> {
        // `attack_tests` starts beside `attack_risks`, in each sequence.
        if job.step != "attack_tests" {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        let mut bad = false;
        if job.step == "test_before" {
            let mut tasks = self.tasks.lock().unwrap();
            tasks.push(job.task.to_owned());
            let count = u32::try_from(tasks.len()).unwrap();
            bad = count <= self.bad;
            assert!(job.reads.is_empty(), "{:?}", job.reads);
            assert!(job.writes.is_empty(), "{:?}", job.writes);
        }
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let summary = if bad {
            format!("{PREFIX} 1 bad test: {CAUSE}")
        } else if job.step == "inspect" {
            "Start again: the server gave no answer one time.\n\
             Cause: computer: no network.\n\
             Proof: the err file has ENOTFOUND."
                .to_owned()
        } else {
            format!("{} ran", job.step)
        };
        Ok(Outcome { ok: !bad, summary })
    }
}

/// A new run, and the guard of its project folder.
fn start(graph: &Graph) -> (Run, common::TempDir) {
    let dir = folder();
    let run = Run::start(dir.to_path_buf(), TASK, graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    (run, dir)
}

/// The runs with a bad result at each try of `test_before`.
fn two_bad() -> Vec<&'static str> {
    vec!["test_before"; 2]
}

#[test]
fn the_default_sheet_runs_the_test_step_after_the_copy_and_before_the_plan() {
    let (graph, _) = sheet();
    assert_eq!(graph.start, "copy");
    let copy = graph.step("copy").unwrap();
    assert_eq!(copy.next.as_deref(), Some("test_before"));
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.kind, Kind::Worker);
    assert_eq!(step.next.as_deref(), Some("recall"));
    assert!(step.reads.is_empty() && step.writes.is_empty());
}

#[test]
fn a_bad_test_step_goes_back_only_to_itself() {
    let (graph, _) = sheet();
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.on_bad.as_deref(), Some("test_before"));
    for (name, other) in &graph.steps {
        let to = other.next.as_deref() == Some("test_before");
        let back = other.on_bad.as_deref() == Some("test_before");
        let own = name == "test_before";
        assert!(!back || own, "{name} sends a bad result to test_before");
        assert!(!to || name == "copy", "{name} goes to test_before");
    }
}

#[test]
fn the_test_step_uses_a_role_with_the_sandbox_on() {
    let (graph, _) = sheet();
    let step = graph.step("test_before").unwrap();
    let role = step.role.as_deref().expect("a role");
    let rel = format!("roles/{role}.claude.json");
    let text = fs::read_to_string(root().join(&rel)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(json["sandbox"]["enabled"], true, "{rel}");
    assert_eq!(json["sandbox"]["allowUnsandboxedCommands"], false, "{rel}");
}

#[test]
fn two_bad_tries_stop_the_run_before_the_plan_with_the_cause_in_the_note() {
    let (graph, roles) = sheet();
    let worker = Script::new(TRIES);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(worker.calls(), two_bad());
    let note = &run.state.note;
    assert!(note.contains("maximum of 2 tries"), "{note}");
    assert!(note.contains(CAUSE), "{note}");
    assert!(note.contains(PREFIX), "{note}");
}

/// Exit code 1 at each of the two tries is a bad test result, not a
/// fault of the command. So the note names no `resume`.
#[test]
fn exit_code_1_two_times_shows_the_baseline_and_no_resume() {
    let (graph, roles) = sheet();
    let worker = Script::new(TRIES);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(worker.calls(), two_bad());
    let note = &run.state.note;
    let shown: String = note.chars().take(NOTE_CHARS).collect();
    assert!(shown.contains(PREFIX), "{note}");
    assert!(!note.contains("codeumbrella resume"), "{note}");
}

#[test]
fn a_good_second_try_goes_on_to_the_plan() {
    let (graph, roles) = sheet();
    let worker = Script::new(1);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    let calls = worker.calls();
    let want = [
        "test_before",
        "test_before",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
    ];
    assert_eq!(calls, want);
    let tasks = worker.tasks.lock().unwrap().clone();
    assert_eq!(tasks, [TASK, TASK]);
}

#[test]
fn the_test_step_has_the_role_checker_and_two_tries() {
    let (graph, _) = sheet();
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.role.as_deref(), Some("checker"));
    assert_eq!(step.max_tries, Some(TRIES));
}

#[test]
fn the_inspector_never_starts_a_bad_test_before_again() {
    let (graph, _) = sheet();
    let line = graph.inspector.as_ref().expect("an inspector line");
    assert!(line.no_start.iter().any(|s| s == "test_before"));
}

#[test]
fn a_bad_test_before_gives_one_record_line_with_the_wall_no_start() {
    let (graph, roles) = sheet();
    let worker = Script::new(TRIES);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("test_before"));
    let text = fs::read_to_string(run.dir.join("inspector.jsonl")).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    let line: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(line["wall"], "no_start", "{line}");
    let calls = worker.calls.lock().unwrap().clone();
    assert_eq!(calls, ["test_before", "test_before", "inspect"]);
}

#[test]
fn the_same_summary_gives_the_same_stop_in_each_run() {
    let (graph, roles) = sheet();
    let mut seen = Vec::new();
    for _ in 0..2 {
        let worker = Script::new(TRIES);
        let (mut run, _dir) = start(&graph);
        run.go(&graph, &roles, &worker).unwrap();
        let note = run.state.note.clone();
        let stopped = run.state.status == Status::Stopped;
        seen.push((stopped, run.state.at.clone(), note));
    }
    assert_eq!(seen[0], seen[1]);
    assert_eq!(seen[0].1.as_deref(), Some("test_before"));
}

#[test]
fn a_good_test_before_goes_on_to_the_plan_and_gets_the_task_with_the_test_command() {
    let (graph, roles) = sheet();
    let worker = Script::new(0);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    let tasks = worker.tasks.lock().unwrap().clone();
    assert_eq!(tasks, [TASK]);
}

#[test]
fn a_bad_test_before_uses_no_try_of_the_plan() {
    let (graph, roles) = sheet();
    let worker = Script::new(TRIES);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    assert!(!log.contains("\"step\":\"plan\""), "{log}");
    assert!(log.contains("\"step\":\"test_before\""), "{log}");
}

#[test]
fn the_skip_command_of_the_sheet_runs_the_script_of_the_project_only() {
    let graph = common::default_sheet();
    let step = graph.step("test_before").unwrap();
    let [words] = step.skip_if.as_slice() else {
        panic!("{:?}", step.skip_if)
    };
    let dir = folder();
    let skips = || {
        let words = words.iter().map(|w| w.replace("{run}", "run-7"));
        let words: Vec<String> = words.collect();
        let mut command = std::process::Command::new(&words[0]);
        command.args(&words[1..]).current_dir(&*dir);
        command.status().unwrap().success()
    };
    assert!(!skips(), "no script");
    fs::create_dir_all(dir.join(".codeumbrella")).unwrap();
    let script = dir.join(".codeumbrella/test-kept");
    for (exit, want) in [(0, true), (1, false)] {
        let text = format!("#!/bin/sh\n[ \"$1\" = run-7 ] && exit {exit}\nexit 9\n");
        fs::write(&script, text).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        fs::set_permissions(&script, mode).unwrap();
        assert_eq!(skips(), want, "exit {exit}");
    }
}
