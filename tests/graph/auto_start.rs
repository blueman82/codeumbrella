//! Tests of the line `auto_start` of a sheet. It turns the automatic start
//! on and gives the maximum of runs. The block `ask_person` is here too. It
//! tells which questions the person gets. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::graph::{Graph, SheetMerge, merge_sheet};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// A sheet with one step and no line `auto_start`.
const STEPS: &str = "start: only
steps:
  only: {type: command, run: [['true']]}
";

/// The block `ask_person` of the default sheet.
const ASK: &str = "ask_person: {look_at_tests: true, approval: true}\n";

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

// ---------------------------------------------------------------------
// The block `ask_person`
// ---------------------------------------------------------------------

/// With the default sheet, the person gets each of the two questions.
#[test]
fn the_default_sheet_has_the_block_with_its_two_values() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(root.join("graph.example.yaml")).unwrap();
    let sheet: Value = yaml_serde::from_str(&text).unwrap();
    let want = json!({"look_at_tests": true, "approval": true});
    assert_eq!(sheet["ask_person"], want);
}

#[test]
fn a_bad_value_or_name_in_ask_person_is_an_error() {
    // The block itself is known, so each error is about its contents.
    for good in ["{}", "{approval: false}", "{look_at_tests: false}"] {
        load(&format!("ask_person: {good}\n{STEPS}")).expect(good);
    }
    let bad = [
        ("{approval: maybe}", "approval"),
        ("{look_at_tests: 1}", "look_at_tests"),
        ("{look_at_tasks: false}", "look_at_tasks"),
    ];
    for (line, word) in bad {
        let result = load(&format!("ask_person: {line}\n{STEPS}"));
        let error = format!("{:#}", result.expect_err(line));
        assert!(error.contains("ask_person"), "{line}: {error}");
        assert!(error.contains(word), "{line}: {error}");
    }
}

/// Merges three sheets, each with its block before the same steps.
fn merged(base: &str, mine: &str, new: &str) -> SheetMerge {
    let dir = common::temp_folder("ask-person");
    let [base, mine, new] = [base, mine, new].map(|b| format!("{b}{STEPS}"));
    merge_sheet(&dir.join("merge"), &base, &mine, &new).expect("merge")
}

/// The person wrote the block before the default sheet had it.
#[test]
fn an_update_keeps_the_settings_of_the_project() {
    let own = [
        "ask_person: {look_at_tests: false, approval: true}\n",
        "ask_person: {look_at_tests: true, approval: false}\n",
        "ask_person: {look_at_tests: false, approval: false}\n",
    ];
    for mine in own {
        for base in ["", ASK] {
            let done = merged(base, mine, ASK);
            assert!(done.text.contains(mine), "{}", done.text);
            assert!(!done.keep_before, "{:?}", done.report);
        }
    }
}

/// The report tells about the new block. A block that the person removed
/// stays away.
#[test]
fn an_update_adds_the_block_one_time_only() {
    let done = merged("", "", ASK);
    assert!(done.text.contains(ASK), "{}", done.text);
    let want = "New setting: ask_person, with the default value.";
    let found = done.report.iter().any(|l| l == want);
    assert!(found, "{:?}", done.report);
    let changed = "ask_person: {look_at_tests: true, approval: false}\n";
    for new in [ASK, changed] {
        let done = merged(ASK, "", new);
        assert!(!done.text.contains("ask_person"), "{}", done.text);
    }
}
