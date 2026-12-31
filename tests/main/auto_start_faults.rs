//! Tests of two errors at an automatic start. An error of the list of goals
//! does not hold the queue, and `queue` shows it. A fault that comes before the
//! count of the runs holds the start. They start the built command in a trial
//! project. No worker, no network. The `df` is simulated.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::{env, fs, thread};

const SHEET: &str = ".codeumbrella/graph.yaml";
const QUEUE: &str = ".codeumbrella/queue";
const GOALS: &str = ".codeumbrella/goals";
const RUNS: &str = ".codeumbrella/runs";

/// The sheet with the line `auto_start`. The usual sheet of the project does
/// not have the line, so no other command starts a run by itself.
const AUTO: &str = "auto.yaml";

const AUTO_START: [&str; 3] = ["--sheet", AUTO, "auto-start"];
const OTHER: [&str; 4] = ["--min-free-gb", "0", "run", "Do other"];
const MORE: [&str; 4] = ["--min-free-gb", "0", "run", "Do more"];

const FIRST: &str = "01-first.txt";
const SECOND: &str = "02-second.txt";

/// A sheet with a person step first, so each new run waits. After a yes, the
/// file `bad` in the project makes the run stop with a fault.
const STEPS: &str = r#"start: look
steps:
  look: {type: person, next: work}
  work: {type: command, run: [[sh, -c, "test ! -f bad"]]}
"#;

/// The free blocks of a disk with much free space.
const PLENTY: u64 = 900_000_000;

/// The name of a run folder that comes after each other run folder.
const LAST: &str = "run-9999999999-0001";

/// Starts a command with its output in the file `$1` and its errors in `$2`.
/// The command and each command that it starts keep the pipe of the test open
/// as number 9.
const KEEP: &str = r#"out=$1 err=$2; shift 2; exec 9>&1 "$@" > "$out" 2> "$err""#;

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
    /// Tells if this command ended. A command after it is possibly at work.
    fn is_over(&mut self) -> bool {
        let status = self.child.try_wait().expect("read the command");
        status.is_some()
    }

    /// Waits for the end of the command and of each automatic start after it.
    /// The command must be good. Gives its output and its errors.
    fn settles(self) -> (String, String) {
        let end = self.end.recv_timeout(common::SILENCE);
        let (out, err) = (read(&self.out), read(&self.err));
        assert!(end.is_ok(), "a command has no end: {out}{err}");
        let status = common::finish(self.child).status;
        assert!(status.success(), "{status}: {out}{err}");
        (out, err)
    }
}

