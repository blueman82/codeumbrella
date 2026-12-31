//! Tests of the automatic start. With the line `auto_start` in the sheet, the
//! end of a command starts the next queue task or the next goal of the list.
//! They start the built command in a trial project. No worker, no network.
//! The `ps` and the `df` are simulated, so each test works in a sandbox.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, SystemTime};
use std::{env, fs, thread};

const HOME: &str = ".codeumbrella";
const SHEET: &str = ".codeumbrella/graph.yaml";
const QUEUE: &str = ".codeumbrella/queue";
const GOALS: &str = ".codeumbrella/goals";
const RUNS: &str = ".codeumbrella/runs";
const OFF: &str = ".codeumbrella/auto-start.off";
const LOCK: &str = ".codeumbrella/auto-start.lock";
const LOG: &str = ".codeumbrella/auto-start.log";

const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];
const OTHER: [&str; 4] = ["--min-free-gb", "0", "run", "Do other"];
const GOAL_NEXT: [&str; 4] = ["--min-free-gb", "0", "goal", "--next"];

const FIRST: &str = "01-first.txt";
const SECOND: &str = "02-second.txt";
const THIRD: &str = "03-third.txt";

/// A sheet with a person step first, so each new run waits. After a yes, the
/// file `bad` in the project makes the run stop with a fault.
const STEPS: &str = r#"start: look
steps:
  look: {type: person, next: work}
  work: {type: command, run: [[sh, -c, "test ! -f bad"]]}
"#;

/// A sheet with a long first step. The step waits for the file `go` in the
/// project. It also ends with no project folder or after a maximum time.
const SLOW_STEPS: &str = r#"start: slow
steps:
  slow: {type: command, run: [[sh, -c, "for i in $(seq 12000); do test -f go && exit; test -d .codeumbrella || exit 1; sleep 0.1; done; exit 1"]], next: look}
  look: {type: person, next: work}
  work: {type: command, run: [["true"]]}
"#;

/// The same path for a task, and the path of a goal with no task.
const GOAL_STEPS: &str = r#"start: look
goal: list
steps:
  look: {type: person, next: work}
  work: {type: command, run: [["true"]]}
  list: {type: command, run: [[mkdir, -p, ".codeumbrella/runs/{run}/papers/tasks"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [["true"]]}
  trial: {type: command, run: [["true"]], next: tasks}
  tasks: {type: runs, next: try}
  try: {type: command, run: [[sh, -c, "test ! -f bad"]], next: approve_goal}
  approve_goal: {type: person, next: end}
  end: {type: command, run: [["true"]]}
"#;

/// The block that lets a goal do its tasks.
const CONDUCTOR: &str = "conductor: {max_runs: 1, after: fill, next: trial, again: try}\n";

/// Starts a command with its output in the file `$1` and its errors in `$2`.
/// The command and each command that it starts keep the pipe of the test open
/// as number 9.
const KEEP: &str = r#"out=$1 err=$2; shift 2; exec 9>&1 "$@" > "$out" 2> "$err""#;

/// A `ps` that gives the same facts for each live command, and no list of all
/// commands. The sandbox of a worker blocks the usual one.
const LIVE_PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" != -A ] || exit 0
kill -0 "${last#-p}" 2> /dev/null || exit 1
case "$*" in *stat=*) printf 'T ' ;; esac
case "$*" in *lstart=*) printf 'Mon Jan  1 08:00:00 2024 ' ;; esac
case "$*" in *comm=*) printf 'codeumbrella ' ;; esac
echo
"#;

/// The free blocks of a disk with much free space.
const PLENTY: u64 = 900_000_000;

/// The count of the output files of the commands.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// A command, and the sign that it and all commands after it ended.
struct Started {
    child: Child,
    end: Receiver<()>,
    out: PathBuf,
    err: PathBuf,
}

impl Started {
    /// The errors of this command, and then its output.
    fn text(&self) -> String {
        read(&self.err) + &read(&self.out)
    }

    /// Waits for the end of this command only. Tells if it was good.
    fn ends(&mut self) -> bool {
        let child = &mut self.child;
        let mut status = None;
        let ready = || {
            status = child.try_wait().expect("read the command");
            status.is_some()
        };
        common::wait_for(common::SILENCE, "the end", || 0, ready);
        status.is_some_and(|s| s.success())
    }

    /// Waits also for each automatic command that comes after it. Tells if
    /// the first command was good, with its output.
    fn settles(mut self) -> (bool, String) {
        let end = self.end.recv_timeout(common::SILENCE);
        let text = self.text();
        assert!(end.is_ok(), "a command has no end: {text}");
        (self.ends(), text)
    }
}

/// Starts the built command in `dir`, with the simulated tools first. It has
/// its own group.
fn begin(dir: &Path, args: &[&str]) -> Started {
    begin_with(dir, args, Stdio::null())
}

/// Does [`begin`] with this stdin for the command.
fn begin_with(dir: &Path, args: &[&str], stdin: Stdio) -> Started {
    let bin = dir.join("bin");
    let count = COUNT.fetch_add(1, Ordering::SeqCst);
    let out = bin.join(format!("out.{count}"));
    let err = bin.join(format!("err.{count}"));
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", KEEP, "sh"]).arg(&out).arg(&err);
    command.arg(env!("CARGO_BIN_EXE_codeumbrella")).args(args);
    command.current_dir(dir).process_group(0);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.stdin(stdin).stdout(Stdio::piped());
    let mut child = command.spawn().expect("start codeumbrella");
    let mut pipe = child.stdout.take().expect("the pipe");
    let (send, end) = mpsc::channel();
    thread::spawn(move || {
        pipe.read_to_end(&mut Vec::new()).ok();
        send.send(()).ok();
    });
    Started {
        child,
        end,
        out,
        err,
    }
}

