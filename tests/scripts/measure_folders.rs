//! Tests of the scratch folder of `scripts/measure-rules` after an error.
//! They also test the line about a result line that is not complete.
//! `codeumbrella` and `sandbox-exec` are simulated, and git is real. No worker,
//! no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::json;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// The simulated `codeumbrella`. The file `mode` tells what it does.
const FACTORY: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
mode=$(cat "$top/mode")
runs=.codeumbrella/runs
# Makes two folders with no write right. Each one holds a folder with a file.
# The script can remove only the two files.
lock() {
  for name in kept-1 kept-2; do
    mkdir -p "../$name/open"
    echo text > "../$name/open/file"
    chmod 555 "../$name"
  done
}
case $1 in
  init)
    pwd -P > "$top/project-path"
    mkdir -p .codeumbrella/roles
    [ "$mode" = lock-init ] || exit 0
    lock
    exit 1 ;;
  stop) exit ;;
esac
case $mode in
  none) exit ;;
  empty) mkdir "$runs"; exit ;;
  other) mkdir "$runs"; echo text > "$runs/a-file"; exit ;;
  file) echo text > "$runs"; exit ;;
esac
mkdir -p "$runs/run-1"
echo work > "$runs/run-1/work"
case $mode in
  closed) chmod 000 "$runs"; exit ;;
  closed-top) chmod 000 .codeumbrella; exit ;;
  wait) chmod 000 "$runs"; kill -TERM "$PPID"; exec sleep 100 ;;
esac
git init --quiet "$runs/run-1/clean"
git -C "$runs/run-1/clean" fetch --quiet "$PWD" master:codeumbrella/run-1
echo '{"status": "Done", "total": {"dollars": 1, "no_cost": 0, "workers": 1, "seconds": 1}}' > "$runs/run-1/state.json"
lock
"#;

/// The simulated `sandbox-exec`, which starts the command with no sandbox.
const BOX: &str = r#"#!/bin/sh
while [ "$1" = -D ] || [ "$1" = -p ]; do shift 2; done
exec "$@"
"#;

/// The sheet of the person, with only the lines that the script reads.
const SHEET: &str = "macos_checks_let_worker_code_read_tokens: true
steps:
  look_at_tests:
  no_locked_files:
";

/// The settings of the checker, with one secret path.
const ROLE: &str = r#"{"sandbox": {"filesystem": {"denyRead": ["~/.ssh"]}}}"#;

/// The folder of the factory in a project.
const DATA: &str = ".codeumbrella";

/// The folder of the runs in a project.
const RUNS: &str = ".codeumbrella/runs";

/// The start of the line about a scratch folder that stays by an error.
const STAYS: &str = "Cannot remove the scratch folder: ";

/// The project of the person, with one task and the simulated commands.
struct Place {
    top: common::TempDir,
}

impl Drop for Place {
    /// Opens the folders that the simulated `codeumbrella` locked. Then the
    /// guard of the test folder can remove them.
    fn drop(&mut self) {
        let Ok(path) = fs::read_to_string(self.top.join("project-path")) else {
            return;
        };
        let project = Path::new(path.trim());
        let scratch = project.parent().unwrap_or(project);
        // `DATA` comes first, because it holds `RUNS`.
        let locked = [
            project.join(DATA),
            project.join(RUNS),
            scratch.join("kept-1"),
            scratch.join("kept-2"),
        ];
        for folder in locked {
            // Most tests lock only some of them.
            open(&folder).ok();
        }
    }
}

impl Place {
    /// Makes the project. `mode` tells the simulated `codeumbrella` its work.
    fn new(mode: &str) -> Self {
        let top = common::temp_folder("measure-folders");
        let own = top.join("project/.codeumbrella");
        let task = top.join("measure-tasks/one");
        let tools = top.join("bin");
        for folder in [&own.join("roles"), &task.join("project"), &tools] {
            fs::create_dir_all(folder).unwrap();
        }
        for name in ["home", "temp"] {
            fs::create_dir(top.join(name)).unwrap();
        }
        let files = [
            (own.join("graph.yaml"), SHEET),
            (own.join("roles/checker.claude.json"), ROLE),
            (task.join("task.txt"), "Write a text.\n"),
            (task.join("check"), "exit 0\n"),
            (task.join("project/start.txt"), "start\n"),
            (top.join("mode"), mode),
        ];
        for (path, text) in files {
            fs::write(path, text).unwrap();
        }
        common::put_tool(&tools, "codeumbrella", FACTORY);
        let sandbox = common::put_tool(&tools, "sandbox-exec", BOX);
        // No sandbox can start in a sandbox, so the copy starts `BOX`.
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let script = top.join("measure-rules");
        fs::copy(root.join("scripts/measure-rules"), &script).unwrap();
        let text = fs::read_to_string(&script).unwrap();
        let sandbox = sandbox.display().to_string();
        let text = text.replace("/usr/bin/sandbox-exec", &sandbox);
        fs::write(&script, text).unwrap();
        Self { top }
    }

