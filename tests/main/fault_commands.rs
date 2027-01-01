//! Tests of the commands that end the hold of a fault. The held text names
//! each such command. `clean` with the id of a goal names each fault that it
//! ends. They start the built command in a trial project, and they write the
//! run folders themselves. No worker, no network. Some tests look at the text
//! of `status` for a run or a goal after `clean`, or with a file that is not
//! readable.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

const RUNS: &str = ".codeumbrella/runs";

/// The sheet of the project. It has no line `auto_start`.
const SHEET: &str = ".codeumbrella/graph.yaml";

/// The sheet with the line `auto_start`.
const AUTO: &str = "auto.yaml";

const STEPS: &str = r#"start: work
steps:
  work: {type: command, run: [["true"]]}
"#;

/// A run with a fault that is in no goal.
const ALONE: &str = "run-1795000001-0001";

/// A goal, its two task runs with a fault, and its task run with no fault.
const GOAL: &str = "run-1795000002-0001";
const ONE: &str = "run-1795000003-0001";
const TWO: &str = "run-1795000004-0001";
const STOPPED: &str = "run-1795000005-0001";

/// A different goal with a fault, and its task run with a fault.
const OTHER_GOAL: &str = "run-1795000006-0001";
const OTHER_TASK: &str = "run-1795000007-0001";

/// Why a run stopped: with a fault, or after a `stop` of the person.
const FAULT: &str = "problem";
const BY_PERSON: &str = "person_stop";

/// Writes the folder of a run with the status Stopped. `why` is the cause in
/// its last event. `more` has more fields of the notebook.
fn put_run(dir: &Path, id: &str, why: &str, more: &Value) {
    let run = dir.join(RUNS).join(id);
    fs::create_dir_all(&run).unwrap();
    let mut state = json!({
        "task": "Do it",
        "status": "Stopped",
        "at": "work",
        "note": "",
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null
    });
    let fields = state.as_object_mut().expect("an object");
    fields.extend(more.as_object().expect("an object").clone());
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    let event = json!({
        "seq": 1,
        "time": "2026-12-31T08:00:00Z",
        "event": "stopped",
        "why": why
    });
    fs::write(run.join("events.jsonl"), format!("{event}\n")).unwrap();
}

/// A project with the two sheets and no run.
fn project() -> common::TempDir {
    let dir = common::temp_folder("fault-commands");
    fs::create_dir_all(dir.join(RUNS)).unwrap();
    fs::create_dir_all(dir.join("bin")).unwrap();
    common::simulated_ps(&dir.join("bin"));
    fs::write(dir.join(SHEET), STEPS).unwrap();
    let auto = format!("auto_start: {{max_runs: 2}}\n{STEPS}");
    fs::write(dir.join(AUTO), auto).unwrap();
    dir
}

/// A project with each of the seven runs. The goal stopped as `why` tells.
fn with_goal(why: &str) -> common::TempDir {
    let dir = project();
    let goal = json!({"is_goal": true, "conducting": true});
    put_run(&dir, ALONE, FAULT, &json!({}));
    put_run(&dir, GOAL, why, &goal);
    put_run(&dir, ONE, FAULT, &json!({"goal": GOAL}));
    put_run(&dir, TWO, FAULT, &json!({"goal": GOAL}));
    put_run(&dir, STOPPED, BY_PERSON, &json!({"goal": GOAL}));
    put_run(&dir, OTHER_GOAL, FAULT, &goal);
    put_run(&dir, OTHER_TASK, FAULT, &json!({"goal": OTHER_GOAL}));
    dir
}

/// Starts the built command, which must be good. Gives its output and its
/// errors.
fn good(dir: &Path, args: &[&str]) -> (String, String) {
    let found = cu(dir, args);
    let out = String::from_utf8_lossy(&found.stdout).into_owned();
    let err = String::from_utf8_lossy(&found.stderr).into_owned();
    assert!(found.status.success(), "{args:?}: {out}{err}");
    (out, err)
}

