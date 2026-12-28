//! Tests of the step line `error_is_bad` in a sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// The line of these tests.
const LINE: &str = ", error_is_bad: true";

/// The start of each worker step.
const WORKER: &str = "role: reviewer, provider: claude, model: m, effort: low";

/// Reads the sheet `text` and checks it.
fn load(text: &str) -> Result<()> {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(text)?;
    graph.check(&roles)
}

/// A sheet with the step `a` of these lines, and a step `b` for `on_bad`.
fn sheet(lines: &str) -> String {
    format!(
        "start: a\nsteps:\n  a: {{{lines}}}\n  b: {{type: command, run: [[true]], max_tries: 2}}\n"
    )
}

/// The sheet check accepts the step only with no `error_is_bad`.
fn refused(lines: &str) {
    load(&sheet(lines)).expect("a good sheet with no error_is_bad");
    let text = sheet(&format!("{lines}{LINE}"));
    let error = load(&text).expect_err(&text);
    let error = format!("{error:#}");
    let want = "step a: only a worker step with on_bad has error_is_bad";
    assert!(error.contains(want), "{error}");
}

#[test]
fn a_worker_step_with_on_bad_can_have_error_is_bad() {
    let lines = format!("{WORKER}, on_bad: b{LINE}");
    load(&sheet(&lines)).expect("a good sheet");
}

#[test]
fn error_is_bad_false_is_good_on_each_step() {
    let command = "type: command, run: [[true]], error_is_bad: false";
    load(&sheet(command)).expect("a good command step");
    let worker = format!("{WORKER}, error_is_bad: false");
    load(&sheet(&worker)).expect("a good worker step");
}

#[test]
fn error_is_bad_on_a_worker_step_with_no_on_bad_is_an_error() {
    refused(WORKER);
}

#[test]
fn error_is_bad_on_a_command_step_is_an_error() {
    refused("type: command, run: [[true]], on_bad: b");
}

#[test]
fn error_is_bad_on_a_person_step_is_an_error() {
    refused("type: person, on_bad: b");
}
