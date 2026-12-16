//! Tests of the rules for plain words. They read the default sheet, and
//! they start the built command `init`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::Graph;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

/// The four roles that write text for a person.
const WRITERS: [&str; 4] = ["planner", "writer", "learner", "builder"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    let read = fs::read_to_string(&path);
    let msg = format!("cannot read {}", path.display());
    read.expect(&msg)
}

fn page(role: &str) -> String {
    text(&format!("roles/{role}.md"))
}

/// A new empty folder in the temp folder. It gives the full path.
fn folder() -> common::TempDir {
    common::temp_folder("plainwords")
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

#[test]
fn init_writes_the_pages_with_the_new_rules() {
    let dir = folder();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    let out = command.arg("init").current_dir(&dir).output();
    let out = out.expect("start codeumbrella");
    assert!(out.status.success(), "{out:?}");
    let mut list = WRITERS.to_vec();
    list.push("reviewer");
    for who in list {
        let name = format!("roles/{who}.md");
        let written = dir.join(".codeumbrella").join(&name);
        let msg = format!("cannot read {}", written.display());
        let copy = fs::read_to_string(&written).expect(&msg);
        assert_eq!(copy, page(who), "{name}");
    }
}

// The default sheet.

#[test]
fn check_review_reads_spec_pr_and_lessons() {
    let graph = default_sheet();
    let review = graph.step("check_review").unwrap();
    assert_eq!(review.role.as_deref(), Some("reviewer"));
    assert_eq!(review.reads, ["spec", "pr", "lessons"]);
    let safety = graph.step("check_safety").unwrap();
    assert_eq!(safety.reads, ["spec", "lessons"]);
}
