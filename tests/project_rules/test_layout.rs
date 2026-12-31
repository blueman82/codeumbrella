//! Tests of the layout of the folder `tests`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};

/// The areas that are not a file of `src/`.
const OTHER_AREAS: [&str; 9] = [
    "sheet",
    "roles",
    "skills",
    "scripts",
    "monitoring",
    "install",
    "fuzz",
    "project_rules",
    "temp_folders",
];

/// The folders of `tests` that hold no test target.
const NO_TARGET: [&str; 2] = ["common", "fuzz_crashes"];

/// The rules files of the folder `tests`. No other plain file is there.
const RULES_FILES: [&str; 2] = ["AGENTS.md", "CLAUDE.md"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The names in `dir`, with each one as a path.
fn entries(dir: &Path) -> Vec<(String, PathBuf)> {
    let list = fs::read_dir(dir).expect("read a folder");
    let mut found = Vec::new();
    for entry in list {
        let path = entry.expect("read a folder entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        found.push((name.into_owned(), path));
    }
    found
}

/// The names of the files of `src/` of the project folder `top`, with no
/// `.rs`.
fn src_areas(top: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for (name, _) in entries(&top.join("src")) {
        if let Some(stem) = name.strip_suffix(".rs") {
            found.push(stem.to_string());
        }
    }
    found
}

/// The faults of the folder `tests` of the project folder `top`, one line
/// for each fault.
///
/// A name with a dot first is a file or a folder of a tool, such as
/// `.claude`. Git does not track it, so it does not count.
fn area_faults(top: &Path) -> Vec<String> {
    let src = src_areas(top);
    let mut faults = Vec::new();
    for (name, path) in entries(&top.join("tests")) {
        let rules = RULES_FILES.contains(&name.as_str()) && path.is_file();
        if name.starts_with('.') || rules {
            continue;
        }
        if !path.is_dir() {
            faults.push(format!("tests/{name}: put it into an area folder"));
            continue;
        }
        if NO_TARGET.contains(&name.as_str()) {
            continue;
        }
        let known = src.contains(&name) || OTHER_AREAS.contains(&name.as_str());
        if !known {
            faults.push(format!("tests/{name}: no area of the code has this name"));
        }
        if !path.join("main.rs").is_file() {
            faults.push(format!("tests/{name}: no main.rs"));
        }
    }
    faults.sort();
    faults
}

/// A copy with the files of `src/` and each area of `tests` with its
/// `main.rs`. It has no plain file in `tests`.
fn small_copy(label: &str) -> common::TempDir {
    let copy = common::temp_folder(label);
    fs::create_dir_all(copy.join("src")).expect("make a folder");
    for (name, path) in entries(&root().join("src")) {
        if path.is_file() {
            fs::copy(&path, copy.join("src").join(&name)).expect("copy a file");
        }
    }
    for (name, path) in entries(&root().join("tests")) {
        if name.starts_with('.') || !path.is_dir() {
            continue;
        }
        let made = copy.join("tests").join(&name);
        fs::create_dir_all(&made).expect("make a folder");
        let main = path.join("main.rs");
        if main.is_file() {
            fs::copy(&main, made.join("main.rs")).expect("copy a file");
        }
    }
    copy
}

#[test]
fn each_folder_of_tests_is_an_area_of_the_code() {
    assert_eq!(area_faults(&root()), Vec::<String>::new());
}

/// A Claude worker can make an empty folder `tests/.claude/.cc-writes`.
/// The copy has that folder.
#[test]
fn the_area_check_skips_a_tool_folder_with_a_dot_in_a_copy() {
    let copy = small_copy("layout-dot");
    let tool = copy.join("tests/.claude/.cc-writes");
    fs::create_dir_all(&tool).expect("make a folder");
    assert!(tool.is_dir(), "{}", tool.display());
    assert_eq!(area_faults(copy.path()), Vec::<String>::new());
}

#[test]
fn the_area_check_accepts_only_the_two_rules_files_as_plain_files() {
    let copy = small_copy("layout-rules");
    let tests = copy.join("tests");
    for name in RULES_FILES {
        fs::write(tests.join(name), "a rule\n").expect("write a file");
    }
    assert_eq!(area_faults(copy.path()), Vec::<String>::new());
    for name in ["notes.md", "small.rs"] {
        fs::write(tests.join(name), "a text\n").expect("write a file");
    }
    let wanted = [
        "tests/notes.md: put it into an area folder",
        "tests/small.rs: put it into an area folder",
    ];
    assert_eq!(area_faults(copy.path()), wanted);
}

#[test]
fn the_area_check_refuses_a_folder_with_the_name_of_a_rules_file() {
    let copy = small_copy("layout-folder");
    let made = copy.join("tests/AGENTS.md");
    fs::create_dir_all(&made).expect("make a folder");
    let wanted = [
        "tests/AGENTS.md: no area of the code has this name",
        "tests/AGENTS.md: no main.rs",
    ];
    assert_eq!(area_faults(copy.path()), wanted);
}

#[test]
fn each_test_file_of_an_area_is_a_module_of_its_main() {
    for (area, path) in entries(&root().join("tests")) {
        let main = path.join("main.rs");
        let Ok(text) = fs::read_to_string(&main) else {
            continue;
        };
        for (name, _) in entries(&path) {
            let Some(stem) = name.strip_suffix(".rs") else {
                continue;
            };
            let line = format!("mod {stem};");
            let used = stem == "main" || text.lines().any(|l| l == line);
            assert!(used, "tests/{area}/main.rs: no line {line}");
        }
    }
}