    /// Starts the script in the project.
    fn start(&self, args: &[&str]) -> Output {
        let path = std::env::var("PATH").unwrap();
        let path = format!("{}:{path}", self.top.join("bin").display());
        let mut command = Command::new(self.top.join("measure-rules"));
        command.args(args).current_dir(self.top.join("project"));
        command.env("PATH", path);
        command.env("HOME", self.top.join("home"));
        command.env("TMPDIR", self.top.join("temp"));
        common::output(&mut command)
    }

    /// The scratch project, as the simulated `codeumbrella` saw it.
    fn project(&self) -> PathBuf {
        let path = fs::read_to_string(self.top.join("project-path"));
        PathBuf::from(path.expect("`init` did not start").trim())
    }

    /// The count of the scratch folders that stay.
    fn kept(&self) -> usize {
        let folder = self.top.join("home/.cache/codeumbrella/measure");
        fs::read_dir(folder).unwrap().count()
    }

    /// Writes the result file `name`.
    fn result(&self, name: &str, text: &str) {
        let folder = self.top.join("project/.codeumbrella/measures");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(format!("{name}.jsonl")), text).unwrap();
    }
}

/// Gives the owner all rights for a folder.
fn open(folder: &Path) -> io::Result<()> {
    fs::set_permissions(folder, fs::Permissions::from_mode(0o755))
}

/// The output and the error output of a command.
fn shown(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Counts the lines of `text` that are equal to `line`.
fn count(text: &str, line: &str) -> usize {
    text.lines().filter(|l| *l == line).count()
}

/// Each path in `top` and in its folders, sorted.
fn paths_in(top: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![top.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let name = path.strip_prefix(top).unwrap();
            found.push(name.display().to_string());
            if path.is_dir() && !path.is_symlink() {
                todo.push(path);
            }
        }
    }
    found.sort();
    found
}

/// One complete line of a result file.
fn row() -> String {
    let line = json!({
        "task": "one", "sum": "1", "result": "good", "status": "Done",
        "cause": "", "dollars": 1.0, "no_cost": 0, "worker_seconds": 5.0,
        "seconds": 60.0, "workers": 3, "started": "2026-01-02T03:04:05Z"
    });
    line.to_string()
}

/// The output line about a last line of the result `name` that is not
/// complete.
fn notice(name: &str, line: u32) -> String {
    let path = format!(".codeumbrella/measures/{name}.jsonl");
    format!("{path}: line {line} is not complete, so it does not count.")
}

// ---------------------------------------------------------------------
// The scratch folder after an error
// ---------------------------------------------------------------------

/// A folder with no read right can hold a run. If `.codeumbrella` is closed,
/// `os.path.exists` tells that `runs` is not there, but a run can be there. A
/// file at the position of the folder gives a read error too.
#[test]
fn a_run_list_that_the_command_cannot_read_keeps_the_scratch_folder() {
    for mode in ["closed", "closed-top", "file"] {
        let place = Place::new(mode);
        let out = place.start(&["base"]);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{mode}: {text}");
        let project = place.project();
        let start = project.join("start.txt");
        assert!(start.is_file(), "{mode}: the files are gone: {text}");
        let path = format!("Scratch project: {}", project.display());
        assert_eq!(count(&text, &path), 1, "{mode}: {text}");
        assert!(!text.contains(STAYS), "{mode}: {text}");
        // The first error stays the error of the command.
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains("made no notebook"), "{mode}: {error}");
        assert!(!error.contains("Traceback"), "{mode}: {error}");
        if mode != "file" {
            let runs = project.join(RUNS);
            open(&project.join(DATA)).unwrap();
            open(&runs).unwrap();
            let work = runs.join("run-1/work");
            assert!(work.is_file(), "{mode}: {text}");
        }
    }
}

