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

/// The check of the folders of `tests` of the project folder `top`.
///
/// A name with a dot first is a file or a folder of a tool, such as
/// `.claude`. Git does not track it, so it does not count.
fn check_areas(top: &Path) {
    let src = src_areas(top);
    for (name, path) in entries(&top.join("tests")) {
        if name.starts_with('.') {
            continue;
        }
        assert!(path.is_dir(), "tests/{name}: put it into an area folder");
        if NO_TARGET.contains(&name.as_str()) {
            continue;
        }
        let known = src.contains(&name) || OTHER_AREAS.contains(&name.as_str());
        assert!(known, "tests/{name}: no area of the code has this name");
        assert!(path.join("main.rs").is_file(), "tests/{name}: no main.rs");
    }
}

#[test]
fn each_folder_of_tests_is_an_area_of_the_code() {
    check_areas(&root());
}

/// A Claude worker can make an empty folder `tests/.claude/.cc-writes`.
/// The copy has the files of `src/` and each area of `tests` with its
/// `main.rs`. It also has that folder.
#[test]
fn the_area_check_skips_a_tool_folder_with_a_dot_in_a_copy() {
    let copy = common::temp_folder("layout-dot");
    fs::create_dir_all(copy.join("src")).expect("make a folder");
    for (name, path) in entries(&root().join("src")) {
        if path.is_file() {
            fs::copy(&path, copy.join("src").join(&name)).expect("copy a file");
        }
    }
    for (name, path) in entries(&root().join("tests")) {
        if name.starts_with('.') {
            continue;
        }
        let made = copy.join("tests").join(&name);
        fs::create_dir_all(&made).expect("make a folder");
        let main = path.join("main.rs");
        if main.is_file() {
            fs::copy(&main, made.join("main.rs")).expect("copy a file");
        }
    }
    let tool = copy.join("tests/.claude/.cc-writes");
    fs::create_dir_all(&tool).expect("make a folder");
    assert!(tool.is_dir(), "{}", tool.display());
    check_areas(copy.path());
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
