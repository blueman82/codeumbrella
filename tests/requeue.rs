//! Tests of `codeumbrella requeue`, and of the events `started` and
//! `closed` of the built command. No Claude, no Codex and no network.

use codeumbrella::log;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The folder of the factory in a project.
const HOME: &str = ".codeumbrella";

/// The queue folder of a project.
const QUEUE: &str = ".codeumbrella/queue";

/// A sheet with one question. A no at it stops the run.
const SHEET: &str = "start: ask\nsteps:\n  ask: {type: person}\n";

/// The name of the queue file, with a space and a `~`.
const NAME: &str = "02 flag~run.txt";

/// The task text, with no line end at its end.
const TASK: &str = "Add a flag.\nPurpose: Qtask \u{fc}.";

/// The words of the refusal of a run with no queue file name.
const NO_NAME: &str = "has no queue file name";

/// The fields of each event.
const BASE: [&str; 3] = ["seq", "time", "event"];

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The words of `run` of a text, with no check of the free space.
const TEXT: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The events of a queue run after a no at its question.
const STOPPED: [&str; 4] = ["started", "asked", "answered", "stopped"];

/// A project folder. A drop removes it.
struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What a refusal must keep.
struct Kept {
    files: BTreeMap<PathBuf, Vec<u8>>,
    events: Vec<String>,
    queue: Vec<String>,
    home: Vec<String>,
    runs: usize,
}

/// Starts the built command in `dir`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.output().unwrap()
}

/// `codeumbrella clean <id>` in `dir`, with its temp folder in `dir/tmp`.
fn clean(dir: &Path, id: &str) -> Output {
    let temp = dir.join("tmp");
    fs::create_dir_all(&temp).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["clean", id]).current_dir(dir);
    command.env("TMPDIR", temp);
    command.env_remove("CLAUDE_CODE_TMPDIR");
    command.output().unwrap()
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Fails if the standard output has no line that is `want`.
fn has(o: &Output, want: &str) {
    let text = String::from_utf8_lossy(&o.stdout);
    let found = text.lines().any(|l| l == want);
    assert!(found, "no line {want:?} in:\n{}", all(o));
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let text = String::from_utf8_lossy(&o.stdout);
    let line = text.lines().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", all(o)));
    line["Run:".len()..].trim().to_owned()
}

/// A new project after `init`, with the sheet of one question.
fn project() -> Project {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-requeue-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dir = fs::canonicalize(&dir).unwrap();
    let o = cu(&dir, &["init"]);
    assert!(o.status.success(), "{}", all(&o));
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, SHEET).unwrap();
    Project(dir)
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// The count of the run folders of the project.
fn run_count(dir: &Path) -> usize {
    let runs = dir.join(".codeumbrella/runs");
    fs::read_dir(runs).map_or(0, Iterator::count)
}

/// Puts a task file into the queue of the project.
fn put(dir: &Path, name: &str, body: &str) {
    let queue = dir.join(QUEUE);
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join(name), body).unwrap();
}

/// The names in the folder `path`, in sequence.
fn names(path: &Path) -> Vec<String> {
    let Ok(found) = fs::read_dir(path) else {
        return Vec::new();
    };
    let name = |e: fs::DirEntry| e.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = found.map(|e| name(e.unwrap())).collect();
    names.sort();
    names
}

/// The names in the queue folder, in sequence.
fn queued(dir: &Path) -> Vec<String> {
    names(&dir.join(QUEUE))
}

/// The lines of `events.jsonl` in the run folder `run`.
fn events(run: &Path) -> Vec<Value> {
    let path = run.join("events.jsonl");
    let found = fs::read_to_string(path).unwrap_or_default();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    found.lines().map(parse).collect()
}

/// The field `event` of each line of `events.jsonl`.
fn kinds(run: &Path) -> Vec<String> {
    let lines = events(run);
    let name = |l: &Value| l["event"].as_str().unwrap_or_default().to_owned();
    lines.iter().map(name).collect()
}

/// The count of the events with the name `name`.
fn count(run: &Path, name: &str) -> usize {
    kinds(run).iter().filter(|k| *k == name).count()
}

/// The names of the fields of one line.
fn keys(line: &Value) -> BTreeSet<String> {
    let map = line.as_object().expect("an object");
    map.keys().cloned().collect()
}

/// The names of the fields of each event and the names in `extra`.
fn with(extra: &[&str]) -> BTreeSet<String> {
    let names = BASE.iter().chain(extra).copied();
    names.map(str::to_owned).collect()
}

