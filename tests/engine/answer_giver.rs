//! Tests of the record of an answer in `log.jsonl`. The record tells who gave
//! the answer: the person, a chat or Hollis. The start of the answer text
//! tells this to the supervisor. No AI, no network.
//!
//! With the block `ask_person` of the sheet, machine checks can give the
//! answer. The second part of this file tests their proofs.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, TaskPrint, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::symlink;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, fs, thread};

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

// ---------------------------------------------------------------------
// The machine checks give the answer
// ---------------------------------------------------------------------

const TESTS: &str = "look_at_tests";
const APPROVAL: &str = "approval";

/// A sheet with the two questions. `words` is between the attack and the tests
/// question, as `ste_check_plan` is in the default sheet. Two fans check the
/// code, as `check` and `run_tests` there. No path goes to the step `other`.
const TWO: &str = "start: plan
steps:
  plan: {role: planner, LINES, writes: [spec, tests, pr], next: attack}
  attack: {type: fan, role: attacker, fan: [risks, tests], next: words}
  risks: {role: attacker, LINES}
  tests: {role: attacker, LINES}
  words: {type: command, run: [[echo, 'good words']], next: look_at_tests}
  look_at_tests: {type: person, next: check}
  check: {type: fan, fan: [safety, use], next: run_tests}
  safety: {role: safety, LINES}
  use: {role: user, LINES}
  run_tests: {type: fan, fan: [suite], next: approval}
  suite: {role: checker, LINES}
  other: {role: safety, LINES}
  approval: {type: person, next: end}
  end: {type: command, run: [['true']]}
";

/// The text that replaces `LINES` in [`TWO`].
const LINES: &str = "provider: claude, model: m, effort: low";

/// The step `words` of a sheet that changes the plan after the first attack.
/// `PLACE` is a folder that is not there before the run.
const POLISH: &str = r#"words: {type: command, run: [[sh, -c, "! mkdir PLACE"]], on_bad: polish, next: look_at_tests}
  polish: {role: planner, LINES, writes: [spec], max_tries: 3, next: words}"#;

/// The line of each attacker: the plan has nothing for the person.
const PLAN: &str = "No person necessary: plan";

/// The line about the new tests.
const NEW: &str = "New tests: all bad before the code";

/// The line of the safety checker. `COMMIT` becomes the pushed commit.
const CHANGE: &str = "No person necessary: COMMIT";

/// The results of the two examples of [`SPEC`].
const AGREES: &str = "E1: agrees: a line.\nE2: agrees: a line.";

const SPEC: &str = "# Spec

1. Add a part.

## Examples for a user

- E1: type `a`. The command shows a line.
- E2: type `b`. The command shows a line.
";

/// A checklist with no open item.
const LIST: &str = "# PR text checklist\n\n- [x] Purpose.\n- [x] Cause.\n";

/// The start of the cause in the note of a question.
const NO_ANSWER: &str = "The machine checks gave no answer: ";

/// A simulated worker and the files of its run. At the start, each proof is
/// good. A test then changes one of them.
struct Checks {
    sheet: String,
    spec: Option<Vec<u8>>,
    list: Option<&'static str>,
    /// The text of each step.
    said: BTreeMap<&'static str, String>,
    /// The step with a bad result.
    bad: Option<&'static str>,
    /// The file that the change of the run has.
    path: &'static str,
    /// The name of that file before the change, if the change moves it.
    moved: Option<&'static str>,
    /// The files of the default branch, with their text.
    files: Vec<(&'static str, &'static [u8])>,
    /// The links of the default branch, with their target.
    links: Vec<(&'static str, &'static str)>,
    /// The path of a submodule, with its commit before and after the change.
    /// One digit is for the full commit. An empty text is for no submodule.
    module: Option<(&'static str, [&'static str; 2])>,
}

impl Checks {
    /// The values tell if the person gets the tests question and the PR
    /// question.
    fn new(tests: bool, pr: bool) -> Self {
        let values = format!("look_at_tests: {tests}, approval: {pr}");
        let sheet = TWO.replace("LINES", LINES);
        let said = [
            ("risks", PLAN.to_owned()),
            ("tests", format!("{NEW}\n{PLAN}")),
            ("safety", format!("Good.\n{CHANGE}")),
            ("use", AGREES.to_owned()),
        ];
        Self {
            sheet: format!("ask_person: {{{values}}}\n{sheet}"),
            spec: Some(SPEC.into()),
            list: Some(LIST),
            said: said.into(),
            bad: None,
            path: "src/a.rs",
            moved: None,
            files: Vec::new(),
            links: Vec::new(),
            module: None,
        }
    }

    /// Replaces this part of the sheet.
    fn change(&mut self, from: &str, to: &str) {
        let sheet = self.sheet.replace(from, to);
        assert_ne!(sheet, self.sheet, "the sheet has no {from}");
        self.sheet = sheet;
    }

    fn graph(&self) -> Graph {
        let graph = Graph::parse(&self.sheet).unwrap();
        graph.check(&roles()).unwrap();
        graph
    }
}

