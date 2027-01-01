//! Tests of the text of a yes after an answer of a chat or of Hollis. The
//! record of such a yes does not start with `The person said`. The line
//! `history` of `build` and of `fix_merge` must also read it. No AI, no
//! network.
//!
//! The last part is about an answer of the machine checks. The PR text must
//! name them. The records of the checks must have each error that only the
//! note of the question tells. The helper `Flow` is in `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::local_checks::{LOCAL, Local};
use crate::merge_checks::ready;
use crate::merge_head::Flow;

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

// ---------------------------------------------------------------------
// An answer of the machine checks
// ---------------------------------------------------------------------

/// The record of the machine checks at the tests question.
const OF_TESTS: &str = "The machine checks gave this answer: attack_risks, attack_tests.";

/// The record of the machine checks at the PR question.
const OF_PR: &str = "The machine checks gave this answer: check_safety, github-checks.";

/// The machine checks gave the last answer. So the worker gets no text of an
/// earlier yes.
#[test]
fn an_answer_of_the_machine_checks_gives_no_text() {
    let first = "The person said yes. First.";
    for (step, question) in STEPS {
        let top = project(&[(question, true, first), (question, true, OF_TESTS)]);
        assert_eq!(told(step, &top), "", "{step}");
    }
}

/// The machine checks answer the PR question, and the run goes on.
fn machine_yes(flow: &mut Flow) {
    let summary = OF_PR.to_owned();
    flow.run.state.answer = Some(Outcome { ok: true, summary });
    flow.run.state.at = Some("approval".to_owned());
    flow.go();
}

/// Adds the answer of the machine checks at the tests question to the log.
/// Then the step `name` writes the PR text again.
fn machine_tests(flow: &mut Flow, name: &str) {
    let log = flow.run.dir.join("log.jsonl");
    let text = fs::read_to_string(&log).unwrap();
    let line = json!({"step": "look_at_tests", "ok": true, "summary": OF_TESTS});
    fs::write(&log, format!("{text}{line}\n")).unwrap();
    let good = flow.alone(name);
    assert!(good, "{}", flow.run.state.note);
}

/// The PR text has each of these lines one time. It also has the good check
/// of the pushed commit one time.
#[track_caller]
fn has_lines_and_checks(flow: &Flow, all: &[&str]) {
    let body = flow.data("body");
    assert!(body.starts_with("A text\n"), "{body}");
    let commit = format!("Commit: {}", flow.pushed());
    let check = "- `build`: good, ";
    let own = ["## Answers", "## GitHub checks", &commit, check];
    for line in all.iter().chain(&own) {
        assert_eq!(body.matches(*line).count(), 1, "{line}: {body}");
    }
}

/// The person reads the first line at the PR question. The second line comes
/// before the merge.
#[test]
fn the_pr_text_names_the_machine_checks_of_each_answer() {
    let mut flow = Flow::at_approval();
    let tests = format!("`look_at_tests`: {OF_TESTS}");
    let pr = format!("`approval`: {OF_PR}");
    machine_tests(&mut flow, "show_github_checks");
    has_lines_and_checks(&flow, &[&tests]);
    let body = flow.data("body");
    assert!(!body.contains("`approval`: "), "{body}");
    machine_yes(&mut flow);
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
    has_lines_and_checks(&flow, &[&tests, &pr]);
}

/// The step that waits for the checks of the joined commit writes the line
/// of the tests question too.
#[test]
fn the_pr_text_of_the_joined_commit_names_the_machine_checks() {
    let mut flow = Flow::at_approval();
    machine_tests(&mut flow, "wait_for_joined_checks");
    let tests = format!("`look_at_tests`: {OF_TESTS}");
    has_lines_and_checks(&flow, &[&tests]);
}

/// The default branch gets a new commit before the merge. So three steps
/// write the PR text, and each line is there one time.
#[test]
fn the_pr_text_after_a_join_has_each_answer_one_time() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    machine_tests(&mut flow, "show_github_checks");
    flow.new_master("other.txt", "other\n");
    machine_yes(&mut flow);
    flow.done_with_lessons();
    assert_ne!(flow.pushed(), first);
    let tests = format!("`look_at_tests`: {OF_TESTS}");
    let pr = format!("`approval`: {OF_PR}");
    has_lines_and_checks(&flow, &[&tests, &pr]);
    let body = flow.data("body");
    assert!(!body.contains(&first), "{body}");
}

