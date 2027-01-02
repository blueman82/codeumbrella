//! Tests of the rule of a goal for an attack with two attackers at the same
//! time. Such an attack is a fan, and each part has the role `attacker`. With
//! the line `role: attacker`, an earlier attack does not hold the PR. The
//! worker is simulated. No Claude, no network.
//!
//! The last part is about a checker of such an attack that writes a line for
//! the person.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, TaskPrint, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::json;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::process::parent_id;
use std::path::PathBuf;
use std::sync::Mutex;

/// The id of the goal run.
const GOAL: &str = "run-1";

/// The text of the one task of the goal.
const TASK: &str = "Make part a\n";

/// The file name of that task in the queue.
const FILE: &str = "01-a.txt";

/// The text that replaces the word `ATTACKER` in a sheet.
const ATTACKER: &str = "{role: attacker, provider: claude, model: m, effort: low}";

/// The text that replaces the word `CHECKER` in a sheet.
const CHECKER: &str = "{role: safety, provider: claude, model: m, effort: low}";

/// One attack and the tests question. The step `words` is bad in its first
/// run only. Then `polish` writes the spec again, after the attack.
const POLISHED: &str = r#"start: attack
steps:
  attack: {type: fan, fan: [risks, tests], on_bad: fix, next: words}
  risks: ATTACKER
  tests: ATTACKER
  fix: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: attack}
  words: {type: command, run: [[sh, -c, "! mkdir PLACE"]], on_bad: polish, next: look_at_tests}
  polish: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: words}
  look_at_tests: {type: person, next: end}
  end: {type: command, run: [[true]]}
"#;

/// The line of the PR question in [`SHEET`].
const APPROVAL: &str = "approval: {type: person, next: end}";

/// The start of the line of the first attack in [`SHEET`].
const FIRST: &str = "attack: {type: fan, role: attacker, fan: [risks, tests],";

/// The start of the line of the second attack in [`SHEET`].
const SECOND: &str = "second: {type: fan, role: attacker,";

/// Two attacks, the tests question, a check and the PR question. No fan of
/// this sheet has the part `other`. The steps `spelling` and `layout` are
/// between each attack and the tests question. The default sheet has the step
/// `ste_check_plan` there.
const SHEET: &str = "start: attack
steps:
  attack: {type: fan, role: attacker, fan: [risks, tests], on_bad: fix, next: spelling}
  risks: ATTACKER
  tests: ATTACKER
  fix: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: second}
  second: {type: fan, role: attacker, fan: [risks_2, tests_2], on_bad: words, next: spelling}
  risks_2: ATTACKER
  tests_2: ATTACKER
  words: {type: command, run: [[true]], max_tries: 3, next: look_at_tests}
  spelling: {type: command, run: [[true]], next: layout}
  layout: {type: command, run: [[true]], next: look_at_tests}
  look_at_tests: {type: person, next: check}
  check: {type: fan, fan: [safety], next: approval}
  safety: CHECKER
  other: CHECKER
  approval: {type: person, next: end}
  end: {type: command, run: [[true]]}
";

/// A simulated worker. Each step in `bad` gives a bad result. A step in
/// `said` gives its own text.
#[derive(Default)]
struct Sim {
    bad: &'static [&'static str],
    said: Option<(&'static str, &'static str)>,
    /// In its first start, this step gives a bad result with this text.
    early: Option<(&'static str, &'static str)>,
    starts: Mutex<Vec<String>>,
}

