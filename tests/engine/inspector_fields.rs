//! Tests of the four new fields of each line of `inspector.jsonl`.
//! These are the wall, the seconds, the dollars and the starts. They use a
//! simulated worker. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::{env, fs};

/// What the simulated worker gives in one try.
#[derive(Clone)]
struct Try {
    /// The `ok` of the result. `None` is a worker that broke.
    ok: Option<bool>,
    summary: String,
    dollars: Option<f64>,
}

impl Try {
    /// The same try with a cost.
    fn cost(mut self, dollars: f64) -> Self {
        self.dollars = Some(dollars);
        self
    }
}

/// A try with this `ok` and this summary, and no cost.
fn made(ok: Option<bool>, summary: &str) -> Try {
    let summary = summary.to_owned();
    let dollars = None;
    Try {
        ok,
        summary,
        dollars,
    }
}

fn good() -> Try {
    made(Some(true), "ran")
}

fn broke() -> Try {
    made(None, "")
}

/// A good result of the inspector with this summary.
fn says(summary: &str) -> Try {
    made(Some(true), summary)
}

/// A simulated worker. Each step has a list of tries. The last try of a
/// list comes again and again. A step with no list gives a good result.
/// Each try gives 1 second.
#[derive(Default)]
struct Sim {
    tries: Mutex<BTreeMap<String, Vec<Try>>>,
}

impl Sim {
    fn set(&self, step: &str, tries: &[Try]) {
        let mut all = self.tries.lock().unwrap();
        all.insert(step.to_owned(), tries.to_vec());
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        for paper in job.writes {
            let file = job.dir.join("papers").join(paper).join("file.md");
            fs::write(file, job.step).unwrap();
        }
        let mut all = self.tries.lock().unwrap();
        let list = all.entry(job.step.to_owned()).or_default();
        let next = match list.len() {
            0 => good(),
            1 => list[0].clone(),
            _ => list.remove(0),
        };
        let numbers = Numbers {
            seconds: Some(1.0),
            dollars: next.dollars,
            ..Numbers::default()
        };
        let (ok, summary) = (next.ok, next.summary);
        let outcome = ok.map(|ok| Outcome { ok, summary });
        let result = outcome.ok_or_else(|| anyhow!("the worker broke"));
        (result, numbers)
    }
}

/// A worker that gives no numbers. The step `inspect` gives a result
/// for the person, and each other step breaks.
struct Bare;

