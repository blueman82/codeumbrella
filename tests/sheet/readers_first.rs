//! Tests of the sequence of the checks in the default sheet. The four readers
//! check the change first, and only then the full tests run. A simulated
//! worker does the steps. No AI and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// A task with a line `Test command:`.
const TASK: &str = "a task\nTest command: cargo test";

/// The four readers, in the sequence of the sheet.
const READERS: [&str; 4] = [
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The lines of the log for the first check.
const READ: [&str; 6] = [
    "ste_check",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
    "check",
];

/// The lines of the log for the full tests, with no second check.
const TESTS: [&str; 2] = ["check_tests", "run_tests"];

/// The steps from a repair to the next `ste_check`.
const REPAIR: [&str; 4] = ["repair", "look_for_lesson", "write_pr", "size_check"];

/// The steps from good checks to the PR question.
const AFTER: [&str; 6] = [
    "no_locked_files",
    "push",
    "follow_up",
    "check_follow_ups",
    "find_pr",
    "show_github_checks",
];

/// The steps that can change the commit or a paper before the push.
const CHANGES: [&str; 12] = [
    "copy",
    "build",
    "do_work",
    "simplify",
    "take_master",
    "fix_merge",
    "learn",
    "correct_lessons",
    "set_version",
    "write_pr",
    "repair",
    "correct_lesson",
];

/// The start of the summary of a kept result.
const KEPT: &str = "Kept from the check before";

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

/// Each step that goes to the step `to`.
fn ways_to(graph: &Graph, to: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (name, step) in &graph.steps {
        let targets = [step.next.as_deref(), step.on_bad.as_deref()];
        if targets.contains(&Some(to)) {
            found.push(name.clone());
        }
    }
    found
}

/// Tells if a run can go from `from` to `push` with no start of `without`.
fn gets_to_push(graph: &Graph, from: &str, without: &str) -> bool {
    let mut known = BTreeSet::new();
    let mut todo = vec![from.to_owned()];
    while let Some(name) = todo.pop() {
        if name == without || !known.insert(name.clone()) {
            continue;
        }
        let step = graph.step(&name).unwrap();
        todo.extend(step.next.iter().chain(&step.on_bad).cloned());
    }
    known.contains("push")
}

#[test]
fn check_has_the_four_readers_and_goes_to_run_tests() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.kind, Kind::Fan);
    assert_eq!(check.fan, READERS);
    assert_eq!(check.next.as_deref(), Some("run_tests"));
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    assert_eq!(check.keep_if_only, ["pr"]);
}

/// A second fan gives `check_tests` its second check. With no line
/// `keep_if_only`, it keeps no test result of an earlier check.
#[test]
fn run_tests_is_a_fan_of_only_check_tests_and_keeps_no_result() {
    let graph = common::default_sheet();
    let tests = graph.step("run_tests").expect("no step run_tests");
    assert_eq!(tests.kind, Kind::Fan);
    assert_eq!(tests.fan, ["check_tests"]);
    assert_eq!(tests.next.as_deref(), Some("no_locked_files"));
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    assert!(tests.keep_if_only.is_empty(), "{:?}", tests.keep_if_only);
}

#[test]
fn only_run_tests_goes_to_the_steps_before_the_push() {
    let graph = common::default_sheet();
    assert_eq!(ways_to(&graph, "run_tests"), ["check"]);
    assert_eq!(ways_to(&graph, "no_locked_files"), ["run_tests"]);
    assert_eq!(ways_to(&graph, "push"), ["no_locked_files"]);
}

/// This test is good before the code. No line of `check_tests` goes away.
#[test]
fn check_tests_keeps_all_its_lines() {
    let graph = common::default_sheet();
    let part = graph.step("check_tests").unwrap();
    assert_eq!(part.kind, Kind::Worker);
    assert_eq!(part.role.as_deref(), Some("checker"));
    assert_eq!(part.reads, ["spec", "tests"]);
    assert!(part.exit_codes, "no line exit_codes");
    assert!(part.full_tests, "no line full_tests");
    assert!(part.one_at_a_time, "no line one_at_a_time");
}

