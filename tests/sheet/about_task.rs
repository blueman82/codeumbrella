//! Tests of the lines `About the task:` of the first attack. The step
//! `ste_check_plan` puts them before the result at the tests question, also
//! after a second attack. The checker of words is simulated. No worker, no
//! network.
//!
//! The last part is about one more such line. It has the numbers of the new
//! steps of the plan, from the logs of the ended runs.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;

/// The step that makes the text for the tests question.
const STEP: &str = "ste_check_plan";

/// The first attack.
const FIRST: &str = "attack_plan";

/// A line of the first attack.
const LINE: &str = "About the task: size_check does this work today.";

/// The last lines of an attack.
const END: &str = "Examined: a\nBase commit: 1";

/// A simulated checker of words that cannot check a file.
const CHECKER: &str = r#"echo "not checked: checker_unavailable""#;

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

/// Runs the step with this log. The word `{ste}` becomes the words `checker`.
/// Gives the output with no line end at its end.
fn result_for(log: &str, checker: &[&str]) -> String {
    let dir = common::temp_folder("about-task");
    result_in(&dir, log, checker)
}

/// As `result_for`, in the project `dir`.
fn result_in(dir: &Path, log: &str, checker: &[&str]) -> String {
    let place = dir.join(".codeumbrella/runs/run-1");
    let spec = place.join("papers/spec");
    fs::create_dir_all(&spec).expect("make the paper");
    fs::write(spec.join("spec.md"), "A text.\n").expect("spec.md");
    fs::write(place.join("log.jsonl"), log).expect("log.jsonl");
    let graph = common::default_sheet();
    let step = graph.step(STEP).expect("no step ste_check_plan");
    let mut words = Vec::new();
    for word in &step.run[0] {
        if word == "{ste}" {
            words.extend(checker.iter().map(|&w| w.to_owned()));
        } else {
            words.push(word.replace("{run}", "run-1"));
        }
    }
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    let out = common::output(&mut command);
    assert!(out.status.success(), "{out:?}");
    assert!(!dir.join("hacked").exists(), "a shell ran the log");
    String::from_utf8_lossy(&out.stdout).trim_end().to_owned()
}

/// A log with a bad first attack, a correction and a second attack.
fn two_attacks(first: &str, second: &str) -> String {
    let mut log = entry(FIRST, false, first);
    log += &entry("correct_plan", true, "corrected");
    log += &entry("attack_plan_2", true, second);
    log
}

#[test]
fn a_line_of_the_first_attack_comes_before_the_result_of_a_second_attack() {
    let first = format!("one fault\n{LINE}\n{END}");
    let second = format!("no fault\n{END}");
    let want = format!("{LINE}\nno fault\n{END}");
    let log = two_attacks(&first, &second);
    assert_eq!(result_for(&log, &[]), want);
}

/// The attacker writes the line below its problems. The step moves it.
#[test]
fn a_good_first_attack_shows_its_line_first_and_one_time() {
    let cases = [("", "no fault\n"), ("Not complete: a\n", "b\n")];
    for (head, body) in cases {
        let said = format!("{head}{body}{LINE}\n{END}");
        let log = entry("plan", true, "planned") + &entry(FIRST, true, &said);
        let want = format!("{head}{LINE}\n{body}{END}");
        assert_eq!(result_for(&log, &[]), want);
    }
}

#[test]
fn only_a_line_with_these_words_at_its_start_shows() {
    let other = "About the task: a smaller change is sufficient.";
    let not = "Safety: see About the task: x\n About the task: y";
    let first = format!("Not complete: the lint\n{LINE}\n{other}\n{not}");
    let log = two_attacks(&first, "no fault");
    let want = format!("{LINE}\n{other}\nno fault");
    assert_eq!(result_for(&log, &[]), want);
}

#[test]
fn only_the_newest_first_attack_counts() {
    let mut log = two_attacks(LINE, "no fault");
    log += &entry("look_at_tests", false, "The person said no.");
    log += &entry("plan", true, "planned");
    let new = "About the task: decision D91 disagrees.";
    let more = log.clone() + &two_attacks(new, "looked");
    assert_eq!(result_for(&more, &[]), format!("{new}\nlooked"));
    // A new first attack with no such line removes the earlier line.
    let none = log.clone() + &two_attacks("one fault", "looked");
    assert_eq!(result_for(&none, &[]), "looked");
    // The same is correct for a new first attack with no summary.
    log += "{\"ok\":false,\"step\":\"attack_plan\"}\n";
    log += &entry("attack_plan_2", true, "looked");
    assert_eq!(result_for(&log, &[]), "looked");
}

