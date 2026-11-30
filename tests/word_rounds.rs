//! Tests of the first check and each subsequent check of `check_review`.
//! The first check gives all word points. A subsequent check checks the
//! word rules only on the lines that the last repair changed. They read
//! `roles/reviewer.md` and `AGENTS.md`. No worker, no network.

use std::fs;
use std::path::PathBuf;

const REVIEWER: &str = "roles/reviewer.md";

/// The words that the STE checker refuses.
const REFUSED: [&str; 3] = ["round", "rounds", "later"];

/// The sentences of rule 13 that find the check number.
const ROUND: [&str; 3] = [
    "In `check_review`, read `../log.jsonl` from the work copy to find the check number.",
    "A first check has no line of the step `check` after the last line of the step `build`.",
    "With no log, or with no line of `build`, check as in a first check.",
];

/// The sentences of rule 13 for the first check.
const FIRST: [&str; 3] = [
    "In a first check, read each changed line of the full change for the word rules.",
    "Give all word points in the first check.",
    "In a first check, each such problem in the change or in the paper `pr` gives `ok: false`.",
];

/// The sentences of rule 13 that find the lines of the last repair.
const LINES: [&str; 4] = [
    "A subsequent check has a line of the step `check` after the last line of the step `build`.",
    "In a subsequent check, find the last commit of the run branch before the time of that last `check` line.",
    "Use `git rev-list -1 --first-parent --before=<time> codeumbrella/<run id>` for it.",
    "The diff from that commit to the run branch gives the lines that the last repair changed.",
];

/// The sentences of rule 13 that drop the lines of a merge.
const MERGE: [&str; 3] = [
    "Keep only the lines that are also in the full change of the run against the default branch.",
    "Use `git diff <default branch>...codeumbrella/<run id>` for the full change.",
    "A line that a merge of the default branch brought is not a line of the last repair.",
];

/// The sentence of `AGENTS.md` for the lines of a merge.
const MERGE_SAFETY: &str =
    "A line that a merge of the default branch brought is not a line of the last repair.";

/// The sentences of rule 13 for a subsequent check.
const LATER: [&str; 6] = [
    "In a subsequent check, check the word rules only on these lines.",
    "In a subsequent check, a word point on these lines gives `ok: false`.",
    "A word point on a line that the last repair did not change is not a new point.",
    "It gives no `ok: false` and no line in the summary.",
    "In a subsequent check, the paper `pr` gives a word point only for a sentence that the last report named.",
    "The last report is the last line of the step `check` in `../log.jsonl`.",
];

/// The sentences of rule 13 for the points that stay.
const STAY: [&str; 2] = [
    "A code point or a spec point stays a point in each check of `check_review`.",
    "Rules 1, 5, 8 and 11 always read the full change.",
];

/// The sentence of rule 13 from before, with no first check.
const OLD_RULE: &str = "In the change or in the paper `pr`, each such problem gives `ok: false`.";

/// The new sentences of the safety rules of `AGENTS.md`.
const SAFETY: [&str; 10] = [
    "In a first check, a plain words problem in the change or the paper `pr` gives a bad reviewer result.",
    "The reviewer finds the check number of `check_review` in `../log.jsonl`.",
    "A first check has no `check` line after the last `build` line.",
    "In a subsequent check, the reviewer checks the word rules only on the lines that the last repair changed.",
    "A word point on a line that did not change is not a new point.",
    "In a subsequent check, the paper `pr` gives a word point only for a sentence that the last report named.",
    "A code point or a spec point stays a point in each check.",
    "The cause: in the project muninn, all tests passed in each check.",
    "The reviewer found new word points in lines that did not change.",
    "The run used its 3 tries of `repair` on words and stopped.",
];

/// The sentence of the safety rules from before, with no first check.
const OLD_SAFETY: &str =
    "In the change or the paper `pr`, a plain words problem gives a bad reviewer result.";

fn text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let msg = format!("cannot read {}", path.display());
    fs::read_to_string(&path).expect(&msg)
}

