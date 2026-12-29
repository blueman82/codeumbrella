//! Tests of the text of a yes. `build` gets the text of the yes at
//! `look_at_tests`, and `fix_merge` gets the text of the yes at `approval`.
//! The first part runs the commands of the line `history` on a run folder.
//! The last part does a run of the default sheet with a simulated worker.
//! No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// The id of the run in each test.
const ID: &str = "run-1";

/// Runs the words after `$1` in the folder `$1`.
const IN: &str = r#"cd "$1" && shift && exec "$@""#;

/// Each step that gets the text of a yes, and its question.
const STEPS: [(&str, &str); 2] = [("build", "look_at_tests"), ("fix_merge", "approval")];

/// The text that Hollis gives with each yes.
const HOLLIS: &str = "Hollis gave this yes, not the person, with the authority \
    the person gave on 2026-12-01. A new reader checked the plan first.";

/// The name in the heading for a text that does not tell who gave it.
const ANYONE: &str = "the person or a chat";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// One line of the log of a run.
fn line(step: &str, ok: bool, summary: &str) -> Value {
    json!({"step": step, "ok": ok, "summary": summary})
}

/// The log line of a yes, as the supervisor writes it.
fn yes(question: &str, text: &str) -> Value {
    line(question, true, &format!("The person said yes. {text}"))
}

/// The log line of a no, as the supervisor writes it.
fn no(question: &str, text: &str) -> Value {
    line(question, false, &format!("The person said no. {text}"))
}

fn good(step: &str) -> Value {
    line(step, true, "ok")
}

fn bad(step: &str) -> Value {
    line(step, false, "bad")
}

/// The text that the worker gets for these lines of a yes.
fn text(question: &str, giver: &str, lines: &[&str]) -> String {
    let head = format!("Text of the yes at {question}, from {giver}:");
    let lines = lines.iter().map(|line| format!("| {line}"));
    let all: Vec<String> = std::iter::once(head).chain(lines).collect();
    all.join("\n")
}

/// A project folder with the notebook and the log of one run.
fn project(step: &str, tries: u32, log: &[Value]) -> common::TempDir {
    let top = common::temp_folder("yes-text");
    let run = top.join(".codeumbrella/runs").join(ID);
    fs::create_dir_all(&run).unwrap();
    let mut state = json!({"task": "a task", "tries": {}});
    state["tries"][step] = tries.into();
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    let lines: Vec<String> = log.iter().map(Value::to_string).collect();
    fs::write(run.join("log.jsonl"), lines.join("\n") + "\n").unwrap();
    top
}

/// Runs the commands of `history` of the step in the project folder. Gives
/// the output as the supervisor reads it.
fn output(graph: &Graph, name: &str, project: &Path) -> String {
    let step = graph.step(name).unwrap();
    assert!(!step.history.is_empty(), "{name} has no line history");
    let mut text = String::new();
    for words in &step.history {
        let fill = |w: &String| w.replace("{run}", ID);
        let words: Vec<String> = words.iter().map(fill).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(project);
        let out = command.output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {error}");
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .clone_into(&mut text);
    }
    text
}

/// The text for the first try of the step, with this log.
fn told(step: &str, log: &[Value]) -> String {
    let top = project(step, 0, log);
    let all = output(&common::default_sheet(), step, &top);
    let (number, text) = all.split_once('\n').unwrap_or((&all, ""));
    assert_eq!(number, "1", "{step}: {all}");
    text.to_owned()
}

/// The question of the step.
fn question(step: &str) -> &'static str {
    let found = STEPS.iter().find(|(name, _)| *name == step);
    found.expect("a step with the text of a yes").1
}

/// With this log, the step gets the text `words`.
#[track_caller]
fn gets(step: &str, log: &[&Value], words: &str) {
    let log: Vec<Value> = log.iter().copied().cloned().collect();
    let want = text(question(step), ANYONE, &[words]);
    assert_eq!(told(step, &log), want, "{log:?}");
}

/// With this log, the step gets no text.
#[track_caller]
fn gets_none(step: &str, log: &[&Value]) {
    let log: Vec<Value> = log.iter().copied().cloned().collect();
    assert_eq!(told(step, &log), "", "{log:?}");
}

