//! Tests of the lines `provider`, `model` and `effort` of the sheet line
//! `inspector`. They use a simulated worker. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Provider};
use std::path::PathBuf;
use std::sync::Mutex;
use std::{env, fs};

/// What one job of the worker got: the step, the provider, the model and
/// the effort.
type Seen = (String, Option<Provider>, Option<String>, Option<String>);

/// The summary of the inspector.
const PERSON: &str = "For the person: the disk is full.";

/// The id of each test run.
const ID: &str = "run-1796000000-0002";

/// One worker step.
const ONE: &str = r"start: w
steps:
  w: {role: builder, provider: claude, model: opus, effort: high}
";

/// The copy of the default sheet for the fuzzer.
const SEED: &str = "fuzz/seeds/fuzz_sheet/graph.example.yaml";

/// Values that the check refuses in a `model` or an `effort` line.
const BAD: [&str; 6] = ["''", "'-x'", "'a b'", "a/b", "'x;y'", "é"];

/// Values that the check accepts in a `model` or an `effort` line.
const GOOD: [&str; 4] = ["sonnet", "medium", "gpt-6.2-sol", "x_1.2"];

/// A simulated worker. The step `w` breaks. The inspector gives the
/// result "For the person". It keeps what each job got.
#[derive(Default)]
struct Sim {
    seen: Mutex<Vec<Seen>>,
}

impl Sim {
    /// What each job of the step `step` got.
    fn of(&self, step: &str) -> Vec<Seen> {
        let all = self.seen.lock().unwrap().clone();
        all.into_iter().filter(|s| s.0 == step).collect()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let model = job.model.map(str::to_owned);
        let effort = job.effort.map(str::to_owned);
        let one = (job.step.to_owned(), job.provider, model, effort);
        self.seen.lock().unwrap().push(one);
        let result = if job.step == "inspect" {
            let summary = PERSON.to_owned();
            Ok(Outcome { ok: true, summary })
        } else {
            Err(anyhow!("the worker broke"))
        };
        (result, Numbers::default())
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("inspector-model")
}

/// What a job of the step `step` gets.
fn job(step: &str, provider: Provider, model: &str, effort: &str) -> Seen {
    let own = |v: &str| Some(v.to_owned());
    (step.to_owned(), Some(provider), own(model), own(effort))
}

/// The three lines, with these values for `model` and `effort`.
fn lines(model: &str, effort: &str) -> String {
    format!("provider: codex, model: {model}, effort: {effort}")
}

/// A sheet with one worker step and an `inspector` line. The text
/// `extra` comes right after the role.
fn sheet(extra: &str) -> String {
    let line = format!("role: inspector, {extra}, max_starts: 3, max_dollars: 2");
    format!("inspector: {{{line}}}\n{ONE}")
}

/// A sheet with one worker step that has the lines `extra`.
fn step_sheet(extra: &str) -> String {
    format!("start: w\nsteps:\n  w: {{role: builder, {extra}}}\n")
}

/// The error of the check for the sheet `text`. `None`: a good sheet.
fn error(text: &str) -> Option<String> {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).err().map(|e| format!("{e:#}"))
}

/// Does a run of the sheet `text` with the simulated worker.
fn go(text: &str) -> (Run, Sim, common::TempDir) {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    let sim = Sim::default();
    let top = folder();
    let mut run = Run::start(top.join(ID), "A task.", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    (run, sim, top)
}

#[test]
fn the_inspect_job_gets_the_three_values_of_the_line() {
    let (run, sim, _dir) = go(&sheet(&lines("sonnet", "medium")));
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let want = job("inspect", Provider::Codex, "sonnet", "medium");
    assert_eq!(sim.of("inspect"), [want]);
    // The step `w` keeps its own values.
    let want = job("w", Provider::Claude, "opus", "high");
    assert_eq!(sim.of("w"), [want]);
}

#[test]
fn the_check_refuses_a_bad_model_or_effort_of_the_inspector() {
    for value in BAD {
        for extra in [lines(value, "low"), lines("opus", value)] {
            let text = sheet(&extra);
            let found = error(&text);
            let said = found.unwrap_or_else(|| panic!("not refused: {text}"));
            assert!(said.contains("inspector"), "{said}");
        }
    }
}

#[test]
fn the_check_accepts_a_good_model_and_effort_of_the_inspector() {
    for value in GOOD {
        let text = sheet(&lines(value, value));
        assert_eq!(error(&text), None, "{value}");
    }
}

#[test]
fn the_inspector_line_and_a_step_use_the_same_check() {
    for value in BAD.into_iter().chain(GOOD) {
        for extra in [lines(value, "low"), lines("opus", value)] {
            let by_line = error(&sheet(&extra)).is_some();
            let by_step = error(&step_sheet(&extra)).is_some();
            assert_eq!(by_line, by_step, "{extra}");
        }
    }
}

#[test]
fn the_default_sheet_sets_claude_sonnet_and_medium_for_the_inspector() {
    for rel in ["graph.example.yaml", SEED] {
        let path = root().join(rel);
        let graph = Graph::load(&path, &roles()).unwrap();
        let line = graph.inspector.as_ref().expect("no inspector line");
        assert_eq!(line.role, "inspector", "{rel}");
        assert_eq!(line.provider, Some(Provider::Claude), "{rel}");
        assert_eq!(line.model.as_deref(), Some("sonnet"), "{rel}");
        assert_eq!(line.effort.as_deref(), Some("medium"), "{rel}");
        assert_eq!(line.max_starts, 3, "{rel}");
        assert_eq!(line.max_dollars, 200, "{rel}");
        assert_eq!(
            line.no_start,
            [
                "no_locked_files",
                "test_before",
                "supervisor_check",
                "look_for_outdated_test",
                "required_checks",
                "do_tasks"
            ],
            "{rel}"
        );
    }
    let read = |rel: &str| fs::read(root().join(rel)).unwrap();
    assert_eq!(read(SEED), read("graph.example.yaml"));
}
