//! Tests of the inspector. They check its start after a stop, its results,
//! its limits, its record and the question note. They also check the lines
//! of the default sheet and the settings files. They use a simulated
//! worker. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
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

fn bad() -> Try {
    made(Some(false), "it is bad")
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
#[derive(Default)]
struct Sim {
    tries: Mutex<BTreeMap<String, Vec<Try>>>,
    /// The steps that ran.
    calls: Mutex<Vec<String>>,
    /// What each call of `inspect` got. The items are the result before,
    /// the notebook status and the file name of the rules page.
    seen: Mutex<Vec<[String; 3]>>,
}

impl Sim {
    fn set(&self, step: &str, tries: &[Try]) {
        let mut all = self.tries.lock().unwrap();
        all.insert(step.to_owned(), tries.to_vec());
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// How many times the worker did the step.
    fn count(&self, step: &str) -> usize {
        self.calls().iter().filter(|c| *c == step).count()
    }

    fn seen(&self) -> Vec<[String; 3]> {
        self.seen.lock().unwrap().clone()
    }

    /// Keeps what the inspector got.
    fn keep(&self, job: &Job) {
        let before = job.before.map(|o| o.summary.clone());
        let state = fs::read_to_string(job.dir.join("state.json"));
        let state: Value = serde_json::from_str(&state.unwrap()).unwrap();
        let status = state["status"].as_str().unwrap_or_default();
        let name = job.rules.file_name().unwrap_or_default();
        let rules = name.to_string_lossy().into_owned();
        let got = [before.unwrap_or_default(), status.to_owned(), rules];
        self.seen.lock().unwrap().push(got);
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        self.calls.lock().unwrap().push(job.step.to_owned());
        if job.step == "inspect" {
            self.keep(job);
        }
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

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

fn text(rel: &str) -> String {
    let read = fs::read_to_string(root().join(rel));
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    let parsed = serde_json::from_str(&text(rel));
    parsed.unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// The task of each test run.
const TASK: &str = "Add a flag to the tool.\nA second line.";

/// The copy of the default sheet for the fuzzer.
const SEED: &str = "fuzz/seeds/fuzz_sheet/graph.example.yaml";

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("inspector")
}

/// The `inspector` line of the test sheets.
const LINE: &str = "inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2}\n";

/// One worker step.
const ONE: &str =
    "start: w\nsteps:\n  w: {role: builder, provider: claude, model: m, effort: low}\n";

/// One worker step with 2 tries. A bad result goes to the same step.
const TWICE: &str = r"start: w
steps:
  w: {role: builder, provider: claude, model: m, effort: low, max_tries: 2, on_bad: w}
";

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

/// A worker, a question, and a worker for a no.
const ASKED: &str = r"start: w
steps:
  w: {role: builder, provider: claude, model: m, effort: low, next: ask}
  ask: {type: person, on_bad: again, next: end}
  again: {role: builder, provider: claude, model: m, effort: low, max_tries: 3, next: ask}
  end: {type: command, run: [[true]]}
";

/// One question.
const ASK: &str = "start: ask\nsteps:\n  ask: {type: person}\n";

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

/// The first line of `PERSON`.
const PERSON_LINE: &str = "For the person: the disk of the computer is full.";

/// A summary of the inspector with the result "New task".
const NEW_TASK: &str = concat!(
    "New task: the task names a file that is not there.\n",
    "Cause: task: no such file.\n",
    "Proof: the log has the error two times.",
);

/// The first line of `NEW_TASK`.
const NEW_TASK_LINE: &str = "New task: the task names a file that is not there.";

/// The sheet `steps` with the `inspector` line.
fn with_line(steps: &str) -> String {
    format!("{LINE}{steps}")
}

fn sheet(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    graph
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &roles()).unwrap()
}

/// Starts a run of the sheet `text` in `dir` and does its steps.
fn start_in(dir: PathBuf, text: &str, task: &str, sim: &Sim) -> (Graph, Run) {
    let graph = sheet(text);
    let mut run = Run::start(dir, task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (graph, run)
}

fn start(text: &str, sim: &Sim) -> (Graph, Run, common::TempDir) {
    let dir = folder();
    let (graph, run) = start_in(dir.join(ID), text, TASK, sim);
    (graph, run, dir)
}

/// The lines of the record of the run. A run with no record has none.
fn record(run: &Run) -> Vec<Value> {
    let path = run.dir.join("inspector.jsonl");
    let found = fs::read_to_string(path).unwrap_or_default();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    found.lines().map(parse).collect()
}

/// The field `result` of each line of the record.
fn results(run: &Run) -> Vec<String> {
    let lines = record(run);
    let one = |l: &Value| l["result"].as_str().unwrap_or_default().to_owned();
    lines.iter().map(one).collect()
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

/// The run stopped at the step `at`, and the stop went to the person.
fn stays_stopped(run: &Run, at: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some(at));
    let line = &run.state.inspector;
    assert!(line.starts_with("For the person: "), "{line}");
    let all = results(run);
    assert_eq!(all.last().map(String::as_str), Some("for the person"));
}

// ---------------------------------------------------------------------
// The three results
// ---------------------------------------------------------------------

#[test]
fn a_start_again_does_the_stopped_step_again() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(worker.calls(), ["w", "inspect", "w"]);
    assert_eq!(run.state.starts, 1);
    // The line for the person goes when the run goes on.
    assert!(run.state.inspector.is_empty(), "{}", run.state.inspector);
    let lines = record(&run);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert_eq!(line["step"], "w", "{line}");
    assert_eq!(line["result"], "start again", "{line}");
    assert_eq!(line["cause"], "computer: no network.", "{line}");
    assert_eq!(line["proof"], "the err file has ENOTFOUND.", "{line}");
    assert_eq!(line["line"], AGAIN_LINE, "{line}");
    let time = line["time"].as_str().unwrap_or_default();
    assert!(time.len() >= 20 && time.ends_with('Z'), "{line}");
}

#[test]
fn the_inspector_writes_no_line_in_the_log() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    let steps: Vec<Value> = log.lines().map(parse).collect();
    let name = |v: &Value| v["step"].as_str().map(str::to_owned);
    let names: Vec<String> = steps.iter().filter_map(name).collect();
    assert_eq!(names, ["w", "w"]);
}

#[test]
fn the_inspector_gets_the_stop_note_while_the_run_says_running() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[says(PERSON)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    let seen = worker.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    let [before, status, rules] = &seen[0];
    assert!(before.starts_with("Step w: "), "{before}");
    assert!(before.contains("the worker broke"), "{before}");
    assert_eq!(status, "Running");
    assert_eq!(rules, "inspector.md");
    // The stop note stays as it was.
    assert_eq!(&run.state.note, before);
}

#[test]
fn a_bad_result_with_no_on_bad_keeps_running_for_the_inspector() {
    let worker = Sim::default();
    worker.set("w", &[bad()]);
    worker.set("inspect", &[says(PERSON)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    assert_eq!(worker.calls(), ["w", "inspect"]);
    let seen = worker.seen();
    let [before, status, _] = &seen[0];
    assert!(before.starts_with("Step w gave a bad result: "), "{before}");
    assert_eq!(status, "Running");
}

#[test]
fn a_step_at_its_max_tries_keeps_running_for_the_inspector() {
    let worker = Sim::default();
    worker.set("w", &[bad()]);
    worker.set("inspect", &[says(PERSON)]);
    let (_, run, _dir) = start(&with_line(TWICE), &worker);
    stays_stopped(&run, "w");
    assert_eq!(worker.calls(), ["w", "w", "inspect"]);
    let seen = worker.seen();
    let [before, status, _] = &seen[0];
    assert!(before.contains("maximum of 2 tries"), "{before}");
    assert_eq!(status, "Running");
}

#[test]
fn a_result_for_the_person_keeps_the_run_stopped() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[says(PERSON)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    assert_eq!(worker.calls(), ["w", "inspect"]);
    assert_eq!(run.state.inspector, PERSON_LINE);
    assert_eq!(run.state.starts, 0);
    let lines = record(&run);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["step"], "w");
    assert_eq!(lines[0]["line"], PERSON_LINE);
    assert_eq!(lines[0]["cause"], "computer: no free space.");
    assert_eq!(lines[0]["proof"], "the err file has ENOSPC.");
    // The numbers of the inspector are in the total of the run.
    assert_eq!(run.state.total.workers, 2);
}

#[test]
fn a_result_new_task_keeps_the_run_stopped() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[says(NEW_TASK)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("w"));
    assert_eq!(worker.calls(), ["w", "inspect"]);
    assert_eq!(run.state.inspector, NEW_TASK_LINE);
    assert_eq!(run.state.starts, 0);
    assert_eq!(results(&run), ["new task"]);
}

#[test]
fn a_result_that_the_supervisor_does_not_know_goes_to_the_person() {
    let odd = [
        made(Some(false), AGAIN),
        says("The step was slow."),
        says("start again: with a small letter."),
        says("Start again with no colon."),
        says(""),
    ];
    for one in odd {
        let worker = Sim::default();
        worker.set("w", &[broke()]);
        worker.set("inspect", &[one]);
        let (_, run, _dir) = start(&with_line(ONE), &worker);
        stays_stopped(&run, "w");
        assert_eq!(worker.calls(), ["w", "inspect"]);
        assert_eq!(run.state.starts, 0);
        let line = &run.state.inspector;
        assert!(line.contains("no known result"), "{line}");
    }
}

#[test]
fn empty_lines_before_the_result_do_not_count() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[says("\n  Start again: a new try.")]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(record(&run)[0]["line"], "Start again: a new try.");
    // A summary with no `Cause:` line and no `Proof:` line.
    assert_eq!(record(&run)[0]["cause"], "");
    assert_eq!(record(&run)[0]["proof"], "");
}

#[test]
fn an_inspector_that_breaks_gives_the_stop_to_the_person() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[broke()]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    assert_eq!(worker.calls(), ["w", "inspect"]);
    let line = &run.state.inspector;
    assert!(line.contains("the inspector gave no result"), "{line}");
    assert!(line.contains("the worker broke"), "{line}");
    let lines = record(&run);
    let cause = lines[0]["cause"].as_str().unwrap_or_default();
    assert!(cause.contains("the worker broke"), "{cause}");
}