impl Worker for Checks {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            match paper.as_str() {
                "spec" => {
                    if let Some(text) = &self.spec {
                        fs::write(folder.join("spec.md"), text)?;
                    }
                }
                "pr" => {
                    if let Some(text) = self.list {
                        fs::write(folder.join("checklist.md"), text)?;
                    }
                }
                _ => fs::write(folder.join("a.rs"), "a test\n")?,
            }
        }
        let said = self.said.get(job.step).map_or("ok", String::as_str);
        let sha = fs::read_to_string(job.dir.join("sha"))?;
        let summary = said.replace("COMMIT", &sha);
        let ok = self.bad != Some(job.step);
        Ok(Outcome { ok, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Runs `git` in a folder with no settings of the computer. Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.arg("-C").arg(dir).args(args);
    let out = command.output().unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Makes a commit with a new file in the folder `made`. Gives the commit.
fn commit(made: &Path, path: &str) -> String {
    let file = made.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "x").unwrap();
    git(made, &["add", "--force", "."]);
    git(made, &["commit", "--quiet", "-m", "a file"]);
    git(made, &["rev-parse", "HEAD"])
}

/// Puts the submodule `path` at this commit into the index, or removes it.
/// Its folder stays empty, as with no checkout of the submodule.
fn set_module(made: &Path, path: &str, digit: &str) {
    fs::create_dir_all(made.join(path)).unwrap();
    if digit.is_empty() {
        git(made, &["update-index", "--force-remove", path]);
    } else {
        let entry = format!("160000,{},{path}", digit.repeat(40));
        git(made, &["update-index", "--add", "--cacheinfo", &entry]);
    }
}

/// Writes the record of the GitHub checks. `missing` names the missing checks.
fn github(dir: &Path, sha: &str, result: &str, missing: &[&str]) {
    let checks = json!([{"name": "lint", "result": result}]);
    let gone: Vec<Value> = missing.iter().map(|n| json!({"name": n})).collect();
    let line = json!({"commit": sha, "checks": checks, "missing": gone});
    fs::write(dir.join("github-checks"), format!("{line}\n")).unwrap();
}

/// Writes one line into the log, as an earlier step of the run.
fn logged(dir: &Path, step: &str, ok: bool, summary: &str) {
    let line = json!({"step": step, "ok": ok, "summary": summary});
    fs::write(dir.join("log.jsonl"), format!("{line}\n")).unwrap();
}

/// Starts a run. Its clean copy, its commit and its records are good. As in
/// the sheet, the clean copy has no checkout: no file, no index and no commit
/// at `HEAD`. So the folder `made` makes the commits.
fn start(checks: &Checks) -> (Run, common::TempDir) {
    let top = common::temp_folder("machine-answer");
    let place = top.join("run-1");
    let run = Run::start(place, "a task", &checks.graph()).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    let made = top.join("made");
    fs::create_dir_all(&made).unwrap();
    let branch = "--initial-branch=codeumbrella/run-1";
    git(&made, &["init", "--quiet", branch]);
    let path_of = |name: &str| {
        let path = made.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        path
    };
    for (name, text) in &checks.files {
        fs::write(path_of(name), text).unwrap();
    }
    for (name, target) in &checks.links {
        symlink(target, path_of(name)).unwrap();
    }
    if let Some((path, [before, _])) = checks.module {
        set_module(&made, path, before);
    }
    commit(&made, "first");
    if let Some(name) = checks.moved {
        commit(&made, name);
    }
    let (head, main) = ("refs/remotes/origin/HEAD", "refs/remotes/origin/master");
    git(&made, &["update-ref", main, "HEAD"]);
    git(&made, &["symbolic-ref", head, main]);
    // The new file has the same text, so `git` can see a rename.
    if let Some(name) = checks.moved {
        git(&made, &["rm", "--quiet", name]);
    }
    if let Some((path, [_, after])) = checks.module {
        set_module(&made, path, after);
    }
    let sha = commit(&made, checks.path);
    git(&made, &["symbolic-ref", "HEAD", "refs/heads/master"]);
    fs::remove_file(made.join(".git/index")).unwrap();
    let clean = run.dir.join("clean");
    fs::create_dir_all(&clean).unwrap();
    fs::rename(made.join(".git"), clean.join(".git")).unwrap();
    fs::write(run.dir.join("sha"), &sha).unwrap();
    for name in ["pushed", "tested"] {
        fs::write(run.dir.join(name), format!("{sha}\n")).unwrap();
    }
    github(&run.dir, &sha, "good", &[]);
    (run, top)
}

fn go(run: &mut Run, checks: &Checks) {
    run.go(&checks.graph(), &roles(), checks).unwrap();
}

fn done(run: &Run) {
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

/// The run waits for the person at the question `step`.
#[track_caller]
fn waits_at(run: &Run, step: &str, what: &str) {
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{what}: {note}");
    assert_eq!(run.state.at.as_deref(), Some(step), "{what}: {note}");
}

/// As `waits_at`. The note of the question tells why the machine checks gave
/// no answer.
#[track_caller]
fn asks(run: &Run, step: &str, what: &str) {
    waits_at(run, step, what);
    let note = &run.state.note;
    assert!(note.contains(NO_ANSWER), "{what}: {note}");
}

/// The tests question comes for these checks.
#[track_caller]
fn asks_about_the_tests(checks: &Checks, what: &str) {
    let (mut run, _top) = start(checks);
    go(&mut run, checks);
    asks(&run, TESTS, what);
}

/// The PR question comes for these checks, after a yes of the person to the
/// tests. `change` changes the run folder before that. It gets the commit.
#[track_caller]
fn asks_about_the_pr(checks: &Checks, what: &str, change: impl Fn(&Path, &str)) {
    let (mut run, _top) = start(checks);
    let sha = fs::read_to_string(run.dir.join("sha")).unwrap();
    change(&run.dir, &sha);
    go(&mut run, checks);
    waits_at(&run, TESTS, what);
    run.answer(true, "").unwrap();
    go(&mut run, checks);
    asks(&run, APPROVAL, what);
}

/// The machine checks answer the tests question. The PR question comes, and
/// its note has `cause`. `change` changes the run folder before that.
#[track_caller]
fn asks_with(checks: &Checks, cause: &str, change: impl Fn(&Path)) {
    let (mut run, _top) = start(checks);
    change(&run.dir);
    go(&mut run, checks);
    asks(&run, APPROVAL, cause);
    let note = &run.state.note;
    assert!(note.contains(cause), "{cause}: {note}");
}

/// The person answers the tests question. The machine checks can answer the
/// PR question.
fn pr_only() -> Checks {
    Checks::new(true, false)
}

fn no_change(_: &Path, _: &str) {}

#[test]
fn each_setting_turns_off_only_its_own_question() {
    let pairs = |tests| [(tests, true), (tests, false)];
    for (tests, pr) in [true, false].into_iter().flat_map(pairs) {
        let checks = Checks::new(tests, pr);
        let (mut run, _top) = start(&checks);
        go(&mut run, &checks);
        let mut asked = Vec::new();
        while run.state.status == Status::Waiting {
            asked.push(run.state.at.clone().unwrap());
            run.answer(true, "").unwrap();
            go(&mut run, &checks);
        }
        done(&run);
        let all = [(TESTS, tests), (APPROVAL, pr)];
        let want = all.iter().filter(|q| q.1).map(|q| q.0);
        let want: Vec<&str> = want.collect();
        assert_eq!(asked, want, "tests: {tests}, PR: {pr}");
    }
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn with_no_block_the_person_gets_each_question() {
    let mut checks = Checks::new(false, false);
    checks.sheet = TWO.replace("LINES", LINES);
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    waits_at(&run, TESTS, "no block");
    run.answer(true, "").unwrap();
    go(&mut run, &checks);
    waits_at(&run, APPROVAL, "no block");
}

#[test]
fn the_record_names_the_machine_checks_and_no_person() {
    let checks = Checks::new(false, false);
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    done(&run);
    let log = lines(&run.dir.join("log.jsonl"));
    let events = lines(&run.dir.join("events.jsonl"));
    let pr = ["safety", "use", "suite", "github-checks"];
    for (step, names) in [(TESTS, &["risks", "tests"][..]), (APPROVAL, &pr[..])] {
        let line = log.iter().find(|l| l["step"] == step).unwrap();
        let list = names.join(", ");
        let want = format!("The machine checks gave this answer: {list}.");
        assert_eq!(line["summary"], want.as_str());
        assert_eq!(line["ok"], true, "{line}");
        let is_answer = |e: &&Value| e["event"] == "answered" && e["step"] == step;
        let event = events.iter().find(is_answer).unwrap();
        assert_eq!(event["by"], "machine_checks", "{event}");
        assert_eq!(event["checks"], json!(names), "{event}");
        assert_eq!(event["ok"], true, "{event}");
        // The maximum of 3 answers works only with this count.
        assert_eq!(run.state.goal_yes.get(step), Some(&1), "{step}");
    }
}

/// A yes of the machine checks starts a new cycle, as each other yes does.
#[test]
fn an_answer_of_the_machine_checks_gives_new_tries() {
    let mut checks = Checks::new(false, false);
    let fan = "check: {type: fan, ";
    checks.change(fan, &format!("{fan}max_tries: 3, "));
    let question = "approval: {type: person, ";
    let to = format!("{question}reset_tries: [check], ");
    checks.change(question, &to);
    let (mut run, _top) = start(&checks);
    run.state.starts = 2;
    go(&mut run, &checks);
    done(&run);
    assert_eq!(run.state.tries.get("check"), Some(&0));
    assert_eq!(run.state.starts, 0);
}

/// A different command can read the notebook at each moment. It must see no
/// question that the machine checks answer.
#[test]
fn no_reader_sees_a_question_that_the_machine_checks_answer() {
    let checks = Checks::new(false, false);
    let (mut run, _top) = start(&checks);
    let (graph, notebook) = (checks.graph(), run.dir.join("state.json"));
    let ended = AtomicBool::new(false);
    let (result, seen) = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut seen = false;
            while !ended.load(Ordering::SeqCst) {
                let text = fs::read_to_string(&notebook).unwrap();
                let state: Value = serde_json::from_str(&text).unwrap();
                seen |= state["status"] == "Waiting";
            }
            seen
        });
        let result = run.go(&graph, &roles(), &checks);
        ended.store(true, Ordering::SeqCst);
        (result, reader.join().unwrap())
    });
    result.unwrap();
    done(&run);
    assert!(!seen, "the notebook had a question");
    let events = lines(&run.dir.join("events.jsonl"));
    let asked = events.iter().any(|e| e["event"] == "asked");
    assert!(!asked, "{events:?}");
}