impl Sim {
    /// Counts the starts of one step.
    fn count(&self, step: &str) -> usize {
        let starts = self.starts.lock().unwrap();
        starts.iter().filter(|s| *s == step).count()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.starts.lock().unwrap().push(job.step.to_owned());
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("spec.md"), "A plan.\n")?;
        }
        let first = self.count(job.step) == 1;
        let ok = !self.bad.contains(&job.step);
        let (ok, summary) = match (self.early, self.said) {
            (Some((step, text)), _) if first && step == job.step => (false, text.to_owned()),
            (_, Some((step, text))) if step == job.step => (ok, text.to_owned()),
            _ => (ok, format!("the result of {}", job.step)),
        };
        Ok(Outcome { ok, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Does a task run of a goal up to its question or its end. The command that
/// started this test has the lock of the goal, so the rule can answer.
fn task_run(sheet: &str, sim: &Sim) -> (Run, Graph, common::TempDir) {
    let dir = common::temp_folder("two-attackers");
    let place = dir.join("flag").display().to_string();
    let sheet = sheet.replace("ATTACKER", ATTACKER);
    let sheet = sheet.replace("CHECKER", CHECKER);
    let sheet = sheet.replace("PLACE", &place);
    let graph: Graph = yaml_serde::from_str(&sheet).unwrap();
    graph.check(&roles()).unwrap();

    let mut goal = Run::start_goal(dir.join(GOAL), "a goal", &graph).unwrap();
    let mut hasher = DefaultHasher::new();
    TASK.as_bytes().hash(&mut hasher);
    let print = TaskPrint::Number(hasher.finish());
    goal.state.goal_tasks.insert(FILE.to_owned(), print);
    goal.save().unwrap();
    fs::write(goal.dir.join("lock"), parent_id().to_string()).unwrap();

    let id = Some(GOAL.to_owned());
    let place = dir.join("run-2");
    let mut run = Run::start_in_goal(place, TASK, &graph, id).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::write(run.dir.join("task.txt"), TASK).unwrap();
    log::event(&run.dir, "started", json!({"queue_file": FILE}));
    run.go(&graph, &roles(), sim).unwrap();
    (run, graph, dir)
}

/// The run waits for the person at the question `step`.
fn waits_at(run: &Run, step: &str) {
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some(step), "{note}");
}

/// The rule gave its yes to the tests question and then no yes to the PR
/// question. The cause of the second one starts with `cause`.
fn holds_the_pr(sheet: &str, sim: &Sim, cause: &str) {
    let (run, _, _dir) = task_run(sheet, sim);
    waits_at(&run, "approval");
    let yes = run.state.goal_yes.get("look_at_tests");
    assert_eq!(yes, Some(&1), "{:?}", run.state.goal_yes);
    let found = &run.state.goal_cause;
    let want = format!("approval: {cause}");
    assert!(found.starts_with(&want), "no {want:?} in: {found}");
}

// ---------------------------------------------------------------------
// The tests question
// ---------------------------------------------------------------------

/// This is a wall. The text of the fan starts with the name of its first
/// part, so the words are not at the start of that text. A fan with no line
/// `role` has the same wall.
#[test]
fn a_part_that_is_not_complete_gets_no_yes_in_a_goal() {
    let text = "Not complete: the lint\nno fault";
    let bare = SHEET.replace(", role: attacker", "");
    assert_ne!(bare, SHEET);
    for sheet in [SHEET, bare.as_str()] {
        for part in ["risks", "tests"] {
            let sim = Sim {
                said: Some((part, text)),
                ..Sim::default()
            };
            let (run, _, _dir) = task_run(sheet, &sim);
            waits_at(&run, "look_at_tests");
            let cause = &run.state.goal_cause;
            assert!(cause.contains("Not complete: the lint"), "{part}: {cause}");
            assert!(run.state.goal_yes.is_empty(), "{part}");
        }
    }
}

/// A change of the spec after the attack starts the attack again. Then each
/// attacker looks at the new spec, not only one of them.
#[test]
fn a_change_after_the_attack_starts_the_two_attackers_again() {
    let sim = Sim::default();
    let (run, _, _dir) = task_run(POLISHED, &sim);
    let note = &run.state.note;
    assert_eq!(sim.count("polish"), 1, "{note}");
    assert_eq!(sim.count("risks"), 2, "{note}");
    assert_eq!(sim.count("tests"), 2, "{note}");
    assert_eq!(run.state.status, Status::Done, "{note}");
    let yes = run.state.goal_yes.get("look_at_tests");
    assert_eq!(yes, Some(&1), "{}", run.state.goal_cause);
}

// ---------------------------------------------------------------------
// The PR question
// ---------------------------------------------------------------------

/// The rule goes on to its next condition, which is the branch of the PR.
/// The simulated run has no such branch.
#[test]
fn an_earlier_attack_does_not_hold_the_pr_of_a_goal() {
    let target = "the target is the branch ";
    // The second attack did not run.
    holds_the_pr(SHEET, &Sim::default(), target);
    // The first attack was bad, and the second one was good.
    let sim = Sim {
        bad: &["tests"],
        ..Sim::default()
    };
    holds_the_pr(SHEET, &sim, target);
}

/// This is a wall. A sheet from before this change has no line `role` in a
/// fan. So each of its fans must have a good result, also an earlier attack.
#[test]
fn a_fan_with_no_role_line_holds_the_pr_of_a_goal() {
    let sim = Sim {
        bad: &["risks"],
        ..Sim::default()
    };
    for parts in ["risks, tests", "risks, other"] {
        let bare = format!("attack: {{type: fan, fan: [{parts}],");
        let sheet = SHEET.replace(FIRST, &bare);
        assert_ne!(sheet, SHEET);
        holds_the_pr(&sheet, &sim, "a bad result of attack");
    }
    // The second attack did not run.
    let sheet = SHEET.replace(SECOND, "second: {type: fan,");
    assert_ne!(sheet, SHEET);
    holds_the_pr(&sheet, &Sim::default(), "there is no result of second");
}

/// This is a wall. Only an earlier attack of the plan does not count.
#[test]
fn a_fan_after_the_tests_question_holds_the_pr_of_a_goal() {
    let late = "approval: {type: person, on_bad: late, next: end}
  late: {type: fan, LINES, max_tries: 3, next: end}
  look: ATTACKER";
    for lines in ["fan: [look, other]", "role: attacker, fan: [look]"] {
        let late = late.replace("LINES", lines);
        let sheet = SHEET.replace(APPROVAL, &late);
        assert_ne!(sheet, SHEET);
        // The second attack runs here, so only `late` has no result.
        let sim = Sim {
            bad: &["tests"],
            ..Sim::default()
        };
        holds_the_pr(&sheet, &sim, "there is no result of late");
    }
}

/// This is a wall. The person said yes to the tests after a bad last attack.
#[test]
fn a_bad_last_attack_holds_the_pr_of_a_goal() {
    let sim = Sim {
        bad: &["risks", "risks_2"],
        ..Sim::default()
    };
    let (mut run, graph, _dir) = task_run(SHEET, &sim);
    waits_at(&run, "look_at_tests");
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    waits_at(&run, "approval");
    let want = "approval: a bad result of second";
    assert_eq!(run.state.goal_cause, want);
}

/// This is a wall. An attack of a plan is no check of the code.
#[test]
fn a_sheet_with_only_attack_fans_holds_the_pr_of_a_goal() {
    let sheet = SHEET.replace("next: check}", "next: approval}");
    let away = |l: &&str| !l.starts_with("  check:") && !l.starts_with("  safety:");
    let lines: Vec<&str> = sheet.lines().filter(away).collect();
    let sheet = lines.join("\n");
    holds_the_pr(&sheet, &Sim::default(), "the sheet has no fan step");
}

// ---------------------------------------------------------------------
// A line for the person of a checker of the attack
// ---------------------------------------------------------------------

/// One attack with a checker of its result, the step `judge`. Then come the
/// tests question, a check of the code and the PR question.
const TEAM: &str = "start: attack
steps:
  attack: {type: fan, role: attacker, fan: [risks, tests], on_bad: judge, next: judge}
  risks: ATTACKER
  tests: ATTACKER
  judge: {role: verifier, provider: claude, model: m, effort: low, max_tries: 9, on_bad: fix, next: look_at_tests}
  fix: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: attack}
  look_at_tests: {type: person, next: check}
  check: {type: fan, fan: [safety], next: approval}
  safety: CHECKER
  approval: {type: person, next: end}
  end: {type: command, run: [[true]]}