#[test]
fn a_start_again_gives_the_step_new_tries() {
    let worker = Sim::default();
    worker.set("w", &[bad(), bad(), good()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&with_line(TWICE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(worker.calls(), ["w", "w", "inspect", "w"]);
    assert_eq!(run.state.tries.get("w"), Some(&1));
    let seen = worker.seen();
    let before = &seen[0][0];
    assert!(before.contains("maximum of 2 tries"), "{before}");
}

// ---------------------------------------------------------------------
// The limits
// ---------------------------------------------------------------------

#[test]
fn the_inspector_starts_a_run_3_times_at_the_maximum() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    stays_stopped(&run, "w");
    assert_eq!(worker.count("w"), 4);
    assert_eq!(worker.count("inspect"), 4);
    assert_eq!(run.state.starts, 3);
    let line = &run.state.inspector;
    assert!(line.contains("limit of 3 starts"), "{line}");
    let again = "start again";
    assert_eq!(results(&run), [again, again, again, "for the person"]);
    // No worker gave a cost, so only the limit of starts counted.
    assert_eq!(run.state.total.workers, 8);
    assert_eq!(run.state.total.no_cost, 8);
}

#[test]
fn the_sheet_sets_the_limit_of_starts() {
    for (limit, calls) in [(0, 1), (1, 2), (2, 3)] {
        let new = format!("max_starts: {limit}");
        let text = LINE.replace("max_starts: 3", &new) + ONE;
        let worker = Sim::default();
        worker.set("w", &[broke()]);
        worker.set("inspect", &[says(AGAIN)]);
        let (_, run, _dir) = start(&text, &worker);
        stays_stopped(&run, "w");
        assert_eq!(worker.count("w"), calls, "{limit}");
        assert_eq!(worker.count("inspect"), calls, "{limit}");
        assert_eq!(run.state.starts, limit);
        let want = format!("limit of {limit} starts");
        let line = &run.state.inspector;
        assert!(line.contains(&want), "{line}");
    }
}

#[test]
fn a_cost_at_the_limit_stops_a_start() {
    // 1.5 and 0.5 are 2 dollars. At that cost or above, no start.
    for (step, inspect) in [(1.5, 0.5), (1.9, 0.6), (2.5, 0.0)] {
        let worker = Sim::default();
        worker.set("w", &[broke().cost(step)]);
        worker.set("inspect", &[says(AGAIN).cost(inspect)]);
        let (_, run, _dir) = start(&with_line(ONE), &worker);
        stays_stopped(&run, "w");
        assert_eq!(worker.calls(), ["w", "inspect"]);
        assert_eq!(run.state.starts, 0);
        let line = &run.state.inspector;
        assert!(line.contains("limit of 2 dollars"), "{line}");
        near(run.state.total.dollars, step + inspect);
    }
}

#[test]
fn a_cost_below_the_limit_lets_the_inspector_start() {
    let worker = Sim::default();
    worker.set("w", &[broke().cost(0.5), good().cost(0.5)]);
    worker.set("inspect", &[says(AGAIN).cost(0.25)]);
    let (_, run, _dir) = start(&with_line(ONE), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(worker.calls(), ["w", "inspect", "w"]);
    near(run.state.total.dollars, 1.25);
}

#[test]
fn a_worker_with_no_cost_keeps_the_limit_of_dollars() {
    // One worker gives a cost at the limit, and one gives no cost.
    let pairs = [
        (broke().cost(2.5), says(AGAIN)),
        (broke(), says(AGAIN).cost(2.0)),
    ];
    for (step, inspect) in pairs {
        let worker = Sim::default();
        worker.set("w", &[step]);
        worker.set("inspect", &[inspect]);
        let (_, run, _dir) = start(&with_line(ONE), &worker);
        stays_stopped(&run, "w");
        assert_eq!(worker.calls(), ["w", "inspect"]);
        assert_eq!(run.state.starts, 0);
        assert_eq!(run.state.total.no_cost, 1);
        let line = &run.state.inspector;
        assert!(line.contains("limit of 2 dollars"), "{line}");
    }
}

/// The results that start nothing. Each one has its summary, its line
/// and its name in the record.
const NO_START: [(&str, &str, &str); 2] = [
    (NEW_TASK, NEW_TASK_LINE, "new task"),
    (PERSON, PERSON_LINE, "for the person"),
];

/// The run stopped at the step `at`. The line and the result are those
/// of the inspector, with no change.
fn keeps_line(run: &Run, at: &str, line: &str, result: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some(at));
    assert_eq!(run.state.inspector, line);
    assert_eq!(run.state.starts, 0);
    assert_eq!(results(run), [result]);
}

#[test]
fn the_limit_of_starts_changes_no_other_result() {
    let text = LINE.replace("max_starts: 3", "max_starts: 0") + ONE;
    for (summary, line, result) in NO_START {
        let worker = Sim::default();
        worker.set("w", &[broke()]);
        worker.set("inspect", &[says(summary)]);
        let (_, run, _dir) = start(&text, &worker);
        keeps_line(&run, "w", line, result);
    }
}

#[test]
fn the_limit_of_dollars_changes_no_other_result() {
    for (summary, line, result) in NO_START {
        let worker = Sim::default();
        worker.set("w", &[broke().cost(2.5)]);
        worker.set("inspect", &[says(summary)]);
        let (_, run, _dir) = start(&with_line(ONE), &worker);
        keeps_line(&run, "w", line, result);
    }
}

#[test]
fn a_step_of_no_start_changes_no_other_result() {
    let text = LINE.replace("2}", "2, no_start: [locked]}") + LOCKED;
    for (summary, line, result) in NO_START {
        let worker = Sim::default();
        worker.set("inspect", &[says(summary)]);
        let (_, run, _dir) = start(&text, &worker);
        keeps_line(&run, "locked", line, result);
    }
}

#[test]
fn a_changed_paper_changes_no_other_result() {
    for (summary, line, result) in NO_START {
        let top = folder();
        let dir = top.join(ID);
        let file = dir.join("papers/spec/more.md");
        let text = CHANGED.replace("FILE", &file.display().to_string());
        let worker = Sim::default();
        worker.set("inspect", &[says(summary)]);
        let (_, run) = start_in(dir, &with_line(&text), TASK, &worker);
        keeps_line(&run, "b", line, result);
    }
}

#[test]
fn a_stop_for_a_changed_paper_goes_to_the_person() {
    let top = folder();
    let dir = top.join(ID);
    let file = dir.join("papers/spec/more.md");
    let text = CHANGED.replace("FILE", &file.display().to_string());
    let worker = Sim::default();
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run) = start_in(dir, &with_line(&text), TASK, &worker);
    stays_stopped(&run, "b");
    let note = &run.state.note;
    assert!(note.contains("not as its writer left it"), "{note}");
    assert_eq!(worker.calls(), ["a", "inspect"]);
    assert_eq!(run.state.starts, 0);
    let line = &run.state.inspector;
    assert!(line.contains("put the paper back"), "{line}");
}

#[test]
fn a_stop_at_a_step_of_no_start_goes_to_the_person() {
    let line = LINE.replace("2}", "2, no_start: [locked]}");
    let worker = Sim::default();
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&(line + LOCKED), &worker);
    stays_stopped(&run, "locked");
    assert_eq!(worker.calls(), ["w", "inspect"]);
    assert_eq!(run.state.starts, 0);
    let said = &run.state.inspector;
    assert!(said.contains("the step locked"), "{said}");

    // With no `no_start` line, the same stop gets 3 starts.
    let worker = Sim::default();
    worker.set("inspect", &[says(AGAIN)]);
    let (_, run, _dir) = start(&with_line(LOCKED), &worker);
    stays_stopped(&run, "locked");
    assert_eq!(worker.count("w"), 1);
    assert_eq!(worker.count("inspect"), 4);
    assert_eq!(run.state.starts, 3);
}