/// Starts the command, which must be good. Gives its output after the end of
/// each automatic command.
fn good(dir: &Path, args: &[&str]) -> String {
    let (good, text) = begin(dir, args).settles();
    assert!(good, "{args:?}: {text}");
    text
}

/// Does [`good`], and gives only the stdout of the command.
fn stdout_of(dir: &Path, args: &[&str]) -> String {
    let live = begin(dir, args);
    let out = live.out.clone();
    let (good, text) = live.settles();
    assert!(good, "{args:?}: {text}");
    read(&out)
}

/// Starts the command, which must give an error. Gives its output.
fn refused(dir: &Path, args: &[&str]) -> String {
    let (good, text) = begin(dir, args).settles();
    assert!(!good, "{args:?}: {text}");
    text
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The line that turns the automatic start on.
fn on(max: u32) -> String {
    format!("auto_start: {{max_runs: {max}}}\n")
}

/// Sets the free blocks that the simulated `df` tells.
fn disk(dir: &Path, free: u64) {
    let head = "echo 'Filesystem blocks used left full at'";
    let line = format!("echo 'disk {PLENTY} 99 {free} 1% /'");
    let text = format!("#!/bin/sh\n{head}\n{line}\n");
    common::put_tool(&dir.join("bin"), "df", &text);
}

/// A project after `init`, with this sheet.
fn project(sheet: &str) -> common::TempDir {
    let dir = common::temp_folder("auto-start");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", LIVE_PS);
    disk(&dir, PLENTY);
    good(&dir, &["init"]);
    fs::write(dir.join(SHEET), sheet).unwrap();
    for folder in [QUEUE, GOALS] {
        fs::create_dir_all(dir.join(folder)).unwrap();
    }
    dir
}

/// A project with the maximum `max` and three tasks with different files.
fn three(max: u32) -> common::TempDir {
    let dir = project(&(on(max) + STEPS));
    put_three(&dir);
    dir
}

fn put_three(dir: &Path) {
    put(dir, FIRST, "Files: a.rs");
    put(dir, SECOND, "Files: b.rs");
    put(dir, THIRD, "Files: c.rs");
}

/// Puts the task `name` with one more line into the queue.
fn put(dir: &Path, name: &str, line: &str) {
    let text = format!("Do {name}\n{line}\n");
    fs::write(dir.join(QUEUE).join(name), text).unwrap();
}

/// The file names in a folder of the project, in sequence.
fn names(dir: &Path, folder: &str) -> Vec<String> {
    let found = fs::read_dir(dir.join(folder)).unwrap();
    let name = |e: fs::DirEntry| e.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = found.map(|e| name(e.unwrap())).collect();
    names.sort();
    names
}

fn queued(dir: &Path) -> Vec<String> {
    names(dir, QUEUE)
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = read(&run.join("state.json"));
    serde_json::from_str(&text).expect("a notebook")
}

/// The events of a run, in sequence.
fn events(run: &Path) -> Vec<Value> {
    let text = read(&run.join("events.jsonl"));
    let event = |line: &str| serde_json::from_str(line).expect("an event");
    text.lines().map(event).collect()
}

/// The run has the status `status`.
fn has_status(run: &Path, status: &str) {
    let state = state(run);
    assert_eq!(state["status"], status, "{state}");
}

/// The runs of the task or the goal `name`.
fn runs_of(dir: &Path, name: &str) -> Vec<PathBuf> {
    let first = format!("Do {name}");
    let mut found = Vec::new();
    for run in names(dir, RUNS) {
        let run = dir.join(RUNS).join(run);
        if !run.join("state.json").exists() {
            continue;
        }
        let state = state(&run);
        let task = state["task"].as_str().unwrap_or_default();
        if task.lines().next() == Some(first.as_str()) {
            found.push(run);
        }
    }
    found
}

/// The one run of the task or the goal `name`.
fn run_for(dir: &Path, name: &str) -> PathBuf {
    let mut found = runs_of(dir, name);
    assert_eq!(found.len(), 1, "{name}: {found:?}");
    found.remove(0)
}

/// The task or the goal `name` has one run, and it waits.
fn waits(dir: &Path, name: &str) -> PathBuf {
    let run = run_for(dir, name);
    has_status(&run, "Waiting");
    run
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// Starts the first task with `run --next`. Gives its run.
fn start(dir: &Path) -> PathBuf {
    good(dir, &NEXT);
    waits(dir, FIRST)
}

/// The words of an answer to the question of the step `step`.
fn words<'a>(run: &'a Path, step: &'a str, yes: &'a str) -> [&'a str; 4] {
    ["answer", id(run), step, yes]
}

fn yes(dir: &Path, run: &Path) {
    good(dir, &words(run, "look", "yes"));
    has_status(run, "Done");
}

/// Answers yes, and then the run stops with a fault.
fn fault(dir: &Path, run: &Path) {
    let bad = dir.join("bad");
    fs::write(&bad, "").unwrap();
    good(dir, &words(run, "look", "yes"));
    has_status(run, "Stopped");
    fs::remove_file(&bad).unwrap();
}

/// The text has each of `words`.
fn has(text: &str, words: &[&str]) {
    for word in words {
        assert!(text.contains(word), "no {word:?}: {text}");
    }
}

// ---------------------------------------------------------------------
// The line of the sheet
// ---------------------------------------------------------------------

#[test]
fn with_no_line_no_run_starts_by_itself() {
    let dir = project(STEPS);
    put_three(&dir);
    let run = start(&dir);
    yes(&dir, &run);
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let own = names(&dir, HOME);
    let own = own.iter().find(|n| n.starts_with("auto-start"));
    assert_eq!(own, None);
    let queue = good(&dir, &["queue"]);
    assert!(!queue.contains("Automatic start:"), "{queue}");
    let status = good(&dir, &["status", id(&run)]);
    assert!(!status.contains("Starts:"), "{status}");
}

#[test]
fn the_end_of_a_command_starts_tasks_up_to_the_maximum() {
    let dir = three(2);
    let first = start(&dir);
    let second = waits(&dir, SECOND);
    assert_eq!(queued(&dir), [THIRD]);
    yes(&dir, &first);
    waits(&dir, THIRD);
    has_status(&second, "Waiting");
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// A run that waits for the person counts as a run at work.
#[test]
fn a_question_keeps_its_position() {
    let dir = three(1);
    let first = start(&dir);
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: on, 1 of 1 runs at work"]);
    yes(&dir, &first);
    waits(&dir, SECOND);
    assert_eq!(queued(&dir), [THIRD]);
}

#[test]
fn run_next_by_hand_obeys_no_maximum_and_no_path() {
    let dir = project(&(on(1) + STEPS));
    put(&dir, FIRST, "Files: a.rs");
    put(&dir, SECOND, "Files: a.rs");
    start(&dir);
    assert_eq!(queued(&dir), [SECOND]);
    good(&dir, &NEXT);
    waits(&dir, SECOND);
}

/// The default sheet is not there, so only the option gives the sheet.
#[test]
fn an_automatic_start_gets_the_sheet_of_the_ended_command() {
    let dir = three(2);
    fs::rename(dir.join(SHEET), dir.join("other.yaml")).unwrap();
    let sheet: &[&str] = &["--sheet", "other.yaml"];
    good(&dir, &[sheet, &NEXT[..]].concat());
    waits(&dir, FIRST);
    waits(&dir, SECOND);
}

#[test]
fn the_command_queue_works_with_a_sheet_that_is_not_good() {
    let dir = three(1);
    fs::write(dir.join(SHEET), "auto_start: 1\n").unwrap();
    let text = good(&dir, &["queue"]);
    has(&text, &[FIRST, SECOND, THIRD]);
    assert!(!text.contains("Automatic start:"), "{text}");
}

/// The queue is empty, so one automatic start ends with no second one. The
/// helper `good` waits for the end of all commands.
#[test]
fn a_start_with_an_empty_queue_is_the_last_one() {
    let dir = project(&(on(1) + STEPS));
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    assert!(dir.join(LOCK).exists(), "no automatic start");
}

/// With this mode, no worker can open the file to read and then lock it.
#[test]
fn no_command_can_read_the_lock_file() {
    let dir = project(&(on(1) + STEPS));
    good(&dir, &OTHER);
    let mode = fs::metadata(dir.join(LOCK)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o200, "{mode:o}");
}

/// The log is a folder, so the command cannot open it for the start.
#[test]
fn an_error_of_a_start_does_not_change_the_exit_code() {
    let dir = three(2);
    fs::create_dir(dir.join(LOG)).unwrap();
    let live = begin(&dir, &NEXT);
    let err = live.err.clone();
    let (good, text) = live.settles();
    assert!(good, "{text}");
    let errors = read(&err);
    let own = errors.lines().filter(|l| l.contains("auto-start.log"));
    let own: Vec<&str> = own.collect();
    assert_eq!(own.len(), 1, "{errors}");
    has(own[0], &["os error"]);
    assert_eq!(queued(&dir), [SECOND, THIRD]);
}

/// The notebook of a complete run has the first task, as a goal has it.
#[test]
fn a_task_of_a_goal_does_not_start() {
    let dir = three(1);
    fs::write(dir.join(OFF), "").unwrap();
    good(&dir, &OTHER);
    let goal = waits(&dir, "other");
    yes(&dir, &goal);
    let mut state = state(&goal);
    state["goal_tasks"] = json!({FIRST: 1});
    fs::write(goal.join("state.json"), state.to_string()).unwrap();
    fs::remove_file(dir.join(OFF)).unwrap();
    good(&dir, &["--min-free-gb", "0", "run", "Do more"]);
    yes(&dir, &waits(&dir, "more"));
    waits(&dir, SECOND);
    assert_eq!(queued(&dir), [FIRST, THIRD]);
}

/// Sets the time of the last change of a folder.
fn changed(dir: &Path, time: SystemTime) {
    let file = fs::File::open(dir).unwrap();
    file.set_modified(time).unwrap();
}

/// A start by hand makes its folder first and its notebook after it. An empty
/// folder from an earlier error holds no position.
#[test]
fn a_folder_with_no_notebook_counts_only_for_60_seconds() {
    let dir = three(1);
    let first = start(&dir);
    let empty = dir.join(RUNS).join("run-1-0001");
    fs::create_dir(&empty).unwrap();
    // A time in the future, so the test is also good on a slow computer.
    changed(&empty, SystemTime::now() + Duration::from_hours(1));
    yes(&dir, &first);
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: on, 1 of 1 runs at work"]);
    changed(&empty, SystemTime::now() - Duration::from_secs(61));
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: on, 0 of 1 runs at work"]);
    assert!(!text.contains("Not readable:"), "{text}");
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    waits(&dir, SECOND);
    assert_eq!(queued(&dir), [THIRD]);
}

/// A run with a bad notebook counts, and `queue` names it with the solution.
/// A plain file in the folder is no run.
#[test]
fn a_run_that_no_command_can_read_counts() {
    let dir = three(1);
    let first = start(&dir);
    let bad = dir.join(RUNS).join("run-1-0001");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join("state.json"), "no notebook").unwrap();
    yes(&dir, &first);
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let text = good(&dir, &["queue"]);
    let own = "Not readable: run-1-0001. It keeps one position.";
    let next = "Move its folder out of .codeumbrella/runs/.";
    let named = format!("{own} {next}");
    let count = "Automatic start: on, 1 of 1 runs at work";
    let end: Vec<&str> = text.lines().rev().take(2).collect();
    assert_eq!(end, [count, &named], "{text}");
    fs::remove_dir_all(&bad).unwrap();
    fs::write(dir.join(RUNS).join(".DS_Store"), "").unwrap();
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    waits(&dir, SECOND);
}

/// The repair cannot read the notebook. A script that reads the output of
/// `queue` gets only its usual lines.
#[test]
fn an_error_of_a_repair_in_queue_goes_only_to_stderr() {
    let dir = project(&(on(1) + STEPS));
    let bad = dir.join(RUNS).join("run-1-0001");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("state.json"), "no notebook").unwrap();
    let live = begin(&dir, &["queue"]);
    let (out, err) = (live.out.clone(), live.err.clone());
    let (good, text) = live.settles();
    assert!(good, "{text}");
    let own = "Not readable: run-1-0001. It keeps one position.";
    let next = "Move its folder out of .codeumbrella/runs/.";
    let named = format!("{own} {next}");
    let count = "Automatic start: on, 1 of 1 runs at work";
    let out = read(&out);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, ["The queue is empty.", &named, count]);
    has(&read(&err), &["run-1-0001"]);
}

