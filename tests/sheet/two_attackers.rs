//! Tests of the first three attacks of the default sheet. Two attackers look
//! at a plan at the same time, and each result goes into one report. The
//! worker and the checker of words are simulated. No Claude, no network.
//!
//! They also test the team after these attackers: the checker of their
//! results, and the fresh attacker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind, Provider};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// Each attack with two attackers: the fan, its two parts, the checker of its
/// result, and the correction.
const ATTACKS: [(&str, [&str; 2], &str, &str); 3] = [
    (
        "attack_plan",
        ["attack_risks", "attack_tests"],
        "check_attack",
        "correct_plan",
    ),
    (
        "attack_plan_2",
        ["attack_risks_2", "attack_tests_2"],
        "check_attack_2",
        "correct_plan_2",
    ),
    (
        "attack_plan_3",
        ["attack_risks_3", "attack_tests_3"],
        "check_attack_3",
        "correct_plan_3",
    ),
];

/// The attack of one attacker after the last correction.
const LAST: &str = "attack_plan_4";

/// The step that gives the fresh attacker no earlier result.
const HIDE: &str = "before_fresh_attack";

/// The text of that step. The fresh attacker gets only this text.
const ALONE: &str = "No result of an earlier step is here. Examine the plan as a new one.";

/// The fresh attacker.
const FRESH: &str = "fresh_attack";

/// The checker of the result of the fresh attacker.
const CHECK_FRESH: &str = "check_fresh_attack";

/// The correction after the fresh attacker, and the attack after it.
const FIX_FRESH: &str = "correct_plan_4";
const CLOSE: &str = "attack_plan_5";

/// The step that makes the text for the tests question.
const WORDS: &str = "ste_check_plan";

/// The tests question.
const QUESTION: &str = "look_at_tests";

/// The error of the simulated worker.
const ERROR: &str = "the worker used all its minutes";

/// A line about the task.
const LINE: &str = "About the task: size_check does this work today.";

/// A good text of the attacker of the risks.
const RISKS: &str = "no risk\nExamined: a";

/// A good text of the attacker of the tests.
const TESTS: &str = "no bad test\nBase commit: 1";

/// A good text of the checker.
const CHECKED: &str =
    "no problem\nAttack check: confirmed 0, not correct 0, not known 0, changed weight 0";

/// A good text of the fresh attacker.
const LOOKED: &str = "no serious fault\nFresh attack: serious 0, small 1";

/// A simulated checker of words that finds no violation.
const CHECKER: &str = "echo '0 violations'";

/// One start of the simulated worker: the step and the result before it.
struct Start {
    step: String,
    before: String,
}

/// A simulated worker.
#[derive(Default)]
struct Sim {
    /// Each step in this list gives a bad result.
    bad: &'static [&'static str],
    /// Each checker in this list finds no correct problem.
    clears: &'static [&'static str],
    /// Each step in this list gives an error in its first start only.
    broken: Mutex<Vec<&'static str>>,
    /// The attackers of the first attack wait for each other.
    meet: bool,
    starts: Mutex<Vec<Start>>,
}

impl Sim {
    /// Counts the starts of one step.
    fn count(&self, step: &str) -> usize {
        let starts = self.starts.lock().unwrap();
        starts.iter().filter(|s| s.step == step).count()
    }

    /// The result before that the first start of a step got.
    fn before(&self, step: &str) -> String {
        let starts = self.starts.lock().unwrap();
        let start = starts.iter().find(|s| s.step == step);
        start.map_or_else(String::new, |s| s.before.clone())
    }

    /// The steps after the first attack, in sequence.
    fn after_the_attack(&self) -> Vec<String> {
        let starts = self.starts.lock().unwrap();
        let first = starts.iter().position(|s| s.step == "check_attack");
        let after = starts.iter().skip(first.expect("no check_attack"));
        after.map(|s| s.step.clone()).collect()
    }