// ---------------------------------------------------------------------
// When the inspector does not start
// ---------------------------------------------------------------------

#[test]
fn a_sheet_with_no_inspector_line_starts_no_inspector() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    let (_, run, _dir) = start(ONE, &worker);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(worker.calls(), ["w"]);
    assert!(run.state.inspector.is_empty(), "{}", run.state.inspector);
    assert!(!run.dir.join("inspector.jsonl").exists());
}

#[test]
fn a_question_a_no_and_the_end_start_no_inspector() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[says(AGAIN)]);
    let (graph, mut run, _dir) = start(&with_line(ASKED), &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.starts, 1);
    // A no keeps the count of starts.
    run.answer(false, "Change it.").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.starts, 1);
    // A yes sets the count to 0.
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(run.state.starts, 0);
    assert_eq!(worker.calls(), ["w", "inspect", "w", "again"]);
    assert_eq!(record(&run).len(), 1);
}

#[test]
fn a_notebook_with_no_inspector_fields_opens() {
    let (_, run, _dir) = start(ASK, &Sim::default());
    let path = run.dir.join("state.json");
    let found = fs::read_to_string(&path).unwrap();
    let mut state: Value = serde_json::from_str(&found).unwrap();
    let map = state.as_object_mut().unwrap();
    map.remove("starts");
    map.remove("inspector");
    fs::write(&path, state.to_string()).unwrap();
    let run = Run::open(run.dir).unwrap();
    assert_eq!(run.state.starts, 0);
    assert!(run.state.inspector.is_empty(), "{}", run.state.inspector);
}