// ---------------------------------------------------------------------
// A long first step
// ---------------------------------------------------------------------

/// Ends the run of the first task with no file `go` in the project. So each
/// run that then starts by itself stays in its first step.
fn end_before_slow(dir: &Path, stdin: Stdio) -> Started {
    let go = dir.join("go");
    let off = dir.join(OFF);
    fs::write(&go, "").unwrap();
    fs::write(&off, "").unwrap();
    let first = start(dir);
    fs::remove_file(&go).unwrap();
    fs::remove_file(&off).unwrap();
    let answer = words(&first, "look", "yes");
    let mut live = begin_with(dir, &answer, stdin);
    assert!(live.ends(), "{}", live.text());
    has_status(&first, "Done");
    live
}

/// Lets each long step end. Then each task of `names` waits for the person.
fn end_slow(dir: &Path, live: Started, names: &[&str]) {
    fs::write(dir.join("go"), "").unwrap();
    live.settles();
    for name in names {
        waits(dir, name);
    }
}

/// The second task is in its first step, and one more position is free. The
/// third task starts before the end of that step.
#[test]
fn a_long_first_step_keeps_no_other_position_empty() {
    let dir = project(&(on(3) + SLOW_STEPS));
    put_three(&dir);
    let live = end_before_slow(&dir, Stdio::null());
    let empty = || queued(&dir).is_empty();
    common::wait_for(common::SILENCE, "the third task", || 0, empty);
    for name in [SECOND, THIRD] {
        has_status(&run_for(&dir, name), "Running");
    }
    end_slow(&dir, live, &[SECOND, THIRD]);
}

