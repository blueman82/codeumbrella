//! Tests: the step `repair` of the default sheet goes to the plan after a
//! bad result. Also the path of a
//! check with a computer error (`No check:`). No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Mutex;

/// Each step of the default sheet with an `on_bad` line, and its target.
const ON_BAD: [(&str, &str); 46] = [
    ("test_before", "test_before"),
    ("attack_plan", "check_attack"),
    ("check_attack", "correct_plan"),
    ("attack_plan_2", "check_attack_2"),
    ("check_attack_2", "correct_plan_2"),
    ("attack_plan_3", "check_attack_3"),
    ("check_attack_3", "correct_plan_3"),
    ("attack_plan_4", "ste_check_plan"),
    ("fresh_attack", "check_fresh_attack"),
    ("check_fresh_attack", "correct_plan_4"),
    ("attack_plan_5", "ste_check_plan"),
    ("ste_check_plan", "correct_words"),
    ("required_checks", "plan"),
    ("look_at_tests", "plan"),
    ("build", "look_for_outdated_test"),
    ("look_for_no", "check_no"),
    ("check_no", "build"),
    ("size_check", "repair"),
    ("ste_check", "repair"),
    ("supervisor_check", "repair"),
    ("check", "repair"),
    ("run_tests", "repair"),
    ("work_was_done", "do_work"),
    ("take_master", "fix_merge"),
    ("fix_merge", "look_for_outdated_test"),
    ("look_for_outdated_test", "fix_merge"),
    ("do_work", "plan"),
    ("repair", "look_for_outdated_test"),
    ("look_for_lesson", "correct_lesson"),
    ("find_pr", "open_pr"),
    ("show_github_checks", "repair"),
    ("approval", "plan"),
    ("same_master", "join_master"),
    ("join_master", "take_master"),
    ("check_joined", "take_master"),
    ("wait_for_joined_checks", "take_master"),
    ("merge", "same_master"),
    ("check_follow_ups", "correct_follow_ups"),
    ("look_for_stops", "check_lessons"),
    ("set_version", "check_limit"),
    ("check_limit", "repair"),
    ("check_lessons", "correct_lessons"),
    ("sequence_tasks", "propose_tasks"),
    ("look_at_tasks", "propose_tasks"),
    ("merge_goal", "copy_trial"),
    ("wait_for_goal", "copy_trial"),
];

/// Each step of the default sheet with a `max_tries` line, and its number.
const MAX_TRIES: [(&str, u32); 29] = [
    ("test_before", 2),
    ("plan", 3),
    ("build", 6),
    ("check_no", 3),
    ("correct_plan", 3),
    ("correct_plan_2", 3),
    ("correct_plan_3", 3),
    ("correct_plan_4", 3),
    ("check_attack", 100),
    ("check_attack_2", 100),
    ("check_attack_3", 100),
    ("check_fresh_attack", 100),
    ("ste_check_plan", 100),
    ("correct_words", 3),
    ("repair", 3),
    ("correct_lesson", 3),
    ("take_master", 3),
    ("fix_merge", 3),
    ("look_for_outdated_test", 20),
    ("check_limit", 20),
    ("do_work", 3),
    ("open_pr", 2),
    ("same_master", 3),
    ("join_master", 3),
    ("correct_follow_ups", 3),
    ("check_lessons", 3),
    ("correct_lessons", 3),
    ("propose_tasks", 3),
    ("copy_trial", 3),
];

/// Each step of the default sheet with a `history` line.
const HISTORY: [&str; 8] = [
    "plan",
    "correct_words",
    "build",
    "take_master",
    "fix_merge",
    "repair",
    "same_master",
    "join_master",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn the_sheet_has_the_expected_repair_paths_and_try_limits() {
    let graph = common::default_sheet();
    for (name, step) in &graph.steps {
        let to = ON_BAD.iter().find(|(s, _)| *s == name.as_str());
        let to = to.map(|(_, t)| (*t).to_owned());
        assert_eq!(step.on_bad, to, "{name}: on_bad");
        let max = MAX_TRIES.iter().find(|(s, _)| *s == name.as_str());
        let max = max.map(|(_, n)| *n);
        assert_eq!(step.max_tries, max, "{name}: max_tries");
    }
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.role.as_deref(), Some("builder"));
    assert_eq!(repair.reads, ["spec"]);
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    let build = graph.step("build").unwrap();
    assert_eq!(build.next.as_deref(), Some("look_for_no"));
}

