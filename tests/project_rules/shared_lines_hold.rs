//! Tests of the shared test module `tests/common/mod.rs`. It holds the
//! one `lines_hold` of the test files. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::PathBuf;

/// The name of the shared function.
const NAME: &str = "lines_hold";

/// The path of the shared module from the project folder.
const SHARED: &str = "tests/common/mod.rs";

/// The line that brings the shared module into a test file.
const IMPORT: &str = "use crate::common;";

/// The seven test files that had a copy. Each row has the file, its
/// count of tests and its count of calls of the function. The two
/// counts are those of the files now. A file with no call needs no import.
const FILES: [(&str, usize, usize); 7] = [
    ("tests/sheet/bad_repair.rs", 15, 0),
    ("tests/main/disk_space.rs", 32, 0),
    ("tests/sheet/follow_ups.rs", 31, 0),
    ("tests/skills/locked_copies.rs", 10, 0),
    ("tests/skills/not_in_run.rs", 10, 0),
    ("tests/sheet/ste_check_plan.rs", 29, 0),
    ("tests/sheet/word_rounds.rs", 8, 0),
];

/// Two groups of names. One line of `PART` holds each group.
const GOOD: [&[&str]; 2] = [&["`mark`", "1 December 2026"], &["a line"]];

/// One group of names. `PART` holds them on two lines.
const SPLIT: [&[&str]; 1] = [&["`mark`", "`copy_tests`"]];

/// Two groups of names. `PART` holds only the first one.
const SECOND_BAD: [&[&str]; 2] = [&["`mark`"], &["`build`"]];

/// A text with three lines.
const PART: &str = "a line\n`mark` of 1 December 2026\n`copy_tests`\n";

fn text(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    let msg = format!("read {rel}");
    fs::read_to_string(path).expect(&msg)
}

#[test]
fn the_shared_function_accepts_a_line_with_each_name() {
    common::lines_hold(PART, &GOOD);
}

#[test]
#[should_panic(expected = "no line with")]
fn the_shared_function_refuses_names_on_two_lines() {
    common::lines_hold(PART, &SPLIT);
}

#[test]
#[should_panic(expected = "`build`")]
fn the_shared_function_checks_each_group() {
    common::lines_hold(PART, &SECOND_BAD);
}

#[test]
fn the_shared_module_holds_the_function() {
    let needle = format!("fn {NAME}(");
    assert!(text(SHARED).contains(&needle), "{SHARED}: no {needle}");
}

#[test]
fn no_file_of_the_seven_holds_a_copy() {
    let needle = format!("fn {NAME}");
    for (rel, _, uses) in FILES {
        let body = text(rel);
        assert!(!body.contains(&needle), "{rel}: a copy of {NAME}");
        let import = body.lines().any(|l| l == IMPORT);
        assert!(import || uses == 0, "{rel}: no line {IMPORT}");
    }
}

/// This test is good before the change. It keeps each test and each
/// call of the seven files.
#[test]
fn each_file_keeps_its_tests_and_its_calls() {
    let needle = format!("{NAME}(");
    for (rel, kept, uses) in FILES {
        let body = text(rel);
        let marks = body.lines().filter(|l| *l == "#[test]").count();
        assert!(marks >= kept, "{rel}: {marks} tests, not {kept}");
        let seen = body.matches(&needle).count();
        assert!(seen >= uses, "{rel}: {seen} calls, not {uses}");
    }
}
