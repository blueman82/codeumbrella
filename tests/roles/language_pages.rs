//! Tests of the seven standards pages: their files, their count of lines,
//! and their copy by `init`. No worker is started.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const PAGES: [(&str, &[&str]); 7] = [
    ("python", &["PEP 8", "PEP 20", "PEP 257"]),
    ("go", &["Effective Go", "Code Review Comments"]),
    ("javascript", &["MDN", "Google JavaScript Style Guide"]),
    (
        "typescript",
        &["TypeScript Handbook", "Google TypeScript Style Guide"],
    ),
    ("java", &["Google Java Style Guide", "Effective Java"]),
    ("rust", &["Rust API Guidelines", "Rust Style Guide"]),
    ("general", &["KISS"]),
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn folder() -> common::TempDir {
    common::temp_folder("lang")
}

fn cu(dir: &Path, args: &[&str]) -> bool {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start codeumbrella")
        .status
        .success()
}

#[test]
fn each_page_is_there_with_300_lines_at_the_maximum() {
    for (name, _) in PAGES {
        let rel = format!("roles/languages/{name}.md");
        let page = text(&rel);
        assert!(page.lines().count() <= 300, "{rel} has too many lines");
        assert!(page.lines().count() >= 8, "{rel} is too short");
    }
}

#[test]
fn the_folder_of_the_pages_has_the_seven_files_and_no_other() {
    let dir = root().join("roles/languages");
    let entries = fs::read_dir(dir).unwrap();
    let mut found: Vec<String> = entries
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n != ".DS_Store" && n != ".claude")
        .collect();
    found.sort();
    let mut seven: Vec<String> = PAGES.iter().map(|(n, _)| format!("{n}.md")).collect();
    seven.sort();
    assert_eq!(found, seven);
}

#[test]
fn init_puts_the_seven_pages_into_a_new_project() {
    let dir = folder();
    assert!(cu(&dir, &["init"]));
    for (name, _) in PAGES {
        let rel = format!("roles/languages/{name}.md");
        let written = dir.join(".codeumbrella").join(&rel);
        let copy = fs::read_to_string(&written);
        let copy = copy.unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(copy, text(&rel), "{rel}");
    }
}

#[test]
fn init_update_replaces_a_changed_page_and_keeps_a_before_copy() {
    let dir = folder();
    assert!(cu(&dir, &["init"]));
    fs::remove_dir_all(dir.join(".codeumbrella/defaults")).unwrap();
    let page = dir.join(".codeumbrella/roles/languages/go.md");
    fs::write(&page, "changed by a person\n").unwrap();
    assert!(cu(&dir, &["init", "--update"]));
    assert_eq!(
        fs::read_to_string(&page).unwrap(),
        text("roles/languages/go.md")
    );
    let before = dir.join(".codeumbrella/roles/languages/go.md.before");
    let kept = fs::read_to_string(before).unwrap();
    assert_eq!(kept, "changed by a person\n");
}