#[test]
fn a_plan_with_a_missing_proof_asks_the_person() {
    let not_new = format!("{PLAN}\nI do not write `{NEW}`.");
    let rows = [
        ("risks", "No problem."),
        ("risks", "I do not give `No person necessary: plan`."),
        ("tests", NEW),
        ("tests", PLAN),
        ("tests", not_new.as_str()),
    ];
    for (step, text) in rows {
        let mut checks = Checks::new(false, false);
        checks.said.insert(step, text.to_owned());
        asks_about_the_tests(&checks, &format!("{step}: {text}"));
    }
}

#[test]
fn a_check_of_the_plan_that_is_not_complete_asks_the_person() {
    for step in ["risks", "tests"] {
        let mut checks = Checks::new(false, false);
        let text = format!("Not complete: the lint\n{NEW}\n{PLAN}");
        checks.said.insert(step, text);
        asks_about_the_tests(&checks, step);
    }
    for text in ["not checked: a link", "Not complete: a link"] {
        let mut checks = Checks::new(false, false);
        let sheet = checks.sheet.replace("good words", text);
        assert_ne!(sheet, checks.sheet);
        checks.sheet = sheet;
        asks_about_the_tests(&checks, text);
    }
}

#[test]
fn a_line_for_the_person_asks_the_person() {
    for line in [
        "For the person: look.",
        "- For the person: look.",
        "**For the person, no fault:** look.",
    ] {
        for step in ["risks", "tests"] {
            let mut checks = Checks::new(false, false);
            let text = format!("{NEW}\n{PLAN}\n{line}");
            checks.said.insert(step, text);
            asks_about_the_tests(&checks, &format!("{step}: {line}"));
        }
        for (step, good) in [("safety", CHANGE), ("use", AGREES), ("suite", "Good.")] {
            let mut checks = pr_only();
            checks.said.insert(step, format!("{good}\n{line}"));
            let what = format!("{step}: {line}");
            asks_about_the_pr(&checks, &what, no_change);
        }
    }
}

/// An earlier check has the line, and the last check does not. The step
/// `other` is no part of a fan, as `check_follow_ups` in the default sheet.
#[test]
fn an_earlier_line_for_the_person_asks_about_the_pr() {
    for step in ["safety", "suite", "other"] {
        asks_about_the_pr(&pr_only(), step, |dir, _| {
            logged(dir, step, true, "Good.\nFor the person: look.");
        });
    }
}

