//! Tests of the sheet line `reset_tries` of a person step. A yes at
//! `look_at_tests` gives a new build its own tries of `repair`.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process};

/// A worker with a list of results for each step. A step with an
/// empty list gives a good result.
#[derive(Default)]
struct Scripted {
    /// The next results of each step, first one first.
    results: Mutex<BTreeMap<String, Vec<bool>>>,
    /// The steps that ran.
    calls: Mutex<Vec<String>>,
}

impl Worker for Scripted {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        let papers = job.dir.join("papers");
        for paper in job.writes {
            fs::write(papers.join(paper).join("file.md"), job.step)?;
        }
        let mut results = self.results.lock().unwrap();
        let list = results.entry(job.step.to_owned()).or_default();
        let ok = list.is_empty() || list.remove(0);
        Ok(Outcome {
            ok,
            summary: format!("{} ran", job.step),
        })
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

/// The default sheet. Each command step gets a command that does
/// nothing, so no test can push.
fn sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    let mut graph = Graph::load(&path, &roles()).unwrap();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    graph
}

/// A new empty folder for one test run.
fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = format!(
        "codeumbrella-tries-{}-{}",
        process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    env::temp_dir().join(name)
}

/// How many times the worker did the step.
fn count(worker: &Scripted, step: &str) -> usize {
    let calls = worker.calls.lock().unwrap();
    calls.iter().filter(|c| *c == step).count()
}

/// The worker of the muninn run. Four checks are bad. The first two
/// repairs are good, and the third repair is bad.
fn muninn() -> Scripted {
    let results = BTreeMap::from([
        ("check_tests".to_owned(), vec![false; 4]),
        ("repair".to_owned(), vec![true, true, false]),
    ]);
    Scripted {
        results: Mutex::new(results),
        ..Scripted::default()
    }
}

