//! Tests of the line `role` of a fan step in a sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// The end of the line of each worker step.
const WORKER: &str = "provider: claude, model: m, effort: low";

/// Reads a sheet with the step `a` of these lines and checks it. The steps
/// `one` and `two` are attackers, and the step `three` is a safety checker.
fn load(lines: &str) -> Result<()> {
    let text = format!(
        "start: a
steps:
  a: {{{lines}}}
  one: {{role: attacker, {WORKER}}}
  two: {{role: attacker, {WORKER}}}
  three: {{role: safety, {WORKER}}}
"
    );
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(&text)?;
    graph.check(&roles)
}

#[test]
fn a_fan_can_have_the_role_that_each_of_its_parts_has() {
    load("type: fan, role: attacker, fan: [one, two]").expect("a good sheet");
}

/// The sheet check accepts the step only with no line `role`.
#[test]
fn a_role_that_is_not_the_role_of_each_part_is_an_error() {
    for (lines, role) in [
        ("type: fan, fan: [one, three]", "attacker"),
        ("type: fan, fan: [three, one]", "attacker"),
        ("type: fan, fan: [one, two]", "safety"),
        ("type: person", "attacker"),
        ("type: command, run: [[true]]", "attacker"),
    ] {
        load(lines).expect("a good sheet with no role");
        let text = format!("{lines}, role: {role}");
        let error = load(&text).expect_err(&text);
        let error = format!("{error:#}");
        assert!(error.contains("step a: "), "{text}: {error}");
    }
}
