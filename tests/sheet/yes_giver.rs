//! Tests of the text of a yes after an answer of a chat or of Hollis. The
//! record of such a yes does not start with `The person said`. The line
//! `history` of `build` and of `fix_merge` must also read it. No AI, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The id of the run in each test.
const ID: &str = "run-1";

/// Each step that gets the text of a yes, and its question.
const STEPS: [(&str, &str); 2] = [("build", "look_at_tests"), ("fix_merge", "approval")];

/// A sheet with only one question. `NAME` is the name of its step.
const ASK: &str = "start: NAME\nsteps:\n  NAME: {type: person}\n";

/// The texts of a yes, each with the name that the worker reads.
const TEXTS: [(&str, &str); 4] = [
    ("Hollis gave this yes, not the person. Add it.", "Hollis"),
    ("The chat gave this yes, not the person. Add it.", "a chat"),
    ("The person gave this yes. Add a test.", "the person"),
    ("Add a test.", "the person or a chat"),
];

/// The sheet of the test has no worker step.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("no worker for {}", job.step)
    }
}

/// The text that the worker gets for a yes with one line.
fn text(question: &str, giver: &str, words: &str) -> String {
    format!("Text of the yes at {question}, from {giver}:\n| {words}")
}

/// Runs the commands of `history` of a step of the default sheet in the
/// project folder. Gives the text after the number of the try.
fn told(step: &str, project: &Path) -> String {
    let graph = common::default_sheet();
    let mut all = String::new();
    for words in &graph.step(step).unwrap().history {
        let fill = |word: &String| word.replace("{run}", ID);
        let words: Vec<String> = words.iter().map(fill).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(project);
        let out = common::output(&mut command);
        assert!(out.status.success(), "{step}: {out:?}");
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .clone_into(&mut all);
    }
    let (number, text) = all.split_once('\n').unwrap_or((&all, ""));
    assert_eq!(number, "1", "{step}: {all}");
    text.to_owned()
}

/// A project folder with a log of these lines. A line has the step, its result
/// and its summary.
fn project(log: &[(&str, bool, &str)]) -> common::TempDir {
    let top = common::temp_folder("yes-giver");
    let run = top.join(".codeumbrella/runs").join(ID);
    fs::create_dir_all(&run).unwrap();
    let state = json!({"task": "a task", "tries": {}});
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    let mut text = String::new();
    for (step, ok, summary) in log {
        let line: Value = json!({"step": step, "ok": ok, "summary": summary});
        text = format!("{text}{line}\n");
    }
    fs::write(run.join("log.jsonl"), text).unwrap();
    top
}

/// The supervisor writes the record, and the line `history` reads it.
#[test]
fn the_text_of_each_yes_gets_from_the_supervisor_to_the_worker() {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    for (step, question) in STEPS {
        let sheet = ASK.replace("NAME", question);
        let graph: Graph = yaml_serde::from_str(&sheet).unwrap();
        for (words, giver) in TEXTS {
            let top = common::temp_folder("yes-giver");
            let dir = top.join(".codeumbrella/runs").join(ID);
            let mut run = Run::start(dir, "a task", &graph).unwrap();
            run.go(&graph, &roles, &NoWorker).unwrap();
            run.answer(true, words).unwrap();
            run.go(&graph, &roles, &NoWorker).unwrap();
            let want = text(question, giver, words);
            assert_eq!(told(step, &top), want, "{step}: {words}");
        }
    }
}

/// The records of the supervisor of today, and those of an earlier version.
#[test]
fn a_record_of_each_version_gives_the_text() {
    for (step, question) in STEPS {
        for (words, giver) in TEXTS {
            for start in ["The person", "A chat", "Hollis"] {
                let summary = format!("{start} said yes. {words}");
                let top = project(&[(question, true, &summary)]);
                let want = text(question, giver, words);
                assert_eq!(told(step, &top), want, "{step}: {summary}");
            }
        }
    }
}

/// An answer of a chat or of Hollis is the last answer, as one of the person.
#[test]
fn only_the_last_answer_counts_for_each_giver() {
    let first = "The person said yes. First.";
    for (step, question) in STEPS {
        for start in ["A chat", "Hollis"] {
            let yes = format!("{start} said yes. Second.");
            let no = format!("{start} said no. Not so.");
            let top = project(&[(question, true, first), (question, true, &yes)]);
            let want = text(question, "the person or a chat", "Second.");
            assert_eq!(told(step, &top), want, "{step}: {yes}");

            let top = project(&[(question, true, first), (question, false, &no)]);
            assert_eq!(told(step, &top), "", "{step}: {no}");

            let top = project(&[(question, true, &yes), ("plan", true, "ok")]);
            assert_eq!(told(step, &top), "", "{step}: {yes} and a new plan");
        }
    }
}

/// A step can skip its question. Such a line is no answer.
#[test]
fn a_line_that_only_looks_like_an_answer_gives_no_text() {
    for (step, question) in STEPS {
        for summary in ["A chat page is there. Add it.", "Hollis is at work."] {
            let top = project(&[(question, true, summary)]);
            assert_eq!(told(step, &top), "", "{step}: {summary}");
        }
    }
}
