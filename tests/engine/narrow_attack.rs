//! Tests of the rule of a goal after the last attack of a plan. An attack step
//! with the same step in `next` and `on_bad` starts no correction, so a good
//! result of it gets no yes. The worker is simulated. No Claude, no network.
//!
//! The second part has a sheet with the full team of a plan: the attackers, a
//! checker of their results, and a fresh attacker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, TaskPrint, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The id of the goal run.
const GOAL: &str = "run-1";

/// The text of the one task of the goal.
const TASK: &str = "Make part a\n";

/// The file name of that task in the queue.
const FILE: &str = "01-a.txt";

/// The attacks have the shape of the default sheet, but not its step names.
/// Only `last` has the same step in `next` and `on_bad`.
const SHEET: &str = "start: attack
steps:
  attack: {role: attacker, provider: claude, model: m, effort: low, on_bad: fix, next: words}
  fix: {role: planner, provider: claude, model: m, effort: low, writes: [spec], max_tries: 3, next: last}
  last: {role: attacker, provider: claude, model: m, effort: low, on_bad: words, next: words}
  words: {type: command, run: [[true]], max_tries: 3, next: look_at_tests}
  look_at_tests: {type: person, next: end}
  end: {type: command, run: [[true]]}
";

/// A simulated worker.
#[derive(Default)]
struct Sim {
    /// Each step in this list gives a bad result.
    bad: &'static [&'static str],
    /// Each checker in this list finds no correct problem.
    clears: &'static [&'static str],
    /// The text of a step. A different step gives a usual text.
    said: BTreeMap<&'static str, String>,
    /// A step gives an error one time for each position in this list.
    broken: Mutex<Vec<&'static str>>,
    calls: Mutex<Vec<String>>,
}

