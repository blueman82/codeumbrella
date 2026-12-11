//! Tests: a problem in a lesson entry goes to the learner step
//! `correct_lesson`. The tests use a simulated worker. Only the step
//! `look_for_lesson` keeps its commands.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The five parts of the fan of `check`.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The time of a log line that a test writes.
const TIME: &str = "2026-12-02T10:00:00Z";

/// The report of the safety checker about a lesson entry.
const REPORT: &str = "lessons.md line 88: the entry is too general";

/// The line of a builder that names a lesson entry.
const LINE: &str = "Lesson entry: line 88 is too general";

/// A repair summary with the entry line as its second line.
const MARKED: &str = "I repaired the code.\nLesson entry: line 88 is too general";

/// A repair summary with the entry line in the middle of a line.
const MIDDLE: &str = "I repaired the code. Lesson entry: line 88 is too general";

/// A plain line of a summary. It names no lesson entry.
const FILES: &str = "I changed two files of the task.";

/// A repair summary that names no lesson entry.
const PLAIN: &str = "I repaired the code. I changed no lesson entry.";

/// A summary with the words in small letters.
const SMALL: &str = "I changed no lesson entry: each one is good.";

/// A summary with the words and no colon.
const NO_COLON: &str = "I found one bad Lesson entry in the report.";

/// A summary with a capital letter in the second word.
const CAPITAL: &str = "I changed no Lesson Entry: each one is good.";

/// A summary with the two words in two sentences.
const APART: &str = "Each Lesson is good. The entry: no change.";

/// The summary of a planner that finds no paper.
const NO_PAPER: &str = "No step owns this problem: no paper to correct.";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_sheet() -> Graph {
    let roles = root().join("roles");
    Graph::load(&root().join("graph.example.yaml"), &roles).unwrap()
}

/// A new empty project folder, with its full path.
fn project() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-lesson-entry-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

/// The default sheet for a run in `dir`. The step `look_for_lesson` reads
/// the log there. Each other command step does nothing, and the tests
/// question always comes.
fn sheet(dir: &Path) -> Graph {
    let mut graph = default_sheet();
    let full = format!("{}/.codeumbrella/runs/{{run}}", dir.display());
    for (name, step) in &mut graph.steps {
        if name == "look_for_lesson" {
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

/// Goes to the first tests question and says yes.
fn first_yes(run: &mut Run, graph: &Graph, worker: &Sim) {
    go(run, graph, worker);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    go(run, graph, worker);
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

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

/// This test is good before the code. The path of an entry gets no new
/// step, and no new step writes the paper `lessons`.
#[test]
fn the_entry_path_uses_the_steps_of_a_lesson_test() {
    let graph = default_sheet();
    let look = graph.step("look_for_lesson").unwrap();
    assert_eq!(look.on_bad.as_deref(), Some("correct_lesson"));
    assert_eq!(look.next.as_deref(), Some("write_pr"));
    let fix = graph.step("correct_lesson").unwrap();
    assert_eq!(fix.role.as_deref(), Some("learner"));
    assert_eq!(fix.writes, ["lessons"]);
    assert_eq!(fix.max_tries, Some(3));
    assert_eq!(fix.next.as_deref(), Some("write_pr"));
    for (name, step) in &graph.steps {
        let writes = step.writes.iter().any(|p| p == "lessons");
        let owner = ["learn", "correct_lesson", "correct_lessons"];
        let owner = owner.contains(&name.as_str());
        assert_eq!(writes, owner, "{name}");
    }
}

// ---------------------------------------------------------------------
// The path of a run
// ---------------------------------------------------------------------

#[test]
fn a_repair_with_a_lesson_entry_line_goes_to_the_learner() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_safety", &[(false, REPORT)]);
    sim.script("repair", &[(true, MARKED)]);
    first_yes(&mut run, &graph, &sim);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
    let want = [
        "repair good",
        "look_for_lesson bad",
        "correct_lesson good",
        "write_pr good",
        "size_check good",
        "ste_check good",
        "check good",
    ];
    let found = from_first(&steps(&run), "repair good", want.len());
    assert_eq!(found, want, "{:?}", steps(&run));
    // The learner gets each line of the builder as the result before.
    let got = sim.got("correct_lesson");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(LINE), "{}", got[0]);
    assert!(got[0].contains("I repaired the code."), "{}", got[0]);
    // The correction uses no try of the plan. The yes gave it new tries.
    assert_eq!(run.state.tries.get("plan"), Some(&0));
    assert_eq!(sim.got("plan").len(), 1);
    assert_eq!(run.state.tries.get("correct_lesson"), Some(&1));
}

/// This test is good before the code. It keeps the stop for a problem
/// that no step owns.
#[test]
fn a_bad_repair_with_an_entry_line_goes_to_the_plan_and_the_stop_stays() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_safety", &[(false, REPORT)]);
    sim.script("repair", &[(false, MARKED)]);
    sim.script("plan", &[(true, "good"), (false, NO_PAPER)]);
    first_yes(&mut run, &graph, &sim);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("plan"));
    let note = &run.state.note;
    assert!(note.contains("no paper to correct"), "{note}");
    let all = steps(&run);
    let lost = all.iter().any(|s| s.starts_with("look_for_lesson"));
    assert!(!lost, "{all:?}");
    let got = sim.got("correct_lesson");
    assert!(got.is_empty(), "{got:?}");
}