#[test]
fn an_open_part_of_the_spec_asks_the_person() {
    for head in [
        "## For the person",
        "\u{feff}## For the person",
        "### for the person",
        "**For the person:**",
        "## For a follow-up task",
    ] {
        let spec = format!("{head}\n\n- The chat: do a thing.\n\n{SPEC}");
        let mut checks = Checks::new(false, false);
        checks.spec = Some(spec.clone().into());
        asks_about_the_tests(&checks, head);
        let mut checks = pr_only();
        checks.spec = Some(spec.into());
        asks_about_the_pr(&checks, head, no_change);
    }
}

#[test]
fn a_spec_that_is_missing_or_not_readable_asks_the_person() {
    let mut broken = Vec::from(SPEC);
    broken.push(0xff);
    for spec in [None, Some(Vec::new()), Some(broken)] {
        let what = format!("{spec:?}");
        let mut checks = Checks::new(false, false);
        checks.spec.clone_from(&spec);
        asks_about_the_tests(&checks, &what);
        let mut checks = pr_only();
        checks.spec = spec;
        asks_about_the_pr(&checks, &what, no_change);
    }
}

/// The plan changed after the attack, so the attackers look at it again. That
/// is the same as in a goal.
#[test]
fn a_changed_plan_gets_a_new_attack_before_the_answer() {
    let top = common::temp_folder("machine-place");
    let place = top.join("one").display().to_string();
    let polish = POLISH.replace("LINES", LINES).replace("PLACE", &place);
    let words = "words: {type: command, run: [[echo, 'good words']], next: look_at_tests}";
    let mut checks = Checks::new(false, false);
    let sheet = checks.sheet.replace(words, &polish);
    assert_ne!(sheet, checks.sheet);
    checks.sheet = sheet;
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    done(&run);
    let log = lines(&run.dir.join("log.jsonl"));
    for step in ["risks", "tests"] {
        let count = log.iter().filter(|l| l["step"] == step).count();
        assert_eq!(count, 2, "{step}");
    }
}

/// Here each attack gets a changed plan after it. So the maximum of 3 new
/// attacks ends them, and the person gets the question.
#[test]
fn after_three_new_attacks_the_person_gets_the_tests_question() {
    let mut checks = Checks::new(false, false);
    let polish = format!(
        "next: polish}}\n  polish: {{role: planner, {LINES}, writes: [spec], next: words}}"
    );
    let sheet = checks.sheet.replace("next: words}", &polish);
    assert_ne!(sheet, checks.sheet);
    checks.sheet = sheet;
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    asks(&run, TESTS, "the maximum");
    let log = lines(&run.dir.join("log.jsonl"));
    for step in ["risks", "tests"] {
        let count = log.iter().filter(|l| l["step"] == step).count();
        assert_eq!(count, 4, "{step}");
    }
}

#[test]
fn a_change_with_a_missing_proof_asks_the_person() {
    let other = format!("No person necessary: {}", "0".repeat(40));
    let not_safe = format!("I do not write `{CHANGE}`.");
    let differs = format!("{AGREES}\nE2: differs: no line.");
    let in_part = format!("{AGREES}\nNot run: E2: the second part.");
    let rows = [
        ("safety", "Good."),
        ("safety", PLAN),
        ("safety", other.as_str()),
        ("safety", not_safe.as_str()),
        ("use", in_part.as_str()),
        ("use", "E1: agrees: a line."),
        ("use", "E1: agrees: a line.\nE2: differs: no line."),
        ("use", "E1: agrees: a line.\nNot run: E2: no tool."),
        ("use", "E1: agrees: a line.\nI give no `E2: agrees:`."),
        ("use", differs.as_str()),
        ("use", ""),
    ];
    for (step, text) in rows {
        let mut checks = pr_only();
        checks.said.insert(step, text.to_owned());
        let what = format!("{step}: {text}");
        asks_about_the_pr(&checks, &what, no_change);
    }
}

/// A check that did not run is not good. The part `suite` is in the second fan
/// that checks the code, as `check_tests` in the default sheet.
#[test]
fn a_check_that_did_not_run_asks_about_the_pr() {
    let safe = format!("Good.\n{CHANGE}");
    let kept = "Kept from the check before: Not run: full check";
    for (step, good) in [("safety", safe.as_str()), ("suite", "Good.")] {
        for text in [
            format!("{good}\nNot run: full check, `make all`"),
            format!("{good}\n- Not run: full check, `make all`"),
            format!("{kept}\n{good}"),
        ] {
            let mut checks = pr_only();
            let what = format!("{step}: {text}");
            checks.said.insert(step, text);
            asks_about_the_pr(&checks, &what, no_change);
        }
    }
}

/// A bad result can go to the next step and then to the PR question. The text
/// of the bad part has each proof, and each other step has a good result.
#[test]
fn a_bad_result_of_a_check_asks_about_the_pr() {
    for step in ["safety", "use", "suite"] {
        let mut checks = with_a_later_step(pr_only(), "No problem.");
        let first = "fan: [safety, use], next: run_tests";
        checks.change(first, &format!("{first}, on_bad: run_tests"));
        let second = "fan: [suite], next: other";
        let to = format!("{second}, on_bad: other, max_tries: 3");
        checks.change(second, &to);
        let other = format!("other: {{role: safety, {LINES}");
        checks.change(&other, &format!("{other}, max_tries: 3"));
        checks.bad = Some(step);
        asks_about_the_pr(&checks, step, no_change);
    }
}

/// Changes the sheet. The step `other` comes between the last fan and the PR
/// question, as `check_follow_ups` in the default sheet. It gives this text.
fn with_a_later_step(mut checks: Checks, said: &str) -> Checks {
    let fan = "fan: [suite], next: ";
    let (from, to) = (format!("{fan}approval"), format!("{fan}other"));
    checks.change(&from, &to);
    let other = format!("other: {{role: safety, {LINES}");
    checks.change(&other, &format!("{other}, next: approval"));
    checks.said.insert("other", said.to_owned());
    checks
}