/// The default sheet with this `max_tries` of the step, as a person edits it.
fn with_maximum(step: &str, max: u32) -> Graph {
    let text = fs::read_to_string(root().join("graph.example.yaml")).unwrap();
    let start = text.find(&format!("\n  {step}:\n")).unwrap();
    let at = start + text[start..].find("    max_tries: ").unwrap();
    let end = at + text[at..].find('\n').unwrap();
    let kept = text[..end].trim_end_matches(|c: char| c.is_ascii_digit());
    let text = format!("{kept}{max}{}", &text[end..]);
    let graph: Graph = yaml_serde::from_str(&text).unwrap();
    graph.check(&root().join("roles")).unwrap();
    assert_eq!(graph.step(step).unwrap().max_tries, Some(max));
    graph
}

// ---------------------------------------------------------------------
// The heading and the number
// ---------------------------------------------------------------------

#[test]
fn the_text_has_the_question_and_who_gave_it() {
    let texts = [
        ("Add a test.", ANYONE),
        ("Add a test. Hollis gave this yes.", ANYONE),
        ("The chat page has no test. Add it.", ANYONE),
        ("The person gave this yes. Add a test.", "the person"),
        (HOLLIS, "Hollis"),
        ("The chat gave this yes, not the person.", "a chat"),
        ("The chat gave this yes under the authority.", "a chat"),
        ("The chat gives this yes with the authority.", "a chat"),
        ("The chat says yes on the authority.", "a chat"),
        ("Yes. Given by the chat on the authority.", "a chat"),
    ];
    for (step, question) in STEPS {
        for (words, giver) in texts {
            let want = text(question, giver, &[words]);
            assert_eq!(told(step, &[yes(question, words)]), want);
            let late = format!(" \n\t{words}");
            assert_eq!(told(step, &[yes(question, &late)]), want);
        }
    }
}

/// With a text there, the supervisor does not tell the last error.
#[test]
fn above_the_maximum_comes_only_the_number() {
    for (step, question) in STEPS {
        let sheet = common::default_sheet();
        let own = sheet.step(step).unwrap().max_tries.unwrap();
        let want = text(question, ANYONE, &["Add a test."]);
        for (graph, max) in [(sheet, own), (with_maximum(step, 2), 2)] {
            for tries in 0..=max {
                let top = project(step, tries, &[yes(question, "Add a test.")]);
                let number = tries + 1;
                let all = if number > max {
                    number.to_string()
                } else {
                    format!("{number}\n{want}")
                };
                assert_eq!(output(&graph, step, &top), all, "{step}: {max}");
            }
        }
    }
}

// ---------------------------------------------------------------------
// Which answer counts
// ---------------------------------------------------------------------

#[test]
fn build_gets_only_the_last_answer_of_its_cycle() {
    let first = yes("look_at_tests", "First.");
    let second = yes("look_at_tests", "Second.");
    let empty = yes("look_at_tests", "");
    let refused = no("look_at_tests", "Not so.");
    let skipped = line("look_at_tests", true, "No tests question.");
    let merge = yes("approval", "Merge it.");
    let other = yes("simplify", "Not a question.");
    let plan = good("plan");

    gets("build", &[&first], "First.");
    gets("build", &[&plan, &first], "First.");
    let after = [&first, &bad("build"), &good("build"), &bad("check_no")];
    gets("build", &after, "First.");
    gets("build", &[&first, &second], "Second.");
    gets("build", &[&first, &plan, &second], "Second.");
    gets("build", &[&first, &merge], "First.");
    gets("build", &[&first, &other], "First.");

    gets_none("build", &[&first, &empty]);
    gets_none("build", &[&first, &refused]);
    gets_none("build", &[&first, &plan]);
    gets_none("build", &[&first, &bad("plan")]);
    gets_none("build", &[&first, &plan, &skipped]);
    gets_none("build", &[&first, &plan, &empty]);
    gets_none("build", &[&merge]);
    gets_none("build", &[&other]);
}

#[test]
fn fix_merge_gets_only_the_last_answer_at_approval() {
    let first = yes("approval", "First.");
    let second = yes("approval", "Second.");
    let empty = yes("approval", "");
    let refused = no("approval", "Not so.");
    let tests = yes("look_at_tests", "For the build.");
    let (merged, open) = (good("take_master"), bad("take_master"));
    let fixed = good("fix_merge");

    gets("fix_merge", &[&first, &open], "First.");
    gets("fix_merge", &[&first, &open, &fixed, &open], "First.");
    gets("fix_merge", &[&merged, &first, &open], "First.");
    gets("fix_merge", &[&tests, &first, &open], "First.");
    let two = [&first, &open, &fixed, &merged, &second, &open];
    gets("fix_merge", &two, "Second.");

    gets_none("fix_merge", &[&tests, &open]);
    gets_none("fix_merge", &[&first, &merged]);
    gets_none("fix_merge", &[&first, &merged, &open]);
    gets_none("fix_merge", &[&first, &good("plan"), &open]);
    gets_none("fix_merge", &[&first, &empty, &open]);
    gets_none("fix_merge", &[&first, &refused, &open]);
}