";

/// Texts of a checker with a line for the person.
const FOR_PERSON: [&str; 3] = [
    "No problem.\nFor the person: look.",
    "- For the person: look.\nNo problem.",
    "No problem.\n**for the PERSON, no fault:** look.",
];

/// A text of a checker with these words in the middle of a line.
const NO_LINE: &str = "No problem. I write no line `For the person:`.";

/// The cause that holds a yes after such a line.
const CAUSE: &str = "judge has a line for the person";

/// Workers with such a line of the checker. The last one has the line only in
/// its first text. Then a correction and a good check with no line come.
fn with_a_line() -> Vec<Sim> {
    let last = FOR_PERSON.map(|text| Sim {
        said: Some(("judge", text)),
        ..Sim::default()
    });
    let first = Sim {
        early: Some(("judge", FOR_PERSON[0])),
        ..Sim::default()
    };
    last.into_iter().chain([first]).collect()
}

/// This is a wall. The yes of the person to the tests is no yes to the PR, so
/// the line holds the two questions.
#[test]
fn a_line_for_the_person_of_a_checker_holds_each_yes_of_a_goal() {
    for sim in with_a_line() {
        let (mut run, graph, _dir) = task_run(TEAM, &sim);
        waits_at(&run, "look_at_tests");
        let judge = run.state.results.get("judge");
        assert!(judge.is_some_and(|r| r.ok), "{judge:?}");
        let want = format!("look_at_tests: {CAUSE}");
        assert_eq!(run.state.goal_cause, want);
        let yes = &run.state.goal_yes;
        assert!(yes.is_empty(), "{yes:?}");

        run.answer(true, "").unwrap();
        run.go(&graph, &roles(), &sim).unwrap();
        waits_at(&run, "approval");
        let want = format!("approval: {CAUSE}");
        assert_eq!(run.state.goal_cause, want);
    }
    // These words in the middle of a line hold nothing. The line of an attacker
    // holds no yes of a goal, as before.
    for said in [("judge", NO_LINE), ("risks", FOR_PERSON[0])] {
        let sim = Sim {
            said: Some(said),
            ..Sim::default()
        };
        holds_the_pr(TEAM, &sim, "the target is the branch ");
    }
}

