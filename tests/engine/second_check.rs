//! Tests of the second check of a fan part. The worker says good, but the
//! exit code of its marked command is bad. Then only that part runs again,
//! one time. A simulated worker does the steps. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Hidden, Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// A task with a line `Test command:`.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// The part of the fan that has the check of the exit codes.
const TESTS: &str = "check_tests";

/// A part of the fan with no check of the exit codes.
const SAFETY: &str = "check_safety";

/// A second part of the fan with no check of the exit codes.
const REVIEW: &str = "check_review";

/// A command with the name of a folder that is no test target.
const NO_TARGET: &str = "cargo test --test common";

/// The report of a checker that found a bad test.
const REPORT: &str = "The test a_is_b is bad.";

/// The copy of the notebook from the moment of a kill.
const KILLED: &str = "killed.json";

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
  check_review: {role: reviewer, provider: claude, model: m, effort: low}
  repair: {role: builder, provider: claude, model: m, effort: low, max_tries: 3, next: check}
  done: {role: writer, provider: claude, model: m, effort: low}
";

/// What a simulated worker does in one try.
#[derive(Clone, Copy, Debug)]
enum Try {
    /// A good result, and each marked command has the exit code 0.
    Good,
    /// A good result, but a marked command has this exit code.
    Code(i64),
    /// A good result, but a marked command has a pipe.
    Pipe,
    /// A good result, but the tool found bad tests behind a pipe.
    Tests,
    /// A good result with no marked command.
    NoMark,
    /// A bad result of the worker itself, with a bad exit code.
    Bad,
    /// A bad result of the worker itself, with this summary.
    Says(&'static str),
    /// The worker gives no result.
    Breaks,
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
    /// At this try of `check_tests`, the worker copies the notebook.
    snap: Option<usize>,
}

impl Sim {
    /// Sets the tries of one step.
    fn with(mut self, step: &str, tries: &[Try]) -> Self {
        let lists = self.lists.get_mut().unwrap();
        lists.insert(step.to_owned(), tries.to_vec());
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

    /// The result before that the try `index` of the step `step` got. The
    /// first try has the index 0.
    fn before(&self, step: &str, index: usize) -> Outcome {
        let calls = self.calls.lock().unwrap();
        let mut found = calls.iter().filter(|c| c.step == step);
        let call = found.nth(index);
        let call = call.unwrap_or_else(|| panic!("no try {index} of {step}"));
        let before = call.before.clone();
        before.unwrap_or_else(|| panic!("no result before {step} {index}"))
    }

    /// Records one start, and gives the next try of its step.
    fn next(&self, job: &Job) -> Try {
        let step = job.step.to_owned();
        let before = job.before.cloned();
        self.calls.lock().unwrap().push(Call { step, before });
        if job.step == TESTS && self.snap == Some(self.count(TESTS)) {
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
        let (mut ok, mut said) = (true, "All is good.");
        let mut broke = false;
        match self.next(job) {
            Try::Good => {}
            Try::Code(code) => shells.push(marked(NO_TARGET, code)),
            Try::Pipe => shells.push(marked("cargo test | tail", 0)),
            Try::Tests => {
                let mut shell = marked("cargo test --doc", 0);
                shell.hidden = Some(Hidden::Tests);
                shells.push(shell);
            }
            Try::NoMark => shells.clear(),
            Try::Bad => {
                (ok, said) = (false, REPORT);
                shells.push(marked("cargo test --bins", 101));
            }
            Try::Says(text) => (ok, said) = (false, text),
            Try::Breaks => broke = true,
        }
        let numbers = Numbers {
            seconds: Some(10.0),
            dollars: Some(0.5),
            shells: Some(shells),
            ..Numbers::default()
        };
        if broke {
            return (Err(anyhow!("the worker broke")), numbers);
        }
        let summary = said.to_owned();
        (Ok(Outcome { ok, summary }), numbers)
    }
}

/// A shell command with the mark of the checker first.
fn marked(text: &str, code: i64) -> Shell {
    Shell {
        command: format!(": test_command; {text}"),
        exit: Some(code),
        hidden: None,
    }
}

/// A worker with these tries of `check_tests`.
fn tests(tries: &[Try]) -> Sim {
    Sim::default().with(TESTS, tries)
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
    let dir = common::temp_folder("second-check");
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

/// Does more steps of a run of the sheet `SHEET`.
fn go_on(run: &mut Run, sim: &Sim) {
    run.go(&graph(SHEET), &roles(), sim).unwrap();
}

/// A run as a kill in the second check of `check_tests` left it. The step
/// has new tries, as `codeumbrella resume` gives them.
fn killed() -> (Run, common::TempDir) {
    let mut sim = tests(&[Try::Code(101)]);
    sim.snap = Some(2);
    let (run, dir) = go(&sim);
    let from = run.dir.join(KILLED);
    let to = run.dir.join("state.json");
    fs::copy(from, to).expect("no second check of check_tests");
    let mut run = Run::open(run.dir.clone()).unwrap();
    // Only the three first tries ended before the kill, and the notebook
    // has their numbers. A repair before the kill gives a larger count.
    let total = &run.state.total;
    assert_eq!(total.workers, 3, "{total:?}");
    run.state.tries.remove("check");
    (run, dir)
}

/// All lines of the log of the run.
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

/// The summaries of the log lines of the step `step`.
fn summaries(run: &Run, step: &str) -> Vec<String> {
    let lines = log(run).into_iter().filter(|l| l["step"] == step);
    let text = |l: Value| l["summary"].as_str().unwrap().to_owned();
    lines.map(text).collect()
}

/// Checks that the run ended with all steps complete.
fn done(run: &Run) {
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

// ---------------------------------------------------------------------
// The second check
// ---------------------------------------------------------------------

#[test]
fn an_incorrect_command_gets_a_second_check_and_no_repair() {
    let sim = tests(&[Try::Code(101), Try::Good]);
    let (run, _dir) = go(&sim);
    done(&run);
    let want = [
        "check_tests bad",
        "check_safety good",
        "check_review good",
        "check_tests good",
        "check good",
        "done good",
    ];
    assert_eq!(path(&run), want);
    assert_eq!(sim.count("repair"), 0);
    let tries = &run.state.tries;
    assert_eq!(tries.get("repair").copied().unwrap_or(0), 0, "{tries:?}");
}

#[test]
fn the_report_of_the_fan_has_the_second_result() {
    let sim = tests(&[Try::Code(101), Try::Good]);
    let (run, _dir) = go(&sim);
    let reports = summaries(&run, "check");
    assert_eq!(reports.len(), 1, "{reports:?}");
    let report = &reports[0];
    assert_eq!(report.lines().count(), 3, "{report}");
    for part in [TESTS, SAFETY, REVIEW] {
        assert!(report.contains(&format!("{part} (good): ")), "{report}");
    }
}

#[test]
fn the_second_check_gets_the_line_of_the_first() {
    let sim = tests(&[Try::Code(101), Try::Good]);
    let (run, _dir) = go(&sim);
    let before = sim.before(TESTS, 1);
    let text = &before.summary;
    assert!(!before.ok, "{text}");
    assert!(text.starts_with("Exit code 101: "), "{text}");
    assert!(text.contains(&format!("`{NO_TARGET}`")), "{text}");
    assert_eq!(*text, summaries(&run, TESTS)[0]);
}

#[test]
fn a_bad_second_check_goes_to_repair_with_the_report() {
    let sim = tests(&[Try::Code(101), Try::Code(102)]);
    let (run, _dir) = go(&sim);
    done(&run);
    let want = [
        "check_tests bad",
        "check_safety good",
        "check_review good",
        "check_tests bad",
        "check bad",
        "repair good",
    ];
    assert_eq!(path(&run)[..6], want);
    assert_eq!(sim.count("repair"), 1);
    let report = sim.before("repair", 0).summary;
    let line = "check_tests (bad): Exit code 102: ";
    assert!(report.contains(line), "{report}");
    assert!(report.contains("check_safety (good): "), "{report}");
    assert!(report.contains("check_review (good): "), "{report}");
}

#[test]
fn a_bad_report_in_the_second_check_goes_to_repair() {
    let sim = tests(&[Try::Code(101), Try::Bad]);
    let (run, _dir) = go(&sim);
    done(&run);
    assert_eq!(sim.count("repair"), 1);
    let report = sim.before("repair", 0).summary;
    let line = format!("check_tests (bad): {REPORT}");
    assert!(report.contains(&line), "{report}");
}

#[test]
fn each_line_of_the_supervisor_gives_a_second_check() {
    let all = [
        Try::Code(1),
        Try::Code(127),
        Try::Pipe,
        Try::Tests,
        Try::NoMark,
    ];
    for one in all {
        let sim = tests(&[one, Try::Good]);
        let (run, _dir) = go(&sim);
        done(&run);
        assert_eq!(sim.count(TESTS), 2, "{one:?}");
        assert_eq!(sim.count(SAFETY), 1, "{one:?}");
        assert_eq!(sim.count("repair"), 0, "{one:?}");
    }
}

#[test]
fn two_parts_with_a_bad_exit_code_get_a_second_check() {
    let plain = "check_review: {role: reviewer, provider: claude, model: m, effort: low}";
    let marked =
        "check_review: {role: reviewer, provider: claude, model: m, effort: low, exit_codes: true}";
    let text = SHEET.replace(plain, marked);
    let twice = [Try::Code(101), Try::Good];
    let sim = tests(&twice).with(REVIEW, &twice);
    let (run, _dir) = go_with(&text, &sim);
    done(&run);
    assert_eq!(sim.count(TESTS), 2);
    assert_eq!(sim.count(REVIEW), 2);
    assert_eq!(sim.count(SAFETY), 1);
    assert_eq!(sim.count("repair"), 0);
}

#[test]
fn each_try_has_its_log_line_and_its_numbers() {
    let sim = tests(&[Try::Code(101), Try::Good]);
    let (run, _dir) = go(&sim);
    let lines = log(&run);
    let tries: Vec<&Value> = lines.iter().filter(|l| l["step"] == TESTS).collect();
    assert_eq!(tries.len(), 2, "{lines:?}");
    for line in tries {
        assert_eq!(line["worker_seconds"], 10.0, "{line}");
        assert_eq!(line["dollars"], 0.5, "{line}");
    }
    // Four starts of a checker and one start of the last step.
    let total = &run.state.total;
    assert_eq!(total.workers, 5, "{total:?}");
    assert!((total.seconds - 50.0).abs() < 1e-6, "{total:?}");
    assert!((total.dollars - 2.5).abs() < 1e-6, "{total:?}");
}

// ---------------------------------------------------------------------
// The limit of the second check
// ---------------------------------------------------------------------

#[test]
fn a_new_check_after_a_repair_has_its_own_second_check() {
    let bad = Try::Code(101);
    let sim = tests(&[bad, bad, bad, Try::Good]);
    let (run, _dir) = go(&sim);
    done(&run);
    let want = [
        "check_tests bad",
        "check_safety good",
        "check_review good",
        "check_tests bad",
        "check bad",
        "repair good",
        "check_tests bad",
        "check_safety good",
        "check_review good",
        "check_tests good",
        "check good",
        "done good",
    ];
    assert_eq!(path(&run), want);
}

#[test]
fn a_command_that_stays_incorrect_stops_the_run_at_repair() {
    let sim = tests(&[Try::Code(101); 20]);
    let (run, _dir) = go(&sim);
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("repair"), "{note}");
    assert_eq!(sim.count("repair"), 3);
    // Four checks, each with one second check.
    assert_eq!(sim.count(TESTS), 8);
    assert_eq!(sim.count(SAFETY), 4);
}

#[test]
fn after_a_kill_only_the_second_check_starts_again() {
    let (mut run, _dir) = killed();
    assert_eq!(run.state.at.as_deref(), Some("check"));
    let sim = Sim::default();
    go_on(&mut run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [TESTS, "done"]);
    let before = sim.before(TESTS, 0).summary;
    assert!(before.starts_with("Exit code 101: "), "{before}");
}

#[test]
fn after_a_kill_a_bad_second_check_gets_no_third() {
    let (mut run, _dir) = killed();
    let sim = tests(&[Try::Code(102)]);
    go_on(&mut run, &sim);
    done(&run);
    let steps = sim.steps();
    assert_eq!(steps[..2], [TESTS, "repair"], "{steps:?}");
    let report = sim.before("repair", 0).summary;
    let line = "check_tests (bad): Exit code 102: ";
    assert!(report.contains(line), "{report}");
    assert!(report.contains("check_safety (good): "), "{report}");
    // The check after the repair starts all checkers.
    assert_eq!(sim.count(TESTS), 2);
    assert_eq!(sim.count(SAFETY), 1);
}

#[test]
fn a_second_check_with_no_result_stops_and_then_starts_again() {
    let sim = tests(&[Try::Code(101), Try::Breaks]);
    let (mut run, _dir) = go(&sim);
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("check"), "{note}");
    assert!(note.contains("the worker broke"), "{note}");
    assert_eq!(sim.count(TESTS), 2);
    let sim = Sim::default();
    go_on(&mut run, &sim);
    done(&run);
    assert_eq!(sim.steps(), [TESTS, "done"]);
}

/// The person can write a different step as `at`. The kept results are
/// then for code from before, so the next check starts all checkers.
#[test]
fn a_different_step_removes_the_kept_results() {
    let (mut run, _dir) = killed();
    run.state.at = Some("repair".to_owned());
    let sim = Sim::default();
    go_on(&mut run, &sim);
    done(&run);
    for part in [TESTS, SAFETY, REVIEW] {
        assert_eq!(sim.count(part), 1, "{part}");
    }
}

// ---------------------------------------------------------------------
// The behaviour of today. These tests are good before the code.
// ---------------------------------------------------------------------

#[test]
fn a_good_first_check_gets_no_second_check() {
    let sim = Sim::default();
    let (run, _dir) = go(&sim);
    done(&run);
    for part in [TESTS, SAFETY, REVIEW] {
        assert_eq!(sim.count(part), 1, "{part}");
    }
}

#[test]
fn a_bad_test_in_the_report_goes_to_repair_immediately() {
    let sim = tests(&[Try::Bad]);
    let (run, _dir) = go(&sim);
    done(&run);
    let want = [
        "check_tests bad",
        "check_safety good",
        "check_review good",
        "check bad",
        "repair good",
    ];
    assert_eq!(path(&run)[..5], want);
    let report = sim.before("repair", 0).summary;
    let line = format!("check_tests (bad): {REPORT}");
    assert!(report.contains(&line), "{report}");
}

/// The worker itself says bad, with a summary as the supervisor writes it.
/// The text of a summary does not give a second check.
#[test]
fn a_bad_report_with_a_line_of_the_supervisor_gets_no_second_check() {
    let all = [
        "Exit code 1: the test a_is_b is bad.",
        "Hidden exit code: the test a_is_b is bad.",
        "No test run: the test a_is_b is bad.",
        "Failed tests: the test a_is_b is bad.",
    ];
    for text in all {
        let sim = tests(&[Try::Says(text)]);
        let (run, _dir) = go(&sim);
        done(&run);
        let want = [
            "check_tests bad",
            "check_safety good",
            "check_review good",
            "check bad",
            "repair good",
        ];
        assert_eq!(path(&run)[..5], want, "{text}");
        let report = sim.before("repair", 0).summary;
        let line = format!("check_tests (bad): {text}");
        assert!(report.contains(&line), "{report}");
    }
}

#[test]
fn a_different_bad_checker_goes_to_repair_immediately() {
    let sim = tests(&[Try::Code(101)]).with(SAFETY, &[Try::Bad]);
    let (run, _dir) = go(&sim);
    done(&run);
    let want = [
        "check_tests bad",
        "check_safety bad",
        "check_review good",
        "check bad",
        "repair good",
    ];
    assert_eq!(path(&run)[..5], want);
    let report = sim.before("repair", 0).summary;
    let line = "check_tests (bad): Exit code 101: ";
    assert!(report.contains(line), "{report}");
    let line = format!("check_safety (bad): {REPORT}");
    assert!(report.contains(&line), "{report}");
}
