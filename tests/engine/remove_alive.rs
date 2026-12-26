//! Tests of `engine::remove_alive`, the one function that removes the
//! heartbeat file `alive` of a run folder. `Lock`, `status` and `stop`
//! use it. Two tests read the source in `src`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::{Lock, remove_alive};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The id of a run folder that a test writes by hand.
const RUN_ID: &str = "run-1796000000-0009";

/// A new empty folder, with the full path that the computer gives back.
fn folder() -> common::TempDir {
    common::temp_folder("remove-alive")
}

/// Makes `alive` a folder with a file, so no `remove_file` can remove it.
fn fixed_alive(run: &Path) -> PathBuf {
    let alive = run.join("alive");
    fs::create_dir(&alive).unwrap();
    fs::write(alive.join("x"), "1").unwrap();
    alive
}

/// Writes a run folder with the status `status` in the project `dir`.
fn write_run(dir: &Path, status: &str) -> PathBuf {
    let run = dir.join(".codeumbrella/runs").join(RUN_ID);
    fs::create_dir_all(&run).unwrap();
    let value = json!({
        "task": "a task",
        "status": status,
        "at": "build",
        "note": "",
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null
    });
    let text = serde_json::to_string_pretty(&value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

/// The number of a command that ended. The test waits for its end.
fn dead_number() -> String {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id().to_string()
}

/// Runs the built command with `args` in `dir`, with a simulated `ps` first
/// on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    common::simulated_ps(&tools);
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{old}", tools.display()));
    command.output().expect("start codeumbrella")
}

/// The lines of stderr that tell that `alive` stays.
fn told(o: &Output, alive: &Path) -> Vec<String> {
    let start = format!("cannot remove the file {}: ", alive.display());
    let text = String::from_utf8_lossy(&o.stderr);
    let lines = text.lines().filter(|l| l.starts_with(&start));
    lines.map(str::to_owned).collect()
}

/// The full error line for `alive`. The test makes the same error, so
/// the text of the error is the one of this computer.
fn expected(alive: &Path) -> String {
    let e = fs::remove_file(alive).expect_err("alive went");
    let line = format!("cannot remove the file {}: {e}", alive.display());
    let start = format!("cannot remove the file {}: ", alive.display());
    assert!(line.len() > start.len(), "no text of the error");
    line
}

/// Checks that stderr has the full error line for `alive` once.
fn told_once(o: &Output, alive: &Path) {
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(told(o, alive), vec![expected(alive)], "{err}");
}

/// Checks that stdout has the line `Status:   Stopped`.
fn shows_stopped(o: &Output) {
    let out = String::from_utf8_lossy(&o.stdout);
    let found = out.lines().any(|l| l.trim() == "Status:   Stopped");
    assert!(found, "{out}");
}

/// The text of the file `name` in `src`.
fn source(name: &str) -> String {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fs::read_to_string(src.join(name)).unwrap()
}

/// The block from the first `head` in `text` to its closing brace.
fn block<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text.find(head).unwrap_or_else(|| panic!("no {head}"));
    let rest = &text[start..];
    let mut depth = 0;
    for (i, c) in rest.char_indices() {
        if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return &rest[..=i];
            }
        }
    }
    rest
}

/// Tells if a line names the file `alive` with the constant or a string.
fn names_alive(line: &str) -> bool {
    line.contains("ALIVE") || line.contains("\"alive\"")
}

/// This test reads the text of the code. A change of layout can break it.
#[test]
fn the_lock_has_no_copy_of_the_removal() {
    let engine = source("engine.rs");
    let drop = block(&engine, "impl Drop for Lock");
    assert!(drop.contains("remove_alive("), "{drop}");
    assert!(!drop.lines().any(names_alive), "{drop}");
    let parent = "if let Some(dir) = self.0.parent()";
    assert!(drop.contains(parent), "{drop}");
    assert!(!drop.contains("unwrap"), "{drop}");
}

/// This test reads the text of the code. A change of layout can break it.
#[test]
fn only_remove_alive_removes_alive_in_src() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = 0;
    for entry in fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let mut text = fs::read_to_string(&path).unwrap();
        if text.contains("fn remove_alive(") {
            found += 1;
            let own = block(&text, "fn remove_alive(").to_owned();
            text = text.replace(&own, "");
        }
        for line in text.lines() {
            let removes = line.contains("remove_file") || line.contains("remove(");
            let bad = names_alive(line) && removes;
            assert!(!bad, "{}: {line}", path.display());
        }
    }
    assert_eq!(found, 1, "fn remove_alive must be in one file");
}

/// The name of the variable that gives the child test its folder.
const CHILD_DIR: &str = "CU_REMOVE_ALIVE_DIR";

/// Calls `remove_alive` only in a child of `stderr_of_remove_alive`.
/// `print_line` writes to the real stderr, so the child shows it.
#[test]
fn remove_alive_child() {
    if let Some(dir) = env::var_os(CHILD_DIR) {
        remove_alive(Path::new(&dir));
    }
}

/// Runs `remove_alive` on `dir` in a child process. Gives its output.
fn stderr_of_remove_alive(dir: &Path) -> Output {
    let me = env::current_exe().unwrap();
    let mut command = Command::new(me);
    command.args(["remove_alive::remove_alive_child", "--exact", "--nocapture"]);
    command.env(CHILD_DIR, dir);
    let o = command.output().expect("start the child test");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    o
}

/// The number of lines of the child that start like the error line.
fn error_lines(o: &Output) -> usize {
    let text = String::from_utf8_lossy(&o.stderr);
    let lines = text.lines();
    lines
        .filter(|l| l.starts_with("cannot remove the file"))
        .count()
}

