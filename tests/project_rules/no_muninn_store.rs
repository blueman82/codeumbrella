//! Tests that keep the store of `muninn` of the person out of the tests.
//! The step `recall` of the default sheet runs `muninn`. So a test that
//! starts a run with the default sheet uses a simulated `muninn`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The name of this file from the folder `tests`.
const OWN: &str = "project_rules/no_muninn_store.rs";

/// The text that starts the command in a test file.
const START: &str = "CARGO_BIN_EXE_codeumbrella";

/// The texts that give a project the default sheet.
const DEFAULT: [&str; 3] = ["\"init\"", "graph.example.yaml", "default_sheet("];

/// The words that start a run, or a step of a run.
const RUNS: [&str; 4] = ["\"run\"", "\"answer\"", "\"resume\"", "\"--next\""];

/// The call of the shared helper.
const HELPER: &str = "simulated_muninn(";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

/// Each `.rs` file in `tests` and in its folders. A row has the path from
/// `tests` and the text.
fn test_files() -> Vec<(String, String)> {
    let top = root().join("tests");
    let mut found = Vec::new();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        let entries = fs::read_dir(&next).expect("read a folder");
        for entry in entries {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path.strip_prefix(&top).expect("in tests");
                let name = rel.to_string_lossy().into_owned();
                found.push((name, read(&path)));
            }
        }
    }
    found.sort();
    found
}

/// True if a test file starts a run of the command with the default sheet.
fn runs_default_sheet(text: &str) -> bool {
    let default = DEFAULT.iter().any(|d| text.contains(*d));
    let runs = RUNS.iter().any(|r| text.contains(*r));
    text.contains(START) && default && runs
}

/// True if a line of code, not a comment, calls the shared helper.
fn calls_helper(text: &str) -> bool {
    let code = |l: &&str| !l.trim_start().starts_with("//");
    text.lines().filter(code).any(|l| l.contains(HELPER))
}

#[test]
fn a_call_of_the_helper_in_a_comment_does_not_count() {
    let call = "    common::simulated_muninn(&bin);";
    assert!(calls_helper(call), "{call}");
    let comment = "    // common::simulated_muninn(&bin);";
    assert!(!calls_helper(comment), "{comment}");
    let doc = "/// Calls simulated_muninn(&bin).";
    assert!(!calls_helper(doc), "{doc}");
}

#[test]
fn the_simulated_muninn_gives_a_search_page_with_no_hit() {
    let dir = common::temp_folder("muninn");
    common::simulated_muninn(&dir);
    let tool = dir.join("muninn");
    let out = Command::new(&tool).args(["search", "a b"]).output();
    let out = out.expect("start the simulated muninn");
    assert!(out.status.success(), "{out:?}");
    let page: Value = serde_json::from_slice(&out.stdout).expect("JSON");
    for list in ["hits", "tool_output_hits", "knowledge"] {
        let items = page[list].as_array();
        assert!(items.is_some_and(Vec::is_empty), "{list}: {page}");
    }
    assert_eq!(page["has_more"], Value::Bool(false), "{page}");
    let open = Command::new(&tool).args(["open", "r-a"]).output();
    let open = open.expect("start the simulated muninn");
    assert!(!open.status.success(), "{open:?}");
    assert!(open.stdout.is_empty(), "{open:?}");
}

#[test]
fn the_check_finds_a_test_file_that_runs_the_default_sheet() {
    let start = format!("env!(\"{START}\")");
    let file = format!("{start}\n&[\"init\"]\n&[\"run\", \"a task\"]");
    assert!(runs_default_sheet(&file), "{file}");
    let resume = format!("{start}\ngraph.example.yaml\n&[\"resume\"]");
    assert!(runs_default_sheet(&resume), "{resume}");
    let shared = format!("{start}\ncommon::default_sheet()\n&[\"resume\"]");
    assert!(runs_default_sheet(&shared), "{shared}");
    let no_run = format!("{start}\n&[\"init\"]\n&[\"status\"]");
    assert!(!runs_default_sheet(&no_run), "{no_run}");
    let no_start = "&[\"init\"]\n&[\"run\", \"a task\"]";
    assert!(!runs_default_sheet(no_start), "{no_start}");
}

/// This test reads the text of the test files.
#[test]
fn each_test_file_that_runs_the_default_sheet_has_a_simulated_muninn() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name != OWN && runs_default_sheet(&text) && !calls_helper(&text) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "files with no {HELPER}");
}
