//! Tests of the step `attack_plan_4` of the default sheet. It attacks the
//! last correction of a plan, and each bad result of it goes to the question.
//! After a good result, the fresh attacker examines the plan.
//! The worker and the checker of words are simulated. No Claude, no Codex.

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

/// The attack after the third correction.
const LAST: &str = "attack_plan_4";

/// The attack after the correction of the fresh look.
const CLOSE: &str = "attack_plan_5";

/// The step before the fresh attacker, and the fresh attacker.
const HIDE: &str = "before_fresh_attack";
const FRESH: &str = "fresh_attack";

/// The step that makes the text for the question.
const WORDS: &str = "ste_check_plan";

/// The planner step for a violation of the words.
const FIX: &str = "correct_words";

/// The error of the simulated worker.
const ERROR: &str = "the worker used all its minutes";

/// The result of `ste_check_plan` when it cannot read the log.
const NO_LOG: &str = "not checked: the result of the attack (cannot read log.jsonl)";

/// The steps of a run with four attacks and no violation, up to the last
/// attack.
const PATH: [&str; 12] = [
    "test_before",
    "plan",
    "attack_risks",
    "check_attack",
    "correct_plan",
    "attack_risks_2",
    "check_attack_2",
    "correct_plan_2",
    "attack_risks_3",
    "check_attack_3",
    "correct_plan_3",
    LAST,
];

/// A simulated checker of words. A file with `BADWORD` has one violation.
const CHECKER: &str = r#"for f; do :; done
if grep -q BADWORD "$f"; then
  echo "1 violations"
  exit 1
