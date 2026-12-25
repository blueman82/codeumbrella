//! Tests of the line `exit_codes` in the default sheet. No worker.

#![deny(clippy::let_underscore_must_use)]

use codeumbrella::graph::Graph;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The default sheet.
fn sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

#[test]
fn the_default_sheet_checks_the_exit_codes_of_the_three_checker_steps() {
    let graph = sheet();
    let steps = graph.steps.iter().filter(|(_, s)| s.exit_codes);
    let names: Vec<String> = steps.map(|(n, _)| n.clone()).collect();
    let want = ["check_limit", "check_tests", "test_before"];
    assert_eq!(names, want, "{names:?}");
}

/// A bad `check_tests` gets its second try through `repair`: one try of
/// `repair`, one builder run and all checkers again.
#[test]
fn a_bad_check_tests_goes_to_repair_with_the_fan_check() {
    let graph = sheet();
    let check = graph.step("check").unwrap();
    assert!(check.fan.iter().any(|s| s == "check_tests"));
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    let part = graph.step("check_tests").unwrap();
    assert_eq!(part.on_bad, None);
    assert_eq!(part.max_tries, None);
}
