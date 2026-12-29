//! Tests of the event file `events.jsonl`, the heartbeat file `alive`
//! and the option `resume --by`. A simulated worker or a simulated
//! `claude` does the steps. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, anyhow};
use codeumbrella::engine::{Heartbeat, Job, Lock, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The id of each run of the library tests.
const ID: &str = "run-1796000000-0042";

/// The id of a run folder that a test writes by hand.
const RUN_ID: &str = "run-1796000000-0007";

/// The id of a second run folder that a test writes by hand.
const OTHER_ID: &str = "run-1796000000-0008";

/// The task of each run of the library tests.
const TASK: &str = "Add a flag.\nA second line.";

/// The fields of each event.
const BASE: [&str; 3] = ["seq", "time", "event"];

/// The `inspector` line of the test sheets.
const LINE: &str = "inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 200}\n";

/// One worker step.
const ONE: &str =
    "start: w\nsteps:\n  w: {role: builder, provider: claude, model: m, effort: low}\n";

/// One worker step with 2 tries. A bad result goes to the same step.
const TWICE: &str = "start: w\nsteps:\n  w: {role: builder, provider: claude, model: m, effort: low, max_tries: 2, on_bad: w}\n";

/// One question.
const ASK: &str = "start: ask\nsteps:\n  ask: {type: person}\n";

/// One question with a command that skips it.
const SKIP: &str = "start: ask\nsteps:\n  ask: {type: person, skip_if: [[true]]}\n";

/// A worker, then a question.
const WORK_ASK: &str = r"start: w
steps:
  w: {role: builder, provider: claude, model: m, effort: low, next: ask}
  ask: {type: person}
";

/// A planner writes the paper `spec`. A command then adds a file to it.
const CHANGED: &str = r"start: a
steps:
  a: {role: planner, provider: claude, model: m, effort: low, writes: [spec], next: c}
  c: {type: command, run: [[touch, 'FILE']], next: b}
  b: {role: builder, provider: claude, model: m, effort: low}
";

/// A summary of the inspector with the result "Start again".
const AGAIN: &str = "Start again: a new try.\nCause: computer: no network.";

/// A summary of the inspector with the result "For the person".
const PERSON: &str = "For the person: the disk is full.\nCause: computer: disk.";

/// Marks in the task, the summaries, the answer and the inspector lines.
const MARKS: [&str; 6] = ["Qtask", "Qsum", "Qans", "Qline", "Qcause", "Qproof"];

/// What the simulated worker gives in one try.
#[derive(Clone)]
struct Try {
    /// The `ok` of the result. `None` is a worker that broke.
    ok: Option<bool>,
    summary: String,
}

fn made(ok: Option<bool>, summary: &str) -> Try {
    let summary = summary.to_owned();
    Try { ok, summary }
}

fn good() -> Try {
    made(Some(true), "ran")
}

fn broke() -> Try {
    made(None, "")
}

/// A simulated worker. Each step has a list of tries. The last try of a
/// list comes again and again. A step with no list gives a good result.
#[derive(Default)]
struct Sim {
    tries: Mutex<BTreeMap<String, Vec<Try>>>,
}

impl Sim {
    fn set(&self, step: &str, tries: &[Try]) {
        let mut all = self.tries.lock().unwrap();
        all.insert(step.to_owned(), tries.to_vec());
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let file = job.dir.join("papers").join(paper).join("file.md");
            fs::write(file, job.step).unwrap();
        }
        let mut all = self.tries.lock().unwrap();
        let list = all.entry(job.step.to_owned()).or_default();
        let next = match list.len() {
            0 => good(),
            1 => list[0].clone(),
            _ => list.remove(0),
        };
        let Try { ok, summary } = next;
        let outcome = ok.map(|ok| Outcome { ok, summary });
        outcome.ok_or_else(|| anyhow!("the worker broke"))
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

/// A new empty folder, with the full path that the computer gives.
fn folder() -> common::TempDir {
    common::temp_folder("events")
}

fn sheet(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    graph
}

/// Starts a run of the sheet `text` in `dir` and does its steps.
fn start_in(dir: PathBuf, text: &str, task: &str, sim: &Sim) -> (Graph, Run) {
    let graph = sheet(text);
    let mut run = Run::start(dir, task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (graph, run)
}

fn start(text: &str, sim: &Sim) -> (Graph, Run, common::TempDir) {
    let dir = folder();
    let (graph, run) = start_in(dir.join(ID), text, TASK, sim);
    (graph, run, dir)
}

/// The lines of a JSONL file. A file that is not there has none.
fn jsonl(path: &Path) -> Vec<Value> {
    let found = fs::read_to_string(path).unwrap_or_default();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    found.lines().map(parse).collect()
}

/// The lines of `events.jsonl` in the run folder `dir`.
fn events(dir: &Path) -> Vec<Value> {
    jsonl(&dir.join("events.jsonl"))
}

/// The field `event` of each line, with no `started` line. A different
/// task writes that line.
fn kinds(lines: &[Value]) -> Vec<String> {
    let name = |l: &Value| l["event"].as_str().map(str::to_owned);
    let all = lines.iter().filter_map(name);
    all.filter(|n| n != "started").collect()
}

/// The names of the fields of one line.
fn keys(line: &Value) -> BTreeSet<String> {
    let map = line.as_object().expect("an object");
    map.keys().cloned().collect()
}

/// The names of the fields of each event and the names in `extra`.
fn with(extra: &[&str]) -> BTreeSet<String> {
    let all = BASE.iter().chain(extra).copied();
    all.map(str::to_owned).collect()
}

/// The text of one field of a line.
fn field(line: &Value, key: &str) -> String {
    line[key].as_str().unwrap_or_default().to_owned()
}

/// The time in a field, as the computer gives it.
fn when(value: &Value) -> SystemTime {
    let text = value.as_str().expect("a time");
    let time = OffsetDateTime::parse(text, &Rfc3339).unwrap();
    SystemTime::from(time)
}

/// The Unix time of this moment, in seconds.
fn unix_now() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap().as_secs_f64()
}

/// Each line has the next `seq`, and a UTC time of the last hour.
fn in_sequence(lines: &[Value]) {
    let now = SystemTime::now();
    for (n, line) in (1_u64..).zip(lines) {
        assert_eq!(line["seq"], n, "{line}");
        let text = field(line, "time");
        assert!(text.ends_with('Z'), "{line}");
        let age = now.duration_since(when(&line["time"]));
        let age = age.unwrap_or_default();
        assert!(age < Duration::from_secs(3600), "{line}");
    }
}

// ---------------------------------------------------------------------
// The function `log::event`
// ---------------------------------------------------------------------

#[test]
fn event_adds_seq_time_and_the_fields() {
    let dir = folder();
    log::event(&dir, "asked", json!({"step": "look_at_tests"}));
    log::event(&dir, "done", json!({}));
    let lines = events(&dir);
    assert_eq!(kinds(&lines), ["asked", "done"]);
    in_sequence(&lines);
    assert_eq!(lines[0]["step"], "look_at_tests");
    assert_eq!(keys(&lines[0]), with(&["step"]));
    assert_eq!(keys(&lines[1]), with(&[]));
}

#[test]
fn seq_counts_the_lines_that_are_there() {
    let dir = folder();
    let two = "{\"seq\":1}\n{\"seq\":2}\n";
    fs::write(dir.join("events.jsonl"), two).unwrap();
    log::event(&dir, "done", json!({}));
    let lines = events(&dir);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert_eq!(lines[2]["seq"], 3, "{lines:?}");
    assert_eq!(lines[2]["event"], "done");
}

#[test]
fn an_event_after_a_cut_line_starts_a_new_line() {
    let dir = folder();
    let path = dir.join("events.jsonl");
    fs::write(&path, "{\"seq\":1,\"event\":\"asked\"}").unwrap();
    log::event(&dir, "done", json!({}));
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.ends_with('\n'), "{text:?}");
    let lines = events(&dir);
    assert_eq!(lines.len(), 2, "{text:?}");
    assert_eq!(lines[1]["seq"], 2, "{text:?}");
    assert_eq!(lines[1]["event"], "done");
}

#[test]
fn an_event_that_cannot_be_written_does_not_stop_the_caller() {
    let dir = folder();
    let path = dir.join("events.jsonl");
    fs::create_dir(&path).unwrap();
    log::event(&dir, "done", json!({}));
    assert!(path.is_dir());
}

// ---------------------------------------------------------------------
// The events of a run
// ---------------------------------------------------------------------

#[test]
fn a_question_writes_asked_and_the_answer_writes_answered() {
    let worker = Sim::default();
    let (graph, mut run, _dir) = start(ASK, &worker);
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["asked"]);
    assert_eq!(lines[0]["step"], "ask");
    assert_eq!(keys(&lines[0]), with(&["step"]));
    run.answer(true, "Good.").unwrap();
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["asked", "answered"]);
    assert_eq!(keys(&lines[1]), with(&["step", "ok"]));
    assert_eq!(lines[1]["step"], "ask");
    assert_eq!(lines[1]["ok"], true);
    assert!(when(&lines[0]["time"]) <= when(&lines[1]["time"]));
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["asked", "answered", "done"]);
    assert_eq!(keys(&lines[2]), with(&[]));
    in_sequence(&lines);
}

