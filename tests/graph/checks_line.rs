//! Tests of the sheet line `checks`. It selects where the checks before a
//! merge run. The word `{checks}` of a command gets the value. No AI, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use std::path::PathBuf;

/// A command step and a question that prints the word and then skips itself.
const STEPS: &str = "start: a
steps:
  a: {type: command, run: [[printf, '[%s]', '{checks}', end]], next: b}
  b: {type: person, skip_if: [[printf, '[%s]', '{checks}', end]]}
";

/// These sheets have no worker step.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("a worker started for {}", job.step)
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Does a run of `STEPS` with this line. Gives what the two steps printed.
fn printed(line: &str) -> [String; 2] {
    let graph = Graph::parse(&format!("{line}{STEPS}")).unwrap();
    graph.check(&roles()).unwrap();
    let dir = common::temp_folder("checks-line");
    let mut run = Run::start(dir.join("run-1"), "a task", &graph).unwrap();
    run.go(&graph, &roles(), &NoWorker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    ["a", "b"].map(|s| run.state.results[s].summary.clone())
}

#[test]
fn the_word_checks_gets_the_value_of_the_line() {
    for (line, want) in [
        ("checks: local\n", "[local][end]"),
        ("checks: github\n", "[github][end]"),
        ("", "[github][end]"),
    ] {
        assert_eq!(printed(line), [want, want], "{line}");
    }
}

#[test]
fn a_different_value_is_an_error_that_names_the_values() {
    let result = Graph::parse(&format!("checks: cloud\n{STEPS}"));
    let error = format!("{:#}", result.expect_err("a good sheet"));
    for word in ["cloud", "github", "local"] {
        assert!(error.contains(word), "no {word}: {error}");
    }
}

#[test]
fn an_empty_value_and_a_list_are_errors() {
    // The line itself is known, so the error is about the value.
    Graph::parse(&format!("checks: local\n{STEPS}")).unwrap();
    for value in ["''", "LOCAL", "[local]", "true"] {
        let result = Graph::parse(&format!("checks: {value}\n{STEPS}"));
        assert!(result.is_err(), "a good sheet with {value}");
    }
}