// ---------------------------------------------------------------------
// The question note
// ---------------------------------------------------------------------

/// The question note of a run with this task.
fn note_of(task: &str) -> String {
    let top = folder();
    let dir = top.join(ID);
    let (_, run) = start_in(dir, ASK, task, &Sim::default());
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    run.state.note
}

#[test]
fn a_question_note_starts_with_the_task_and_the_run_id() {
    let note = note_of(TASK);
    let want = format!("Add a flag to the tool. ({ID}): Step ask is for you.");
    assert!(note.starts_with(&want), "{note}");
    assert!(note.contains("Result before: "), "{note}");
}

#[test]
fn the_question_note_cuts_a_long_first_line_at_80_characters() {
    for letter in ["x", "é"] {
        let task = format!("{}\nmore", letter.repeat(100));
        let want = format!("{} ({ID}): Step ask", letter.repeat(80));
        let note = note_of(&task);
        assert!(note.starts_with(&want), "{note}");
    }
    // A line of 80 characters stays whole.
    let task = "y".repeat(80);
    let want = format!("{task} ({ID}): Step ask");
    let note = note_of(&task);
    assert!(note.starts_with(&want), "{note}");
}

#[test]
fn the_question_note_uses_the_first_line_that_is_not_empty() {
    let note = note_of("\n   \n  Real line  \nmore");
    let want = format!("Real line ({ID}): Step ask");
    assert!(note.starts_with(&want), "{note}");
    // A task with no such line gives the run id first.
    let note = note_of("\n  \n");
    let want = format!("({ID}): Step ask");
    assert!(note.starts_with(&want), "{note}");
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

/// True if the reader or the check refuses the sheet text.
fn refused(text: &str) -> bool {
    match yaml_serde::from_str::<Graph>(text) {
        Err(_) => true,
        Ok(graph) => graph.check(&roles()).is_err(),
    }
}

#[test]
fn the_sheet_check_knows_the_inspector_line() {
    assert!(!refused(&with_line(ONE)));
    let full = LINE.replace("2}", "2, no_start: [w]}");
    assert!(!refused(&(full + ONE)));
    let bad_lines = [
        "role: inspector, provider: claude, model: m, effort: low, max_starts: 3",
        "role: inspector, provider: claude, model: m, effort: low, max_dollars: 2",
        "max_starts: 3, max_dollars: 2",
        "role: nobody, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2",
        "role: ../roles/inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2",
        "role: inspector, provider: claude, model: m, effort: low, max_starts: -1, max_dollars: 2",
        "role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: -1",
        "role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2, more: 1",
        "role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2, no_start: [x]",
    ];
    for inner in bad_lines {
        let text = format!("inspector: {{{inner}}}\n{ONE}");
        assert!(refused(&text), "not refused: {inner}");
    }
}

#[test]
fn the_default_sheet_has_the_inspector_line() {
    for rel in ["graph.example.yaml", SEED] {
        let graph = Graph::load(&root().join(rel), &roles()).unwrap();
        let line = graph.inspector.as_ref().expect("no inspector line");
        assert_eq!(line.role, "inspector", "{rel}");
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
                "required_checks"
            ],
            "{rel}"
        );
        assert!(graph.steps.contains_key("check_lessons"), "{rel}");
    }
}

