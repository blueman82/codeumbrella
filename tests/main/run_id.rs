//! Tests of the run id with four digits, of `status` on an id of the
//! form of before. They start the
//! built command with a simulated `claude`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

/// A simulated `claude` that gives a good result.
const CLAUDE: &str = r#"true
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A sheet: copy, then one worker step.
const WORKER: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
"#;

/// A sheet with one command step and no worker.
const TRUE_SHEET: &str = r"start: a
steps:
  a:
    type: command
    run: [[true]]
";

/// A notebook as a version before this one wrote it.
const NOTEBOOK: &str = r#"{
  "task": "a task",
  "status": "Done",
  "at": "build",
  "note": "",
  "answer": null,
  "tries": {},
  "results": {},
  "prints": {},
  "last": null
}"#;

/// A new empty folder with a folder `bin`. It gives the full path.
fn folder(name: &str) -> common::TempDir {
    let dir = common::temp_folder(&format!("runid-{name}"));
    fs::create_dir_all(dir.join("bin")).unwrap();
    dir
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

/// The built command, with the folder `bin` first on the `PATH`.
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

fn says(o: &Output, needle: &str) {
    assert!(out(o).contains(needle), "{}", out(o));
}

/// The run id of the line `Run:` of the output.
fn id(o: &Output) -> String {
    let all = out(o);
    let line = all.lines().find(|l| l.starts_with("Run:      "));
    let line = line.unwrap_or_else(|| panic!("no line Run: {all}"));
    line["Run:      ".len()..].to_owned()
}

/// A new project with the factory files, a sheet and one commit.
fn project(name: &str, sheet: &str) -> common::TempDir {
    let dir = folder(name);
    let init = cu(&dir, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    let sheet_file = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet_file, sheet).unwrap();
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    dir
}

/// Writes a simulated tool into the folder `bin` of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let path = dir.join("bin").join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
}

/// The seconds and the four digits of an id `run-<seconds>-<digits>`.
/// It fails for an id with a different shape.
fn parts(id: &str) -> (u64, String) {
    let rest = id.strip_prefix("run-");
    let rest = rest.unwrap_or_else(|| panic!("no run-: {id}"));
    let split = rest.split_once('-');
    let (seconds, digits) = split.unwrap_or_else(|| panic!("{id}"));
    let all_digits = |t: &str| t.chars().all(|c| c.is_ascii_digit());
    assert!(all_digits(seconds), "{id}");
    assert_eq!(digits.len(), 4, "{id}");
    assert!(all_digits(digits), "{id}");
    (seconds.parse().unwrap(), digits.to_owned())
}

/// The Unix seconds of this moment.
fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap().as_secs()
}

// The id of `run`.

#[test]
fn run_with_a_simulated_claude_gives_an_id_with_four_digits() {
    let dir = project("claude", WORKER);
    tool(&dir, "claude", CLAUDE);
    let before = now();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let after = now();
    assert!(run.status.success(), "{}", out(&run));
    says(&run, "Status:   Done");
    let id = id(&run);
    let (seconds, _) = parts(&id);
    assert!((before..=after).contains(&seconds), "{id}");
    let run_folder = dir.join(".codeumbrella/runs").join(&id);
    assert!(run_folder.join("state.json").is_file(), "{id}");
}

/// One run in a project. The barrier starts it at the same moment as
/// the run of the other thread.
fn run_at(dir: &Path, start: &std::sync::Barrier) -> String {
    start.wait();
    let run = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    says(&run, "Status:   Done");
    id(&run)
}

#[test]
fn two_runs_in_two_folders_at_one_moment_get_different_ids() {
    // The four digits come from the clock and the process number. Two
    // runs can get the same four digits by chance. The test permits 2
    // pairs of 20 with the same id, so it is not bad by chance.
    let mut same = 0;
    for _ in 0..20 {
        let alpha = project("alpha", TRUE_SHEET);
        let beta = project("beta", TRUE_SHEET);
        let start = std::sync::Barrier::new(2);
        let (first, second) = thread::scope(|s| {
            let left = s.spawn(|| run_at(&alpha, &start));
            let right = s.spawn(|| run_at(&beta, &start));
            (left.join().unwrap(), right.join().unwrap())
        });
        parts(&first);
        parts(&second);
        if first == second {
            same += 1;
        }
    }
    assert!(same <= 2, "{same} pairs of 20 got the same id");
}

// `status` on a run folder that the test writes by hand. There is no
// `lock` file, so the repair does nothing.

/// Writes a run folder with this id by hand, and runs `status` on it.
fn status_of(id: &str) -> Output {
    let dir = folder("status");
    let run = dir.join(".codeumbrella/runs").join(id);
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("state.json"), NOTEBOOK).unwrap();
    let o = cu(&dir, &["status", id]);
    assert!(o.status.success(), "{}", out(&o));
    o
}

#[test]
fn status_works_on_a_run_folder_with_an_id_of_the_form_of_before() {
    let o = status_of("run-1795090396");
    says(&o, "Run:      run-1795090396\n");
    says(&o, "Status:   Done\n");
}

#[test]
fn status_works_on_a_run_folder_with_an_id_with_four_digits() {
    let o = status_of("run-1795095322-0417");
    says(&o, "Run:      run-1795095322-0417\n");
    says(&o, "Status:   Done\n");
}
