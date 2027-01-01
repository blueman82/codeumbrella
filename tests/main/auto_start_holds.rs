//! Tests of the conditions that hold the automatic start. A closed run holds
//! nothing. The repair of a dead run and a start do not mix. An empty task file
//! does not start, and an error of the queue has a name. They start the built
//! command in a trial project. No worker, no network. The `ps` and the `df`
//! are simulated.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::log;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::{env, fs, thread};

const SHEET: &str = ".codeumbrella/graph.yaml";
const QUEUE: &str = ".codeumbrella/queue";
const RUNS: &str = ".codeumbrella/runs";
const LOCK: &str = ".codeumbrella/auto-start.lock";
const ERROR: &str = ".codeumbrella/auto-start.error";

/// The sheet with the line `auto_start`. The usual sheet of the project does
/// not have the line, so no other command starts a run by itself.
const AUTO: &str = "auto.yaml";

const AUTO_START: [&str; 3] = ["--sheet", AUTO, "auto-start"];
const AUTO_CLEAN: [&str; 3] = ["--sheet", AUTO, "clean"];
const AUTO_QUEUE: [&str; 3] = ["--sheet", AUTO, "queue"];
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];
const OTHER: [&str; 4] = ["--min-free-gb", "0", "run", "Do other"];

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

/// A `df` that tells of a disk with much free space.
const FREE_DF: &str = "#!/bin/sh
echo 'Filesystem blocks used left full at'
echo 'disk 900000000 99 900000000 1% /'
";

/// The count of the output files of the commands.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// A command, and the sign that it and all commands after it ended.
struct Started {
    child: common::Group,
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
    /// Tells if the command was good, and gives its output and its errors.
    fn ends(mut self) -> (bool, String, String) {
        let end = self.end.recv_timeout(common::SILENCE);
        let (out, err) = (read(&self.out), read(&self.err));
        assert!(end.is_ok(), "a command has no end: {out}{err}");
        let good = common::ended(&mut self.child, &self.out, common::SILENCE);
        let good = good.unwrap_or_else(|| panic!("a command has no end: {out}{err}"));
        (good, out, err)
    }

