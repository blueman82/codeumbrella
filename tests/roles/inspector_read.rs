//! Tests of the read limit of the Claude inspector. They read the settings
//! file as data, and they start the real command with a simulated `claude`.
//! No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The default settings file of the Claude inspector.
fn defaults() -> Value {
    let rel = "roles/inspector.claude.json";
    let found = fs::read_to_string(root().join(rel)).expect(rel);
    serde_json::from_str(&found).expect(rel)
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

/// The folders and files that hold keys of the person.
const KEYS: [&str; 5] = [
    "~/.ssh",
    "~/.config/gh",
    "~/.netrc",
    "~/.git-credentials",
    "~/Library/Keychains",
];

#[test]
fn the_claude_inspector_reads_only_in_the_project() {
    let file = defaults();
    // One entry: no tool reads a folder that is not in the project.
    let allow = list(&file["permissions"]["allow"]);
    assert_eq!(allow, ["Read(/{project}/**)"]);
    // The walls stay.
    let deny = list(&file["permissions"]["deny"]);
    for rule in ["Bash", "Edit", "Write", "WebFetch", "WebSearch"] {
        assert!(deny.contains(&rule), "{rule}: {deny:?}");
    }
    for key in KEYS {
        let folder = deny.contains(&format!("Read({key}/**)").as_str());
        let file = deny.contains(&format!("Read({key})").as_str());
        assert!(folder || file, "{key}: {deny:?}");
    }
    assert_eq!(file["disableAllHooks"], true);
}

// ---------------------------------------------------------------------
// A run with a simulated `claude`
// ---------------------------------------------------------------------

/// A new empty folder. The path is the full one, as the computer gives it.
fn folder() -> common::TempDir {
    common::temp_folder("insp-read")
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// The real command, with the simulated tool first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let bin = dir.join("bin").display().to_string();
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{old}"));
    command.output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The simulated `claude`. `BIN` is its folder. It keeps the settings of
/// the inspector in `inspect.settings`, and those of each other step in
/// `step.settings`. Then it prints the file `<name>.reply`.
const CLAUDE: &str = r#"case "$(cat)" in
*'the step "inspect"'*) n=inspect ;;
*) n=step ;;
esac
p=""
for a in "$@"; do
  [ "$p" != "--settings" ] || printf '%s' "$a" > "BIN/$n.settings"
  p="$a"
done
cat "BIN/$n.reply""#;

/// A sheet with the `inspector` line: copy, then one worker.
const SHEET: &str = r"start: copy
inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 200}
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: builder
    provider: claude
    model: m
    effort: low
";

/// A new project with the factory files, the sheet and the simulated tool.
fn project() -> common::TempDir {
    let dir = folder();
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let bin = dir.join("bin").display().to_string();
    let script = CLAUDE.replace("BIN", &bin);
    let path = dir.join("bin/claude");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
    dir
}

/// Writes a file into the folder `bin` of the project.
fn put(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join("bin").join(name), content).unwrap();
}

/// A result line of `claude` with this summary and a cost of 0.25 dollars.
fn reply(summary: &str) -> String {
    let out = json!({"ok": true, "summary": summary});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": out,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

/// A result line of `claude` with an error and a cost of 0.25 dollars.
const ERROR: &str = concat!(
    r#"{"type":"result","is_error":true,"#,
    r#""result":"ENOTFOUND api","total_cost_usd":0.25}"#,
    "\n",
);

/// A summary of the inspector with the result "For the person".
const PERSON: &str = concat!(
    "For the person: the disk of the computer is full.\n",
    "Cause: computer: no free space.\n",
    "Proof: the err file has ENOSPC.",
);

/// The words of `run` with no check of the free disk space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

#[test]
fn a_run_gives_the_inspector_the_read_entry_with_the_project_path() {
    let dir = project();
    // The step stops the run, so the inspector starts.
    put(&dir, "step.reply", ERROR);
    put(&dir, "inspect.reply", &reply(PERSON));
    let o = cu(&dir, &RUN);
    let path = dir.join("bin/inspect.settings");
    let found = fs::read_to_string(&path);
    let found = found.unwrap_or_else(|e| panic!("{e}:\n{}", out(&o)));
    assert!(!found.contains("{project}"), "{found}");
    let settings: Value = serde_json::from_str(&found).unwrap();
    // The entry has the full path of the project, not of the work copy.
    let entry = format!("Read(/{}/**)", dir.display());
    assert_eq!(settings["permissions"]["allow"], json!([entry]));
}