/// `size_check` writes the file `tested`, and `push` refuses a different
/// commit. So each change must go through the three steps again.
#[test]
fn no_change_gets_to_the_push_without_the_two_checks() {
    let graph = common::default_sheet();
    for from in CHANGES {
        let there = gets_to_push(&graph, from, "");
        assert!(there, "{from}: no path to the push");
        for step in ["size_check", "check", "run_tests"] {
            let there = gets_to_push(&graph, from, step);
            assert!(!there, "{from}: a path to the push without {step}");
        }
    }
}

// ---------------------------------------------------------------------
// Runs of the default sheet with a simulated worker
// ---------------------------------------------------------------------

/// A simulated worker. Each step gives a good result, but not the steps of
/// the lists.
#[derive(Default)]
struct Sim {
    /// Each of these steps says bad one time.
    bad: Mutex<Vec<&'static str>>,
    /// Each of these steps gives no result one time.
    gone: Mutex<Vec<&'static str>>,
    /// The exit codes of `check_tests`, in sequence. Then each code is 0.
    codes: Mutex<Vec<i64>>,
    /// Each start: the step and the result before.
    seen: Mutex<Vec<(String, String)>>,
}

/// Takes `step` out of `list`. Tells if the list had it.
fn take(list: &Mutex<Vec<&'static str>>, step: &str) -> bool {
    let mut list = list.lock().unwrap();
    let at = list.iter().position(|s| *s == step);
    at.map(|n| list.remove(n)).is_some()
}

impl Sim {
    /// A worker where each step of `steps` says bad one time.
    fn with_bad(steps: &[&'static str]) -> Self {
        Self {
            bad: Mutex::new(steps.to_vec()),
            ..Self::default()
        }
    }

    /// A worker where the step `step` gives no result one time.
    fn with_gone(step: &'static str) -> Self {
        Self {
            gone: Mutex::new(vec![step]),
            ..Self::default()
        }
    }

    /// A worker where `check_tests` says good with these exit codes.
    fn with_codes(codes: &[i64]) -> Self {
        Self {
            codes: Mutex::new(codes.to_vec()),
            ..Self::default()
        }
    }

    /// The result before that each start of the step `step` got.
    fn got(&self, step: &str) -> Vec<String> {
        let seen = self.seen.lock().unwrap();
        let mine = seen.iter().filter(|(s, _)| s == step);
        mine.map(|(_, before)| before.clone()).collect()
    }

    /// How many times the step `step` started.
    fn count(&self, step: &str) -> usize {
        self.got(step).len()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let start = (job.step.to_owned(), before);
        self.seen.lock().unwrap().push(start);
        // Each try writes a different text into its papers.
        let text = format!("{} {}", job.step, self.count(job.step));
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("file.md"), &text).unwrap();
        }
        let mut code = 0;
        if job.step == "check_tests" {
            let mut codes = self.codes.lock().unwrap();
            if !codes.is_empty() {
                code = codes.remove(0);
            }
        }
        let shell = Shell {
            command: ": test_command; cargo test".to_owned(),
            exit: Some(code),
            hidden: None,
        };
        let numbers = Numbers {
            shells: Some(vec![shell]),
            ..Numbers::default()
        };
        if take(&self.gone, job.step) {
            return (Err(anyhow!("the worker gave no answer")), numbers);
        }
        let ok = !take(&self.bad, job.step);
        let summary = format!("{text} ended.");
        (Ok(Outcome { ok, summary }), numbers)
    }
}

/// The default sheet with no inspector. Each command step does nothing, and
/// the tests question always comes.
fn quiet_sheet() -> Graph {
    let mut graph = common::default_sheet();
    graph.inspector = None;
    for step in graph.steps.values_mut() {
        if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
        if !step.skip_if.is_empty() {
            step.skip_if = vec![vec!["false".to_owned()]];
        }
    }
    graph
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
}

