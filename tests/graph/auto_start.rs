//! Tests of the line `auto_start` of a sheet. It turns the automatic start
//! on and gives the maximum of runs. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::graph::Graph;
use std::fs;
use std::path::PathBuf;

/// A sheet with one step and no line `auto_start`.
const STEPS: &str = "start: only
steps:
  only: {type: command, run: [['true']]}
";

/// Loads a sheet with this text.
fn load(text: &str) -> Result<Graph> {
    let dir = common::temp_folder("auto-start-sheet");
    let path = dir.join("graph.yaml");
    fs::write(&path, text).unwrap();
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    Graph::load(&path, &roles)
}

/// The maximum of runs in the sheet `graph`.
fn maximum(graph: &Graph) -> Option<u32> {
    graph.auto_start.as_ref().map(|a| a.max_runs)
}

#[test]
fn the_line_gives_the_maximum_of_runs() {
    for max in [1, 3] {
        let text = format!("auto_start: {{max_runs: {max}}}\n{STEPS}");
        let graph = load(&text).unwrap();
        assert_eq!(maximum(&graph), Some(max));
    }
}

#[test]
fn with_no_line_the_automatic_start_is_off() {
    assert_eq!(maximum(&load(STEPS).unwrap()), None);
}

#[test]
fn the_default_sheet_has_the_automatic_start_off() {
    assert_eq!(maximum(&common::default_sheet()), None);
}

#[test]
fn the_error_of_a_bad_line_names_its_field() {
    let bad = [
        ("{max_runs: 0}", "max_runs"),
        ("{max_runs: -1}", "max_runs"),
        ("{}", "max_runs"),
        ("{max_runs: 2, more: 1}", "more"),
    ];
    for (line, word) in bad {
        let result = load(&format!("auto_start: {line}\n{STEPS}"));
        let error = format!("{:#}", result.expect_err(line));
        assert!(error.contains("auto_start"), "{line}: {error}");
        assert!(error.contains(word), "{line}: {error}");
    }
}