/// The chat and `required_checks` look at the first lines of the result. Each
/// item has the result of the last attack, the text before the line about the
/// task and the text after it.
#[test]
fn the_line_comes_after_the_first_warning_lines() {
    let proof = "Merged commit: 12\nOutdated test: a";
    let cases = [
        (true, "no fault", "", "no fault"),
        (true, "a\nNot complete: b", "", "a\nNot complete: b"),
        (true, "Not complete: a\nb", "Not complete: a\n", "b"),
        (false, "one\nb", "Bad last attack: one\n", "b"),
        (
            false,
            "Not complete: a\nb\nc",
            "Not complete: a\nBad last attack: b\n",
            "c",
        ),
    ];
    for (ok, said, head, body) in cases {
        let mut log = entry("look_for_outdated_test", true, proof);
        log += &entry(FIRST, false, LINE);
        log += &entry("correct_plan", true, "corrected");
        log += &entry("attack_plan_4", ok, said);
        // The check of the words and its correction are not the last step.
        log += &entry(STEP, false, "1 violations");
        log += &entry("correct_words", true, "corrected");
        let want = format!("{proof}\n{head}{LINE}\n{body}");
        assert_eq!(result_for(&log, &[]), want, "{ok} {said:?}");
    }
}

#[test]
fn a_line_about_the_task_is_data_for_the_step() {
    let line = "About the task: 5%s \\n $(touch hacked) `touch hacked`";
    let log = two_attacks(line, "no fault");
    assert_eq!(result_for(&log, &[]), format!("{line}\nno fault"));
}

#[test]
fn the_lines_of_the_checker_of_words_come_last() {
    let log = two_attacks(LINE, "no fault");
    let told = "not checked: checker_unavailable (spec/spec.md)";
    let want = format!("{LINE}\nno fault\n{told}");
    let found = result_for(&log, &["sh", "-c", CHECKER, "sh"]);
    assert_eq!(found, want);
}

// ---------------------------------------------------------------------
// The numbers of the checker and of the fresh attacker
// ---------------------------------------------------------------------

/// The result of a checker: 2 problems are not correct and 1 changed.
const CHECKED: &str =
    "a fault\nAttack check: confirmed 4, not correct 2, not known 1, changed weight 1";

/// The result of a fresh attacker with 2 serious faults.
const LOOKED: &str = "a fault\nFresh attack: serious 2, small 3";

/// The log of a run with the two new steps.
fn team_log() -> String {
    let mut log = entry(FIRST, true, "looked");
    log += &entry("check_attack", false, CHECKED);
    // The planner copies the lines. They do not count a second time.
    log += &entry("correct_plan", true, &format!("{CHECKED}\n{LOOKED}"));
    log += &entry("fresh_attack", false, LOOKED);
    log
}

/// Writes the log and the notebook of one more run of the project.
fn add_run(dir: &Path, number: usize, status: &str, log: &str) {
    let place = dir.join(format!(".codeumbrella/runs/run-9{number}"));
    fs::create_dir_all(&place).expect("make the run");
    let state = json!({"task": "a task", "status": status});
    fs::write(place.join("state.json"), state.to_string()).expect("state");
    fs::write(place.join("log.jsonl"), log).expect("log.jsonl");
}

/// A project with this number of ended runs that have the new steps. A half of
/// them stopped. It also has runs that do not count.
fn project(ended: usize) -> common::TempDir {
    let dir = common::temp_folder("team-numbers");
    for n in 0..ended {
        let status = if n % 2 == 0 { "Done" } else { "Stopped" };
        add_run(&dir, n, status, &team_log());
    }
    add_run(&dir, 901, "Running", &team_log());
    add_run(&dir, 902, "Waiting", &team_log());
    // A run from before the new steps.
    add_run(&dir, 903, "Done", &entry(FIRST, true, LOOKED));
    dir
}

/// The line with these numbers.
fn numbers(runs: usize, serious: usize, changed: usize) -> String {
    format!(
        "About the task: information from {runs} ended runs. The fresh attacker found {serious} serious faults. The checker called {changed} problems not correct or changed their weight. You decide if these steps stay. To end this line, make the file .codeumbrella/plan-team.decided."
    )
}

/// The result for the tests question in the project `dir`.
fn shown(dir: &Path) -> String {
    result_in(dir, &entry(FIRST, true, "no fault"), &[])
}

