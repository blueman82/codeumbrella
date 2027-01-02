//! Tests of the lines `About the task:` of the first attack. The step
//! `ste_check_plan` puts them before the result at the tests question, also
//! after a second attack. The checker of words is simulated. No worker, no
//! network.
//!
//! The next part is about one more such line. It has the numbers of the new
//! steps of the plan, from the logs of the ended runs.
//!
//! The last two parts are about the fresh look after its correction, and about
//! a worker line that looks like the line with the numbers.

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

/// The result of a checker: 7 problems, 2 are not correct and 1 changed.
const CHECKED: &str =
    "a fault\nAttack check: confirmed 4, not correct 2, not known 1, changed weight 1";

/// The result of a fresh attacker with 5 serious faults.
const LOOKED: &str = "Serious: a fault\nFresh attack: serious 5, small 5";

/// The end of the line of the checker of the fresh attacker. 2 serious faults
/// are not correct.
const INCORRECT: &str = ", serious not correct 2";

/// The numbers of the line for 30 runs with `team_log`.
const THIRTY: [usize; 6] = [30, 150, 30, 60, 510, 210];

/// The result of a checker with these counts. `end` comes after them.
fn check(counts: [usize; 4], end: &str) -> String {
    let [confirmed, bad, unknown, weight] = counts;
    format!(
        "a fault\nAttack check: confirmed {confirmed}, not correct {bad}, not known {unknown}, changed weight {weight}{end}"
    )
}

/// The log line of a fresh attacker with this number of serious faults.
fn look(serious: usize) -> String {
    let said = format!("Fresh attack: serious {serious}, small 0");
    entry("fresh_attack", false, &said)
}

