//! Tests of `answer` and `resume` with an id that is not the id of a run.
//! They start the built command. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// The text of a file `command.lock` that no command made.
const TEXT: &str = "a file of the person\n";

/// The folder of the runs, from the project folder.
const RUNS: &str = ".codeumbrella/runs";

/// The built command in the project folder `dir`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    common::output(&mut command)
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The two commands with the run id `id`.
fn commands(id: &str) -> [Vec<&str>; 2] {
    [vec!["answer", id, "ask", "yes"], vec!["resume", id]]
}

/// The names in a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("read a folder") {
        let name = entry.expect("read an entry").file_name();
        found.push(name.to_string_lossy().into_owned());
    }
    found.sort();
    found
}

/// Gives `id` to the two commands. Each one gives the error, and the file
/// `command.lock` in `folder` stays as it is.
#[track_caller]
fn refuses(project: &Path, id: &str, folder: &Path) {
    let file = folder.join("command.lock");
    fs::write(&file, TEXT).expect("write command.lock");
    let before = names(folder);
    for args in commands(id) {
        let o = cu(project, &args);
        let text = all(&o);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {text}");
        let want = format!("Error: {id} is not a run id");
        assert!(text.contains(&want), "{args:?}: {text}");
        let found = fs::read_to_string(&file);
        let found = found.unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"));
        assert_eq!(found, TEXT, "{args:?}: {text}");
        assert_eq!(names(folder), before, "{args:?}: {text}");
    }
}

/// A temp folder with the folder `project` and a different folder `other`.
fn folders() -> common::TempDir {
    let top = common::temp_folder("wrong-run-id");
    let runs = top.join("project").join(RUNS);
    fs::create_dir_all(runs).expect("make the runs folder");
    fs::create_dir(top.join("other")).expect("make a folder");
    top
}

#[test]
fn a_path_to_a_different_folder_is_no_run_id_and_its_file_stays() {
    let top = folders();
    let (project, other) = (top.join("project"), top.join("other"));
    let full = other.display().to_string();
    refuses(&project, &full, &other);
    refuses(&project, "../../../other", &other);
}

#[test]
fn a_name_of_the_folder_itself_or_its_parent_is_no_run_id() {
    let top = folders();
    let project = top.join("project");
    refuses(&project, "..", &project.join(".codeumbrella"));
    refuses(&project, ".", &project.join(RUNS));
    refuses(&project, "", &project.join(RUNS));
}

#[test]
fn an_id_with_no_run_gives_an_error_that_tells_it() {
    let top = folders();
    let project = top.join("project");
    for args in commands("run-1") {
        let o = cu(&project, &args);
        let text = all(&o);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {text}");
        let want = "Error: there is no run run-1";
        assert!(text.contains(want), "{args:?}: {text}");
        assert!(!text.contains("cannot lock"), "{args:?}: {text}");
        let left = names(&project.join(RUNS));
        assert_eq!(left, Vec::<String>::new(), "{args:?}: {text}");
    }
}
