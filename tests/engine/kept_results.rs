//! Tests of a fan with a part that gives no result. The other parts keep
//! their results, and only that part starts again. A simulated worker or a
//! simulated `claude` does the steps. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::{env, fs};

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// A task with a line `Test command:`.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// The first part of the fan. It has the check of the exit codes.
const TESTS: &str = "check_tests";

/// The middle part of the fan. It has no check of the exit codes.
const SAFETY: &str = "check_safety";

/// The last part of the fan. It has the check of the exit codes.
const REVIEW: &str = "check_review";

/// The parts of the fan, in the sequence of the sheet.
const PARTS: [&str; 3] = [TESTS, SAFETY, REVIEW];

/// The summary of a good worker.
const GOOD: &str = "All is good.";

/// The summary of a worker that says bad.
const REPORT: &str = "The test a_is_b is bad.";

/// The answer of an inspector that starts the step again.
const AGAIN: &str = "Start again: try it.\nCause: no answer\nProof: the log";

/// The copy of the notebook from the moment of a kill.
const KILLED: &str = "killed.json";

/// The status text shows this many characters of a note.
const SHOWN: usize = 300;

/// The fields of a notebook from before the kept results of a first try.
const FIELDS: [&str; 16] = [
    "task",
    "tool",
    "status",
    "at",
    "note",
    "answer",
    "tries",
    "results",
    "prints",
    "seen",
    "kept",
    "last",
    "since",
    "total",
    "starts",
    "inspector",
];

/// A fan with three checkers, a repair step and a last step.
const SHEET: &str = r"start: check
steps:
  check:
    type: fan
    fan: [check_tests, check_safety, check_review]
    on_bad: repair
    next: done
  check_tests: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
  check_safety: {role: safety, provider: claude, model: m, effort: low}
  check_review: {role: reviewer, provider: claude, model: m, effort: low, exit_codes: true}
  repair: {role: builder, provider: claude, model: m, effort: low, max_tries: 3, next: check}
  done: {role: writer, provider: claude, model: m, effort: low}
";

/// The line that gives a sheet an inspector.
const INSPECTOR: &str = "inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 200}";

/// A fan with five checkers and a last step.
const FIVE: &str = r"start: check
steps:
  check:
    type: fan
    fan: [a, b, c, d, e]
    next: done
  a: {role: checker, provider: claude, model: m, effort: low}
  b: {role: safety, provider: claude, model: m, effort: low}
  c: {role: reviewer, provider: claude, model: m, effort: low}
  d: {role: security, provider: claude, model: m, effort: low}
  e: {role: user, provider: claude, model: m, effort: low}
  done: {role: writer, provider: claude, model: m, effort: low}
";

/// What a simulated worker does in one try.
#[derive(Clone, Copy, Debug)]
enum Try {
    /// A good result, and each marked command has the exit code 0.
    Good,
    /// A good result, but a marked command has this exit code.
    Code(i64),
    /// A bad result of the worker itself.
    Bad,
    /// The worker gives no result.
    Breaks,
    /// The inspector starts the step again.
    Again,
}

/// One start of the simulated worker.
struct Call {
    step: String,
    before: Option<Outcome>,
}

/// A simulated worker. Each step has a list of tries. A step with no try
/// in its list gives `Try::Good`.
#[derive(Default)]
struct Sim {
    lists: Mutex<BTreeMap<String, Vec<Try>>>,
    calls: Mutex<Vec<Call>>,
    /// At this start of this step, the worker copies the notebook.
    snap: Option<(&'static str, usize)>,
}

impl Sim {
    /// Sets the tries of one step.
    fn with(mut self, step: &str, tries: &[Try]) -> Self {
        let lists = self.lists.get_mut().unwrap();
        lists.insert(step.to_owned(), tries.to_vec());
        self
    }

    /// Copies the notebook at the start `count` of the step `step`.
    fn snap_at(mut self, step: &'static str, count: usize) -> Self {
        self.snap = Some((step, count));
        self
    }