/// The stdin of the ended command is a pipe of the test. A write into it gives
/// an error when no command has the other end.
#[test]
fn a_start_does_not_keep_the_stdin_of_the_ended_command() {
    let dir = project(&(on(1) + SLOW_STEPS));
    put_three(&dir);
    let mut live = end_before_slow(&dir, Stdio::piped());
    let mut pipe = live.child.stdin.take().expect("the stdin");
    let started = || queued(&dir) == [THIRD];
    common::wait_for(common::SILENCE, "the second task", || 0, started);
    let closed = || pipe.write_all(b"x").is_err();
    common::wait_for(common::SILENCE, "a closed pipe", || 0, closed);
    has_status(&run_for(&dir, SECOND), "Running");
    end_slow(&dir, live, &[SECOND]);
}

// ---------------------------------------------------------------------
// Two ends at the same time
// ---------------------------------------------------------------------

#[test]
fn three_ends_at_the_same_time_start_each_task_one_time() {
    let dir = project(&(on(3) + STEPS));
    let all = [1, 2, 3, 4, 5, 6, 7].map(|n| format!("0{n}-task.txt"));
    for name in &all {
        put(&dir, name, &format!("Files: {name}.rs"));
    }
    good(&dir, &NEXT);
    assert_eq!(queued(&dir), all[3..]);
    let mut live = Vec::new();
    for name in &all[..3] {
        let run = waits(&dir, name);
        live.push(begin(&dir, &words(&run, "look", "yes")));
    }
    for command in live {
        let (good, text) = command.settles();
        assert!(good, "{text}");
    }
    assert_eq!(queued(&dir), all[6..]);
    for name in &all[..3] {
        has_status(&run_for(&dir, name), "Done");
    }
    for name in &all[3..6] {
        waits(&dir, name);
    }
}

/// Holds the lock of the automatic starts. The end of the file frees it.
fn hold(dir: &Path) -> fs::File {
    let mut options = fs::OpenOptions::new();
    let options = options.append(true).create(true);
    let file = options.open(dir.join(LOCK)).unwrap();
    file.lock().unwrap();
    file
}

/// Ends the first run while the test holds the lock. No task starts.
fn end_with_lock(dir: &Path) -> (fs::File, Started) {
    let first = start(dir);
    let lock = hold(dir);
    let mut live = begin(dir, &words(&first, "look", "yes"));
    assert!(live.ends(), "{}", live.text());
    // With no wait for the lock, the next task starts in this time.
    thread::sleep(Duration::from_secs(1));
    assert_eq!(queued(dir), [SECOND, THIRD]);
    (lock, live)
}

#[test]
fn a_start_waits_for_the_lock_and_the_ended_command_does_not() {
    let dir = three(1);
    let (lock, live) = end_with_lock(&dir);
    drop(lock);
    live.settles();
    waits(&dir, SECOND);
    assert_eq!(queued(&dir), [THIRD]);
}

/// A signal to the group of the ended command does not end the start. The
/// text from before stays in the log.
#[test]
fn a_start_has_its_own_group_and_adds_to_its_log() {
    let dir = three(1);
    fs::write(dir.join(LOG), "earlier\n").unwrap();
    let (lock, live) = end_with_lock(&dir);
    let mut kill = Command::new("kill");
    kill.args(["-KILL", &format!("-{}", live.child.id())]);
    // With no command in that group, `kill` gives an error.
    kill.stderr(Stdio::null()).status().expect("start kill");
    drop(lock);
    live.settles();
    let run = waits(&dir, SECOND);
    let log = read(&dir.join(LOG));
    assert!(log.starts_with("earlier\n"), "{log}");
    has(&log, &[id(&run)]);
}