#[test]
fn a_no_at_a_question_writes_stopped_with_person_no() {
    let worker = Sim::default();
    let (graph, mut run, _dir) = start(ASK, &worker);
    run.answer(false, "Change it.").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["asked", "answered", "stopped"]);
    assert_eq!(lines[1]["ok"], false);
    assert_eq!(keys(&lines[2]), with(&["step", "why"]));
    assert_eq!(lines[2]["step"], "ask");
    assert_eq!(lines[2]["why"], "person_no");
    in_sequence(&lines);
}

#[test]
fn a_skip_writes_skipped_and_asks_nothing() {
    let (_, run, _dir) = start(SKIP, &Sim::default());
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["skipped", "done"]);
    assert_eq!(keys(&lines[0]), with(&["step"]));
    assert_eq!(lines[0]["step"], "ask");
    in_sequence(&lines);
}

/// The run stopped at `at` for a problem, and the last event says so.
fn stopped_for_a_problem(run: &Run, at: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let lines = events(&run.dir);
    let last = lines.last().expect("no event");
    assert_eq!(field(last, "event"), "stopped", "{lines:?}");
    assert_eq!(keys(last), with(&["step", "why"]));
    assert_eq!(field(last, "step"), at);
    assert_eq!(field(last, "why"), "problem");
    in_sequence(&lines);
}