/// Starts the built command in `dir`, with the simulated tools first. It has
/// its own group.
fn begin(dir: &Path, args: &[&str]) -> Started {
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
    command.stdin(Stdio::null()).stdout(Stdio::piped());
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

/// Starts the command, which must be good. Gives its output and its errors
/// after the end of each automatic start.
fn good(dir: &Path, args: &[&str]) -> (String, String) {
    begin(dir, args).settles()
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Starts a command that makes a run. Gives the folder of the run, which waits
/// for the person, and the errors of the command.
fn start(dir: &Path, args: &[&str]) -> (PathBuf, String) {
    let (out, err) = good(dir, args);
    let id = out.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {out}{err}"));
    let run = dir.join(RUNS).join(id.trim());
    has_status(&run, "Waiting");
    (run, err)
}

/// Sets the free blocks that the simulated `df` tells.
fn disk(dir: &Path, free: u64) {
    let head = "echo 'Filesystem blocks used left full at'";
    let line = format!("echo 'disk {PLENTY} 99 {free} 1% /'");
    let text = format!("#!/bin/sh\n{head}\n{line}\n");
    common::put_tool(&dir.join("bin"), "df", &text);
}

/// A project after `init`, with the two sheets and an empty list of goals.
fn project() -> common::TempDir {
    let dir = common::temp_folder("auto-start-faults");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::simulated_ps(&bin);
    disk(&dir, PLENTY);
    good(&dir, &["init"]);
    fs::write(dir.join(SHEET), STEPS).unwrap();
    let auto = format!("auto_start: {{max_runs: 1}}\n{STEPS}");
    fs::write(dir.join(AUTO), auto).unwrap();
    fs::create_dir_all(dir.join(GOALS)).unwrap();
    dir
}

/// Puts the task `name` into the queue.
fn put(dir: &Path, name: &str) {
    let text = format!("Do {name}\nFiles: {name}.rs\n");
    fs::write(dir.join(QUEUE).join(name), text).unwrap();
}

/// The file names in the queue, in sequence.
fn queued(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir.join(QUEUE)).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = read(&run.join("state.json"));
    serde_json::from_str(&text).expect("a notebook")
}

/// Writes the notebook of a run.
fn set_state(run: &Path, state: &Value) {
    fs::write(run.join("state.json"), state.to_string()).unwrap();
}

/// The run has the status `status`.
fn has_status(run: &Path, status: &str) {
    let state = state(run);
    assert_eq!(state["status"], status, "{state}");
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// Answers yes to the question of the run. Then the run ends.
fn yes(dir: &Path, run: &Path) {
    good(dir, &["answer", id(run), "look", "yes"]);
}

/// The last line of `queue`. It tells about the automatic start.
fn last_line(dir: &Path) -> String {
    let (out, _) = good(dir, &["--sheet", AUTO, "queue"]);
    out.lines().next_back().unwrap_or_default().to_owned()
}

/// That line for `count` runs at work.
fn on(count: u32) -> String {
    format!("Automatic start: on, {count} of 1 runs at work")
}

// ---------------------------------------------------------------------
// An error of the list of goals
// ---------------------------------------------------------------------

/// A project with one complete goal, so the next goal of the list can start.
/// The notebook of a complete run gets the two marks of such a goal. Gives the
/// folder of that run too.
fn with_goal() -> (common::TempDir, PathBuf) {
    let dir = project();
    let (goal, _) = start(&dir, &OTHER);
    yes(&dir, &goal);
    has_status(&goal, "Done");
    let mut own = state(&goal);
    own["is_goal"] = json!(true);
    own["conducting"] = json!(true);
    set_state(&goal, &own);
    (dir, goal)
}

/// Makes the list of goals a plain file. Gives the error that `queue` shows.
fn break_list(dir: &Path) -> String {
    let list = dir.join(GOALS);
    fs::remove_dir(&list).unwrap();
    fs::write(&list, "").unwrap();
    let cause = fs::read_dir(&list).expect_err("a folder");
    format!("goals: cannot read {GOALS}: {cause}")
}

/// Each of the two starts finds the error. The person sees it one time.
#[test]
fn an_error_of_the_list_of_goals_does_not_hold_the_queue() {
    let (dir, _) = with_goal();
    put(&dir, FIRST);
    put(&dir, SECOND);
    let error = break_list(&dir);
    for name in [FIRST, SECOND] {
        let (run, errors) = start(&dir, &AUTO_START);
        let task = state(&run)["task"].to_string();
        assert!(task.contains(name), "not {name}: {task}");
        assert!(errors.contains(&error), "{name}: {errors}");
        let wanted = format!("{}. Error: {error}", on(1));
        assert_eq!(last_line(&dir), wanted, "{name}");
        yes(&dir, &run);
    }
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// The list is good here. The error comes from the folder name of the goal.
#[test]
fn a_goal_run_with_a_bad_name_does_not_hold_the_queue() {
    let (dir, goal) = with_goal();
    fs::rename(&goal, dir.join(RUNS).join("goal-x")).unwrap();
    put(&dir, FIRST);
    start(&dir, &AUTO_START);
    assert_eq!(queued(&dir), Vec::<String>::new());
    let wanted = format!("{}. Error: goals: goal-x is not a run id", on(1));
    assert_eq!(last_line(&dir), wanted);
}

/// The queue is empty, so no start of a task removes the error.
#[test]
fn the_error_of_the_list_goes_away_after_its_correction() {
    let (dir, _) = with_goal();
    let error = break_list(&dir);
    good(&dir, &AUTO_START);
    let wanted = format!("{}. Error: {error}", on(0));
    assert_eq!(last_line(&dir), wanted);
    fs::remove_file(dir.join(GOALS)).unwrap();
    fs::create_dir(dir.join(GOALS)).unwrap();
    good(&dir, &AUTO_START);
    assert_eq!(last_line(&dir), on(0));
}

/// The disk is full, so the start of the queue task also gives an error.
#[test]
fn the_person_sees_the_error_of_the_list_and_of_the_queue_task() {
    let (dir, _) = with_goal();
    put(&dir, FIRST);
    let error = break_list(&dir);
    disk(&dir, 1);
    good(&dir, &AUTO_START);
    assert_eq!(queued(&dir), [FIRST]);
    let line = last_line(&dir);
    let task = format!("Error: {FIRST}: the disk of the project has");
    let wanted = format!("{}. Error: {error}. {task}", on(0));
    assert!(line.starts_with(&wanted), "no {wanted:?}: {line}");
}

// ---------------------------------------------------------------------
// A fault between the first look and the count
// ---------------------------------------------------------------------

/// Puts a new FIFO at `path`. A command that has the earlier file open keeps
/// that file.
fn put_fifo(path: &Path) {
    let new = path.with_extension("fifo");
    let made = Command::new("mkfifo").arg(&new).status();
    assert!(made.is_ok_and(|s| s.success()), "mkfifo");
    fs::rename(&new, path).unwrap();
}

/// Opens a FIFO to write. This open ends only when a command opens the FIFO to
/// read. So the test then knows where that command is. Gives `None` if the
/// command `live` ended and did not open the FIFO.
fn wait_for_reader(fifo: &Path, live: &mut Started) -> Option<fs::File> {
    let (send, opened) = mpsc::channel();
    let path = fifo.to_path_buf();
    thread::spawn(move || {
        let file = fs::OpenOptions::new().write(true).open(path);
        send.send(file).ok();
    });
    let mut found = None;
    let ready = || {
        found = opened.try_recv().ok();
        found.is_some() || live.is_over()
    };
    common::wait_for(common::SILENCE, "a look for faults", || 0, ready);
    if found.is_none() {
        // The thread waits for a reader. This open lets it end.
        drop(fs::File::open(fifo).expect("open the FIFO"));
    }
    found.map(|file| file.expect("open the FIFO"))
}

/// Starts `auto-start` with one waiting run and one task in the queue. In the
/// look for faults with the number `look`, `change` changes that run after the
/// look at it. Gives the names that stay in the queue.
///
/// The person stopped a second run, and its folder comes last. Its events are a
/// FIFO, so each look for faults waits there. The count of the runs does not
/// read the events. The value of `change` stays until the end of all commands.
fn queue_after<T>(look: u32, change: impl FnOnce(&Path, &Path) -> T) -> Vec<String> {
    let dir = project();
    let (run, _) = start(&dir, &OTHER);
    let (stopped, _) = start(&dir, &MORE);
    good(&dir, &["stop", id(&stopped)]);
    let last = dir.join(RUNS).join(LAST);
    fs::rename(&stopped, &last).unwrap();
    put(&dir, FIRST);
    let events = last.join("events.jsonl");
    let text = fs::read(&events).unwrap();
    put_fifo(&events);
    let mut live = begin(&dir, &AUTO_START);
    for _ in 1..look {
        let pipe = wait_for_reader(&events, &mut live);
        let mut pipe = pipe.expect("no look for faults");
        put_fifo(&events);
        pipe.write_all(&text).expect("write into the FIFO");
    }
    let mut kept = None;
    if let Some(mut pipe) = wait_for_reader(&events, &mut live) {
        // Each subsequent look reads a plain file with the same events.
        let plain = last.join("events.new");
        fs::write(&plain, &text).unwrap();
        fs::rename(&plain, &events).unwrap();
        kept = Some(change(dir.path(), &run));
        pipe.write_all(&text).expect("write into the FIFO");
    }
    // The count can end the command before a second look.
    assert!(kept.is_some() || look > 1, "no look for faults");
    live.settles();
    drop(kept);
    queued(&dir)
}

/// Lets the waiting run stop with a fault.
fn fault(dir: &Path, run: &Path) {
    fs::write(dir.join("bad"), "").unwrap();
    yes(dir, run);
    has_status(run, "Stopped");
}

#[test]
fn a_fault_after_the_first_look_holds_the_start() {
    let left = queue_after(1, fault);
    assert_eq!(left, [FIRST], "a start with an open fault");
}

/// With two looks before the count, the fault comes after the two, and the
/// count does not have that run. With the count between them, the waiting run
/// keeps the one position, so there is no second look.
#[test]
fn a_second_look_before_the_count_is_not_sufficient() {
    let left = queue_after(2, fault);
    assert_eq!(left, [FIRST], "a start with an open fault");
}

/// The command of the run wrote the status, but not the event of the stop. So
/// the cause is not known. The test holds the lock of that run.
#[test]
fn a_stop_with_no_cause_after_the_first_look_holds_the_start() {
    let left = queue_after(1, |_, run| {
        let path = run.join("lock");
        fs::write(&path, std::process::id().to_string()).unwrap();
        let lock = fs::File::open(&path).unwrap();
        lock.lock().unwrap();
        let mut own = state(run);
        own["status"] = json!("Stopped");
        set_state(run, &own);
        lock
    });
    assert_eq!(left, [FIRST], "a start with a stop of no known cause");
}

/// The same moment with no fault. The run is complete, so its position is free
/// and the task starts.
#[test]
fn a_good_end_after_the_first_look_lets_the_task_start() {
    let left = queue_after(1, |dir, run| {
        yes(dir, run);
        has_status(run, "Done");
    });
    assert_eq!(left, Vec::<String>::new(), "no start");
}