    /// The names of the started steps, in their sequence.
    fn steps(&self) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|c| c.step.clone()).collect()
    }

    /// How many times the step `step` started.
    fn count(&self, step: &str) -> usize {
        self.steps().iter().filter(|s| *s == step).count()
    }

    /// The summary of the result before that the first start of `step` got.
    fn before(&self, step: &str) -> String {
        let calls = self.calls.lock().unwrap();
        let call = calls.iter().find(|c| c.step == step);
        let call = call.unwrap_or_else(|| panic!("no start of {step}"));
        let before = call.before.clone();
        before.map_or_else(String::new, |o| o.summary)
    }

    /// Records one start, and gives the next try of its step.
    fn next(&self, job: &Job) -> Try {
        let step = job.step.to_owned();
        let before = job.before.cloned();
        self.calls.lock().unwrap().push(Call { step, before });
        if self.snap == Some((job.step, self.count(job.step))) {
            let from = job.dir.join("state.json");
            fs::copy(from, job.dir.join(KILLED)).unwrap();
        }
        let mut lists = self.lists.lock().unwrap();
        let list = lists.entry(job.step.to_owned()).or_default();
        if list.is_empty() {
            Try::Good
        } else {
            list.remove(0)
        }
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let mut shells = vec![marked("cargo test --lib", 0)];
        let (mut ok, mut said) = (true, GOOD);
        let mut broke = false;
        match self.next(job) {
            Try::Good => {}
            Try::Code(code) => shells.push(marked("cargo test --doc", code)),
            Try::Bad => (ok, said) = (false, REPORT),
            Try::Breaks => broke = true,
            Try::Again => said = AGAIN,
        }
        let numbers = Numbers {
            seconds: Some(10.0),
            dollars: Some(0.5),
            shells: Some(shells),
            ..Numbers::default()
        };
        if broke {
            return (Err(anyhow!(no_answer(job.step))), numbers);
        }
        let summary = said.to_owned();
        (Ok(Outcome { ok, summary }), numbers)
    }
}

/// The long error of a worker that gives no result.
fn no_answer(step: &str) -> String {
    format!("{step} got no answer. {}", "x".repeat(400))
}