/// Starts the built command.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let path = env::var("PATH").unwrap_or_default();
    let bin = dir.join("bin");
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    common::output(&mut command)
}

/// Does `clean` for one run, with the line `auto_start`.
fn clean(dir: &Path, id: &str) -> (String, String) {
    good(dir, &["--sheet", AUTO, "clean", id])
}

/// The lines `Closed:` of an output, in their sequence.
fn closed(out: &str) -> Vec<String> {
    let lines = out.lines().filter(|l| l.starts_with("Closed:"));
    lines.map(str::to_owned).collect()
}

/// The line of `clean` for each run of `ids`.
fn lines_for(ids: &[&str]) -> Vec<String> {
    let end = "Its fault no longer holds the automatic start.";
    let line = |id: &&str| format!("Closed: {id}. {end}");
    ids.iter().map(line).collect()
}

/// The line of an output that starts with `start`.
fn line_of(out: &str, start: &str) -> String {
    let line = out.lines().find(|l| l.starts_with(start));
    let line = line.unwrap_or_else(|| panic!("no {start}: {out}"));
    line.to_owned()
}

/// `queue` names the fault of the run `ALONE` and the count of the others.
fn assert_held(dir: &Path, others: &str) {
    let (out, _) = good(dir, &["--sheet", AUTO, "queue"]);
    let line = line_of(&out, "Automatic start:");
    let wanted = format!("held, {ALONE} has a fault, and {others}. ");
    assert!(line.contains(&wanted), "no {wanted:?}: {line}");
}

#[test]
fn the_held_text_names_each_command_that_ends_the_hold() {
    let dir = project();
    put_run(&dir, ALONE, FAULT, &json!({}));
    let all = [
        format!("held, {ALONE} has a fault, and 0 other runs."),
        format!("Run `codeumbrella resume {ALONE}`,"),
        format!("`codeumbrella requeue {ALONE}`,"),
        format!("`codeumbrella stop {ALONE}`"),
        format!("or `codeumbrella clean {ALONE}`."),
        "`stop` and `clean` can remove the folder `work` of the run.".to_owned(),
    ];
    let wanted = all.join(" ");
    let (out, _) = good(&dir, &["--sheet", AUTO, "queue"]);
    let line = line_of(&out, "Automatic start:");
    assert_eq!(line, format!("Automatic start: {wanted}"));
    let (out, _) = good(&dir, &["--sheet", AUTO, "status", ALONE]);
    let line = line_of(&out, "Starts:");
    assert_eq!(line, format!("Starts:   {wanted}"));
}

#[test]
fn clean_with_a_goal_id_names_each_task_fault_that_it_ends() {
    let dir = with_goal(FAULT);
    assert_held(&dir, "5 other runs");
    let (out, _) = clean(&dir, GOAL);
    assert_eq!(closed(&out), lines_for(&[GOAL, ONE, TWO]), "{out}");
    assert!(line_of(&out, "Freed:").len() > "Freed:".len(), "{out}");
    assert_held(&dir, "2 other runs");
    let (out, _) = clean(&dir, GOAL);
    assert_eq!(closed(&out), Vec::<String>::new(), "the second time");
}

/// `clean` closes only the run with the given id. The record and the copies of
/// the task run stay.
#[test]
fn clean_with_a_goal_id_changes_no_task_run() {
    let dir = with_goal(FAULT);
    let task = dir.join(RUNS).join(ONE);
    fs::create_dir(task.join("work")).unwrap();
    let events = fs::read(task.join("events.jsonl")).unwrap();
    clean(&dir, GOAL);
    let after = fs::read(task.join("events.jsonl")).unwrap();
    assert!(after == events, "a new event in the task run");
    assert!(task.join("work").is_dir(), "no work folder");
}

