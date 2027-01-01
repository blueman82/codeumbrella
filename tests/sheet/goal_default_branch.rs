//! Tests of the step `take_master` in a task of a goal, when the fetch from
//! `origin` is bad. Actual git folders, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{GOAL, TASK, World, git};

use serde_json::json;
use std::fs;

/// A clone of only one branch cannot fetch a branch that went away. An
/// `origin` with no answer has the same end. The person still gets the line
/// with the next step.
#[test]
fn a_bad_fetch_in_a_task_of_a_goal_names_the_next_step() {
    for gone in ["refs/heads/old", "origin"] {
        let world = World::new();
        world.step("open_trial", GOAL).unwrap();
        world.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
        world.step("copy", TASK).unwrap();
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
    }
}