/// A shell command with the mark of the checker first.
fn marked(text: &str, code: i64) -> Shell {
    Shell {
        command: format!(": test_command; {text}"),
        exit: Some(code),
        hidden: None,
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

fn graph(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    graph
}

/// Runs the sheet `text` with the worker `sim`, from its first step.
fn go_with(text: &str, sim: &Sim) -> (Run, common::TempDir) {
    let dir = common::temp_folder("kept-results");
    let graph = graph(text);
    let mut run = Run::start(dir.join(ID), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (run, dir)
}

/// Runs the sheet `SHEET` with the worker `sim`, from its first step.
fn go(sim: &Sim) -> (Run, common::TempDir) {
    go_with(SHEET, sim)
}

/// Opens the notebook of the run from its file and does more steps of the
/// sheet `text`.
fn again_with(text: &str, run: &Run, sim: &Sim) -> Run {
    let mut run = Run::open(run.dir.clone()).unwrap();
    run.go(&graph(text), &roles(), sim).unwrap();
    run
}

/// Does more steps of a run of the sheet `SHEET`.
fn again(run: &Run, sim: &Sim) -> Run {
    again_with(SHEET, run, sim)
}

/// Writes the step `step` as `at` into the notebook, as the person does.
fn start_at(run: &Run, step: &str) {
    let mut state = json(run, "state.json");
    state["at"] = Value::from(step);
    fs::write(run.dir.join("state.json"), state.to_string()).unwrap();
}

/// Puts the copy of the notebook from the moment of a kill back.
fn kill(run: &Run) {
    let from = run.dir.join(KILLED);
    let to = run.dir.join("state.json");
    fs::copy(from, to).expect("no copy of the notebook");
}

/// The JSON of the file `name` in the run folder.
fn json(run: &Run, name: &str) -> Value {
    let text = fs::read_to_string(run.dir.join(name)).expect(name);
    serde_json::from_str(&text).expect(name)
}

/// The names of the kept parts in the notebook `name`, sorted.
fn kept(run: &Run, name: &str) -> Vec<String> {
    let state = json(run, name);
    let Some(map) = state["kept"].as_object() else {
        return Vec::new();
    };
    let mut names: Vec<String> = map.keys().cloned().collect();
    names.sort();
    names
}

/// The new fields of the notebook that have no contents.
fn empty_fields(run: &Run) -> Vec<String> {
    let state = json(run, "state.json");
    let mut names = Vec::new();
    for (name, value) in state.as_object().expect("a notebook") {
        let text = value.to_string();
        let empty = ["[]", "{}", "null"].contains(&text.as_str());
        if empty && !FIELDS.contains(&name.as_str()) {
            names.push(name.clone());
        }
    }
    names
}

/// The lines of the log of the run.
fn log(run: &Run) -> Vec<Value> {
    let text = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    text.lines().map(parse).collect()
}

/// The steps of the log, each with `good` or `bad`.
fn path(run: &Run) -> Vec<String> {
    let mut found = Vec::new();
    for line in log(run) {
        let word = if line["ok"] == true { "good" } else { "bad" };
        let step = line["step"].as_str().unwrap_or_default();
        found.push(format!("{step} {word}"));
    }
    found
}

/// The summary of the last log line of the step `step`.
fn last(run: &Run, step: &str) -> String {
    let lines = log(run);
    let line = lines.iter().rfind(|l| l["step"] == step);
    let line = line.unwrap_or_else(|| panic!("no line of {step}"));
    line["summary"].as_str().unwrap_or_default().to_owned()
}

/// Checks that the run stopped at the fan.
fn stopped(run: &Run) {
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("check"), "{note}");
}

/// Checks that the run ended with all steps complete.
fn done(run: &Run) {
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

/// The note of a stop for one part with no result.
fn one_note(part: &str) -> String {
    format!("Step check: the fan part {part}: {}", no_answer(part))
}

/// Checks the note of a stop for two or more parts with no result.
fn names_each(run: &Run, parts: &[&str]) {
    let note = &run.state.note;
    let names = parts.join(", ");
    let head = format!("Step check: the fan parts {names} gave no result.");
    assert!(note.starts_with(&head), "{note}");
    let shown: String = note.chars().take(SHOWN).collect();
    for part in parts {
        assert!(shown.contains(part), "{part}: {shown}");
        assert!(note.contains(&no_answer(part)), "{part}: {note}");
    }
}

// ---------------------------------------------------------------------
// A part with no result
// ---------------------------------------------------------------------

#[test]
fn one_part_with_no_result_keeps_each_other_result() {
    for broken in PARTS {
        let sim = Sim::default().with(broken, &[Try::Breaks]);
        let (run, _dir) = go(&sim);
        stopped(&run);
        assert_eq!(run.state.note, one_note(broken));
        let mut others = PARTS.to_vec();
        others.retain(|p| *p != broken);
        let mut want = Vec::new();
        for part in &others {
            want.push(format!("{part} good"));
        }
        want.push("check bad".to_owned());
        assert_eq!(path(&run), want, "{broken}");
        others.sort_unstable();
        assert_eq!(kept(&run, "state.json"), others, "{broken}");
        let state = json(&run, "state.json");
        for part in others {
            let one = &state["kept"][part];
            assert_eq!(one["ok"], true, "{part}: {state}");
            assert_eq!(one["summary"], GOOD, "{part}: {state}");
        }
    }
}

#[test]
fn a_new_start_starts_only_the_part_with_no_result() {
    for broken in PARTS {
        let sim = Sim::default().with(broken, &[Try::Breaks]);
        let (run, _dir) = go(&sim);
        let sim = Sim::default();
        let run = again(&run, &sim);
        done(&run);
        assert_eq!(sim.steps(), [broken, "done"]);
        // The report has the result of each part, in the sequence of the sheet.
        let report = last(&run, "check");
        let lines: Vec<&str> = report.lines().collect();
        let want = PARTS.map(|p| format!("{p} (good): {GOOD}"));
        assert_eq!(lines, want, "{broken}");
    }
}

#[test]
fn two_parts_with_no_result_start_again_until_each_has_one() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Breaks])
        .with(REVIEW, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    stopped(&run);
    names_each(&run, &[TESTS, REVIEW]);
    assert_eq!(path(&run), ["check_safety good", "check bad"]);
    assert_eq!(kept(&run, "state.json"), [SAFETY]);
    // One of the two gives no result a second time.
    let sim = Sim::default().with(REVIEW, &[Try::Breaks]);
    let run = again(&run, &sim);
    stopped(&run);
    let mut steps = sim.steps();
    steps.sort();
    assert_eq!(steps, [REVIEW, TESTS]);
    assert_eq!(run.state.note, one_note(REVIEW));
    assert_eq!(kept(&run, "state.json"), [SAFETY, TESTS]);
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [REVIEW, "done"]);
}