/// The person stopped the goal. So the faults of its tasks held nothing, and
/// `clean` ends none of them.
#[test]
fn clean_names_no_task_fault_that_held_nothing() {
    let dir = with_goal(BY_PERSON);
    assert_held(&dir, "2 other runs");
    let (out, _) = clean(&dir, GOAL);
    assert_eq!(closed(&out), Vec::<String>::new(), "{out}");
    assert_held(&dir, "2 other runs");
}

#[test]
fn clean_with_the_id_of_a_task_run_names_only_that_run() {
    let dir = with_goal(FAULT);
    let (out, _) = clean(&dir, ONE);
    assert_eq!(closed(&out), lines_for(&[ONE]), "{out}");
    assert_held(&dir, "4 other runs");
}

/// `clean` can read the events of the goal, but it cannot write into the file.
#[test]
fn clean_that_cannot_close_the_goal_names_no_task_fault() {
    let dir = with_goal(FAULT);
    let events = dir.join(RUNS).join(GOAL).join("events.jsonl");
    let mode = fs::Permissions::from_mode(0o444);
    fs::set_permissions(events, mode).unwrap();
    let (out, err) = clean(&dir, GOAL);
    assert_eq!(closed(&out), Vec::<String>::new(), "{out}");
    let start = format!("Not closed: {GOAL}: ");
    assert!(err.lines().any(|l| l.starts_with(&start)), "{err}");
    assert_held(&dir, "5 other runs");
}

#[test]
fn clean_of_a_goal_with_no_automatic_start_prints_no_line() {
    let dir = with_goal(FAULT);
    let (out, _) = good(&dir, &["clean", GOAL]);
    assert_eq!(closed(&out), Vec::<String>::new(), "{out}");
    assert_held(&dir, "2 other runs");
}

/// A sheet whose goal starts its task runs in the step `work`.
const GOAL_SHEET: &str = r#"conductor: {max_runs: 1, after: one, next: work, again: try}
start: one
goal: one
steps:
  one: {type: person}
  work: {type: runs, next: try}
  try: {type: command, run: [["true"]]}
"#;

/// The start of the line that offers the command `resume`.
const OFFER: &str = "To continue: codeumbrella resume";

/// A project with the stopped goal `GOAL`.
fn with_stopped_goal(task: &str) -> common::TempDir {
    let dir = project();
    fs::write(dir.join(SHEET), GOAL_SHEET).unwrap();
    let goal = json!({
        "at": "work", "is_goal": true, "conducting": true,
        "goal_tasks": {task: 1},
        "results": {"look_at_tasks": {"ok": true, "summary": ""}},
    });
    put_run(&dir, GOAL, FAULT, &goal);
    dir
}

/// Each of `parts` is in the text, one after the other.
#[track_caller]
fn in_sequence(said: &str, parts: &[&str]) {
    let mut rest = said;
    for part in parts {
        let Some((_, after)) = rest.split_once(*part) else {
            panic!("no {part:?} there: {said}");
        };
        rest = after;
    }
}

fn set_mode(path: &Path, mode: u32) {
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, mode).unwrap();
}

/// A goal that `clean` closed starts no task. The hold of its task stays.
#[test]
fn a_cleaned_goal_does_not_say_that_it_starts_its_tasks() {
    let name = format!("{GOAL}-01-a.txt");
    let dir = with_stopped_goal(&name);
    let goal = dir.join(RUNS).join(GOAL);
    for folder in ["papers/tasks", "work"] {
        fs::create_dir_all(goal.join(folder)).unwrap();
    }
    fs::write(goal.join("papers/tasks").join(&name), "Do a\n").unwrap();
    put_run(&dir, ONE, FAULT, &json!({"goal": GOAL}));
    let task = dir.join(RUNS).join(ONE);
    let start = json!({
        "seq": 1, "time": "2026-12-31T08:00:00Z", "event": "started",
        "queue_file": name,
    });
    let events = fs::read_to_string(task.join("events.jsonl")).unwrap();
    fs::write(task.join("events.jsonl"), format!("{start}\n{events}")).unwrap();
    fs::write(task.join("task.txt"), "Do a\n").unwrap();
    let queue = dir.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join(&name), "Do a\n").unwrap();
    good(&dir, &["clean", GOAL]);
    let (said, _) = good(&dir, &["queue"]);
    in_sequence(&said, &["Held:", GOAL, "cannot continue", "a new name"]);
    assert!(!said.contains("starts this task"), "{said}");
    fs::remove_dir_all(task).unwrap();
    good(&dir, &["status", GOAL]);
    let text = fs::read_to_string(goal.join("plan.md")).expect("read the page");
    in_sequence(&text, &["Next: the goal cannot continue.", "a new name"]);
    assert!(!text.contains("the goal starts this task."), "{text}");
}

