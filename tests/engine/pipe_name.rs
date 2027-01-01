//! Tests of a control or direction character in the name of a paper file. The
//! error of `answer` must not give it to the terminal. They start the built
//! command with a simulated `claude`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// A sheet: copy, a worker with the paper `spec`, the question `ask`.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
    next: ask
  ask:
    type: person
";

/// A simulated `claude`. It writes one file into its paper.
const CLAUDE: &str = r#"#!/bin/sh
mkdir -p ../papers/spec
echo 'a spec' > ../papers/spec/spec.md
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

/// A name with ESC, U+009B and a line end.
const RAW: &str = "a\u{1b}[31mb\u{9b}2Jc\nd";

/// The name `RAW` with one space for each control character.
const SHOWN: &str = "a [31mb 2Jc d";

/// Each character that changes the direction or the line of a text.
const TURNS: &str = concat!(
    "\u{61c}\u{200e}\u{200f}\u{2028}\u{2029}\u{202a}\u{202b}",
    "\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}",
);

/// Characters next to those of `TURNS`. Each one stays.
const NEAR: &str = "\u{61b}\u{200d}\u{2010}\u{2027}\u{202f}\u{206a}";

/// Runs git with no settings of the computer.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let status = command.status().expect("start git");
    assert!(status.success(), "git {args:?}: {status}");
}

/// The built command, with the simulated tools first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    let path = env::var("PATH").expect("PATH");
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// A new project with the sheet and the simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("pipe-name");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("make the folder bin");
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "claude", CLAUDE);
    let init = cu(&dir, &["init"]);
    assert!(init.status.success(), "{}", all(&init));
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, SHEET).expect("write the sheet");
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "x"];
    git(&dir, &commit);
    dir
}

/// The notebook of the run in the folder `run`.
fn state(run: &Path) -> Value {
    let text = fs::read(run.join("state.json")).expect("read the notebook");
    serde_json::from_slice(&text).expect("a notebook")
}

/// Starts a run that waits and has a fingerprint of the paper `spec`. Gives
/// the run folder.
fn waiting(dir: &Path) -> PathBuf {
    let o = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    let text = all(&o);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    let run = dir.join(".codeumbrella/runs").join(id.trim());
    let state = state(&run);
    assert_eq!(state["status"], "Waiting", "{state}");
    assert!(state["prints"]["spec"].is_u64(), "{state}");
    run
}

/// Makes a named pipe with no writer.
fn pipe(path: &Path) {
    let status = Command::new("mkfifo").arg(path).status();
    assert!(status.expect("start mkfifo").success(), "mkfifo");
}

/// Answers yes to the question of the run.
fn answer(dir: &Path, run: &Path) -> Output {
    let id = run.file_name().expect("a run folder").to_string_lossy();
    cu(dir, &["answer", &id, "ask", "yes"])
}

/// The answer gave the error `start` with the full path of `name` in the
/// paper. The output has no control character, and the run waits.
#[track_caller]
fn refused(run: &Path, o: &Output, start: &str, name: &str) {
    let text = all(o);
    assert_eq!(o.status.code(), Some(1), "{text:?}");
    let path = run.join("papers/spec").join(name);
    let want = format!("{start} {}", path.display());
    assert!(text.contains(&want), "no {want:?} in {text:?}");
    let bad = |c: char| c.is_control() && c != '\n';
    assert!(!text.contains(bad), "{text:?}");
    let state = state(run);
    assert_eq!(state["status"], "Waiting", "{state}");
}

#[test]
fn the_error_for_a_pipe_has_no_control_character_of_its_name() {
    let dir = project();
    let run = waiting(&dir);
    pipe(&run.join("papers/spec").join(RAW));
    let o = answer(&dir, &run);
    refused(&run, &o, "not a usual file:", SHOWN);
}

#[test]
fn the_error_for_a_pipe_has_no_direction_character_of_its_name() {
    let dir = project();
    let run = waiting(&dir);
    let name = format!("a{TURNS}b{NEAR}c");
    pipe(&run.join("papers/spec").join(name));
    let o = answer(&dir, &run);
    let spaces = " ".repeat(TURNS.chars().count());
    let shown = format!("a{spaces}b{NEAR}c");
    refused(&run, &o, "not a usual file:", &shown);
}

/// The path has more than 300 characters.
#[test]
fn the_error_for_a_pipe_keeps_a_long_path_in_full() {
    let dir = project();
    let run = waiting(&dir);
    let folder = "y".repeat(200);
    let name = "p".repeat(100);
    let deep = run.join("papers/spec").join(&folder);
    fs::create_dir(&deep).expect("make a folder");
    pipe(&deep.join(format!("{RAW}{name}")));
    let o = answer(&dir, &run);
    let shown = format!("{folder}/{SHOWN}{name}");
    refused(&run, &o, "not a usual file:", &shown);
}

/// The command cannot open a folder with no rights.
#[test]
fn the_error_for_a_closed_folder_has_no_control_character_of_its_name() {
    let dir = project();
    let run = waiting(&dir);
    let closed = run.join("papers/spec").join(RAW);
    fs::create_dir(&closed).expect("make a folder");
    let mode = fs::Permissions::from_mode;
    fs::set_permissions(&closed, mode(0o000)).expect("close the folder");
    let o = answer(&dir, &run);
    // The test can remove its folder only after this.
    fs::set_permissions(&closed, mode(0o755)).expect("open the folder");
    refused(&run, &o, "there is no paper folder", SHOWN);
}