#[test]
fn a_fan_with_no_result_starts_each_part_again() {
    let mut sim = Sim::default();
    for part in PARTS {
        sim = sim.with(part, &[Try::Breaks]);
    }
    let (run, _dir) = go(&sim);
    stopped(&run);
    names_each(&run, &PARTS);
    assert_eq!(kept(&run, "state.json"), Vec::<String>::new());
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    for part in PARTS {
        assert_eq!(sim.count(part), 1, "{part}");
    }
}

#[test]
fn each_worker_counts_one_time_in_the_total() {
    let sim = Sim::default().with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    assert_eq!(run.state.total.workers, 3);
    let run = again(&run, &Sim::default());
    done(&run);
    // Three starts, one more start of a part, and the last step.
    let total = &run.state.total;
    assert_eq!(total.workers, 5, "{total:?}");
    assert!((total.seconds - 50.0).abs() < 1e-6, "{total:?}");
    assert!((total.dollars - 2.5).abs() < 1e-6, "{total:?}");
    for part in PARTS {
        let lines = log(&run);
        let count = lines.iter().filter(|l| l["step"] == part).count();
        assert_eq!(count, 1, "{part}");
    }
}

// ---------------------------------------------------------------------
// The inspector and a kill
// ---------------------------------------------------------------------

#[test]
fn a_start_of_the_inspector_starts_only_the_part_with_no_result() {
    let text = format!("{INSPECTOR}\n{SHEET}");
    let sim = Sim::default()
        .with(TESTS, &[Try::Breaks])
        .with("inspect", &[Try::Again])
        .snap_at("inspect", 1);
    let (run, _dir) = go_with(&text, &sim);
    done(&run);
    assert_eq!(sim.count(TESTS), 2);
    assert_eq!(sim.count(SAFETY), 1);
    assert_eq!(sim.count(REVIEW), 1);
    // The notebook had the results before the inspector started.
    assert_eq!(kept(&run, KILLED), [REVIEW, SAFETY]);
}

#[test]
fn a_kill_in_the_new_start_keeps_the_results() {
    let sim = Sim::default().with(TESTS, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    let sim = Sim::default().snap_at(TESTS, 1);
    let run = again(&run, &sim);
    kill(&run);
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [TESTS, "done"]);
}

// ---------------------------------------------------------------------
// A bad part and a part with no result
// ---------------------------------------------------------------------

#[test]
fn a_part_that_said_bad_does_not_work_again() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Breaks])
        .with(SAFETY, &[Try::Bad]);
    let (run, _dir) = go(&sim);
    stopped(&run);
    let want = ["check_safety bad", "check_review good", "check bad"];
    assert_eq!(path(&run), want);
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    let steps = sim.steps();
    assert_eq!(steps[..2], [TESTS, "repair"], "{steps:?}");
    let report = sim.before("repair");
    let line = format!("check_safety (bad): {REPORT}");
    assert!(report.contains(&line), "{report}");
    assert!(report.contains("check_tests (good): "), "{report}");
    // The check after the repair starts each part.
    assert_eq!(sim.count(SAFETY), 1);
}

#[test]
fn a_bad_exit_code_gets_its_second_check_after_the_new_start() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Code(101)])
        .with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    stopped(&run);
    assert_eq!(sim.count(TESTS), 1, "no second check before the stop");
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [SAFETY, TESTS, "done"]);
    let before = sim.before(TESTS);
    assert!(before.starts_with("Exit code 101: "), "{before}");
}