impl Sim {
    /// Tells if the step gives an error in this start.
    fn breaks(&self, step: &str) -> bool {
        let mut broken = self.broken.lock().unwrap();
        let at = broken.iter().position(|s| *s == step);
        at.map(|at| broken.remove(at)).is_some()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        if self.breaks(job.step) {
            bail!("no result");
        }
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("spec.md"), "A plan.\n")?;
        }
        // A checker agrees with the attack before it, if it does not clear it.
        let agrees = ["check", "check_2"].contains(&job.step);
        let ok = if agrees && !self.clears.contains(&job.step) {
            job.before.is_none_or(|b| b.ok)
        } else {
            !self.bad.contains(&job.step)
        };
        let usual = || format!("the result of {}", job.step);
        let summary = self.said.get(job.step).cloned().unwrap_or_else(usual);
        Ok(Outcome { ok, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Does a task run of a goal up to its question or its end. The command that
/// started this test has the lock of the goal, so the rule can answer.
fn goal_run(graph: &Graph, sim: &Sim) -> (Run, common::TempDir) {
    let dir = common::temp_folder("narrow-attack");
    graph.check(&roles()).unwrap();

    let mut goal = Run::start_goal(dir.join(GOAL), "a goal", graph).unwrap();
    let mut hasher = DefaultHasher::new();
    TASK.as_bytes().hash(&mut hasher);
    let print = TaskPrint::Number(hasher.finish());
    goal.state.goal_tasks.insert(FILE.to_owned(), print);
    goal.save().unwrap();
    fs::write(goal.dir.join("lock"), parent_id().to_string()).unwrap();

    let id = Some(GOAL.to_owned());
    let place = dir.join("run-2");
    let mut run = Run::start_in_goal(place, TASK, graph, id).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::write(run.dir.join("task.txt"), TASK).unwrap();
    log::event(&run.dir, "started", json!({"queue_file": FILE}));
    run.go(graph, &roles(), sim).unwrap();
    (run, dir)
}

/// A task run of a goal with [`SHEET`]. Each step in `bad` gives a bad result.
fn task_run(bad: &'static [&'static str]) -> (Run, common::TempDir) {
    let graph: Graph = yaml_serde::from_str(SHEET).unwrap();
    let sim = Sim {
        bad,
        ..Sim::default()
    };
    goal_run(&graph, &sim)
}

/// The run waits for the person at the tests question. The rule gave no yes,
/// and `cause` is its cause.
fn waits_for_the_person(run: &Run, cause: &str) {
    let state = &run.state;
    let note = &state.note;
    assert_eq!(state.status, Status::Waiting, "{note}");
    assert_eq!(state.at.as_deref(), Some("look_at_tests"), "{note}");
    assert!(note.contains("Step look_at_tests is for you."), "{note}");
    assert_eq!(state.goal_cause, format!("look_at_tests: {cause}"));
    assert!(state.goal_yes.is_empty(), "{:?}", state.goal_yes);
}

/// This is a wall. The last attack is good, but it is not a full attack.
#[test]
fn a_good_last_attack_that_starts_no_correction_gets_no_yes_in_a_goal() {
    let (run, _dir) = task_run(&["attack"]);
    let last = run.state.results.get("last");
    assert!(last.is_some_and(|r| r.ok), "{last:?}");
    let cause = "the last attack comes from a step that starts no correction";
    waits_for_the_person(&run, cause);
}

/// The sheet also has the step `last` here, but that step did not run.
#[test]
fn a_good_usual_attack_gets_the_yes_in_a_goal() {
    let (run, _dir) = task_run(&[]);
    let state = &run.state;
    assert!(!state.results.contains_key("last"), "{:?}", state.results);
    let cause = &state.goal_cause;
    assert_eq!(state.status, Status::Done, "{cause} {}", state.note);
    assert_eq!(state.goal_yes.get("look_at_tests"), Some(&1), "{cause}");
}

/// The text of a bad attack tells the person more than the new cause.
#[test]
fn a_bad_last_attack_keeps_its_own_cause_in_a_goal() {
    let (run, _dir) = task_run(&["attack", "last"]);
    waits_for_the_person(&run, "the result of last");
}

// ---------------------------------------------------------------------
// The full team of a plan
// ---------------------------------------------------------------------

/// The shape of the default sheet with the full team. `LINES` becomes the
/// lines of a worker. The step names are not those of the default sheet.
const TEAM: &str = "start: plan
steps:
  plan: {role: planner, LINES, writes: [spec], next: attack}
  attack: {type: fan, role: attacker, fan: [risks, tests], on_bad: check, next: check}
  risks: {role: attacker, LINES}
  tests: {role: attacker, LINES}
  check: {role: verifier, LINES, max_tries: 9, on_bad: fix, next: hide}
  fix: {role: planner, LINES, writes: [spec], max_tries: 3, next: last}
  last: {role: attacker, LINES, on_bad: words, next: hide}
  hide: {type: command, run: [['true']], next: fresh}
  fresh: {role: attacker, LINES, on_bad: check_2, next: words}
  check_2: {role: verifier, LINES, max_tries: 9, on_bad: fix_2, next: words}
  fix_2: {role: planner, LINES, writes: [spec], max_tries: 3, next: close}
  close: {role: attacker, LINES, on_bad: words, next: words}
  words: {type: command, run: [['true']], on_bad: polish, max_tries: 9, next: look_at_tests}
  polish: {role: planner, LINES, writes: [spec], max_tries: 3, next: words}
  look_at_tests: {type: person, next: code}
  code: {type: fan, fan: [reader], next: approval}
  reader: {role: checker, LINES}
  approval: {type: person}
";

/// The line of each attacker: the plan has nothing for the person.
const PLAN: &str = "No person necessary: plan";

/// The line about the new tests.
const NEW: &str = "New tests: all bad before the code";

/// Gives a sheet, in which the second text replaces the first one.
type Sheet = fn(&str, &str) -> Graph;

/// The sheet of the team with its checks, and with no check.
const BOTH: [Sheet; 2] = [team, no_checks];

/// Reads a sheet, in which `LINES` becomes the lines of a worker.
fn parse(sheet: &str) -> Graph {
    let lines = "provider: claude, model: m, effort: low";
    Graph::parse(&sheet.replace("LINES", lines)).unwrap()
}

/// The sheet of the team. In it, `to` replaces `from`.
fn team(from: &str, to: &str) -> Graph {
    parse(&TEAM.replace(from, to))
}

/// The same sheet after the person removed only its checks. A bad attack then
/// goes directly to its correction.
fn no_checks(from: &str, to: &str) -> Graph {
    let sheet = TEAM.replace("on_bad: check, next: check", "on_bad: fix, next: hide");
    let sheet = sheet.replace("on_bad: check_2", "on_bad: fix_2");
    let stays = |l: &&str| !l.starts_with("  check");
    let lines: Vec<&str> = sheet.lines().filter(stays).collect();
    parse(&lines.join("\n").replace(from, to))
}

/// The rule of the goal gave a yes to the tests question.
fn has_the_yes(run: &Run) {
    let state = &run.state;
    let (cause, note) = (&state.goal_cause, &state.note);
    let yes = state.goal_yes.get("look_at_tests");
    assert_eq!(yes, Some(&1), "{cause} {note}");
}

/// The run waits at the tests question, and no rule gave a yes.
#[track_caller]
fn has_no_yes(run: &Run, what: &str) {
    let state = &run.state;
    let (at, note) = (state.at.as_deref(), &state.note);
    assert_eq!(state.status, Status::Waiting, "{what}: {note}");
    assert_eq!(at, Some("look_at_tests"), "{what}: {note}");
    assert!(state.goal_yes.is_empty(), "{what}: {:?}", state.goal_yes);
}

/// The person says yes to the tests. Gives the cause that then holds the PR
/// question in a goal.
#[track_caller]
fn pr_cause(run: &mut Run, graph: &Graph, sim: &Sim) -> String {
    run.answer(true, "").unwrap();
    run.go(graph, &roles(), sim).unwrap();
    let state = &run.state;
    assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
    state.goal_cause.clone()
}

/// The cause that holds the PR question with a good team. It is the branch of
/// the PR, because a simulated run has no such branch.
fn usual_cause() -> String {
    let (run, _dir) = goal_run(&team("", ""), &Sim::default());
    has_the_yes(&run);
    let cause = run.state.goal_cause.clone();
    let want = "approval: the target is the branch ";
    assert!(cause.starts_with(want), "{cause}");
    cause
}

/// The person says yes to the tests. Then the team holds the PR question.
#[track_caller]
fn team_holds_the_pr(run: &mut Run, graph: &Graph, sim: &Sim, what: &str) {
    assert_ne!(pr_cause(run, graph, sim), usual_cause(), "{what}");
}

#[test]
fn a_full_team_with_good_results_gets_the_yes_in_a_goal() {
    let sim = Sim::default();
    let (run, _dir) = goal_run(&team("", ""), &sim);
    has_the_yes(&run);
    assert!(run.state.results.contains_key("fresh"));
}

/// This is a wall. A checker gives no approval, so it changes no bad attack
/// into a good one. After a correction of the third attack or of the fresh
/// look, no full attack comes.
#[test]
fn in_a_goal_the_person_gets_the_question_after_each_bad_attack_of_the_team() {
    let rows: [(&str, &'static [&'static str], &'static [&'static str]); 4] = [
        ("a cleared attack", &["risks"], &["check"]),
        ("a cleared fresh look", &["fresh"], &["check_2"]),
        ("a good attack after the last correction", &["risks"], &[]),
        ("a good attack after the fresh look", &["fresh"], &[]),
    ];
    for (what, bad, clears) in rows {
        let sim = Sim {
            bad,
            clears,
            ..Sim::default()
        };
        let (run, _dir) = goal_run(&team("", ""), &sim);
        has_no_yes(&run, what);
    }
}

