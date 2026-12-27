//! Tests of the inspector with the real command. They use a simulated
//! `claude` and run folders that a test writes. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty folder. The path is the full one, as the computer gives it.
fn folder(name: &str) -> common::TempDir {
    common::temp_folder(&format!("insp-{name}"))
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

/// The real command, with the simulated tools first on the PATH.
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

/// The lines that the command printed on its standard output.
fn lines(o: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&o.stdout);
    text.lines().map(str::to_owned).collect()
}

/// Fails if the output has no line that is `want`.
fn has(o: &Output, want: &str) {
    let found = lines(o).iter().any(|l| l == want);
    assert!(found, "no line {want:?} in:\n{}", out(o));
}

/// Fails if a line of the output starts with `start`.
fn no_line(o: &Output, start: &str) {
    let found = lines(o).iter().any(|l| l.starts_with(start));
    assert!(!found, "a line starts with {start:?}:\n{}", out(o));
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let all = lines(o);
    let line = all.iter().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", out(o)));
    line["Run:".len()..].trim().to_owned()
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// The notebook of the run in `run`.
fn notebook(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The lines of the record of the run in `run`.
fn record(run: &Path) -> Vec<Value> {
    let path = run.join("inspector.jsonl");
    let found = fs::read_to_string(path).unwrap_or_default();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    found.lines().map(parse).collect()
}

/// The simulated `claude`. `BIN` is its folder. It counts the calls of the
/// inspector and the calls of each other step. The call with the number
/// `c` prints the file `<name>.<c>`, or the file `<name>.last`.
const CLAUDE: &str = r#"case "$(cat)" in
*'the step "inspect"'*) n=inspect ;;
*) n=step ;;
esac
c=0
[ ! -f "BIN/$n.count" ] || c=$(cat "BIN/$n.count")
c=$((c + 1))
echo "$c" > "BIN/$n.count"
p=""
for a in "$@"; do
  [ "$p" != "--settings" ] || printf '%s' "$a" > "BIN/$n.settings"
  p="$a"
done
f="BIN/$n.$c"
[ -f "$f" ] || f="BIN/$n.last"
cat "$f""#;

/// A sheet with the `inspector` line: copy, then one worker.
const SHEET: &str = r"start: copy
inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 200}
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: builder
    provider: claude
    model: m
    effort: low
";

/// A new project with the factory files, the sheet and the simulated tool.
fn project() -> common::TempDir {
    let dir = folder("cli");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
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

/// A result line of `claude` with this summary and a cost of 0.25 dollars.
fn reply(summary: &str) -> String {
    let out = json!({"ok": true, "summary": summary});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": out,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

/// A result line of `claude` with an error and a cost of 0.25 dollars.
const ERROR: &str = concat!(
    r#"{"type":"result","is_error":true,"#,
    r#""result":"ENOTFOUND api","total_cost_usd":0.25}"#,
    "\n",
);

/// A summary of the inspector with the result "Start again".
const AGAIN: &str = concat!(
    "Start again: the server gave no answer one time.\n",
    "Cause: computer: no network.\n",
    "Proof: the err file has ENOTFOUND.",
);

/// A summary of the inspector with the result "For the person".
const PERSON: &str = concat!(
    "For the person: the disk of the computer is full.\n",
    "Cause: computer: no free space.\n",
    "Proof: the err file has ENOSPC.",
);

/// The first line of `PERSON`.
const PERSON_LINE: &str = "For the person: the disk of the computer is full.";

/// The second line that a stopped run prints about `resume`.
const RESUME: &str = "Resume only after the person says yes. An AI must not give this approval.";

/// The words of `run` with no check of the free disk space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

// ---------------------------------------------------------------------
// A run with a simulated `claude`
// ---------------------------------------------------------------------

#[test]
fn the_command_starts_a_stopped_run_again() {
    let dir = project();
    put(&dir, "step.1", ERROR);
    put(&dir, "step.last", &reply("done"));
    put(&dir, "inspect.last", &reply(AGAIN));
    let o = cu(&dir, &RUN);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Done");
    no_line(&o, "Cause:");
    has(&o, "Workers:  3");
    has(&o, "Cost:     0.75 dollars");
    let run = run_dir(&dir, &id(&o));
    let file = run.join("inspector.jsonl");
    has(&o, &format!("Record:   {}", file.display()));
    let lines = record(&run);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0]["step"], "one");
    assert_eq!(lines[0]["result"], "start again");
    let state = notebook(&run);
    assert_eq!(state["starts"], 1, "{state}");
    // The inspector has the settings of its role.
    let settings = fs::read_to_string(dir.join("bin/inspect.settings"));
    let settings: Value = serde_json::from_str(&settings.unwrap()).unwrap();
    let allow = &settings["permissions"]["allow"];
    let entry = format!("Read(/{}/**)", dir.display());
    assert_eq!(*allow, json!([entry]));
}

