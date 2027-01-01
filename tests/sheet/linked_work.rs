//! Tests of the step `work_was_done` with a link of a worker. The step writes
//! `new-work.bundle` and `files.txt` next to the work copy. With a link at
//! `work`, git writes them next to the folder behind the link. The git folders
//! are actual ones. No Claude, no Codex and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::{Flow, git};
use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Status, Worker};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::Mutex;

const STEP: &str = "work_was_done";

/// The git name that the step counts from.
const BEFORE: &str = "refs/codeumbrella/before";

/// The run folder in the words of the sheet.
const RUN: &str = ".codeumbrella/runs/{run}";

/// The two files of the step, in the run folder.
const OUTPUTS: [&str; 2] = ["new-work.bundle", "files.txt"];

/// The last sentence of the error of the look. `status` reads it.
const NEXT: &str = "Start the task again in a new run.";

/// The first line of the function that looks for links.
const LOOK: &str = "look_for_links() {";

/// The first words of each command. Git then reads no settings of the computer.
const ENV: [&str; 3] = [
    "env",
    "GIT_CONFIG_GLOBAL=/dev/null",
    "GIT_CONFIG_SYSTEM=/dev/null",
];

/// The steps that started a worker. No worker gives a result.
#[derive(Default)]
struct Calls(Mutex<Vec<String>>);

impl Worker for Calls {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.0.lock().unwrap().push(job.step.to_owned());
        bail!("no worker gives a result in this test")
    }
}

/// The work that the step finds. Each one is a different path of its commands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Work {
    /// A new commit of the builder.
    Commit,
    /// No new commit, but a changed file after the first yes.
    OnlyTests,
    /// No new commit, and the two files of an earlier builder.
    Earlier,
}

/// A run with this work, directly before the step.
fn with(work: Work) -> Flow {
    let flow = Flow::at_approval();
    let dir = &flow.run.dir;
    let copy = dir.join("work");
    if work != Work::Commit {
        git(&copy, &["update-ref", BEFORE, "HEAD"]);
        let base = git(&copy, &["rev-parse", "HEAD~1"]);
        fs::write(dir.join("first-yes.txt"), format!("{base}\n")).unwrap();
    }
    if work == Work::Earlier {
        for name in OUTPUTS {
            fs::write(dir.join(name), "earlier\n").unwrap();
        }
    }
    flow
}

/// Does the step of the default sheet. The run ends after a good result. Gives
/// the steps that started a worker.
fn go(flow: &mut Flow) -> Vec<String> {
    let mut graph = common::default_sheet();
    graph.inspector = None;
    let full = flow.run.dir.display().to_string();
    let step = graph.steps.get_mut(STEP).unwrap();
    step.next = None;
    for words in &mut step.run {
        let mut all = ENV.map(str::to_owned).to_vec();
        all.extend(words.iter().map(|w| w.replace(RUN, &full)));
        *words = all;
    }
    flow.run.state.at = Some(STEP.to_owned());
    flow.run.state.tries.clear();
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    let worker = Calls::default();
    flow.run.go(&graph, &roles, &worker).unwrap();
    worker.0.into_inner().unwrap()
}

/// The texts of the two files in the run folder.
fn outputs(flow: &Flow) -> [Option<Vec<u8>>; 2] {
    OUTPUTS.map(|name| fs::read(flow.run.dir.join(name)).ok())
}

/// The names of the entries of a folder.
fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap().map(Result::unwrap);
    let name = |e: fs::DirEntry| e.file_name().into_string().unwrap();
    let mut found: Vec<String> = entries.map(name).collect();
    found.sort_unstable();
    found
}

/// The run stopped at the step, and no builder started. The error has `bad`,
/// and it ends with the next step.
fn refused(flow: &Flow, calls: &[String], bad: &str) {
    let error = flow.error();
    assert!(calls.is_empty(), "{calls:?} started: {error}");
    flow.stopped_at(STEP);
    assert!(error.contains(bad), "no {bad}: {error}");
    assert!(error.ends_with(NEXT), "no next step: {error}");
}

/// The first part of the loop is good before the code. It shows that the setup
/// gives the step work.
#[test]
fn a_link_at_the_work_copy_gets_no_file_next_to_its_folder() {
    for work in [Work::Commit, Work::OnlyTests, Work::Earlier] {
        let mut flow = with(work);
        let calls = go(&mut flow);
        let state = &flow.run.state;
        assert_eq!(state.status, Status::Done, "{work:?}: {}", state.note);
        assert!(calls.is_empty(), "{work:?}: {calls:?}");
        for name in OUTPUTS {
            let there = flow.run.dir.join(name).is_file();
            assert!(there, "{work:?}: no {name} in the run folder");
        }

        let mut flow = with(work);
        let other = flow.server.parent().unwrap().join("other-folder");
        let moved = other.join("moved");
        let path = flow.run.dir.join("work");
        fs::create_dir(&other).unwrap();
        fs::rename(&path, &moved).unwrap();
        symlink(&moved, &path).unwrap();
        let before = outputs(&flow);
        let calls = go(&mut flow);
        assert_eq!(names(&other), ["moved"], "{work:?}: a new file");
        refused(&flow, &calls, "run-1/work is a symbolic link");
        assert!(outputs(&flow) == before, "{work:?}: a file changed");
    }
}

/// Git itself cannot read a folder `commondir`. So the look must come before
/// the first git command, or the error has no next step.
#[test]
fn a_link_or_a_commondir_in_the_git_folder_starts_no_builder() {
    for name in ["logs", "commondir"] {
        let mut flow = with(Work::Commit);
        let path = flow.run.dir.join("work/.git").join(name);
        if name == "logs" {
            let other = flow.server.parent().unwrap().join("other-logs");
            fs::rename(&path, &other).unwrap();
            symlink(&other, &path).unwrap();
        } else {
            fs::create_dir(&path).unwrap();
        }
        let calls = go(&mut flow);
        refused(&flow, &calls, &format!("run-1/work/.git/{name}"));
        assert!(outputs(&flow) == [None, None], "{name}: a new file");
    }
}

/// A folder at the position of `files.txt` stops the write of the list. Such an
/// error is no refusal. This test is good before the code.
#[test]
fn an_error_of_a_write_continues_to_start_the_builder() {
    for work in [Work::Commit, Work::OnlyTests] {
        let mut flow = with(work);
        fs::create_dir(flow.run.dir.join("files.txt")).unwrap();
        let calls = go(&mut flow);
        assert_eq!(calls, ["do_work"], "{work:?}: {}", flow.error());
    }
}

/// With one text, a correction of the look also changes this step.
#[test]
fn the_step_has_the_same_text_of_the_look_as_take_master() {
    let sheet = common::default_sheet();
    let looks = |name: &str| -> Vec<String> {
        let words = sheet.step(name).unwrap().run.iter().flatten();
        words.filter(|w| w.contains(LOOK)).cloned().collect()
    };
    let own = looks(STEP);
    assert_eq!(own.len(), 1, "the step has no text of the look");
    assert!(own == looks("take_master"), "the step has its own text");
}