#[test]
fn a_bad_second_check_after_the_new_start_gets_no_third() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Code(101)])
        .with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    let sim = Sim::default().with(TESTS, &[Try::Code(102)]);
    let run = again(&run, &sim);
    done(&run);
    let steps = sim.steps();
    assert_eq!(steps[..3], [SAFETY, TESTS, "repair"], "{steps:?}");
    let report = sim.before("repair");
    let line = "check_tests (bad): Exit code 102: ";
    assert!(report.contains(line), "{report}");
}

#[test]
fn a_kill_in_the_second_check_after_a_new_start_starts_only_that_check() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Code(101)])
        .with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    let sim = Sim::default().snap_at(TESTS, 1);
    let run = again(&run, &sim);
    kill(&run);
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [TESTS, "done"]);
}

/// The two parts can give their bad results in two different starts.
#[test]
fn a_part_that_said_bad_stops_the_second_check_of_the_others() {
    let code = Try::Code(101);
    let sim = Sim::default()
        .with(TESTS, &[code])
        .with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    let sim = Sim::default().with(SAFETY, &[Try::Bad]);
    again(&run, &sim);
    let steps = sim.steps();
    assert_eq!(steps[..2], [SAFETY, "repair"], "{steps:?}");

    let sim = Sim::default()
        .with(TESTS, &[Try::Breaks])
        .with(SAFETY, &[Try::Bad]);
    let (run, _dir) = go(&sim);
    let sim = Sim::default().with(TESTS, &[code]);
    again(&run, &sim);
    let steps = sim.steps();
    assert_eq!(steps[..2], [TESTS, "repair"], "{steps:?}");
}

// ---------------------------------------------------------------------
// A second check with no result
// ---------------------------------------------------------------------

/// Two parts get a second check. The second check of `REVIEW` gives no
/// result, and the one of `TESTS` ends with `second`.
fn half_second_check(second: Try) -> (Run, common::TempDir) {
    let code = Try::Code(101);
    let sim = Sim::default()
        .with(TESTS, &[code, second])
        .with(REVIEW, &[code, Try::Breaks]);
    let (run, dir) = go(&sim);
    stopped(&run);
    let want = [
        "check_tests bad",
        "check_safety good",
        "check_review bad",
        if matches!(second, Try::Good) {
            "check_tests good"
        } else {
            "check_tests bad"
        },
        "check bad",
    ];
    assert_eq!(path(&run), want, "{second:?}");
    (run, dir)
}

#[test]
fn a_good_second_check_does_not_work_again() {
    let (run, _dir) = half_second_check(Try::Good);
    let sim = Sim::default();
    let run = again(&run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [REVIEW, "done"]);
    let before = sim.before(REVIEW);
    assert!(before.starts_with("Exit code 101: "), "{before}");
}

#[test]
fn a_bad_second_check_does_not_work_again() {
    let all = [
        (Try::Code(102), "check_tests (bad): Exit code 102: "),
        (Try::Bad, "check_tests (bad): The test a_is_b is bad."),
    ];
    for (second, line) in all {
        let (run, _dir) = half_second_check(second);
        let sim = Sim::default();
        let run = again(&run, &sim);
        done(&run);
        let steps = sim.steps();
        assert_eq!(steps[..2], [REVIEW, "repair"], "{steps:?}");
        let report = sim.before("repair");
        assert!(report.contains(line), "{report}");
        assert!(report.contains("check_review (good): "), "{report}");
    }
}

// ---------------------------------------------------------------------
// A change of the code, and a notebook from before
// ---------------------------------------------------------------------

/// The supervisor does not see a change by hand. A start at a step before
/// the fan removes the kept results, so each part works again.
#[test]
fn after_a_change_by_hand_a_step_before_the_fan_starts_each_part() {
    let sim = Sim::default().with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    fs::write(run.dir.join("work/file"), "changed").unwrap();
    let copy = run.dir.join(KILLED);
    fs::copy(run.dir.join("state.json"), copy).unwrap();
    let sim = Sim::default();
    done(&again(&run, &sim));
    assert_eq!(sim.steps(), [SAFETY, "done"]);

    kill(&run);
    start_at(&run, "repair");
    let sim = Sim::default();
    done(&again(&run, &sim));
    for part in PARTS {
        assert_eq!(sim.count(part), 1, "{part}");
    }
}