    /// Tells if the step gives an error in this start.
    fn breaks(&self, step: &str) -> bool {
        let mut broken = self.broken.lock().unwrap();
        let count = broken.len();
        broken.retain(|s| *s != step);
        broken.len() < count
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map(|b| b.summary.clone());
        let start = Start {
            step: job.step.to_owned(),
            before: before.unwrap_or_default(),
        };
        self.starts.lock().unwrap().push(start);
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("spec.md"), format!("From {}.\n", job.step))?;
        }
        if self.breaks(job.step) {
            bail!(ERROR);
        }
        let pair = ATTACKS[0].1;
        if self.meet && pair.contains(&job.step) {
            let there = || pair.iter().all(|step| self.count(step) == 1);
            common::wait_for(common::SILENCE, "the two attackers", || 0, there);
        }
        let mut ok = !self.bad.contains(&job.step);
        // A checker agrees with the attack before it, if it does not clear it.
        let agrees = job.step.starts_with("check_attack") || job.step == CHECK_FRESH;
        if agrees && !self.clears.contains(&job.step) {
            ok &= job.before.is_none_or(|b| b.ok);
        }
        let summary = format!("{} ran", job.step);
        Ok(Outcome { ok, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Writes a file and makes its folder.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The default sheet for a run in `dir`. The steps `ste_check_plan` and
/// `before_fresh_attack` run their full commands there. Each other command
/// step does nothing. The sheet has no inspector, so a stop starts no worker.
fn sheet(dir: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let full = format!("{}/.codeumbrella/runs/", dir.display());
    for (name, step) in &mut graph.steps {
        if [WORDS, HIDE].contains(&name.as_str()) {
            for word in step.run.iter_mut().flatten() {
                *word = word.replace(".codeumbrella/runs/", &full);
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    let checker = ["sh", "-c", CHECKER, "sh"];
    graph.ste = checker.map(str::to_owned).to_vec();
    graph.inspector = None;
    graph
}

/// Does a run with this sheet up to its first stop or question.
fn run_with(graph: &Graph, dir: &Path, sim: &Sim) -> Run {
    let place = dir.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(place, "a task", graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(graph, &roles(), sim).unwrap();
    run
}

/// Does a run with the default sheet up to its first stop or question.
fn run_of(sim: &Sim) -> (Run, Graph, common::TempDir) {
    let dir = common::temp_folder("two-attackers");
    let graph = sheet(&dir);
    let run = run_with(&graph, &dir, sim);
    (run, graph, dir)
}

/// The run waits for the person at the tests question.
fn asks(run: &Run) {
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some(QUESTION), "{note}");
}

/// Fails if the result in the note does not start with `want`.
fn shows_first(run: &Run, want: &str) {
    let note = &run.state.note;
    let want = format!("Result before: {want}");
    assert!(note.contains(&want), "no {want:?} in: {note}");
}

// ---------------------------------------------------------------------
// The sheet and its runs
// ---------------------------------------------------------------------

#[test]
fn each_of_the_first_three_attacks_is_a_fan_of_two_attackers() {
    let graph = common::default_sheet();
    for (name, parts, check, _) in ATTACKS {
        let fan = graph.step(name).unwrap();
        assert_eq!(fan.kind, Kind::Fan, "{name}");
        assert_eq!(fan.fan, parts, "{name}");
        assert_eq!(fan.role.as_deref(), Some("attacker"), "{name}");
        assert_eq!(fan.on_bad.as_deref(), Some(check), "{name}");
        assert_eq!(fan.next.as_deref(), Some(check), "{name}");
        for part in parts {
            let step = graph.step(part).unwrap();
            assert_eq!(step.kind, Kind::Worker, "{part}");
            assert_eq!(step.role.as_deref(), Some("attacker"), "{part}");
            assert_eq!(step.provider, Some(Provider::Claude), "{part}");
            assert_eq!(step.model.as_deref(), Some("opus"), "{part}");
            assert_eq!(step.effort.as_deref(), Some("medium"), "{part}");
            assert_eq!(step.reads, ["spec", "tests", "pr"], "{part}");
        }
    }
    assert_eq!(graph.step(LAST).unwrap().kind, Kind::Worker);
}

/// An error of one of these steps stops the run. So a missing result cannot
/// look like a good one.
#[test]
fn the_checkers_and_the_fresh_attacker_read_all_and_write_nothing() {
    let graph = common::default_sheet();
    let checks = ATTACKS.map(|(_, _, check, _)| (check, "verifier"));
    let more = [(CHECK_FRESH, "verifier"), (FRESH, "attacker")];
    for (name, role) in checks.into_iter().chain(more) {
        let step = graph.step(name).unwrap();
        assert_eq!(step.kind, Kind::Worker, "{name}");
        assert_eq!(step.role.as_deref(), Some(role), "{name}");
        assert_eq!(step.provider, Some(Provider::Claude), "{name}");
        assert_eq!(step.model.as_deref(), Some("opus"), "{name}");
        assert_eq!(step.effort.as_deref(), Some("medium"), "{name}");
        assert_eq!(step.reads, ["spec", "tests", "pr"], "{name}");
        assert!(step.writes.is_empty(), "{name}: {:?}", step.writes);
        assert!(!step.error_is_bad, "{name}");
        let max = (role == "verifier").then_some(100);
        assert_eq!(step.max_tries, max, "{name}");
    }
}

/// An answer at a question starts a new cycle. So each new step with a
/// maximum gets new tries there.
#[test]
fn the_two_questions_give_the_new_steps_new_tries() {
    let graph = common::default_sheet();
    for question in [QUESTION, "approval"] {
        let reset = &graph.step(question).unwrap().reset_tries;
        let checks = ATTACKS.map(|(_, _, check, _)| check);
        for name in checks.into_iter().chain([CHECK_FRESH, FIX_FRESH]) {
            let there = reset.iter().any(|r| r == name);
            assert!(there, "{question}: no {name}");
        }
    }
}

/// Each attacker waits for the start of the other one. So the run gets to
/// the question only if the two work at the same time.
#[test]
fn the_two_attackers_work_at_the_same_time() {
    let sim = Sim {
        meet: true,
        ..Sim::default()
    };
    let (run, _, _dir) = run_of(&sim);
    asks(&run);
    for part in ATTACKS[0].1 {
        assert_eq!(sim.count(part), 1, "{part}");
    }
    assert_eq!(sim.count("correct_plan"), 0);
    shows_first(&run, "attack_risks ran\nattack_tests ran");
}

/// The checker gets the text of each attacker. The planner starts one time,
/// with the text of the checker.
#[test]
fn one_bad_attacker_makes_the_attack_bad() {
    let cases: [&'static [&'static str]; 3] = [
        &["attack_risks"],
        &["attack_tests"],
        &["attack_risks", "attack_tests"],
    ];
    for bad in cases {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (run, _, _dir) = run_of(&sim);
        asks(&run);
        assert_eq!(sim.count("correct_plan"), 1, "{bad:?}");
        assert_eq!(sim.before("correct_plan"), "check_attack ran", "{bad:?}");
        let before = sim.before("check_attack");
        for part in ATTACKS[0].1 {
            let word = if bad.contains(&part) { "bad" } else { "good" };
            let want = format!("{part} ({word}): {part} ran");
            assert!(before.contains(&want), "{bad:?}: {before}");
        }
        for part in ATTACKS[1].1 {
            assert_eq!(sim.count(part), 1, "{bad:?} {part}");
        }
        assert_eq!(sim.count("correct_plan_2"), 0, "{bad:?}");
    }
}

#[test]
fn three_bad_attacks_get_three_corrections_and_then_the_last_attack() {
    let sim = Sim {
        bad: &["attack_tests", "attack_risks_2", "attack_tests_3"],
        ..Sim::default()
    };
    let (run, _, _dir) = run_of(&sim);
    asks(&run);
    for (name, parts, check, fix) in ATTACKS {
        assert_eq!(sim.count(check), 1, "{check}");
        assert_eq!(sim.count(fix), 1, "{fix}");
        // The fan is no worker.
        assert_eq!(sim.count(name), 0, "{name}");
        for part in parts {
            assert_eq!(sim.count(part), 1, "{part}");
        }
    }
    assert_eq!(sim.count(LAST), 1);
    assert_eq!(sim.count(FRESH), 1);
    shows_first(&run, "attack_plan_4 ran");
}

/// The supervisor gives each worker the result of the step before. The fresh
/// attacker must get no result of an attack, a check or a correction.
#[test]
fn the_fresh_attacker_gets_no_earlier_result() {
    let all: [&'static [&'static str]; 2] = [&[], &["attack_risks"]];
    for bad in all {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (run, _, _dir) = run_of(&sim);
        asks(&run);
        assert_eq!(sim.count(FRESH), 1, "{bad:?}");
        assert_eq!(sim.before(FRESH), ALONE, "{bad:?}");
    }
}

/// The checker finds that a small point is serious, or that each problem is
/// not correct. Its result selects the next step, not the result of the attack.
#[test]
fn the_result_of_the_checker_selects_the_next_step() {
    let sim = Sim {
        bad: &["check_attack"],
        ..Sim::default()
    };
    let (run, _, _dir) = run_of(&sim);
    asks(&run);
    assert_eq!(sim.count("correct_plan"), 1);

    let sim = Sim {
        bad: &["attack_risks"],
        clears: &["check_attack"],
        ..Sim::default()
    };
    let (run, _, _dir) = run_of(&sim);
    asks(&run);
    assert_eq!(sim.after_the_attack(), ["check_attack", FRESH]);
    shows_first(&run, "attack_risks (bad): attack_risks ran\n");
}

/// The attacks have an end. After the correction of the fresh look, one attack
/// of that correction comes, and each result of it goes to the question.
#[test]
fn a_bad_fresh_look_gets_a_check_one_correction_and_one_attack() {
    let all: [&'static [&'static str]; 2] = [&[FRESH], &[FRESH, CLOSE]];
    for bad in all {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (run, _, _dir) = run_of(&sim);
        asks(&run);
        let want = ["check_attack", FRESH, CHECK_FRESH, FIX_FRESH, CLOSE];
        assert_eq!(sim.after_the_attack(), want, "{bad:?}");
        assert_eq!(sim.before(CHECK_FRESH), "fresh_attack ran");
        let sign = if bad.len() == 2 {
            "Bad last attack: "
        } else {
            ""
        };
        shows_first(&run, &format!("{sign}attack_plan_5 ran"));
    }
}

/// With no correct problem, the planner changes nothing.
#[test]
fn a_cleared_fresh_look_starts_no_correction() {
    let sim = Sim {
        bad: &[FRESH],
        clears: &[CHECK_FRESH],
        ..Sim::default()
    };
    let (run, _, _dir) = run_of(&sim);
    asks(&run);
    let want = ["check_attack", FRESH, CHECK_FRESH];
    assert_eq!(sim.after_the_attack(), want);
    let note = &run.state.note;
    let want = "fresh_attack (bad): fresh_attack ran";
    assert!(note.contains(want), "{note}");
}

/// A missing result of the checker or of the fresh attacker stops the run.
#[test]
fn an_error_of_a_new_step_stops_the_run_and_it_starts_again() {
    for broken in ["check_attack", FRESH] {
        let sim = Sim {
            broken: Mutex::new(vec![broken]),
            ..Sim::default()
        };
        let (mut run, graph, _dir) = run_of(&sim);
        let note = run.state.note.clone();
        assert_eq!(run.state.status, Status::Stopped, "{note}");
        assert_eq!(run.state.at.as_deref(), Some(broken), "{note}");
        run.go(&graph, &roles(), &sim).unwrap();
        asks(&run);
        assert_eq!(sim.count(broken), 2, "{broken}");
        assert_eq!(sim.count("attack_risks"), 1, "{broken}");
    }
}

/// A no starts a new plan, so the fresh look comes again.
#[test]
fn after_a_no_the_fresh_look_comes_again() {
    let sim = Sim::default();
    let (mut run, graph, _dir) = run_of(&sim);
    asks(&run);
    run.answer(false, "Change one test.").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    asks(&run);
    assert_eq!(sim.count("check_attack"), 2);
    assert_eq!(sim.count(FRESH), 2);
}

/// A bad build or a bad repair makes a new plan after the yes. The fresh look
/// comes again for that plan.
#[test]
fn after_a_new_plan_the_fresh_look_comes_again() {
    let all: [&'static [&'static str]; 2] = [&["build"], &["check_tests", "repair"]];
    for bad in all {
        let sim = Sim {
            bad,
            ..Sim::default()
        };
        let (mut run, graph, _dir) = run_of(&sim);
        asks(&run);
        run.answer(true, "").unwrap();
        run.go(&graph, &roles(), &sim).unwrap();
        asks(&run);
        for step in ["plan", "check_attack", FRESH] {
            assert_eq!(sim.count(step), 2, "{bad:?} {step}");
        }
    }
}

/// An error of one attacker stops the run, as an error of one attacker alone
/// does. The result of the other one stays, and only the broken one works
/// again.
#[test]
fn an_error_of_one_attacker_stops_the_run_and_gives_no_good_attack() {
    for (broken, other) in [
        ("attack_risks", "attack_tests"),
        ("attack_tests", "attack_risks"),
    ] {
        let sim = Sim {
            broken: Mutex::new(vec![broken]),
            ..Sim::default()
        };
        let (mut run, graph, _dir) = run_of(&sim);
        let note = run.state.note.clone();
        assert_eq!(run.state.status, Status::Stopped, "{note}");
        assert_eq!(run.state.at.as_deref(), Some("attack_plan"), "{note}");
        assert!(note.contains(broken), "{note}");
        assert!(note.contains(ERROR), "{note}");
        assert!(!run.state.results.contains_key("attack_plan"), "{note}");

        run.go(&graph, &roles(), &sim).unwrap();
        asks(&run);
        assert_eq!(sim.count(broken), 2, "{broken}");
        assert_eq!(sim.count(other), 1, "{other}");
    }
}

/// The good result of one attacker does not hide the bad one, also when an
/// error came between them.
#[test]
fn a_bad_result_stays_after_an_error_of_the_other_attacker() {
    let sim = Sim {
        bad: &["attack_risks"],
        broken: Mutex::new(vec!["attack_tests"]),
        ..Sim::default()
    };
    let (mut run, graph, _dir) = run_of(&sim);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    run.go(&graph, &roles(), &sim).unwrap();
    asks(&run);
    assert_eq!(sim.count("correct_plan"), 1);
    let before = sim.before("check_attack");
    let want = "attack_risks (bad): attack_risks ran";
    assert!(before.contains(want), "{before}");
}

// ---------------------------------------------------------------------
// A sheet from before this change
// ---------------------------------------------------------------------

/// The spec names this test as good before the change. In this sheet, each
/// attack has one attacker, as in the default sheet of before. It has no
/// checker of the attack and no fresh look.
#[test]
fn a_sheet_with_one_attacker_for_each_attack_continues_to_work() {
    let dir = common::temp_folder("one-attacker");
    let mut graph = sheet(&dir);
    for (name, _, _, fix) in ATTACKS {
        let mut step = graph.step(LAST).unwrap().clone();
        step.error_is_bad = false;
        step.on_bad = Some(fix.to_owned());
        step.next = Some(WORDS.to_owned());
        graph.steps.insert(name.to_owned(), step);
    }
    graph.check(&roles()).unwrap();
    let sim = Sim {
        bad: &["attack_plan"],
        ..Sim::default()
    };
    let run = run_with(&graph, &dir, &sim);
    asks(&run);
    assert_eq!(sim.count("attack_plan"), 1);
    assert_eq!(sim.before("correct_plan"), "attack_plan ran");
    assert_eq!(sim.count("attack_plan_2"), 1);
    for (_, parts, _, _) in ATTACKS {
        for part in parts {
            assert_eq!(sim.count(part), 0, "{part}");
        }
    }
    shows_first(&run, "attack_plan_2 ran");
}

/// Gives the text before the step `name` and the text after it.
fn around<'a>(text: &'a str, name: &str) -> (&'a str, &'a str) {
    let head = format!("\n  {name}:\n");
    let at = text.find(&head);
    let at = at.unwrap_or_else(|| panic!("no step {name}")) + 1;
    let (before, rest) = text.split_at(at);
    let lines = rest.split_inclusive('\n').skip(1);
    let own = lines.take_while(|l| l.starts_with("    "));
    let size = head.len() - 1 + own.map(str::len).sum::<usize>();
    (before, &rest[size..])
}