/// A new run in a new folder. Its work copy has one file and no commit.
fn new_run(graph: &Graph) -> (Run, common::TempDir) {
    let top = common::temp_folder("readers-first");
    let dir = top.join(".codeumbrella/runs/run-1");
    let run = Run::start(dir, TASK, graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    (run, top)
}

/// Does the steps up to the tests question, says yes, and goes on.
fn go(run: &mut Run, graph: &Graph, sim: &Sim) {
    run.go(graph, &roles(), sim).unwrap();
    let note = &run.state.note;
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"), "{note}");
    run.answer(true, "").unwrap();
    run.go(graph, &roles(), sim).unwrap();
}

/// A run with the worker `sim` that goes on after the yes for the tests.
fn run_with(sim: &Sim) -> (Run, common::TempDir) {
    let graph = quiet_sheet();
    let (mut run, top) = new_run(&graph);
    go(&mut run, &graph, sim);
    (run, top)
}

/// As `run_with`, but the work copy has a commit. Only then can a fan keep
/// the results of the check before.
fn run_with_commit(sim: &Sim) -> (Run, common::TempDir) {
    let graph = quiet_sheet();
    let (mut run, top) = new_run(&graph);
    let work = run.dir.join("work");
    git(&work, &["init", "--quiet"]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "--quiet", "-m", "x"]);
    go(&mut run, &graph, sim);
    (run, top)
}

/// Checks that the run waits at the PR question.
fn waits_at_approval(run: &Run) {
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("approval"), "{note}");
}

/// The lines of the log: each step with its summary.
fn log(run: &Run) -> Vec<(String, String)> {
    let text = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut found = Vec::new();
    for line in text.lines() {
        let line: Value = serde_json::from_str(line).unwrap();
        let word = |name: &str| line[name].as_str().unwrap().to_owned();
        found.push((word("step"), word("summary")));
    }
    found
}

/// Checks the steps of the log from the first `ste_check` to the end.
fn path_is(run: &Run, parts: &[&[&str]]) {
    let names = log(run).into_iter().map(|(step, _)| step);
    let names = names.skip_while(|step| step != "ste_check");
    let names: Vec<String> = names.collect();
    assert_eq!(names, parts.concat());
}

/// The steps with a kept result in the log.
fn kept(run: &Run) -> Vec<String> {
    let lines = log(run).into_iter();
    let lines = lines.filter(|(_, summary)| summary.starts_with(KEPT));
    lines.map(|(step, _)| step).collect()
}

#[test]
fn the_full_tests_start_only_after_the_four_readers() {
    let sim = Sim::default();
    let (run, _top) = run_with(&sim);
    waits_at_approval(&run);
    path_is(&run, &[&READ, &TESTS, &AFTER]);
    // `check_tests` gets the full report of the readers.
    let got = sim.got("check_tests");
    assert_eq!(got.len(), 1, "{got:?}");
    for reader in READERS {
        let line = format!("{reader} (good)");
        assert!(got[0].contains(&line), "{reader}: {got:?}");
    }
}

#[test]
fn a_change_that_a_reader_refuses_uses_no_full_test() {
    for reader in READERS {
        let sim = Sim::with_bad(&[reader]);
        let (run, _top) = run_with(&sim);
        waits_at_approval(&run);
        // The only full test is that of the repaired change.
        path_is(&run, &[&READ, &REPAIR, &READ, &TESTS, &AFTER]);
        assert_eq!(sim.count("check_tests"), 1, "{reader}");
        let got = sim.got("repair");
        assert_eq!(got.len(), 1, "{reader}: {got:?}");
        let line = format!("{reader} (bad)");
        assert!(got[0].contains(&line), "{reader}: {got:?}");
        assert!(!got[0].contains("check_tests"), "{reader}: {got:?}");
    }
}