#[test]
fn remove_alive_with_no_file_prints_nothing() {
    let dir = folder();
    let o = stderr_of_remove_alive(&dir);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(error_lines(&o), 0, "{err}");
}

#[test]
fn remove_alive_with_no_folder_prints_nothing() {
    let top = folder();
    let dir = top.join("gone");
    let o = stderr_of_remove_alive(&dir);
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(error_lines(&o), 0, "{err}");
}

#[test]
fn remove_alive_prints_one_line_on_a_different_error() {
    let dir = folder();
    let alive = fixed_alive(&dir);
    let o = stderr_of_remove_alive(&dir);
    let err = String::from_utf8_lossy(&o.stderr);
    told_once(&o, &alive);
    assert_eq!(error_lines(&o), 1, "{err}");
}

#[test]
fn remove_alive_removes_only_the_link() {
    let dir = folder();
    let target = dir.join("target");
    fs::write(&target, "1").unwrap();
    let alive = dir.join("alive");
    std::os::unix::fs::symlink(&target, &alive).unwrap();
    let o = stderr_of_remove_alive(&dir);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(fs::symlink_metadata(&alive).is_err(), "the link stays");
    assert_eq!(fs::read_to_string(&target).unwrap(), "1");
    assert_eq!(error_lines(&o), 0, "{err}");
}

#[test]
fn remove_alive_removes_the_file() {
    let dir = folder();
    fs::write(dir.join("alive"), "1").unwrap();
    fs::write(dir.join("other"), "1").unwrap();
    remove_alive(&dir);
    assert!(!dir.join("alive").exists(), "alive stays");
    assert!(dir.join("other").exists(), "a different file went");
}

#[test]
fn remove_alive_with_no_file_changes_nothing() {
    let dir = folder();
    remove_alive(&dir);
    assert!(dir.exists());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn remove_alive_with_no_folder_does_not_panic() {
    let top = folder();
    let dir = top.join("gone");
    remove_alive(&dir);
    assert!(!dir.exists());
}

#[test]
fn remove_alive_goes_on_when_alive_cannot_be_removed() {
    let dir = folder();
    let alive = fixed_alive(&dir);
    remove_alive(&dir);
    assert!(alive.join("x").exists());
}

#[test]
fn the_end_of_the_lock_removes_alive_with_remove_alive() {
    let dir = folder();
    let lock = Lock::take(&dir).unwrap();
    fs::write(dir.join("alive"), "1").unwrap();
    drop(lock);
    assert!(!dir.join("lock").exists(), "lock stays");
    assert!(!dir.join("alive").exists(), "alive stays");
}

#[test]
fn the_lock_goes_when_alive_cannot_be_removed() {
    let dir = folder();
    let lock = Lock::take(&dir).unwrap();
    let alive = fixed_alive(&dir);
    drop(lock);
    assert!(!dir.join("lock").exists(), "lock stays");
    assert!(alive.join("x").exists());
}

#[test]
fn stop_tells_once_that_alive_cannot_be_removed() {
    let dir = folder();
    let run = write_run(&dir, "Running");
    let alive = fixed_alive(&run);
    let o = cu(&dir, &["stop", RUN_ID]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    told_once(&o, &alive);
    shows_stopped(&o);
}

/// The number in `lock` is a command that ended. `kill -0` tells that it
/// is dead, so this path calls no `ps`. It works in a sandbox.

#[test]
fn a_repair_tells_once_that_alive_cannot_be_removed() {
    let dir = folder();
    let run = write_run(&dir, "Running");
    fs::write(run.join("lock"), dead_number()).unwrap();
    let alive = fixed_alive(&run);
    let o = cu(&dir, &["status", RUN_ID]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    told_once(&o, &alive);
    shows_stopped(&o);
    assert!(!run.join("lock").exists(), "lock stays");
}

#[test]
fn stop_removes_alive_and_prints_no_error() {
    let dir = folder();
    let run = write_run(&dir, "Running");
    let alive = run.join("alive");
    fs::write(&alive, "1").unwrap();
    let o = cu(&dir, &["stop", RUN_ID]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(!alive.exists(), "alive stays");
    assert!(told(&o, &alive).is_empty(), "{err}");
}

#[test]
fn stop_with_no_alive_prints_no_error() {
    let dir = folder();
    let run = write_run(&dir, "Running");
    let o = cu(&dir, &["stop", RUN_ID]);
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{err}");
    assert!(!err.contains("cannot remove the file"), "{err}");
    assert!(!run.join("alive").exists());
}

/// Writes the script `name` into the folder `bin` of `dir`.
fn script(dir: &Path, name: &str, text: &str) {
    let path = dir.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{text}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// The command of the step changes its record into a folder with a file.
/// So the supervisor cannot remove that record at the end.
#[test]
fn a_record_that_cannot_be_removed_prints_one_line_and_the_step_goes_on() {
    let dir = folder();
    assert!(cu(&dir, &["init"]).status.success());
    let git = ["-c", "init.defaultBranch=main", "init", "--quiet"];
    let made = Command::new("git").args(git).current_dir(&*dir).status();
    assert!(made.unwrap().success());
    let sheet = "start: one\nsteps:\n  one:\n    type: command\n    run: [[bin/check]]\n";
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    script(&dir, "ps", "echo 'Mon Jan  1 00:00:00 2024'");
    let check = r#"cd .codeumbrella/runs/*/ || exit 1
for i in $(seq 100); do
    if test -s "worker.$$"; then break; fi
    sleep .05
done
rm "worker.$$" && mkdir "worker.$$" && touch "worker.$$/x""#;
    script(&dir, "check", check);
    let o = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let err = String::from_utf8_lossy(&o.stderr);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("Status:   Done"), "{text}{err}");
    assert_eq!(error_lines(&o), 1, "{err}");
    assert!(err.contains("/worker."), "{err}");
}