/// The default sheet with one attacker for each attack, as it was before. The
/// attackers have this model and this effort.
fn sheet_of_before(text: &str, model: &str, effort: &str) -> String {
    let mut text = text.to_owned();
    for (name, parts, _, fix) in ATTACKS {
        let (before, after) = around(&text, name);
        let step = format!(
            "  {name}:
    role: attacker
    provider: claude
    model: {model}
    effort: {effort}
    reads: [spec, tests, pr]
    on_bad: {fix}
    next: {WORDS}
"
        );
        text = [before, &step, after].concat();
        for part in parts {
            let (before, after) = around(&text, part);
            text = [before, after].concat();
        }
    }
    text
}

/// Starts the built command in the project `dir`. Gives the output text.
fn cu(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    let out = common::output(&mut command);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `init --update` changes the sheet of before. The line that the project
/// added stays.
#[test]
fn an_update_gives_the_two_attackers_to_a_sheet_of_before() {
    let dir = common::temp_folder("update-attackers");
    cu(&dir, &["init"]);
    let path = dir.join(".codeumbrella/graph.yaml");
    let new = fs::read_to_string(&path).unwrap();
    let old = sheet_of_before(&new, "opus", "medium");
    let mine = "ste: [a, b]\n";
    put(&path, &format!("{old}{mine}"));
    put(&dir.join(".codeumbrella/defaults/graph.yaml"), &old);

    cu(&dir, &["init", "--update"]);
    let found = fs::read_to_string(&path).unwrap();
    assert_eq!(found, format!("{new}{mine}"));
    let graph = Graph::load(&path, &roles()).unwrap();
    for (name, parts, _, _) in ATTACKS {
        assert_eq!(graph.step(name).unwrap().fan, parts, "{name}");
    }
}

/// A fan has no line `model` and no line `effort`. So the person must see
/// which lines of the project went away, to set them in the two parts.
#[test]
fn an_update_names_the_own_model_and_effort_of_each_attack() {
    let dir = common::temp_folder("update-own-model");
    cu(&dir, &["init"]);
    let path = dir.join(".codeumbrella/graph.yaml");
    let new = fs::read_to_string(&path).unwrap();
    let old = sheet_of_before(&new, "opus", "medium");
    let mine = sheet_of_before(&new, "claude-opus-5-6", "high");
    put(&path, &mine);
    put(&dir.join(".codeumbrella/defaults/graph.yaml"), &old);

    let text = cu(&dir, &["init", "--update"]);
    for (name, _, _, _) in ATTACKS {
        for own in ["model: claude-opus-5-6", "effort: high"] {
            let (key, _) = own.split_once(':').unwrap();
            let want = format!("Removed setting: {key}, in the step {name}. Your value: {own}.");
            assert!(text.contains(&want), "no {want:?} in: {text}");
        }
    }
    let before = dir.join(".codeumbrella/graph.yaml.before");
    assert_eq!(fs::read_to_string(before).unwrap(), mine);
}

// ---------------------------------------------------------------------
// The text at the tests question
// ---------------------------------------------------------------------

/// One line of a run log, with the layout of the log.
fn entry(step: &str, ok: bool, summary: &str) -> String {
    let line = json!({
        "ok": ok,
        "seconds": 1,
        "step": step,
        "summary": summary,
        "time": "2026-12-31T10:00:00Z"
    });
    format!("{line}\n")
}

/// The log lines of one attack: one for each attacker, and then one for the
/// fan. `round` is the end of each step name.
fn attack(round: &str, risks: (bool, &str), tests: (bool, &str)) -> String {
    let mut log = String::new();
    let mut report = String::new();
    for (part, (ok, text)) in [("risks", risks), ("tests", tests)] {
        let name = format!("attack_{part}{round}");
        log += &entry(&name, ok, text);
        let word = if ok { "good" } else { "bad" };
        let line = format!("{name} ({word}): {text}\n");
        report += &line;
    }
    let name = format!("attack_plan{round}");
    log += &entry(&name, risks.0 && tests.0, &report);
    log
}

/// Runs the command of `ste_check_plan` with this log and no line `ste`.
/// Gives the output with no line end at its end.
fn text_for(log: &str) -> String {
    let dir = common::temp_folder("two-attackers-text");
    put(&dir.join(".codeumbrella/runs/run-1/log.jsonl"), log);
    let graph = common::default_sheet();
    let words = graph.step(WORDS).unwrap().run[0].iter();
    let words = words.filter(|w| *w != "{ste}");
    let words: Vec<String> = words.map(|w| w.replace("{run}", "run-1")).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir.path());
    let out = common::output(&mut command);
    assert!(out.status.success(), "{out:?}");
    assert!(!dir.join("hacked").exists(), "a shell ran the log");
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

/// The chat and `required_checks` look at the first lines of the text. So
/// these lines do not start with the name of an attacker.
#[test]
fn the_question_shows_the_lines_of_each_attacker_in_a_fixed_sequence() {
    let with_line = format!("no risk\n{LINE}\nExamined: a");
    let cut_risks = format!("Not complete: a log\n{with_line}");
    let cut_tests = format!("Not complete: the lint\n{TESTS}");
    let only_line = format!("{LINE}\nExamined: a");
    let cases: [(&str, &str, String); 6] = [
        (RISKS, TESTS, format!("{RISKS}\n{TESTS}")),
        (&with_line, TESTS, format!("{LINE}\n{RISKS}\n{TESTS}")),
        (
            &with_line,
            &cut_tests,
            format!("Not complete: the lint\n{LINE}\n{RISKS}\n{TESTS}"),
        ),
        (
            &cut_risks,
            TESTS,
            format!("Not complete: a log\n{LINE}\n{RISKS}\n{TESTS}"),
        ),
        (
            &cut_risks,
            &cut_tests,
            format!("Not complete: a log\nNot complete: the lint\n{LINE}\n{RISKS}\n{TESTS}"),
        ),
        // The line about the task is the first text of the attacker.
        (&only_line, TESTS, format!("{LINE}\nExamined: a\n{TESTS}")),
    ];
    for (risks, tests, want) in cases {
        let log = attack("", (true, risks), (true, tests));
        assert_eq!(text_for(&log), want, "{risks:?} {tests:?}");
    }
}

/// The line comes from a bad first attack, and the result from the second
/// attack.
#[test]
fn a_line_about_the_task_stays_after_a_second_attack() {
    let first_text = format!("{LINE}\nExamined: a");
    let last_text = format!("one fault\n{LINE}\nExamined: a");
    for said in [first_text, last_text] {
        for ok in [true, false] {
            let mut log = attack("", (ok, &said), (!ok, TESTS));
            log += &entry("correct_plan", true, "corrected");
            log += &attack("_2", (true, RISKS), (true, TESTS));
            let want = format!("{LINE}\n{RISKS}\n{TESTS}");
            assert_eq!(text_for(&log), want, "{ok} {said:?}");
        }
    }
}

/// A sheet can send a bad attack to this step. Then the text must not look
/// like the text of a good attack.
#[test]
fn a_bad_attacker_keeps_its_name_and_the_word_bad() {
    let log = attack("_3", (true, RISKS), (false, "one fault"));
    let want = format!("{RISKS}\nattack_tests_3 (bad): one fault");
    assert_eq!(text_for(&log), want);
}

#[test]
fn the_text_of_an_attacker_is_data_for_the_step() {
    let said = "5%s \\n $(touch hacked) `touch hacked`";
    let log = attack("", (true, said), (true, said));
    assert_eq!(text_for(&log), format!("{said}\n{said}"));
}

/// The log lines of the steps after an attack. The step that hides the result
/// has its line before the fresh attacker.
fn team(check: &str, checked: (bool, &str), fresh: (bool, &str)) -> String {
    let mut log = entry(check, checked.0, checked.1);
    log += &entry(HIDE, true, "no result");
    log += &entry(FRESH, fresh.0, fresh.1);
    log
}

/// The text has the result of each worker that looked at this plan. The step
/// that hides the result does not show.
#[test]
fn the_question_shows_the_attack_then_the_check_then_the_fresh_look() {
    let first = attack("", (false, "one fault"), (true, TESTS));
    let fix = entry("correct_plan", true, "corrected");
    let second = attack("_2", (true, RISKS), (true, TESTS));
    let more = team("check_attack_2", (true, CHECKED), (true, LOOKED));
    let log = [
        first,
        entry("check_attack", false, "confirmed"),
        fix,
        second,
        more,
    ];
    let want = format!(
        "{RISKS}\n{TESTS}\ncheck_attack_2 (good): {CHECKED}\nfresh_attack (good): {LOOKED}"
    );
    assert_eq!(text_for(&log.concat()), want);
}

/// A bad result keeps its name and `(bad)`, also after a checker that found no
/// correct problem. The first lines `Not complete:` come first.
#[test]
fn a_bad_or_cut_result_of_the_team_stays_visible() {
    let good = attack("", (true, RISKS), (true, TESTS));
    let bad = attack("", (true, RISKS), (false, "one fault"));
    let cut = format!("Not complete: a trial\n{CHECKED}");
    let cut_look = format!("Not complete: a count\n{LOOKED}");

    let log = bad + &team("check_attack", (true, CHECKED), (true, LOOKED));
    let want = format!(
        "{RISKS}\nattack_tests (bad): one fault\ncheck_attack (good): {CHECKED}\nfresh_attack (good): {LOOKED}"
    );
    assert_eq!(text_for(&log), want);

    let log = good.clone() + &team("check_attack", (true, &cut), (true, &cut_look));
    let want = format!(
        "Not complete: a trial\nNot complete: a count\n{RISKS}\n{TESTS}\ncheck_attack (good): {CHECKED}\nfresh_attack (good): {LOOKED}"
    );
    assert_eq!(text_for(&log), want);

    let mut log = good + &team("check_attack", (true, CHECKED), (false, "one fault"));
    log += &entry(CHECK_FRESH, true, "not correct");
    let want = format!(
        "{RISKS}\n{TESTS}\ncheck_attack (good): {CHECKED}\nfresh_attack (bad): one fault\ncheck_fresh_attack (good): not correct"
    );
    assert_eq!(text_for(&log), want);
}

/// The log keeps the results of the plan before. They are not about the new
/// plan, so they do not show.
#[test]
fn the_results_of_an_earlier_plan_do_not_show() {
    let good = attack("", (true, RISKS), (true, TESTS));
    let mut old = attack("", (true, "old risk"), (true, "old test"));
    old += &team("check_attack", (true, "old check"), (false, "old fault"));
    old += &entry(CHECK_FRESH, true, "old result");
    let more = team("check_attack", (true, CHECKED), (true, LOOKED));
    let full =
        format!("{RISKS}\n{TESTS}\ncheck_attack (good): {CHECKED}\nfresh_attack (good): {LOOKED}");
    for cause in [QUESTION, "build"] {
        let new = entry(cause, false, "a cause") + &entry("plan", true, "planned");
        let log = format!("{old}{new}{good}{more}");
        assert_eq!(text_for(&log), full, "{cause}");
        // The same is correct for a new plan with no result of a new step.
        let log = format!("{old}{new}{good}");
        assert_eq!(text_for(&log), format!("{RISKS}\n{TESTS}"), "{cause}");
    }
}

/// The log can have more than one line of a step for the same plan. A step can
/// start again after an error. In a goal, the full team can also start again
/// after a correction of the words. Only the newest results show.
#[test]
fn a_repeated_step_shows_only_its_last_result() {
    let good = attack("", (true, RISKS), (true, TESTS));
    let more = team("check_attack", (true, CHECKED), (true, LOOKED));
    let full =
        format!("{RISKS}\n{TESTS}\ncheck_attack (good): {CHECKED}\nfresh_attack (good): {LOOKED}");

    let log = [
        good.clone(),
        entry("check_attack", false, "Step check_attack: old error"),
        entry("check_attack", true, CHECKED),
        entry(HIDE, true, "no result"),
        entry(FRESH, false, "Step fresh_attack: old error"),
        entry(FRESH, true, LOOKED),
    ];
    assert_eq!(text_for(&log.concat()), full);

    let mut old = attack("", (true, "old risk"), (false, "old test"));
    old += &team("check_attack", (true, "old check"), (false, "old fault"));
    old += &entry(CHECK_FRESH, true, "old result");
    old += &entry(WORDS, false, "1 violations");
    old += &entry("correct_words", true, "corrected");
    old += &entry(WORDS, true, "old text");
    assert_eq!(text_for(&format!("{old}{good}{more}")), full);
}

/// The fresh look had a fault. The person sees that fault and the result of its
/// check, also after the correction and the attack of that correction.
#[test]
fn after_the_last_correction_the_fresh_look_and_its_check_show() {
    let start = attack("", (true, RISKS), (true, TESTS));
    let mut start = start + &team("check_attack", (true, CHECKED), (false, "one fault"));
    start += &entry(CHECK_FRESH, false, "confirmed");
    start += &entry(FIX_FRESH, true, "corrected");
    for (ok, sign) in [(true, ""), (false, "Bad last attack: ")] {
        let log = start.clone() + &entry(CLOSE, ok, "a fault");
        let want = format!(
            "{sign}a fault\nfresh_attack (bad): one fault\ncheck_fresh_attack (bad): confirmed"
        );
        assert_eq!(text_for(&log), want);
    }
}

// ---------------------------------------------------------------------
// The tests question that stays away
// ---------------------------------------------------------------------

/// Runs `git` in a folder, with a name and an email. Gives the output text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = common::output(command.args(args));
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs the command of `skip_if` after a yes for the tests. Since that yes,
/// only the paper test `tests/a.rs` changed. Gives the output of a good
/// result. `None`: the question comes.
fn skips(log: &str) -> Option<String> {
    let dir = common::temp_folder("two-attackers-skip");
    let place = dir.join(".codeumbrella/runs/run-1");
    let work = place.join("work");
    fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "a"]);
    let commit = git(&work, &["rev-parse", "HEAD"]);
    put(&place.join("said-yes/commit"), &commit);
    for (top, test) in [("said-yes", "a1"), ("papers", "a2")] {
        put(&place.join(top).join("spec/spec.md"), "A spec.\n");
        put(&place.join(top).join("tests/tests/a.rs"), test);
    }
    put(&place.join("log.jsonl"), log);
    let graph = common::default_sheet();
    let words = graph.step(QUESTION).unwrap().skip_if[0].iter();
    let words: Vec<String> = words.map(|w| w.replace("{run}", "run-1")).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir.path());
    let out = common::output(&mut command);
    let text = String::from_utf8_lossy(&out.stdout).trim_end().to_owned();
    out.status.success().then_some(text)
}

