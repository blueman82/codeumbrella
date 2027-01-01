//! Tests of `scripts/test-cover` for the words after `--`. These words go to
//! the tests and not to `cargo`, so they name no test target. The tests start
//! the script in the temp folder. No `cargo`, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// A part of the test command that runs each target.
const ALL: &str = "cargo test";

/// Good runs of the two targets of [`project`].
const A: &str = "cargo test --test a";
const B: &str = "cargo test --test b";

/// Makes a project with the test targets `a` and `b`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("test-cover");
    fs::create_dir_all(dir.join("tests/b")).unwrap();
    for name in ["Cargo.toml", "tests/a.rs", "tests/b/main.rs"] {
        fs::write(dir.join(name), "").unwrap();
    }
    dir
}

/// Starts the script in `dir` for `part`. `bad` is the bad command or empty,
/// and `good` are the good commands. It gives the exit code and the error
/// output.
fn cover(dir: &Path, part: &str, bad: &str, good: &[&str]) -> (i32, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("python3")
        .args(["-I", "-B"])
        .arg(root.join("scripts/test-cover"))
        .args([part, bad])
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start python3");
    let mut pipe = child.stdin.take().expect("the input of the script");
    let input = good.join("\n");
    pipe.write_all(input.as_bytes()).expect("write the input");
    drop(pipe);
    let out = common::finish(child);
    let error = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code().expect("an exit code"), error)
}

/// The example of the task: the word after `--test` is only a name filter.
#[test]
fn a_target_word_after_the_two_dashes_is_no_run_of_that_target() {
    let dir = project();
    for command in [
        "cargo test -- --test b",
        "cargo test -- --test=b",
        "cargo test -- --nocapture --test b",
        "cargo test -- --test b --nocapture",
        "cargo test --test a -- --test b",
        "cargo test -- --tests",
        "cargo test -- --test b --",
        "cargo test -- -- --test b",
    ] {
        let found = cover(&dir, ALL, "", &[A, command]);
        let want = (3, "No run of: --test b.".to_owned());
        assert_eq!(found, want, "{command}");
    }
}

#[test]
fn the_word_of_a_library_target_after_the_two_dashes_does_not_count() {
    let dir = project();
    fs::create_dir(dir.join("src")).unwrap();
    fs::write(dir.join("src/lib.rs"), "").unwrap();
    for (run, word) in [("--doc", "--lib"), ("--lib", "--doc")] {
        let run = format!("cargo test {run}");
        let after = format!("cargo test -- {word}");
        let found = cover(&dir, ALL, "", &[A, B, &run, &after]);
        assert_eq!(found, (3, format!("No run of: {word}.")), "{after}");
        let before = format!("cargo test {word}");
        let found = cover(&dir, ALL, "", &[A, B, &run, &before]);
        assert_eq!(found, (0, String::new()), "{before}");
    }
}

/// The part is one target. With its words after `--`, the command is a
/// different one.
#[test]
fn the_words_of_the_part_count_only_on_their_side_of_the_two_dashes() {
    let dir = project();
    let (code, error) = cover(&dir, A, "", &["cargo test -- --test a"]);
    assert_eq!(code, 3, "{error}");
    assert!(!error.is_empty(), "no cause");
    let part = "cargo test -- --ignored";
    let (code, error) = cover(&dir, part, "", &["cargo test --ignored --"]);
    assert_eq!(code, 3, "{error}");
    let part = "cargo test -- --test-threads=1";
    for good in [
        vec![part],
        vec![
            "cargo test --test a -- --test-threads=1",
            "cargo test --test b -- --test-threads=1",
        ],
    ] {
        let found = cover(&dir, part, "", &good);
        assert_eq!(found, (0, String::new()), "{good:?}");
    }
}

/// The part runs only the ignored tests, and a usual run does not run them.
/// This test is good before the work too. It is a guard of today.
#[test]
fn a_command_without_the_words_of_the_part_does_not_count() {
    let dir = project();
    let part = "cargo test -- --ignored";
    for good in [vec![ALL], vec!["cargo test --"], vec![A, B]] {
        let (code, error) = cover(&dir, part, "", &good);
        assert_eq!(code, 3, "{good:?}: {error}");
        assert!(!error.is_empty(), "{good:?}: no cause");
    }
    let a = format!("{A} -- --ignored");
    let b = format!("{B} -- --ignored");
    for good in [vec![part], vec![a.as_str(), b.as_str()]] {
        let found = cover(&dir, part, "", &good);
        assert_eq!(found, (0, String::new()), "{good:?}");
    }
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_word_that_selects_no_test_counts_after_the_two_dashes() {
    let dir = project();
    for end in [
        "--",
        "-- --test-threads=1",
        "-- --test-threads 2",
        "-- --nocapture",
        "-- --color never",
        "-- -q 2>&1",
    ] {
        let run = format!("{B} {end}");
        let found = cover(&dir, ALL, "", &[A, &run]);
        assert_eq!(found, (0, String::new()), "{run}");
        let full = format!("{ALL} {end}");
        let found = cover(&dir, ALL, "", &[&full]);
        assert_eq!(found, (0, String::new()), "{full}");
    }
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_run_of_only_some_tests_does_not_count() {
    let dir = project();
    for command in [
        "cargo test --test b one_name",
        "cargo test --test b -- one_name",
        "cargo test --test b -- --skip one_name",
        "cargo test --test b -- --exact one_name",
        "cargo test --test b -- --ignored",
    ] {
        let found = cover(&dir, ALL, "", &[A, command]);
        let want = (3, "No run of: --test b.".to_owned());
        assert_eq!(found, want, "{command}");
    }
}

/// This test is good before the work too. It is a guard of today. The result
/// of a bad command does not change.
#[test]
fn a_bad_command_gives_the_same_result_as_before() {
    let dir = project();
    let adds = "The bad command adds tests.";
    for (bad, code, cause) in [
        ("cargo test -- --test a", 0, ""),
        ("cargo test --test b one_name", 0, ""),
        ("cargo test -- --ignored", 3, adds),
        ("cargo test --test nope", 4, ""),
    ] {
        let found = cover(&dir, ALL, bad, &[ALL]);
        assert_eq!(found, (code, cause.to_owned()), "{bad}");
    }
}