/// The last answer counts. So the PR text does not name the machine checks
/// after a subsequent yes of the person.
#[test]
fn after_a_yes_of_the_person_the_pr_text_names_no_machine_check() {
    let mut flow = Flow::at_approval();
    machine_tests(&mut flow, "show_github_checks");
    assert!(flow.data("body").contains(OF_TESTS));
    let log = flow.run.dir.join("log.jsonl");
    let text = fs::read_to_string(&log).unwrap();
    let yes = json!({"step": "look_at_tests", "ok": true, "summary": "The person said yes. "});
    fs::write(&log, format!("{text}{yes}\n")).unwrap();
    assert!(flow.alone("show_github_checks"));
    let body = flow.data("body");
    assert!(!body.contains("machine checks"), "{body}");
}

/// A PR text that does not tell who gave the answer stops the merge.
#[test]
fn an_error_of_the_last_pr_text_merges_nothing() {
    let mut flow = Flow::at_approval();
    flow.put("refuse-edit", "HTTP 502: Bad Gateway");
    machine_yes(&mut flow);
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.contains("PR text"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
    // GitHub takes the text again, so the next try merges.
    flow.remove("refuse-edit");
    flow.go();
    flow.done_with_lessons();
    assert!(flow.data("body").contains(OF_PR));
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_yes_of_the_person_at_the_pr_question_changes_no_pr_text() {
    let mut flow = Flow::at_approval();
    let before = flow.data("bodies");
    flow.yes();
    flow.done_with_lessons();
    assert_eq!(flow.data("bodies"), before);
}

// ---------------------------------------------------------------------
// The errors in the records of the checks
// ---------------------------------------------------------------------

/// A simulated `sleep` that moves the simulated clock by 20 minutes.
const LONG_SLEEP: &str = r#"#!/bin/sh
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((c + 1200)) > "$CU_DATA/clock"
"#;

/// Does only `show_github_checks`. Its text for the question has `words`.
#[track_caller]
fn shows(flow: &mut Flow, words: &str) {
    let good = flow.alone("show_github_checks");
    let state = &flow.run.state;
    assert!(good, "{}", state.note);
    let said = &state.last.as_ref().unwrap().summary;
    assert!(said.contains(words), "no {words}: {said}");
}

/// Tells if the record of the GitHub checks has an error for the pushed
/// commit.
#[track_caller]
fn has_error(flow: &Flow) -> bool {
    let path = flow.run.dir.join("github-checks");
    let text = fs::read_to_string(path).unwrap();
    let sha = flow.pushed();
    let read = |line| serde_json::from_str::<Value>(line).unwrap();
    let mut all = text.lines().map(read);
    let own = all.find(|l| l["commit"] == sha.as_str()).unwrap();
    let error = own.get("error");
    assert!(error.is_none_or(Value::is_string), "{own}");
    error.is_some()
}

/// The run has a good record of an earlier start for the same commit. So the
/// record must tell that the last start had an error.
#[test]
fn the_record_of_the_github_checks_has_the_error_of_the_note() {
    let other = "0".repeat(40);
    for (file, text, told) in [
        ("old-prs", "ERROR", "merged PRs"),
        ("now-checks", "ERROR", "error of gh"),
        ("head", other.as_str(), "different commit"),
    ] {
        let mut flow = ready();
        flow.put(file, text);
        shows(&mut flow, told);
        assert!(has_error(&flow), "{told}");
        // The next start has no error, so its record has none.
        flow.remove(file);
        shows(&mut flow, "1 good");
        assert!(!has_error(&flow), "{told}");
    }
}

/// The last check gets its good result only at the time limit. So nobody
/// knows if a new check comes after it.
#[test]
fn the_record_of_the_github_checks_has_the_time_limit() {
    let mut flow = ready();
    flow.tool("sleep", LONG_SLEEP);
    let list = |bucket: &str| json!([{"name": "build", "bucket": bucket}]);
    flow.put("now-checks", &list("pending").to_string());
    flow.put("later-checks", &list("pass").to_string());
    flow.put("later-at", "3600");
    shows(&mut flow, "time limit");
    assert!(has_error(&flow));
}

/// GitHub refuses the results of the local checks, and then it takes them.
#[test]
fn the_record_of_the_local_checks_has_the_error_of_the_note() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.flow.put("refuse-status", "HTTP 403: no access");
    for error in [true, false] {
        if !error {
            local.flow.remove("refuse-status");
        }
        local.ask();
        let note = local.question();
        let words = "GitHub did not get each result";
        assert_eq!(note.contains(words), error, "{note}");
        let path = local.flow.run.dir.join("local-checks");
        let text = fs::read_to_string(path).unwrap();
        let found = text.lines().any(|l| l.starts_with("error "));
        assert_eq!(found, error, "{text}");
    }
}