/// A later step has the same role. Its text is no proof for the code, and it
/// hides no proof.
#[test]
fn only_the_fan_part_of_the_safety_checker_gives_the_proof() {
    let checks = with_a_later_step(Checks::new(false, false), "No problem.");
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    done(&run);
    let mut checks = with_a_later_step(pr_only(), CHANGE);
    checks.said.insert("safety", "Good.".to_owned());
    asks_about_the_pr(&checks, "a later proof", no_change);
    let checks = with_a_later_step(pr_only(), "For the person: look.");
    asks_about_the_pr(&checks, "a later line", no_change);
}

/// An earlier check has the proof for the same commit. The last check does not.
#[test]
fn only_the_last_text_of_a_checker_gives_the_proof() {
    for (step, proof) in [("safety", CHANGE), ("use", AGREES)] {
        let mut checks = pr_only();
        checks.said.insert(step, "Good.".to_owned());
        asks_about_the_pr(&checks, step, |dir, sha| {
            logged(dir, step, true, &proof.replace("COMMIT", sha));
        });
    }
}

/// The marks near the name of an example make no difference.
#[test]
fn each_form_of_an_example_must_have_a_good_result() {
    let forms = [
        ("### ", ""),
        ("### ", ": a name"),
        ("**", ".**"),
        ("- **", ":** a name"),
        ("", "."),
    ];
    for (left, right) in forms {
        let one = |n: u8| format!("{left}E{n}{right}\n\nType `a`.\n\n");
        let head = "# Spec\n\n## Examples for a user\n\n";
        let spec = format!("{head}{}{}", one(1), one(2));
        let what = one(2);
        let mut checks = Checks::new(false, false);
        checks.spec = Some(spec.clone().into());
        let (mut run, _top) = start(&checks);
        go(&mut run, &checks);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Done, "{what}: {note}");
        let mut checks = pr_only();
        checks.spec = Some(spec.into());
        let said = "E1: agrees: a line.";
        checks.said.insert("use", said.to_owned());
        asks_about_the_pr(&checks, &what, no_change);
    }
}

/// An example after a later heading is an example too.
#[test]
fn an_example_below_a_later_heading_must_have_a_good_result() {
    let spec = format!("{SPEC}\n## More\n\n- E3: type `c`. A line.\n");
    let mut checks = pr_only();
    checks.spec = Some(spec.into());
    asks_about_the_pr(&checks, "E3", no_change);
}

#[test]
fn a_spec_with_no_example_and_no_cause_asks_about_the_pr() {
    let empty = "# Spec\n\n## Examples for a user\n\nNothing.\n";
    let no_head = "# Spec\n\nNo example: no command changes.\n";
    let before = "No example: a cause.\n\n## Examples for a user\n\nNothing.\n";
    for spec in ["# Spec\n", empty, no_head, before] {
        let mut checks = pr_only();
        checks.spec = Some(spec.into());
        asks_about_the_pr(&checks, spec, no_change);
    }
}

#[test]
fn a_spec_that_tells_why_it_has_no_example_is_good() {
    let spec = "# Spec\n\n## Examples for a user\n\nNo example: no command changes.\n";
    let mut checks = Checks::new(false, false);
    checks.spec = Some(spec.into());
    checks.said.insert("use", "No command changes.".to_owned());
    let (mut run, _top) = start(&checks);
    go(&mut run, &checks);
    done(&run);
}

#[test]
fn an_open_item_or_no_checklist_asks_about_the_pr() {
    for list in [
        None,
        Some(""),
        Some("# PR text checklist\n"),
        Some("- [x] Purpose.\n- [ ] Cause. No fact.\n"),
        Some("- [x] Purpose.\n  - [ ] Cause. No fact.\n"),
    ] {
        let mut checks = pr_only();
        checks.list = list;
        asks_about_the_pr(&checks, &format!("{list:?}"), no_change);
    }
}

#[test]
fn a_record_that_is_missing_bad_or_of_a_different_commit_asks_about_the_pr() {
    let other = "0".repeat(40);
    for name in ["pushed", "tested", "github-checks"] {
        asks_about_the_pr(&pr_only(), name, |dir, _| {
            fs::remove_file(dir.join(name)).unwrap();
        });
        asks_about_the_pr(&pr_only(), name, |dir, _| {
            fs::write(dir.join(name), "{not a record").unwrap();
        });
    }
    asks_about_the_pr(&pr_only(), "tested", |dir, _| {
        fs::write(dir.join("tested"), format!("{other}\n")).unwrap();
    });
    asks_about_the_pr(&pr_only(), "a different commit", |dir, _| {
        github(dir, &other, "good", &[]);
    });
    asks_about_the_pr(&pr_only(), "a bad check", |dir, sha| {
        github(dir, sha, "bad", &[]);
    });
    asks_about_the_pr(&pr_only(), "a missing check", |dir, sha| {
        github(dir, sha, "good", &["test"]);
    });
    asks_about_the_pr(&pr_only(), "no clean copy", |dir, _| {
        fs::remove_dir_all(dir.join("clean")).unwrap();
    });
    asks_about_the_pr(&pr_only(), "no changed path", |dir, sha| {
        let main = "refs/remotes/origin/master";
        git(&dir.join("clean"), &["update-ref", main, sha]);
    });
}

/// Adds an error to the good record of the GitHub checks. The record has no
/// other sign of it.
fn github_error(dir: &Path) {
    let path = dir.join("github-checks");
    let text = fs::read_to_string(&path).unwrap();
    let mut line: Value = serde_json::from_str(&text).unwrap();
    line["error"] = json!("The list of the merged PRs has an error of gh.");
    fs::write(path, format!("{line}\n")).unwrap();
}

/// With an error of the step, nobody knows if a check is missing. The tests
/// of the record itself are in `tests/sheet/yes_giver.rs`.
#[test]
fn an_error_in_the_record_of_the_checks_asks_about_the_pr() {
    asks_about_the_pr(&pr_only(), "GitHub", |dir, _| github_error(dir));
    let mut checks = pr_only();
    checks.sheet = format!("checks: local\n{}", checks.sheet);
    asks_about_the_pr(&checks, "local", |dir, sha| {
        let lines = "good lint\nerror GitHub did not get each result\n";
        let record = format!("commit {sha}\n{lines}");
        fs::write(dir.join("local-checks"), record).unwrap();
    });
}

