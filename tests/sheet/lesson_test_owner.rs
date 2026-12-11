//! Tests: a problem in a lesson test goes to the step that owns the paper
//! `lessons`. The tests use a simulated worker. Only the step
//! `look_for_lesson` keeps its commands.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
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

/// The report of a checker about a lesson test.
const REPORT: &str = "tests/lesson_words.rs line 31: 24 words";

/// The line of a builder that names a lesson test.
const LINE: &str = "Lesson test: tests/lesson_words.rs line 31: 24 words";

/// The summary of a repair that names a lesson test in its second line.
const MARKED: &str = concat!(
    "I repaired the code.\n",
    "Lesson test: tests/lesson_words.rs line 31: 24 words",
);

/// The summary of a repair that names a lesson test in the middle of a line.
const MIDDLE: &str = concat!(
    "I repaired the code. ",
    "Lesson test: tests/lesson_words.rs line 31: 24 words",
);

/// A plain line of a summary. It names no lesson test.
const FILES: &str = "I changed two files of the task.";

/// The summary of a repair that names a lesson test in its first line.
const FIRST: &str = concat!(
    "Lesson test: tests/lesson_words.rs line 31: 24 words\n",
    "I changed two files of the task.",
);

/// The summary of a repair that names a lesson test between two lines.
const BETWEEN: &str = concat!(
    "I repaired the code.\n",
    "Lesson test: tests/lesson_words.rs line 31: 24 words\n",
    "I changed two files of the task.",
);

/// A summary of two lines that names no lesson test.
const TWO_LINES: &str = "I repaired the code.\nI changed two files of the task.";

/// A summary that has the words with no colon. It names no lesson test.
const NO_COLON: &str = "I found one bad Lesson test in the report.";

/// The summary of a repair that names no lesson test.
const PLAIN: &str = "I repaired the code. I changed no lesson test.";

/// A summary with the words in small letters. It names no lesson test.
const SMALL: &str = "I changed no lesson test: each one is good.";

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
    let name = format!("cu-lesson-owner-{}-{n}", std::process::id());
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

/// Answers the open question and goes on.
fn answer(run: &mut Run, graph: &Graph, worker: &Sim, ok: bool) {
    let words = if ok { "" } else { "Change the heading." };
    run.answer(ok, words).unwrap();
    go(run, graph, worker);
}

/// Goes to the first tests question and says yes.
fn first_yes(run: &mut Run, graph: &Graph, worker: &Sim) {
    go(run, graph, worker);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(run, graph, worker, true);
}

/// Says yes to the first tests and goes to the PR question.
fn to_approval(run: &mut Run, graph: &Graph, worker: &Sim) {
    first_yes(run, graph, worker);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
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

#[test]
fn the_default_sheet_has_the_two_steps_after_repair() {
    let graph = default_sheet();
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    assert_eq!(repair.on_bad.as_deref(), Some("plan"));
    assert_eq!(repair.max_tries, Some(3));

    let look = graph.step("look_for_lesson").unwrap();
    assert_eq!(look.kind, Kind::Command);
    assert_eq!(look.next.as_deref(), Some("write_pr"));
    assert_eq!(look.on_bad.as_deref(), Some("correct_lesson"));

    let fix = graph.step("correct_lesson").unwrap();
    assert_eq!(fix.kind, Kind::Worker);
    assert_eq!(fix.role.as_deref(), Some("learner"));
    assert_eq!(fix.reads, ["spec"]);
    assert_eq!(fix.writes, ["lessons"]);
    assert_eq!(fix.max_tries, Some(3));
    assert_eq!(fix.next.as_deref(), Some("write_pr"));
    assert_eq!(fix.on_bad, None);
}

#[test]
fn only_one_path_goes_to_each_new_step() {
    let graph = default_sheet();
    for (name, step) in &graph.steps {
        let targets = [step.next.as_deref(), step.on_bad.as_deref()];
        let to_look = targets.contains(&Some("look_for_lesson"));
        assert_eq!(to_look, name == "repair", "{name}");
        let to_fix = targets.contains(&Some("correct_lesson"));
        assert_eq!(to_fix, name == "look_for_lesson", "{name}");
    }
}

#[test]
fn only_the_learner_steps_write_the_paper_lessons() {
    let graph = default_sheet();
    for (name, step) in &graph.steps {
        let writes = step.writes.iter().any(|p| p == "lessons");
        let owner = ["learn", "correct_lesson", "correct_lessons"];
        let owner = owner.contains(&name.as_str());
        assert_eq!(writes, owner, "{name}");
    }
}

#[test]
fn the_tests_question_resets_the_tries_of_correct_lesson() {
    let graph = default_sheet();
    let tests = graph.step("look_at_tests").unwrap();
    let resets = &tests.reset_tries;
    for name in ["repair", "correct_lesson"] {
        assert!(resets.iter().any(|s| s == name), "{name}: {resets:?}");
    }
}

// ---------------------------------------------------------------------
// The path of a run
// ---------------------------------------------------------------------

#[test]
fn a_repair_with_a_lesson_test_line_goes_to_the_learner() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
    sim.script("repair", &[(true, MARKED)]);
    to_approval(&mut run, &graph, &sim);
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
    // The learner gets the line of the builder as the result before.
    let got = sim.got("correct_lesson");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(LINE), "{}", got[0]);
    // The correction uses no try of the plan. The yes gave it new tries.
    assert_eq!(run.state.tries.get("plan"), Some(&0));
    assert_eq!(sim.got("plan").len(), 1);
    assert_eq!(run.state.tries.get("correct_lesson"), Some(&1));
}

