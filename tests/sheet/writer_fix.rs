//! Tests of the writer that corrects a sentence of the PR text after a bad
//! check: the run path.
//! No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{env, fs};

/// The report of the simulated reviewer.
const REPORT: &str = "body.md: the sentence with `still` is a violation of STE.";

/// The fan parts of `check`.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("writerfix")
}

/// The default sheet. Each command step gets a command that does nothing.
fn quiet_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    let mut graph = Graph::load(&path, &root().join("roles")).unwrap();
    for step in graph.steps.values_mut() {
        if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// The lines of a log file.
fn log(path: &Path) -> Result<Vec<Value>> {
    let mut found = Vec::new();
    for line in fs::read_to_string(path)?.lines() {
        found.push(serde_json::from_str(line)?);
    }
    Ok(found)
}

/// A simulated worker. The reviewer gives one bad result with `REPORT`.
/// Each call of `write_pr` keeps the log of that moment.
#[derive(Default)]
struct Sim {
    refused: Mutex<bool>,
    logs: Mutex<Vec<Vec<Value>>>,
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        if job.step == "write_pr" {
            let lines = log(&job.dir.join("log.jsonl"))?;
            self.logs.lock().unwrap().push(lines);
        }
        let mut done = self.refused.lock().unwrap();
        let bad = job.step == "check_review" && !*done;
        *done |= bad;
        let summary = if bad { REPORT } else { "good work" };
        Ok(Outcome {
            ok: !bad,
            summary: summary.to_owned(),
        })
    }
}

/// The names of the steps of log lines, with no fan part.
fn names(lines: &[Value]) -> Vec<&str> {
    let all = lines.iter().filter_map(|l| l["step"].as_str());
    all.filter(|s| !PARTS.contains(s)).collect()
}

#[test]
fn a_violation_goes_through_repair_and_write_pr_to_check() {
    let graph = quiet_sheet();
    let sim = Sim::default();
    let roles = root().join("roles");
    let top = folder();
    let dir = top.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &sim).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &sim).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    // The yes at the tests question gave the plan new tries.
    assert_eq!(run.state.tries.get("plan"), Some(&0));

    let lines = log(&run.dir.join("log.jsonl")).unwrap();
    let all = names(&lines);
    let from = all.iter().position(|s| *s == "write_pr").unwrap();
    let want = [
        "write_pr",
        "size_check",
        "ste_check",
        "check",
        "repair",
        "look_for_lesson",
        "write_pr",
        "size_check",
        "ste_check",
        "check",
    ];
    assert_eq!(all[from..from + want.len()], want, "{all:?}");
    let plans = all.iter().filter(|s| **s == "plan").count();
    assert_eq!(plans, 1, "{all:?}");
    let questions = all.iter().filter(|s| **s == "look_at_tests");
    assert_eq!(questions.count(), 1, "{all:?}");

    // What the writer can read in its second call.
    let logs = sim.logs.lock().unwrap();
    assert_eq!(logs.len(), 2);
    let second = &logs[1];
    assert!(names(second).ends_with(&["repair", "look_for_lesson"]));
    let check = second.iter().rev().find(|l| l["step"] == "check");
    let check = check.expect("no line of check");
    assert_eq!(check["ok"], false);
    let summary = check["summary"].as_str().unwrap();
    assert!(summary.contains(REPORT), "{summary}");
}
