//! Tests of the step line `exit_codes` in a sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// A worker step with the check.
const WORKER: &str = r"start: w
steps:
  w: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// A worker step with no line `exit_codes`.
const PLAIN: &str = r"start: w
steps:
  w: {role: checker, provider: claude, model: m, effort: low}
";

/// A fan with a part with the check.
const PART: &str = r"start: f
steps:
  f: {type: fan, fan: [w, v]}
  w: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
  v: {role: reviewer, provider: claude, model: m, effort: low}
";

/// A command step with the check.
const COMMAND: &str = r"start: c
steps:
  c: {type: command, run: [[true]], exit_codes: true}
";

/// A person step with the check.
const PERSON: &str = r"start: p
steps:
  p: {type: person, exit_codes: true}
";

/// A fan step with the check.
const FAN: &str = r"start: f
steps:
  f: {type: fan, fan: [w], exit_codes: true}
  w: {role: checker, provider: claude, model: m, effort: low}
";

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Reads the sheet `text` and checks it.
fn load(text: &str) -> Result<Graph> {
    let graph: Graph = yaml_serde::from_str(text)?;
    graph.check(&roles())?;
    Ok(graph)
}

/// Checks that the sheet `text` gives an error with `step` and `exit_codes`.
fn refused(text: &str, step: &str) {
    let Err(error) = load(text) else {
        panic!("the sheet loads: {text}");
    };
    let error = format!("{error:#}");
    assert!(error.contains(&format!("step {step}")), "{error}");
    assert!(error.contains("exit_codes"), "{error}");
}

#[test]
fn a_worker_step_can_have_exit_codes() {
    let graph = load(WORKER).expect("a good sheet");
    assert!(graph.step("w").expect("the step w").exit_codes);
}

#[test]
fn a_step_with_no_line_has_no_exit_codes() {
    let graph = load(PLAIN).expect("a good sheet");
    assert!(!graph.step("w").expect("the step w").exit_codes);
}

#[test]
fn a_part_of_a_fan_can_have_exit_codes() {
    let graph = load(PART).expect("a good sheet");
    assert!(graph.step("w").expect("the step w").exit_codes);
    assert!(!graph.step("v").expect("the step v").exit_codes);
}

#[test]
fn exit_codes_on_a_command_step_is_an_error() {
    refused(COMMAND, "c");
}

#[test]
fn exit_codes_on_a_person_step_is_an_error() {
    refused(PERSON, "p");
}

#[test]
fn exit_codes_on_a_fan_step_is_an_error() {
    refused(FAN, "f");
}

#[test]
fn exit_codes_false_on_a_command_step_is_no_error() {
    let text = COMMAND.replace("exit_codes: true", "exit_codes: false");
    let graph = load(&text).expect("a good sheet");
    assert!(!graph.step("c").expect("the step c").exit_codes);
}