#[test]
fn a_repair_after_bad_tests_starts_the_two_checks_again() {
    let sim = Sim::with_bad(&["check_tests"]);
    let (run, _top) = run_with(&sim);
    waits_at_approval(&run);
    path_is(&run, &[&READ, &TESTS, &REPAIR, &READ, &TESTS, &AFTER]);
    let got = sim.got("repair");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains("check_tests (bad)"), "{got:?}");
}

/// The worker says good, but the exit code of its command is bad.
#[test]
fn a_bad_exit_code_gets_one_second_check_and_no_reader_starts_again() {
    let twice = ["check_tests", "check_tests", "run_tests"];
    let sim = Sim::with_codes(&[101]);
    let (run, _top) = run_with(&sim);
    waits_at_approval(&run);
    path_is(&run, &[&READ, &twice, &AFTER]);
    let got = sim.got("check_tests");
    assert!(got[1].starts_with("Exit code 101:"), "{got:?}");

    // With a bad second check, the run goes to the repair.
    let sim = Sim::with_codes(&[101, 101]);
    let (run, _top) = run_with(&sim);
    waits_at_approval(&run);
    path_is(&run, &[&READ, &twice, &REPAIR, &READ, &TESTS, &AFTER]);
}

/// The repair changes no code here, and the writer changes only the paper
/// `pr`. Then the good readers stay, but not a test result.
#[test]
fn a_change_of_only_the_pr_text_keeps_no_test_result() {
    let sim = Sim::with_bad(&["check_safety"]);
    let (run, _top) = run_with_commit(&sim);
    waits_at_approval(&run);
    assert_eq!(kept(&run), ["check_security", "check_use"]);
    assert_eq!(sim.count("check_tests"), 1);

    // After bad tests, the readers were good. So each of the five runs again.
    let sim = Sim::with_bad(&["check_tests"]);
    let (run, _top) = run_with_commit(&sim);
    waits_at_approval(&run);
    assert!(kept(&run).is_empty(), "{:?}", kept(&run));
    for part in READERS.iter().chain(&["check_tests"]) {
        assert_eq!(sim.count(part), 2, "{part}");
    }
}

#[test]
fn a_reader_with_no_result_stops_the_run_before_the_tests() {
    let sim = Sim::with_gone("check_use");
    let (run, _top) = run_with(&sim);
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("check"), "{note}");
    assert_eq!(sim.count("check_tests"), 0);
}

#[test]
fn a_new_start_after_tests_with_no_result_starts_no_reader() {
    let sim = Sim::with_gone("check_tests");
    let (run, _top) = run_with(&sim);
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("run_tests"), "{note}");
    assert!(note.contains("the fan part check_tests"), "{note}");

    let mut run = Run::open(run.dir.clone()).unwrap();
    let sim = Sim::default();
    run.go(&quiet_sheet(), &roles(), &sim).unwrap();
    waits_at_approval(&run);
    assert_eq!(sim.count("check_tests"), 1);
    for step in READERS.iter().chain(&["repair"]) {
        assert_eq!(sim.count(step), 0, "{step}");
    }
}

/// A run stopped at `check` with the sheet of an earlier version. There,
/// `check_tests` was a part of `check`, and the notebook has its result.
#[test]
fn a_test_result_in_the_notebook_of_an_earlier_version_does_not_count() {
    let mut graph = quiet_sheet();
    let last = graph.steps.get_mut("no_locked_files").unwrap();
    last.next = None;
    let (mut run, _top) = new_run(&graph);
    run.state.at = Some("check".to_owned());
    for part in ["check_tests", "check_safety"] {
        let summary = "from before".to_owned();
        let result = Outcome { ok: true, summary };
        run.state.kept.insert(part.to_owned(), result);
    }
    let sim = Sim::default();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(sim.count("check_safety"), 0);
    assert_eq!(sim.count("check_review"), 1);
    assert_eq!(sim.count("check_tests"), 1);
}
