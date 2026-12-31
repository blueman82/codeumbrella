//! The limit of lines of the rules file of each folder. The test counts
//! lines and looks for no words (D106). No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

/// The folders with their own rules file.
const FOLDERS: [&str; 5] = ["src", "tests", "scripts", "roles", "monitoring"];

/// The limit of lines of each rules file. The person set it.
const LIMIT: usize = 60;

#[test]
fn each_folder_has_a_rules_file_in_the_limit() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for folder in FOLDERS {
        let path = root.join(folder).join("AGENTS.md");
        let read = fs::read_to_string(&path);
        let text = read.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let lines = text.lines().count();
        assert!(lines <= LIMIT, "{folder}: {lines} lines");
    }
}