/// The output has Stopped, then the note, then the line of the inspector.
fn shows_cause(o: &Output) {
    has(o, "Status:   Stopped");
    let all = lines(o);
    let is_note = |l: &String| l.starts_with("Note:     Step one: ");
    let note = all.iter().position(is_note);
    let note = note.unwrap_or_else(|| panic!("no note:\n{}", out(o)));
    assert_eq!(all[note + 1], format!("Cause:    {PERSON_LINE}"));
}

#[test]
fn a_stop_for_the_person_shows_the_line_of_the_inspector() {
    let dir = project();
    put(&dir, "step.last", ERROR);
    put(&dir, "inspect.last", &reply(PERSON));
    let o = cu(&dir, &RUN);
    assert!(o.status.success(), "{}", out(&o));
    shows_cause(&o);
    let id = id(&o);
    has(&o, &format!("To continue: codeumbrella resume {id}"));
    has(&o, RESUME);
    shows_cause(&cu(&dir, &["status", &id]));
    shows_cause(&cu(&dir, &["status", "--wait", &id]));
    let run = run_dir(&dir, &id);
    assert_eq!(record(&run).len(), 1);
    // After a resume of the person, the run stops again. The inspector
    // looks again.
    let o = cu(&dir, &["resume", &id]);
    shows_cause(&o);
    assert_eq!(record(&run).len(), 2);
    let count = fs::read_to_string(dir.join("bin/inspect.count")).unwrap();
    assert_eq!(count.trim(), "2");
}

#[test]
fn a_resume_keeps_the_count_of_starts_and_removes_the_cause() {
    let dir = project();
    put(&dir, "step.1", ERROR);
    put(&dir, "step.2", ERROR);
    put(&dir, "step.last", &reply("done"));
    put(&dir, "inspect.1", &reply(AGAIN));
    put(&dir, "inspect.last", &reply(PERSON));
    let o = cu(&dir, &RUN);
    shows_cause(&o);
    let id = id(&o);
    let run = run_dir(&dir, &id);
    let state = notebook(&run);
    assert_eq!(state["starts"], 1, "{state}");
    assert_eq!(state["inspector"], PERSON_LINE, "{state}");
    // The person starts the run again. The step is good this time.
    let o = cu(&dir, &["resume", &id]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, "Status:   Done");
    no_line(&o, "Cause:");
    let state = notebook(&run);
    assert_eq!(state["starts"], 1, "{state}");
    let line = state["inspector"].as_str().unwrap_or_default();
    assert!(line.is_empty(), "{line}");
    assert_eq!(record(&run).len(), 2);
}

// ---------------------------------------------------------------------
// `status` on run folders that the test writes. There is no `lock` file,
// so the repair does nothing and makes no call of `ps`.
// ---------------------------------------------------------------------

/// A notebook of a run that stopped at the step `build`.
fn stopped() -> Value {
    json!({
        "task": "a task",
        "status": "Stopped",
        "at": "build",
        "note": "Step build: it broke",
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null,
        "starts": 1,
        "inspector": "For the person: the disk is full."
    })
}

/// A notebook of a run that is complete.
fn done() -> Value {
    let mut value = stopped();
    value["status"] = Value::from("Done");
    value["note"] = Value::from("All steps are complete.");
    value["inspector"] = Value::from("");
    value
}

/// A notebook of a run with a question since `seconds` ago.
fn waiting(seconds: i64) -> Value {
    let then = OffsetDateTime::now_utc() - Duration::seconds(seconds);
    let mut value = done();
    value["status"] = Value::from("Waiting");
    value["at"] = Value::from("look_at_tests");
    value["note"] = Value::from("a question");
    value["since"] = Value::from(then.format(&Rfc3339).unwrap());
    value
}

