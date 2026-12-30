//! Tests of the rules files that Codex reads by itself. A worker can change
//! the files in `work`, so Codex must not load them from there. The tests use
//! a simulated `codex`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// The option that stops the load of the rules files.
const OFF: &str = "project_doc_max_bytes=0";

/// A simulated `codex`. Each start writes its words into its own file.
const CODEX: &str = r#"#!/bin/sh
printf '%s\n' "$@" > "$(dirname "$0")/words.$$"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"d"}' > "$2"
"#;

/// A builder and a checker. Only the builder gets hooks.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: [[touch, '.codeumbrella/runs/{run}/work/file']]
    next: build
  build:
    role: builder
    provider: codex
    model: m-build
    effort: low
    next: check
  check:
    role: checker
    provider: codex
    model: m-check
    effort: low
";

/// Starts the built command with the folder `bin` first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> String {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    let out = common::output(&mut command);
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// The words of each start of the simulated `codex`.
fn starts(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join("bin")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if name.starts_with("words.") {
            found.push(fs::read_to_string(&path).unwrap());
        }
    }
    found
}

#[test]
fn a_codex_worker_loads_no_rules_file_of_the_work_copy() {
    let dir = common::temp_folder("project-docs");
    for name in ["bin", "home"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::put_tool(&dir.join("bin"), "codex", CODEX);
    cu(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let said = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(said.contains("Status:   Done"), "{said}");
    let starts = starts(&dir);
    assert_eq!(starts.len(), 2, "{starts:?}");
    for text in starts {
        let words: Vec<&str> = text.lines().collect();
        let given = words.windows(2).any(|w| w == ["-c", OFF]);
        assert!(given, "no option {OFF}: {text}");
        // A second value can turn the load on again.
        let values = words.iter().filter(|w| w.starts_with("project_doc"));
        assert_eq!(values.count(), 1, "{text}");
    }
}