/// The log of a run with the new steps. It adds 5 serious faults, and 2 of them
/// are not correct. Its two checks examined 7 and 10 problems. Of these, 3 and
/// 4 are not correct or changed.
fn team_log() -> String {
    let mut log = entry(FIRST, true, "looked");
    log += &entry("check_attack", false, CHECKED);
    // The planner copies the lines. They do not count a second time.
    log += &entry("correct_plan", true, &format!("{CHECKED}\n{LOOKED}"));
    log += &entry("fresh_attack", false, LOOKED);
    let checked = check([6, 3, 1, 1], INCORRECT);
    log += &entry("check_fresh_attack", false, &checked);
    log += &entry("correct_plan_4", true, &format!("{LOOKED}\n{checked}"));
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

/// The line with these numbers, in the sequence of the line.
fn numbers(counts: [usize; 6]) -> String {
    let [runs, serious, looks, incorrect, examined, changed] = counts;
    format!(
        "About the task: information from {runs} runs. The fresh look claimed {serious} serious faults in {looks} runs, {incorrect} of them not correct. The checker examined {examined} problems: {changed} not correct or changed in weight. After you decide if these steps stay, make .codeumbrella/plan-team.decided."
    )
}

/// The result for 29 runs with `team_log` and one more run. The run adds these
/// numbers, in the sequence of the line.
fn one_more(added: [usize; 5]) -> String {
    let [serious, looks, incorrect, examined, changed] = added;
    let line = numbers([
        30,
        145 + serious,
        29 + looks,
        58 + incorrect,
        493 + examined,
        203 + changed,
    ]);
    format!("no fault\n{line}")
}

/// The result for the tests question in the project `dir`.
fn shown(dir: &Path) -> String {
    result_in(dir, &entry(FIRST, true, "no fault"), &[])
}

#[test]
fn from_the_30th_ended_run_the_question_shows_the_numbers() {
    assert_eq!(shown(&project(29)), "no fault");
    let more = [31, 155, 31, 62, 527, 217];
    for counts in [THIRTY, more] {
        let want = format!("no fault\n{}", numbers(counts));
        assert_eq!(shown(&project(counts[0])), want);
    }
}

/// `status` shows a line about the task with 300 characters at the maximum. The
/// line stays complete with 999 runs and five digits in each other count.
#[test]
fn the_line_of_the_numbers_comes_last_and_is_not_too_long() {
    let dir = project(30);
    let log = two_attacks(LINE, "no fault");
    let found = result_in(&dir, &log, &["sh", "-c", CHECKER, "sh"]);
    let line = numbers(THIRTY);
    let told = "not checked: checker_unavailable (spec/spec.md)";
    assert_eq!(found, format!("{LINE}\nno fault\n{told}\n{line}"));
    let large = numbers([999, 99_999, 999, 99_999, 99_999, 99_999]);
    let longest = format!("{large} Not read: 999 runs.");
    assert!(longest.len() <= 300, "{}", longest.len());
}

/// A run with a no has two plans. The run counts one time, and each result of
/// its new steps counts.
#[test]
fn a_run_with_two_plans_counts_one_time_with_all_its_results() {
    let dir = project(29);
    let mut log = team_log() + &entry("look_at_tests", false, "no");
    log += &team_log();
    log += &entry("check_attack_2", true, CHECKED);
    add_run(&dir, 904, "Done", &log);
    assert_eq!(shown(&dir), one_more([10, 1, 4, 41, 17]));
}

/// Each of the four check steps counts. Each one has its own numbers, so the
/// sums show a missing one.
#[test]
fn each_check_step_adds_to_the_numbers_of_the_checker() {
    let dir = project(29);
    let mut log = entry(FIRST, true, "looked");
    for (step, n) in [
        ("check_attack", 1),
        ("check_attack_2", 10),
        ("check_attack_3", 100),
        ("check_fresh_attack", 1000),
    ] {
        let said = check([n, 2 * n, 4 * n, 3 * n], "");
        log += &entry(step, false, &said);
    }
    add_run(&dir, 904, "Done", &log);
    assert_eq!(shown(&dir), one_more([0, 0, 0, 7777, 5555]));
}

/// A run can stop before the fresh look. One line of a new step is sufficient.
#[test]
fn a_run_with_only_one_new_step_counts() {
    let checked = check([6, 3, 1, 1], INCORRECT);
    for (step, said, added) in [
        ("check_attack", CHECKED, [0, 0, 0, 7, 3]),
        ("fresh_attack", LOOKED, [5, 1, 0, 0, 0]),
        ("check_fresh_attack", checked.as_str(), [0, 0, 0, 10, 4]),
    ] {
        let dir = project(29);
        let log = entry(FIRST, true, "looked") + &entry(step, false, said);
        add_run(&dir, 904, "Stopped", &log);
        assert_eq!(shown(&dir), one_more(added), "{step}");
    }
}

/// The serious faults come only from the runs with a fresh look. So the line
/// gives the count of these runs, and not only the count of all runs.
#[test]
fn a_run_with_no_fresh_look_does_not_count_as_a_run_with_one() {
    let dir = project(30);
    let first = entry(FIRST, true, "looked");
    let log = first + &entry("check_attack", true, CHECKED);
    for number in 910..920 {
        add_run(&dir, number, "Stopped", &log);
    }
    let line = numbers([40, 150, 30, 60, 580, 240]);
    assert_eq!(shown(&dir), format!("no fault\n{line}"));
}

/// Only the checker of the fresh look tells which serious faults are not
/// correct. Its count cannot be above the count of that look.
#[test]
fn the_incorrect_faults_are_a_part_of_the_claimed_faults() {
    let checked = check([6, 3, 1, 1], INCORRECT);
    let fresh = entry("check_fresh_attack", false, &checked);
    // A check of a different attack has the added count.
    let other = look(5) + &entry("check_attack_2", false, &checked);
    // A second plan has a look with 1 fault. The first look had no check.
    let second = look(5) + &entry("plan", true, "planned") + &look(1) + &fresh;
    // A line from before has no count of serious faults.
    let before = check([6, 3, 1, 1], "");
    let before = look(5) + &entry("check_fresh_attack", false, &before);
    // Only the look directly before the check is its limit.
    let early = look(1) + &fresh + &look(5);
    let unread = look(5) + &entry("fresh_attack", false, "a fault") + &fresh;
    // The same is correct for a look with no summary.
    let silent = "{\"ok\":false,\"step\":\"fresh_attack\"}\n";
    let silent = look(5) + silent + &fresh;
    for (log, added) in [
        (look(5) + &fresh, [5, 1, 2, 10, 4]),
        (look(1) + &fresh, [1, 1, 1, 10, 4]),
        (other, [5, 1, 0, 10, 4]),
        (second, [6, 1, 1, 10, 4]),
        (before, [5, 1, 0, 10, 4]),
        (early, [6, 1, 1, 10, 4]),
        (unread, [5, 1, 0, 10, 4]),
        (silent, [5, 1, 0, 10, 4]),
    ] {
        let dir = project(29);
        add_run(&dir, 904, "Done", &log);
        assert_eq!(shown(&dir), one_more(added), "{log}");
    }
}

/// A fresh look with no serious fault is good. A check is good when each fault
/// is not correct. Their counts are in the line too.
#[test]
fn a_good_result_of_a_new_step_counts() {
    let said = "no serious fault\nFresh attack: serious 0, small 1";
    let good = entry("fresh_attack", true, said);
    let checked = check([0, 2, 0, 0], INCORRECT);
    let refused = look(2) + &entry("check_fresh_attack", true, &checked);
    for (log, added) in [(good, [0, 1, 0, 0, 0]), (refused, [2, 1, 2, 2, 2])] {
        let dir = project(29);
        add_run(&dir, 904, "Done", &log);
        assert_eq!(shown(&dir), one_more(added), "{log}");
    }
}

/// A count has six digits at the maximum. A line with one longer count adds
/// nothing.
#[test]
fn a_count_of_six_digits_counts_and_a_longer_one_does_not() {
    let (six, seven) = ("999999", "9999999");
    let found = "Fresh attack: serious 1, small 1".to_owned();
    let checked = check([1; 4], ", serious not correct 1");
    let lines = [("fresh_attack", found), ("check_fresh_attack", checked)];
    let mut log = String::new();
    for (step, line) in &lines {
        for n in 0..line.matches('1').count() {
            let said = line.replacen('1', six, n).replacen('1', seven, 1);
            log += &entry(step, false, &said.replace('1', six));
        }
    }
    for (step, line) in &lines {
        log += &entry(step, false, &line.replace('1', six));
    }
    let dir = project(29);
    add_run(&dir, 904, "Done", &log);
    let added = [999_999, 1, 999_999, 2_999_997, 1_999_998];
    assert_eq!(shown(&dir), one_more(added));
}

/// A worker gives no counts, or a bad line. Its run counts with the numbers 0,
/// and the record has no damage.
#[test]
fn a_bad_line_of_counts_adds_nothing_and_damages_no_run() {
    let mut logs = vec![
        entry("fresh_attack", false, "a fault"),
        entry("fresh_attack", false, "Fresh attack: serious x, small 1"),
        entry("check_attack", false, "Attack check: confirmed 1, not"),
        "{\"ok\":false,\"step\":\"fresh_attack\"}\n".to_owned(),
    ];
    let good = check([1; 4], "");
    for said in [
        good.replace("confirmed 1", "confirmed x"),
        good.replace("not known 1", "not known x"),
        check([1; 4], ", serious not correct x"),
    ] {
        logs.push(entry("check_fresh_attack", false, &said));
    }
    for log in logs {
        let dir = project(29);
        add_run(&dir, 904, "Done", &log);
        assert_eq!(shown(&dir), one_more([0; 5]), "{log}");
    }
}

/// The person decided, so the line does not come again.
#[test]
fn the_file_of_the_person_ends_the_line() {
    let dir = project(30);
    let want = format!("no fault\n{}", numbers(THIRTY));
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
    let line = numbers(THIRTY);
    let want = format!("no fault\n{line} Not read: 2 runs.");
    assert_eq!(shown(&dir), want);
}

// ---------------------------------------------------------------------
// The fresh look after its correction
// ---------------------------------------------------------------------

/// The texts of the fresh look and of its check at the tests question.
const FRESH_TEXTS: &str = "fresh_attack (bad): one fault\ncheck_fresh_attack (bad): confirmed";

/// The log of a bad fresh look, its bad check and its correction. Then comes
/// the attack of that correction, with the result `close`.
fn after_the_fix(fresh: &str, check: &str, close: (bool, &str)) -> String {
    let mut log = entry(FIRST, true, "no fault");
    log += &entry("check_attack", true, "no problem");
    log += &entry("before_fresh_attack", true, "no result");
    log += &entry("fresh_attack", false, fresh);
    log += &entry("check_fresh_attack", false, check);
    log += &entry("correct_plan_4", true, "corrected");
    log += &entry("attack_plan_5", close.0, close.1);
    log
}

#[test]
fn after_its_correction_the_fresh_look_and_its_check_show() {
    for (ok, said, head) in [
        (true, "no fault", "no fault"),
        (false, "a fault", "Bad last attack: a fault"),
        (false, "No result: x", "Bad last attack: No result: x"),
    ] {
        let log = after_the_fix("one fault", "confirmed", (ok, said));
        let want = format!("{head}\n{FRESH_TEXTS}");
        assert_eq!(result_for(&log, &[]), want, "{ok} {said:?}");
    }
}

/// The chat and `required_checks` look at the first lines.
#[test]
fn a_cut_fresh_look_shows_first_after_its_correction_too() {
    let fresh = "Not complete: a\none fault";
    let check = "Not complete: b\nconfirmed";
    let log = after_the_fix(fresh, check, (true, "no fault"));
    let cuts = "Not complete: a\nNot complete: b";
    let want = format!("{cuts}\nno fault\n{FRESH_TEXTS}");
    assert_eq!(result_for(&log, &[]), want);
}

/// In a goal, a correction of the words starts the last attack again. The log
/// can also have the line of an error before the fresh look.
#[test]
fn a_repeated_last_attack_keeps_one_text_of_the_fresh_look() {
    let mut log = entry("fresh_attack", false, "Step fresh_attack: old error");
    log += &after_the_fix("one fault", "confirmed", (true, "old text"));
    log += &entry(STEP, false, "1 violations");
    log += &entry("correct_words", true, "corrected");
    log += &entry(STEP, true, "old text");
    log += &entry("attack_plan_5", true, "no fault");
    let want = format!("no fault\n{FRESH_TEXTS}");
    assert_eq!(result_for(&log, &[]), want);

    // The fourth attack can start again too. Here it is bad the second time.
    let mut log = entry("correct_plan_3", true, "corrected");
    log += &entry("attack_plan_4", true, "old text");
    log += &entry("fresh_attack", true, "looked");
    log += &entry("correct_words", true, "corrected");
    log += &entry("attack_plan_4", false, "a fault");
    let want = "Bad last attack: a fault\nfresh_attack (good): looked";
    assert_eq!(result_for(&log, &[]), want);
}

/// Each of these planner steps makes a plan that gets its own fresh look.
#[test]
fn a_fresh_look_at_an_earlier_plan_does_not_show() {
    let log = after_the_fix("one fault", "confirmed", (true, "no fault"));
    let want = format!("no fault\n{FRESH_TEXTS}");
    assert_eq!(result_for(&log, &[]), want);
    for (fix, attack) in [
        ("plan", FIRST),
        ("correct_plan", "attack_plan_2"),
        ("correct_plan_2", "attack_plan_3"),
        ("correct_plan_3", "attack_plan_4"),
    ] {
        let mut log = log.clone() + &entry(fix, true, "corrected");
        log += &entry(attack, true, "looked");
        assert_eq!(result_for(&log, &[]), "looked", "{fix}");
    }
}

// ---------------------------------------------------------------------
// A worker line that looks like the line with the numbers
// ---------------------------------------------------------------------

/// A text with a copy of the line with the numbers as its second line.
fn copied() -> (String, String) {
    let line = numbers([31, 0, 0, 0, 0, 0]);
    (format!("a fault\n{line}\nb"), line)
}

/// The steps that can be the last one before this step. `plan` is the last one
/// in a sheet with no attack.
const LAST: [&str; 5] = [
    "plan",
    "attack_plan_2",
    "attack_plan_3",
    "attack_plan_4",
    "attack_plan_5",
];

#[test]
fn a_line_about_the_task_of_the_last_step_gets_the_name_of_the_step() {
    let (said, line) = copied();
    for step in LAST {
        let log = entry(FIRST, true, LINE) + &entry(step, true, &said);
        let want = format!("{LINE}\na fault\n{step}: {line}\nb");
        assert_eq!(result_for(&log, &[]), want);
    }
}

#[test]
fn a_line_about_the_task_of_a_check_or_a_fresh_look_gets_a_name() {
    let (said, line) = copied();
    let mut log = entry(FIRST, true, "no fault");
    let mut want = vec!["no fault".to_owned()];
    for step in ["check_attack", "fresh_attack", "check_fresh_attack"] {
        log += &entry(step, true, &said);
        want.push(format!("{step} (good): a fault\n{step}: {line}\nb"));
    }
    assert_eq!(result_for(&log, &[]), want.join("\n"));

    for round in ["_2", "_3"] {
        let (attack, check) = (format!("{FIRST}{round}"), format!("check_attack{round}"));
        let log = entry(&attack, true, "no fault") + &entry(&check, true, &said);
        let want = format!("no fault\n{check} (good): a fault\n{check}: {line}\nb");
        assert_eq!(result_for(&log, &[]), want);
    }

    // The same is correct after the correction of the fresh look.
    let log = after_the_fix(&said, &said, (true, &said));
    let want = [
        format!("a fault\nattack_plan_5: {line}\nb"),
        format!("fresh_attack (bad): a fault\nfresh_attack: {line}\nb"),
        format!("check_fresh_attack (bad): a fault\ncheck_fresh_attack: {line}\nb"),
    ];
    assert_eq!(result_for(&log, &[]), want.join("\n"));
}

/// The log of an attack with two attackers. The second one is bad.
fn fan(round: &str, risks: &str, tests: &str) -> String {
    let one = format!("attack_risks{round}");
    let two = format!("attack_tests{round}");
    let report = format!("{one} (good): {risks}\n{two} (bad): {tests}\n");
    let mut log = entry(&one, true, risks);
    log += &entry(&two, false, tests);
    log += &entry(&format!("{FIRST}{round}"), false, &report);
    log
}

/// The first line of a good attacker has no step name in front of it.
#[test]
fn a_line_about_the_task_of_one_of_two_attackers_gets_its_name() {
    let line = numbers([31, 0, 0, 0, 0, 0]);
    let risks = format!("{line}\na");
    let tests = format!("{line}\n{line}");
    for round in ["_2", "_3"] {
        let want = [
            format!("attack_risks{round}: {line}\na"),
            format!("attack_tests{round} (bad): {line}"),
            format!("attack_tests{round}: {line}"),
        ];
        let log = fan(round, &risks, &tests);
        assert_eq!(result_for(&log, &[]), want.join("\n"));
    }
}

/// A fan with other part names shows its full report. The text is data, so no
/// shell runs a part of it.
#[test]
fn a_line_about_the_task_in_a_full_report_gets_the_name_of_the_fan() {
    let line = "About the task: 5%s \\n $(touch hacked) `touch hacked`";
    let report = format!("more (good): a\n{line}\n");
    let log = entry(FIRST, true, "a") + &entry("attack_plan_2", true, &report);
    let want = format!("more (good): a\nattack_plan_2: {line}");
    assert_eq!(result_for(&log, &[]), want);
}

#[test]
fn a_line_that_has_a_name_or_a_sign_gets_no_second_name() {
    for (ok, said, want) in [
        (
            true,
            "Not complete: a\nAbout the task: b",
            "Not complete: a\nattack_plan_4: About the task: b",
        ),
        (
            false,
            "About the task: a\nAbout the task: b",
            "Bad last attack: About the task: a\nattack_plan_4: About the task: b",
        ),
    ] {
        let log = entry("attack_plan_4", ok, said);
        assert_eq!(result_for(&log, &[]), want);
    }
}

/// Signs, spaces and capitals do not hide the start of such a line.
#[test]
fn a_changed_start_gets_the_name_too_and_a_different_line_stays() {
    for line in [
        " About the task: x",
        "\tabout THE task : x",
        "**About the task:** x",
        "**About the task**: x",
        "> About  the task: x",
        "\u{200b}About\u{a0}the task: x",
        "\rAbout the task:x",
    ] {
        let said = format!("b\n{line}");
        let log = entry("attack_plan_4", true, &said);
        let want = format!("b\nattack_plan_4: {line}");
        assert_eq!(result_for(&log, &[]), want, "{line:?}");
    }
    for line in [
        "See About the task: x",
        "About the tasks: x",
        "About the task x",
    ] {
        let said = format!("b\n{line}");
        let log = entry("attack_plan_4", true, &said);
        assert_eq!(result_for(&log, &[]), said, "{line:?}");
    }
}

/// A terminal does not show the letters of such a code. So the person sees the
/// line as if it starts with these words.
#[test]
fn a_terminal_code_does_not_hide_the_start_of_the_line() {
    for line in [
        "\u{1b}[1mAbout the task: x",
        "\u{1b}[1;31mAbout \u{1b}[0mthe task\u{1b}[0m: x",
        "\u{9b}1mAbout the task: x",
        "\u{1b}]0;a title\u{7}About the task: x",
        "\u{1b}P1q\u{1b}\\About the task: x",
        "\u{1b}(BAbout the task: x",
        "\u{1b}cAbout the task: x",
    ] {
        let said = format!("b\n{line}");
        let log = entry("attack_plan_4", true, &said);
        let want = format!("b\nattack_plan_4: {line}");
        assert_eq!(result_for(&log, &[]), want, "{line:?}");
    }
    for line in ["\u{1b}[1mSee About the task: x", "mAbout the task: x"] {
        let said = format!("b\n{line}");
        let log = entry("attack_plan_4", true, &said);
        assert_eq!(result_for(&log, &[]), said, "{line:?}");
    }
}

/// The first attack keeps each of its lines as it is, also a line that the step
/// does not move. Its check gets the name.
#[test]
fn the_lines_of_the_first_attack_get_no_name() {
    let body = format!("one fault\n About the task: y\n{END}");
    let first = format!("{body}\n{LINE}");
    let check = entry("check_attack", true, &format!("no problem\n{LINE}"));
    let after = format!("check_attack (good): no problem\ncheck_attack: {LINE}");

    let log = entry(FIRST, true, &first) + &check;
    let want = format!("{LINE}\n{body}\n{after}");
    assert_eq!(result_for(&log, &[]), want);

    let log = fan("", &first, "a fault") + &check;
    let want = format!("{LINE}\n{body}\nattack_tests (bad): a fault\n{after}");
    assert_eq!(result_for(&log, &[]), want);
}

/// The fresh attacker copies the line with the numbers two times. Only the line
/// of the factory starts with these words, and it comes last.
#[test]
fn only_the_line_of_the_factory_has_no_name() {
    let dir = project(30);
    let place = dir.join(".codeumbrella/runs/run-1");
    fs::create_dir_all(&place).expect("make the run");
    let state = json!({"status": "Running"}).to_string();
    fs::write(place.join("state.json"), state).expect("state");

    let line = numbers([31, 0, 0, 0, 0, 0]);
    let said = format!("{line}\n{line}");
    let log = entry(FIRST, true, "no fault") + &entry("fresh_attack", true, &said);
    let want = [
        "no fault".to_owned(),
        format!("fresh_attack (good): {line}"),
        format!("fresh_attack: {line}"),
        numbers(THIRTY),
    ];
    assert_eq!(result_in(&dir, &log, &[]), want.join("\n"));
}
