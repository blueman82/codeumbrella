//! Tests of `codeumbrella queue` with terminal codes and control
//! characters in a task file and in its name. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::Path;
use std::process::Command;

/// Puts a task file into the queue of the project `dir`.
fn put(dir: &Path, name: &str, body: &str) {
    let queue = dir.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join(name), body).unwrap();
}

/// The standard output of `codeumbrella queue` in `dir`.
fn queue(dir: &Path) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.arg("queue").current_dir(dir);
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    let out = command.output().expect("start codeumbrella");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn queue_prints_no_terminal_code_of_the_purpose_line() {
    let dir = common::temp_folder("codes-purpose");
    put(&dir, "01-a.txt", "Purpose: a\u{1b}[2J\n");
    let want = "01-a.txt  Files: not given\n  Purpose: a\n";
    assert_eq!(queue(&dir), want);
}

#[test]
fn queue_prints_no_terminal_code_of_the_files_line() {
    let dir = common::temp_folder("codes-files");
    put(&dir, "01-a.txt", "Files: a.rs\u{1b}]0;t\u{7}, é.rs\n");
    assert_eq!(queue(&dir), "01-a.txt  Files: a.rs, é.rs\n");
}

#[test]
fn queue_prints_no_terminal_code_of_the_file_name() {
    let dir = common::temp_folder("codes-name");
    put(&dir, "01-a\u{1b}[2Jb.txt", "Files: a.rs\n");
    assert_eq!(queue(&dir), "01-ab.txt  Files: a.rs\n");
}

#[test]
fn queue_prints_a_space_for_each_other_control_character() {
    let dir = common::temp_folder("codes-space");
    let body = "Files: a\tb\u{7}c\nPurpose: x\u{202e}y\rz\n";
    put(&dir, "01-a\nb.txt", body);
    let want = "01-a b.txt  Files: a b c\n  Purpose: x y z\n";
    assert_eq!(queue(&dir), want);
}

/// A code with no end goes away up to the end of its own text only.
#[test]
fn a_code_with_no_end_does_not_hide_the_next_text() {
    let dir = common::temp_folder("codes-open");
    let body = "Files: a.rs\u{1b}]0;t\nPurpose: b\u{9d}0;t\n";
    put(&dir, "01-a\u{1b}]0;t", body);
    put(&dir, "02-b.txt", "Files: b.rs\n");
    let first = "01-a  Files: a.rs\n  Purpose: b\n";
    let want = format!("{first}02-b.txt  Files: b.rs\n");
    assert_eq!(queue(&dir), want);
}