/// The rule of a goal reads only the checks and the missing checks of the
/// record. The command that started this test has the lock of the goal.
#[test]
fn an_error_in_the_record_changes_nothing_in_a_goal() {
    let checks = Checks::new(true, true);
    let (mut run, top) = start(&checks);
    let place = top.join("run-9");
    let mut goal = Run::start_goal(place, "a goal", &checks.graph()).unwrap();
    let mut hasher = DefaultHasher::new();
    "a task".as_bytes().hash(&mut hasher);
    let print = TaskPrint::Number(hasher.finish());
    goal.state.goal_tasks.insert("a.txt".to_owned(), print);
    goal.save().unwrap();
    fs::write(goal.dir.join("lock"), parent_id().to_string()).unwrap();
    run.state.goal = Some("run-9".to_owned());
    fs::write(run.dir.join("task.txt"), "a task").unwrap();
    log::event(&run.dir, "started", json!({"queue_file": "a.txt"}));
    let trial = "refs/remotes/origin/codeumbrella/run-9";
    let words = ["symbolic-ref", "refs/remotes/origin/HEAD", trial];
    git(&run.dir.join("clean"), &words);
    github_error(&run.dir);
    go(&mut run, &checks);
    done(&run);
    let cause = &run.state.goal_cause;
    assert_eq!(run.state.goal_yes.get(APPROVAL), Some(&1), "{cause}");
}

#[test]
fn the_local_checks_are_a_proof_with_their_line_in_the_sheet() {
    for (result, good) in [("good", true), ("bad", false), ("late", false)] {
        let mut checks = Checks::new(false, false);
        checks.sheet = format!("checks: local\n{}", checks.sheet);
        let (mut run, _top) = start(&checks);
        let sha = fs::read_to_string(run.dir.join("sha")).unwrap();
        let record = format!("commit {sha}\n{result} lint\n");
        fs::write(run.dir.join("local-checks"), record).unwrap();
        go(&mut run, &checks);
        if !good {
            asks(&run, APPROVAL, result);
            continue;
        }
        done(&run);
        let last = &run.state.results[APPROVAL].summary;
        let names = "safety, use, suite, local-checks.";
        assert!(last.ends_with(names), "{last}");
    }
}

#[test]
fn a_change_of_a_locked_or_a_rules_file_asks_about_the_pr() {
    for path in [
        ".github/a.yml",
        "sub/.Claude/a.md",
        ".codeumbrella/a",
        "AGENTS.md",
        "src/CLAUDE.md",
        "src/AGENTS.override.md",
        "docs/rules/a.md",
        "roles/a.md",
        "graph.example.yaml",
        // Capitals make no difference.
        "Agents.md",
        "src/Claude.md",
        "Docs/Rules/a.md",
        "Roles/a.md",
        "Graph.Example.yaml",
        // `git` puts such a name in quotation marks.
        ".github/\u{fc}.yml",
        "docs/rules/\u{fc}.md",
        "roles/a\nb.md",
    ] {
        let mut checks = pr_only();
        checks.path = path;
        asks_about_the_pr(&checks, path, no_change);
    }
}

/// The new path is free, and the path of before is not.
#[test]
fn a_move_out_of_a_locked_or_a_rules_folder_asks_about_the_pr() {
    for name in [".github/a.yml", "roles/a.md", "AGENTS.md"] {
        let mut checks = pr_only();
        checks.path = "src/b.md";
        checks.moved = Some(name);
        asks_about_the_pr(&checks, name, no_change);
    }
}

/// The text of a rules file. Its first byte is not UTF-8. The characters round
/// the name `testing.md` make no difference.
const RULES: &[u8] = b"\xff Read MyTesting.md2, `CHANGELOG.md` and
`docs/decisions.md`. The code is in `src/a.rs`.";

/// A rules file that names no page. `git` lists it before the other one, so a
/// test shows that the supervisor reads more than the first file.
const FIRST_RULES: (&str, &[u8]) = ("A/AGENTS.md", b"Read no page.");

/// A direct link with no file at its target. `git` lists it before the other
/// links, so a test shows that the supervisor reads more than the first link.
const FIRST_LINK: (&str, &str) = (".claude/0", "../none");

/// A change of the target changes what the guarded path has. `git` can put the
/// name of the first link in quotation marks. In the last row, the rules file
/// names the link.
#[test]
fn a_change_of_the_target_of_a_guarded_link_asks_about_the_pr() {
    for (path, link, target) in [
        ("docs/a.md", ".claude/\u{fc}.md", "../docs/a.md"),
        ("tools/b/c.md", ".claude/b", "../Tools/b"),
        ("CHANGELOG.md", "docs/rules/c.md", "../../CHANGELOG.md"),
        ("pages/a.md", "docs/testing.md", "../pages/a.md"),
    ] {
        let mut checks = Checks::new(false, false);
        checks.files = vec![FIRST_RULES, ("AGENTS.md", RULES)];
        checks.links = vec![FIRST_LINK, (link, target)];
        checks.path = path;
        asks_with(&checks, path, |_| {});
    }
}

/// Each row has the target of the guarded link, and the path of a second link.
/// A link before `..` counts too, because `..` then starts at its target.
#[test]
fn each_other_link_at_a_guarded_path_asks_about_the_pr() {
    for (target, second) in [
        ("/etc/hosts", "b"),
        ("../../a.md", "b"),
        ("../b", "b"),
        ("../B/a.rs", "b"),
        ("../b/../c.md", "b"),
        ("../tools", "tools/b"),
    ] {
        let mut checks = Checks::new(false, false);
        checks.links = vec![FIRST_LINK, (".claude/a", target), (second, "src")];
        asks_with(&checks, ".claude/a", |_| {});
    }
}

/// The last row moves the page, so the pushed commit does not have it.
#[test]
fn a_change_of_a_page_that_a_rules_file_names_asks_about_the_pr() {
    for (rules, path, moved) in [
        ("AGENTS.md", "docs/testing.MD", None),
        ("src/Claude.md", "sub/CHANGELOG.md", None),
        ("src/AGENTS.override.md", "b.rs", Some("docs/testing.md")),
    ] {
        let mut checks = Checks::new(false, false);
        checks.files = vec![FIRST_RULES, (rules, RULES)];
        checks.path = path;
        checks.moved = moved;
        asks_with(&checks, moved.unwrap_or(path), |_| {});
    }
}