/// Each file, link and folder of a run folder, with no `events.jsonl`.
fn snapshot(run: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![run.to_path_buf()];
    while let Some(path) = open.pop() {
        let meta = fs::symlink_metadata(&path).unwrap();
        let rel = path.strip_prefix(run).unwrap().to_path_buf();
        if meta.is_symlink() {
            let to = fs::read_link(&path).unwrap();
            found.insert(rel, to.into_os_string().into_encoded_bytes());
        } else if meta.is_dir() {
            for entry in fs::read_dir(&path).unwrap() {
                open.push(entry.unwrap().path());
            }
            found.insert(rel, Vec::new());
        } else if rel != Path::new("events.jsonl") {
            found.insert(rel, fs::read(&path).unwrap());
        }
    }
    found
}

fn keep(dir: &Path, run: &Path) -> Kept {
    Kept {
        files: snapshot(run),
        events: kinds(run),
        queue: queued(dir),
        home: names(&dir.join(HOME)),
        runs: run_count(dir),
    }
}

/// The command gave an error and changed nothing of `kept`.
fn refused(o: &Output, dir: &Path, run: &Path, kept: &Kept) {
    assert!(!o.status.success(), "{}", all(o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains("Requeued"), "{text}");
    assert_eq!(snapshot(run), kept.files, "{}", all(o));
    assert_eq!(kinds(run), kept.events, "{}", all(o));
    assert_eq!(queued(dir), kept.queue, "{}", all(o));
    assert_eq!(names(&dir.join(HOME)), kept.home, "{}", all(o));
    assert_eq!(run_count(dir), kept.runs, "{}", all(o));
}

/// `codeumbrella requeue <id>` gave an error, named the run id and
/// changed nothing.
fn requeue_refused(dir: &Path, id: &str, run: &Path) -> Output {
    let kept = keep(dir, run);
    let o = cu(dir, &["requeue", id]);
    refused(&o, dir, run, &kept);
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(error.contains(id), "no run id {id:?} in:\n{}", all(&o));
    o
}

/// The error text has the words of a run with no queue file name.
fn says_no_name(o: &Output) {
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(error.contains(NO_NAME), "{}", all(o));
}

/// Starts the queue file `NAME` with `run --next`. The run waits.
fn waiting_run(dir: &Path) -> String {
    put(dir, NAME, TASK);
    let o = cu(dir, &NEXT);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, "Status:   Waiting");
    let id = id(&o);
    let run = run_dir(dir, &id);
    assert_eq!(kinds(&run), ["started", "asked"]);
    id
}

/// A queue run that stopped after a no at its question.
fn stopped_run(dir: &Path) -> String {
    let id = waiting_run(dir);
    let o = cu(dir, &["answer", &id, "ask", "no", "Stop."]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, "Status:   Stopped");
    assert_eq!(kinds(&run_dir(dir, &id)), STOPPED);
    id
}

/// A run of a text that stopped after a no at its question.
fn stopped_text_run(dir: &Path) -> String {
    let o = cu(dir, &TEXT);
    assert!(o.status.success(), "{}", all(&o));
    let id = id(&o);
    let o = cu(dir, &["answer", &id, "ask", "no"]);
    has(&o, "Status:   Stopped");
    id
}

/// Writes the lines of `lines` as the event file of the run.
fn write_events(run: &Path, lines: &[Value]) {
    let text: Vec<String> = lines.iter().map(Value::to_string).collect();
    fs::write(run.join("events.jsonl"), text.join("\n") + "\n").unwrap();
}

/// Writes the events of the run again, with this `queue_file` in line 1.
fn set_queue_file(run: &Path, value: &Value) {
    let mut lines = events(run);
    lines[0]["queue_file"] = value.clone();
    write_events(run, &lines);
}

/// Writes the events of the run again, with only the events in `kept`.
fn only_events(run: &Path, kept: &[&str]) {
    let lines = events(run);
    let wanted = |l: &&Value| kept.iter().any(|k| l["event"] == *k);
    let lines: Vec<Value> = lines.iter().filter(wanted).cloned().collect();
    write_events(run, &lines);
}

/// The text of a queue file.
fn queue_file(dir: &Path, name: &str) -> Vec<u8> {
    fs::read(dir.join(QUEUE).join(name)).unwrap()
}

// ---------------------------------------------------------------------
// The event `started`
// ---------------------------------------------------------------------