/// This is a wall too. The fresh look is the last attack, but it does not
/// hide a part that did not complete before it.
#[test]
fn in_a_goal_each_result_of_the_team_must_be_complete() {
    let graph = team("", "");
    for step in ["risks", "tests", "check", "fresh"] {
        let said = [(step, "Not complete: a log\nno fault".to_owned())];
        let sim = Sim {
            said: said.into(),
            ..Sim::default()
        };
        let (mut run, _dir) = goal_run(&graph, &sim);
        has_no_yes(&run, step);
        team_holds_the_pr(&mut run, &graph, &sim, step);
    }
}

/// An error of the step before the fresh look sends the run to the question
/// here. So the fresh attacker gave no result.
#[test]
fn in_a_goal_a_missing_fresh_look_gives_no_yes() {
    let from = "run: [['true']], next: fresh";
    let to = "run: [['false']], on_bad: words, next: fresh";
    let sim = Sim::default();
    for sheet in BOTH {
        let graph = sheet(from, to);
        let (mut run, _dir) = goal_run(&graph, &sim);
        assert!(!run.state.results.contains_key("fresh"));
        has_no_yes(&run, "no fresh look");
        team_holds_the_pr(&mut run, &graph, &sim, "no fresh look");
    }
}

/// This is a wall. In a sheet with no check, the fresh look is the last attack
/// too. It does not hide the attack before it.
#[test]
fn a_team_with_no_check_keeps_its_walls_in_a_goal() {
    let graph = no_checks("", "");
    let (run, _dir) = goal_run(&graph, &Sim::default());
    has_the_yes(&run);

    // Only a narrow attack comes after each of these corrections.
    let rows: [&'static [&'static str]; 2] = [&["risks"], &["fresh"]];
    for bad in rows {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (run, _dir) = goal_run(&graph, &sim);
        has_no_yes(&run, &format!("{bad:?}"));
    }
    for step in ["risks", "tests", "fresh"] {
        let said = [(step, "Not complete: a log\nno fault".to_owned())];
        let sim = Sim {
            said: said.into(),
            ..Sim::default()
        };
        let (mut run, _dir) = goal_run(&graph, &sim);
        has_no_yes(&run, step);
        team_holds_the_pr(&mut run, &graph, &sim, step);
    }
}