// ---------------------------------------------------------------------
// The list of the bad parts that get no second check
// ---------------------------------------------------------------------

/// Checks that `check_tests` got its second check, and no other part did.
fn one_second_check(sim: &Sim) {
    let steps = sim.steps();
    assert_eq!(sim.count(TESTS), 2, "{steps:?}");
    assert_eq!(sim.count(SAFETY), 1, "{steps:?}");
    assert_eq!(sim.count(REVIEW), 1, "{steps:?}");
}

/// A step before the fan removes the list too. If the list stays, the bad
/// exit code of `check_tests` gets no second check.
#[test]
fn a_different_step_also_removes_the_list_of_the_bad_parts() {
    let sim = Sim::default()
        .with(TESTS, &[Try::Bad])
        .with(SAFETY, &[Try::Breaks]);
    let (run, _dir) = go(&sim);
    stopped(&run);
    assert_eq!(kept(&run, "state.json"), [REVIEW, TESTS]);
    start_at(&run, "repair");
    let sim = Sim::default().with(TESTS, &[Try::Code(101)]);
    let run = again(&run, &sim);
    done(&run);
    one_second_check(&sim);
    assert_eq!(sim.count("repair"), 1, "{:?}", sim.steps());
}

/// With no `on_bad`, the run stops at the fan, and no different step comes
/// before the next start. This test is good before the code.
#[test]
fn a_bad_fan_with_no_on_bad_removes_the_list_of_the_bad_parts() {
    let text = SHEET.replace("    on_bad: repair\n", "");
    let all: [&[Try]; 2] = [&[Try::Bad], &[Try::Code(101), Try::Code(102)]];
    for first in all {
        let sim = Sim::default().with(TESTS, first);
        let (run, _dir) = go_with(&text, &sim);
        stopped(&run);
        assert_eq!(kept(&run, "state.json"), Vec::<String>::new());
        let sim = Sim::default().with(TESTS, &[Try::Code(101)]);
        let run = again_with(&text, &run, &sim);
        done(&run);
        one_second_check(&sim);
    }
}

/// A part that waits for its second check is not in the list.
#[test]
fn an_empty_list_is_not_in_the_notebook() {
    for first in [Try::Good, Try::Code(101)] {
        let sim = Sim::default()
            .with(TESTS, &[first])
            .with(SAFETY, &[Try::Breaks]);
        let (run, _dir) = go(&sim);
        stopped(&run);
        assert_eq!(kept(&run, "state.json"), [REVIEW, TESTS], "{first:?}");
        assert_eq!(empty_fields(&run), Vec::<String>::new(), "{first:?}");
        let run = again(&run, &Sim::default());
        done(&run);
        assert_eq!(empty_fields(&run), Vec::<String>::new(), "{first:?}");
    }
}

/// This test is good before the code.
#[test]
fn a_notebook_from_before_gets_only_its_second_check() {
    let sim = Sim::default().with(TESTS, &[Try::Code(101)]);
    let (run, _dir) = go(&sim.snap_at(TESTS, 2));
    kill(&run);
    let mut state = json(&run, "state.json");
    let map = state.as_object_mut().unwrap();
    map.retain(|key, _| FIELDS.contains(&key.as_str()));
    let parts = map["kept"].as_object_mut().unwrap();
    assert_eq!(parts.len(), 3, "{parts:?}");
    for one in parts.values_mut() {
        let one = one.as_object_mut().unwrap();
        one.retain(|key, _| key == "ok" || key == "summary");
    }
    fs::write(run.dir.join("state.json"), state.to_string()).unwrap();
    let sim = Sim::default().with(TESTS, &[Try::Code(102)]);
    let run = again(&run, &sim);
    done(&run);
    let steps = sim.steps();
    assert_eq!(steps[..2], [TESTS, "repair"], "{steps:?}");
}