#[test]
fn run_next_writes_started_with_the_tool_and_the_queue_file() {
    let p = project();
    let dir = &p.0;
    let id = waiting_run(dir);
    let run = run_dir(dir, &id);
    let lines = events(&run);
    let first = lines.first().expect("no event");
    assert_eq!(first["event"], "started");
    assert_eq!(first["seq"], 1);
    let time = first["time"].as_str().unwrap_or_default();
    assert!(time.ends_with('Z'), "{first}");
    assert_eq!(keys(first), with(&["tool", "queue_file"]));
    assert_eq!(first["tool"], "claude");
    assert_eq!(first["queue_file"], NAME);
    assert_eq!(kinds(&run), ["started", "asked"]);
}

#[test]
fn run_of_a_text_writes_started_with_a_null_queue_file() {
    let p = project();
    let dir = &p.0;
    let o = cu(dir, &TEXT);
    assert!(o.status.success(), "{}", all(&o));
    let run = run_dir(dir, &id(&o));
    let lines = events(&run);
    let first = lines.first().expect("no event");
    assert_eq!(first["event"], "started");
    assert_eq!(first["seq"], 1);
    assert_eq!(keys(first), with(&["tool", "queue_file"]));
    assert_eq!(first["tool"], "claude");
    assert!(first["queue_file"].is_null(), "{first}");
    assert_eq!(kinds(&run), ["started", "asked"]);
}

#[test]
fn started_has_the_tool_of_the_run() {
    let p = project();
    let dir = &p.0;
    let args = ["--tool", "codex", "--min-free-gb", "0", "run", "a task"];
    let o = cu(dir, &args);
    assert!(o.status.success(), "{}", all(&o));
    let lines = events(&run_dir(dir, &id(&o)));
    let first = lines.first().expect("no event");
    assert_eq!(first["event"], "started");
    assert_eq!(first["tool"], "codex");
    assert!(first["queue_file"].is_null(), "{first}");
}

#[test]
fn an_answer_writes_no_second_started() {
    let p = project();
    let dir = &p.0;
    let id = waiting_run(dir);
    let run = run_dir(dir, &id);
    let o = cu(dir, &["answer", &id, "ask", "yes"]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, "Status:   Done");
    assert_eq!(count(&run, "started"), 1);
    assert_eq!(kinds(&run)[0], "started");
}

#[test]
fn status_and_resume_write_no_second_started() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = cu(dir, &["status", &id]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(kinds(&run), STOPPED);
    let o = cu(dir, &["resume", &id]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(count(&run, "resumed"), 1, "{}", all(&o));
    assert_eq!(count(&run, "started"), 1, "{}", all(&o));
    assert_eq!(kinds(&run)[0], "started");
}

#[test]
fn clean_writes_no_second_started() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    // `clean` did its work on the stopped run.
    assert_eq!(count(&run, "closed"), 1, "{}", all(&o));
    assert_eq!(count(&run, "started"), 1, "{}", all(&o));
    assert_eq!(kinds(&run)[0], "started");
}

#[test]
fn queue_name_gives_null_for_a_name_that_is_not_utf8() {
    let name = OsStr::from_bytes(b"x\xff");
    assert_eq!(log::queue_name(name), Value::Null);
}

#[test]
fn queue_name_gives_a_utf8_name_as_a_string() {
    let name = OsStr::new(NAME);
    assert_eq!(log::queue_name(name), json!(NAME));
}

#[test]
fn a_queue_name_that_is_not_utf8_gives_no_queue_file_name() {
    let p = project();
    let dir = &p.0;
    let queue = dir.join(QUEUE);
    fs::create_dir_all(&queue).unwrap();
    let name = OsStr::from_bytes(b"03-bad\xff.txt");
    // Some file systems, such as APFS, refuse such a name. Then a run of
    // a text checks the same null value and the same refusal.
    let next = fs::write(queue.join(name), TASK).is_ok();
    let o = if next { cu(dir, &NEXT) } else { cu(dir, &TEXT) };
    assert!(o.status.success(), "{}", all(&o));
    let id = id(&o);
    let run = run_dir(dir, &id);
    let lines = events(&run);
    let first = lines.first().expect("no event");
    assert_eq!(first["event"], "started");
    assert_eq!(keys(first), with(&["tool", "queue_file"]));
    assert!(first["queue_file"].is_null(), "{first}");
    let o = cu(dir, &["answer", &id, "ask", "no"]);
    has(&o, "Status:   Stopped");
    let o = requeue_refused(dir, &id, &run);
    says_no_name(&o);
}

// ---------------------------------------------------------------------
// A good requeue
// ---------------------------------------------------------------------