// ---------------------------------------------------------------------
// The step `look_for_lesson` alone
// ---------------------------------------------------------------------

/// One line of the log, with the fields that the supervisor writes.
fn line(step: &str, ok: bool, text: &str) -> String {
    let value = json!({"time": TIME, "step": step, "ok": ok, "seconds": 1, "summary": text});
    format!("{value}\n")
}

/// Does only the step `look_for_lesson` in the project `dir`, with this
/// log in the run folder. It gives the status and the note of the run.
fn look_in(dir: &Path, log: &str) -> (Status, String) {
    let mut graph = sheet(dir);
    let alone = graph.steps.get_mut("look_for_lesson");
    let alone = alone.expect("no step look_for_lesson");
    alone.next = None;
    alone.on_bad = None;
    let mut run = start(dir, &graph);
    fs::write(run.dir.join("log.jsonl"), log).unwrap();
    run.state.at = Some("look_for_lesson".to_owned());
    go(&mut run, &graph, &Sim::default());
    (run.state.status, run.state.note.clone())
}

/// Does only the step `look_for_lesson` in a new project folder.
fn only_look(log: &str) -> (Status, String) {
    look_in(&project(), log)
}

/// The number of commands in the summary of `attack`.
const COMMANDS: u32 = 5;

/// A summary that tries to run commands. Each command makes one file in
/// `dir`. The last line of the summary is `end`.
fn attack(dir: &Path, end: &str) -> String {
    let at = dir.display();
    let lines = [
        format!("I ran $(touch {at}/made-1) here."),
        format!("I ran `touch {at}/made-2` here."),
        format!("I ran \"; touch {at}/made-3; \" here."),
        format!("I ran '; touch {at}/made-4; ' here."),
        format!("touch {at}/made-5"),
        end.to_owned(),
    ];
    lines.join("\n")
}

#[test]
fn a_lesson_entry_line_in_the_last_repair_makes_the_step_bad() {
    let first = line("repair", true, PLAIN);
    let check = line("check", false, REPORT);
    for summary in [MARKED, MIDDLE] {
        let last = line("repair", true, summary);
        let log = format!("{first}{check}{last}");
        let (status, note) = only_look(&log);
        assert_eq!(status, Status::Stopped, "{summary}: {note}");
        // The error text has the summary of the repair.
        assert!(note.contains(LINE), "{note}");
        assert!(note.contains("I repaired the code."), "{note}");
    }
}

#[test]
fn a_lesson_entry_line_before_a_plain_line_makes_the_step_bad() {
    let top = format!("{LINE}\n{FILES}");
    let between = format!("{MARKED}\n{FILES}");
    for summary in [top, between] {
        let log = line("repair", true, &summary);
        let (status, note) = only_look(&log);
        assert_eq!(status, Status::Stopped, "{summary}: {note}");
        // The error text has each line of the summary.
        assert!(note.contains(LINE), "{note}");
        assert!(note.contains(FILES), "{note}");
    }
}

#[test]
fn look_for_lesson_runs_no_part_of_a_summary_with_an_entry_line() {
    let dir = project();
    let log = line("repair", true, &attack(&dir, LINE));
    let (status, note) = look_in(&dir, &log);
    assert_eq!(status, Status::Stopped, "{note}");
    for n in 1..=COMMANDS {
        let made = dir.join(format!("made-{n}"));
        assert!(!made.exists(), "{}", made.display());
    }
}

/// This test is good before the code. Only the two words with the
/// capital letter and the colon name a lesson entry.
#[test]
fn other_words_name_no_lesson_entry() {
    for summary in [PLAIN, SMALL, NO_COLON, CAPITAL, APART] {
        let log = line("repair", true, summary);
        let (status, note) = only_look(&log);
        assert_eq!(status, Status::Done, "{summary}: {note}");
    }
}

/// This test is good before the code. An entry line counts only in the
/// last line of the step `repair`.
#[test]
fn only_the_last_repair_line_counts_for_an_entry() {
    let first = line("repair", true, MARKED);
    let check = line("check", false, MARKED);
    let last = line("repair", true, PLAIN);
    let log = format!("{first}{check}{last}");
    let (status, note) = only_look(&log);
    assert_eq!(status, Status::Done, "{note}");

    let build = line("build", true, MARKED);
    let log = format!("{build}{check}");
    let (status, note) = only_look(&log);
    assert_eq!(status, Status::Done, "{note}");
}