/// This is a wall. Only a good and complete team keeps the question away.
#[test]
fn the_question_stays_away_only_after_a_good_and_complete_team() {
    let mut start = entry("build", false, "tests/a.rs is bad.");
    start += &entry("plan", true, "planned");
    let good = attack("", (true, RISKS), (true, TESTS));
    let (checked, looked) = ((true, CHECKED), (true, LOOKED));
    let more = team("check_attack", checked, looked);
    let want = "No tests question. Changed paper tests: tests/a.rs";
    let found = skips(&format!("{start}{good}{more}"));
    assert_eq!(found.as_deref(), Some(want));

    let cut = "Not complete: the lint\nno fault";
    let bad = attack("", (true, RISKS), (false, "one fault"));
    let fix = entry("correct_plan", true, "corrected");
    let second = attack("_2", (true, RISKS), (true, TESTS));
    let more_2 = team("check_attack_2", checked, looked);
    let fault = (false, "one fault");
    let bad_look = team("check_attack", checked, fault);
    let cleared = entry(CHECK_FRESH, true, "not correct");
    let logs = [
        attack("", (true, cut), (true, TESTS)) + &more,
        attack("", (true, RISKS), (true, cut)) + &more,
        format!("{bad}{more}"),
        format!("{bad}{fix}{second}{more_2}"),
        // No check, no fresh look, or no result of the two.
        good.clone(),
        format!("{good}{}", entry("check_attack", true, CHECKED)),
        format!("{good}{}", entry(FRESH, true, LOOKED)),
        format!("{good}{}", team("check_attack", (true, cut), looked)),
        format!("{good}{}", team("check_attack", checked, (true, cut))),
        format!("{good}{}", team("check_attack", fault, looked)),
        format!("{good}{bad_look}"),
        format!("{good}{bad_look}{cleared}"),
    ];
    for log in logs {
        assert_eq!(skips(&format!("{start}{log}")), None, "{log}");
    }
}

