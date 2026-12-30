//! Tests of the fingerprint of each task of a goal. After the yes to the list,
//! the notebook has the SHA-256 sum of each task file. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, State, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The id of the goal run.
const ID: &str = "run-1796000000-0001";

/// A goal up to the step that fills the queue. That step stops the run.
const SHEET: &str = r#"conductor: {max_runs: 2, after: fill, next: trial, again: try}
start: list
steps:
  list: {role: task_planner, provider: claude, model: m, effort: low, writes: [tasks], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [["false"]]}
"#;

/// The sizes of the task files. SHA-256 works on blocks of 64 bytes, and the
/// last 8 bytes hold the size. So the sizes near 56 and 64 are special.
const SIZES: [usize; 16] = [
    0, 1, 3, 55, 56, 57, 63, 64, 65, 119, 120, 127, 128, 129, 1000, 100_000,
];

/// The text of a task file with `size` bytes.
fn text(size: usize) -> Vec<u8> {
    let byte = |i: usize| u8::try_from(i % 251).expect("a byte");
    (0..size).map(byte).collect()
}

/// The file name of the task with `size` bytes.
fn name(size: usize) -> String {
    format!("{ID}-{size:06}-a.txt")
}

/// A simulated worker that writes the list of the tasks.
struct Planner;

impl Worker for Planner {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let folder = job.dir.join("papers/tasks");
        fs::create_dir_all(&folder)?;
        for size in SIZES {
            fs::write(folder.join(name(size)), text(size))?;
        }
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

/// The SHA-256 sum of a file, from the command `shasum` of the computer.
fn sum(path: &Path) -> String {
    let mut command = Command::new("shasum");
    command.args(["-a", "256"]).arg(path);
    let out = common::output(&mut command);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).expect("a sum");
    let sum = text.split_whitespace().next().expect("a sum");
    assert_eq!(sum.len(), 64, "{text}");
    sum.to_owned()
}

/// The notebook of a run as JSON.
fn notebook(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_yes_to_the_list_keeps_the_sha_256_sum_of_each_task() {
    let top = common::temp_folder("goal-task-hash");
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(SHEET).unwrap();
    let mut run = Run::start(top.join(ID), "a goal", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &Planner).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &Planner).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("fill"), "{}", run.state.note);

    let notebook = notebook(&run.dir);
    let kept = &notebook["goal_tasks"];
    let state = Run::open(run.dir.clone()).unwrap().state;
    for size in SIZES {
        let (name, text) = (name(size), text(size));
        let file = run.dir.join("papers/tasks").join(&name);
        assert_eq!(kept[&name], sum(&file).as_str(), "{size} bytes");
        assert!(state.same_as_yes(&name, &text), "{size} bytes");
        let mut more = text.clone();
        more.push(b'x');
        assert!(!state.same_as_yes(&name, &more), "{size} bytes and one");
        if let Some(last) = text.last() {
            let mut changed = text.clone();
            changed[size - 1] = last ^ 1;
            assert!(!state.same_as_yes(&name, &changed), "{size} bytes");
        }
    }
    assert!(!state.same_as_yes("no-such-task.txt", b""), "no task");
}

/// A goal can have its yes from an earlier version. Its notebook has numbers,
/// and the goal goes on. This behaviour is there before the change.
#[test]
fn a_number_of_an_earlier_version_stays_and_continues_to_count() {
    let text = b"Make part a\nPurpose: a part.\n";
    let mut hasher = DefaultHasher::new();
    text[..].hash(&mut hasher);
    let number = hasher.finish();
    let before = json!({
        "task": "a goal", "status": "Running", "at": "work", "note": "",
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
        "goal_tasks": {"01-a.txt": number},
    });
    let state: State = serde_json::from_value(before).expect("a notebook");
    assert!(state.same_as_yes("01-a.txt", text), "the same task");
    assert!(!state.same_as_yes("01-a.txt", b"Make part b\n"), "changed");
    let after = serde_json::to_value(&state).unwrap();
    assert_eq!(after["goal_tasks"], json!({"01-a.txt": number}));
}
