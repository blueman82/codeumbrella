//! Tests of the test command in parts: the run path.
//! No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs};

/// The summary of a simulated worker with a part that did not complete.
const SHORT: &str = "Not complete: the part of tests/engine.rs.";

/// The fan parts of `check`.
const FAN: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

// The run path, with a simulated worker. These two tests are good before
// the code. They check the path that the new rules use.

/// The default sheet. Each command step gets a command that does nothing.
fn quiet_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    let mut graph = Graph::load(&path, &root().join("roles")).unwrap();
    for step in graph.steps.values_mut() {
        if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A simulated worker. `build` gives a good result with `SHORT`. With
/// `check_short`, `check_tests` gives one bad result with `SHORT`, and
/// `repair` gives a good result with `SHORT`.
#[derive(Default)]
struct Sim {
    check_short: bool,
    done: AtomicBool,
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let checks = self.check_short && job.step == "check_tests";
        let bad = checks && !self.done.swap(true, Ordering::SeqCst);
        let build = job.step == "build" && !self.check_short;
        let short = bad || build || job.step == "repair";
        let summary = if short { SHORT } else { "good work" };
        Ok(Outcome {
            ok: !bad,
            summary: summary.to_owned(),
        })
    }
}

/// The lines of a log file.
fn log(path: &Path) -> Vec<Value> {
    let all = fs::read_to_string(path).unwrap();
    all.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

/// A run to the PR question. It gives the names of the steps in the log,
/// with no fan part.
fn to_approval(sim: &Sim) -> Vec<String> {
    let graph = quiet_sheet();
    let roles = root().join("roles");
    let base = common::temp_folder("parts");
    let dir = base.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, sim).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, sim).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    // The yes at the tests question gave the plan new tries.
    assert_eq!(run.state.tries.get("plan"), Some(&0));
    let lines = log(&run.dir.join("log.jsonl"));
    let all = lines.iter().filter_map(|l| l["step"].as_str());
    let all = all.filter(|s| !FAN.contains(s));
    all.map(str::to_owned).collect()
}

#[test]
fn a_good_build_with_a_short_part_does_not_go_to_the_plan() {
    let all = to_approval(&Sim::default());
    let at = all.iter().position(|s| s == "build");
    let at = at.expect("no build");
    assert_eq!(all[at + 1], "look_for_no", "{all:?}");
    assert_eq!(all[at + 2], "simplify", "{all:?}");
    let plans = all.iter().filter(|s| *s == "plan").count();
    assert_eq!(plans, 1, "{all:?}");
}

#[test]
fn a_check_with_a_short_part_runs_again_with_no_plan() {
    let sim = Sim {
        check_short: true,
        ..Sim::default()
    };
    let all = to_approval(&sim);
    let at = all.iter().position(|s| s == "check");
    let at = at.expect("no check");
    let want = [
        "check",
        "repair",
        "look_for_lesson",
        "write_pr",
        "size_check",
        "ste_check",
        "check",
    ];
    assert_eq!(all[at..at + want.len()], want, "{all:?}");
    let plans = all.iter().filter(|s| *s == "plan").count();
    assert_eq!(plans, 1, "{all:?}");
}