#[test]
fn a_repair_with_no_lesson_test_line_goes_to_the_writer() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
    sim.script("repair", &[(true, PLAIN)]);
    to_approval(&mut run, &graph, &sim);
    let want = [
        "repair good",
        "look_for_lesson good",
        "write_pr good",
        "size_check good",
        "ste_check good",
        "check good",
    ];
    let found = from_first(&steps(&run), "repair good", want.len());
    assert_eq!(found, want, "{:?}", steps(&run));
    let got = sim.got("correct_lesson");
    assert!(got.is_empty(), "{got:?}");
    // The writer gets the summary of the repair as the result before.
    let writes = sim.got("write_pr");
    let last = writes.last().expect("no write_pr");
    assert!(last.contains(PLAIN), "{last}");
}

#[test]
fn a_bad_correction_of_the_learner_stops_the_run() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
    sim.script("repair", &[(true, MARKED)]);
    sim.script("correct_lesson", &[(false, "I cannot commit.")]);
    first_yes(&mut run, &graph, &sim);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("correct_lesson"));
    let note = &run.state.note;
    assert!(note.contains("correct_lesson"), "{note}");
    assert!(note.contains("I cannot commit."), "{note}");
}

#[test]
fn a_new_cycle_gives_correct_lesson_new_tries() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    let bad = (false, REPORT);
    sim.script("check_tests", &[bad, bad, bad, (true, "good"), bad]);
    sim.script("repair", &[(true, MARKED); 4]);
    to_approval(&mut run, &graph, &sim);
    assert_eq!(sim.got("correct_lesson").len(), 3);
    assert_eq!(run.state.tries.get("correct_lesson"), Some(&3));

    // A no at the PR question, then a yes for the new tests.
    answer(&mut run, &graph, &sim, false);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(&mut run, &graph, &sim, true);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
    assert_eq!(sim.got("correct_lesson").len(), 4);
    assert_eq!(run.state.tries.get("correct_lesson"), Some(&1));
}

/// This test is good before the code. It keeps the stop for a problem
/// that no step owns.
#[test]
fn a_bad_repair_goes_to_the_plan_and_the_stop_stays() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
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
fn look_in(dir: &Path, log: Option<&str>) -> (Status, String) {
    let mut graph = sheet(dir);
    let alone = graph.steps.get_mut("look_for_lesson");
    let alone = alone.expect("no step look_for_lesson");
    alone.next = None;
    alone.on_bad = None;
    let mut run = start(dir, &graph);
    if let Some(log) = log {
        fs::write(run.dir.join("log.jsonl"), log).unwrap();
    }
    run.state.at = Some("look_for_lesson".to_owned());
    go(&mut run, &graph, &Sim::default());
    (run.state.status, run.state.note.clone())
}