impl Worker for Bare {
    fn run(&self, job: &Job) -> Result<Outcome> {
        if job.step != "inspect" {
            return Err(anyhow!("the worker broke"));
        }
        let summary = PERSON.to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// The task of each test run.
const TASK: &str = "Add a flag to the tool.\nA second line.";

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("inspector-fields")
}

/// The `inspector` line of the test sheets.
const LINE: &str = "inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2}\n";

/// One worker step.
const ONE: &str =
    "start: w\nsteps:\n  w: {role: builder, provider: claude, model: m, effort: low}\n";

/// A worker step, then a command that gives a bad result.
const LOCKED: &str = r"start: w
steps:
  w: {role: builder, provider: claude, model: m, effort: low, next: locked}
  locked: {type: command, run: [[false]]}
";

/// A planner writes the paper `spec`. A command then adds a file to it.
const CHANGED: &str = r"start: a
steps:
  a: {role: planner, provider: claude, model: m, effort: low, writes: [spec], next: c}
  c: {type: command, run: [[touch, 'FILE']], next: b}
  b: {role: builder, provider: claude, model: m, effort: low}
";

/// A summary of the inspector with the result "Start again".
const AGAIN: &str = concat!(
    "Start again: the server gave no answer one time.\n",
    "Cause: computer: no network.\n",
    "Proof: the err file has ENOTFOUND.",
);

/// The first line of `AGAIN`.
const AGAIN_LINE: &str = "Start again: the server gave no answer one time.";

/// A summary of the inspector with the result "For the person".
const PERSON: &str = concat!(
    "For the person: the disk of the computer is full.\n",
    "Cause: computer: no free space.\n",
    "Proof: the err file has ENOSPC.",
);

/// A summary of the inspector with the result "New task".
const NEW_TASK: &str = concat!(
    "New task: the task names a file that is not there.\n",
    "Cause: task: no such file.\n",
    "Proof: the log has the error two times.",
);

/// The results that start nothing, with their names in the record.
const NO_START: [(&str, &str); 2] = [(NEW_TASK, "new task"), (PERSON, "for the person")];

/// The six fields of a line from before.
const OLD: [&str; 6] = ["time", "step", "result", "cause", "proof", "line"];

/// The four new fields of a line.
const NEW: [&str; 4] = ["wall", "seconds", "dollars", "starts"];

/// A record line from before the four new fields.
const OLD_LINE: &str = concat!(
    r#"{"cause":"c","line":"For the person: x.","proof":"p","#,
    r#""result":"for the person","step":"w","time":"2026-12-01T10:00:00Z"}"#,
);

/// The sheet `steps` with the `inspector` line.
fn with_line(steps: &str) -> String {
    format!("{LINE}{steps}")
}

/// The `inspector` line with a limit of 0 starts, and `step` as the
/// step of no start.
fn strict_line(step: &str) -> String {
    let more = format!("0, max_dollars: 2, no_start: [{step}]}}");
    LINE.replace("3, max_dollars: 2}", &more)
}

fn sheet(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    graph
}

/// Starts a run of the sheet `text` in `dir` and does its steps.
fn start_in(dir: PathBuf, text: &str, worker: &dyn Worker) -> Run {
    let graph = sheet(text);
    let mut run = Run::start(dir, TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    run
}

fn start(text: &str, worker: &dyn Worker) -> (Run, common::TempDir) {
    let dir = folder();
    (start_in(dir.join(ID), text, worker), dir)
}

/// The lines of the record of the run. A run with no record has none.
fn record(run: &Run) -> Vec<Value> {
    let path = run.dir.join("inspector.jsonl");
    let found = fs::read_to_string(path).unwrap_or_default();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    found.lines().map(parse).collect()
}

/// The last line of the record of the run.
fn last(run: &Run) -> Value {
    let lines = record(run);
    lines.last().cloned().expect("no line in the record")
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

/// The number of the field `key` of `line`.
fn number(line: &Value, key: &str) -> f64 {
    let found = line[key].as_f64();
    found.unwrap_or_else(|| panic!("{key}: {line}"))
}

/// The field `starts` of `line`.
fn starts_of(line: &Value) -> u64 {
    let found = line["starts"].as_u64();
    found.unwrap_or_else(|| panic!("starts: {line}"))
}

/// The field `wall` of `line`. A line with no wall gives "".
fn wall_of(line: &Value) -> String {
    let found = line["wall"].as_str().unwrap_or_default();
    found.to_owned()
}

/// The line has the six fields of before and the four new fields, and
/// no other field.
fn has_ten_fields(line: &Value) {
    let map = line.as_object().expect("an object");
    for key in OLD.iter().chain(&NEW) {
        assert!(map.contains_key(*key), "{key}: {line}");
    }
    assert_eq!(map.len(), 10, "{line}");
}

/// The run stopped at the step `at`, and the stop went to the person.
fn stays_stopped(run: &Run, at: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some(at));
}

/// The last decision is a refused start. It has the wall `wall` and
/// the count `starts`. Its line for the person has `words`.
fn refused_by(run: &Run, wall: &str, starts: u64, words: &str) {
    let found = last(run);
    has_ten_fields(&found);
    assert_eq!(found["wall"], wall, "{found}");
    assert_eq!(found["result"], "for the person", "{found}");
    assert_eq!(starts_of(&found), starts, "{found}");
    let text = found["line"].as_str().unwrap_or_default();
    assert!(text.contains(words), "{found}");
    assert!(text.contains(AGAIN_LINE), "{found}");
    assert_eq!(text, run.state.inspector);
}

// ---------------------------------------------------------------------
// The wall `none`
// ---------------------------------------------------------------------

#[test]
fn a_start_again_with_no_wall_has_the_wall_none() {
    let worker = Sim::default();
    worker.set("w", &[broke().cost(0.5), good()]);
    worker.set("inspect", &[says(AGAIN).cost(0.25)]);
    let (run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let found = last(&run);
    has_ten_fields(&found);
    assert_eq!(found["wall"], "none", "{found}");
    assert_eq!(found["step"], "w", "{found}");
    assert_eq!(found["result"], "start again", "{found}");
    assert_eq!(found["cause"], "computer: no network.", "{found}");
    assert_eq!(found["line"], AGAIN_LINE, "{found}");
    near(number(&found, "seconds"), 1.0);
    near(number(&found, "dollars"), 0.25);
    assert_eq!(starts_of(&found), 1, "{found}");
}

#[test]
fn a_result_with_no_start_has_the_wall_none() {
    for (summary, result) in NO_START {
        let worker = Sim::default();
        worker.set("w", &[broke()]);
        worker.set("inspect", &[says(summary)]);
        let (run, _dir) = start(&with_line(ONE), &worker);
        stays_stopped(&run, "w");
        let found = last(&run);
        has_ten_fields(&found);
        assert_eq!(found["result"], result, "{found}");
        assert_eq!(found["wall"], "none", "{found}");
        assert_eq!(starts_of(&found), 0, "{found}");
        near(number(&found, "seconds"), 1.0);
        assert_eq!(found["dollars"], Value::Null, "{found}");
    }
}

#[test]
fn an_inspector_that_breaks_has_the_wall_none() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[broke()]);
    let (run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    let found = last(&run);
    has_ten_fields(&found);
    assert_eq!(found["wall"], "none", "{found}");
    assert_eq!(starts_of(&found), 0, "{found}");
    near(number(&found, "seconds"), 1.0);
}

#[test]
fn each_start_again_writes_the_count_after_it() {
    let worker = Sim::default();
    worker.set("w", &[broke(), broke(), good()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let lines = record(&run);
    let starts: Vec<u64> = lines.iter().map(starts_of).collect();
    assert_eq!(starts, [1, 2]);
    let walls: Vec<String> = lines.iter().map(wall_of).collect();
    assert_eq!(walls, ["none", "none"]);
}

// ---------------------------------------------------------------------
// The four walls
// ---------------------------------------------------------------------

#[test]
fn a_changed_paper_gives_the_wall_changed_paper() {
    let top = folder();
    let dir = top.join(ID);
    let file = dir.join("papers/spec/more.md");
    let steps = CHANGED.replace("FILE", &file.display().to_string());
    let worker = Sim::default();
    worker.set("inspect", &[says(AGAIN)]);
    let run = start_in(dir, &with_line(&steps), &worker);
    stays_stopped(&run, "b");
    refused_by(&run, "changed_paper", 0, "put the paper back");
}

#[test]
fn a_step_of_no_start_gives_the_wall_no_start() {
    let line = LINE.replace("2}", "2, no_start: [locked]}");
    let worker = Sim::default();
    worker.set("inspect", &[says(AGAIN)]);
    let (run, _dir) = start(&(line + LOCKED), &worker);
    stays_stopped(&run, "locked");
    refused_by(&run, "no_start", 0, "the step locked");
}

#[test]
fn the_limit_of_starts_gives_the_wall_max_starts() {
    let worker = Sim::default();
    worker.set("w", &[broke().cost(0.1)]);
    worker.set("inspect", &[says(AGAIN).cost(0.31)]);
    let (run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    refused_by(&run, "max_starts", 3, "limit of 3 starts");
    let lines = record(&run);
    let walls: Vec<String> = lines.iter().map(wall_of).collect();
    assert_eq!(walls, ["none", "none", "none", "max_starts"]);
    let starts: Vec<u64> = lines.iter().map(starts_of).collect();
    assert_eq!(starts, [1, 2, 3, 3]);
    near(number(&lines[3], "dollars"), 0.31);
    near(number(&lines[3], "seconds"), 1.0);
}

#[test]
fn the_limit_of_dollars_gives_the_wall_max_dollars() {
    let worker = Sim::default();
    worker.set("w", &[broke().cost(2.5)]);
    worker.set("inspect", &[says(AGAIN).cost(0.31)]);
    let (run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    refused_by(&run, "max_dollars", 0, "limit of 2 dollars");
    near(number(&last(&run), "dollars"), 0.31);
}

#[test]
fn the_first_wall_that_holds_gives_its_name() {
    // All four walls hold: the changed paper comes first.
    let top = folder();
    let dir = top.join(ID);
    let file = dir.join("papers/spec/more.md");
    let steps = CHANGED.replace("FILE", &file.display().to_string());
    let worker = Sim::default();
    worker.set("a", &[good().cost(2.5)]);
    worker.set("inspect", &[says(AGAIN)]);
    let run = start_in(dir, &(strict_line("b") + &steps), &worker);
    stays_stopped(&run, "b");
    refused_by(&run, "changed_paper", 0, "put the paper back");

    // No start, the starts and the dollars hold: no start comes first.
    let worker = Sim::default();
    worker.set("w", &[good().cost(2.5)]);
    worker.set("inspect", &[says(AGAIN)]);
    let (run, _dir) = start(&(strict_line("locked") + LOCKED), &worker);
    stays_stopped(&run, "locked");
    refused_by(&run, "no_start", 0, "the step locked");

    // The starts and the dollars hold: the starts come first.
    let line = LINE.replace("max_starts: 3", "max_starts: 0");
    let worker = Sim::default();
    worker.set("w", &[broke().cost(2.5)]);
    worker.set("inspect", &[says(AGAIN)]);
    let (run, _dir) = start(&(line + ONE), &worker);
    stays_stopped(&run, "w");
    refused_by(&run, "max_starts", 0, "limit of 0 starts");
}

// ---------------------------------------------------------------------
// Numbers that are not there, and lines from before
// ---------------------------------------------------------------------

#[test]
fn a_worker_with_no_numbers_gives_null() {
    let (run, _dir) = start(&with_line(ONE), &Bare);
    stays_stopped(&run, "w");
    let found = last(&run);
    has_ten_fields(&found);
    assert_eq!(found["seconds"], Value::Null, "{found}");
    assert_eq!(found["dollars"], Value::Null, "{found}");
    assert_eq!(found["wall"], "none", "{found}");
    assert_eq!(starts_of(&found), 0, "{found}");
}

#[test]
fn a_record_line_from_before_stays_as_it_is() {
    let graph = sheet(&with_line(ONE));
    let top = folder();
    let mut run = Run::start(top.join(ID), TASK, &graph).unwrap();
    let path = run.dir.join("inspector.jsonl");
    fs::write(&path, format!("{OLD_LINE}\n")).unwrap();
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[says(PERSON)]);
    run.go(&graph, &roles(), &worker).unwrap();
    stays_stopped(&run, "w");
    let found = fs::read_to_string(&path).unwrap();
    let first = found.lines().next().unwrap_or_default();
    assert_eq!(first, OLD_LINE);
    let lines = record(&run);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0]["line"], "For the person: x.");
    assert!(lines[0].get("wall").is_none(), "{}", lines[0]);
    has_ten_fields(&lines[1]);
    assert_eq!(wall_of(&lines[1]), "none");
}
