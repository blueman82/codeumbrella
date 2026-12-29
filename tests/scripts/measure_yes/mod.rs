//! Tests of the points that the person added to `scripts/measure-rules` with
//! the yes for the tests. `codeumbrella` and `sandbox-exec` are simulated, and
//! git is real. No worker, no network.

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::{Duration, Instant};

/// A simulated `codeumbrella`. The file `run` tells what a run does.
const FACTORY: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
case $1 in
  init) mkdir -p .codeumbrella/roles; exit ;;
  stop) exit ;;
esac
echo 'a worker step'
echo 'a worker fault' >&2
# A signal with no run folder.
if [ "$(cat "$top/run")" = wait ]; then kill -TERM "$PPID"; exec sleep 100; fi
r=.codeumbrella/runs/run-1
mkdir -p "$r"
git init --quiet "$r/clean"
git -C "$r/clean" fetch --quiet "$PWD" master:codeumbrella/run-1
echo '{"status": "Done", "total": {"dollars": 1, "no_cost": 0, "workers": 1, "seconds": 1}}' > "$r/state.json"
"#;

/// A simulated `sandbox-exec`, which starts the command with no sandbox.
const BOX: &str = r#"#!/bin/sh
while [ "$1" = -D ] || [ "$1" = -p ]; do shift 2; done
exec "$@"
"#;

/// Git, with a record of each call.
const GIT: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
echo "$*" >> "$top/git.calls"
exec "$(cat "$top/git.real")" "$@"
"#;

/// A folder with the script, one task and the project of a person.
fn place(run: &str, check: &str) -> common::TempDir {
    let top = common::temp_folder("measure-yes");
    let own = "project/.codeumbrella";
    let task = "measure-tasks/one";
    for folder in ["bin", "home", "temp", &format!("{task}/project")] {
        fs::create_dir_all(top.join(folder)).unwrap();
    }
    fs::create_dir_all(top.join(own).join("roles")).unwrap();
    let sheet = "macos_checks_let_worker_code_read_tokens: true\nsteps:\n  \
                 look_at_tests:\n  no_locked_files:\n";
    let role = r#"{"sandbox": {"filesystem": {"denyRead": ["~/.ssh"]}}}"#;
    let real = common::output(Command::new("sh").args(["-c", "command -v git"]));
    let real = String::from_utf8(real.stdout).unwrap();
    let files = [
        (format!("{own}/graph.yaml"), sheet),
        (format!("{own}/roles/checker.claude.json"), role),
        (format!("{task}/task.txt"), "Do it.\n"),
        (format!("{task}/check"), check),
        ("git.real".to_owned(), real.trim()),
        ("run".to_owned(), run),
    ];
    for (name, text) in files {
        fs::write(top.join(name), text).unwrap();
    }
    let script = root().join("scripts/measure-rules");
    fs::copy(script, top.join("measure-rules")).unwrap();
    let tools = [
        ("codeumbrella", FACTORY),
        ("sandbox-exec", BOX),
        ("git", GIT),
    ];
    for (name, text) in tools {
        common::put_tool(&top.join("bin"), name, text);
    }
    top
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn start(top: &Path, args: &[&str]) -> Output {
    let path = std::env::var("PATH").unwrap();
    let mut command = Command::new(top.join("measure-rules"));
    command.args(args).current_dir(top.join("project"));
    command.env("PATH", format!("{}:{path}", top.join("bin").display()));
    command.env("HOME", top.join("home"));
    command.env("TMPDIR", top.join("temp"));
    common::output(&mut command)
}

#[test]
fn a_stopped_task_does_not_count_in_dollars_and_minutes() {
    let top = place("done", "");
    let folder = top.join("project/.codeumbrella/measures");
    fs::create_dir_all(&folder).unwrap();
    let line = |task: &str, result: &str, dollars: u32| {
        format!(
            r#"{{"task": "{task}", "sum": "1", "result": "{result}", "status": "s", "cause": "", "dollars": {dollars}, "no_cost": 0, "worker_seconds": 1, "seconds": 60, "workers": 1, "started": "2026-01-02T03:04:05Z"}}"#
        ) + "\n"
    };
    let old = line("a", "good", 2) + &line("b", "stopped", 9) + &line("c", "bad", 3);
    let new = line("a", "bad", 4) + &line("b", "good", 8) + &line("c", "stopped", 1);
    fs::write(folder.join("old.jsonl"), old).unwrap();
    fs::write(folder.join("new.jsonl"), new).unwrap();
    let out = start(&top, &["--compare", "old", "new"]);
    let text = String::from_utf8(out.stdout).unwrap();
    let wanted = "Compared with old, equal tasks: 3
Good: 1 before, 1 now, change +0
Equal tasks stopped, not in Dollars and Minutes: 2
Dollars: 2.00 before, 4.00 now, change +2.00
Minutes: 1.0 before, 1.0 now, change +0.0
";
    assert!(text.ends_with(wanted), "{text}");
}

#[test]
fn a_run_writes_to_the_output_of_the_command_and_git_signs_nothing() {
    let top = place(
        "done",
        "[ \"$HOME\" = \"$(cd ../../../../../home && pwd)\" ]\n",
    );
    let out = start(&top, &["base"]);
    let text = String::from_utf8_lossy(&out.stdout);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(text.contains("a worker step"), "{text}{error}");
    assert!(error.contains("a worker fault"), "{text}{error}");
    let calls = fs::read_to_string(top.join("git.calls")).unwrap();
    let own = calls.lines().filter(|l| l.contains("--no-replace-objects"));
    let own: Vec<_> = own.collect();
    assert!(!own.is_empty(), "{calls}");
    let settings = [
        "core.hooksPath=/dev/null",
        "core.fsmonitor=false",
        "commit.gpgSign=false",
    ];
    for call in own {
        assert!(settings.iter().all(|s| call.contains(s)), "{call}");
    }
}

#[test]
fn a_signal_with_no_run_folder_stops_the_run_at_once() {
    let top = place("wait", "");
    let begin = Instant::now();
    let out = start(&top, &["base"]);
    assert_eq!(out.status.code(), Some(1));
    // The script waits 60 seconds for a run that does not stop.
    assert!(begin.elapsed() < Duration::from_secs(30));
}

#[test]
fn a_signal_stops_the_hidden_check_and_its_child_commands() {
    // The parent of the check is the script.
    let check = "(sleep 2; echo late > \"$TMPDIR/late\") &\nkill -TERM \"$PPID\"\nsleep 100\n";
    let top = place("done", check);
    let out = start(&top, &["base"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    let project = text
        .lines()
        .find_map(|l| l.strip_prefix("Scratch project: "));
    let scratch = Path::new(project.unwrap()).parent().unwrap().to_owned();
    // Longer than the wait of the child command.
    thread::sleep(Duration::from_secs(3));
    assert!(scratch.join("temp").is_dir(), "{text}");
    assert!(!scratch.join("temp/late").exists(), "a child command stays");
}

#[test]
fn each_task_project_ignores_the_python_cache() {
    let tasks = fs::read_dir(root().join("scripts/measure-tasks")).unwrap();
    for task in tasks.map(Result::unwrap) {
        // A folder with a dot first is a folder of a tool, not a task.
        if task.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let file = task.path().join("project/.gitignore");
        let text = fs::read_to_string(&file).unwrap();
        assert!(
            text.lines().any(|l| l == "__pycache__/"),
            "{}",
            file.display()
        );
    }
}
