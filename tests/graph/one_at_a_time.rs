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
fn only_a_worker_step_has_one_at_a_time() {
    load("role: checker, provider: claude, model: m, effort: low").expect("a good sheet");
    for lines in ["type: command, run: [[true]]", "type: person"] {
        let error = format!("{:#}", load(lines).expect_err(lines));
        let want = "step a: only a worker step has one_at_a_time";
        assert!(error.contains(want), "{lines}: {error}");
    }
}