#[test]
fn requeue_puts_the_task_back_under_its_name_and_writes_requeued() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    put(dir, "05-other.txt", "other");
    let kept = keep(dir, &run);
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert_eq!(text, format!("Requeued: {NAME}\n"));
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
    assert_eq!(queued(dir), [NAME, "05-other.txt"]);
    assert_eq!(queue_file(dir, "05-other.txt"), b"other");
    // No temp file stays, so the queue file has one hard link only.
    let meta = fs::symlink_metadata(dir.join(QUEUE).join(NAME)).unwrap();
    assert!(meta.is_file(), "{meta:?}");
    assert_eq!(meta.nlink(), 1);
    assert_eq!(names(&dir.join(HOME)), kept.home);
    assert_eq!(snapshot(&run), kept.files);
    assert_eq!(run_count(dir), kept.runs);
    let lines = events(&run);
    let last = lines.last().expect("no event");
    assert_eq!(last["event"], "requeued");
    assert_eq!(keys(last), with(&["queue_file"]));
    assert_eq!(last["queue_file"], NAME);
    assert_eq!(last["seq"], lines.len());
    let mut want = kept.events.clone();
    want.push("requeued".to_owned());
    assert_eq!(kinds(&run), want);
}

#[test]
fn requeue_removes_a_temp_file_from_before() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let kept = names(&dir.join(HOME));
    // A stop of the command left the temp file. It is a second link of
    // a different file.
    let old = dir.join("old.txt");
    fs::write(&old, "old").unwrap();
    let temp = dir.join(HOME).join(format!("requeue-{id}.tmp"));
    fs::hard_link(&old, &temp).unwrap();
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, &format!("Requeued: {NAME}"));
    assert!(fs::symlink_metadata(&temp).is_err(), "{}", all(&o));
    assert_eq!(names(&dir.join(HOME)), kept);
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
    let meta = fs::symlink_metadata(dir.join(QUEUE).join(NAME)).unwrap();
    assert_eq!(meta.nlink(), 1);
    assert_eq!(fs::read(&old).unwrap(), b"old");
    assert_eq!(fs::metadata(&old).unwrap().nlink(), 1);
    assert_eq!(kinds(&run).last().map(String::as_str), Some("requeued"));
}

#[test]
fn requeue_makes_the_queue_folder_if_it_is_not_there() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    fs::remove_dir_all(dir.join(QUEUE)).unwrap();
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    let meta = fs::symlink_metadata(dir.join(QUEUE)).unwrap();
    assert!(meta.is_dir(), "{meta:?}");
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
}

#[test]
fn requeue_works_after_clean() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, &format!("Requeued: {NAME}"));
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
    let found = kinds(&run);
    assert_eq!(found[found.len() - 2..], ["closed", "requeued"]);
}

#[test]
fn requeue_works_with_a_bad_sheet() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, "start: [\nsteps: 5\n").unwrap();
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, &format!("Requeued: {NAME}"));
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
}

#[test]
fn requeue_skips_a_line_that_is_not_json_before_started() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let path = run.join("events.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, format!("not json\n{text}")).unwrap();
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, &format!("Requeued: {NAME}"));
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
    let text = fs::read_to_string(&path).unwrap();
    let last = text.lines().last().expect("no line");
    let last: Value = serde_json::from_str(last).unwrap();
    assert_eq!(last["event"], "requeued");
    assert_eq!(last["queue_file"], NAME);
}

#[test]
fn requeue_works_with_no_stopped_and_no_requeued_event() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    only_events(&run, &["started", "asked", "answered"]);
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(queue_file(dir, NAME), TASK.as_bytes());
}

// ---------------------------------------------------------------------
// The refusals
// ---------------------------------------------------------------------

#[test]
fn requeue_refuses_a_run_that_is_not_stopped() {
    let p = project();
    let dir = &p.0;
    let id = waiting_run(dir);
    let run = run_dir(dir, &id);
    requeue_refused(dir, &id, &run);
    let o = cu(dir, &["answer", &id, "ask", "yes"]);
    assert!(o.status.success(), "{}", all(&o));
    has(&o, "Status:   Done");
    requeue_refused(dir, &id, &run);
}

#[test]
fn requeue_refuses_a_run_of_a_text_and_says_so() {
    let p = project();
    let dir = &p.0;
    let id = stopped_text_run(dir);
    let run = run_dir(dir, &id);
    // With a task file, only the queue file name is not there.
    fs::write(run.join("task.txt"), "a task").unwrap();
    let o = requeue_refused(dir, &id, &run);
    says_no_name(&o);
}

