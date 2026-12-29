//! Tests of the block `conductor` of a sheet. With it, the goal path goes on
//! after the queue. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::fs;
use std::path::PathBuf;

/// The lines of a sheet after the block.
const STEPS: &str = "start: only
goal: list
steps:
  only: {type: command, run: [['true']]}
  list: {type: command, run: [['true']], next: fill}
  fill: {type: command, run: [['true']]}
  trial: {type: command, run: [['true']], next: work}
  work: {type: runs, next: last}
  last: {type: command, run: [['true']]}
";

/// A good block.
const GOOD: &str = "{max_runs: 2, after: fill, next: trial, again: last}";

/// Loads a sheet with this text.
fn load(text: &str) -> Result<Graph> {
    let dir = common::temp_folder("conductor-sheet");
    let path = dir.join("graph.yaml");
    fs::write(&path, text).unwrap();
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    Graph::load(&path, &roles)
}

/// The error of a sheet with this text.
fn error(text: &str) -> String {
    let result = load(text);
    format!("{:#}", result.expect_err(text))
}

fn with(block: &str) -> String {
    format!("conductor: {block}\n{STEPS}")
}

/// The sheet with the good block loads. So the error of a changed sheet comes
/// only from its change.
fn good_block_loads() {
    let graph = load(&with(GOOD)).unwrap();
    assert_eq!(graph.goal.as_deref(), Some("list"));
}

#[test]
fn the_block_gives_the_next_step_to_the_step_that_fills_the_queue() {
    let graph = load(&with(GOOD)).unwrap();
    let next = graph.step("fill").unwrap().next.as_deref();
    assert_eq!(next, Some("trial"));
}

#[test]
fn with_no_block_the_goal_ends_at_the_queue() {
    let graph = load(STEPS).unwrap();
    let next = graph.step("fill").unwrap().next.as_deref();
    assert_eq!(next, None);
}

#[test]
fn the_error_of_a_bad_block_names_its_field() {
    good_block_loads();
    // Each case changes one text of the good block.
    let bad = [
        ("max_runs: 2, ", "", "max_runs"),
        ("max_runs: 2", "max_runs: 0", "max_runs"),
        ("max_runs: 2", "max_runs: -1", "max_runs"),
        ("after: fill, ", "", "after"),
        ("next: trial, ", "", "next"),
        (", again: last", "", "again"),
        ("after: fill", "after: gone", "gone"),
        ("next: trial", "next: gone", "gone"),
        ("again: last", "again: gone", "gone"),
        // This step has its own line `next`.
        ("after: fill", "after: list", "after"),
        // The goal does not come to this step.
        ("after: fill", "after: only", "after"),
        // No step of the type `runs` comes after this one.
        ("next: trial", "next: last", "runs"),
        // These steps do not come after the step of the type `runs`.
        ("again: last", "again: trial", "again"),
        ("again: last", "again: work", "again"),
        ("again: last", "again: last, more: 1", "more"),
    ];
    for (from, to, word) in bad {
        let block = GOOD.replace(from, to);
        assert_ne!(block, GOOD, "{from}");
        let error = error(&with(&block));
        assert!(error.contains("conductor"), "{block}: {error}");
        assert!(error.contains(word), "{block}: {error}");
    }
}

#[test]
fn a_block_needs_a_line_goal() {
    good_block_loads();
    let text = with(GOOD).replace("goal: list\n", "");
    let error = error(&text);
    assert!(error.contains("conductor"), "{error}");
    assert!(error.contains("goal"), "{error}");
}

#[test]
fn the_path_of_a_goal_has_one_step_of_the_type_runs() {
    good_block_loads();
    let last = "last: {type: command, run: [['true']]}";
    let text = with(GOOD).replace(last, "last: {type: runs}");
    let error = error(&text);
    assert!(error.contains("runs"), "{error}");
}

/// The supervisor does such a step, so a line for a worker or a command is an
/// error.
#[test]
fn a_step_of_the_type_runs_has_no_line_of_a_different_type() {
    good_block_loads();
    let lines = [
        "role: planner",
        "run: [['true']]",
        "fan: [only]",
        "provider: claude",
        "skip_if: [['true']]",
        "one_at_a_time: true",
    ];
    for line in lines {
        let new = format!("work: {{type: runs, {line}, next: last}}");
        let text = with(GOOD).replace("work: {type: runs, next: last}", &new);
        let error = error(&text);
        assert!(error.contains("work"), "{line}: {error}");
    }
}
