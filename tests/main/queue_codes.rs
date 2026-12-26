//! Tests of `codeumbrella queue` with terminal codes and control
//! characters in a task file and in its name. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

/// The queue folder of a project.
const QUEUE: &str = ".codeumbrella/queue";

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// A file name with a terminal code and a character for the direction.
const CODES: &str = "01-a\u{1b}[2Jb\u{202e}c.txt";

/// The path of that file, as an error text shows it.
const SHOWN: &str = ".codeumbrella/queue/01-ab c.txt";

/// A sheet with a person step first. A run of it waits immediately.
const SHEET: &str = r#"start: look
steps:
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

/// Puts a task file into the queue of the project `dir`.
fn put(dir: &Path, name: &str, body: &str) {
    let queue = dir.join(QUEUE);
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join(name), body).unwrap();
}

/// Starts the built command in `dir`, with a simulated `muninn`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.output().expect("start codeumbrella")
}

/// The standard output of `codeumbrella queue` in `dir`.
fn queue(dir: &Path) -> String {
    let out = cu(dir, &["queue"]);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A project after `init`, with an empty queue and the sheet that waits.
fn project(name: &str) -> common::TempDir {
    let dir = common::temp_folder(name);
    let out = cu(&dir, &["init"]);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    dir
}

/// Checks that a command gave an error with each of these words and with no
/// character that changes the terminal.
fn error_has(out: &Output, words: &[&str]) {
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{error:?}");
    for word in words {
        assert!(error.contains(*word), "{word}: {error:?}");
    }
    let odd = |c: char| c == '\u{1b}' || c == '\u{202e}';
    assert!(!error.contains(odd), "{error:?}");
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

/// A folder in the queue is not a task file.
#[test]
fn the_error_of_a_folder_has_no_terminal_code_of_its_name() {
    let dir = project("codes-folder");
    fs::create_dir_all(dir.join(QUEUE).join(CODES)).unwrap();
    let want = format!("{SHOWN} is not a plain file");
    for args in [&["queue"][..], &NEXT[..]] {
        error_has(&cu(&dir, args), &[want.as_str()]);
    }
}

/// The error keeps the cause of the bad read.
#[test]
fn the_error_of_a_bad_read_has_no_terminal_code_of_the_name() {
    let dir = project("codes-read");
    fs::write(dir.join(QUEUE).join(CODES), b"Files: \xff\n").unwrap();
    let want = format!("cannot read {SHOWN}");
    for args in [&["queue"][..], &NEXT[..]] {
        error_has(&cu(&dir, args), &[want.as_str(), "UTF-8"]);
    }
}

/// A queue folder with no write permission refuses the move of its file.
#[test]
fn the_error_of_a_bad_move_has_no_terminal_code_of_the_name() {
    let dir = project("codes-move");
    put(&dir, CODES, "A task\n");
    let folder = dir.join(QUEUE);
    let locked = fs::Permissions::from_mode(0o555);
    fs::set_permissions(&folder, locked).unwrap();
    let out = cu(&dir, &NEXT);
    // The end of the test removes the folder, so it gets its mode back.
    let usual = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&folder, usual).unwrap();
    let want = format!("cannot move {SHOWN}: ");
    error_has(&out, &[want.as_str()]);
    assert!(folder.join(CODES).exists(), "the task went away");
}

/// Only the error texts change the name. The read and the move use the path
/// of the file as it is.
#[test]
fn a_task_with_codes_in_its_name_moves_into_the_run() {
    let dir = project("codes-good");
    put(&dir, CODES, "A task\n");
    let out = cu(&dir, &NEXT);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    let file = dir.join(QUEUE).join(CODES);
    assert!(!file.exists(), "the task is in the queue");
    let runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    let tasks = runs.map(|run| run.unwrap().path().join("task.txt"));
    let tasks: Vec<_> = tasks.filter(|task| task.exists()).collect();
    assert_eq!(tasks.len(), 1, "{tasks:?}");
    assert_eq!(fs::read_to_string(&tasks[0]).unwrap(), "A task\n");
}