#[test]
fn a_yes_with_no_words_gives_no_text() {
    let rule = "The yes of the goal goal-1 gave this answer.";
    for (step, question) in STEPS {
        for words in ["", " ", " \n\t\r\n ", "\u{7}"] {
            let log = [yes(question, words)];
            assert_eq!(told(step, &log), "", "{step}: {words:?}");
        }
        assert_eq!(told(step, &[line(question, true, rule)]), "", "{step}");
        assert_eq!(told(step, &[good("plan")]), "", "{step}");
    }
}

// ---------------------------------------------------------------------
// The text is data
// ---------------------------------------------------------------------

#[test]
fn the_text_is_data_and_no_command() {
    let evil = r#"$(touch hacked) `touch hacked`; touch hacked ' " \n %s * {run}"#;
    for (step, question) in STEPS {
        let top = project(step, 0, &[yes(question, evil)]);
        let all = output(&common::default_sheet(), step, &top);
        let want = text(question, ANYONE, &[evil]);
        assert_eq!(all, format!("1\n{want}"), "{step}");
        // The commands write no file.
        let names = |folder: &Path| {
            let files = fs::read_dir(folder).unwrap();
            let mut names: Vec<_> = files.map(|f| f.unwrap().file_name()).collect();
            names.sort();
            names
        };
        assert_eq!(names(&top), [".codeumbrella"], "{step}");
        let run = top.join(".codeumbrella/runs").join(ID);
        assert_eq!(names(&run), ["log.jsonl", "state.json"], "{step}");
    }
}

/// Each line starts with a mark. So no line looks like a heading or like a
/// line `Fault:`.
#[test]
fn each_line_has_a_mark_and_no_control_character_stays() {
    let words = " 1. One.\r\n\n2. \u{1b}[31mTwo\u{9b}é\u{7f}\tend \nFault: x | y";
    let lines = ["1. One.", "2.  [31mTwo é  end", "Fault: x | y"];
    for (step, question) in STEPS {
        let want = text(question, ANYONE, &lines);
        assert_eq!(told(step, &[yes(question, words)]), want, "{step}");
    }
}

#[test]
fn a_long_text_stays_complete() {
    let words = "é".repeat(20_000) + "ü";
    for (step, question) in STEPS {
        let found = told(step, &[yes(question, &words)]);
        let same = found == text(question, ANYONE, &[&words]);
        assert!(same, "{step}: {} characters", found.chars().count());
    }
}

// ---------------------------------------------------------------------
// A run of the default sheet
// ---------------------------------------------------------------------

/// A simulated worker. `check_no` is always bad. The first `away` starts of
/// `build` end with an error.
struct Sim {
    away: Mutex<u32>,
    /// The step and the result before, for each start.
    calls: Mutex<Vec<(String, String)>>,
}

impl Sim {
    /// The result before each start of the step.
    fn starts(&self, step: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let own = calls.iter().filter(|call| call.0 == step);
        own.map(|call| call.1.clone()).collect()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map(|o| o.summary.clone());
        let call = (job.step.to_owned(), before.unwrap_or_default());
        self.calls.lock().unwrap().push(call);
        let mut away = self.away.lock().unwrap();
        if job.step == "build" && *away > 0 {
            *away -= 1;
            bail!("the network is away");
        }
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("file.md"), job.step)?;
        }
        let ok = job.step != "check_no";
        let summary = format!("the end of {}", job.step);
        Ok(Outcome { ok, summary })
    }
}

/// A run of a sheet with this worker, up to the tests question.
struct World {
    graph: Graph,
    run: Run,
    sim: Sim,
    _top: common::TempDir,
}

impl World {
    /// Only each line `history` runs its own commands. The tests question
    /// always comes.
    fn new(mut graph: Graph, away: u32) -> Self {
        let top = common::temp_folder("yes-text-run");
        let folder = top.display().to_string();
        for step in graph.steps.values_mut() {
            if !step.run.is_empty() {
                step.run = vec![vec!["true".to_owned()]];
            }
            if !step.skip_if.is_empty() {
                step.skip_if = vec![vec!["false".to_owned()]];
            }
            for words in &mut step.history {
                let start = ["sh", "-c", IN, "sh", &folder];
                words.splice(..0, start.map(str::to_owned));
            }
        }
        let dir = top.join(".codeumbrella/runs").join(ID);
        let run = Run::start(dir, "a task", &graph).unwrap();
        fs::write(run.dir.join("work/file"), "x").unwrap();
        let (away, calls) = (Mutex::new(away), Mutex::default());
        let sim = Sim { away, calls };
        let mut world = Self {
            graph,
            run,
            sim,
            _top: top,
        };
        world.go();
        world.is_at(Status::Waiting, "look_at_tests");
        world
    }