// ---------------------------------------------------------------------
// The file that stops the starts
// ---------------------------------------------------------------------

/// The entry comes after the end of the run and before the start. It is a
/// folder, and that counts too.
#[test]
fn the_file_off_stops_a_start_that_waits_for_the_lock() {
    let dir = three(1);
    let (lock, live) = end_with_lock(&dir);
    fs::create_dir(dir.join(OFF)).unwrap();
    drop(lock);
    live.settles();
    assert_eq!(queued(&dir), [SECOND, THIRD]);
}

#[test]
fn with_the_file_off_only_the_active_runs_go_on() {
    let dir = project(&(on(2) + STEPS));
    for n in 1..=4 {
        put(&dir, &format!("0{n}-task.txt"), &format!("Files: {n}.rs"));
    }
    good(&dir, &NEXT);
    let left = ["03-task.txt", "04-task.txt"];
    assert_eq!(queued(&dir), left);
    fs::write(dir.join(OFF), "").unwrap();
    yes(&dir, &waits(&dir, "01-task.txt"));
    assert_eq!(queued(&dir), left);
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: off", "auto-start.off"]);
    fs::remove_file(dir.join(OFF)).unwrap();
    yes(&dir, &waits(&dir, "02-task.txt"));
    assert_eq!(queued(&dir), Vec::<String>::new());
}

// ---------------------------------------------------------------------
// The tasks that wait
// ---------------------------------------------------------------------