#[test]
fn the_default_sheet_checks_the_lessons_after_a_stop() {
    let graph = default_sheet();
    let next = |name: &str| graph.step(name).unwrap().next.clone();
    let on_bad = |name: &str| graph.step(name).unwrap().on_bad.clone();
    let to = |name: &str| Some(name.to_owned());
    assert_eq!(next("learn"), to("look_for_stops"));
    assert_eq!(next("look_for_stops"), to("set_version"));
    assert_eq!(on_bad("look_for_stops"), to("check_lessons"));
    let look = graph.step("look_for_stops").unwrap();
    assert_eq!(look.kind, Kind::Command);
    assert!(look.max_tries.is_none(), "{:?}", look.max_tries);
    let check = graph.step("check_lessons").unwrap();
    assert_eq!(check.role.as_deref(), Some("inspector"));
    assert_eq!(check.reads, ["lessons"]);
    assert!(check.writes.is_empty(), "{:?}", check.writes);
    assert_eq!(check.max_tries, Some(3));
    assert_eq!(next("check_lessons"), to("set_version"));
    assert_eq!(on_bad("check_lessons"), to("correct_lessons"));
    let correct = graph.step("correct_lessons").unwrap();
    assert_eq!(correct.role.as_deref(), Some("learner"));
    assert_eq!(correct.writes, ["lessons"]);
    assert_eq!(correct.max_tries, Some(3));
    assert_eq!(next("correct_lessons"), to("check_lessons"));
    assert_eq!(on_bad("correct_lessons"), None);
    for name in ["look_at_tests", "approval"] {
        let resets = &graph.step(name).unwrap().reset_tries;
        for step in ["check_lessons", "correct_lessons"] {
            assert!(resets.contains(&step.to_owned()), "{name}: {step}");
        }
    }
}