/// The run stopped at the fresh look, because that worker gave an error.
#[track_caller]
fn stopped_at_the_fresh_look(run: &Run) {
    let (at, note) = (run.state.at.as_deref(), &run.state.note);
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(at, Some("fresh"), "{note}");
}

/// This is a wall. An attack came through a sheet with no check step, and the
/// run goes on with the sheet of the team. So no checker looked at that attack.
/// With `earlier`, a checker looked only at the attack before it.
#[test]
fn in_a_goal_an_attack_with_no_check_after_it_gives_no_yes() {
    let new = team("", "");
    let old = team("on_bad: check, next: check", "on_bad: fix, next: hide");
    for earlier in [false, true] {
        let sim = Sim {
            broken: Mutex::new(vec!["fresh"; 1 + usize::from(earlier)]),
            ..Sim::default()
        };
        let first = if earlier { &new } else { &old };
        let (mut run, _dir) = goal_run(first, &sim);
        stopped_at_the_fresh_look(&run);
        if earlier {
            run.state.at = Some("attack".to_owned());
            run.go(&old, &roles(), &sim).unwrap();
            stopped_at_the_fresh_look(&run);
        }
        assert_eq!(run.state.results.contains_key("check"), earlier);
        run.go(&new, &roles(), &sim).unwrap();
        assert!(run.state.results.contains_key("fresh"));
        let what = format!("an earlier check: {earlier}");
        has_no_yes(&run, &what);
        team_holds_the_pr(&mut run, &new, &sim, &what);
    }
}

/// The team has only the attacks of the plan of this moment. Here, the attack
/// after the correction can start a correction, so it is a full attack.
#[test]
fn in_a_goal_a_bad_attack_before_the_correction_does_not_count() {
    let from = "on_bad: words, next: hide";
    let graph = team(from, "on_bad: fix_2, next: hide");
    let sim = Sim {
        bad: &["risks"],
        ..Sim::default()
    };
    let (run, _dir) = goal_run(&graph, &sim);
    has_the_yes(&run);
    let state = &run.state;
    assert!(state.results.get("attack").is_some_and(|r| !r.ok));
    // That attack does not hold the PR question too.
    assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
    let cause = &state.goal_cause;
    assert!(!cause.contains("a bad result of"), "{cause}");
}

/// A sheet of the team, in which the words change one time. The folder `top`
/// is empty before the run.
fn with_a_change(top: &Path, sheet: Sheet) -> Graph {
    let place = top.join("one").display().to_string();
    let from = "run: [['true']], on_bad: polish";
    let to = format!("run: [[sh, -c, \"! mkdir {place}\"]], on_bad: polish");
    sheet(from, &to)
}

/// The full team starts again, so each part of it gets new tries.
#[test]
fn a_change_gives_each_check_and_each_correction_new_tries() {
    let top = common::temp_folder("team-tries");
    let graph = with_a_change(&top, team);
    let sim = Sim {
        broken: Mutex::new(vec!["fresh"]),
        ..Sim::default()
    };
    let (mut run, _dir) = goal_run(&graph, &sim);
    stopped_at_the_fresh_look(&run);
    let steps = [("check", 1), ("fix", 0), ("check_2", 0), ("fix_2", 0)];
    for (step, _) in steps {
        run.state.tries.insert(step.to_owned(), 3);
    }
    run.go(&graph, &roles(), &sim).unwrap();
    has_the_yes(&run);
    for (step, want) in steps {
        let tries = run.state.tries.get(step).copied();
        assert_eq!(tries.unwrap_or_default(), want, "{step}");
    }
}