#[test]
fn a_problem_with_no_inspector_writes_stopped_with_problem() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    let (_, run, _dir) = start(ONE, &worker);
    stopped_for_a_problem(&run, "w");
    assert_eq!(kinds(&events(&run.dir)), ["stopped"]);
}

#[test]
fn a_step_at_its_max_tries_writes_stopped_with_problem() {
    let worker = Sim::default();
    worker.set("w", &[made(Some(false), "bad")]);
    let (_, run, _dir) = start(TWICE, &worker);
    stopped_for_a_problem(&run, "w");
    assert_eq!(kinds(&events(&run.dir)), ["stopped"]);
}

#[test]
fn a_stop_for_the_person_writes_stopped_with_problem() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[made(Some(true), PERSON)]);
    let (_, run, _dir) = start(&format!("{LINE}{ONE}"), &worker);
    stopped_for_a_problem(&run, "w");
    assert_eq!(kinds(&events(&run.dir)), ["stopped"]);
}

#[test]
fn a_start_again_writes_resumed_by_the_inspector() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[made(Some(true), AGAIN)]);
    let (_, run, _dir) = start(&format!("{LINE}{ONE}"), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let lines = events(&run.dir);
    assert_eq!(kinds(&lines), ["stopped", "resumed", "done"]);
    assert_eq!(keys(&lines[0]), with(&["step", "why"]));
    assert_eq!(lines[0]["step"], "w");
    assert_eq!(lines[0]["why"], "problem");
    assert_eq!(keys(&lines[1]), with(&["step", "by"]));
    assert_eq!(lines[1]["step"], "w");
    assert_eq!(lines[1]["by"], "inspector");
    in_sequence(&lines);
}

