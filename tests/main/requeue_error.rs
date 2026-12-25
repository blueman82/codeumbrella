//! Tests of the error text of `codeumbrella requeue` when it cannot make
//! the file `lock`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::log::print_line;
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The id of the run.
const ID: &str = "run-1";

/// The path of the file `lock` from the project folder.
const LOCK: &str = ".codeumbrella/runs/run-1/lock";

/// The text for a run that has the file `lock`.
const HAS_LOCK: &str = "the run run-1 has a file lock. Run `codeumbrella status run-1` first.";

/// Words that say that a different command works on the run, or that the
/// file `lock` is there.
const NOT_THE_CAUSE: [&str; 4] = [
    "has a file lock",
    "another command",
    "a different command",
    "codeumbrella status",
];

/// Makes the folder of the runs. Gives the path of the run `ID` in it.
fn run_path(dir: &Path) -> PathBuf {
    let runs = dir.join(".codeumbrella/runs");
    fs::create_dir_all(&runs).unwrap();
    runs.join(ID)
}

fn set_mode(path: &Path, mode: u32) {
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, mode).unwrap();
}

/// The error text of `codeumbrella requeue run-1` in `dir`. The command
/// must give an error and print nothing on its standard output.
fn requeue(dir: &Path) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["requeue", ID]).current_dir(dir);
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    let out = command.output().expect("start codeumbrella");
    let error = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(!out.status.success(), "no error: {error}");
    let printed = String::from_utf8_lossy(&out.stdout);
    assert_eq!(printed, "", "{error}");
    error
}

/// Checks that one line of `error` has the path of `lock` and then `cause`.
/// No line gives the cause of a different error.
fn gives_the_cause(error: &str, cause: &str) {
    let mut lines = error.lines();
    let good = lines.any(|line| {
        let after = line.split_once(LOCK);
        after.is_some_and(|(_, rest)| rest.contains(cause))
    });
    assert!(good, "no line with {LOCK} and {cause:?}: {error}");
    for words in NOT_THE_CAUSE {
        assert!(!error.contains(words), "{words:?}: {error}");
    }
}

/// A user that can write each file, such as root, gets no permission
/// error. Then this test prints one line and ends good. The two other
/// tests of this file work for each user.
#[test]
fn a_permission_error_gives_the_path_and_the_cause() {
    let dir = common::temp_folder("requeue-permission");
    let run = run_path(&dir);
    fs::create_dir(&run).unwrap();
    set_mode(&run, 0o555);
    if fs::write(run.join("probe"), "x").is_ok() {
        set_mode(&run, 0o755);
        let line = "skipped: this user can write into each folder";
        print_line(&mut io::stderr(), line).ok();
        return;
    }
    let error = requeue(&dir);
    // The guard can then remove the folder, also after a bad result.
    set_mode(&run, 0o755);
    gives_the_cause(&error, "Permission denied");
    assert!(!run.join("lock").exists(), "{error}");
}

/// The run is a file, not a folder. Then root gets an error too.
#[test]
fn a_run_that_is_a_file_gives_the_path_and_the_cause() {
    let dir = common::temp_folder("requeue-file");
    let run = run_path(&dir);
    fs::write(&run, "x").unwrap();
    gives_the_cause(&requeue(&dir), "Not a directory");
    // With a run folder and the file `lock`, the text of today stays.
    fs::remove_file(&run).unwrap();
    fs::create_dir(&run).unwrap();
    fs::write(run.join("lock"), "1").unwrap();
    let error = requeue(&dir);
    assert!(error.contains(HAS_LOCK), "{error}");
    let kept = fs::read_to_string(run.join("lock")).unwrap();
    assert_eq!(kept, "1", "{error}");
}

/// The run is a link to a folder that is not there.
#[test]
fn a_run_with_no_folder_gives_the_path_and_the_cause() {
    let dir = common::temp_folder("requeue-link");
    let run = run_path(&dir);
    symlink(dir.join("not-there"), &run).unwrap();
    gives_the_cause(&requeue(&dir), "No such file or directory");
}
