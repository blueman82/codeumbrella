//! Tests of the test files. Each list of words with `run` gives
//! `--min-free-gb 0` before `run`. So a full disk gives no bad test
//! result. These tests read the text of the test files.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::{Path, PathBuf};

/// The words that turn the free space check off, with no white space.
const OFF: &str = r#""--min-free-gb","0""#;

/// The word `run` as a string in a list of words.
const RUN: &str = r#""run""#;

/// The mark for `RUN` in a sample text of this file.
const MARK: &str = "@";

/// The one test file that keeps its own limits. It tests the limit.
const OWN: &str = "disk_space.rs";

/// The test files of the task that start the built command with `run`.
const STARTS_RUN: [&str; 18] = [
    "sheet/clean_up.rs",
    "sheet/copy_tests.rs",
    "fuzz/fuzz_plan.rs",
    "sheet/pr_text.rs",
    "sheet/learner.rs",
    "engine/run_total.rs",
    "sheet/lessons_keep.rs",
    "main/queue.rs",
    "main/kill_repair.rs",
    "main/run_id.rs",
    "main/run_tool.rs",
    "main/same_time.rs",
    "main/stop.rs",
    "engine/step_tools.rs",
    "sheet/walls.rs",
    "engine/small_repairs.rs",
    "engine/work_copy.rs",
    "sheet/ste_check.rs",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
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

/// The position of the `[` of the list around the position `at`. It gives
/// `None` if `at` is not directly in a list.
fn list_start(text: &str, at: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (i, c) in text[..at].char_indices().rev() {
        match c {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' if depth == 0 => return (c == '[').then_some(i),
            '(' | '[' | '{' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Each list of words in `text` with the word `run` in it. A list goes
/// from its `[` to the end of `run`. The text has no white space.
fn run_lists(text: &str) -> Vec<String> {
    let mut lists = Vec::new();
    for (at, _) in text.match_indices(RUN) {
        let end = at + RUN.len();
        let first = text[..at].ends_with(['[', ',']);
        let last = text[end..].starts_with([',', ']']);
        if !(first && last) {
            continue;
        }
        if let Some(start) = list_start(text, at) {
            lists.push(text[start..end].to_owned());
        }
    }
    lists
}

/// The lists of `text` that give `run` with no `OFF` before it.
fn bad_lists(text: &str) -> Vec<String> {
    let mut lists = run_lists(text);
    lists.retain(|list| !list.contains(OFF));
    lists
}

/// A sample text with no white space. Each `MARK` becomes the word `run`.
fn sample(text: &str) -> String {
    let text = text.replace(MARK, RUN);
    text.split_whitespace().collect()
}

#[test]
fn the_check_finds_run_next_with_the_limit_on() {
    let text = sample(r#"let out = cu(&dir, &[@, "--next"]);"#);
    assert_eq!(bad_lists(&text), [r#"["run""#], "{text}");
}

#[test]
fn the_check_finds_a_constant_with_the_limit_on() {
    let text = sample(r#"const RUN: [&str; 2] = [@, "a task"];"#);
    assert_eq!(bad_lists(&text), [r#"["run""#], "{text}");
    let next = sample(r#"const NEXT: [&str; 2] = [@, "--next"];"#);
    assert_eq!(bad_lists(&next), [r#"["run""#], "{next}");
}

#[test]
fn the_check_accepts_a_constant_with_the_limit_off() {
    let line = r#"const NEXT: [&str; 4] = ["--min-free-gb", "0", @, "--next"];"#;
    let text = sample(line);
    assert_eq!(bad_lists(&text), Vec::<String>::new(), "{text}");
    let tool = r#"spawn(&dir, &["--min-free-gb", "0", "--tool", "codex", @]);"#;
    let text = sample(tool);
    assert_eq!(bad_lists(&text), Vec::<String>::new(), "{text}");
}

#[test]
fn one_helper_line_does_not_hide_a_second_start() {
    let helper = r#"command.args(["--min-free-gb", "0"]).args(args);"#;
    let start = r#"let out = cu(&dir, &["--tool", "codex", @, "a task"]);"#;
    let text = sample(&format!("{helper}\n{start}"));
    let wanted = [r#"["--tool","codex","run""#];
    assert_eq!(bad_lists(&text), wanted, "{text}");
}

#[test]
fn the_check_finds_a_limit_that_is_not_0() {
    let text = sample(r#"let args = ["--min-free-gb", "4", @, "a task"];"#);
    let wanted = [r#"["--min-free-gb","4","run""#];
    assert_eq!(bad_lists(&text), wanted, "{text}");
}

#[test]
fn the_check_finds_the_words_after_run() {
    let text = sample(r#"let args = [@, "--min-free-gb", "0"];"#);
    assert_eq!(bad_lists(&text), [r#"["run""#], "{text}");
}

#[test]
fn the_check_reads_no_word_that_is_not_in_a_list() {
    let first = sample(r#"assert_eq!(args[0], @, "{args:?}");"#);
    assert_eq!(bad_lists(&first), Vec::<String>::new(), "{first}");
    let second = sample(r#"if item["name"] == @ { names.push(1); }"#);
    assert_eq!(bad_lists(&second), Vec::<String>::new(), "{second}");
}

#[test]
fn each_test_that_starts_run_gives_min_free_gb_0_first() {
    let mut bad = Vec::new();
    for path in rust_files(&root().join("tests")) {
        let name = path.file_name().unwrap().to_string_lossy();
        if name == OWN {
            continue;
        }
        for list in bad_lists(&packed(&path)) {
            bad.push(format!("{}: {list}", path.display()));
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "no --min-free-gb 0");
}

#[test]
fn each_file_of_the_task_starts_run_with_min_free_gb_0() {
    let dir = root().join("tests");
    for name in STARTS_RUN {
        let text = packed(&dir.join(name));
        let lists = run_lists(&text);
        assert!(!lists.is_empty(), "{name}: no list with run");
        let bad = bad_lists(&text);
        assert_eq!(bad, Vec::<String>::new(), "{name}");
    }
}

#[test]
fn the_tests_of_the_free_space_check_keep_their_own_limits() {
    let text = packed(&root().join("tests/main/disk_space.rs"));
    let kept = [
        r#"["--min-free-gb","4",@,"atask"]"#,
        r#"["--min-free-gb","2",@,"atask"]"#,
        r#"&free(3_000_000),&[@,"atask"]"#,
        r#"&free(3_000_000),&[@,"--next"]"#,
    ];
    for words in kept {
        let words = words.replace(MARK, RUN);
        assert!(text.contains(&words), "disk_space.rs: no {words}");
    }
}
