//! Tests of the helper `lock_number`. A file `lock` with no number stops a
//! test, so a later check of that number cannot look good. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::lock_number;

use std::fs;

/// A new folder with the text `text` in its file `lock`.
fn with_lock(text: &str) -> common::TempDir {
    let dir = common::temp_folder("lock-number");
    fs::write(dir.join("lock"), text).expect("write the file lock");
    dir
}

#[test]
fn the_number_is_the_first_line_of_the_file() {
    let dir = with_lock("4321\nFri Jan  1 10:00:00 2027\n");
    assert_eq!(lock_number(&dir), "4321");
}

#[test]
#[should_panic(expected = "/lock: No such file")]
fn a_missing_file_stops_the_test() {
    let dir = common::temp_folder("lock-number");
    lock_number(&dir);
}

#[test]
#[should_panic(expected = "no number in ")]
fn an_empty_file_stops_the_test() {
    let dir = with_lock("");
    lock_number(&dir);
}

#[test]
#[should_panic(expected = "no number in ")]
fn an_empty_first_line_stops_the_test() {
    let dir = with_lock("\n4321\n");
    lock_number(&dir);
}