/// The words change after the fresh look. Then the attack with the test runs
/// comes again, and not only the fresh look.
#[test]
fn a_change_after_the_fresh_look_starts_the_full_team_again() {
    let top = common::temp_folder("team-place");
    let sim = Sim::default();
    let (run, _dir) = goal_run(&with_a_change(&top, team), &sim);
    has_the_yes(&run);
    let calls = sim.calls.lock().unwrap().clone();
    // `tests` starts beside `risks`, in each sequence.
    let calls: Vec<String> = calls.into_iter().filter(|c| c != "tests").collect();
    let want = [
        "plan", "risks", "check", "fresh", "polish", "risks", "check", "fresh",
    ];
    assert_eq!(calls[..want.len()], want, "{calls:?}");
}

/// A sheet with no check gets the same start of its first attack.
#[test]
fn a_change_starts_a_team_with_no_check_again() {
    let top = common::temp_folder("no-check-place");
    let sim = Sim::default();
    let (run, _dir) = goal_run(&with_a_change(&top, no_checks), &sim);
    has_the_yes(&run);
    let calls = sim.calls.lock().unwrap();
    for step in ["risks", "tests", "fresh"] {
        let count = calls.iter().filter(|c| *c == step).count();
        assert_eq!(count, 2, "{step}: {calls:?}");
    }
}

/// This is a wall. A yes of the person to the tests is no yes to the PR. So a
/// bad attack of the team continues to hold the PR question.
#[test]
fn in_a_goal_each_bad_attack_of_the_team_holds_the_pr() {
    let usual = usual_cause();
    let rows: [(&'static [&'static str], &'static [&'static str], &str); 5] = [
        (&["risks"], &["check"], "approval: a bad result of attack"),
        (&["fresh"], &["check_2"], "approval: a bad result of fresh"),
        (&["fresh", "close"], &[], "approval: a bad result of close"),
        // The plan changed after the bad attack, so that attack does not count.
        (&["risks"], &[], usual.as_str()),
        (&["fresh"], &[], usual.as_str()),
    ];
    let graph = team("", "");
    for (bad, clears, want) in rows {
        let sim = Sim {
            bad,
            clears,
            ..Sim::default()
        };
        let (mut run, _dir) = goal_run(&graph, &sim);
        has_no_yes(&run, want);
        assert_eq!(pr_cause(&mut run, &graph, &sim), want, "{bad:?}");
    }
}

/// The same wall for a sheet with no check.
#[test]
fn a_bad_attack_of_a_team_with_no_check_holds_the_pr() {
    let usual = usual_cause();
    let rows: [(&'static [&'static str], &str); 3] = [
        (&["fresh", "close"], "approval: a bad result of close"),
        // The plan changed after the bad attack, so that attack does not count.
        (&["risks"], usual.as_str()),
        (&["fresh"], usual.as_str()),
    ];
    let graph = no_checks("", "");
    for (bad, want) in rows {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (mut run, _dir) = goal_run(&graph, &sim);
        has_no_yes(&run, want);
        assert_eq!(pr_cause(&mut run, &graph, &sim), want, "{bad:?}");
    }
}