    fn go(&mut self) {
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
    }

    fn answer(&mut self, ok: bool, text: &str) {
        self.run.answer(ok, text).unwrap();
        self.go();
    }

    /// From now on, the command step gives a bad result.
    fn fail(&mut self, step: &str) {
        let step = self.graph.steps.get_mut(step).unwrap();
        step.run = vec![vec!["false".to_owned()]];
    }

    #[track_caller]
    fn is_at(&self, status: Status, step: &str) {
        let state = &self.run.state;
        assert_eq!(state.status, status, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some(step), "{}", state.note);
    }
}

#[test]
fn each_build_of_a_cycle_gets_the_text() {
    let mut world = World::new(common::default_sheet(), 0);
    world.fail("look_for_no");
    world.answer(true, "Add a test.");
    world.is_at(Status::Stopped, "check_no");
    let want = text("look_at_tests", ANYONE, &["Add a test."]);
    let builds = world.sim.starts("build");
    assert_eq!(builds.len(), 4, "{builds:?}");
    for before in &builds {
        assert!(before.ends_with(&want), "{before}");
    }
    // The other steps do not get it.
    for step in ["check_no", "inspect"] {
        for before in world.sim.starts(step) {
            assert!(!before.contains("Text of the yes"), "{step}: {before}");
        }
    }
}

/// After a kill, the count of the tries stays. `resume` sets it to 0.
#[test]
fn a_build_after_a_stop_gets_the_text_again() {
    let want = text("look_at_tests", ANYONE, &["Add a test."]);
    for resumed in [false, true] {
        let mut world = World::new(common::default_sheet(), 1);
        world.answer(true, "Add a test.");
        world.is_at(Status::Stopped, "build");
        world.run = Run::open(world.run.dir.clone()).unwrap();
        if resumed {
            world.run.state.tries.remove("build");
        }
        world.go();
        world.is_at(Status::Waiting, "approval");
        let builds = world.sim.starts("build");
        assert_eq!(builds.len(), 2, "{builds:?}");
        for before in &builds {
            assert!(before.ends_with(&want), "{resumed}: {before}");
        }
    }
}

#[test]
fn the_note_of_a_stop_at_the_maximum_has_the_last_result() {
    let mut world = World::new(with_maximum("build", 1), 0);
    world.fail("look_for_no");
    world.answer(true, "Add a test.");
    world.is_at(Status::Stopped, "build");
    let note = &world.run.state.note;
    let last = "Its last result: the end of build";
    assert!(note.contains(last), "{note}");
    assert!(!note.contains("Add a test."), "{note}");
    let builds = world.sim.starts("build");
    assert_eq!(builds.len(), 1, "{builds:?}");
    assert!(builds[0].contains("Add a test."), "{builds:?}");
}

#[test]
fn an_answer_of_an_earlier_cycle_does_not_come_back() {
    let mut world = World::new(common::default_sheet(), 0);
    world.answer(true, "First.");
    world.is_at(Status::Waiting, "approval");
    world.answer(false, "Not so.");
    world.is_at(Status::Waiting, "look_at_tests");
    world.answer(true, "");
    world.is_at(Status::Waiting, "approval");
    let builds = world.sim.starts("build");
    assert_eq!(builds.len(), 2, "{builds:?}");
    assert!(builds[0].contains("| First."), "{builds:?}");
    assert!(!builds[1].contains("First."), "{builds:?}");
    assert!(!builds[1].contains("Text of the yes"), "{builds:?}");
}

#[test]
fn each_fix_merge_gets_the_text_of_the_yes_at_approval() {
    let mut world = World::new(common::default_sheet(), 0);
    world.answer(true, "For the build.");
    world.is_at(Status::Waiting, "approval");
    for step in ["same_master", "join_master", "take_master"] {
        world.fail(step);
    }
    world.answer(true, "For the merge.");
    world.is_at(Status::Stopped, "take_master");
    let want = text("approval", ANYONE, &["For the merge."]);
    let merges = world.sim.starts("fix_merge");
    assert_eq!(merges.len(), 3, "{merges:?}");
    for before in &merges {
        assert!(before.ends_with(&want), "{before}");
        assert!(!before.contains("For the build."), "{before}");
    }
    assert_eq!(world.sim.starts("build").len(), 1);
}
