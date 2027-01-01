//! Tests of the lock on the open run folder in `answer`, `resume`, `stop`
//! and the repair. The lock refuses a second command. It must go at the end
//! of its command, also if `ps` cannot start. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::SystemTime;
use std::{env, fs};

/// The count of the same commands, one after the other. Before the code, the
/// lock stays only after some of them.
const ROUNDS: usize = 100;

/// The count of the missing folders on the `PATH`. The computer tries to
/// start `ps` in each of them.
const FOLDERS: usize = 40;

/// A question and then a worker step. `LINES` gets the lines of the worker.
const SHEET: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    next: ask
  ask:
    type: person
    next: build
  build:
    role: builder
    LINES
"#;

/// The good lines of the worker step.
const GOOD: &str = "provider: claude\n    model: opus\n    effort: high";

/// The error for a worker step with no lines. It comes after the lock.
const NAMED: &str = "step build: add `provider:`, `model:`, `effort:`";

/// The error of the repair and of `stop` with no `ps`. It comes after the lock.
const NO_PS: &str = "cannot inspect processes with ps";

/// The built command with this `PATH`.
fn cu(dir: &Path, path: &str, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("PATH", path);
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.output().expect("start codeumbrella")
}

/// The `PATH` of the computer, with the folder `bin` of the test first.
fn usual(dir: &Path) -> String {
    let path = env::var("PATH").expect("PATH");
    format!("{}:{path}", dir.join("bin").display())
}

/// A `PATH` with only missing folders, so `ps` cannot start.
fn no_tools(dir: &Path) -> String {
    let none = |n: usize| dir.join(format!("none-{n}")).display().to_string();
    (0..FOLDERS).map(none).collect::<Vec<_>>().join(":")
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

fn says(o: &Output, want: &str) {
    let text = all(o);
    assert!(text.contains(want), "no {want:?} in:\n{text}");
}

/// Writes `SHEET` with these lines of the worker step.
fn sheet(dir: &Path, lines: &str) {
    let text = SHEET.replace("LINES", lines);
    let path = dir.join(".codeumbrella/graph.yaml");
    fs::write(path, text).expect("write the sheet");
}

/// A project after `init`, with a simulated `muninn`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("main-folder-lock");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("make the folder bin");
    common::simulated_muninn(&bin);
    let o = cu(&dir, &usual(&dir), &["init"]);
    assert!(o.status.success(), "{}", all(&o));
    dir
}

/// Starts a run that waits at the question `ask`. Gives the run id.
fn waiting(dir: &Path) -> String {
    sheet(dir, GOOD);
    let words = ["--min-free-gb", "0", "run", "a task"];
    let o = cu(dir, &usual(dir), &words);
    says(&o, "Status:   Waiting");
    let text = all(&o);
    let line = text.lines().find_map(|l| l.strip_prefix("Run:"));
    line.unwrap_or_else(|| panic!("{text}")).trim().to_owned()
}

/// The bytes of the notebook and of the events of a run.
fn record(folder: &Path) -> Vec<Vec<u8>> {
    let read = |name| fs::read(folder.join(name)).expect("read a run file");
    ["state.json", "events.jsonl"].map(read).to_vec()
}

/// Changes a run into the run of a dead command. It says Running, and it has
/// a notebook from 1970, no `lock` and a worker record. That record needs `ps`.
fn dead(folder: &Path) {
    let path = folder.join("state.json");
    let text = fs::read(&path).expect("read the notebook");
    let mut state: Value = serde_json::from_slice(&text).expect("a notebook");
    state["status"] = Value::from("Running");
    let text = state.to_string();
    fs::write(&path, text).expect("write the notebook");
    let file = fs::File::options().write(true).open(&path);
    let file = file.expect("open the notebook");
    let old = SystemTime::UNIX_EPOCH;
    file.set_modified(old).expect("set the old time");
    let record = folder.join("worker.999999");
    let stamp = "Mon Jan  1 00:00:00 2024\n";
    fs::write(record, stamp).expect("write the record");
}

/// Runs the same command on the run `id` again and again, with no `ps`. Each
/// one gets the lock and then gives the error `want`. The test tries the
/// lock directly after each command, before a next command can start.
fn each_command_ends_with_no_lock(dir: &Path, id: &str, args: &[&str], want: &str) {
    let folder = dir.join(".codeumbrella/runs").join(id);
    let path = no_tools(dir);
    for round in 1..=ROUNDS {
        let o = cu(dir, &path, args);
        let next = fs::File::open(&folder).expect("open the run folder");
        let got = next.try_lock();
        assert!(got.is_ok(), "round {round}: the lock stays: {got:?}");
        next.unlock().expect("unlock the run folder");
        let text = all(&o);
        assert!(text.contains(want), "round {round}: {text}");
    }
}