/// A run with no goal, in which machine checks can answer the two questions.
/// The person says yes to the tests. Gives the note of the PR question.
#[track_caller]
fn machine_pr_note(sim: &Sim) -> String {
    let block = "ask_person: {look_at_tests: false, approval: false}\nstart: plan";
    let graph = team("start: plan", block);
    graph.check(&roles()).unwrap();
    let dir = common::temp_folder("team-machine-pr");
    let mut run = Run::start(dir.join("run-1"), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    has_no_yes(&run, "the tests question");
    pr_cause(&mut run, &graph, sim);
    run.state.note.clone()
}

/// The same wall for a run with no goal.
#[test]
fn a_bad_fresh_look_holds_the_pr_of_the_machine_checks() {
    let sim = Sim {
        bad: &["fresh"],
        clears: &["check_2"],
        ..Sim::default()
    };
    let note = machine_pr_note(&sim);
    let want = "The machine checks gave no answer: a bad result of fresh.";
    assert!(note.contains(want), "{note}");
}

/// A cut result of the team comes before the usual cause of a simulated run.
/// That run has no pushed commit.
#[test]
fn a_cut_result_of_the_team_holds_the_pr_of_the_machine_checks() {
    let usual = "the checks did not test the pushed commit";
    let head = "The machine checks gave no answer: ";
    for step in ["risks", "check", "fresh"] {
        let said = [(step, "Not complete: a log\nno fault".to_owned())];
        let sim = Sim {
            said: said.into(),
            ..Sim::default()
        };
        let note = machine_pr_note(&sim);
        assert!(note.contains(head), "{step}: {note}");
        assert!(!note.contains(usual), "{step}: {note}");
    }
}

/// The log keeps the line of an error or of an earlier start of the same step.
/// Only the last line of a step counts.
#[test]
fn in_a_goal_an_old_bad_line_of_a_repeated_step_does_not_count() {
    let graph = team("", "");
    for step in ["check", "fresh"] {
        let sim = Sim {
            broken: Mutex::new(vec![step]),
            ..Sim::default()
        };
        let (mut run, _dir) = goal_run(&graph, &sim);
        assert_eq!(run.state.status, Status::Stopped, "{step}");
        run.go(&graph, &roles(), &sim).unwrap();
        has_the_yes(&run);
    }

    // The first start of the attack is bad, and the second one is good.
    let first = Sim {
        bad: &["risks"],
        clears: &["check"],
        broken: Mutex::new(vec!["fresh"]),
        ..Sim::default()
    };
    let (mut run, _dir) = goal_run(&graph, &first);
    stopped_at_the_fresh_look(&run);
    assert!(run.state.results.get("attack").is_some_and(|r| !r.ok));
    run.state.at = Some("attack".to_owned());
    run.go(&graph, &roles(), &Sim::default()).unwrap();
    has_the_yes(&run);
    assert_eq!(run.state.goal_cause, usual_cause());
}

/// A run with no goal, in which machine checks can answer the tests question.
/// The attackers `risks`, `tests` and `fresh` give the three texts.
fn machine_run(sheet: Sheet, texts: [&str; 3]) -> (Run, common::TempDir) {
    let block = "ask_person: {look_at_tests: false, approval: true}\nstart: plan";
    let graph = sheet("start: plan", block);
    graph.check(&roles()).unwrap();
    let said = ["risks", "tests", "fresh"].into_iter().zip(texts);
    let sim = Sim {
        said: said.map(|(step, text)| (step, text.to_owned())).collect(),
        ..Sim::default()
    };
    let dir = common::temp_folder("team-machine");
    let mut run = Run::start(dir.join("run-1"), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    (run, dir)
}

/// The record names each attacker of the team, because each one gave a proof.
#[test]
fn the_machine_checks_need_the_proof_of_each_attacker_of_the_team() {
    for sheet in BOTH {
        let both = format!("{NEW}\n{PLAN}");
        let (run, _dir) = machine_run(sheet, [PLAN, both.as_str(), PLAN]);
        let at = run.state.at.as_deref();
        assert_eq!(at, Some("approval"), "{}", run.state.note);
        let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
        let read = |line| serde_json::from_str::<Value>(line).unwrap();
        let mut lines = log.lines().map(read);
        let line = lines.find(|l| l["step"] == "look_at_tests");
        let want = "The machine checks gave this answer: risks, tests, fresh.";
        assert_eq!(line.unwrap()["summary"], want);
    }
}

#[test]
fn the_person_gets_the_question_with_a_missing_proof_of_the_team() {
    let both = format!("{NEW}\n{PLAN}");
    let person = format!("{PLAN}\nFor the person: look.");
    let rows = [
        [PLAN, both.as_str(), "no serious fault"],
        [PLAN, both.as_str(), person.as_str()],
        [PLAN, PLAN, PLAN],
        [NEW, both.as_str(), PLAN],
    ];
    for sheet in BOTH {
        for texts in rows {
            let (run, _dir) = machine_run(sheet, texts);
            has_no_yes(&run, &format!("{texts:?}"));
        }
    }
}
