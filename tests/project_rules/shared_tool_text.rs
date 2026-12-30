//! Tests of the shared files of the simulated commands. A shared file with a
//! changed text must not come into a test. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Barrier, Mutex};
use std::{fs, thread};

/// The text of the simulated command.
const RIGHT: &str = "#!/bin/sh\necho right\n";

/// The bytes that replace this text: none, a part of it, a text with the same
/// length, a longer text and bytes that are not UTF-8.
const CHANGED: [&[u8]; 5] = [
    b"",
    b"#!/bin/sh\necho right",
    b"#!/bin/sh\necho other\n",
    b"#!/bin/sh\necho right\necho more\n",
    b"#!/bin/sh\necho \xff\xfe\n",
];

/// The threads that find one changed file at the same time.
const THREADS: usize = 8;

/// The count of the tries with these threads. One try can miss a second write.
const TRIES: usize = 20;

/// Makes the command in the new folder `top/name`. Gives the path of its link.
fn make(top: &Path, name: &str) -> PathBuf {
    let bin = top.join(name);
    fs::create_dir(&bin).expect("make a folder");
    common::tool_in(&top.join("shared"), &bin, "gh", RIGHT)
}

/// Sets the mode of the shared file behind a link. Gives its full path.
fn set_mode(tool: &Path, mode: u32) -> PathBuf {
    let file = fs::canonicalize(tool).expect("the full path");
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(&file, mode).expect("chmod");
    file
}

/// Checks the text, the rights and the start of a command.
fn check(tool: &Path, what: &str) {
    let found = fs::read(tool).expect(what);
    assert_eq!(found, RIGHT.as_bytes(), "{what}");
    let data = fs::metadata(tool).expect(what);
    let mode = data.permissions().mode();
    assert_eq!(mode & 0o222, 0, "{what}: a test can change it: {mode:o}");
    let out = common::output(&mut Command::new(tool));
    assert!(out.status.success(), "{what}: {out:?}");
    assert_eq!(out.stdout, b"right\n", "{what}");
}

#[test]
fn a_changed_shared_file_does_not_come_into_the_next_test() {
    for new in CHANGED {
        let top = common::temp_folder("tool-text");
        let first = make(&top, "first");
        let file = set_mode(&first, 0o755);
        fs::write(&file, new).expect("change the shared file");
        let what = String::from_utf8_lossy(new);
        check(&make(&top, "second"), &format!("after {what:?}"));
    }
}

/// The test cannot compare the text of such a file, so it is as a changed one.
#[test]
fn a_shared_file_that_nobody_can_read_does_not_come_into_the_next_test() {
    let top = common::temp_folder("tool-closed");
    let first = make(&top, "first");
    set_mode(&first, 0o000);
    check(&make(&top, "second"), "after a file with no rights");
}

/// Only the first thread writes the file, because `tool_in` compares it under
/// its lock. A second write gives the file a new number.
#[test]
fn a_changed_file_that_many_tests_find_is_written_one_time() {
    for n in 0..TRIES {
        let top = common::temp_folder("tool-lock");
        let file = set_mode(&make(&top, "first"), 0o755);
        fs::write(&file, CHANGED[2]).expect("change the shared file");
        let start = Barrier::new(THREADS);
        let found = Mutex::new(Vec::new());
        thread::scope(|scope| {
            for one in 0..THREADS {
                let (top, start, found) = (&top, &start, &found);
                scope.spawn(move || {
                    start.wait();
                    let tool = make(top, &format!("bin-{one}"));
                    let text = fs::read(&tool).expect("read the command");
                    assert_eq!(text, RIGHT.as_bytes(), "a changed text");
                    let data = fs::metadata(&tool).expect("read its number");
                    found.lock().expect("the numbers").push(data.ino());
                });
            }
        });
        let found = found.into_inner().expect("the numbers");
        let same = found.iter().all(|number| *number == found[0]);
        assert!(same, "try {n}: more than one write: {found:?}");
    }
}