#[test]
fn from_the_30th_ended_run_the_question_shows_the_two_numbers() {
    assert_eq!(shown(&project(29)), "no fault");
    for (runs, serious, changed) in [(30, 60, 90), (31, 62, 93)] {
        let want = format!("no fault\n{}", numbers(runs, serious, changed));
        assert_eq!(shown(&project(runs)), want);
    }
}

/// `status` shows a line about the task with 300 characters at the maximum.
#[test]
fn the_line_of_the_numbers_comes_last_and_is_not_too_long() {
    let dir = project(30);
    let log = two_attacks(LINE, "no fault");
    let found = result_in(&dir, &log, &["sh", "-c", CHECKER, "sh"]);
    let line = numbers(30, 60, 90);
    let told = "not checked: checker_unavailable (spec/spec.md)";
    assert_eq!(found, format!("{LINE}\nno fault\n{told}\n{line}"));
    assert!(line.len() < 280, "{}", line.len());
}

/// A run with a no has two plans. The run counts one time, and each result of
/// its new steps counts.
#[test]
fn a_run_with_two_plans_counts_one_time_with_all_its_results() {
    let dir = project(29);
    let mut log = team_log() + &entry("look_at_tests", false, "no");
    log += &team_log();
    log += &entry("check_fresh_attack", true, CHECKED);
    add_run(&dir, 904, "Done", &log);
    let want = format!("no fault\n{}", numbers(30, 62, 96));
    assert_eq!(shown(&dir), want);
}

/// Each of the four check steps counts. Each one has its own number, so the sum
/// shows a missing one.
#[test]
fn each_check_step_adds_to_the_second_number() {
    let dir = project(29);
    let mut log = entry(FIRST, true, "looked");
    for (step, n) in [
        ("check_attack", 1),
        ("check_attack_2", 10),
        ("check_attack_3", 100),
        ("check_fresh_attack", 1000),
    ] {
        let said = format!(
            "a fault\nAttack check: confirmed 1, not correct {n}, not known 0, changed weight {n}"
        );
        log += &entry(step, false, &said);
    }
    add_run(&dir, 904, "Done", &log);
    let want = format!("no fault\n{}", numbers(30, 58, 87 + 2222));
    assert_eq!(shown(&dir), want);
}

/// A run can stop before the fresh look. One line of a new step is sufficient.
#[test]
fn a_run_with_only_one_new_step_counts() {
    for (step, said, serious, changed) in [
        ("check_attack", CHECKED, 58, 90),
        ("fresh_attack", LOOKED, 60, 87),
    ] {
        let dir = project(29);
        let log = entry(FIRST, true, "looked") + &entry(step, false, said);
        add_run(&dir, 904, "Stopped", &log);
        let want = format!("no fault\n{}", numbers(30, serious, changed));
        assert_eq!(shown(&dir), want, "{step}");
    }
}

/// A worker gives no counts, or a bad line. Its run counts with the numbers 0,
/// and the record has no damage.
#[test]
fn a_bad_line_of_counts_adds_nothing_and_damages_no_run() {
    let logs = [
        entry("fresh_attack", false, "a fault"),
        entry("fresh_attack", false, "Fresh attack: serious x, small 1"),
        entry("check_attack", false, "Attack check: confirmed 1, not"),
        "{\"ok\":false,\"step\":\"fresh_attack\"}\n".to_owned(),
    ];
    for log in logs {
        let dir = project(29);
        add_run(&dir, 904, "Done", &log);
        let want = format!("no fault\n{}", numbers(30, 58, 87));
        assert_eq!(shown(&dir), want, "{log}");
    }
}

/// The person decided, so the line does not come again.
#[test]
fn the_file_of_the_person_ends_the_line() {
    let dir = project(30);
    let want = format!("no fault\n{}", numbers(30, 60, 90));
    assert_eq!(shown(&dir), want);
    let file = dir.join(".codeumbrella/plan-team.decided");
    fs::write(file, "").expect("the file");
    assert_eq!(shown(&dir), "no fault");
}

/// A damaged record holds no run. The line tells how many runs it left out.
#[test]
fn a_run_that_is_not_readable_shows_in_the_line() {
    let dir = project(30);
    let cut = team_log() + "{\"ok\":tr\n";
    add_run(&dir, 905, "Done", &cut);
    add_run(&dir, 906, "Done", &team_log());
    let state = dir.join(".codeumbrella/runs/run-9906/state.json");
    fs::write(state, "{").expect("the notebook");
    let line = numbers(30, 60, 90);
    let want = format!("no fault\n{line} Not read: 2 runs.");
    assert_eq!(shown(&dir), want);
}