/// This test is good before the work too. It is a guard of today. The links
/// and the submodule do not change.
#[test]
fn a_change_of_each_other_path_asks_nobody() {
    for path in [
        "docs/ab.md",
        "pages/notes.md",
        "CHANGELOG.md",
        "docs/decisions.md",
        "src/a.rs",
    ] {
        let mut checks = Checks::new(false, false);
        checks.files = vec![("AGENTS.md", RULES)];
        checks.links = vec![(".claude/a", "../docs/a"), ("b", "/etc/hosts")];
        checks.module = Some(("libs/a", ["1", "1"]));
        checks.path = path;
        let (mut run, _top) = start(&checks);
        go(&mut run, &checks);
        done(&run);
    }
}

/// The object of the file is gone, and `git` can list the changed paths.
#[test]
fn a_link_or_a_rules_file_that_git_cannot_read_asks_about_the_pr() {
    for name in ["AGENTS.md", ".claude/a"] {
        let mut checks = Checks::new(false, false);
        checks.files = vec![("AGENTS.md", RULES)];
        checks.links = vec![(".claude/a", "../docs/a")];
        asks_with(&checks, name, |dir| {
            let clean = dir.join("clean");
            let sha = fs::read_to_string(dir.join("sha")).unwrap();
            let id = git(&clean, &["rev-parse", &format!("{sha}:{name}")]);
            let (folder, file) = id.split_at(2);
            let objects = clean.join(".git/objects");
            fs::remove_file(objects.join(folder).join(file)).unwrap();
        });
    }
}

/// The line `ignore` tells `git diff` to hide a change of the submodule.
const MODULES: &[u8] = b"[submodule \"b\"]
\tpath = roles/b
\turl = ./b
\tignore = all
";

/// The change shows only the commit of a submodule, not its files. So nobody
/// can see if a rules file in it changed.
#[test]
fn each_changed_submodule_asks_about_the_pr() {
    for ids in [["", "1"], ["1", "2"], ["1", ""]] {
        let mut checks = Checks::new(false, false);
        checks.module = Some(("libs/a", ids));
        asks_with(&checks, "libs/a", |_| {});
    }
}

/// This test shows if `.gitmodules` can hide a guarded path. It is good before
/// the work too, because `git` reads no such file with no checkout.
#[test]
fn a_gitmodules_file_hides_no_guarded_path() {
    let mut checks = Checks::new(false, false);
    checks.files = vec![(".gitmodules", MODULES)];
    checks.module = Some(("roles/b", ["", "1"]));
    asks_with(&checks, "roles/b", |_| {});
}

/// The clean copy includes the config of the project, which can have this
/// setting of `git diff`.
#[test]
fn a_git_setting_hides_no_changed_submodule() {
    let mut checks = Checks::new(false, false);
    checks.module = Some(("libs/a", ["", "1"]));
    asks_with(&checks, "libs/a", |dir| {
        let setting = ["config", "diff.ignoreSubmodules", "all"];
        git(&dir.join("clean"), &setting);
    });
}

/// The line of `ste_check` for a text that the words checker did not check.
const NOT_CHECKED: &str = "not checked: checker_unavailable (paper pr: body.md)";

/// Each row has two results of `ste_check`, because a repair makes that step
/// run again. Only the last result counts, and only the start of a line.
#[test]
fn a_text_that_the_words_check_did_not_check_asks_about_the_pr() {
    let spaced = format!("STE note: paper lessons\n  {NOT_CHECKED}");
    let inner = "STE note: the text is not checked: a word";
    for (texts, good) in [
        (["", NOT_CHECKED], false),
        (["", spaced.as_str()], false),
        ([NOT_CHECKED, inner], true),
    ] {
        let checks = Checks::new(false, false);
        let (mut run, _top) = start(&checks);
        let line = |text: &str| json!({"step": "ste_check", "ok": true, "summary": text});
        let log = texts.map(|t| format!("{}\n", line(t))).concat();
        fs::write(run.dir.join("log.jsonl"), log).unwrap();
        go(&mut run, &checks);
        if good {
            done(&run);
            continue;
        }
        asks(&run, APPROVAL, NOT_CHECKED);
        let note = &run.state.note;
        assert!(note.contains(NOT_CHECKED), "{note}");
    }
}

/// A reader found a problem in the merged code, and no answer came after it.
#[test]
fn a_problem_in_the_joined_code_asks_about_the_pr() {
    asks_about_the_pr(&pr_only(), "joined code", |dir, _| {
        logged(dir, "check_joined", false, "a problem");
    });
}

/// A no of a chat or of Hollis counts as a no of the person.
#[test]
fn after_a_no_each_question_comes() {
    for giver in [PERSON, CHAT, HOLLIS] {
        for step in [TESTS, APPROVAL] {
            let what = format!("{giver}: {step}");
            let checks = Checks::new(false, false);
            let (mut run, _top) = start(&checks);
            let said = format!("{giver} said no. Not so.");
            logged(&run.dir, step, false, &said);
            go(&mut run, &checks);
            asks(&run, TESTS, &what);
            run.answer(true, "").unwrap();
            go(&mut run, &checks);
            asks(&run, APPROVAL, &what);
        }
    }
}

/// The output of `skip_if` when the sheet skips the tests question.
const SKIP: &str = "No tests question. Changed paper tests: a.rs";

/// A paper test changed, and no person saw it. So the person gets the PR
/// question. A later answer of the machine checks to the tests changes nothing.
#[test]
fn after_a_skipped_tests_question_the_person_gets_the_pr_question() {
    for tests in [true, false] {
        let mut checks = Checks::new(tests, false);
        let from = "look_at_tests: {type: person, ";
        let to = format!("{from}skip_if: [[echo, '{SKIP}']], ");
        checks.change(from, &to);
        let (mut run, _top) = start(&checks);
        go(&mut run, &checks);
        asks(&run, APPROVAL, &format!("tests: {tests}"));
    }
    let checks = Checks::new(false, false);
    let (mut run, _top) = start(&checks);
    logged(&run.dir, TESTS, true, SKIP);
    go(&mut run, &checks);
    asks(&run, APPROVAL, "an earlier skip");
}

