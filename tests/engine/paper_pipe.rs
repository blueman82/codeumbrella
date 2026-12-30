//! Tests of a named pipe in a paper folder. A read of a pipe with no writer
//! has no end, so the supervisor must not open it. The worker is simulated.
//! No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;
use std::{fs, thread};

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// A worker that writes the paper `spec`, and then a question.
const SHEET: &str = r"start: one
steps:
  one: {role: planner, provider: claude, model: m, effort: low, writes: [spec], next: ask}
  ask: {type: person}
";

/// The time for one piece of work of the supervisor. With no pipe, the work
/// ends in less than one second.
const LIMIT: Duration = Duration::from_secs(30);

/// A simulated worker. It writes one file into its paper folder, and then it
/// does the function with that folder.
struct Writer(fn(&Path));

impl Worker for Writer {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let folder = job.dir.join("papers/spec");
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("spec.md"), "a spec")?;
        (self.0)(&folder);
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Makes a named pipe with no writer.
fn pipe(path: &Path) {
    let status = Command::new("mkfifo").arg(path).status();
    assert!(status.expect("start mkfifo").success(), "mkfifo");
}

/// Does `work` in a second thread. The test is bad if it has no end in
/// `LIMIT`.
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, answer) = mpsc::channel();
    thread::spawn(move || send.send(work()).ok());
    let found = answer.recv_timeout(LIMIT);
    found.expect("the supervisor did not end its work")
}

/// Does a run in `dir`. Its worker does `add` with its paper folder. Gives
/// the status and the note.
fn go(dir: &Path, add: fn(&Path)) -> (Status, String) {
    let dir = dir.to_path_buf();
    in_time(move || {
        let graph: Graph = yaml_serde::from_str(SHEET).unwrap();
        let mut run = Run::start(dir, "a task", &graph).unwrap();
        fs::write(run.dir.join("work/file"), "x").unwrap();
        run.go(&graph, &roles(), &Writer(add)).unwrap();
        (run.state.status, run.state.note.clone())
    })
}

/// Answers yes to the question of the run in `dir`. Gives the error.
fn answer(dir: &Path) -> Result<(), String> {
    let dir = dir.to_path_buf();
    in_time(move || {
        let mut run = Run::open(dir).unwrap();
        run.answer(true, "").map_err(|e| format!("{e:#}"))
    })
}

/// The worker leaves a pipe in its paper. The step stops with its path.
#[track_caller]
fn stops(add: fn(&Path), name: &str) {
    let top = common::temp_folder("paper-pipe");
    let dir = top.join(ID);
    let (status, note) = go(&dir, add);
    assert_eq!(status, Status::Stopped, "{note}");
    let path = dir.join("papers/spec").join(name);
    let path = path.display().to_string();
    assert!(note.contains(&path), "no {path}: {note}");
}

#[test]
fn a_pipe_in_a_paper_stops_the_step_and_names_the_path() {
    stops(|folder| pipe(&folder.join("pipe")), "pipe");
}

#[test]
fn a_pipe_in_a_deeper_folder_of_a_paper_stops_the_step() {
    let add = |folder: &Path| {
        fs::create_dir(folder.join("more")).unwrap();
        pipe(&folder.join("more/pipe"));
    };
    stops(add, "more/pipe");
}

#[test]
fn a_link_to_a_pipe_in_a_paper_stops_the_step() {
    let add = |folder: &Path| {
        pipe(&folder.join("../../pipe"));
        symlink("../../pipe", folder.join("link")).unwrap();
    };
    stops(add, "link");
}

/// This behaviour is there before the change, and it stays.
#[test]
fn a_link_to_a_usual_file_in_a_paper_stays_good() {
    let top = common::temp_folder("paper-pipe");
    let add = |folder: &Path| {
        fs::write(folder.join("../../text"), "a text").unwrap();
        symlink("../../text", folder.join("link")).unwrap();
    };
    let (status, note) = go(&top.join(ID), add);
    assert_eq!(status, Status::Waiting, "{note}");
}

/// The answer makes the fingerprints again, so it also reads the papers.
#[test]
fn an_answer_with_a_pipe_in_a_paper_gives_an_error_and_the_question_stays() {
    let top = common::temp_folder("paper-pipe");
    let dir = top.join(ID);
    let (status, note) = go(&dir, |_| {});
    assert_eq!(status, Status::Waiting, "{note}");

    let path = dir.join("papers/spec/pipe");
    pipe(&path);
    let error = answer(&dir).expect_err("an answer with a pipe");
    let shown = path.display().to_string();
    assert!(error.contains(&shown), "no {shown}: {error}");
    let state = Run::open(dir.clone()).unwrap().state;
    assert_eq!(state.status, Status::Waiting, "{}", state.note);
    assert!(state.answer.is_none(), "{:?}", state.answer);

    fs::remove_file(&path).unwrap();
    assert_eq!(answer(&dir), Ok(()));
}