/// The folder `runs` is not there, it is empty, or it has only a file.
#[test]
fn a_run_list_with_no_run_does_not_keep_the_scratch_folder() {
    for mode in ["none", "empty", "other"] {
        let place = Place::new(mode);
        let out = place.start(&["base"]);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{mode}: {text}");
        assert!(text.contains("made no notebook"), "{mode}: {text}");
        assert!(!text.contains("Scratch project:"), "{mode}: {text}");
        assert_eq!(place.kept(), 0, "{mode}: {text}");
    }
}

/// The script waits 60 seconds for a run that does not stop. A read error
/// must not start that wait, and it must not let the run continue.
#[test]
fn a_signal_with_a_run_list_that_is_closed_stops_the_run_at_once() {
    let place = Place::new("wait");
    let begin = Instant::now();
    let out = place.start(&["base"]);
    let text = shown(&out);
    assert!(begin.elapsed() < Duration::from_secs(30), "{text}");
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("stopped by a signal"), "{text}");
    let project = place.project();
    assert!(project.join("start.txt").is_file(), "{text}");
    let path = format!("Scratch project: {}", project.display());
    assert_eq!(count(&text, &path), 1, "{text}");
}

/// Checks that only the locked folders stay. A removal that stops at its
/// first error keeps the file in one of them. The path shows one time.
fn only_the_locked_folders_stay(place: &Place, text: &str) {
    let project = place.project();
    let scratch = project.parent().unwrap();
    let wanted = ["kept-1", "kept-1/open", "kept-2", "kept-2/open"];
    assert_eq!(paths_in(scratch), wanted, "{text}");
    let path = format!("{STAYS}{}", scratch.display());
    assert_eq!(count(text, &path), 1, "{text}");
    assert_eq!(text.matches(STAYS).count(), 1, "{text}");
}

#[test]
fn a_locked_folder_of_a_good_task_keeps_no_other_file() {
    let place = Place::new("lock-run");
    let out = place.start(&["base"]);
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("one: good, 1.00 dollars, "), "{text}");
    only_the_locked_folders_stay(&place, &text);
}

#[test]
fn a_locked_folder_after_an_error_keeps_no_other_file() {
    let place = Place::new("lock-init");
    let out = place.start(&["base"]);
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("`codeumbrella init` failed"), "{error}");
    only_the_locked_folders_stay(&place, &text);
}

// ---------------------------------------------------------------------
// The line about a result line that is not complete
// ---------------------------------------------------------------------

#[test]
fn a_compare_of_one_name_with_itself_tells_one_time_about_a_part_of_a_line() {
    let place = Place::new("none");
    let line = row();
    place.result("base", &format!("{line}\n{}", &line[..20]));
    let out = place.start(&["--compare", "base", "base"]);
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let report = "Result of base
one: good, 1.00 dollars, 1.0 minutes
Total: 1 of 1 good, 1.00 dollars, 1.0 minutes
Compared with base, equal tasks: 1
Good: 1 before, 1 now, change +0
Dollars: 1.00 before, 1.00 now, change +0.00
Minutes: 1.0 before, 1.0 now, change +0.0
";
    let wanted = format!("{}\n{report}", notice("base", 2));
    assert_eq!(String::from_utf8_lossy(&out.stdout), wanted);
}

#[test]
fn a_compare_of_only_a_part_of_a_line_with_itself_tells_it_one_time() {
    let place = Place::new("none");
    place.result("part", &row()[..20]);
    let out = place.start(&["--compare", "part", "part"]);
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    let wanted = format!("{}\n", notice("part", 1));
    assert_eq!(String::from_utf8_lossy(&out.stdout), wanted);
    let error = String::from_utf8_lossy(&out.stderr);
    let words = "part.jsonl has no complete line";
    assert!(error.contains(words), "{error}");
}

#[test]
fn a_compare_of_two_names_tells_about_each_file() {
    let place = Place::new("none");
    let line = row();
    let text = format!("{line}\n{}", &line[..20]);
    for name in ["base", "new"] {
        place.result(name, &text);
    }
    let out = place.start(&["--compare", "base", "new"]);
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for name in ["base", "new"] {
        assert_eq!(count(&text, &notice(name, 2)), 1, "{text}");
    }
}