/// This test is good before the code.
#[test]
fn a_usual_fan_with_five_good_parts_acts_as_before() {
    let sim = Sim::default();
    let (run, _dir) = go_with(FIVE, &sim);
    done(&run);
    let want = [
        "a good",
        "b good",
        "c good",
        "d good",
        "e good",
        "check good",
        "done good",
    ];
    assert_eq!(path(&run), want);
    for part in ["a", "b", "c", "d", "e"] {
        assert_eq!(sim.count(part), 1, "{part}");
    }
    assert_eq!(kept(&run, "state.json"), Vec::<String>::new());
}

// ---------------------------------------------------------------------
// The built command
// ---------------------------------------------------------------------

/// A sheet with a copy and a fan of two parts.
const TWO: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: check
  check:
    type: fan
    fan: [a, b]
  a: {role: checker, provider: claude, model: m, effort: low}
  b: {role: safety, provider: claude, model: m, effort: low}
"#;

/// A simulated `claude`. It writes one line for each start of a step. The
/// step `b` gives no result while the file `broken` is there.
const CLAUDE: &str = r#"#!/bin/sh
step=$(sed -n 's/^You do the step "\([a-z]*\)".*/\1/p')
echo start >> "$TOP/starts.$step"
if [ "$step" = b ] && [ -e "$TOP/broken" ]; then exit 1; fi
echo '{"type":"result","is_error":false,"structured_output":{"ok":true,"summary":"ok"}}'
"#;

/// Starts the built command in the project `p` of `top`. The simulated
/// tools are first on the `PATH`. `HOME` and the config are in `top`.
fn cu(top: &Path, args: &[&str]) -> Output {
    let tools = top.join("p/bin");
    common::simulated_muninn(&tools);
    let path = format!("{}:{}", tools.display(), env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(top.join("p"))
        .env("PATH", path)
        .env("TOP", top)
        .env("HOME", top.join("home"))
        .env("XDG_CONFIG_HOME", top.join("config"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("start codeumbrella")
}

/// Runs git with `args` in the folder `dir`, with no config of the person.
fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}: {status}");
}

/// A temp folder with the project `p`, the sheet `TWO` and the simulated
/// `claude`.
fn project() -> common::TempDir {
    let top = common::temp_folder("kept-results-run");
    let dir = top.join("p");
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::create_dir_all(top.join("home")).unwrap();
    let init = cu(&top, &["init"]);
    assert!(init.status.success(), "{init:?}");
    let tool = dir.join("bin/claude");
    fs::write(&tool, CLAUDE).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&tool, mode).unwrap();
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), TWO).unwrap();
    top
}

/// How many times the simulated `claude` started for the step `step`.
fn starts(top: &Path, step: &str) -> usize {
    let file = top.join(format!("starts.{step}"));
    let text = fs::read_to_string(file).expect(step);
    text.lines().count()
}

#[test]
fn a_resume_of_the_person_or_the_chat_starts_only_the_missing_part() {
    for by in ["person", "chat"] {
        let top = project();
        fs::write(top.join("broken"), "").unwrap();
        let first = cu(&top, &["--min-free-gb", "0", "run", "a task"]);
        let runs = top.join("p/.codeumbrella/runs");
        let mut found = fs::read_dir(&runs).expect("a folder of runs");
        let entry = found.next().expect("one run").expect("a run folder");
        let id = entry.file_name().to_string_lossy().into_owned();
        let run = Run::open(entry.path()).expect("a notebook");
        stopped(&run);
        let note = &run.state.note;
        let head = "Step check: the fan part b: ";
        assert!(note.starts_with(head), "{note}: {first:?}");
        fs::remove_file(top.join("broken")).unwrap();
        let second = cu(&top, &["resume", &id, "--by", by]);
        let run = Run::open(entry.path()).expect("a notebook");
        assert_eq!(run.state.status, Status::Done, "{by}: {second:?}");
        assert_eq!(starts(&top, "a"), 1, "{by}");
        assert_eq!(starts(&top, "b"), 2, "{by}");
        assert_eq!(run.state.total.workers, 3, "{by}");
    }
}
