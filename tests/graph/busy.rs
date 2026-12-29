//! Tests of the block `busy` of a sheet: the limit of the load and the
//! maximum time of the wait. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// The one step of each sheet of these tests.
const STEP: &str = "{role: checker, provider: claude, model: m, effort: low}";

/// Reads a sheet with the line `line` at the top level, and checks it.
fn load(line: &str) -> Result<()> {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let text = format!("{line}\nstart: a\nsteps:\n  a: {STEP}\n");
    let graph: Graph = yaml_serde::from_str(&text)?;
    graph.check(&roles)
}

#[test]
fn a_limit_of_the_load_has_a_maximum_wait() {
    let good = [
        "busy: {max_load: 100, max_wait_minutes: 30}",
        "busy: {max_load: 7.5, max_wait_minutes: 0.05}",
        "busy: {max_load: 0.5, max_wait_minutes: 1440}",
        "busy: {max_load: 9, max_wait_minutes: 9, no_wait: []}",
        "busy: {max_load: 9, max_wait_minutes: 9, no_wait: [a]}",
    ];
    for line in good {
        let result = load(line);
        assert!(result.is_ok(), "{line}: {result:?}");
    }
}

/// This test is good before the work too.
#[test]
fn a_sheet_with_no_limit_of_the_load_stays_good() {
    let result = load("");
    assert!(result.is_ok(), "{result:?}");
}

#[test]
fn the_error_of_a_bad_limit_names_its_line() {
    let bad = [
        ("{max_load: 100}", "max_wait_minutes"),
        ("{max_wait_minutes: 30}", "max_load"),
        ("{max_load: 0, max_wait_minutes: 30}", "max_load"),
        ("{max_load: -1, max_wait_minutes: 30}", "max_load"),
        ("{max_load: .nan, max_wait_minutes: 30}", "max_load"),
        ("{max_load: .inf, max_wait_minutes: 30}", "max_load"),
        ("{max_load: 9, max_wait_minutes: 0}", "max_wait_minutes"),
        ("{max_load: 9, max_wait_minutes: -1}", "max_wait_minutes"),
        ("{max_load: 9, max_wait_minutes: .nan}", "max_wait_minutes"),
        ("{max_load: 9, max_wait_minutes: .inf}", "max_wait_minutes"),
        ("{max_load: 9, max_wait_minutes: 1441}", "max_wait_minutes"),
        ("{max_load: 9, max_wait_minutes: 9, more: 1}", "more"),
    ];
    for (block, name) in bad {
        let result = load(&format!("busy: {block}"));
        let error = format!("{:#}", result.expect_err(block));
        assert!(error.contains(name), "{block}: {error}");
    }
}

/// The first name is a step, and the second one is not.
#[test]
fn a_name_in_no_wait_must_be_a_step() {
    let line = "busy: {max_load: 9, max_wait_minutes: 9, no_wait: [a, gone]}";
    let error = format!("{:#}", load(line).expect_err(line));
    for word in ["no_wait", "gone"] {
        assert!(error.contains(word), "no {word}: {error}");
    }
}