/// A new plan or an outdated test changes a test that had a yes. So the person
/// sees the tests. The PR question does not change.
#[test]
fn after_a_new_plan_or_an_outdated_test_the_person_sees_the_tests() {
    let merged = "Merged commit: abc\nOutdated test: a.rs | a | b.rs:1 | bad";
    let new_plan = "New plan: the same fault came again.";
    let rows = [
        ("look_for_outdated_test", true, merged),
        ("repair", false, new_plan),
    ];
    for (step, ok, text) in rows {
        let checks = Checks::new(false, false);
        let (mut run, _top) = start(&checks);
        logged(&run.dir, step, ok, text);
        go(&mut run, &checks);
        asks(&run, TESTS, text);
        run.answer(true, "").unwrap();
        go(&mut run, &checks);
        done(&run);
    }
}

/// Here the last answer is from the person.
#[test]
fn after_a_yes_of_the_person_the_same_work_asks_the_person() {
    for step in [TESTS, APPROVAL] {
        let checks = Checks::new(false, false);
        let (mut run, _top) = start(&checks);
        run.state.goal_yes.insert(step.to_owned(), 3);
        go(&mut run, &checks);
        asks(&run, step, "three answers");
        run.answer(true, "").unwrap();
        // Only the same work is a cause for the second question.
        run.state.goal_yes.clear();
        go(&mut run, &checks);
        done(&run);
        run.state.at = Some(step.to_owned());
        go(&mut run, &checks);
        asks(&run, step, "the same work");
    }
}

#[test]
fn a_second_question_for_the_same_work_asks_the_person() {
    for step in [TESTS, APPROVAL] {
        let checks = Checks::new(false, false);
        let (mut run, _top) = start(&checks);
        go(&mut run, &checks);
        done(&run);
        run.state.at = Some(step.to_owned());
        go(&mut run, &checks);
        asks(&run, step, "the same work");
    }
}

/// The maximum of 3 is the same as for the rule of a goal.
#[test]
fn after_three_answers_the_person_gets_the_question() {
    for step in [TESTS, APPROVAL] {
        let checks = Checks::new(false, false);
        let (mut run, _top) = start(&checks);
        run.state.goal_yes.insert(step.to_owned(), 3);
        go(&mut run, &checks);
        asks(&run, step, "three answers");
    }
}

/// The sheet changes after the start. The run keeps the values of its start,
/// also after a new read of its notebook.
#[test]
fn a_run_uses_the_settings_from_its_start() {
    let (on, off) = (Checks::new(true, true), Checks::new(false, false));
    let (first, _top) = start(&on);
    let mut run = Run::open(first.dir.clone()).unwrap();
    go(&mut run, &off);
    waits_at(&run, TESTS, "on at the start");
    let (first, _top) = start(&off);
    let mut run = Run::open(first.dir.clone()).unwrap();
    go(&mut run, &on);
    done(&run);
}

/// A notebook from an earlier version does not have the two settings.
#[test]
fn a_run_of_an_earlier_version_asks_the_person() {
    let checks = Checks::new(false, false);
    let (first, _top) = start(&checks);
    let state = json!({
        "task": "a task", "status": "Running", "at": "plan", "note": "",
        "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(first.dir.join("state.json"), state.to_string()).unwrap();
    let mut run = Run::open(first.dir.clone()).unwrap();
    go(&mut run, &checks);
    waits_at(&run, TESTS, "an earlier version");
}

/// The command of the goal does not work here, so its rule gives no answer.
#[test]
fn a_task_run_of_a_goal_does_not_use_the_settings() {
    let checks = Checks::new(false, false);
    let graph = checks.graph();
    let (first, top) = start(&checks);
    let goal = Some("run-9".to_owned());
    let place = top.join("run-2");
    let mut run = Run::start_in_goal(place, "a task", &graph, goal).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::copy(first.dir.join("sha"), run.dir.join("sha")).unwrap();
    go(&mut run, &checks);
    waits_at(&run, TESTS, "a goal");
}

// ---------------------------------------------------------------------
// The warning at the start of a run
// ---------------------------------------------------------------------

/// The start of the warning line.
const WARNING: &str = "Warning:";

/// Starts `word` in a new project with this block. Gives the lines of the
/// output.
fn shown(word: &str, block: &str) -> Vec<String> {
    let dir = common::temp_folder("machine-warning");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    fs::create_dir_all(dir.join(".codeumbrella/roles")).unwrap();
    let steps = "start: one\ngoal: two\nsteps:\n  one: {type: person}\n  two: {type: person}\n";
    let sheet = format!("{block}{steps}");
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.current_dir(&*dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.args(["--min-free-gb", "0", word, "a text"]);
    let out = common::output(&mut command);
    assert!(out.status.success(), "{word}: {out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines().map(str::to_owned).collect()
}

#[test]
fn a_run_with_no_pr_question_shows_one_warning_after_its_id() {
    let all = shown("run", "ask_person: {approval: false}\n");
    let count = all.iter().filter(|l| l.starts_with(WARNING)).count();
    assert_eq!(count, 1, "{all:?}");
    let at = all.iter().position(|l| l.starts_with("Run:")).unwrap();
    let next = all.get(at + 1).unwrap();
    assert!(next.starts_with(WARNING), "{all:?}");
    assert!(next.contains("machine checks"), "{next}");
    assert!(next.contains(APPROVAL), "{next}");
}

#[test]
fn each_other_run_shows_no_warning() {
    let rows = [
        ("run", "ask_person: {look_at_tests: false}\n"),
        ("run", "ask_person: {approval: true}\n"),
        ("goal", "ask_person: {approval: false}\n"),
    ];
    for (word, block) in rows {
        let all = shown(word, block);
        let found = all.iter().any(|l| l.starts_with(WARNING));
        assert!(!found, "{word} {block}: {all:?}");
    }
}