#[test]
fn a_start_again_at_the_limit_of_starts_writes_no_resumed() {
    let worker = Sim::default();
    worker.set("w", &[broke()]);
    worker.set("inspect", &[made(Some(true), AGAIN)]);
    let (_, run, _dir) = start(&format!("{LINE}{ONE}"), &worker);
    stopped_for_a_problem(&run, "w");
    let pair = ["stopped", "resumed"];
    let mut want: Vec<&str> = pair.repeat(3);
    want.push("stopped");
    assert_eq!(kinds(&events(&run.dir)), want);
}

#[test]
fn a_start_again_after_a_changed_paper_writes_no_resumed() {
    let top = folder();
    let dir = top.join(ID);
    let file = dir.join("papers/spec/more.md");
    let text = CHANGED.replace("FILE", &file.display().to_string());
    let worker = Sim::default();
    worker.set("inspect", &[made(Some(true), AGAIN)]);
    let text = format!("{LINE}{text}");
    let (_, run) = start_in(dir, &text, TASK, &worker);
    stopped_for_a_problem(&run, "b");
    assert_eq!(kinds(&events(&run.dir)), ["stopped"]);
}

#[test]
fn no_event_holds_the_task_a_summary_an_answer_or_a_cause() {
    let task = "Qtask one.\nQtask two.";
    let worker = Sim::default();
    worker.set("w", &[made(Some(true), "Qsum one")]);
    let top = folder();
    let dir = top.join(ID);
    let (graph, mut run) = start_in(dir, WORK_ASK, task, &worker);
    run.answer(false, "Qans").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    let first = run.dir.join("events.jsonl");
    assert_eq!(kinds(&events(&run.dir)), ["asked", "answered", "stopped"]);
    // A stop that the inspector looks at.
    let said = "For the person: Qline.\nCause: Qcause.\nProof: Qproof.";
    let worker = Sim::default();
    worker.set("w", &[made(Some(false), "Qsum two")]);
    worker.set("inspect", &[made(Some(true), said)]);
    let top = folder();
    let dir = top.join(ID);
    let text = format!("{LINE}{ONE}");
    let (_, run) = start_in(dir, &text, task, &worker);
    assert_eq!(kinds(&events(&run.dir)), ["stopped"]);
    let second = run.dir.join("events.jsonl");
    for path in [first, second] {
        let found = fs::read_to_string(&path).unwrap();
        for mark in MARKS {
            assert!(!found.contains(mark), "{mark}: {found}");
        }
    }
}

#[test]
fn the_log_and_the_record_get_no_event() {
    let worker = Sim::default();
    worker.set("w", &[broke(), good()]);
    worker.set("inspect", &[made(Some(true), AGAIN)]);
    let (_, run, _dir) = start(&format!("{LINE}{ONE}"), &worker);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let steps = jsonl(&run.dir.join("log.jsonl"));
    assert_eq!(steps.len(), 2, "{steps:?}");
    let record = jsonl(&run.dir.join("inspector.jsonl"));
    assert_eq!(record.len(), 1, "{record:?}");
    for line in steps.iter().chain(&record) {
        assert!(line.get("event").is_none(), "{line}");
        assert!(line.get("seq").is_none(), "{line}");
    }
    // A run with no stop has no record.
    let worker = Sim::default();
    let (graph, mut run, _dir) = start(ASK, &worker);
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert!(!run.dir.join("inspector.jsonl").exists());
    assert_eq!(kinds(&events(&run.dir)), ["asked", "answered", "done"]);
}