/// Does the muninn run up to the second tests question. The run
/// used the 3 tries of `repair`, and the third repair went to the plan.
fn second_question(worker: &Scripted) -> (Graph, Run) {
    let graph = sheet();
    let mut run = Run::start(folder(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(count(worker, "repair"), 3);
    assert_eq!(run.state.tries.get("repair"), Some(&3));
    // The first yes gave the plan new tries. The new plan used one.
    assert_eq!(run.state.tries.get("plan"), Some(&1));
    (graph, run)
}

#[test]
fn a_yes_at_the_tests_question_gives_repair_new_tries() {
    let worker = muninn();
    let (graph, mut run) = second_question(&worker);
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    // Before the change, the run stopped here at the maximum of 3.
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    assert_eq!(count(&worker, "repair"), 4);
    assert_eq!(run.state.tries.get("repair"), Some(&1));
    // The yes also gave the plan new tries, and no plan ran.
    assert_eq!(run.state.tries.get("plan"), Some(&0));

    // A yes at `approval` also gives `repair` new tries.
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(run.state.tries.get("repair"), Some(&0));
}

#[test]
fn a_no_at_the_tests_question_gives_repair_new_tries() {
    let worker = muninn();
    let (graph, mut run) = second_question(&worker);
    run.answer(false, "Add a test.").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    // Before the change, a no kept the count of 3 here.
    assert_eq!(run.state.tries.get("repair"), Some(&0));
    assert_eq!(count(&worker, "repair"), 3);
}

/// The step `w` uses one try. The person step `ask` asks a question.
const ASKED: &str = concat!(
    "start: w\nsteps:\n",
    "  w: {role: planner, max_tries: 3, next: ask}\n",
    "  ask: {type: person, skip_if: [[false]], reset_tries: [w], next: end}\n",
    "  end: {type: command, run: [[true]]}\n",
);

/// A no goes back to `w`. A yes goes on.
const CYCLE: &str = concat!(
    "start: w\nsteps:\n",
    "  w: {role: planner, max_tries: 2, next: ask}\n",
    "  ask: {type: person, reset_tries: [w], on_bad: w, next: end}\n",
    "  end: {type: command, run: [[true]]}\n",
);

/// The same sheet, but `skip_if` is good, so no question comes.
const SKIPPED: &str = concat!(
    "start: w\nsteps:\n",
    "  w: {role: planner, max_tries: 3, next: ask}\n",
    "  ask: {type: person, skip_if: [[true]], reset_tries: [w], next: end}\n",
    "  end: {type: command, run: [[true]]}\n",
);

/// Starts a run of the sheet `text` and does its steps.
fn small_run(text: &str, worker: &Scripted) -> (Graph, Run) {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    let mut run = Run::start(folder(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), worker).unwrap();
    (graph, run)
}

#[test]
fn a_yes_resets_the_named_tries_and_a_skip_does_not() {
    let worker = Scripted::default();
    let (graph, mut run) = small_run(ASKED, &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.tries.get("w"), Some(&1));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let left = run.state.tries.get("w").copied().unwrap_or(0);
    assert_eq!(left, 0);

    let (_, run) = small_run(SKIPPED, &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(run.state.tries.get("w"), Some(&1));
}

#[test]
fn a_no_resets_the_named_tries_for_the_new_cycle() {
    let worker = Scripted::default();
    let (graph, mut run) = small_run(CYCLE, &worker);
    // Each cycle of a no runs `w` once. With a maximum of 2, the third cycle
    // stopped the run before the change, although each cycle used one try.
    for cycle in 1..=3 {
        assert_eq!(
            run.state.status,
            Status::Waiting,
            "{cycle}: {}",
            run.state.note
        );
        run.answer(false, "again").unwrap();
        run.go(&graph, &roles(), &worker).unwrap();
        assert_eq!(run.state.tries.get("w"), Some(&1), "{cycle}");
    }
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(count(&worker, "w"), 4);
}

#[test]
fn the_limit_inside_one_cycle_stays() {
    let worker = Scripted::default();
    worker
        .results
        .lock()
        .unwrap()
        .insert("w".into(), vec![false; 5]);
    let text = concat!(
        "start: w\nsteps:\n",
        "  w: {role: planner, max_tries: 2, on_bad: w, next: end}\n",
        "  end: {type: command, run: [[true]]}\n",
    );
    let (_, run) = small_run(text, &worker);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(count(&worker, "w"), 2);
}

/// Parses a sheet from text and checks it.
fn check(text: &str) -> Result<()> {
    let graph: Graph = yaml_serde::from_str(text)?;
    graph.check(&roles())
}

/// The sheet check refuses `text` with the words of point 5.
fn refused(text: &str) {
    let error = check(text).expect_err(text);
    let words = format!("{error:#}");
    assert!(words.contains("step a"), "{words}");
    assert!(words.contains("reset_tries"), "{words}");
}

#[test]
fn the_sheet_check_knows_the_line_reset_tries() {
    let good = concat!(
        "start: a\nsteps:\n",
        "  a: {type: person, reset_tries: [b], next: b}\n",
        "  b: {role: planner, max_tries: 2}\n",
    );
    check(good).unwrap();
    // Only a person step can have the line.
    refused(concat!(
        "start: a\nsteps:\n",
        "  a: {role: planner, reset_tries: [a], max_tries: 2}\n",
    ));
    refused(concat!(
        "start: a\nsteps:\n",
        "  a: {type: command, run: [[true]], reset_tries: [a], max_tries: 2}\n",
    ));
    // Each name is a step of the sheet.
    refused(concat!(
        "start: a\nsteps:\n",
        "  a: {type: person, reset_tries: [x], next: b}\n",
        "  b: {role: planner, max_tries: 2}\n",
    ));
    // Each named step has `max_tries`.
    refused(concat!(
        "start: a\nsteps:\n",
        "  a: {type: person, reset_tries: [b], next: b}\n",
        "  b: {role: planner}\n",
    ));
}

/// The two person steps of the default sheet give each step with `max_tries`
/// new tries after an answer, as each such step runs again in a new cycle.
/// Only `open_pr` is not in the lines: it runs once, before the PR question.
#[test]
fn the_default_sheet_resets_each_step_with_tries() {
    let graph = sheet();
    let mut want: Vec<&str> = graph
        .steps
        .iter()
        .filter(|(name, step)| step.max_tries.is_some() && name.as_str() != "open_pr")
        .map(|(name, _)| name.as_str())
        .collect();
    want.sort_unstable();
    for (name, step) in &graph.steps {
        let mut got: Vec<&str> = step.reset_tries.iter().map(String::as_str).collect();
        got.sort_unstable();
        let person = matches!(name.as_str(), "look_at_tests" | "approval");
        assert_eq!(
            got,
            if person { want.clone() } else { Vec::new() },
            "{name}"
        );
    }
}

fn read(path: &str) -> String {
    let full = root().join(path);
    fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

#[test]
fn the_documents_tell_the_line_reset_tries() {
    let sheet = read("graph.example.yaml");
    let entry = sheet.lines().any(|l| l.starts_with("#   reset_tries"));
    assert!(entry, "graph.example.yaml: no entry for reset_tries");
}

/// The comment text of the sheet, with no `#` and with single spaces.
fn comments(text: &str) -> String {
    let lines = text.lines().map(str::trim_start);
    let lines = lines.filter_map(|l| l.strip_prefix('#'));
    let words: Vec<&str> = lines.flat_map(str::split_whitespace).collect();
    words.join(" ")
}

#[test]
fn the_sheet_drops_the_old_rule_of_tries() {
    let text = comments(&read("graph.example.yaml"));
    let old = [
        "The count is for the full run.",
        "The 3 tries are for all the bad checks of one run.",
    ];
    for sentence in old {
        assert!(!text.contains(sentence), "graph.example.yaml: {sentence}");
    }
}