/// The first task has the folder of the second one. The third task has a path
/// of each run at work. Each task starts when its position is free.
#[test]
fn a_run_with_the_same_path_holds_no_task() {
    let dir = project(&(on(2) + STEPS));
    put(&dir, FIRST, "Files: src/");
    put(&dir, SECOND, "Files: docs/y.md, `SRC/x.rs`");
    put(&dir, THIRD, "Files: src/x.rs");
    let first = start(&dir);
    let second = waits(&dir, SECOND);
    assert_eq!(queued(&dir), [THIRD]);
    let queue = stdout_of(&dir, &["queue"]);
    let task = format!("{THIRD}  Files: src/x.rs");
    let count = "Automatic start: on, 2 of 2 runs at work";
    assert_eq!(queue, format!("{task}\n{count}\n"));
    let status = stdout_of(&dir, &["status", id(&first)]);
    has(&status, &["\nStarts:   on, 2 of 2 runs at work\n"]);
    for word in ["Queue:", "Waits:", THIRD] {
        assert!(!status.contains(word), "{word}: {status}");
    }
    let last = status.lines().last().unwrap_or_default();
    assert!(last.starts_with("More:"), "{status}");
    yes(&dir, &first);
    waits(&dir, THIRD);
    has_status(&second, "Waiting");
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// The two paths and the name of the second task have a terminal code. That
/// name also has a character for the direction. No position is free.
#[test]
fn a_task_with_a_shared_path_gets_no_line_and_no_terminal_code() {
    let dir = project(&(on(1) + STEPS));
    put(&dir, FIRST, "Files: s\u{1b}[31mrc/");
    let name = "02-a\u{1b}[2Jb\u{202e}c.txt";
    put(&dir, name, "Files: s\u{1b}[31mrc/x.rs");
    let first = start(&dir);
    assert_eq!(queued(&dir), [name]);
    let queue = stdout_of(&dir, &["queue"]);
    let task = "02-ab c.txt  Files: src/x.rs";
    let count = "Automatic start: on, 1 of 1 runs at work";
    assert_eq!(queue, format!("{task}\n{count}\n"));
    let status = stdout_of(&dir, &["status", id(&first)]);
    has(&status, &["\nStarts:   on, 1 of 1 runs at work\n"]);
    assert!(!status.contains("Queue:"), "{status}");
    let odd = status.contains(['\u{1b}', '\u{202e}']);
    assert!(!odd, "{status:?}");
}

/// A plain file is at the path of the queue folder, so no command can read the
/// queue. `status` does not need it.
#[test]
fn status_works_with_a_queue_that_no_command_can_read() {
    let dir = three(1);
    let first = start(&dir);
    let queue = dir.join(QUEUE);
    fs::remove_dir_all(&queue).unwrap();
    fs::write(&queue, "").unwrap();
    let status = stdout_of(&dir, &["status", id(&first)]);
    has(&status, &["\nStarts:   on, 1 of 1 runs at work\n"]);
    let cause = format!("cannot read {QUEUE}: ");
    has(&refused(&dir, &["queue"]), &[&cause]);
}

/// The run of the first task has no record of a merge.
#[test]
fn a_task_with_an_open_need_does_not_start() {
    let dir = three(3);
    put(&dir, SECOND, &format!("Needs: {FIRST}"));
    let first = start(&dir);
    waits(&dir, THIRD);
    yes(&dir, &first);
    assert_eq!(queued(&dir), [SECOND]);
}

/// The option of one command does not turn the limit off for later starts.
#[test]
fn each_automatic_start_obeys_the_limit_of_the_free_space() {
    let dir = three(1);
    let first = start(&dir);
    disk(&dir, 1);
    let answer = words(&first, "look", "yes");
    let no_limit: &[&str] = &["--min-free-gb", "0"];
    good(&dir, &[no_limit, &answer[..]].concat());
    has_status(&first, "Done");
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let cause = "the limit is 10 GB";
    has(&good(&dir, &["queue"]), &[cause]);
    disk(&dir, PLENTY);
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    waits(&dir, SECOND);
    let text = good(&dir, &["queue"]);
    assert!(!text.contains(cause), "{text}");
}

// ---------------------------------------------------------------------
// A run that stopped
// ---------------------------------------------------------------------

/// A project with a run that stopped with a fault, and with the third task in
/// the queue. No other run is at work. Gives the run with the fault.
fn with_fault() -> (common::TempDir, PathBuf) {
    let dir = three(2);
    let first = start(&dir);
    fault(&dir, &first);
    assert_eq!(queued(&dir), [THIRD], "a start after the fault");
    yes(&dir, &waits(&dir, SECOND));
    assert_eq!(queued(&dir), [THIRD], "a start with an open fault");
    (dir, first)
}

#[test]
fn a_fault_holds_the_starts_until_one_of_three_commands() {
    for command in ["resume", "requeue", "stop"] {
        let (dir, first) = with_fault();
        let next = format!("codeumbrella {command} {}", id(&first));
        let text = good(&dir, &["queue"]);
        has(&text, &["Automatic start: held", &next]);
        good(&dir, &[command, id(&first)]);
        waits(&dir, THIRD);
        assert_eq!(queued(&dir), Vec::<String>::new(), "{command}");
    }
}

/// `clean` closes the run with the fault. It starts no task itself. The end of
/// the next command does that.
#[test]
fn the_command_clean_ends_the_hold() {
    let (dir, first) = with_fault();
    let text = good(&dir, &["clean"]);
    has(&text, &[&format!("Closed: {}.", id(&first))]);
    assert_eq!(queued(&dir), [THIRD]);
    good(&dir, &OTHER);
    waits(&dir, THIRD);
    assert_eq!(queued(&dir), Vec::<String>::new());
}

#[test]
fn stop_for_a_fault_works_one_time_and_only_with_the_line() {
    let (dir, first) = with_fault();
    let args = ["stop", id(&first)];
    good(&dir, &args);
    let events = read(&first.join("events.jsonl"));
    let last = events.lines().last().unwrap_or_default();
    has(last, &["\"stopped\"", "\"person_stop\""]);
    has(&refused(&dir, &args), &["nothing to stop"]);
    let dir = project(STEPS);
    put_three(&dir);
    let first = start(&dir);
    fault(&dir, &first);
    let text = refused(&dir, &["stop", id(&first)]);
    has(&text, &["nothing to stop"]);
}

/// The notebook of the stopped run names a different run as its goal. A task
/// run of a goal counts only until the end of that goal.
#[test]
fn a_fault_of_a_task_run_holds_only_while_its_goal_is_open() {
    let (dir, first) = with_fault();
    good(&dir, &OTHER);
    let goal = waits(&dir, "other");
    let mut state = state(&first);
    state["goal"] = json!(id(&goal));
    fs::write(first.join("state.json"), state.to_string()).unwrap();
    good(&dir, &["--min-free-gb", "0", "run", "Do more"]);
    yes(&dir, &waits(&dir, "more"));
    assert_eq!(queued(&dir), [THIRD]);
    yes(&dir, &goal);
    waits(&dir, THIRD);
}

/// A no and a stop of the person are no faults.
#[test]
fn a_stop_by_the_person_frees_the_position() {
    for no in [true, false] {
        let dir = three(1);
        let first = start(&dir);
        if no {
            good(&dir, &words(&first, "look", "no"));
        } else {
            good(&dir, &["stop", id(&first)]);
        }
        has_status(&first, "Stopped");
        waits(&dir, SECOND);
        assert_eq!(queued(&dir), [THIRD], "no: {no}");
    }
}

/// Writes `number` into the file `lock` of a run and holds its kernel lock.
fn hold_run(run: &Path, number: u32) -> fs::File {
    let path = run.join("lock");
    fs::write(&path, number.to_string()).unwrap();
    let file = fs::File::open(&path).unwrap();
    file.lock().unwrap();
    file
}

/// The simulated `ps` tells that each live command is a `codeumbrella`
/// command. So the child looks like the command of a `resume`.
#[test]
fn stop_for_a_fault_ends_no_command() {
    let (dir, first) = with_fault();
    let mut sleep = Command::new("sleep");
    let mut other = sleep.arg("60").process_group(0).spawn().unwrap();
    let lock = hold_run(&first, other.id());
    let (good, text) = begin(&dir, &["stop", id(&first)]).settles();
    let live = other.try_wait().unwrap().is_none();
    other.kill().unwrap();
    other.wait().unwrap();
    drop(lock);
    assert!(live, "stop ended the command: {text}");
    assert!(!good, "{text}");
    has(&text, &["another command works on the run"]);
    assert_eq!(queued(&dir), [THIRD]);
}

/// The notebooks make the run with the fault a goal, and the waiting run one
/// of its task runs.
#[test]
fn stop_for_a_goal_with_a_fault_also_works_with_an_active_task_run() {
    let (dir, goal) = with_fault();
    good(&dir, &OTHER);
    let task = waits(&dir, "other");
    let mut own = state(&goal);
    own["goal_tasks"] = json!({"09-other.txt": 1});
    fs::write(goal.join("state.json"), own.to_string()).unwrap();
    let mut own = state(&task);
    own["goal"] = json!(id(&goal));
    fs::write(task.join("state.json"), own.to_string()).unwrap();
    good(&dir, &["stop", id(&goal)]);
    let events = events(&goal);
    let last = events.last().expect("an event");
    assert_eq!(last["event"], "stopped", "{last}");
    assert_eq!(last["why"], "person_stop", "{last}");
    has_status(&task, "Stopped");
    waits(&dir, THIRD);
}

/// A command writes the status of a stop before the event of that stop. Until
/// it frees the lock of the run, the cause is not known.
#[test]
fn a_stopped_run_with_a_held_lock_holds_the_starts() {
    let dir = three(1);
    let first = start(&dir);
    fs::write(dir.join(OFF), "").unwrap();
    good(&dir, &words(&first, "look", "no"));
    has_status(&first, "Stopped");
    let lock = hold_run(&first, std::process::id());
    fs::remove_file(dir.join(OFF)).unwrap();
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    fs::remove_file(first.join("lock")).unwrap();
    drop(lock);
    good(&dir, &["--min-free-gb", "0", "run", "Do more"]);
    yes(&dir, &waits(&dir, "more"));
    waits(&dir, SECOND);
}

/// The notebook says Running, but the command of the run is dead.
fn kill_run(run: &Path) {
    let path = run.join("state.json");
    let text = read(&path).replace("\"Waiting\"", "\"Running\"");
    fs::write(&path, text).unwrap();
    has_status(run, "Running");
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    fs::write(run.join("lock"), gone.id().to_string()).unwrap();
}

/// No other command works on the project, so only `queue` repairs the run.
#[test]
fn the_command_queue_repairs_a_run_with_a_dead_command() {
    let dir = three(1);
    let first = start(&dir);
    kill_run(&first);
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: held", id(&first)]);
    has_status(&first, "Stopped");
}

#[test]
fn a_run_with_a_dead_command_holds_the_starts() {
    let dir = three(1);
    let first = start(&dir);
    kill_run(&first);
    good(&dir, &OTHER);
    has_status(&first, "Stopped");
    yes(&dir, &waits(&dir, "other"));
    assert_eq!(queued(&dir), [SECOND, THIRD]);
    let text = good(&dir, &["queue"]);
    has(&text, &["Automatic start: held", id(&first)]);
}

// ---------------------------------------------------------------------
// The list of goals
// ---------------------------------------------------------------------

const GOAL_A: &str = "01-a.txt";
const GOAL_B: &str = "02-b.txt";

/// A project with two goals in the list. The lines `top` come first in the
/// sheet.
fn goals(top: &str) -> common::TempDir {
    let dir = project(&format!("{top}{GOAL_STEPS}"));
    for name in [GOAL_A, GOAL_B] {
        let path = dir.join(GOALS).join(name);
        fs::write(path, format!("Do {name}\n")).unwrap();
    }
    dir
}

/// Starts the first goal of the list by hand. It waits at its list of tasks.
fn start_goal(dir: &Path) -> PathBuf {
    good(dir, &GOAL_NEXT);
    assert_eq!(names(dir, GOALS), [GOAL_B]);
    let run = is_at_list(dir, GOAL_A);
    let text = read(&run.join("goal.txt"));
    assert_eq!(text, format!("Do {GOAL_A}\n"));
    run
}

/// The goal `name` has one run, and it waits for the yes to its tasks.
fn is_at_list(dir: &Path, name: &str) -> PathBuf {
    let run = waits(dir, name);
    assert_eq!(state(&run)["at"], "look_at_tasks");
    run
}

/// Gives the two answers of the person to a goal.
fn complete(dir: &Path, goal: &Path) {
    good(dir, &words(goal, "look_at_tasks", "yes"));
    assert_eq!(state(goal)["at"], "approve_goal");
    good(dir, &words(goal, "approve_goal", "yes"));
    has_status(goal, "Done");
}

/// The second goal comes before a queue task, and waits for the person.
#[test]
fn a_complete_goal_starts_the_next_goal_of_the_list() {
    let dir = goals(&(on(1) + CONDUCTOR));
    put(&dir, FIRST, "Files: a.rs");
    let goal = start_goal(&dir);
    complete(&dir, &goal);
    is_at_list(&dir, GOAL_B);
    assert_eq!(names(&dir, GOALS), Vec::<String>::new());
    assert_eq!(queued(&dir), [FIRST]);
}

#[test]
fn with_no_line_no_goal_starts_by_itself() {
    let dir = goals(CONDUCTOR);
    let goal = start_goal(&dir);
    complete(&dir, &goal);
    assert_eq!(names(&dir, GOALS), [GOAL_B]);
}

/// With no block `conductor`, a goal ends when its tasks are in the queue. So
/// its tasks are not complete.
#[test]
fn a_goal_with_no_conductor_starts_no_next_goal() {
    let dir = goals(&on(1));
    let goal = start_goal(&dir);
    good(&dir, &words(&goal, "look_at_tasks", "yes"));
    has_status(&goal, "Done");
    assert_eq!(names(&dir, GOALS), [GOAL_B]);
}

#[test]
fn a_goal_that_did_not_complete_starts_no_next_goal() {
    for stop in ["no", "stop", "fault"] {
        let dir = goals(&(on(1) + CONDUCTOR));
        let goal = start_goal(&dir);
        if stop == "fault" {
            fs::write(dir.join("bad"), "").unwrap();
        }
        good(&dir, &words(&goal, "look_at_tasks", "yes"));
        match stop {
            "no" => good(&dir, &words(&goal, "approve_goal", "no")),
            "stop" => good(&dir, &["stop", id(&goal)]),
            _ => String::new(),
        };
        has_status(&goal, "Stopped");
        assert_eq!(names(&dir, GOALS), [GOAL_B], "{stop}");
    }
}

#[test]
fn the_next_goal_waits_for_a_free_position() {
    let dir = goals(&(on(1) + CONDUCTOR));
    let goal = start_goal(&dir);
    good(&dir, &OTHER);
    let other = waits(&dir, "other");
    complete(&dir, &goal);
    assert_eq!(names(&dir, GOALS), [GOAL_B]);
    yes(&dir, &other);
    is_at_list(&dir, GOAL_B);
}

/// The first goal is complete and one position is free. The third goal waits
/// while the second one is open, and also after a no to its tasks.
#[test]
fn only_the_newest_goal_lets_the_next_goal_start() {
    let dir = goals(&(on(2) + CONDUCTOR));
    let third = "03-c.txt";
    let path = dir.join(GOALS).join(third);
    fs::write(path, "Do 03-c.txt\n").unwrap();
    good(&dir, &GOAL_NEXT);
    let first = is_at_list(&dir, GOAL_A);
    assert_eq!(names(&dir, GOALS), [GOAL_B, third]);
    complete(&dir, &first);
    let second = is_at_list(&dir, GOAL_B);
    assert_eq!(names(&dir, GOALS), [third], "with an open goal");
    good(&dir, &words(&second, "look_at_tasks", "no"));
    has_status(&second, "Stopped");
    assert_eq!(names(&dir, GOALS), [third], "after a no");
    // Two ids of one second are in no sequence. So the complete goal gets
    // the larger digits here.
    let (start, _) = id(&first).rsplit_once('-').expect("a run id");
    for (run, end) in [(&first, "9999-9"), (&second, "0001-9")] {
        let path = dir.join(RUNS).join(format!("{start}-{end}"));
        fs::rename(run, path).unwrap();
    }
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    assert_eq!(names(&dir, GOALS), [third], "with one second");
    good(&dir, &GOAL_NEXT);
    is_at_list(&dir, third);
}

/// The text of this goal comes from the command line, not from the list. The
/// goal of the list before it is complete.
#[test]
fn a_goal_that_a_person_types_holds_the_list() {
    let dir = goals(&(on(2) + CONDUCTOR));
    let first = start_goal(&dir);
    fs::write(dir.join(OFF), "").unwrap();
    complete(&dir, &first);
    good(&dir, &["--min-free-gb", "0", "goal", "Do typed"]);
    fs::remove_file(dir.join(OFF)).unwrap();
    let typed = is_at_list(&dir, "typed");
    good(&dir, &OTHER);
    yes(&dir, &waits(&dir, "other"));
    assert_eq!(names(&dir, GOALS), [GOAL_B]);
    complete(&dir, &typed);
    is_at_list(&dir, GOAL_B);
}

/// The run has a bad notebook, or it has no notebook at this moment. A queue
/// task starts, and the next goal does not.
#[test]
fn a_run_that_is_possibly_a_goal_holds_the_next_goal() {
    for bad in [true, false] {
        let dir = goals(&(on(2) + CONDUCTOR));
        let goal = start_goal(&dir);
        put(&dir, FIRST, "Files: a.rs");
        let odd = dir.join(RUNS).join("run-1-0001");
        fs::create_dir(&odd).unwrap();
        if bad {
            fs::write(odd.join("state.json"), "no notebook").unwrap();
        } else {
            changed(&odd, SystemTime::now() + Duration::from_hours(1));
        }
        complete(&dir, &goal);
        assert_eq!(names(&dir, GOALS), [GOAL_B], "bad: {bad}");
        assert_eq!(queued(&dir), Vec::<String>::new(), "bad: {bad}");
        fs::remove_dir_all(&odd).unwrap();
        good(&dir, &OTHER);
        yes(&dir, &waits(&dir, "other"));
        is_at_list(&dir, GOAL_B);
    }
}

/// An empty goal file gives an error, and it stays in the list.
#[test]
fn an_error_of_the_next_goal_does_not_hold_the_queue() {
    let dir = goals(&(on(1) + CONDUCTOR));
    let goal = start_goal(&dir);
    fs::write(dir.join(GOALS).join(GOAL_B), "\n").unwrap();
    put(&dir, FIRST, "Files: a.rs");
    complete(&dir, &goal);
    waits(&dir, FIRST);
    assert_eq!(names(&dir, GOALS), [GOAL_B]);
    let text = good(&dir, &["queue"]);
    has(&text, &[GOAL_B, "the goal is empty"]);
}

/// The queue has no task with the name in `Needs:`. A queue task with such a
/// line does not start, but a goal does.
#[test]
fn a_goal_of_the_list_is_no_queue_task() {
    let dir = goals(CONDUCTOR);
    let text = format!("Do {GOAL_A}\nNeeds: 99-none.txt\n");
    fs::write(dir.join(GOALS).join(GOAL_A), text).unwrap();
    good(&dir, &GOAL_NEXT);
    let events = events(&is_at_list(&dir, GOAL_A));
    let started = events.iter().find(|e| e["event"] == "started");
    let file = started.and_then(|e| e.get("queue_file"));
    assert_eq!(file, Some(&Value::Null), "{events:?}");
}

/// No command can change the folder of the list, so the move gives an error.
#[test]
fn an_error_of_the_move_of_a_goal_keeps_no_run() {
    let dir = goals(CONDUCTOR);
    let list = dir.join(GOALS);
    let before = fs::metadata(&list).unwrap().permissions();
    let closed = fs::Permissions::from_mode(0o555);
    fs::set_permissions(&list, closed).unwrap();
    let (good, text) = begin(&dir, &GOAL_NEXT).settles();
    fs::set_permissions(&list, before).unwrap();
    assert!(!good, "{text}");
    has(&text, &["cannot move", GOAL_A]);
    assert_eq!(names(&dir, GOALS), [GOAL_A, GOAL_B]);
    assert_eq!(names(&dir, RUNS), Vec::<String>::new());
}

/// The test holds the lock of the automatic starts, so no goal moves.
#[test]
fn goal_next_waits_for_the_lock() {
    let dir = goals(CONDUCTOR);
    let lock = hold(&dir);
    let live = begin(&dir, &GOAL_NEXT);
    // With no wait for the lock, the goal starts in this time.
    thread::sleep(Duration::from_secs(1));
    assert_eq!(names(&dir, GOALS), [GOAL_A, GOAL_B]);
    drop(lock);
    let (good, text) = live.settles();
    assert!(good, "{text}");
    is_at_list(&dir, GOAL_A);
}

/// The second try has no folder for the list.
#[test]
fn goal_next_with_an_empty_list_gives_an_error() {
    let dir = project(&(on(1) + GOAL_STEPS));
    let cause = "the list of goals is empty";
    has(&refused(&dir, &GOAL_NEXT), &[cause]);
    fs::remove_dir(dir.join(GOALS)).unwrap();
    has(&refused(&dir, &GOAL_NEXT), &[cause]);
    let runs = fs::read_dir(dir.join(RUNS));
    assert_eq!(runs.map_or(0, Iterator::count), 0);
}
