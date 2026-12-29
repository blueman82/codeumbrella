//! Tests of the line `goal` in a sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// The two first steps. A run of this sheet waits immediately.
const STEPS: &str = "steps:
  copy: {type: person}
  copy_goal: {type: person}
";

/// Reads a sheet with these lines before the steps, and checks it.
fn load(lines: &str) -> Result<Graph> {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(&format!("{lines}{STEPS}"))?;
    graph.check(&roles)?;
    Ok(graph)
}

#[test]
fn the_line_goal_names_a_step_of_the_sheet() {
    let graph = load("start: copy\n").expect("a sheet with no goal");
    assert_eq!(graph.goal, None);
    let graph = load("start: copy\ngoal: copy_goal\n").expect("a good sheet");
    assert_eq!(graph.goal.as_deref(), Some("copy_goal"));
    for name in ["other", "''"] {
        let lines = format!("start: copy\ngoal: {name}\n");
        let error = format!("{:#}", load(&lines).expect_err(name));
        assert!(error.contains("the goal line"), "{name}: {error}");
    }
}

#[test]
fn the_default_sheet_has_one_start_for_a_task_and_one_for_a_goal() {
    let graph = common::default_sheet();
    assert_eq!(graph.start, "copy");
    assert_eq!(graph.goal.as_deref(), Some("copy_goal"));
}

/// Starts `word` with a text in the project `dir`. Gives the first step.
fn first_step(dir: &Path, word: &str) -> String {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.args(["--min-free-gb", "0", word, "a text"]);
    let out = command.output().expect("start codeumbrella");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{word}: {error}");
    let text = String::from_utf8_lossy(&out.stdout);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("{word}: no run: {text}"));
    let run = dir.join(".codeumbrella/runs").join(id.trim());
    let state = fs::read_to_string(run.join("state.json")).unwrap();
    let state: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["task"], "a text", "{word}: {state}");
    state["at"].as_str().expect("a step").to_owned()
}

#[test]
fn a_run_starts_at_copy_and_a_goal_starts_at_copy_goal() {
    let dir = common::temp_folder("goal-line");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    fs::create_dir_all(dir.join(".codeumbrella/roles")).unwrap();
    let sheet = format!("start: copy\ngoal: copy_goal\n{STEPS}");
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    assert_eq!(first_step(&dir, "run"), "copy");
    assert_eq!(first_step(&dir, "goal"), "copy_goal");
}