/// Runs the commands of the step `look_for_stops` in the project `dir`.
/// `false` means a bad result.
fn look_for_stops(dir: &Path) -> bool {
    let graph = default_sheet();
    let step = graph.step("look_for_stops").unwrap();
    for words in &step.run {
        let fill = |w: &String| w.replace("{run}", ID);
        let words: Vec<String> = words.iter().map(fill).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        if !command.output().unwrap().status.success() {
            return false;
        }
    }
    true
}

#[test]
fn look_for_stops_is_bad_only_for_a_record_with_a_line() {
    let dir = folder();
    let run = dir.join(".codeumbrella/runs").join(ID);
    fs::create_dir_all(&run).unwrap();
    let file = run.join("inspector.jsonl");
    assert!(look_for_stops(&dir), "no record");
    fs::write(&file, "").unwrap();
    assert!(look_for_stops(&dir), "an empty record");
    fs::write(&file, "{}\n").unwrap();
    assert!(!look_for_stops(&dir), "a record with a line");
}

/// The default sheet with a command that does nothing in each command
/// step. The step `look_for_stops` gets the command `word`.
fn quiet_sheet(word: &str) -> Graph {
    let mut graph = default_sheet();
    let steps = graph.steps.iter_mut();
    for (name, step) in steps.filter(|(_, s)| !s.run.is_empty()) {
        let found = name == "look_for_stops";
        let word = if found { word } else { "true" };
        step.run = vec![vec![word.to_owned()]];
    }
    graph
}

