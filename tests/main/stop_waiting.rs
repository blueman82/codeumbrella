//! Tests of `codeumbrella stop` on a run with the status Waiting. They
//! start the real command with a simulated `claude`. No worker, no network.
//! No test here uses `ps`, so each test works in a sandbox.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The person step where the run of each test waits.
const QUESTION: &str = "look_at_tests";

/// A simulated `claude` with a good result.
const CLAUDE: &str = r#"echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A sheet: copy, a worker, the question.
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
    next: look_at_tests
  look_at_tests:
    type: person
";

/// The tools that look for a command or end one.
const PROCESS_TOOLS: [&str; 3] = ["ps", "pgrep", "pkill"];

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

/// Runs git with no settings of the computer.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    let status = command.status().expect("start git");
    assert!(status.success(), "git {args:?}: {status}");
}

/// Writes a simulated tool into the folder `bin` of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let path = dir.join("bin").join(name);
    let body = format!("#!/bin/sh\n{script}\n");
    fs::write(&path, body).expect("write a tool");
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).expect("chmod a tool");
}

/// The real command, with the simulated tools first on the `PATH`. The
/// folders `home` and `config` of the project keep the files of the
/// person out of the test.
fn command(dir: &Path, args: &[&str]) -> Command {
    let bin = dir.join("bin");
    common::simulated_muninn(&bin);
    let path = env::var("PATH").expect("PATH");
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

fn says(o: &Output, needle: &str) {
    let all = out(o);
    assert!(all.contains(needle), "no {needle:?} in {all}");
}

/// A new project with the factory files, the sheet and a simulated `claude`.
fn setup() -> common::TempDir {
    let dir = common::temp_folder("stop-waiting");
    for name in ["bin", "home", "config"] {
        fs::create_dir_all(dir.join(name)).expect("make a folder");
    }
    let init = cu(&dir, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    tool(&dir, "claude", CLAUDE);
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(&sheet, SHEET).expect("write the sheet");
    dir
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// The notebook `state.json` of the run.
fn notebook(dir: &Path, id: &str) -> Value {
    let text = read(&run_dir(dir, id).join("state.json"));
    match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(e) => panic!("{text}: {e}"),
    }
}

/// One line of `events.jsonl`.
fn event(line: &str) -> Value {
    match serde_json::from_str(line) {
        Ok(value) => value,
        Err(e) => panic!("{line}: {e}"),
    }
}

/// The lines of `events.jsonl` of the run.
fn events(dir: &Path, id: &str) -> Vec<Value> {
    let text = read(&run_dir(dir, id).join("events.jsonl"));
    text.lines().map(event).collect()
}

/// The name of the event of each line.
fn kinds(lines: &[Value]) -> Vec<String> {
    let kind = |l: &Value| l["event"].as_str().unwrap_or_default().to_owned();
    lines.iter().map(kind).collect()
}

/// The names of all files in a folder, with their sizes.
fn listing(folder: &Path) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("read the run folder") {
        let entry = entry.expect("read an entry");
        let size = entry.metadata().expect("read the metadata").len();
        let name = entry.file_name().to_string_lossy().into_owned();
        found.push((name, size));
    }
    found.sort();
    found
}

/// Starts a run that waits at the question. Gives the id of the run.
fn waiting(dir: &Path) -> String {
    let run = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    says(&run, "Status:   Waiting");
    let all = out(&run);
    let found = all.lines().find_map(|l| l.strip_prefix("Run:      "));
    let Some(id) = found else {
        panic!("no line Run: in {all}");
    };
    let id = id.to_owned();
    let value = notebook(dir, &id);
    assert_eq!(value["at"], QUESTION, "{value}");
    id
}

/// The note of a stop at the question.
fn note() -> String {
    format!("A person stopped the run at the question {QUESTION}.")
}

/// `after` is `before` with one more line: the event `stopped`.
fn stopped_once(before: &[Value], after: &[Value]) {
    let last = kinds(before).pop();
    assert_eq!(last.as_deref(), Some("asked"), "{before:?}");
    assert_eq!(after.len(), before.len() + 1, "{after:?}");
    assert_eq!(&after[..before.len()], before, "{after:?}");
    let line = &after[before.len()];
    assert_eq!(line["event"], "stopped", "{line}");
    assert_eq!(line["step"], QUESTION, "{line}");
    assert_eq!(line["why"], "person_stop", "{line}");
}

#[test]
fn stop_on_a_waiting_run_writes_stopped_and_the_event() {
    let dir = setup();
    let id = waiting(&dir);
    let before = events(&dir, &id);
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    let value = notebook(&dir, &id);
    assert_eq!(value["status"], "Stopped", "{value}");
    assert_eq!(value["note"], note(), "{value}");
    assert_eq!(value["at"], QUESTION, "{value}");
    stopped_once(&before, &events(&dir, &id));
    says(&stop, "Status:   Stopped");
    says(&stop, &format!("Note:     {}", note()));
    let folder = run_dir(&dir, &id);
    assert!(!folder.join("lock").exists(), "the lock stays");
    assert!(!folder.join("alive").exists(), "the file alive stays");
}

#[test]
fn stop_on_a_waiting_run_with_no_work_copy_stops_it() {
    let dir = setup();
    let id = waiting(&dir);
    let work = run_dir(&dir, &id).join("work");
    assert!(work.is_dir(), "no work copy at {}", work.display());
    fs::remove_dir_all(&work).expect("remove the work copy");
    let before = events(&dir, &id);
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    let value = notebook(&dir, &id);
    assert_eq!(value["status"], "Stopped", "{value}");
    assert_eq!(value["note"], note(), "{value}");
    stopped_once(&before, &events(&dir, &id));
}

#[test]
fn stop_on_a_waiting_run_starts_no_process_tool() {
    let dir = setup();
    let id = waiting(&dir);
    for name in PROCESS_TOOLS {
        let mark = dir.join("bin").join(format!("{name}.called"));
        let script = format!("touch '{}'\nexit 1", mark.display());
        tool(&dir, name, &script);
    }
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    for name in PROCESS_TOOLS {
        let mark = dir.join("bin").join(format!("{name}.called"));
        assert!(!mark.exists(), "stop ran {name}: {}", out(&stop));
    }
    let value = notebook(&dir, &id);
    assert_eq!(value["status"], "Stopped", "{value}");
}

/// The refusal of a stop of a Waiting run with a file `lock`.
fn lock_refusal(id: &str) -> String {
    let again = format!("then run codeumbrella stop {id} again.");
    format!("another command works on the run {id}. Wait until it ends, {again}")
}

#[test]
fn stop_on_a_waiting_run_with_a_lock_changes_nothing() {
    let dir = setup();
    let id = waiting(&dir);
    let folder = run_dir(&dir, &id);
    let lock = folder.join("lock");
    let number = std::process::id().to_string();
    fs::write(&lock, &number).expect("write the lock");
    let state_file = folder.join("state.json");
    let events_file = folder.join("events.jsonl");
    let state = read(&state_file);
    let lines = read(&events_file);
    let files = listing(&folder);
    let stop = cu(&dir, &["stop", &id]);
    assert!(!stop.status.success(), "{}", out(&stop));
    says(&stop, &lock_refusal(&id));
    // No text of the error of `Lock::take`.
    let all = out(&stop);
    assert!(!all.contains("remove the file"), "{all}");
    let take = "a different command works on this run";
    assert!(!all.contains(take), "{all}");
    assert_eq!(read(&lock), number, "the lock changed");
    assert_eq!(read(&state_file), state, "state.json changed");
    assert_eq!(read(&events_file), lines, "events.jsonl changed");
    assert_eq!(listing(&folder), files, "the run folder changed");
}

/// The names in a folder, with no sizes.
fn names(folder: &Path) -> Vec<String> {
    listing(folder).into_iter().map(|(name, _)| name).collect()
}

/// A stop with a bad run id gives the error, exit 1, and writes nothing.
fn refuses_id(dir: &Path, id: &str, bad: &str) {
    let home = dir.join(".codeumbrella");
    let folder = run_dir(dir, id);
    let state = read(&folder.join("state.json"));
    let lines = read(&folder.join("events.jsonl"));
    let (top, files) = (names(&home), listing(&folder));
    let stop = cu(dir, &["stop", bad]);
    assert_eq!(stop.status.code(), Some(1), "{}", out(&stop));
    says(&stop, &format!("{bad} is not a run id"));
    for name in ["state.json", "events.jsonl", "lock"] {
        let file = home.join(name);
        assert!(!file.exists(), "stop wrote {}", file.display());
    }
    assert_eq!(names(&home), top, ".codeumbrella changed");
    let state_now = read(&folder.join("state.json"));
    assert_eq!(state_now, state, "state.json changed");
    let events_now = read(&folder.join("events.jsonl"));
    assert_eq!(events_now, lines, "events.jsonl changed");
    assert_eq!(listing(&folder), files, "the run folder changed");
}

#[test]
fn stop_with_the_id_dot_dot_gives_an_error_and_changes_nothing() {
    let dir = setup();
    let id = waiting(&dir);
    refuses_id(&dir, &id, "..");
}

#[test]
fn stop_with_a_full_path_gives_an_error_and_changes_nothing() {
    let dir = setup();
    let id = waiting(&dir);
    let path = run_dir(&dir, &id).display().to_string();
    refuses_id(&dir, &id, &path);
    let value = notebook(&dir, &id);
    assert_eq!(value["status"], "Waiting", "{value}");
}

#[test]
fn clean_after_stop_of_a_waiting_run_removes_its_copies() {
    let dir = setup();
    let id = waiting(&dir);
    let folder = run_dir(&dir, &id);
    let copies = [folder.join("work"), folder.join("clean")];
    fs::create_dir_all(&copies[1]).expect("make the clean copy");
    fs::write(copies[1].join("a.txt"), "a").expect("write a file");
    let refused = cu(&dir, &["clean", &id]);
    assert!(!refused.status.success(), "{}", out(&refused));
    for copy in &copies {
        assert!(copy.is_dir(), "no folder {}", copy.display());
    }
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    let clean = cu(&dir, &["clean", &id]);
    assert!(clean.status.success(), "{}", out(&clean));
    says(&clean, "Freed:");
    for copy in &copies {
        assert!(!copy.exists(), "{} stays", copy.display());
    }
    let last = kinds(&events(&dir, &id)).pop();
    assert_eq!(last.as_deref(), Some("closed"), "{}", out(&clean));
    let value = notebook(&dir, &id);
    assert_eq!(value["status"], "Stopped", "{value}");
}

#[test]
fn answer_after_stop_of_a_waiting_run_gives_an_error() {
    let dir = setup();
    let id = waiting(&dir);
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    let state_file = run_dir(&dir, &id).join("state.json");
    let state = read(&state_file);
    let answer = cu(&dir, &["answer", &id, QUESTION, "yes"]);
    assert!(!answer.status.success(), "{}", out(&answer));
    assert_eq!(read(&state_file), state, "state.json changed");
    let names = kinds(&events(&dir, &id));
    let answered = names.iter().any(|n| n == "answered");
    assert!(!answered, "{names:?}");
}