#[test]
fn only_the_named_steps_have_the_fault_rule_and_repair_has_a_stronger_model() {
    let graph = common::default_sheet();
    for (name, step) in &graph.steps {
        let want = HISTORY.contains(&name.as_str());
        assert_eq!(!step.history.is_empty(), want, "{name}: history");
        let strong = !step.again_model.is_empty();
        assert_eq!(strong, name == "repair", "{name}: again_model");
    }
}

// ---------------------------------------------------------------------
// The rules pages
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The chat page and the help
// ---------------------------------------------------------------------

#[test]
fn the_help_names_step_minutes_and_its_default() {
    let tools = common::temp_folder("help");
    common::simulated_muninn(&tools);
    let path = format!("{}:{}", tools.display(), env::var("PATH").unwrap());
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    let out = command.arg("--help").env("PATH", path).output().unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{help}");
    assert!(help.contains("--step-minutes"), "{help}");
    assert!(help.contains("[default: 30]"), "{help}");
}

// ---------------------------------------------------------------------
// The documents
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// A check with a computer error: the path of the run
// ---------------------------------------------------------------------

/// A simulated worker on a computer with an error. In its first `broken`
/// times, `check_tests` gives `No check:`. The step `repair` changes
/// no file and gives a bad result. The planner writes only the first time.
struct NoCheck {
    broken: usize,
    calls: Mutex<Vec<String>>,
}

impl NoCheck {
    fn new(broken: usize) -> Self {
        Self {
            broken,
            calls: Mutex::default(),
        }
    }

    fn count(&self, step: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == step).count()
    }
}

impl Worker for NoCheck {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        let tries = self.count(job.step);
        if job.step != "plan" || tries == 1 {
            for paper in job.writes {
                let path = job.dir.join("papers").join(paper);
                fs::write(path.join("file.md"), job.step)?;
            }
        }
        let broken = job.step == "check_tests" && tries <= self.broken;
        let (ok, summary) = if broken {
            (false, "No check: the shell does not start, ENOTSUP")
        } else if job.step == "repair" {
            (false, "I changed no file.")
        } else {
            (true, "good")
        };
        let summary = summary.to_owned();
        Ok(Outcome { ok, summary })
    }
}

/// The default sheet. Each command step does nothing, and the tests
/// question always comes.
fn quiet_sheet() -> Graph {
    let mut graph = common::default_sheet();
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

fn folder() -> common::TempDir {
    common::temp_folder("no-check")
}

/// Says yes to the tests question and does the steps that follow.
fn yes(run: &mut Run, graph: &Graph, worker: &NoCheck) {
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(graph, &root().join("roles"), worker).unwrap();
}

/// Starts a run and says yes to the first tests question.
fn started(graph: &Graph, worker: &NoCheck) -> (Run, common::TempDir) {
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(graph, &root().join("roles"), worker).unwrap();
    yes(&mut run, graph, worker);
    (run, dir)
}

#[test]
fn a_no_check_result_goes_through_the_plan_back_to_the_build() {
    let graph = quiet_sheet();
    let worker = NoCheck::new(1);
    let (mut run, _dir) = started(&graph, &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(worker.count("plan"), 2);
    // The yes started a new cycle with new tries. The new plan uses one.
    assert_eq!(run.state.tries.get("plan"), Some(&1));
    assert_eq!(run.state.tries.get("repair"), Some(&1));
    // The planner reads the reports of the checks in this log line.
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let report = "check_tests (bad): No check:";
    assert!(log.contains(report), "{log}");

    yes(&mut run, &graph, &worker);
    assert_eq!(worker.count("build"), 2);
    assert_eq!(worker.count("check_tests"), 2);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
}

#[test]
fn each_yes_gives_new_tries_after_a_no_check_result() {
    let graph = quiet_sheet();
    let worker = NoCheck::new(3);
    let (mut run, _dir) = started(&graph, &worker);
    yes(&mut run, &graph, &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.tries.get("plan"), Some(&1));

    // Before the change, the plan had no try left here and the run stopped.
    yes(&mut run, &graph, &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(worker.count("build"), 3);
    assert_eq!(worker.count("check_tests"), 3);
    assert_eq!(worker.count("plan"), 4);
    assert_eq!(run.state.tries.get("plan"), Some(&1));
    assert_eq!(run.state.tries.get("repair"), Some(&1));
}

// ---------------------------------------------------------------------
// A check with a computer error: the rules pages and the documents
// ---------------------------------------------------------------------