#[test]
fn status_of_a_goal_with_events_that_are_not_readable_offers_resume() {
    let dir = with_stopped_goal("01-a.txt");
    let events = dir.join(RUNS).join(GOAL).join("events.jsonl");
    set_mode(&events, 0o000);
    let (said, _) = good(&dir, &["status", GOAL]);
    set_mode(&events, 0o600);
    in_sequence(&said, &["Status:   Stopped\n", OFFER]);
}

#[test]
fn status_names_a_log_that_is_not_readable() {
    let dir = project();
    put_run(&dir, ALONE, FAULT, &json!({}));
    let run = dir.join(RUNS).join(ALONE);
    let start = json!({
        "seq": 1, "time": "2026-12-31T08:00:00Z", "event": "started",
        "queue_file": "01-a.txt",
    });
    let events = fs::read_to_string(run.join("events.jsonl")).unwrap();
    fs::write(run.join("events.jsonl"), format!("{start}\n{events}")).unwrap();
    fs::write(run.join("task.txt"), "a task").unwrap();
    fs::write(run.join("pushed"), common::PUSHED).unwrap();
    let opened = json!({
        "step": "open_pr", "ok": true,
        "summary": "https://github.com/o/r/pull/7",
    });
    fs::write(run.join("log.jsonl"), format!("{opened}\n")).unwrap();
    fs::create_dir(run.join("work")).unwrap();
    good(&dir, &["clean", ALONE]);
    set_mode(&run.join("log.jsonl"), 0o000);
    let (said, _) = good(&dir, &["status", ALONE]);
    set_mode(&run.join("log.jsonl"), 0o600);
    let parts = [
        "cannot tell if the run has a PR",
        "cannot read",
        "log.jsonl",
    ];
    in_sequence(&said, &parts);
    assert!(!said.contains("codeumbrella requeue"), "{said}");
}

/// A kill ended `stop` before its event, and `clean` then closed the run. The
/// command that completes the stop must not make the run continue again.
#[test]
fn a_stop_completed_after_clean_does_not_permit_resume() {
    let dir = with_stopped_goal(&format!("{GOAL}-01-a.txt"));
    let goal = dir.join(RUNS).join(GOAL);
    let shut = goal.join("work/shut");
    fs::create_dir_all(&shut).unwrap();
    fs::write(shut.join("file"), "").unwrap();
    fs::create_dir(goal.join("approved-rules")).unwrap();
    fs::write(goal.join("stop-asked"), "").unwrap();
    set_mode(&shut, 0o500);
    let clean = cu(&dir, &["clean", GOAL]);
    let status = cu(&dir, &["status", GOAL]);
    let resume = cu(&dir, &["resume", GOAL]);
    set_mode(&shut, 0o700);
    assert_eq!(clean.status.code(), Some(1), "{clean:?}");
    assert!(!goal.join("approved-rules").exists(), "{clean:?}");
    assert!(status.status.success(), "{status:?}");
    assert!(!goal.join("stop-asked").exists(), "{status:?}");
    assert_eq!(resume.status.code(), Some(1), "{resume:?}");
    let said = String::from_utf8_lossy(&resume.stderr);
    in_sequence(&said, &["cannot continue"]);
}
