//! Tests of the work that no worker can do: the part `For the person`.
//! They read three rules pages, the chat page and `AGENTS.md`. No worker.

use std::fs;
use std::path::PathBuf;

const PLANNER: &str = "roles/planner.md";
const REVIEWER: &str = "roles/reviewer.md";
const WRITER: &str = "roles/writer.md";
const SKILL: &str = "skills/codeumbrella/SKILL.md";
const PART: &str = "`## For the person`";

/// The first sentence of the new rule of the planner.
const FIRST: &str =
    "A spec does not tell the builder to change `.github`, `.claude` or `.codeumbrella`.";

/// The other sentences of that rule.
const MORE: [&str; 7] = [
    "No worker can write in these folders.",
    "Put no such change into a numbered point, into `Points of the no` or into a paper test.",
    "Write that work into a part `## For the person`, after part 5 of `body.md`.",
    "Each line of that part starts with `- `, names one file and tells its change.",
    "Only the attacker counts that part, for rule 12.",
    "With no such work, write no such part.",
    "A task with only such work gets `ok: false`, and the summary names that work.",
];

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

/// The rule with this number of a page.
fn rule(rel: &str, number: u32) -> String {
    let head = format!("{number}. ");
    let all = rules(&text(rel));
    let found = all.into_iter().find(|r| r.starts_with(&head));
    found.unwrap_or_else(|| panic!("{rel}: no rule {number}"))
}

fn holds(rule: &str, sentences: &[&str]) {
    for sentence in sentences {
        assert!(rule.contains(sentence), "{sentence}: {rule}");
    }
}

#[test]
fn the_planner_page_has_the_rule_of_the_three_folders() {
    let found = rule(PLANNER, 18);
    let head = format!("18. {FIRST}");
    assert!(found.starts_with(&head), "{found}");
    holds(&found, &MORE);
}

#[test]
fn rule_17_of_the_planner_permits_the_part_for_the_person() {
    let found = rule(PLANNER, 17);
    let new = [
        "title.txt",
        "Write only these parts and the part of rule 18.",
        "The part of rule 18 is not a plan.",
    ];
    holds(&found, &new);
    assert!(!found.contains("Write only these parts."), "{found}");
}

#[test]
fn rule_11_of_the_reviewer_does_not_compare_the_part() {
    let want = [
        "Do not compare the part `## For the person` of `body.md` with the change.",
        "No line of that part gives `ok: false`.",
    ];
    holds(&rule(REVIEWER, 11), &want);
}

#[test]
fn rule_13_of_the_reviewer_gives_only_a_note_for_the_part() {
    let want = [
        "Plain words.",
        "A problem in the part `## For the person` gives a note in the summary, not `ok: false`.",
    ];
    holds(&rule(REVIEWER, 13), &want);
}

#[test]
fn rule_7_of_the_writer_does_not_compare_the_part() {
    let want = [
        "Do not compare the part `## For the person` with the diff.",
        "That part changes no mark of the checklist.",
        "Keep that part as it is.",
    ];
    holds(&rule(WRITER, 7), &want);
}

#[test]
fn the_chat_page_shows_the_part_for_the_person_at_approval() {
    let part = section(SKILL, "After each command");
    let found = part.lines().find(|l| l.contains(PART));
    let item = found.expect("SKILL.md: no item for the part");
    assert!(item.starts_with("- "), "{item}");
    let want = [
        "At the question `approval`, read the part `## For the person` of `body.md` of the paper `pr`.",
        "Show the person each line of that part before the person answers.",
        "No worker did that work.",
    ];
    for sentence in want {
        assert!(item.contains(sentence), "{sentence}: {item}");
    }
}

#[test]
fn the_safety_rules_tell_where_the_work_goes() {
    let rules = section("AGENTS.md", "Safety rules");
    let words = [
        PART,
        "`.github`",
        "`.claude`",
        "`.codeumbrella`",
        "`approval`",
    ];
    let has_all = |l: &str| words.iter().all(|w| l.contains(w));
    let found = rules.lines().any(|l| l.starts_with("- ") && has_all(l));
    assert!(found, "AGENTS.md: no safety rule with {words:?}");
}

#[test]
fn the_safety_rules_tell_that_no_checker_compares_the_part() {
    let rules = section("AGENTS.md", "Safety rules");
    let words = [PART, "reviewer", "writer", "compare"];
    let has_all = |l: &str| words.iter().all(|w| l.contains(w));
    let found = rules.lines().any(|l| l.starts_with("- ") && has_all(l));
    assert!(found, "AGENTS.md: no safety rule with {words:?}");
}

#[test]
fn the_words_of_agents_md_name_the_part_of_the_paper_pr() {
    let words = section("AGENTS.md", "Words");
    let has = |l: &str| l.starts_with("| Paper `pr` |") && l.contains(PART);
    let found = words.lines().any(has);
    assert!(found, "AGENTS.md: the line of the paper pr has no {PART}");
}

#[test]
fn the_safety_rules_name_the_cause() {
    let rules = section("AGENTS.md", "Safety rules");
    let has = |l: &str| l.contains("muninn") && l.contains("`.claude`");
    let found = rules.lines().any(|l| l.starts_with("- ") && has(l));
    assert!(found, "AGENTS.md: no line with the cause");
}

#[test]
fn the_structure_of_agents_md_names_this_test_file() {
    let part = section("AGENTS.md", "Structure");
    let name = "`tests/for_the_person.rs`";
    let has = |l: &str| l.starts_with('|') && l.contains(name);
    let found = part.lines().any(has);
    assert!(found, "AGENTS.md: no line for {name}");
}
