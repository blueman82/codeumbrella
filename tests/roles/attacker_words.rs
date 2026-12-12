//! Tests of the plain words check of the attacker. They read the rules
//! page of the attacker. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

/// The sub-points that rule 5 of the attacker page gets.
const RULE_LINES: [&str; 7] = [
    "Check each comment and each text in the paper test files for plain words, \
     as the reviewer does.",
    "A sentence has 20 words at the maximum. A paragraph has 6 sentences at the maximum.",
    "The text uses the active voice and no semicolon.",
    "Do not check code, test names, file names, commands or the data of a test.",
    "Check only the lines that a test file adds to the commit from before. \
     Check each new file fully.",
    "Each such problem gives `ok: false`, also a small one. \
     The builder cannot change a paper test.",
    "Give the file, the line and the sentence of each such problem.",
];

fn text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let msg = format!("cannot read {}", path.display());
    fs::read_to_string(path).expect(&msg)
}

/// The lines of rule 5 of the attacker page, up to rule 6.
fn rule_5() -> Vec<String> {
    let page = text("roles/attacker.md");
    let from = page.lines().skip_while(|l| !l.starts_with("5. "));
    let rule = from.take_while(|l| !l.starts_with("6. "));
    let found: Vec<String> = rule.map(str::to_owned).collect();
    assert!(!found.is_empty(), "roles/attacker.md: no rule 5");
    found
}

#[test]
fn rule_5_of_the_attacker_has_each_line_of_the_plain_words_check() {
    let rule = rule_5();
    for want in RULE_LINES {
        let item = format!("- {want}");
        let found = rule.iter().any(|l| l.trim() == item);
        assert!(found, "no line in rule 5: {item}");
    }
}
