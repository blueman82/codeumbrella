//! Tests of the line `exit_codes` in the default sheet. A simulated worker
//! does the steps. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_default_sheet_checks_the_exit_codes_of_the_three_checker_steps() {
    let graph = common::default_sheet();
    let steps = graph.steps.iter().filter(|(_, s)| s.exit_codes);
    let names: Vec<String> = steps.map(|(n, _)| n.clone()).collect();
    let want = ["check_limit", "check_tests", "test_before", "test_goal"];
    assert_eq!(names, want, "{names:?}");
}

/// A bad `check` or `run_tests` goes to `repair`. The second check of
/// `check_tests` is a part of the step `run_tests`, so the part has no path of
/// its own.
#[test]
fn a_bad_check_tests_goes_to_repair_with_the_fan_check() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    let tests = graph.step("run_tests").unwrap();
    assert!(tests.fan.iter().any(|s| s == "check_tests"));
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    let part = graph.step("check_tests").unwrap();
    assert_eq!(part.on_bad, None);
    assert_eq!(part.max_tries, None);
}

/// A simulated worker. Each worker says good. The first `check_tests` has
/// a marked command with the exit code 101.
#[derive(Default)]
struct Sim {
    calls: Mutex<Vec<String>>,
}

impl Sim {
    /// How many times the step `step` started.
    fn count(&self, step: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == step).count()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        self.calls.lock().unwrap().push(job.step.to_owned());
        let first = self.count(job.step) == 1;
        let shell = Shell {
            command: ": test_command; cargo test".to_owned(),
            exit: Some(if first { 101 } else { 0 }),
            hidden: None,
        };
        let numbers = Numbers {
            shells: Some(vec![shell]),
            ..Numbers::default()
        };
        let summary = "All is good.".to_owned();
        (Ok(Outcome { ok: true, summary }), numbers)
    }
}

/// The run starts at `check` and ends after `no_locked_files`.
#[test]
fn an_incorrect_command_in_the_default_check_starts_only_check_tests_again() {
    let mut graph = common::default_sheet();
    let last = graph.steps.get_mut("no_locked_files").unwrap();
    last.run = vec![vec!["true".to_owned()]];
    last.next = None;
    let dir = common::temp_folder("second-check");
    let task = "a task\nTest command: cargo test";
    let mut run = Run::start(dir.join("run-1"), task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.state.at = Some("check".to_owned());
    let sim = Sim::default();
    run.go(&graph, &root().join("roles"), &sim).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(sim.count("repair"), 0);
    let readers = &graph.step("check").unwrap().fan;
    let tests = &graph.step("run_tests").unwrap().fan;
    for part in readers.iter().chain(tests) {
        let want = if part == "check_tests" { 2 } else { 1 };
        assert_eq!(sim.count(part), want, "{part}");
    }
}
