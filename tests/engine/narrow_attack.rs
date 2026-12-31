//! Tests of the rule of a goal after the last attack of a plan. An attack step
//! with the same step in `next` and `on_bad` starts no correction, so a good
//! result of it gets no yes. The worker is simulated. No Claude, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, TaskPrint, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::json;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::process::parent_id;
use std::path::PathBuf;

/// The id of the goal run.
const GOAL: &str = "run-1";

/// The text of the one task of the goal.
const TASK: &str = "Make part a\n";

/// The file name of that task in the queue.
const FILE: &str = "01-a.txt";

/// The attacks have the shape of the default sheet, but not its step names.
/// Only `last` has the same step in `next` and `on_bad`.
const SHEET: &str = "start: attack
steps:
  attack: {role: attacker, provider: claude, model: m, effort: low, on_bad: fix, next: words}
  fix: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: last}
  last: {role: attacker, provider: claude, model: m, effort: low, on_bad: words, next: words}
  words: {type: command, run: [[true]], max_tries: 3, next: look_at_tests}
  look_at_tests: {type: person, next: end}
  end: {type: command, run: [[true]]}
";

/// A simulated worker. Each step in `bad` gives a bad result.
struct Sim {
    bad: &'static [&'static str],
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("spec.md"), "A plan.\n")?;
        }
        let ok = !self.bad.contains(&job.step);
        let summary = format!("the result of {}", job.step);
        Ok(Outcome { ok, summary })
    }
}

/// Does a task run of a goal up to its question or its end. The command that
/// started this test has the lock of the goal, so the rule can answer.
fn task_run(bad: &'static [&'static str]) -> (Run, common::TempDir) {
    let dir = common::temp_folder("narrow-attack");
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(SHEET).unwrap();
    graph.check(&roles).unwrap();

    let mut goal = Run::start_goal(dir.join(GOAL), "a goal", &graph).unwrap();
    let mut hasher = DefaultHasher::new();
    TASK.as_bytes().hash(&mut hasher);
    let print = TaskPrint::Number(hasher.finish());
    goal.state.goal_tasks.insert(FILE.to_owned(), print);
    goal.save().unwrap();
    fs::write(goal.dir.join("lock"), parent_id().to_string()).unwrap();

    let id = Some(GOAL.to_owned());
    let place = dir.join("run-2");
    let mut run = Run::start_in_goal(place, TASK, &graph, id).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::write(run.dir.join("task.txt"), TASK).unwrap();
    log::event(&run.dir, "started", json!({"queue_file": FILE}));
    run.go(&graph, &roles, &Sim { bad }).unwrap();
    (run, dir)
}

/// The run waits for the person at the tests question. The rule gave no yes,
/// and `cause` is its cause.
fn waits_for_the_person(run: &Run, cause: &str) {
    let state = &run.state;
    let note = &state.note;
    assert_eq!(state.status, Status::Waiting, "{note}");
    assert_eq!(state.at.as_deref(), Some("look_at_tests"), "{note}");
    assert!(note.contains("Step look_at_tests is for you."), "{note}");
    assert_eq!(state.goal_cause, format!("look_at_tests: {cause}"));
    assert!(state.goal_yes.is_empty(), "{:?}", state.goal_yes);
}

/// This is a wall. The last attack is good, but it is not a full attack.
#[test]
fn a_good_last_attack_that_starts_no_correction_gets_no_yes_in_a_goal() {
    let (run, _dir) = task_run(&["attack"]);
    let last = run.state.results.get("last");
    assert!(last.is_some_and(|r| r.ok), "{last:?}");
    let cause = "the last attack comes from a step that starts no correction";
    waits_for_the_person(&run, cause);
}

/// The sheet also has the step `last` here, but that step did not run.
#[test]
fn a_good_usual_attack_gets_the_yes_in_a_goal() {
    let (run, _dir) = task_run(&[]);
    let state = &run.state;
    assert!(!state.results.contains_key("last"), "{:?}", state.results);
    let cause = &state.goal_cause;
    assert_eq!(state.status, Status::Done, "{cause} {}", state.note);
    assert_eq!(state.goal_yes.get("look_at_tests"), Some(&1), "{cause}");
}

/// The text of a bad attack tells the person more than the new cause.
#[test]
fn a_bad_last_attack_keeps_its_own_cause_in_a_goal() {
    let (run, _dir) = task_run(&["attack", "last"]);
    waits_for_the_person(&run, "the result of last");
}