#[test]
fn a_run_goes_on_when_the_event_file_cannot_be_written() {
    let graph = sheet(WORK_ASK);
    let top = folder();
    let dir = top.join(ID);
    let mut run = Run::start(dir, TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::create_dir(run.dir.join("events.jsonl")).unwrap();
    let worker = Sim::default();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let steps = jsonl(&run.dir.join("log.jsonl"));
    assert_eq!(steps.len(), 2, "{steps:?}");
    assert!(run.dir.join("events.jsonl").is_dir());
}

// ---------------------------------------------------------------------
// The heartbeat and the lock
// ---------------------------------------------------------------------

/// Waits for a file.
fn comes(path: &Path) {
    common::wait_for(common::SILENCE, "the file alive", || 0, || path.exists());
}

/// The number in the file `alive`. A write can be in progress, so it
/// reads the file some times.
fn seconds_in(path: &Path) -> f64 {
    for _ in 0..12_000 {
        let text = fs::read_to_string(path).unwrap_or_default();
        if let Ok(n) = text.trim().parse::<f64>() {
            return n;
        }
        thread::sleep(Duration::from_millis(10));
    }
    panic!("no number in {}", path.display());
}

/// The count of the reads of `counting_clock`.
static TICKS: AtomicU64 = AtomicU64::new(0);

/// A clock that gives the count of its reads as the seconds.
fn counting_clock() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(TICKS.fetch_add(1, Ordering::SeqCst))
}

/// 130 ticks of 10 milliseconds take some seconds, also on a busy computer. A
/// heartbeat with its own interval of 1 second or more does not get there.
#[test]
fn the_heartbeat_changes_alive_on_each_tick() {
    let dir = folder();
    let path = dir.join("alive");
    let beat = Heartbeat::start_with_clock(&dir, Duration::from_millis(10), counting_clock);
    comes(&path);
    let end = Instant::now() + common::SILENCE;
    while seconds_in(&path) < 130.0 {
        assert!(
            Instant::now() < end,
            "the heartbeat is slower than its interval"
        );
        thread::sleep(Duration::from_millis(10));
    }
    drop(beat);
}

#[test]
fn the_heartbeat_writes_at_once_and_ends_at_once() {
    let dir = folder();
    let path = dir.join("alive");
    let beat = Heartbeat::start(&dir, Duration::from_secs(600));
    comes(&path);
    let start = Instant::now();
    drop(beat);
    let took = start.elapsed();
    assert!(took < Duration::from_secs(120), "{took:?}");
}

#[test]
fn the_heartbeat_writes_nothing_after_its_end() {
    let dir = folder();
    let path = dir.join("alive");
    let beat = Heartbeat::start(&dir, Duration::from_millis(20));
    comes(&path);
    drop(beat);
    fs::remove_file(&path).ok();
    thread::sleep(Duration::from_millis(300));
    assert!(!path.exists(), "a write after the end");
}

#[test]
fn a_heartbeat_with_no_folder_does_not_stop_the_command() {
    let top = folder();
    let dir = top.join("gone");
    let beat = Heartbeat::start(&dir, Duration::from_millis(20));
    thread::sleep(Duration::from_millis(100));
    drop(beat);
    assert!(!dir.join("alive").exists());
}

#[test]
fn the_end_of_the_lock_removes_alive() {
    let dir = folder();
    let lock = Lock::take(&dir).unwrap();
    fs::write(dir.join("alive"), "1").unwrap();
    drop(lock);
    assert!(!dir.join("lock").exists());
    assert!(!dir.join("alive").exists());
}

// ---------------------------------------------------------------------
// The built command
// ---------------------------------------------------------------------

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// The built command, with the simulated tools first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    common::simulated_ps(&tools);
    let bin = dir.join("bin").display().to_string();
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{old}"));
    command.output().expect("start codeumbrella")
}

