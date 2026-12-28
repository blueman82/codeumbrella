//! Tests of the sheet line `error_is_bad`. With it, an error of a worker is
//! a bad result, and the run goes to `on_bad`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// The error of the simulated worker.
const ERROR: &str = "the worker used all its minutes";

/// The step `look` has an error. Its `on_bad` goes to `tell`, and then a
/// question comes. The inspector looks at each stop.
const SHEET: &str = "start: write
inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 1, max_dollars: 9}
steps:
  write: {role: planner, provider: claude, model: m, effort: low, writes: [spec], next: change}
  change: {type: command, run: [[true]], next: look}
  look: {role: reviewer, provider: claude, model: m, effort: low, reads: [spec], on_bad: tell, LINE}
  tell: {type: command, run: [[echo, told]], max_tries: 2, next: ask}
  ask: {type: person}
";

/// The line of these tests.
const LINE: &str = "error_is_bad: true";

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// A worker that writes its papers. It gives an error in `look`.
#[derive(Default)]
struct Broken {
    calls: Mutex<Vec<String>>,
}

impl Worker for Broken {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        if job.step == "look" {
            bail!(ERROR);
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// Does a run of `SHEET` with this line in the step `look`. The step
/// `change` runs `command` first.
fn run_with(line: &str, command: Option<&str>) -> (Run, Vec<String>, common::TempDir) {
    let text = SHEET.replace("LINE", line);
    let mut graph: Graph = yaml_serde::from_str(&text).unwrap();
    graph.check(&roles()).unwrap();
    let dir = common::temp_folder("no-result");
    let mut run = Run::start(dir.join("run-1"), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    if let Some(command) = command {
        let paper = run.dir.join("papers/spec/file.md");
        let command = format!("{command} '{}'", paper.display());
        let words = ["sh", "-c", &command].map(str::to_owned).to_vec();
        graph.steps.get_mut("change").unwrap().run = vec![words];
    }
    let worker = Broken::default();
    run.go(&graph, &roles(), &worker).unwrap();
    let calls = worker.calls.into_inner().unwrap();
    (run, calls, dir)
}

#[test]
fn an_error_of_the_worker_goes_to_on_bad_and_to_the_question() {
    let (run, calls, _dir) = run_with(LINE, None);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("ask"));
    assert_eq!(calls, ["write", "look"], "the inspector must not start");
    let result = &run.state.results["look"];
    assert!(!result.ok, "a good result");
    let summary = &result.summary;
    assert!(summary.starts_with("No result: "), "{summary}");
    assert!(summary.contains(ERROR), "{summary}");
    // The log has the same result.
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let lines = log.lines().map(|l| serde_json::from_str(l).unwrap());
    let lines: Vec<Value> = lines.collect();
    let look = lines.iter().find(|l| l["step"] == "look").unwrap();
    assert_eq!(look["ok"], false, "{look}");
    assert_eq!(look["summary"], summary.as_str(), "{look}");
}

#[test]
fn without_the_line_an_error_of_the_worker_stops_the_run() {
    let (run, calls, _dir) = run_with("max_tries: 2", None);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("look"));
    assert!(run.state.note.contains(ERROR), "{}", run.state.note);
    assert_eq!(calls[..3], ["write", "look", "inspect"]);
}

#[test]
fn a_changed_paper_stops_the_run_also_with_the_line() {
    let (run, calls, _dir) = run_with(LINE, Some("echo more >>"));
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("look"));
    let note = &run.state.note;
    assert!(note.contains("the paper spec"), "{note}");
    assert!(!calls.contains(&"look".to_owned()), "{calls:?}");
}