/// Runs the same command again and again on the run of a dead command.
fn a_dead_run_keeps_no_lock(command: &str) {
    let dir = project();
    let id = waiting(&dir);
    dead(&dir.join(".codeumbrella/runs").join(&id));
    each_command_ends_with_no_lock(&dir, &id, &[command, &id], NO_PS);
}

/// This test is good before the code. It shows that the lock stays.
#[test]
fn a_held_lock_of_the_run_folder_refuses_each_command() {
    let dir = project();
    let id = waiting(&dir);
    let path = usual(&dir);
    let folder = dir.join(".codeumbrella/runs").join(&id);
    let held = fs::File::open(&folder).expect("open the run folder");
    held.try_lock().expect("lock the run folder");
    let kept = record(&folder);
    let commands: [&[&str]; 3] = [
        &["answer", &id, "ask", "no"],
        &["resume", &id],
        &["stop", &id],
    ];
    for args in commands {
        let o = cu(&dir, &path, args);
        assert!(!o.status.success(), "{args:?}: {}", all(&o));
        says(&o, "another command works on ");
        assert_eq!(record(&folder), kept, "{args:?}: {}", all(&o));
    }
    // A child of a different test can have a copy of the open folder. So
    // the test unlocks the folder and does not only close it.
    held.unlock().expect("unlock the run folder");
    let o = cu(&dir, &path, &["stop", &id]);
    says(&o, "Status:   Stopped");
}

/// This test is not always bad before the code, because the time of the
/// computer sets its result there. After the code it must always be good.
#[test]
fn a_ps_that_cannot_start_keeps_no_lock_after_the_command() {
    let dir = project();
    let id = waiting(&dir);
    let path = no_tools(&dir);
    sheet(&dir, "");
    each_command_ends_with_no_lock(&dir, &id, &["answer", &id, "ask", "no"], NAMED);
    let o = cu(&dir, &path, &["stop", &id]);
    says(&o, "Status:   Stopped");
    // `stop` removed the folder, and `resume` needs it.
    fs::create_dir(dir.join(".codeumbrella/runs").join(&id).join("work")).unwrap();
    each_command_ends_with_no_lock(&dir, &id, &["resume", &id], NAMED);
    sheet(&dir, GOOD);
    let o = cu(&dir, &path, &["resume", &id]);
    says(&o, "Status:   Waiting");
}

/// `status` starts the repair. As the test before, this test is not always
/// bad before the code.
#[test]
fn a_repair_that_cannot_start_ps_keeps_no_lock() {
    a_dead_run_keeps_no_lock("status");
}

/// As the test before, for `stop`.
#[test]
fn a_stop_that_cannot_start_ps_keeps_no_lock() {
    a_dead_run_keeps_no_lock("stop");
}

/// A simulated `kill`. It makes the file `kill.saw` next to it, and then it
/// waits for the file `kill.go`. Then it tells that the command is dead.
const KILL_WAITS: &str = r#"#!/bin/sh
: > "$0.saw"
n=0
while ! test -f "$0.go" && test "$n" -lt 2400; do
    sleep 0.05
    n=$((n + 1))
done
echo "kill: 1: No such process" >&2
exit 1
"#;

/// `clean` comes after the first look of `resume` and before its locks. So
/// `resume` looks again with the locks.
#[test]
fn a_resume_does_not_continue_a_run_that_clean_closed_at_that_time() {
    let dir = project();
    let id = waiting(&dir);
    let folder = dir.join(".codeumbrella/runs").join(&id);
    let path = usual(&dir);
    let o = cu(&dir, &path, &["answer", &id, "ask", "no"]);
    says(&o, "Status:   Stopped");
    let mut gone = Command::new("true").spawn().expect("start true");
    gone.wait().expect("wait for true");
    fs::write(folder.join("lock.dead"), gone.id().to_string()).expect("write lock.dead");
    let bin = dir.join("bin");
    common::put_tool(&bin, "kill", KILL_WAITS);
    let held = fs::File::open(&folder).expect("open the run folder");
    held.try_lock().expect("lock the run folder");

    let mut resume = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    resume.args(["resume", &id]).current_dir(&*dir);
    resume.env("PATH", &path).env("HOME", dir.join("home"));
    resume.env("XDG_CONFIG_HOME", dir.join("config"));
    resume.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = resume.spawn().expect("start resume");
    let saw = bin.join("kill.saw");
    common::wait_for(common::SILENCE, "the lock", || 0, || saw.exists());
    says(&cu(&dir, &path, &["clean", &id]), "Removes:");
    let before = record(&folder);
    held.unlock().expect("unlock the run folder");
    fs::write(bin.join("kill.go"), "").expect("let kill end");

    let o = common::finish(child);
    says(
        &o,
        "cannot continue, because a cleanup removed its folders.",
    );
    assert_eq!(o.status.code(), Some(1), "{}", all(&o));
    assert!(record(&folder) == before, "resume changed the run");
}
