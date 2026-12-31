//! Tests of the lines `About the task:` of the first attack. The step
//! `ste_check_plan` puts them before the result at the tests question, also
//! after a second attack. The checker of words is simulated. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::json;
use std::fs;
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
    command.args(&words[1..]).current_dir(dir.path());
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