    /// Does [`Started::ends`] for a command that must be good.
    fn settles(self) -> (String, String) {
        let (good, out, err) = self.ends();
        assert!(good, "{out}{err}");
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
    command.current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut child = common::start(&mut command);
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
/// for the person.
fn start(dir: &Path, args: &[&str]) -> PathBuf {
    let (out, err) = good(dir, args);
    let id = out.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {out}{err}"));
    let run = dir.join(RUNS).join(id.trim());
    has_status(&run, "Waiting");
    run
}

/// A project after `init`, with the two sheets.
fn project() -> common::TempDir {
    let dir = common::temp_folder("auto-start-holds");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", LIVE_PS);
    common::put_tool(&bin, "df", FREE_DF);
    good(&dir, &["init"]);
    fs::write(dir.join(SHEET), STEPS).unwrap();
    let auto = format!("auto_start: {{max_runs: 2}}\n{STEPS}");
    fs::write(dir.join(AUTO), auto).unwrap();
    dir
}

/// Puts the task `name` into the queue.
fn put(dir: &Path, name: &str) {
    let text = format!("Do {name}\nFiles: {name}.rs\n");
    fs::write(dir.join(QUEUE).join(name), text).unwrap();
}

/// The names in a folder of the project, in sequence.
fn names(dir: &Path, folder: &str) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir.join(folder)).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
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

/// Does `work` on the run while the file `bad` is there. The run must stop.
fn with_bad(dir: &Path, run: &Path, work: impl FnOnce()) {
    let bad = dir.join("bad");
    fs::write(&bad, "").unwrap();
    work();
    fs::remove_file(&bad).unwrap();
    has_status(run, "Stopped");
}

/// Lets the waiting run stop with a fault.
fn fault(dir: &Path, run: &Path) {
    with_bad(dir, run, || yes(dir, run));
}

/// A project with one run, which stopped with a fault.
fn with_fault() -> (common::TempDir, PathBuf) {
    let dir = project();
    let run = start(&dir, &OTHER);
    fault(&dir, &run);
    (dir, run)
}

/// The last line of `queue`. It tells about the automatic start.
fn last_line(dir: &Path) -> String {
    let (out, _) = good(dir, &AUTO_QUEUE);
    out.lines().next_back().unwrap_or_default().to_owned()
}

/// That line for `count` runs at work.
fn on(count: u32) -> String {
    format!("Automatic start: on, {count} of 2 runs at work")
}

/// That line names the fault of `run`, and `auto-start` starts nothing.
fn holds(dir: &Path, run: &Path) {
    let line = last_line(dir);
    let wanted = format!("Automatic start: held, {} has a fault", id(run));
    assert!(line.starts_with(&wanted), "no {wanted:?}: {line}");
    let before = queued(dir);
    good(dir, &AUTO_START);
    assert_eq!(queued(dir), before, "a start with an open fault");
}

// ---------------------------------------------------------------------
// A closed run
// ---------------------------------------------------------------------

/// The lines `Closed:` in the output of `clean`, in sequence.
fn closed(out: &str) -> Vec<&str> {
    let own = |l: &&str| l.starts_with("Closed:");
    let mut lines: Vec<&str> = out.lines().filter(own).collect();
    lines.sort_unstable();
    lines
}

/// The line of `clean` for a run with an open fault.
fn line_for(run: &Path) -> String {
    let end = "Its fault no longer holds the automatic start.";
    format!("Closed: {}. {end}", id(run))
}

/// Two runs have an open fault. The others are a complete run, a run that the
/// person stopped, a task run of a complete goal, and a run that waits.
#[test]
fn clean_names_each_run_with_an_open_fault_and_no_other_run() {
    let dir = project();
    let runs = [(); 6].map(|()| start(&dir, &OTHER));
    let [one, two, done, stopped, task, _waits] = runs;
    yes(&dir, &done);
    has_status(&done, "Done");
    good(&dir, &["stop", id(&stopped)]);
    for run in [&one, &two, &task] {
        fault(&dir, run);
    }
    let mut own = state(&task);
    own["goal"] = json!(id(&done));
    fs::write(task.join("state.json"), own.to_string()).unwrap();
    put(&dir, FIRST);
    let line = last_line(&dir);
    assert!(line.contains("held, "), "{line}");

    let (out, _) = good(&dir, &AUTO_CLEAN);
    let mut wanted = [line_for(&one), line_for(&two)];
    wanted.sort();
    assert_eq!(closed(&out), wanted, "{out}");
    let end = out.lines().next_back().unwrap_or_default();
    assert!(end.starts_with("Freed:"), "{out}");
    assert_eq!(queued(&dir), [FIRST], "clean started a task");
    assert_eq!(last_line(&dir), on(1));

    let (out, _) = good(&dir, &AUTO_CLEAN);
    assert_eq!(closed(&out), Vec::<String>::new(), "the second time");
    good(&dir, &AUTO_START);
    assert_eq!(queued(&dir), Vec::<String>::new(), "no start");
}

#[test]
fn clean_with_a_run_id_closes_only_that_fault() {
    let (dir, one) = with_fault();
    let two = start(&dir, &OTHER);
    fault(&dir, &two);
    put(&dir, FIRST);
    let args = [&AUTO_CLEAN[..], &[id(&one)]].concat();
    let (out, _) = good(&dir, &args);
    assert_eq!(closed(&out), [line_for(&one)], "{out}");
    holds(&dir, &two);
}

/// The usual sheet has no line `auto_start`. Then that sheet is not good.
#[test]
fn clean_with_no_automatic_start_closes_and_prints_no_line() {
    for bad in [false, true] {
        let (dir, run) = with_fault();
        if bad {
            fs::write(dir.join(SHEET), "auto_start: 1\n").unwrap();
        }
        let (out, _) = good(&dir, &["clean"]);
        assert_eq!(closed(&out), Vec::<String>::new(), "bad: {bad}");
        let events = read(&run.join("events.jsonl"));
        let last = events.lines().next_back().unwrap_or_default();
        assert!(last.contains("\"closed\""), "bad: {bad}: {last}");
        assert_eq!(last_line(&dir), on(0), "bad: {bad}");
    }
}

/// `clean` can read the events, but it cannot write into the file. The run has
/// no folder that `clean` must keep, so the exit code is good.
#[test]
fn clean_that_cannot_write_the_event_does_not_end_the_hold() {
    let (dir, run) = with_fault();
    fs::remove_dir_all(run.join("work")).unwrap();
    put(&dir, FIRST);
    let events = run.join("events.jsonl");
    let mode = fs::Permissions::from_mode(0o444);
    fs::set_permissions(&events, mode).unwrap();
    let (out, err) = good(&dir, &AUTO_CLEAN);
    assert_eq!(closed(&out), Vec::<String>::new(), "{out}");
    let start = format!("Not closed: {}: ", id(&run));
    let line = err.lines().find(|l| l.starts_with(&start));
    let line = line.unwrap_or_else(|| panic!("no {start:?}: {err}"));
    for part in ["events.jsonl", "ermission denied"] {
        assert!(line.contains(part), "no {part:?}: {line}");
    }
    holds(&dir, &run);
}

/// An earlier version continued a closed run. It stopped with a fault again,
/// so the event `closed` comes before the last `stopped`.
#[test]
fn a_new_fault_after_the_close_holds_the_starts() {
    let (dir, run) = with_fault();
    good(&dir, &AUTO_CLEAN);
    assert_eq!(last_line(&dir), on(0));
    let resumed = json!({"step": "work", "by": "person"});
    log::event(&run, "resumed", resumed);
    let stopped = json!({"step": "work", "why": "problem"});
    log::event(&run, "stopped", stopped);
    put(&dir, FIRST);
    holds(&dir, &run);
}

// ---------------------------------------------------------------------
// The repair of a dead run
// ---------------------------------------------------------------------

/// The notebook says Running, but the command of the run is dead.
fn kill_run(run: &Path) {
    let path = run.join("state.json");
    let text = read(&path).replace("\"Waiting\"", "\"Running\"");
    fs::write(&path, text).unwrap();
    has_status(run, "Running");
    let mut gone = common::start(&mut Command::new("true"));
    gone.wait().unwrap();
    fs::write(run.join("lock"), gone.id().to_string()).unwrap();
}

/// Lets a run with a dead command have a live one: this test. The end of the
/// file frees its lock.
fn live_command(run: &Path) -> fs::File {
    let path = run.join("lock");
    fs::write(&path, std::process::id().to_string()).unwrap();
    let file = fs::File::open(&path).unwrap();
    file.lock().unwrap();
    file
}

/// Puts a FIFO at the path of a file. Gives the text of the file.
fn put_fifo(path: &Path) -> String {
    let text = read(path);
    let new = path.with_extension("fifo");
    let made = Command::new("mkfifo").arg(&new).status();
    assert!(made.is_ok_and(|s| s.success()), "mkfifo");
    fs::rename(&new, path).unwrap();
    text
}

/// Puts a plain file at the path of a FIFO. A command that has the FIFO open
/// keeps it.
fn put_plain(path: &Path, text: &str) {
    let new = path.with_extension("new");
    fs::write(&new, text).unwrap();
    fs::rename(&new, path).unwrap();
}

/// Opens the FIFO `$1` to write, and then makes the file `$2`. After a line on
/// its stdin, the shell writes the text `$3` into the FIFO and ends.
const WRITER: &str = r#"exec 3> "$1"; : > "$2"; read -r go && printf %s "$3" >&3"#;

/// A shell that has a FIFO open to write.
///
/// The test itself opens no FIFO. The tests of the other threads start
/// commands, and each new command has a copy of the open files of the test for
/// a moment. Such a copy keeps a FIFO open after the test closed it. The end of
/// this shell closes the FIFO at once.
struct Writer(common::Group);

impl Writer {
    /// Writes the text into the FIFO, and closes the FIFO.
    fn write(mut self) {
        let mut go = self.0.stdin.take().expect("the stdin");
        // A line, because a copy of the open pipe can delay its end.
        go.write_all(b"\n").expect("start the write");
        let child = &mut self.0;
        let mut status = None;
        let ready = || {
            status = child.try_wait().expect("read the shell");
            status.is_some()
        };
        common::wait_for(common::SILENCE, "a write", || 0, ready);
        assert!(status.is_some_and(|s| s.success()), "write the text");
    }
}

/// Opens a FIFO to write `text`. This open ends only when a command opens the
/// FIFO to read. So the test then knows where the command `live` is. That
/// command waits for the text until [`Writer::write`].
fn wait_for_reader(fifo: &Path, text: &str, live: &mut Started) -> Writer {
    let sign = fifo.with_extension("opened");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", WRITER, "sh"]).arg(fifo);
    command.arg(&sign).arg(text).stdin(Stdio::piped());
    let writer = Writer(common::start(&mut command));
    let mut found = false;
    let ready = || {
        // The next wait uses the same name, so the sign goes away here.
        found = fs::remove_file(&sign).is_ok();
        found || live.is_over()
    };
    common::wait_for(common::SILENCE, "a reader", || 0, ready);
    assert!(found, "the command did not read the file");
    writer
}

/// Reads the one line that a command adds to the FIFO. One event is one line,
/// so `head` ends after it and does not wait for the end of the FIFO. This
/// removes one place that waits for the end of a FIFO. The FIFO has no reader
/// after the end of `head`. [`Writer`] tells why the test does not open the
/// FIFO itself.
fn read_added(fifo: &Path) -> String {
    let mut command = Command::new("head");
    let output = common::output(command.args(["-n", "1"]).arg(fifo));
    assert!(output.status.success(), "head: {}", output.status);
    let text = String::from_utf8(output.stdout).expect("the text of the FIFO");
    let line = text.strip_suffix('\n');
    assert!(line.is_some_and(|l| !l.is_empty()), "no line: {text:?}");
    text
}

/// Holds the lock of the automatic starts. The end of the file frees it.
fn hold(dir: &Path) -> fs::File {
    let mut options = fs::OpenOptions::new();
    let options = options.append(true).create(true);
    let file = options.open(dir.join(LOCK)).unwrap();
    file.lock().unwrap();
    file
}

/// Tells if a command has the lock of the automatic starts.
fn start_lock_is_held(dir: &Path) -> bool {
    let mut options = fs::OpenOptions::new();
    let options = options.append(true).create(true);
    let file = options.open(dir.join(LOCK)).unwrap();
    let held = matches!(file.try_lock(), Err(fs::TryLockError::WouldBlock));
    // A copy of the open file in a new command does not keep the lock then.
    file.unlock().unwrap();
    held
}

/// Starts `auto-start` while the command `live` repairs the dead run `run`.
/// The repair wrote the status Stopped, and the event of the stop is not there.
///
/// The events of the run are a FIFO, so the repair waits at each read of them.
/// Their text is `text`. With the lock in the repair, the start waits for its
/// end. With no lock, the start ends first. Two runs can be at work, so one
/// position is free at each moment.
fn start_between_the_writes(dir: &Path, run: &Path, text: &str, mut live: Started) {
    let events = run.join("events.jsonl");

    // The event `repaired`: one read, and then one line more.
    wait_for_reader(&events, text, &mut live).write();
    let text = format!("{text}{}", read_added(&events));

    // The event `stopped`: the repair waits at the read.
    let writer = wait_for_reader(&events, &text, &mut live);
    has_status(run, "Stopped");
    put_plain(&events, &text);
    let held = start_lock_is_held(dir);
    let mut other = begin(dir, &AUTO_START);
    if !held {
        let over = || other.is_over();
        common::wait_for(common::SILENCE, "a start", || 0, over);
    }
    writer.write();
    live.settles();
    other.settles();
    assert_eq!(queued(dir), [FIRST], "a start during the repair");
    holds(dir, run);
}

/// The run is dead before the start of the command `words`.
fn start_during_the_repair(words: &[&str]) {
    let dir = project();
    let run = start(&dir, &OTHER);
    kill_run(&run);
    put(&dir, FIRST);
    let text = put_fifo(&run.join("events.jsonl"));
    let mut args = vec!["--sheet", AUTO];
    args.extend(words);
    if words != ["queue"] {
        args.push(id(&run));
    }
    let live = begin(&dir, &args);
    start_between_the_writes(&dir, &run, &text, live);
}

#[test]
fn no_task_starts_during_the_repair_of_queue() {
    start_during_the_repair(&["queue"]);
}

#[test]
fn no_task_starts_during_the_repair_of_status() {
    start_during_the_repair(&["status"]);
    start_during_the_repair(&["status", "--wait"]);
}

/// The run has a live command when the wait starts. It dies while the wait
/// reads the notebook, so only a later look of the wait can repair it. The
/// notebook is a FIFO, so the test knows that moment.
#[test]
fn no_task_starts_during_the_repair_in_the_wait_of_status() {
    let dir = project();
    let run = start(&dir, &OTHER);
    kill_run(&run);
    let command = live_command(&run);
    put(&dir, FIRST);
    let text = put_fifo(&run.join("events.jsonl"));
    let notebook = run.join("state.json");
    let running = put_fifo(&notebook);
    let args = ["--sheet", AUTO, "status", "--wait", id(&run)];
    let mut live = begin(&dir, &args);

    let writer = wait_for_reader(&notebook, &running, &mut live);
    let held = start_lock_is_held(&dir);
    assert!(!held, "the wait for a live run has the start lock");
    put_plain(&notebook, &running);
    kill_run(&run);
    drop(command);
    writer.write();
    start_between_the_writes(&dir, &run, &text, live);
}

/// The test holds the lock of the automatic starts until the end.
#[test]
fn with_no_dead_run_queue_and_status_do_not_wait_for_a_start() {
    let dir = project();
    let run = start(&dir, &OTHER);
    let lock = hold(&dir);
    good(&dir, &AUTO_QUEUE);
    good(&dir, &["--sheet", AUTO, "status", id(&run)]);
    drop(lock);
}

#[test]
fn with_no_line_a_repair_makes_no_start_lock() {
    let dir = project();
    let run = start(&dir, &OTHER);
    kill_run(&run);
    good(&dir, &["status", id(&run)]);
    has_status(&run, "Stopped");
    assert!(!dir.join(LOCK).exists(), "a start lock");
}

// ---------------------------------------------------------------------
// An error of the queue
// ---------------------------------------------------------------------

/// A folder in the queue is no task file. `status` shows the error.
#[test]
fn an_error_of_a_queue_entry_has_the_name_queue() {
    let dir = project();
    let run = start(&dir, &OTHER);
    fs::create_dir(dir.join(QUEUE).join("00-odd")).unwrap();
    good(&dir, &AUTO_START);
    let args = ["--sheet", AUTO, "status", id(&run)];
    let (out, _) = good(&dir, &args);
    let line = out.lines().find(|l| l.starts_with("Starts:"));
    let error = format!("queue: {QUEUE}/00-odd is not a plain file");
    let count = "Starts:   on, 1 of 2 runs at work";
    let wanted = format!("{count}. Error: {error}");
    assert_eq!(line, Some(wanted.as_str()), "{out}");
}

#[test]
fn an_error_of_the_queue_folder_has_the_name_queue() {
    let dir = project();
    let queue = dir.join(QUEUE);
    fs::remove_dir(&queue).unwrap();
    fs::write(&queue, "").unwrap();
    let cause = fs::read_dir(&queue).expect_err("a folder");
    good(&dir, &AUTO_START);
    let wanted = format!("queue: cannot read {QUEUE}: {cause}\n");
    assert_eq!(read(&dir.join(ERROR)), wanted);
}

// ---------------------------------------------------------------------
// An empty task file
// ---------------------------------------------------------------------

/// The texts of a task file with no task.
const EMPTY: [&str; 2] = ["", " \n\t\n"];

/// Puts the empty task file `FIRST` into the queue.
fn put_empty(dir: &Path, body: &str) {
    fs::write(dir.join(QUEUE).join(FIRST), body).unwrap();
}

#[test]
fn the_automatic_start_holds_an_empty_file_and_starts_the_next_task() {
    for body in EMPTY {
        let dir = project();
        put_empty(&dir, body);
        put(&dir, SECOND);
        let run = start(&dir, &AUTO_START);
        let task = state(&run)["task"].to_string();
        assert!(task.contains(SECOND), "{body:?}: {task}");
        assert_eq!(queued(&dir), [FIRST], "{body:?}");
        let (out, _) = good(&dir, &AUTO_QUEUE);
        let lines: Vec<&str> = out.lines().collect();
        let name = format!("{FIRST}  Files: not given");
        let held = "  Held: the file is empty";
        assert_eq!(lines, [name.as_str(), held, &on(1)], "{body:?}");
    }
}

#[test]
fn run_next_holds_an_empty_file_and_starts_the_next_task() {
    for body in EMPTY {
        let dir = project();
        put_empty(&dir, body);
        put(&dir, THIRD);
        let (out, _) = good(&dir, &NEXT);
        let held = format!("Held: {FIRST}: the file is empty");
        assert!(out.lines().any(|l| l == held), "{body:?}: {out}");
        assert_eq!(queued(&dir), [FIRST], "{body:?}");
    }
}

#[test]
fn run_next_with_only_an_empty_file_starts_no_run() {
    for body in EMPTY {
        let dir = project();
        put_empty(&dir, body);
        let (good, out, err) = begin(&dir, &NEXT).ends();
        assert!(!good, "{body:?}: {out}");
        let held = format!("Held: {FIRST}: the file is empty");
        assert!(out.lines().any(|l| l == held), "{body:?}: {out}");
        let cause = "each task of the queue is held";
        assert!(err.contains(cause), "{body:?}: {err}");
        assert_eq!(queued(&dir), [FIRST], "{body:?}");
        let runs = fs::read_dir(dir.join(RUNS));
        assert_eq!(runs.map_or(0, Iterator::count), 0, "{body:?}");
    }
}
