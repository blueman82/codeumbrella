//! Tests of the error line for a file `lock` that the end of a command cannot
//! remove. They start the built command. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// A sheet with one command step. `SCRIPT` runs in the run folder.
const SHEET: &str = r#"start: one
steps:
  one: {type: command, run: [[sh, -c, "cd .codeumbrella/runs/$1 && SCRIPT", sh, "{run}"]]}
"#;

/// The start of the error line.
const HEAD: &str = "cannot remove the file ";

/// Runs `name` with `args` in `dir`, with no settings of the computer.
fn start(dir: &Path, name: &str, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(name);
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// Does a run whose step does `script` in the run folder. Gives the output and
/// the path of the file `lock`.
fn run(dir: &Path, script: &str) -> (Output, PathBuf) {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::simulated_ps(&bin);
    fs::create_dir_all(dir.join(".codeumbrella")).unwrap();
    let sheet = SHEET.replace("SCRIPT", script);
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let made = start(dir, "git", &["init", "--quiet"]);
    assert!(made.status.success(), "{made:?}");
    let args = ["--min-free-gb", "0", "run", "a task"];
    let out = start(dir, env!("CARGO_BIN_EXE_codeumbrella"), &args);
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{error}");
    assert!(said.contains("Status:   Done"), "{said}{error}");
    let mut runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    let run = runs.next().expect("a run").unwrap().path();
    (out, run.join("lock"))
}

/// The error lines about a file that stays.
fn lines(out: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&out.stderr);
    let found = text.lines().filter(|l| l.starts_with(HEAD));
    found.map(str::to_owned).collect()
}

/// A folder with a file is at the position of `lock`. So no `remove_file` can
/// remove it. The test makes the same error to get the text of the computer.
#[test]
fn a_lock_that_stays_gives_one_line_with_its_path_and_the_cause() {
    let dir = common::temp_folder("lock-drop");
    let script = "rm lock && mkdir lock && touch lock/x";
    let (out, lock) = run(&dir, script);
    let cause = fs::remove_file(&lock).expect_err("the lock went");
    let want = format!("{HEAD}{}: {cause}", lock.display());
    let all = String::from_utf8_lossy(&out.stderr);
    assert_eq!(lines(&out), [want], "{all}");
}

/// This behaviour is there before the change, and it stays.
#[test]
fn a_lock_that_is_not_there_gives_no_line() {
    let dir = common::temp_folder("lock-drop");
    let (out, lock) = run(&dir, "rm lock");
    let all = String::from_utf8_lossy(&out.stderr);
    assert!(lines(&out).is_empty(), "{all}");
    assert!(!lock.exists(), "a lock came back");
}
