//! Each public item in the folder `tests` has a `///` description. Clippy
//! does not find such an item in a test target. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::{Path, PathBuf};

/// The starts of a line that makes a public item.
const ITEMS: [&str; 7] = [
    "pub fn ",
    "pub struct ",
    "pub enum ",
    "pub const ",
    "pub static ",
    "pub trait ",
    "pub type ",
];

/// The numbers of the lines that make a public item with no description.
fn bare_items(text: &str) -> Vec<usize> {
    let mut found = Vec::new();
    let mut described = false;
    let mut in_attribute = false;
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if in_attribute || line.starts_with("#[") {
            in_attribute = !line.ends_with(']');
            continue;
        }
        if !described && ITEMS.iter().any(|item| line.starts_with(item)) {
            found.push(index + 1);
        }
        described = line.starts_with("///");
    }
    found
}

/// The Rust files in `dir` and in its folders.
fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let list = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in list {
        let path = entry
            .unwrap_or_else(|e| panic!("read an entry of {}: {e}", dir.display()))
            .path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|end| end == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn the_check_finds_only_an_item_with_no_description() {
    let good = "/// A thing.\n#[derive(\n    Clone,\n)]\npub struct A;\n";
    assert_eq!(bare_items(good), Vec::<usize>::new());
    let bad = "/// A thing.\npub struct A;\n\npub struct B;\n#[must_use]\npub fn c() {}\n";
    assert_eq!(bare_items(bad), vec![4, 6]);
}

#[test]
fn each_public_item_of_the_tests_has_a_description() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"),
        &mut files,
    );
    let mut bad = Vec::new();
    for file in files {
        let text =
            fs::read_to_string(&file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
        for line in bare_items(&text) {
            bad.push(format!("{}:{line}", file.display()));
        }
    }
    assert!(bad.is_empty(), "public items with no `///` line: {bad:#?}");
}
