//! Tests of the step line `one_at_a_time` in a sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// Reads a sheet with the step `a` of these lines, and checks it.
fn load(lines: &str) -> Result<()> {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let text = format!("start: a\nsteps:\n  a: {{{lines}, one_at_a_time: true}}\n");
    let graph: Graph = yaml_serde::from_str(&text)?;
    graph.check(&roles)
}

#[test]
fn a_worker_step_and_a_command_step_can_have_one_at_a_time() {
    for lines in [
        "role: checker, provider: claude, model: m, effort: low",
        "type: command, run: [['true']]",
    ] {
        load(lines).expect(lines);
    }
}

#[test]
fn a_different_step_cannot_have_one_at_a_time() {
    let error = load("type: person").expect_err("a person step");
    let error = format!("{error:#}");
    let want = "step a: only a worker step and a command step have one_at_a_time";
    assert!(error.contains(want), "{error}");
}