/// The numbered rules of a page, each with its sub-points.
fn rules(page: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut open = false;
    for line in page.lines() {
        let head = line.split_once(". ").map(|(n, _)| n);
        if head.is_some_and(|n| n.parse::<u32>().is_ok()) {
            found.push(line.to_owned());
            open = true;
        } else if line.is_empty() {
            open = false;
        } else if let (true, Some(rule)) = (open, found.last_mut()) {
            rule.push('\n');
            rule.push_str(line);
        }
    }
    found
}

/// Rule 13 of the reviewer page, with its sub-points.
fn rule_13() -> String {
    let all = rules(&text(REVIEWER));
    let found = all.into_iter().find(|r| r.starts_with("13. "));
    found.unwrap_or_else(|| panic!("{REVIEWER}: no rule 13"))
}

/// The text of the part `## title` of a document.
fn section(rel: &str, title: &str) -> String {
    let page = text(rel);
    let head = format!("## {title}");
    let mut found = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with("## ") {
            inside = line == head;
        } else if inside {
            found.push(line);
        }
    }
    assert!(!found.is_empty(), "{rel}: no part {title}");
    found.join("\n")
}

fn holds(text: &str, sentences: &[&str]) {
    for sentence in sentences {
        assert!(text.contains(sentence), "{sentence}: {text}");
    }
}

/// A text with no fenced block and no part in code marks.
fn plain(text: &str) -> String {
    let mut kept = Vec::new();
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        } else if !fence {
            kept.push(line);
        }
    }
    let joined = kept.join("\n");
    let parts = joined.split('`').step_by(2);
    parts.collect::<Vec<&str>>().join(" ")
}

/// The text has no refused word out of code marks.
fn no_refused_word(name: &str, text: &str) {
    let low = plain(text).to_lowercase();
    let split = low.split(|c: char| !c.is_alphanumeric());
    for word in split.filter(|w| !w.is_empty()) {
        let bad = REFUSED.contains(&word);
        assert!(!bad, "{name}: the word {word}");
    }
}

// The reviewer page.

#[test]
fn rule_13_finds_the_round_in_the_log() {
    holds(&rule_13(), &ROUND);
}

#[test]
fn rule_13_gives_all_word_points_in_the_first_round() {
    holds(&rule_13(), &FIRST);
}

#[test]
fn rule_13_finds_the_lines_of_the_last_repair() {
    holds(&rule_13(), &LINES);
}

#[test]
fn a_merge_of_the_default_branch_gives_no_repair_lines() {
    holds(&rule_13(), &MERGE);
    let part = section("AGENTS.md", "Safety rules");
    holds(&part, &[MERGE_SAFETY]);
}

#[test]
fn rule_13_checks_only_those_lines_in_a_later_round() {
    holds(&rule_13(), &LATER);
}

#[test]
fn code_points_and_spec_points_stay_in_each_round() {
    holds(&rule_13(), &STAY);
}

#[test]
fn rule_13_has_no_word_check_with_no_round() {
    let found = rule_13();
    holds(&found, &[FIRST[2]]);
    assert!(!found.contains(OLD_RULE), "{found}");
}

#[test]
fn the_reviewer_page_has_no_refused_word() {
    no_refused_word(REVIEWER, &text(REVIEWER));
}

// AGENTS.md.

#[test]
fn the_safety_rules_tell_the_rounds_and_the_cause() {
    let part = section("AGENTS.md", "Safety rules");
    holds(&part, &SAFETY);
    assert!(!part.contains(OLD_SAFETY), "{OLD_SAFETY}");
}

#[test]
fn the_structure_of_agents_md_names_the_new_test_file() {
    let part = section("AGENTS.md", "Structure");
    let has = |l: &&str| l.contains("`tests/word_rounds.rs`");
    let line = part.lines().find(has);
    let line = line.expect("no line for tests/word_rounds.rs");
    assert!(line.starts_with('|'), "{line}");
    assert!(line.contains("check_review"), "{line}");
    assert!(line.contains("first check"), "{line}");
    assert!(line.contains("subsequent check"), "{line}");
}

#[test]
fn agents_md_has_no_refused_word() {
    no_refused_word("AGENTS.md", &text("AGENTS.md"));
}
