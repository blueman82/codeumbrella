//! Tests of the layout of the folder `tests`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::{Path, PathBuf};

/// The areas that are not a file of `src/`.
const OTHER_AREAS: [&str; 8] = [
    "sheet",
    "roles",
    "skills",
    "scripts",
    "monitoring",
    "install",
    "fuzz",
    "project_rules",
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

/// The names of the files of `src/`, with no `.rs`.
fn src_areas() -> Vec<String> {
    let mut found = Vec::new();
    for (name, _) in entries(&root().join("src")) {
        if let Some(stem) = name.strip_suffix(".rs") {
            found.push(stem.to_string());
        }
    }
    found
}

#[test]
fn each_folder_of_tests_is_an_area_of_the_code() {
    let src = src_areas();
    for (name, path) in entries(&root().join("tests")) {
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
