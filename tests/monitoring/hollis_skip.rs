//! Tests that the test of the simulated `claude` tells when the Hollis test
//! skips. Each test starts it in a child, with a `PATH` that has one folder.
//! No Hollis server, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::{Command, Output};

/// The test that starts the Hollis test.
const NAME: &str = "the_hollis_test_starts_no_other_claude";

/// Starts the test in a child. The folder `bin` is its full `PATH`.
fn child(bin: &Path, ci: bool) -> Output {
    let test = format!("simulated_claude::{NAME}");
    let mut command = Command::new(env::current_exe().expect("own path"));
    command.args([test.as_str(), "--exact"]).env("PATH", bin);
    command.env_remove("CI");
    if ci {
        command.env("CI", "1");
    }
    common::output(&mut command)
}

/// The usual output and the error output of a child.
fn texts(found: &Output) -> (String, String) {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (text(&found.stdout), text(&found.stderr))
}

/// The test tool hides the output of a good test. So the line must come out
/// of the child with no option of the person.
#[test]
fn a_skip_of_the_hollis_test_gives_one_line_for_the_person() {
    let bin = common::temp_folder("no-python");
    // The computer gives the same error to this start and to the Hollis test.
    let mut python = Command::new("python3");
    let start = python.env("PATH", bin.path()).status();
    let cause = format!("no python3: {}", start.expect_err("a python3"));
    let found = child(&bin, false);
    let (out, err) = texts(&found);
    assert!(found.status.success(), "{out}{err}");
    assert!(out.contains("1 passed"), "no test ran: {out}");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 1, "not one line: {err}");
    assert!(lines[0].starts_with("skipped: "), "{err}");
    for word in [NAME, cause.as_str()] {
        assert!(lines[0].contains(word), "no {word}: {err}");
    }
}

/// The simulated `python3` ends good, so the Hollis test does not skip.
#[test]
fn a_hollis_test_that_ran_gives_no_line() {
    let bin = common::temp_folder("python");
    common::put_tool(&bin, "python3", "#!/bin/sh\nexit 0\n");
    let found = child(&bin, false);
    let (out, err) = texts(&found);
    assert!(found.status.success(), "{out}{err}");
    assert!(out.contains("1 passed"), "no test ran: {out}");
    assert_eq!(err, "", "a line with no skip");
}

/// With the value `CI`, a missing `python3` stays a bad result. The output
/// tells its cause.
#[test]
fn with_ci_a_missing_python_is_a_bad_result_with_its_cause() {
    let bin = common::temp_folder("no-python-ci");
    let found = child(&bin, true);
    let (out, err) = texts(&found);
    assert!(!found.status.success(), "a good result: {out}{err}");
    let all = format!("{out}{err}");
    assert!(all.contains("no python3"), "no cause: {all}");
}