/// `codeumbrella clean` in `dir`, with its temp folder in `dir/tmp`.
fn clean(dir: &Path) -> Output {
    let temp = dir.join("tmp");
    fs::create_dir_all(&temp).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.arg("clean").current_dir(dir).env("TMPDIR", temp);
    command.env_remove("CLAUDE_CODE_TMPDIR");
    command.output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Fails if the standard output has no line that is `want`.
fn has(o: &Output, want: &str) {
    let text = String::from_utf8_lossy(&o.stdout);
    let found = text.lines().any(|l| l == want);
    assert!(found, "no line {want:?} in:\n{}", out(o));
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let text = String::from_utf8_lossy(&o.stdout);
    let line = text.lines().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", out(o)));
    line["Run:".len()..].trim().to_owned()
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// The simulated `claude`. `BIN` is its folder. It counts its calls.
/// It copies the file `alive` of the run folder to `alive.<call>`.
/// The call `c` prints the file `step.<c>`, or the file `step.last`.
const CLAUDE: &str = r#"c=0
[ ! -f "BIN/count" ] || c=$(cat "BIN/count")
c=$((c + 1))
echo "$c" > "BIN/count"
[ ! -f ../alive ] || cp ../alive "BIN/alive.$c"
f="BIN/step.$c"
[ -f "$f" ] || f="BIN/step.last"
cat "$f""#;

/// A sheet: copy, a worker, a question, a second worker.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: first
  first:
    role: builder
    provider: claude
    model: m
    effort: low
    next: ask
  ask:
    type: person
    next: second
  second:
    role: builder
    provider: claude
    model: m
    effort: low
";

/// The words of `run` with no check of the free disk space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// A result line of `claude` with an error.
const ERROR: &str = concat!(
    r#"{"type":"result","is_error":true,"#,
    r#""result":"ENOTFOUND api","total_cost_usd":0.25}"#,
    "\n",
);

/// A good result line of `claude` with this summary.
fn reply(summary: &str) -> String {
    let result = json!({"ok": true, "summary": summary});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": result,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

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
    common::simulated_ps(&tools);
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

/// The simulated `claude` found `alive` at its call `call`. The file
/// held a Unix time of the last minutes.
fn saw_alive(dir: &Path, call: u32) {
    let path = dir.join(format!("bin/alive.{call}"));
    assert!(path.exists(), "no alive at the call {call}");
    let text = fs::read_to_string(&path).unwrap();
    let n: f64 = text.trim().parse().expect("a number");
    assert!((unix_now() - n).abs() < 600.0, "{text}");
}

#[test]
fn run_answer_and_resume_keep_alive_while_they_work() {
    let dir = project();
    put(&dir, "step.1", &reply("one"));
    put(&dir, "step.2", ERROR);
    put(&dir, "step.last", &reply("done"));
    let o = cu(&dir, &RUN);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Waiting");
    let id = id(&o);
    let run = run_dir(&dir, &id);
    saw_alive(&dir, 1);
    assert!(!run.join("alive").exists(), "alive stays after run");
    let o = cu(&dir, &["answer", &id, "ask", "yes"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    saw_alive(&dir, 2);
    assert!(!run.join("alive").exists(), "alive stays after answer");
    let o = cu(&dir, &["resume", &id]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Done");
    saw_alive(&dir, 3);
    assert!(!run.join("alive").exists(), "alive stays after resume");
    let lines = events(&run);
    let want = ["asked", "answered", "stopped", "resumed", "done"];
    assert_eq!(kinds(&lines), want);
    in_sequence(&lines);
    let stop = lines.iter().find(|l| l["event"] == "stopped");
    let stop = stop.expect("no stopped");
    assert_eq!(stop["step"], "second");
    assert_eq!(stop["why"], "problem");
    let resumed = lines.iter().find(|l| l["event"] == "resumed");
    let resumed = resumed.expect("no resumed");
    assert_eq!(keys(resumed), with(&["step", "by"]));
    assert_eq!(resumed["step"], "second");
    assert_eq!(resumed["by"], "person");
}

/// A project with a run that stopped at the step `first`. Gives the
/// project folder and the run id.
fn stopped_run() -> (common::TempDir, String) {
    let dir = project();
    put(&dir, "step.1", ERROR);
    put(&dir, "step.last", &reply("done"));
    let o = cu(&dir, &RUN);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    let id = id(&o);
    (dir, id)
}

#[test]
fn resume_by_chat_writes_by_chat() {
    let (dir, id) = stopped_run();
    let o = cu(&dir, &["resume", &id, "--by", "chat"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Waiting");
    let lines = events(&run_dir(&dir, &id));
    assert_eq!(kinds(&lines), ["stopped", "resumed", "asked"]);
    in_sequence(&lines);
    let resumed = lines.iter().find(|l| l["event"] == "resumed");
    let resumed = resumed.expect("no resumed");
    assert_eq!(keys(resumed), with(&["step", "by"]));
    assert_eq!(resumed["step"], "first");
    assert_eq!(resumed["by"], "chat");
}

#[test]
fn resume_refuses_a_by_that_it_does_not_know() {
    let (dir, id) = stopped_run();
    let run = run_dir(&dir, &id);
    let before = fs::read(run.join("state.json")).unwrap();
    for value in ["robot", "inspector", ""] {
        let o = cu(&dir, &["resume", &id, "--by", value]);
        assert!(!o.status.success(), "{value}: {}", out(&o));
        assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
        assert_eq!(kinds(&events(&run)), ["stopped"]);
    }
}

#[test]
fn an_answer_goes_on_when_the_event_file_is_a_folder() {
    let dir = project();
    put(&dir, "step.last", &reply("done"));
    let o = cu(&dir, &RUN);
    has(&o, "Status:   Waiting");
    let id = id(&o);
    let file = run_dir(&dir, &id).join("events.jsonl");
    fs::remove_file(&file).ok();
    fs::create_dir(&file).unwrap();
    let o = cu(&dir, &["answer", &id, "ask", "yes"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Done");
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(error.contains("events.jsonl"), "{error}");
}

// ---------------------------------------------------------------------
// The repair, `stop` and `clean`, on run folders that a test writes
// ---------------------------------------------------------------------

/// A notebook with this status at the step `build`.
fn notebook(status: &str) -> Value {
    json!({
        "task": "a task",
        "status": status,
        "at": "build",
        "note": "",
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null
    })
}

/// Writes the notebook `value` as the run `id` in the folder `dir`.
fn write_run(dir: &Path, id: &str, value: &Value) -> PathBuf {
    let run = run_dir(dir, id);
    fs::create_dir_all(&run).unwrap();
    let text = serde_json::to_string_pretty(value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

/// The number of a command that is dead and collected.
fn dead_number() -> String {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id().to_string()
}

/// Sets the time of the last change of a file.
fn set_time(path: &Path, time: SystemTime) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// A time in whole seconds after the start of Unix time.
fn past(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

#[test]
fn the_repair_writes_repaired_and_stopped_with_the_two_times() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Running"));
    fs::write(run.join("lock"), dead_number()).unwrap();
    fs::write(run.join("alive"), "1780000000").unwrap();
    let alive = past(1_780_000_000);
    let saved = past(1_780_000_100);
    set_time(&run.join("alive"), alive);
    set_time(&run.join("state.json"), saved);
    let o = cu(&dir, &["status", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    assert!(!run.join("alive").exists(), "alive stays");
    assert!(!run.join("lock").exists(), "lock stays");
    let lines = events(&run);
    assert_eq!(kinds(&lines), ["repaired", "stopped"]);
    in_sequence(&lines);
    let fields = ["step", "last_save", "last_alive"];
    assert_eq!(keys(&lines[0]), with(&fields));
    assert_eq!(lines[0]["step"], "build");
    assert_eq!(when(&lines[0]["last_alive"]), alive);
    assert_eq!(when(&lines[0]["last_save"]), saved);
    assert_eq!(keys(&lines[1]), with(&["step", "why"]));
    assert_eq!(lines[1]["step"], "build");
    assert_eq!(lines[1]["why"], "kill");
}

#[test]
fn a_repair_with_no_alive_file_gives_null() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Running"));
    fs::write(run.join("lock"), dead_number()).unwrap();
    let o = cu(&dir, &["status", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    let lines = events(&run);
    assert_eq!(kinds(&lines), ["repaired", "stopped"]);
    let fields = ["step", "last_save", "last_alive"];
    assert_eq!(keys(&lines[0]), with(&fields));
    assert!(lines[0]["last_alive"].is_null(), "{}", lines[0]);
    assert!(lines[0]["last_save"].is_string(), "{}", lines[0]);
}

#[test]
fn a_repair_of_a_waiting_run_writes_no_event_and_removes_alive() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Waiting"));
    fs::write(run.join("lock"), dead_number()).unwrap();
    fs::write(run.join("alive"), "1").unwrap();
    let o = cu(&dir, &["status", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Waiting");
    assert!(!run.join("lock").exists(), "lock stays");
    assert!(!run.join("alive").exists(), "alive stays");
    assert_eq!(events(&run), Vec::<Value>::new());
}

/// Makes `alive` a folder with a file, so no `remove_file` can remove it.
fn fixed_alive(run: &Path) {
    let alive = run.join("alive");
    fs::create_dir(&alive).unwrap();
    fs::write(alive.join("x"), "1").unwrap();
}

/// The status in the notebook of a run folder.
fn status_of(run: &Path) -> String {
    let text = fs::read_to_string(run.join("state.json")).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    field(&value, "status")
}

#[test]
fn a_repair_goes_on_when_alive_cannot_be_removed() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Running"));
    fs::write(run.join("lock"), dead_number()).unwrap();
    fixed_alive(&run);
    let o = cu(&dir, &["status", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    assert_eq!(status_of(&run), "Stopped");
    assert!(!run.join("lock").exists(), "lock stays");
    let lines = events(&run);
    assert_eq!(kinds(&lines), ["repaired", "stopped"]);
    assert_eq!(lines[1]["why"], "kill");
    // A second status changes nothing.
    let o = cu(&dir, &["status", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(kinds(&events(&run)), ["repaired", "stopped"]);
}

#[test]
fn stop_goes_on_when_alive_cannot_be_removed() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Running"));
    fixed_alive(&run);
    let o = cu(&dir, &["stop", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    assert_eq!(status_of(&run), "Stopped");
    let lines = events(&run);
    assert_eq!(kinds(&lines), ["stopped"]);
    assert_eq!(lines[0]["why"], "person_stop");
}

#[test]
fn stop_writes_stopped_with_person_stop() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Running"));
    fs::write(run.join("alive"), "1").unwrap();
    let o = cu(&dir, &["stop", RUN_ID]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Stopped");
    assert!(!run.join("alive").exists(), "alive stays");
    let lines = events(&run);
    assert_eq!(kinds(&lines), ["stopped"]);
    in_sequence(&lines);
    assert_eq!(keys(&lines[0]), with(&["step", "why"]));
    assert_eq!(lines[0]["step"], "build");
    assert_eq!(lines[0]["why"], "person_stop");
}

#[test]
fn clean_writes_closed_one_time_for_a_stopped_run() {
    let dir = folder();
    let stopped = write_run(&dir, RUN_ID, &notebook("Stopped"));
    let done = write_run(&dir, OTHER_ID, &notebook("Done"));
    let o = clean(&dir);
    assert!(o.status.success(), "{}", out(&o));
    let lines = events(&stopped);
    assert_eq!(kinds(&lines), ["closed"]);
    in_sequence(&lines);
    assert_eq!(keys(&lines[0]), with(&["by"]));
    assert_eq!(lines[0]["by"], "clean");
    assert!(!done.join("events.jsonl").exists());
    // A second clean adds no line.
    let o = clean(&dir);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(kinds(&events(&stopped)), ["closed"]);
    assert!(stopped.join("events.jsonl").is_file());
}

#[test]
fn clean_writes_closed_when_closed_is_not_the_last_line() {
    let dir = folder();
    let run = write_run(&dir, RUN_ID, &notebook("Stopped"));
    log::event(&run, "closed", json!({"by": "clean"}));
    let resumed = json!({"step": "build", "by": "person"});
    log::event(&run, "resumed", resumed);
    let stopped = json!({"step": "build", "why": "problem"});
    log::event(&run, "stopped", stopped);
    let o = clean(&dir);
    assert!(o.status.success(), "{}", out(&o));
    let lines = events(&run);
    let all = ["closed", "resumed", "stopped", "closed"];
    assert_eq!(kinds(&lines), all);
    in_sequence(&lines);
    assert_eq!(keys(&lines[3]), with(&["by"]));
    assert_eq!(lines[3]["by"], "clean");
}
