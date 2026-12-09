//! Tests of the test files. Each test that starts the built command with
//! `run` gives `--min-free-gb 0` before `run`. So a full disk gives no bad
//! test result.

use std::fs;
use std::path::{Path, PathBuf};

/// The words that turn the free space check off, with no white space.
const OFF: &str = r#""--min-free-gb","0""#;

/// A helper line that gives `OFF` to each start of the built command.
const HELPER: &str = r#".args(["--min-free-gb","0"])"#;

/// The start of the built command in a test file.
const BUILT: &str = r#"env!("CARGO_BIN_EXE_codeumbrella")"#;

/// The word `run` as a string in a list of words.
const RUN: &str = r#""run""#;

/// The test files of the task that start the built command with `run`.
const STARTS_RUN: [&str; 18] = [
    "clean_up.rs",
    "copy_tests.rs",
    "fuzz_plan.rs",
    "pr_text.rs",
    "learner.rs",
    "run_total.rs",
    "lessons_keep.rs",
    "queue.rs",
    "kill_repair.rs",
    "run_id.rs",
    "run_tool.rs",
    "same_time.rs",
    "stop.rs",
    "step_tools.rs",
    "walls.rs",
    "small_repairs.rs",
    "work_copy.rs",
    "ste_check.rs",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `true` for a file that keeps its own words. `disk_space.rs` tests the
/// limit. `fuzz_repair.rs` starts a simulated command. This file holds
/// the words of the check.
fn skipped(name: &str) -> bool {
    let own = ["disk_space.rs", "fuzz_repair.rs"];
    own.contains(&name) || name == "free_space_option.rs"
}

/// Each `.rs` file under `dir`, also in its folders.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        let name = next.display().to_string();
        let entries = match fs::read_dir(&next) {
            Ok(entries) => entries,
            Err(e) => panic!("{name}: {e}"),
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The text of a file with no white space.
fn packed(path: &Path) -> String {
    let name = path.display();
    match fs::read_to_string(path) {
        Ok(text) => text.split_whitespace().collect(),
        Err(e) => panic!("{name}: {e}"),
    }
}

/// Each list of words in `text` with the word `run` in it. A list goes
/// from the last `[` before `run` to the end of `run`. A list item comes
/// after `[` or `,`, so a JSON value such as `"name":"run",` is no item.
fn run_lists(text: &str) -> Vec<String> {
    let mut lists = Vec::new();
    for (at, _) in text.match_indices(RUN) {
        let end = at + RUN.len();
        let before = text[..at].chars().next_back();
        let after = text[end..].chars().next();
        if !matches!(before, Some('[' | ',')) || !matches!(after, Some(',' | ']')) {
            continue;
        }
        let start = text[..at].rfind('[').unwrap_or(0);
        lists.push(text[start..end].to_owned());
    }
    lists
}

/// `true` if each start of the built command in `text` gets `OFF` from a
/// helper line, as in `tests/size_check.rs`.
fn helper_gives_off(text: &str) -> bool {
    let starts = text.matches(BUILT).count();
    starts > 0 && text.matches(HELPER).count() == starts
}

#[test]
fn each_test_that_starts_run_gives_min_free_gb_0_first() {
    let mut bad = Vec::new();
    for path in rust_files(&root().join("tests")) {
        let name = path.file_name().unwrap().to_string_lossy();
        if skipped(&name) {
            continue;
        }
        let text = packed(&path);
        if helper_gives_off(&text) {
            continue;
        }
        for list in run_lists(&text) {
            if !list.contains(OFF) {
                bad.push(format!("{}: {list}", path.display()));
            }
        }
    }
    let text = bad.join("\n");
    assert!(text.is_empty(), "no --min-free-gb 0:\n{text}");
}

#[test]
fn each_file_of_the_task_starts_run_with_min_free_gb_0() {
    let dir = root().join("tests");
    for name in STARTS_RUN {
        let text = packed(&dir.join(name));
        let lists = run_lists(&text);
        assert!(!lists.is_empty(), "{name}: no list with run");
        let helper = helper_gives_off(&text);
        let all_off = lists.iter().all(|l| l.contains(OFF));
        assert!(helper || all_off, "{name}: {lists:?}");
    }
}

#[test]
fn the_tests_of_the_free_space_check_keep_their_own_limits() {
    let text = packed(&root().join("tests/disk_space.rs"));
    let kept = [
        r#"["--min-free-gb","4","run","atask"]"#,
        r#"["--min-free-gb","2","run","atask"]"#,
        r#"&free(3_000_000),&["run","atask"]"#,
        r#"&free(3_000_000),&["run","--next"]"#,
    ];
    for words in kept {
        assert!(text.contains(words), "disk_space.rs: no {words}");
    }
}