/// Writes `value` as the notebook of the run `id` in the project `dir`.
fn write_run(dir: &Path, id: &str, value: &Value) -> PathBuf {
    let run = run_dir(dir, id);
    fs::create_dir_all(&run).unwrap();
    let text = serde_json::to_string_pretty(value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

#[test]
fn status_shows_the_cause_and_the_record_of_a_stopped_run() {
    let dir = folder("status");
    let run = write_run(&dir, "run-1", &stopped());
    fs::write(run.join("inspector.jsonl"), "{}\n").unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "Note:     Step build: it broke".to_owned(),
        "Cause:    For the person: the disk is full.".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("Record:   {}", run.join("inspector.jsonl").display()),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
}

#[test]
fn status_has_no_cause_and_no_record_line_with_no_such_data() {
    let mut value = stopped();
    value["inspector"] = Value::from("");
    let dir = folder("status");
    write_run(&dir, "run-1", &value);
    // A notebook from before the inspector has no such field.
    let map = value.as_object_mut().unwrap();
    map.remove("inspector");
    map.remove("starts");
    write_run(&dir, "run-2", &value);
    for id in ["run-1", "run-2"] {
        let o = cu(&dir, &["status", id]);
        assert!(o.status.success(), "{}", out(&o));
        has(&o, "Status:   Stopped");
        no_line(&o, "Cause:");
        no_line(&o, "Record:");
    }
}

#[test]
fn status_cuts_the_cause_at_300_characters() {
    let mut value = stopped();
    value["inspector"] = Value::from("é".repeat(400));
    let dir = folder("status");
    write_run(&dir, "run-1", &value);
    let o = cu(&dir, &["status", "run-1"]);
    let all = lines(&o);
    let cause = all.iter().find(|l| l.starts_with("Cause:"));
    let cause = cause.unwrap_or_else(|| panic!("no cause:\n{}", out(&o)));
    // 10 characters for the name of the line, and 300 for the value.
    assert_eq!(cause.chars().count(), 310, "{cause}");
}

#[test]
fn status_shows_300_characters_after_the_start_of_a_question_note() {
    let dir = folder("note");
    let task = format!("{}\nmore", "é".repeat(100));
    let head = format!("{} ({FIRST}): ", "é".repeat(80));
    let link = "https://example.com/pull/7";
    let fill = "x".repeat(300 - link.len());
    let mut value = waiting(100);
    value["task"] = Value::from(task);
    value["note"] = Value::from(format!("{head}{fill}{link}yyyy"));
    write_run(&dir, FIRST, &value);
    let o = cu(&dir, &["status", FIRST]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Note:     {head}{fill}{link}"));
    // A note with a different start keeps the limit of 300 characters.
    value["note"] = Value::from("z".repeat(400));
    write_run(&dir, SECOND, &value);
    let o = cu(&dir, &["status", SECOND]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Note:     {}", "z".repeat(300)));
}

#[test]
fn status_starts_no_inspector() {
    let dir = project();
    put(&dir, "inspect.last", &reply(AGAIN));
    put(&dir, "step.last", &reply("done"));
    let mut value = stopped();
    value["inspector"] = Value::from("");
    let run = write_run(&dir, "run-1", &value);
    let before = fs::read(run.join("state.json")).unwrap();
    for args in [&["status", "run-1"][..], &["status", "--wait", "run-1"]] {
        let o = cu(&dir, args);
        assert!(o.status.success(), "{}", out(&o));
        has(&o, "Status:   Stopped");
    }
    assert!(!dir.join("bin/inspect.count").exists());
    assert!(!dir.join("bin/step.count").exists());
    assert!(!run.join("inspector.jsonl").exists());
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

// ---------------------------------------------------------------------
// `status` with no run id
// ---------------------------------------------------------------------

const FIRST: &str = "run-1795000000-0001";
const SECOND: &str = "run-1795000000-0002";
const THIRD: &str = "run-1795000000-0003";
const FOURTH: &str = "run-1795000000-0004";

#[test]
fn status_with_no_id_shows_the_oldest_question_first() {
    let dir = folder("many");
    let newer = write_run(&dir, FIRST, &waiting(100));
    let oldest = write_run(&dir, SECOND, &waiting(900));
    write_run(&dir, THIRD, &done());
    let before = fs::read(newer.join("state.json")).unwrap();
    let o = cu(&dir, &["status"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {SECOND}"));
    has(&o, "Status:   Waiting");
    let all = lines(&o);
    let n = all.len();
    assert_eq!(all[n - 2], "Waiting:  1 other question", "{}", out(&o));
    let more = format!("More:     {}", oldest.join("log.jsonl").display());
    assert_eq!(all[n - 1], more, "{}", out(&o));
    // The command changes no notebook.
    assert_eq!(fs::read(newer.join("state.json")).unwrap(), before);

    // A third question.
    write_run(&dir, FOURTH, &waiting(500));
    let o = cu(&dir, &["status"]);
    has(&o, &format!("Run:      {SECOND}"));
    has(&o, "Waiting:  2 other questions");
}

#[test]
fn status_with_no_id_and_one_question_shows_the_newest_run() {
    let dir = folder("many");
    write_run(&dir, FIRST, &waiting(100));
    write_run(&dir, THIRD, &done());
    let o = cu(&dir, &["status"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {THIRD}"));
    has(&o, "Status:   Done");
    no_line(&o, "Waiting:");
}

#[test]
fn status_with_an_id_has_no_count_of_questions() {
    let dir = folder("many");
    write_run(&dir, FIRST, &waiting(100));
    write_run(&dir, SECOND, &waiting(900));
    let o = cu(&dir, &["status", FIRST]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {FIRST}"));
    no_line(&o, "Waiting:");
}

#[test]
fn a_question_with_no_start_time_comes_after_the_others() {
    let dir = folder("many");
    let mut value = waiting(5000);
    value.as_object_mut().unwrap().remove("since");
    write_run(&dir, FIRST, &value);
    write_run(&dir, SECOND, &waiting(100));
    write_run(&dir, FOURTH, &waiting(50));
    // A folder with a notebook that is not readable does not count.
    let broken = run_dir(&dir, "run-1794000000-0001");
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("state.json"), "x").unwrap();
    let o = cu(&dir, &["status"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {SECOND}"));
    has(&o, "Waiting:  2 other questions");
}

#[test]
fn questions_of_the_same_time_show_the_smaller_run_id_first() {
    let dir = folder("many");
    let value = waiting(100);
    write_run(&dir, THIRD, &value);
    write_run(&dir, FIRST, &value);
    write_run(&dir, SECOND, &value);
    let o = cu(&dir, &["status"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {FIRST}"));
    has(&o, "Waiting:  2 other questions");
}

#[test]
fn the_count_of_questions_comes_before_the_record() {
    let dir = folder("many");
    write_run(&dir, FIRST, &waiting(100));
    let oldest = write_run(&dir, SECOND, &waiting(900));
    fs::write(oldest.join("inspector.jsonl"), "{}\n").unwrap();
    let o = cu(&dir, &["status"]);
    assert!(o.status.success(), "{}", out(&o));
    has(&o, &format!("Run:      {SECOND}"));
    let all = lines(&o);
    let n = all.len();
    assert!(n >= 3, "{}", out(&o));
    assert_eq!(all[n - 3], "Waiting:  1 other question", "{}", out(&o));
    let record = oldest.join("inspector.jsonl");
    let record = format!("Record:   {}", record.display());
    assert_eq!(all[n - 2], record, "{}", out(&o));
    let more = format!("More:     {}", oldest.join("log.jsonl").display());
    assert_eq!(all[n - 1], more, "{}", out(&o));
}

// ---------------------------------------------------------------------
// `init`
// ---------------------------------------------------------------------

#[test]
fn init_writes_the_three_files_of_the_inspector() {
    let dir = folder("init");
    assert!(cu(&dir, &["init"]).status.success());
    for end in ["md", "claude.json", "codex.txt"] {
        let rel = format!("roles/inspector.{end}");
        let want = fs::read_to_string(root().join(&rel)).expect(&rel);
        assert!(!want.trim().is_empty(), "{rel} is empty");
        let path = dir.join(".codeumbrella").join(&rel);
        let found = fs::read_to_string(path).expect(&rel);
        assert_eq!(found, want, "{rel}");
    }
}