fi
echo "0 violations"
"#;

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// The default sheet for a run in `dir`. The step `ste_check_plan` runs its
/// full command there. Each other command step does nothing.
fn sheet(dir: &Path) -> Graph {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let page = fs::read_to_string(root.join("graph.example.yaml"));
    let full = format!("{}/.codeumbrella/runs/", dir.display());
    let page = page.unwrap().replace(".codeumbrella/runs/", &full);
    let path = dir.join("sheet.yaml");
    fs::write(&path, page).unwrap();
    let mut graph = Graph::load(&path, &roles()).unwrap();
    let checker = ["sh", "-c", CHECKER, "sh"];
    graph.ste = checker.map(str::to_owned).to_vec();
    for (name, step) in &mut graph.steps {
        if name != WORDS && !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// What the last attack does. The three attacks before it are bad.
#[derive(Clone, Copy)]
enum Does {
    /// It gives this result.
    Says(bool, &'static str),
    /// It gives an error and no result.
    Breaks,
}

/// A simulated worker. With `bad_words`, `correct_plan_3` writes a violation.
struct Sim {
    last: Does,
    bad_words: bool,
    calls: Mutex<Vec<String>>,
}

impl Sim {
    fn new(last: Does, bad_words: bool) -> Self {
        Self {
            last,
            bad_words,
            calls: Mutex::default(),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn count(&self, step: &str) -> usize {
        self.calls().iter().filter(|c| *c == step).count()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // `attack_tests` starts beside `attack_risks`, in each sequence.
        if !job.step.starts_with("attack_tests") {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        let bad_words = self.bad_words && job.step == "correct_plan_3";
        let word = if bad_words { "BADWORD" } else { "good" };
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            let body = format!("A {word} text of {}.\n", job.step);
            fs::write(path.join("spec.md"), body)?;
        }
        let (ok, summary) = match self.last {
            Does::Breaks if job.step == LAST => bail!(ERROR),
            Does::Says(ok, said) if job.step == LAST => (ok, said.to_owned()),
            _ => {
                // Each of the three checkers agrees with its bad attack.
                let bad = ["attack_", "check_attack"];
                let ok = !bad.iter().any(|b| job.step.starts_with(b));
                (ok, format!("{} ran", job.step))
            }
        };
        Ok(Outcome { ok, summary })
    }
}

/// A run at its first tests question. With `goal`, it is a task run of a
/// goal.
fn at_question(sim: &Sim, goal: bool) -> (Run, Graph, common::TempDir) {
    let dir = common::temp_folder("last-attack");
    let graph = sheet(&dir);
    let place = dir.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(place, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.state.goal = goal.then(|| "run-9".to_owned());
    go_on(&mut run, &graph, sim);
    (run, graph, dir)
}

/// Goes on to the tests question.
fn go_on(run: &mut Run, graph: &Graph, sim: &Sim) {
    run.go(graph, &roles(), sim).unwrap();
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"), "{note}");
}

/// Fails if the first text of the result in the note is not `want`.
fn shows_first(run: &Run, want: &str) {
    let note = &run.state.note;
    let want = format!("Result before: {want}");
    assert!(note.contains(&want), "no {want:?} in: {note}");
}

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

/// Runs the command of `ste_check_plan` with no line `ste`. With `None`, the
/// run has no log. Gives the output with no white space at its ends.
fn result_for(log: Option<&str>) -> String {
    let dir = common::temp_folder("last-attack-log");
    let place = dir.join(".codeumbrella/runs/run-1");
    fs::create_dir_all(&place).unwrap();
    if let Some(log) = log {
        fs::write(place.join("log.jsonl"), log).unwrap();
    }
    let graph = common::default_sheet();
    let step = graph.step(WORDS).unwrap();
    let words = step.run[0].iter().filter(|w| *w != "{ste}");
    let words = words.map(|w| w.replace("{run}", "run-1"));
    let words: Vec<String> = words.collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir.path());
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn the_last_correction_goes_to_an_attack_with_a_different_claude_model() {
    let graph = common::default_sheet();
    for (last, fix) in [(LAST, "correct_plan_3"), (CLOSE, "correct_plan_4")] {
        let step = graph.step(last).unwrap_or_else(|e| panic!("{last}: {e}"));
        assert_eq!(step.kind, Kind::Worker, "{last}");
        assert_eq!(step.role.as_deref(), Some("attacker"), "{last}");
        assert_eq!(step.provider, Some(Provider::Claude), "{last}");
        assert!(step.model.is_some(), "{last}: no model");
        assert_ne!(step.model, graph.step("plan").unwrap().model, "{last}");
        assert_eq!(step.reads, ["spec", "tests", "pr"], "{last}");
        assert!(step.writes.is_empty(), "{last}: {:?}", step.writes);
        for (name, from) in &graph.steps {
            let to = Some(last.to_owned());
            let goes = [&from.next, &from.on_bad].contains(&&to);
            assert_eq!(goes, name == fix, "{last}: {name}");
        }
    }
}

/// A bad result of the two starts no correction, so the attacks have an end.
#[test]
fn each_bad_result_of_the_last_attack_goes_to_the_check_of_the_words() {
    let graph = common::default_sheet();
    for (last, next) in [(LAST, HIDE), (CLOSE, WORDS)] {
        let step = graph.step(last).unwrap_or_else(|e| panic!("{last}: {e}"));
        assert_eq!(step.next.as_deref(), Some(next), "{last}");
        assert_eq!(step.on_bad.as_deref(), Some(WORDS), "{last}");
        assert!(step.error_is_bad, "an error of {last} stops the run");
        assert!(step.max_tries.is_none(), "{last}: {:?}", step.max_tries);
    }
}

// ---------------------------------------------------------------------
// The result at the tests question
// ---------------------------------------------------------------------

#[test]
fn a_bad_last_attack_starts_no_correction_and_shows_first_at_the_question() {
    let sim = Sim::new(Does::Says(false, "one fault"), false);
    let (run, _, _dir) = at_question(&sim, false);
    assert_eq!(sim.calls(), PATH);
    shows_first(&run, "Bad last attack: one fault");
}

#[test]
fn a_good_last_attack_shows_its_result_with_no_word_about_a_bad_one() {
    let sim = Sim::new(Does::Says(true, "no fault"), false);
    let (run, _, _dir) = at_question(&sim, false);
    let mut want = PATH.to_vec();
    want.push(FRESH);
    assert_eq!(sim.calls(), want);
    shows_first(&run, "no fault\nfresh_attack (good): fresh_attack ran");
    let note = &run.state.note;
    assert!(!note.contains("Bad last attack"), "{note}");
}

#[test]
fn an_error_of_the_last_attack_does_not_stop_the_run() {
    let sim = Sim::new(Does::Breaks, false);
    let (run, _, _dir) = at_question(&sim, false);
    // The inspector does not start, because the run did not stop.
    assert_eq!(sim.calls(), PATH);
    shows_first(&run, "Bad last attack: No result: ");
    let note = &run.state.note;
    assert!(note.contains(ERROR), "{note}");
}

#[test]
fn a_bad_last_attack_with_no_text_does_not_look_good() {
    let sim = Sim::new(Does::Says(false, ""), false);
    let (run, _, _dir) = at_question(&sim, false);
    shows_first(&run, "Bad last attack:");
}

#[test]
fn a_bad_last_attack_keeps_its_first_line_not_complete_at_the_question() {
    let said = "Not complete: one check\none fault\nBase commit: 1";
    let sim = Sim::new(Does::Says(false, said), false);
    let (run, _, _dir) = at_question(&sim, false);
    assert_eq!(sim.calls(), PATH);
    let want = "Not complete: one check\nBad last attack: one fault\nBase commit: 1";
    shows_first(&run, want);
}

/// The chat and `required_checks` look for `Not complete:` at the start.
#[test]
fn the_sign_comes_after_a_first_line_not_complete_only() {
    let cases = [
        (
            false,
            "Not complete: a\nb\nNot complete: c",
            "Not complete: a\nBad last attack: b\nNot complete: c",
        ),
        (
            false,
            "Not complete: the lint",
            "Not complete: the lint\nBad last attack:",
        ),
        (
            false,
            "a\nNot complete: b",
            "Bad last attack: a\nNot complete: b",
        ),
        // The text is data, so no shell runs a part of it.
        (
            false,
            "5%s \\n $(echo x) `echo y`",
            "Bad last attack: 5%s \\n $(echo x) `echo y`",
        ),
        (true, "Not complete: a\nb", "Not complete: a\nb"),
        (true, "a", "a"),
    ];
    for (ok, said, want) in cases {
        for last in [LAST, CLOSE] {
            let found = result_for(Some(&entry(last, ok, said)));
            assert_eq!(found, want, "{last} {ok} {said:?}");
        }
    }
}

#[test]
fn the_sign_comes_after_a_proof_and_goes_away_with_a_new_plan() {
    let proof = "Merged commit: 12\nOutdated test: a";
    let mut log = entry("look_for_outdated_test", true, proof);
    log += &entry(LAST, false, "one fault");
    let want = format!("{proof}\nBad last attack: one fault");
    assert_eq!(result_for(Some(&log)), want);
    log += &entry("look_at_tests", false, "The person said no.");
    log += &entry("plan", true, "planned");
    log += &entry("attack_plan", true, "looked");
    assert_eq!(result_for(Some(&log)), "looked");
}

#[test]
fn a_log_that_the_step_cannot_read_does_not_hide_the_attack() {
    let cut = entry(LAST, false, "one fault") + "{\"ok\":tr\n";
    for log in [Some(cut.as_str()), None] {
        assert_eq!(result_for(log), NO_LOG, "{log:?}");
    }
}

#[test]
fn a_correction_of_the_words_keeps_the_result_of_the_last_attack() {
    let sim = Sim::new(Does::Says(false, "one fault"), true);
    let (run, _, _dir) = at_question(&sim, false);
    let mut want = PATH.to_vec();
    want.push(FIX);
    assert_eq!(sim.calls(), want);
    shows_first(&run, "Bad last attack: one fault");
}

#[test]
fn a_no_after_a_bad_last_attack_starts_a_full_new_cycle() {
    let sim = Sim::new(Does::Says(false, "one fault"), false);
    let (mut run, graph, _dir) = at_question(&sim, false);
    run.answer(false, "Change one test.").unwrap();
    go_on(&mut run, &graph, &sim);
    let mut want = PATH.to_vec();
    want.extend(&PATH[1..]);
    assert_eq!(sim.calls(), want);
    shows_first(&run, "Bad last attack: one fault");
    // The answer gave the check of the words new tries.
    assert_eq!(run.state.tries.get(WORDS), Some(&1));
}

// ---------------------------------------------------------------------
// A task run of a goal
// ---------------------------------------------------------------------

#[test]
fn in_a_goal_a_bad_last_attack_comes_to_the_question_with_no_new_attack() {
    let sim = Sim::new(Does::Says(false, "one fault"), false);
    let (run, _, _dir) = at_question(&sim, true);
    assert_eq!(sim.calls(), PATH);
    assert_eq!(run.state.attacks, 0);
    shows_first(&run, "Bad last attack: one fault");
}

/// The attack before the fresh look starts again, and then the fresh look.
#[test]
fn in_a_goal_a_correction_of_the_words_starts_the_last_attack_again() {
    let sim = Sim::new(Does::Says(true, "no fault"), true);
    let (run, _, _dir) = at_question(&sim, true);
    let mut want = PATH.to_vec();
    want.extend([FRESH, FIX, LAST, FRESH]);
    assert_eq!(sim.calls(), want);
    assert_eq!(sim.count("correct_plan_3"), 1);
    assert_eq!(run.state.attacks, 1);
    shows_first(&run, "no fault");
}

/// The text of an attacker can look like a line of the report. The step takes
/// each text from the line of its part, and does not divide the report.
#[test]
fn the_text_of_an_attacker_can_have_the_name_of_the_other_one() {
    let risks = "a risk\nattack_tests (good): not the tests";
    let report = format!("attack_risks (good): {risks}\nattack_tests (good): b\n");
    let mut log = entry("attack_risks", true, risks);
    log += &entry("attack_tests", true, "b");
    log += &entry("attack_plan", true, &report);
    assert_eq!(result_for(Some(&log)), format!("{risks}\nb"));
    // With other part names, the full report shows.
    let report = "attack_risks (good): a\nmore (good): c\n";
    let mut log = entry("attack_risks", true, "a");
    log += &entry("more", true, "c");
    log += &entry("attack_plan", true, report);
    assert_eq!(result_for(Some(&log)), report.trim_end());
}

/// After an error and `resume`, the kept attacker does not work again. So its
/// line is before the line of the error.
#[test]
fn the_kept_attacker_of_before_an_error_stays_in_the_text() {
    let mut log = entry("attack_risks", true, "About the task: a\nb");
    log += &entry("attack_plan", false, "Step attack_plan: no result");
    log += &entry("attack_tests", true, "Not complete: c");
    let report =
        "attack_risks (good): About the task: a\nb\nattack_tests (good): Not complete: c\n";
    log += &entry("attack_plan", true, report);
    let want = "Not complete: c\nAbout the task: a\nb";
    assert_eq!(result_for(Some(&log)), want);
}