/// This is a wall. The check was good, but it has a line for the person.
#[test]
fn a_line_for_the_person_of_the_check_brings_the_question() {
    let mut start = entry("build", false, "tests/a.rs is bad.");
    start += &entry("plan", true, "planned");
    start += &attack("", (true, RISKS), (true, TESTS));
    let found = |said: &str| {
        let more = team("check_attack", (true, said), (true, LOOKED));
        skips(&format!("{start}{more}"))
    };
    for line in [
        "For the person: look.",
        "- For the person: look.",
        "**for the PERSON, no fault:** look.",
    ] {
        assert_eq!(found(&format!("{CHECKED}\n{line}")), None, "{line}");
        assert_eq!(found(&format!("{line}\n{CHECKED}")), None, "{line}");
    }
    // These words in the middle of a line change nothing.
    let said = format!("{CHECKED}\nI write no line `For the person:`.");
    let want = "No tests question. Changed paper tests: tests/a.rs";
    assert_eq!(found(&said).as_deref(), Some(want));

    // Such a line of an attacker or of the fresh look changes nothing here.
    let line = "For the person: look.";
    let (risks, looked) = (format!("{RISKS}\n{line}"), format!("{LOOKED}\n{line}"));
    for (risks, looked) in [(risks.as_str(), LOOKED), (RISKS, looked.as_str())] {
        let mut log = entry("build", false, "tests/a.rs is bad.");
        log += &entry("plan", true, "planned");
        log += &attack("", (true, risks), (true, TESTS));
        log += &team("check_attack", (true, CHECKED), (true, looked));
        assert_eq!(skips(&log).as_deref(), Some(want), "{log}");
    }
}
