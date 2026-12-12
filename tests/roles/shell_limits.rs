//! Tests of the time limit and the background of the Claude shell tool.
//! They read the Claude and Codex settings files of the roles as data.
//! No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// The name of the longest time limit of one shell command.
const MAX: &str = "BASH_MAX_TIMEOUT_MS";

/// The name that turns off the background of the shell tool.
const NO_BACKGROUND: &str = "CLAUDE_CODE_DISABLE_BACKGROUND_TASKS";

/// The name of the default time limit. No settings file sets it.
const DEFAULT: &str = "BASH_DEFAULT_TIMEOUT_MS";

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

fn read(path: &Path) -> String {
    let shown = path.display();
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {shown}: {e}"))
}

fn json(path: &Path) -> Value {
    let shown = path.display();
    serde_json::from_str(&read(path)).unwrap_or_else(|e| panic!("{shown} is not JSON: {e}"))
}

/// Each file of `roles/` with a name that ends in `end`, sorted.
fn files(end: &str) -> Vec<PathBuf> {
    let dir = fs::read_dir(roles()).expect("cannot read the folder roles/");
    let mut found = Vec::new();
    for entry in dir {
        let path = entry.expect("an entry of roles/").path();
        let name = path.file_name().expect("a file name");
        if name.to_string_lossy().ends_with(end) {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// The `env` block of each Claude settings file. The values are strings.
fn block() -> Value {
    let mut map = Map::new();
    map.insert(MAX.to_owned(), Value::from("1200000"));
    map.insert(NO_BACKGROUND.to_owned(), Value::from("1"));
    Value::Object(map)
}

#[test]
fn each_claude_settings_file_has_the_env_block_with_the_two_values() {
    let found = files(".claude.json");
    assert_eq!(found.len(), 12, "{found:?}");
    for path in &found {
        let file = json(path);
        assert_eq!(file["env"], block(), "{}", path.display());
    }
}

// This test is good before the code. It keeps point 5 of the spec.
#[test]
fn no_claude_settings_file_sets_the_default_time_limit() {
    let found = files(".claude.json");
    assert!(!found.is_empty(), "no Claude settings files");
    for path in found {
        let text = read(&path);
        assert!(!text.contains(DEFAULT), "{}", path.display());
    }
}

// This test is good before the code. It keeps point 22 of the spec.
#[test]
fn no_codex_settings_file_names_the_claude_values() {
    let found = files(".codex.txt");
    assert!(!found.is_empty(), "no Codex settings files");
    for path in found {
        let text = read(&path);
        for name in [MAX, NO_BACKGROUND, DEFAULT] {
            assert!(!text.contains(name), "{}: {name}", path.display());
        }
    }
}
