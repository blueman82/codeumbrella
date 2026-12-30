//! Tests of the record of an answer in `log.jsonl`. The record tells who gave
//! the answer: the person, a chat or Hollis. The start of the answer text
//! tells this to the supervisor. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

/// A sheet with only one question.
const SHEET: &str = "start: ask\nsteps:\n  ask: {type: person}\n";

const PERSON: &str = "The person";
const CHAT: &str = "A chat";
const HOLLIS: &str = "Hollis";

/// The sheet has no worker step.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("no worker for {}", job.step)
    }
}

/// The JSON lines of a file.
fn lines(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap();
    let read = |line| serde_json::from_str(line).unwrap();
    text.lines().map(read).collect()
}

/// Gives this answer in a new run. Gives the run after its end.
fn answered(top: &Path, ok: bool, text: &str) -> Run {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(SHEET).unwrap();
    let mut run = Run::start(top.join("run-1"), "a task", &graph).unwrap();
    run.go(&graph, &roles, &NoWorker).unwrap();
    assert_eq!(run.state.status, Status::Waiting, "{}", run.state.note);
    run.answer(ok, text).unwrap();
    run.go(&graph, &roles, &NoWorker).unwrap();
    run
}

/// The record of this answer names `giver`, and it has the full text.
#[track_caller]
fn names(giver: &str, ok: bool, text: &str) {
    let top = common::temp_folder("answer-giver");
    let run = answered(&top, ok, text);
    let log = lines(&run.dir.join("log.jsonl"));
    let word = if ok { "yes" } else { "no" };
    let want = format!("{giver} said {word}. {text}");
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0]["summary"], want.as_str(), "{text:?}");
    assert_eq!(log[0]["ok"], ok, "{text:?}");
    // The name changes nothing for the run.
    let end = if ok { Status::Done } else { Status::Stopped };
    assert_eq!(run.state.status, end, "{text:?}: {}", run.state.note);
}

#[test]
fn the_record_of_a_chat_answer_names_a_chat() {
    for text in [
        "The chat gave this yes, not the person. Add a test.",
        "The chat gave this yes under the authority.",
        "The chat gives this yes with the authority.",
        "The chat says yes on the authority.",
        "Yes. Given by the chat on the authority.",
        " \n\tThe chat gave this yes.",
        "The chat gave this yes",
    ] {
        names(CHAT, true, text);
    }
    for text in [
        "The chat gave this no, not the person. Add a test.",
        "The chat gives this no with the authority.",
        "The chat says no on the authority.",
        "No. Given by the chat on the authority.",
    ] {
        names(CHAT, false, text);
    }
}

#[test]
fn the_record_of_an_answer_of_hollis_names_hollis() {
    names(HOLLIS, true, "Hollis gave this yes, not the person.");
    names(HOLLIS, false, "Hollis gave this no, not the person.");
}

/// Only the start of the text counts, and only with the word of the answer.
/// This behaviour is there before the change, and it stays.
#[test]
fn the_record_of_each_other_answer_names_the_person() {
    for text in [
        "",
        "Add a test.",
        "The person gave this yes. Add a test.",
        "The chat page has no test. Add it.",
        "Add a test. The chat gave this yes.",
        "Hollis has no test for this. Add it.",
    ] {
        names(PERSON, true, text);
    }
    for text in [
        "",
        "The chat gave this note a wrong name.",
        "The chat gave this yes, but I say no.",
        "Hollis gave this note a wrong name.",
    ] {
        names(PERSON, false, text);
    }
}

/// The event `answered` gets no new field, so no reader of it changes.
#[test]
fn the_event_of_a_chat_answer_stays_as_it_is() {
    let top = common::temp_folder("answer-giver");
    let run = answered(&top, true, "The chat gave this yes, not the person.");
    let events = lines(&run.dir.join("events.jsonl"));
    let found = events.iter().find(|e| e["event"] == "answered");
    let mut event = found.expect("an event").clone();
    let fields = event.as_object_mut().expect("an object");
    fields.remove("seq");
    fields.remove("time");
    let want = json!({"event": "answered", "step": "ask", "ok": true});
    assert_eq!(event, want);
}
