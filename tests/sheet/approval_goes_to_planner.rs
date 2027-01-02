//! Tests: a no at the PR stop goes to the planner. The worker is simulated.
//! A bad build goes to the planner too. A bad repair goes to the planner too.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{env, fs};

/// The fan parts of `check` that the call lists do not show. They run at
/// the same time, so their order is not fixed.
const OTHER_PARTS: [&str; 7] = [
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
    "attack_tests",
    "attack_tests_2",
    "attack_tests_3",
];

/// A worker that always gives a good result and records the steps that it did.
#[derive(Default)]
struct Script {
    calls: Mutex<Vec<String>>,
}

impl Worker for Script {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // The parts of the fan run at the same time, so their order is not fixed.
        if ![
            "check_safety",
            "check_review",
            "check_security",
            "check_use",
            "attack_tests",
            "attack_tests_2",
            "attack_tests_3",
        ]
        .contains(&job.step)
        {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        for paper in job.writes {
            fs::write(job.dir.join("papers").join(paper).join("file.md"), job.step)?;
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// A worker whose step `build` gives a bad result a set number of times.
struct BadBuilds {
    left: Mutex<u32>,
    calls: Mutex<Vec<String>>,
    before_plan: Mutex<Vec<String>>,
}

impl BadBuilds {
    fn new(bad: u32) -> Self {
        Self {
            left: Mutex::new(bad),
            calls: Mutex::default(),
            before_plan: Mutex::default(),
        }
    }

    fn count(&self, step: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == step).count()
    }
}

impl Worker for BadBuilds {
    fn run(&self, job: &Job) -> Result<Outcome> {
        if ![
            "check_safety",
            "check_review",
            "check_security",
            "check_use",
            "attack_tests",
            "attack_tests_2",
            "attack_tests_3",
        ]
        .contains(&job.step)
        {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        if job.step == "plan" {
            let before = job.before.map(|o| o.summary.clone());
            self.before_plan
                .lock()
                .unwrap()
                .push(before.unwrap_or_default());
        }
        for paper in job.writes {
            fs::write(job.dir.join("papers").join(paper).join("file.md"), job.step)?;
        }
        let mut left = self.left.lock().unwrap();
        if job.step == "build" && *left > 0 {
            *left -= 1;
            return Ok(Outcome {
                ok: false,
                summary: "test is bad in line 7".to_owned(),
            });
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// A worker whose step `check_tests` gives a bad result `checks` times,
/// and whose step `repair` gives a bad result `repairs` times.
struct BadRepairs {
    checks: Mutex<u32>,
    repairs: Mutex<u32>,
    calls: Mutex<Vec<String>>,
    before_plan: Mutex<Vec<String>>,
}

impl BadRepairs {
    fn new(checks: u32, repairs: u32) -> Self {
        Self {
            checks: Mutex::new(checks),
            repairs: Mutex::new(repairs),
            calls: Mutex::default(),
            before_plan: Mutex::default(),
        }
    }

    fn count(&self, step: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == step).count()
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

/// Takes one from the count. Tells if the count was above 0.
fn take_one(left: &Mutex<u32>) -> bool {
    let mut left = left.lock().unwrap();
    let bad = *left > 0;
    if bad {
        *left -= 1;
    }
    bad
}

impl Worker for BadRepairs {
    fn run(&self, job: &Job) -> Result<Outcome> {
        if !OTHER_PARTS.contains(&job.step) {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        if job.step == "plan" {
            let before = job.before.map(|o| o.summary.clone());
            let mut list = self.before_plan.lock().unwrap();
            list.push(before.unwrap_or_default());
        }
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let bad = match job.step {
            "check_tests" => take_one(&self.checks),
            "repair" => take_one(&self.repairs),
            _ => false,
        };
        let summary = if bad && job.step == "repair" {
            "test is bad in line 9".to_owned()
        } else {
            format!("{} ran", job.step)
        };
        let ok = !bad;
        Ok(Outcome { ok, summary })
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn folder() -> common::TempDir {
    common::temp_folder("planner-test")
}

/// The default sheet, with a command that does nothing in each command step.
fn sheet() -> (Graph, PathBuf) {
    let roles = root().join("roles");
    let mut graph = common::default_sheet();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    (graph, roles)
}

/// Gives the step `look_for_outdated_test` its command of the default sheet,
/// for a run in the folder `dir`.
fn look_in_log(graph: &mut Graph, dir: &Path) {
    let default = common::default_sheet();
    let mut step = default.step("look_for_outdated_test").unwrap().clone();
    let full = dir.display().to_string();
    for word in step.run.iter_mut().flatten() {
        *word = word.replace(".codeumbrella/runs/{run}", &full);
    }
    graph
        .steps
        .insert("look_for_outdated_test".to_owned(), step);
}

#[test]
fn the_sheet_sends_a_no_at_the_approval_to_the_plan() {
    let graph = common::default_sheet();
    assert_eq!(
        graph.step("approval").unwrap().on_bad.as_deref(),
        Some("plan")
    );
}

#[test]
fn the_step_check_still_goes_to_repair() {
    let graph = common::default_sheet();
    assert_eq!(
        graph.step("check").unwrap().on_bad.as_deref(),
        Some("repair")
    );
}

#[test]
fn the_default_sheet_sends_a_bad_build_and_a_bad_repair_to_the_plan() {
    let graph = common::default_sheet();
    assert_eq!(
        graph.step("build").unwrap().on_bad.as_deref(),
        Some("look_for_outdated_test")
    );
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.on_bad.as_deref(), Some("look_for_outdated_test"));
    assert_eq!(repair.max_tries, Some(3));
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    assert_eq!(graph.step("plan").unwrap().max_tries, Some(3));
}

#[test]
fn a_no_at_the_approval_goes_to_the_planner_and_then_to_the_person_for_the_tests() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("approval"));

    run.answer(false, "Change the heading.").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    // The planner works again. The person sees the tests again. Nothing merges.
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    assert!(!run.state.results.contains_key("merge"));

    // After a yes, the work goes on to the builder, the learner and the
    // checker, then to the approval.
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups"
        ]
    );
}

#[test]
fn a_bad_build_goes_to_the_planner_and_waits_at_look_at_tests() {
    let (mut graph, roles) = sheet();
    let worker = BadBuilds::new(1);
    let dir = folder();
    look_in_log(&mut graph, &dir);
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();

    // The run does not stop. The planner and the attacker work again.
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    // The planner gets the bad result of the builder.
    let before = worker.before_plan.lock().unwrap().clone();
    assert_eq!(before.len(), 2);
    assert_eq!(before[1], "test is bad in line 7");
    // The yes started a new cycle with new tries. The new plan uses one.
    assert_eq!(run.state.tries.get("plan"), Some(&1));
}

#[test]
fn after_a_yes_at_look_at_tests_the_run_does_the_build_again() {
    let (graph, roles) = sheet();
    let worker = BadBuilds::new(1);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();

    assert_eq!(worker.count("build"), 2);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
}

#[test]
fn each_yes_at_look_at_tests_gives_the_plan_new_tries_after_a_bad_build() {
    let (graph, roles) = sheet();
    let worker = BadBuilds::new(3);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    // Each yes starts a new cycle. Before the change, bad build 3 stopped the run
    // at the plan, because the tries of the plan added up over the cycles.
    for _ in 0..3 {
        run.answer(true, "").unwrap();
        run.go(&graph, &roles, &worker).unwrap();
        assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
        assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
        assert_eq!(run.state.tries.get("plan"), Some(&1));
    }
    assert_eq!(worker.count("build"), 3);
    assert_eq!(worker.count("plan"), 4);
}

#[test]
fn a_bad_repair_goes_to_the_planner_and_waits_at_look_at_tests() {
    let (mut graph, roles) = sheet();
    let worker = BadRepairs::new(1, 1);
    let dir = folder();
    look_in_log(&mut graph, &dir);
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();

    // The run does not stop. The planner and the attacker work again.
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    let calls = [
        "test_before",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
        "build",
        "simplify",
        "learn",
        "write_pr",
        "check_tests",
        "repair",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
    ];
    assert_eq!(worker.calls(), calls);
    // The planner gets the bad result of the builder in `repair`.
    let before = worker.before_plan.lock().unwrap().clone();
    assert_eq!(before.len(), 2);
    assert_eq!(before[1], "test is bad in line 9");
    // The yes started a new cycle with new tries. The new plan uses one.
    assert_eq!(run.state.tries.get("plan"), Some(&1));
    assert_eq!(run.state.tries.get("repair"), Some(&1));
    assert!(!run.state.results.contains_key("merge"));
}

#[test]
fn after_a_yes_after_a_bad_repair_the_run_does_the_build_again() {
    let (graph, roles) = sheet();
    let worker = BadRepairs::new(1, 1);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    for _ in 0..2 {
        run.answer(true, "").unwrap();
        run.go(&graph, &roles, &worker).unwrap();
    }

    // After the second yes: the build, the simplifier, the learner and a
    // good check.
    let calls = worker.calls();
    assert_eq!(calls.len(), 22, "{calls:?}");
    let after = calls[15..].to_vec();
    assert_eq!(
        after,
        [
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups"
        ]
    );
    assert_eq!(worker.count("build"), 2);
    assert_eq!(worker.count("repair"), 1);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
}

#[test]
fn three_good_repairs_with_a_bad_check_each_time_stop_the_run_at_repair() {
    let (graph, roles) = sheet();
    let worker = BadRepairs::new(4, 0);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();

    // The end of the tries of `repair` stops the run. It does not go to the plan.
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("repair"));
    assert!(run.state.note.contains("maximum of 3 tries"));
    assert_eq!(worker.count("repair"), 3);
    assert_eq!(worker.count("check_tests"), 4);
    assert_eq!(worker.count("plan"), 1);
}