/// Does a run of the default sheet with a yes at the tests question.
fn after_the_tests(word: &str, worker: &Sim) -> (Run, common::TempDir) {
    let graph = quiet_sheet(word);
    let top = folder();
    let mut run = Run::start(top.join(ID), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    (run, top)
}

#[test]
fn a_run_with_no_record_does_no_lesson_check() {
    let worker = Sim::default();
    let (run, _dir) = after_the_tests("true", &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    assert_eq!(worker.count("learn"), 1);
    assert_eq!(worker.count("check_lessons"), 0);
    assert_eq!(worker.count("correct_lessons"), 0);
}

#[test]
fn a_bad_lesson_check_goes_to_the_learner_and_then_checks_again() {
    let worker = Sim::default();
    worker.set("check_lessons", &[bad(), good()]);
    let (run, _dir) = after_the_tests("false", &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    let calls = worker.calls();
    let at = |step: &str| calls.iter().position(|c| c == step).expect(step);
    assert!(at("learn") < at("check_lessons"), "{calls:?}");
    assert!(at("check_lessons") < at("correct_lessons"), "{calls:?}");
    assert!(at("correct_lessons") < at("write_pr"), "{calls:?}");
    assert_eq!(worker.count("check_lessons"), 2);
    assert_eq!(worker.count("correct_lessons"), 1);
}

#[test]
fn a_lesson_check_that_stays_bad_stops_the_run_after_3_tries() {
    let worker = Sim::default();
    worker.set("check_lessons", &[bad()]);
    let (run, _dir) = after_the_tests("false", &worker);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("check_lessons"));
    assert_eq!(worker.count("check_lessons"), 3);
    assert_eq!(worker.count("correct_lessons"), 3);
}

// ---------------------------------------------------------------------
// The settings files
// ---------------------------------------------------------------------

/// The folders and files that hold keys of the person.
const KEYS: [&str; 5] = [
    "~/.ssh",
    "~/.config/gh",
    "~/.netrc",
    "~/.git-credentials",
    "~/Library/Keychains",
];

#[test]
fn the_claude_inspector_reads_only() {
    let file = json("roles/inspector.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    assert_eq!(allow, ["Read(/{project}/**)"]);
    let deny = list(&file["permissions"]["deny"]);
    for rule in ["Bash", "Edit", "Write", "WebFetch", "WebSearch"] {
        assert!(deny.contains(&rule), "{rule}: {deny:?}");
    }
    for key in KEYS {
        let folder = deny.contains(&format!("Read({key}/**)").as_str());
        let file = deny.contains(&format!("Read({key})").as_str());
        assert!(folder || file, "{key}: {deny:?}");
    }
    assert_eq!(file["disableAllHooks"], true);
    // No entry for a paper: the inspector writes nothing.
    assert!(!text("roles/inspector.claude.json").contains("papers"));
}

#[test]
fn the_codex_inspector_has_the_file_of_the_safety_checker() {
    let inspector = text("roles/inspector.codex.txt");
    assert_eq!(inspector, text("roles/safety.codex.txt"));
    assert!(inspector.starts_with("{extends=\":read-only\""));
    assert!(!inspector.contains("\"write\""), "{inspector}");
}