#[test]
fn requeue_refuses_a_run_of_a_text_with_no_task_file_and_says_so() {
    let p = project();
    let dir = &p.0;
    let id = stopped_text_run(dir);
    let run = run_dir(dir, &id);
    let _ = fs::remove_file(run.join("task.txt"));
    let o = requeue_refused(dir, &id, &run);
    says_no_name(&o);
}

#[test]
fn requeue_refuses_a_run_with_no_event_file() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    fs::remove_file(run.join("events.jsonl")).unwrap();
    let o = requeue_refused(dir, &id, &run);
    says_no_name(&o);
    assert!(!run.join("events.jsonl").exists());
}

#[test]
fn requeue_refuses_a_queue_file_that_is_not_a_string() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    for value in [Value::Null, json!(5), json!(["q.txt"])] {
        set_queue_file(&run, &value);
        let o = requeue_refused(dir, &id, &run);
        says_no_name(&o);
    }
}

#[test]
fn requeue_refuses_a_queue_file_that_is_not_one_plain_name() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let outside = dir.join("outside.txt");
    let full = outside.display().to_string();
    let bad = ["", ".", "..", "../x.txt", "a/b.txt", "a\nb.txt"];
    let more = ["a\tb.txt", "a\u{1b}b.txt", full.as_str()];
    for name in bad.iter().chain(&more) {
        set_queue_file(&run, &json!(name));
        requeue_refused(dir, &id, &run);
        assert!(!outside.exists(), "{name:?}");
        let up = dir.join(".codeumbrella/x.txt");
        assert!(!up.exists(), "{name:?}");
    }
}

#[test]
fn requeue_refuses_a_task_file_that_is_a_link() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let task = run.join("task.txt");
    let target = dir.join("target.txt");
    fs::write(&target, TASK).unwrap();
    fs::remove_file(&task).unwrap();
    symlink(&target, &task).unwrap();
    requeue_refused(dir, &id, &run);
    // A link to a folder.
    let folder = dir.join("target");
    fs::create_dir(&folder).unwrap();
    fs::remove_file(&task).unwrap();
    symlink(&folder, &task).unwrap();
    requeue_refused(dir, &id, &run);
}

#[test]
fn requeue_refuses_a_task_file_with_a_second_hard_link() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let second = dir.join("second.txt");
    fs::hard_link(run.join("task.txt"), &second).unwrap();
    requeue_refused(dir, &id, &run);
    assert_eq!(fs::read(&second).unwrap(), TASK.as_bytes());
}

#[test]
fn requeue_refuses_a_task_file_that_is_a_folder_or_not_there() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let task = run.join("task.txt");
    fs::remove_file(&task).unwrap();
    fs::create_dir(&task).unwrap();
    fs::write(task.join("x"), "x").unwrap();
    requeue_refused(dir, &id, &run);
    fs::remove_dir_all(&task).unwrap();
    requeue_refused(dir, &id, &run);
}

#[test]
fn requeue_refuses_a_name_that_the_queue_has() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    put(dir, NAME, "other");
    requeue_refused(dir, &id, &run);
    assert_eq!(queue_file(dir, NAME), b"other");
    // A link with that name, to a file that is not there.
    let entry = dir.join(QUEUE).join(NAME);
    fs::remove_file(&entry).unwrap();
    let target = dir.join("target.txt");
    symlink(&target, &entry).unwrap();
    requeue_refused(dir, &id, &run);
    assert!(!target.exists());
    let meta = fs::symlink_metadata(&entry).unwrap();
    assert!(meta.is_symlink(), "{meta:?}");
}

#[test]
fn requeue_refuses_a_queue_that_is_a_link_or_a_file() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let queue = dir.join(QUEUE);
    fs::remove_dir_all(&queue).unwrap();
    let other = dir.join("other");
    fs::create_dir(&other).unwrap();
    symlink(&other, &queue).unwrap();
    requeue_refused(dir, &id, &run);
    assert_eq!(fs::read_dir(&other).unwrap().count(), 0);
    fs::remove_file(&queue).unwrap();
    fs::write(&queue, "x").unwrap();
    requeue_refused(dir, &id, &run);
    assert_eq!(fs::read_to_string(&queue).unwrap(), "x");
}