/// Does only the step `look_for_lesson` in a new project folder.
fn only_look(log: Option<&str>) -> (Status, String) {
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
fn look_for_lesson_runs_no_part_of_the_summary() {
    let cases = [(LINE, Status::Stopped), (PLAIN, Status::Done)];
    for (end, want) in cases {
        let dir = project();
        let log = line("repair", true, &attack(&dir, end));
        let (status, note) = look_in(&dir, Some(&log));
        assert_eq!(status, want, "{end}: {note}");
        for n in 1..=COMMANDS {
            let made = dir.join(format!("made-{n}"));
            assert!(!made.exists(), "{}", made.display());
        }
    }
}

#[test]
fn a_lesson_test_line_in_the_last_repair_makes_the_step_bad() {
    let first = line("repair", true, PLAIN);
    let check = line("check", false, REPORT);
    for summary in [MARKED, MIDDLE] {
        let last = line("repair", true, summary);
        let log = format!("{first}{check}{last}");
        let (status, note) = only_look(Some(&log));
        assert_eq!(status, Status::Stopped, "{summary}");
        // The error text has the summary of the repair.
        assert!(note.contains(LINE), "{note}");
    }
}

#[test]
fn a_lesson_test_line_before_a_plain_line_makes_the_step_bad() {
    for summary in [FIRST, BETWEEN] {
        let log = line("repair", true, summary);
        let (status, note) = only_look(Some(&log));
        assert_eq!(status, Status::Stopped, "{summary}: {note}");
        // The error text has each line of the summary.
        assert!(note.contains(LINE), "{note}");
        assert!(note.contains(FILES), "{note}");
    }
    let log = line("repair", true, BETWEEN);
    let (_, note) = only_look(Some(&log));
    assert!(note.contains("I repaired the code."), "{note}");
}

#[test]
fn a_repair_with_the_line_first_goes_to_the_learner() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
    sim.script("repair", &[(true, FIRST)]);
    to_approval(&mut run, &graph, &sim);
    // The learner gets the two lines of the summary.
    let got = sim.got("correct_lesson");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].contains(LINE), "{}", got[0]);
    assert!(got[0].contains(FILES), "{}", got[0]);
}

#[test]
fn the_writer_gets_each_line_of_a_plain_summary() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let sim = Sim::default();
    sim.script("check_tests", &[(false, REPORT)]);
    sim.script("repair", &[(true, TWO_LINES)]);
    to_approval(&mut run, &graph, &sim);
    // The summary goes through the step `look_for_lesson`.
    let all = steps(&run);
    let looked = all.iter().any(|s| s == "look_for_lesson good");
    assert!(looked, "{all:?}");
    let got = sim.got("correct_lesson");
    assert!(got.is_empty(), "{got:?}");
    let writes = sim.got("write_pr");
    let last = writes.last().expect("no write_pr");
    assert!(last.contains("I repaired the code."), "{last}");
    assert!(last.contains(FILES), "{last}");
}

#[test]
fn the_words_with_no_colon_do_not_count() {
    let log = line("repair", true, NO_COLON);
    let (status, note) = only_look(Some(&log));
    assert_eq!(status, Status::Done, "{note}");
}

#[test]
fn only_the_last_repair_line_counts() {
    let first = line("repair", true, MARKED);
    let check = line("check", false, MARKED);
    let last = line("repair", true, PLAIN);
    let log = format!("{first}{check}{last}");
    let (status, note) = only_look(Some(&log));
    assert_eq!(status, Status::Done, "{note}");
}

#[test]
fn a_line_of_a_different_step_does_not_count() {
    let build = line("build", true, MARKED);
    let check = line("check", false, MARKED);
    let log = format!("{build}{check}");
    let (status, note) = only_look(Some(&log));
    assert_eq!(status, Status::Done, "{note}");
}

#[test]
fn the_words_in_small_letters_do_not_count() {
    for summary in [PLAIN, SMALL] {
        let log = line("repair", true, summary);
        let (status, note) = only_look(Some(&log));
        assert_eq!(status, Status::Done, "{summary}: {note}");
    }
}

#[test]
fn look_for_lesson_is_bad_when_it_cannot_read_the_log() {
    assert_eq!(only_look(None).0, Status::Stopped);
    assert_eq!(only_look(Some("not json\n")).0, Status::Stopped);
}
