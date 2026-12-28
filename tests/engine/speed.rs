//! Tests of the rules that make a run faster, with no weaker check: the whole
//! test command of a checker, the kept results of a fan after a change of one
//! paper, and `skip_if` of a worker step. A simulated worker. No AI.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

const ID: &str = "run-1796000000-0001";
const TASK: &str = "Fix it.\nTest command: cargo fmt --check && cargo test --offline";

/// A checker with the check of the whole test command.
const CHECK: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true, full_tests: true}
";

/// A fan, then a repair. `repair` and `write` write their paper.
const FAN: &str = r"start: first
steps:
  first: {role: writer, provider: claude, model: m, effort: low, writes: [pr, lessons], next: check}
  check:
    type: fan
    fan: [tests, review, safety]
    keep_if_only: [pr]
    on_bad: repair
  tests: {role: checker, provider: claude, model: m, effort: low}
  review: {role: reviewer, provider: claude, model: m, effort: low, reads: [pr]}
  safety: {role: safety, provider: claude, model: m, effort: low}
  repair: {role: builder, provider: claude, model: m, effort: low, writes: [pr, lessons], max_tries: 1, next: check}
";

/// What the step `repair` changes.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Text,
    Code,
    Commit,
    Lessons,
    Nothing,
}

struct Sim {
    change: Change,
    /// The marked commands of a checker, each with its exit code.
    commands: Vec<(&'static str, i64)>,
    steps: Mutex<Vec<String>>,
}

impl Sim {
    fn new(change: Change, commands: &[(&'static str, i64)]) -> Self {
        Self {
            change,
            commands: commands.to_vec(),
            steps: Mutex::default(),
        }
    }
}

impl Worker for Sim {
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let shells = self.commands.iter().map(|(text, code)| Shell {
            command: format!(": test_command; {text}"),
            exit: Some(*code),
            hidden: None,
        });
        let numbers = Numbers {
            shells: Some(shells.collect()),
            ..Numbers::default()
        };
        (self.run(job), numbers)
    }

    fn run(&self, job: &Job) -> Result<Outcome> {
        let count = {
            let mut steps = self.steps.lock().unwrap();
            steps.push(job.step.to_owned());
            steps.iter().filter(|s| *s == job.step).count()
        };
        let paper =
            |name: &str, text: &str| fs::write(job.dir.join("papers").join(name).join("x"), text);
        let work = job.dir.join("work");
        if job.step == "first" {
            paper("pr", "one")?;
            paper("lessons", "one")?;
        }
        if job.step == "repair" {
            let lessons = if self.change == Change::Lessons {
                "two"
            } else {
                "one"
            };
            paper("lessons", lessons)?;
            paper(
                "pr",
                if self.change == Change::Nothing {
                    "one"
                } else {
                    "two"
                },
            )?;
            if self.change == Change::Code {
                fs::write(work.join("file"), "two")?;
            }
            if self.change == Change::Commit {
                git(
                    &work,
                    &["commit", "--quiet", "--allow-empty", "-m", "again"],
                );
            }
        }
        // `tests` is bad one time.
        Ok(Outcome {
            ok: !(job.step == "tests" && count == 1),
            summary: "said".to_owned(),
        })
    }
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap();
    assert!(done.success(), "git {args:?}");
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn graph(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&root().join("roles")).unwrap();
    graph
}

/// Runs `sheet` in a project with two test targets. `script`: the project has
/// the script `test-cover`.
fn go(sheet: &str, sim: &Sim, script: bool) -> (Run, common::TempDir) {
    let top = common::temp_folder("speed");
    let graph = graph(sheet);
    let project = top.join(".codeumbrella");
    fs::create_dir_all(project.join("runs")).unwrap();
    if script {
        fs::copy(
            root().join("scripts/test-cover"),
            project.join("test-cover"),
        )
        .unwrap();
    }
    let mut run = Run::start(project.join("runs").join(ID), TASK, &graph).unwrap();
    let work = run.dir.join("work");
    fs::create_dir_all(work.join("tests/b")).unwrap();
    for name in ["Cargo.toml", "file", "tests/a.rs", "tests/b/main.rs"] {
        fs::write(work.join(name), "").unwrap();
    }
    git(&work, &["init", "--quiet"]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "--quiet", "-m", "x"]);
    run.go(&graph, &root().join("roles"), sim).unwrap();
    (run, top)
}

fn check(commands: &[(&'static str, i64)], script: bool) -> Status {
    let sim = Sim::new(Change::Nothing, commands);
    go(CHECK, &sim, script).0.state.status
}

const FMT: (&str, i64) = ("cargo fmt --check", 0);
const A: (&str, i64) = ("cargo test --offline --test a", 0);
const B: (&str, i64) = ("cargo test --offline --test b", 0);

#[test]
fn a_checker_needs_each_part_of_the_test_command_in_full() {
    assert_eq!(
        check(&[FMT, ("cargo test --offline", 0)], true),
        Status::Done
    );
    assert_eq!(check(&[FMT, A, B], true), Status::Done);
    for part in [
        vec![FMT, A],
        vec![A, B],
        vec![FMT, A, ("cargo test --offline --test b one_name", 0)],
        vec![FMT, ("cargo test --offline -- --ignored", 0)],
    ] {
        assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
    }
    // With no script, the check is as before.
    assert_eq!(check(&[FMT, A], false), Status::Done);
}

/// The steps after the repair.
fn after_repair(change: Change) -> Vec<String> {
    let sim = Sim::new(change, &[]);
    let (_run, _top) = go(FAN, &sim, false);
    let mut steps = sim.steps.lock().unwrap().clone();
    let at = steps.iter().position(|s| s == "repair").unwrap();
    let mut after = steps.split_off(at + 1);
    after.sort();
    after
}

#[test]
fn only_a_change_of_the_text_paper_keeps_the_good_results() {
    // `review` reads the paper, so it looks again.
    assert_eq!(after_repair(Change::Text), ["review", "tests"]);
    for change in [
        Change::Code,
        Change::Commit,
        Change::Lessons,
        Change::Nothing,
    ] {
        assert_eq!(after_repair(change), ["review", "safety", "tests"]);
    }
}

#[test]
fn a_worker_step_with_a_good_skip_if_starts_no_worker() {
    let sheet = |command: &str| {
        format!(
            "start: a\nsteps:\n  a: {{role: checker, provider: claude, model: m, effort: low, skip_if: [[{command}]]}}\n"
        )
    };
    for (command, starts) in [("'true'", 0), ("'false'", 1)] {
        let sim = Sim::new(Change::Nothing, &[]);
        let (run, _top) = go(&sheet(command), &sim, false);
        assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
        assert_eq!(sim.steps.lock().unwrap().len(), starts, "{command}");
    }
}