#[test]
fn requeue_refuses_a_run_id_that_is_not_one_name() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let full = run.display().to_string();
    let inside = format!("{id}/../{id}");
    let bad = ["", ".", "..", "run-none", full.as_str(), inside.as_str()];
    for name in bad {
        requeue_refused(dir, name, &run);
    }
    // The good id works after these refusals.
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
}

#[test]
fn requeue_refuses_a_run_with_a_lock_and_names_status() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    fs::write(run.join("lock"), "1").unwrap();
    let o = requeue_refused(dir, &id, &run);
    assert_eq!(fs::read_to_string(run.join("lock")).unwrap(), "1");
    let error = String::from_utf8_lossy(&o.stderr);
    let status = format!("codeumbrella status {id}");
    assert!(error.contains(&status), "{}", all(&o));
    assert!(!error.contains("remove the file"), "{}", all(&o));
    // No text of the error of `Lock::take`.
    let take = "a different command works on this run";
    assert!(!error.contains(take), "{}", all(&o));
    assert!(!error.contains("If not,"), "{}", all(&o));
}

#[test]
fn requeue_refuses_a_second_requeue_of_the_same_stop() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    // `run --next` takes the copy out of the queue.
    fs::remove_file(dir.join(QUEUE).join(NAME)).unwrap();
    requeue_refused(dir, &id, &run);
    // `clean` adds `closed`. The requeue of the stop stays.
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    requeue_refused(dir, &id, &run);
    // A new stop after the requeue can go back to the queue.
    let resumed = json!({"step": "ask", "by": "person"});
    log::event(&run, "resumed", resumed);
    let stopped = json!({"step": "ask", "why": "person_no"});
    log::event(&run, "stopped", stopped);
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(queued(dir), [NAME]);
}

#[test]
fn requeue_refuses_a_requeued_run_with_no_stopped_event() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    only_events(&run, &["started", "asked", "answered"]);
    log::event(&run, "requeued", json!({"queue_file": NAME}));
    requeue_refused(dir, &id, &run);
}

#[test]
fn requeue_removes_the_queue_file_after_an_event_write_error() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let path = run.join("events.jsonl");
    let mut mode = fs::metadata(&path).unwrap().permissions();
    mode.set_mode(0o444);
    fs::set_permissions(&path, mode).unwrap();
    // A user that can write each file, such as root, cannot do this test.
    if fs::OpenOptions::new().append(true).open(&path).is_ok() {
        return;
    }
    let o = requeue_refused(dir, &id, &run);
    assert!(!dir.join(QUEUE).join(NAME).exists());
    let error = String::from_utf8_lossy(&o.stderr);
    // A full path or a path from the project folder is good.
    let want = format!(".codeumbrella/runs/{id}/events.jsonl");
    assert!(error.contains(&want), "no {want:?} in:\n{}", all(&o));
}

// ---------------------------------------------------------------------
// The event `closed`
// ---------------------------------------------------------------------

#[test]
fn clean_writes_closed_one_time_for_a_stopped_queue_run() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let lines = events(&run);
    let last = lines.last().expect("no event");
    assert_eq!(last["event"], "closed");
    assert_eq!(keys(last), with(&["by"]));
    assert_eq!(last["by"], "clean");
    assert_eq!(last["seq"], lines.len());
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let want = ["started", "asked", "answered", "stopped", "closed"];
    assert_eq!(kinds(&run), want);
}

#[test]
fn clean_requeue_and_clean_give_one_closed() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let o = cu(dir, &["requeue", &id]);
    assert!(o.status.success(), "{}", all(&o));
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let mut want = STOPPED.to_vec();
    want.extend(["closed", "requeued"]);
    assert_eq!(kinds(&run), want);
}

#[test]
fn clean_closes_a_new_stop_after_a_closed_stop() {
    let p = project();
    let dir = &p.0;
    let id = stopped_run(dir);
    let run = run_dir(dir, &id);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let stopped = json!({"step": "ask", "why": "person_no"});
    log::event(&run, "stopped", stopped);
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    assert_eq!(count(&run, "closed"), 2);
    let found = kinds(&run);
    assert_eq!(found.last().map(String::as_str), Some("closed"));
}

#[test]
fn clean_writes_no_closed_for_a_done_run() {
    let p = project();
    let dir = &p.0;
    let id = waiting_run(dir);
    let run = run_dir(dir, &id);
    let o = cu(dir, &["answer", &id, "ask", "yes"]);
    has(&o, "Status:   Done");
    let o = clean(dir, &id);
    assert!(o.status.success(), "{}", all(&o));
    let want = ["started", "asked", "answered", "done"];
    assert_eq!(kinds(&run), want);
}
