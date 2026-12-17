//! Tests of the scratch folder: the attacker writes only in a scratch folder in
//! the temp folder. No AI runs here.

#![deny(clippy::let_underscore_must_use)]

use serde_json::Value;
use std::fs;
use std::path::PathBuf;

const ENTRY: &str = "\":tmpdir\"=\"write\"";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

#[test]
fn the_codex_attacker_can_write_only_in_the_temp_folder() {
    let codex = text("roles/attacker.codex.txt");
    assert!(codex.contains(ENTRY), "{codex}");
    assert_eq!(codex.matches("\"write\"").count(), 1, "{codex}");
    assert!(codex.starts_with("{extends=\":read-only\""), "{codex}");
    assert!(!codex.contains("danger"), "{codex}");
    // The old locks stay.
    assert!(codex.contains("\".codeumbrella\"=\"read\""), "{codex}");
    for key in [
        ".ssh",
        ".config/gh",
        ".netrc",
        ".git-credentials",
        "Library/Keychains",
    ] {
        let lock = format!("\"{{home}}/{key}\"=\"deny\"");
        assert!(codex.contains(&lock), "{lock}");
    }
}

#[test]
fn no_other_codex_role_gets_the_temp_folder_entry() {
    for role in ["safety", "reviewer", "security", "planner"] {
        let file = text(&format!("roles/{role}.codex.txt"));
        assert!(!file.contains(":tmpdir"), "{role}");
    }
}

#[test]
fn the_claude_attacker_is_the_same_as_the_claude_safety_checker() {
    assert_eq!(
        json("roles/attacker.claude.json"),
        json("roles/safety.claude.json")
    );
}

fn first_version(page: &str) -> String {
    let line = page.lines().find(|l| l.contains("\"version\"")).unwrap();
    line.split('"').nth(3).unwrap().to_owned()
}

#[test]
fn the_four_version_files_agree() {
    let toml = text("Cargo.toml");
    let line = toml.lines().find(|l| l.starts_with("version")).unwrap();
    let version = line.split('"').nth(1).unwrap().to_owned();
    let lock = text("Cargo.lock");
    let mut lines = lock.lines().skip_while(|l| *l != "name = \"codeumbrella\"");
    lines.next().expect("the package is in Cargo.lock");
    let in_lock = lines.next().unwrap().split('"').nth(1).unwrap().to_owned();
    assert_eq!(in_lock, version);
    for rel in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"] {
        assert_eq!(first_version(&text(rel)), version, "{rel}");
    }
}
