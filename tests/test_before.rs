//! Tests of the step `test_before`: the test command runs one time in the
//! sandbox of the workers, before `plan`. The worker is simulated. No
//! Claude, no Codex, no network.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
mod common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

const TASK: &str = "Fix it.\nTest command: pytest tests/";

const CAUSE: &str = "tests/test_net.py::test_install needs pypi.org";

/// The start of the summary of a bad `test_before`.
const PREFIX: &str = "Sandbox baseline:";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn folder() -> common::TempDir {
    common::temp_folder("test-before")
}

/// The default sheet, with a command that does nothing in each command step.
fn sheet() -> (Graph, PathBuf) {
    let roles = root().join("roles");
    let path = root().join("graph.example.yaml");
    let mut graph = Graph::load(&path, &roles).unwrap();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    (graph, roles)
}

/// A simulated worker. The step `test_before` gives a bad result with a
/// cause, if `bad` is true. Each other step gives a good result.
struct Script {
    bad: bool,
    calls: Mutex<Vec<String>>,
    tasks: Mutex<Vec<String>>,
}

impl Script {
    fn new(bad: bool) -> Self {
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
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        if job.step == "test_before" {
            self.tasks.lock().unwrap().push(job.task.to_owned());
            assert!(job.reads.is_empty(), "{:?}", job.reads);
            assert!(job.writes.is_empty(), "{:?}", job.writes);
        }
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let bad = self.bad && job.step == "test_before";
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

#[test]
fn the_default_sheet_runs_the_test_step_after_the_copy_and_before_the_plan() {
    let (graph, _) = sheet();
    assert_eq!(graph.start, "copy");
    let copy = graph.step("copy").unwrap();
    assert_eq!(copy.next.as_deref(), Some("test_before"));
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.kind, Kind::Worker);
    assert_eq!(step.next.as_deref(), Some("plan"));
    assert!(step.reads.is_empty() && step.writes.is_empty());
}

#[test]
fn a_bad_test_step_has_no_way_back_so_the_run_stops_for_the_person() {
    let (graph, _) = sheet();
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.on_bad, None);
    for (name, other) in &graph.steps {
        let to = other.next.as_deref() == Some("test_before");
        let back = other.on_bad.as_deref() == Some("test_before");
        assert!(!back, "{name} sends a bad result to test_before");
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
fn a_bad_test_before_stops_the_run_before_the_plan_with_the_cause_in_the_note() {
    let (graph, roles) = sheet();
    let worker = Script::new(true);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(worker.calls(), ["test_before"]);
    assert!(run.state.note.contains(CAUSE), "{}", run.state.note);
    assert!(run.state.note.contains(PREFIX), "{}", run.state.note);
}

#[test]
fn the_test_step_has_the_role_checker_and_no_max_tries() {
    let (graph, _) = sheet();
    let step = graph.step("test_before").unwrap();
    assert_eq!(step.role.as_deref(), Some("checker"));
    assert_eq!(step.max_tries, None);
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
    let worker = Script::new(true);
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
    assert_eq!(calls, ["test_before", "inspect"]);
}

#[test]
fn the_same_summary_gives_the_same_stop_in_each_run() {
    let (graph, roles) = sheet();
    let mut seen = Vec::new();
    for _ in 0..2 {
        let worker = Script::new(true);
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
    let worker = Script::new(false);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(worker.calls(), ["test_before", "plan", "attack_plan"]);
    let tasks = worker.tasks.lock().unwrap().clone();
    assert_eq!(tasks, [TASK]);
}

#[test]
fn a_bad_test_before_uses_no_try_of_the_plan() {
    let (graph, roles) = sheet();
    let worker = Script::new(true);
    let (mut run, _dir) = start(&graph);
    run.go(&graph, &roles, &worker).unwrap();
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    assert!(!log.contains("\"step\":\"plan\""), "{log}");
    assert!(log.contains("\"step\":\"test_before\""), "{log}");
}
