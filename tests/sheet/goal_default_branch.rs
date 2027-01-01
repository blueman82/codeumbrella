//! Tests of the step `take_master` in a task of a goal, when `origin` does
//! not give a branch. Actual git folders, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, TASK, TRIAL, World, git};

use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::process::Output;

/// A run id with the usual length. [`GOAL`] and [`TASK`] are shorter.
const FULL_ID: &str = "run-1700000000-0000";

/// The maximum length of an error line. `status` shows only the first 300
/// characters of a note.
const LINE: usize = 200;

/// The simulated `git`. It gives an error for `set-head`. Each other call goes
/// to the actual `git`.
const GIT: &str = r#"#!/bin/sh
case " $* " in
*" set-head "*) echo "a simulated error" >&2; exit 1 ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// A goal, and the run of one task after its step `copy`.
fn with_a_task() -> World {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
    world.step("copy", TASK).unwrap();
    world
}

/// Starts the branch of the run of the task. Gives the work copy.
fn start_branch(world: &World) -> PathBuf {
    let work = world.run(TASK).join("work");
    let own = format!("codeumbrella/{TASK}");
    git(&work, &["checkout", "--quiet", "-B", &own]);
    work
}

/// Runs the one command of the step `take_master` for the task.
fn take_master(world: &World) -> Output {
    let step = world.graph.step("take_master").unwrap();
    assert_eq!(step.run.len(), 1, "{:?}", step.run);
    world.start(&step.run[0], TASK)
}

/// The full line for a missing trial branch.
fn trial_line() -> String {
    format!(
        "cannot find the trial branch {TRIAL} on origin. \
         Put that branch back on origin at its last commit. \
         Then run: codeumbrella resume {TASK}"
    )
}

/// A clone of only one branch cannot fetch a branch that went away. An
/// `origin` with no answer has the same end. The person still gets the line
/// with the next step.
#[test]
fn a_bad_fetch_in_a_task_of_a_goal_names_the_next_step() {
    for gone in ["refs/heads/old", "origin"] {
        let world = with_a_task();
        let origin = world.base.join("origin.git");
        if gone == "origin" {
            fs::rename(&origin, world.base.join("away.git")).unwrap();
        } else {
            let project = world.base.join("p");
            let spec = format!("+{gone}:refs/remotes/origin/old");
            git(&project, &["config", "remote.origin.fetch", &spec]);
        }
        let error = world.step("take_master", TASK).unwrap_err();
        let mut lines = error.lines();
        let line = lines.find(|l| l.contains("default branch"));
        let line = line.unwrap_or_else(|| panic!("{gone}: no such line: {error}"));
        assert!(line.contains("origin"), "{line}");
        assert!(
            line.contains(&format!("codeumbrella resume {TASK}")),
            "{line}"
        );
        assert!(!error.contains("trial branch"), "{gone}: {error}");
    }
}

/// The trial branch can go away before the first start of the step, or after
/// it. The error names only that branch. The test does what the error tells,
/// and the next start is good.
#[test]
fn a_missing_trial_branch_has_its_own_line() {
    for is_first in [true, false] {
        let world = with_a_task();
        let work = start_branch(&world);
        if !is_first {
            world.step("take_master", TASK).unwrap();
        }
        let before = git(&work, &["rev-parse", "HEAD"]);
        let tip = world.tip(TRIAL);
        let origin = world.base.join("origin.git");
        git(&origin, &["branch", "-D", TRIAL]);
        let out = take_master(&world);
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{is_first}: {error}");
        let want = trial_line();
        assert!(error.lines().any(|l| l == want), "{is_first}: {error}");
        assert!(!error.contains("default branch"), "{is_first}: {error}");
        let head = git(&work, &["rev-parse", "HEAD"]);
        assert_eq!(head, before, "{is_first}: a merge");
        git(&origin, &["branch", TRIAL, &tip]);
        world.step("take_master", TASK).unwrap();
        // With run ids of the usual length, `status` shows the full line.
        let full = want.replace(TASK, FULL_ID).replace(GOAL, FULL_ID);
        assert!(full.chars().count() <= LINE, "{full}");
    }
}

/// The two branches are on `origin`, but git cannot write its own file. The
/// person gets the error of git, and no line about a missing branch.
#[test]
fn a_different_error_names_no_missing_branch() {
    let world = with_a_task();
    start_branch(&world);
    common::put_tool(&world.base.join("bin"), "git", GIT);
    let out = take_master(&world);
    let error = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{error}");
    assert!(error.contains("a simulated error"), "{error}");
    for name in ["trial branch", "default branch"] {
        assert!(!error.contains(name), "{name}: {error}");
    }
}
