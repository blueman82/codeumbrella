//! A test of the last question of a goal in a project with a long path. It
//! runs the commands of the default sheet with a simulated `gh`. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{GOAL, LINK, World};

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Worker};
use serde_json::json;
use std::fs;
use std::path::Path;

/// A question has no worker.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("a worker for the step {}", job.step)
    }
}

/// A path of more than 200 characters cuts no important word of the question.
#[test]
fn status_shows_the_examples_and_the_pr_also_with_a_long_path() {
    let mut world = World::new();
    let long = world.base.join("long-folder-name-".repeat(12));
    fs::rename(&world.project, &long).unwrap();
    world.project = long;
    for name in ["open_trial", "copy_trial", "open_goal_pr"] {
        world.step(name, GOAL).unwrap();
    }
    let said = "E1: agrees: it started\nE2: differs: no end";
    let checks = format!("Checks: 1 good, 0 bad\nCommit: 1\n{LINK}");
    let results = json!({
        "try_goal": {"ok": true, "summary": said},
        "check_goal_pr": {"ok": true, "summary": checks},
    });
    let mut state = json!({
        "task": "Make it.\nE1. It starts.\nE2. It ends.",
        "status": "Running",
        "at": "approve_goal",
        "note": "",
        "tries": {},
        "prints": {},
        "results": results,
    });
    world.notebook(GOAL, &state);
    let shown = world.step("show_goal", GOAL).unwrap();
    state["last"] = json!({"ok": true, "summary": shown.trim()});
    world.notebook(GOAL, &state);
    let mut run = Run::open(world.run(GOAL)).unwrap();
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    run.go(&world.graph, &roles, &NoWorker).unwrap();
    let tool = env!("CARGO_BIN_EXE_codeumbrella").to_owned();
    let words = [tool, "status".to_owned(), GOAL.to_owned()];
    let out = world.start(&words, GOAL);
    let text = String::from_utf8_lossy(&out.stdout);
    let note = text.lines().find(|l| l.starts_with("Note:"));
    let note = note.unwrap_or_else(|| panic!("no note: {text}"));
    for word in ["approve_goal", "Examples: 1 of 2 good.", LINK] {
        assert!(note.contains(word), "no {word}: {note}");
    }
}