/// Does a run with no goal, in which machine checks can answer the two
/// questions. The person says yes to the tests. Gives the two notes.
fn machine_notes(sim: &Sim) -> [String; 2] {
    let block = "ask_person: {look_at_tests: false, approval: false}";
    let sheet = format!("{block}\n{TEAM}").replace("ATTACKER", ATTACKER);
    let graph = Graph::parse(&sheet.replace("CHECKER", CHECKER)).unwrap();
    graph.check(&roles()).unwrap();
    let dir = common::temp_folder("two-attackers-machine");
    let mut run = Run::start(dir.join("run-1"), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    waits_at(&run, "look_at_tests");
    let tests = run.state.note.clone();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    waits_at(&run, "approval");
    [tests, run.state.note.clone()]
}

/// This is the same wall for the machine checks. The simulated run has no other
/// proof, so this cause comes before a missing proof.
#[test]
fn a_line_for_the_person_of_a_checker_holds_each_yes_of_the_machine_checks() {
    let want = format!("The machine checks gave no answer: {CAUSE}.");
    for sim in with_a_line() {
        for note in machine_notes(&sim) {
            assert!(note.contains(&want), "no {want:?} in: {note}");
        }
    }
    let sim = Sim {
        said: Some(("judge", NO_LINE)),
        ..Sim::default()
    };
    for note in machine_notes(&sim) {
        assert!(!note.contains(CAUSE), "{note}");
    }
}
