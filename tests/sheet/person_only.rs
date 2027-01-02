//! Tests: a bad repair goes to the plan after one try. The summary of the
//! repair, with its line `Person only:`, gets to the planner. These tests
//! do not test the move of a point to the person. They use a simulated
//! worker. Only the command step `look_for_outdated_test` runs its command.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{env, fs};

/// `check_tests` and the four parts of the fan `check`.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The report of the reviewer about a point with a long measurement.
const REPORT: &str = "Point 4 not found: no numbers of the first ingest.";

/// The line of a builder that names a point for the person.
const PERSON: &str = "Person only: point 4 needs a command of 20 minutes.";

/// A repair summary with the line for the person as its second line.
const SUMMARY: &str = "I repaired point 2 and committed it.\n\
                       Person only: point 4 needs a command of 20 minutes.";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty project folder, with its full path.
fn project() -> common::TempDir {
    common::temp_folder("person-only")
}

/// The default sheet for a run in the project `dir`. Only the command step
/// `look_for_outdated_test` runs its command there. The tests question always
/// comes.
fn sheet(dir: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let full = format!("{}/.codeumbrella/runs/{{run}}", dir.display());
    for (name, step) in &mut graph.steps {
        if name == "look_for_outdated_test" {
            for word in step.run.iter_mut().flatten() {
                *word = word.replace(".codeumbrella/runs/{run}", &full);
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
        if !step.skip_if.is_empty() {
            step.skip_if = vec![vec!["false".to_owned()]];
        }
    }
    graph
}

/// One scripted result of a step: `ok` and the summary.
type Reply = (bool, &'static str);

/// A simulated worker. Each step gives its scripted results first, then
/// good results. It records each step with the result before it.
#[derive(Default)]
struct Sim {
    replies: Mutex<BTreeMap<String, Vec<Reply>>>,
    calls: Mutex<Vec<(String, String)>>,
}

impl Sim {
    /// Sets the first results of the step `step`.
    fn script(&self, step: &str, list: &[Reply]) {
        let mut replies = self.replies.lock().unwrap();
        replies.insert(step.to_owned(), list.to_vec());
    }

    /// The results before each call of the step `name`.
    fn got(&self, name: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let mine = calls.iter().filter(|(s, _)| s == name);
        mine.map(|(_, before)| before.clone()).collect()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let entry = (job.step.to_owned(), before);
        self.calls.lock().unwrap().push(entry);
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("file.md"), job.step)?;
        }
        let mut replies = self.replies.lock().unwrap();
        let list = replies.entry(job.step.to_owned()).or_default();
        if list.is_empty() {
            let summary = format!("{} ran", job.step);
            return Ok(Outcome { ok: true, summary });
        }
        let (ok, summary) = list.remove(0);
        let summary = summary.to_owned();
        Ok(Outcome { ok, summary })
    }
}

/// A new run with one file in its work folder.
fn start(dir: &Path, graph: &Graph) -> Run {
    let folder = dir.join(".codeumbrella/runs/run-1");
    let run = Run::start(folder, "a task", graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run
}

fn go(run: &mut Run, graph: &Graph, worker: &Sim) {
    let roles = root().join("roles");
    run.go(graph, &roles, worker).unwrap();
}

/// Goes to the first tests question and says yes. The reviewer gives one
/// bad report, and the builder in `repair` names a point for the person.
fn to_second_question(run: &mut Run, graph: &Graph) -> Sim {
    let sim = Sim::default();
    sim.script("check_review", &[(false, REPORT)]);
    sim.script("repair", &[(false, SUMMARY)]);
    go(run, graph, &sim);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    go(run, graph, &sim);
    sim
}

/// The steps of the log, each with `good` or `bad`. The parts of the fan
/// are not in the list.
fn steps(run: &Run) -> Vec<String> {
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap();
        let ok = value["ok"].as_bool().unwrap();
        if PARTS.contains(&step) {
            continue;
        }
        let word = if ok { "good" } else { "bad" };
        found.push(format!("{step} {word}"));
    }
    found
}

/// The first `count` lines of `all` from the first line `first`.
fn from_first(all: &[String], first: &str, count: usize) -> Vec<String> {
    let at = all.iter().position(|s| s == first);
    let at = at.unwrap_or_else(|| panic!("no {first}: {all:?}"));
    all.iter().skip(at).take(count).cloned().collect()
}

/// This test is good before the code. A bad repair goes to the plan after
/// one try. The planner gets the full summary of the repair, and the
/// person gets the tests question.
#[test]
fn a_person_only_repair_goes_to_the_plan_after_one_try() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = to_second_question(&mut run, &graph);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("look_at_tests"), "{}", run.state.note);
    let want = [
        "repair bad",
        "look_for_outdated_test good",
        "plan good",
        "attack_risks good",
        "attack_tests good",
        "attack_plan good",
        "check_attack good",
        "before_fresh_attack good",
        "fresh_attack good",
        "ste_check_plan good",
    ];
    let found = from_first(&steps(&run), "repair bad", want.len());
    assert_eq!(found, want, "{:?}", steps(&run));
    assert_eq!(sim.got("repair").len(), 1);
    assert_eq!(run.state.tries.get("repair"), Some(&1));
    let got = sim.got("plan");
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got[1].contains(PERSON), "{}", got[1]);
    assert!(got[1].contains("I repaired point 2"), "{}", got[1]);
}

/// This test is good before the code. After a yes to the new plan, the run
/// builds again. It gets to the PR question with no second repair.
#[test]
fn a_yes_after_the_new_plan_goes_to_the_pr_question() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = to_second_question(&mut run, &graph);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    go(&mut run, &graph, &sim);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
    assert_eq!(sim.got("repair").len(), 1);
    assert_eq!(sim.got("build").len(), 2);
    // Each yes gave the plan new tries. No plan ran after the second one.
    assert_eq!(run.state.tries.get("plan"), Some(&0));
}
