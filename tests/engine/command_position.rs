//! Tests of the line `one_at_a_time` of a command step. They run the built
//! command in a project with `checks: local`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::test_position::no_ps;

use serde_json::Value;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use std::{env, fs, thread};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// A sheet with one command step. The command adds a line to the file
/// `started` next to the project. Then it works while the file `slow` is there.
const SHEET: &str = "checks: local
start: one
steps:
  one:
    type: command
    one_at_a_time: true
    run:
      - [sh, -c, 'echo x >> ../started; i=0; while [ -e ../slow ] && [ $i -lt 1200 ]; do sleep 0.1; i=$((i + 1)); done']
";

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "A.\nTest command: true"];

/// How long the test of the times holds the position.
const HELD: Duration = Duration::from_secs(3);

/// The work starts more than this number of seconds after the event `waits`.
/// It is one below `HELD`, because the field `seconds` has only full seconds.
const SHOWN: f64 = 2.0;

/// Waits until `ready` is true.
fn wait(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// The built command in `dir/project`. Its temp folder is `dir/tmp`, so the
/// project is not in the temp folder, and the lock is in `dir/config`.
fn cu(dir: &Path, args: &[&str]) -> Command {
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir.join("project"));
    command.env("PATH", format!("{}:{old}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("TMPDIR", dir.join("tmp"));
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

/// The output of a good command.
fn done(o: &Output) -> String {
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{error}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn start(dir: &Path) -> Child {
    cu(dir, &RUN).spawn().unwrap()
}

/// A git project with the sheet `SHEET`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("command-position");
    for name in ["bin", "tmp", "project"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::simulated_ps(&dir.join("bin"));
    done(&cu(&dir, &["init"]).output().unwrap());
    let project = dir.join("project");
    fs::write(project.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    for args in [
        &["init", "--quiet"][..],
        &["add", "-A"],
        &["commit", "--quiet", "-m", "x"],
    ] {
        let mut git = Command::new("git");
        git.env("GIT_CONFIG_GLOBAL", "/dev/null");
        git.env("GIT_CONFIG_SYSTEM", "/dev/null");
        git.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
        let status = git.args(args).current_dir(&project).status();
        assert!(status.unwrap().success(), "git {args:?}");
    }
    dir
}

/// Waits for a run that waits for the position. Gives its id.
fn waiting(dir: &Path) -> String {
    let runs = dir.join("project/.codeumbrella/runs");
    let mut id = None;
    wait("a run that waits", || {
        for run in fs::read_dir(&runs).into_iter().flatten().flatten() {
            let text = fs::read_to_string(run.path().join("events.jsonl"));
            let text = text.unwrap_or_default();
            let read = |l: &str| serde_json::from_str::<Value>(l).ok();
            let mut events = text.lines().filter_map(read);
            if events.any(|e| e["event"] == "waits" && e["why"] == "position") {
                id = Some(run.file_name().to_string_lossy().into_owned());
            }
        }
        id.is_some()
    });
    id.unwrap()
}

/// How many times the command of the step started.
fn started(dir: &Path) -> usize {
    let text = fs::read_to_string(dir.join("started"));
    text.unwrap_or_default().lines().count()
}

/// Takes the test position, as a different run does.
fn hold(dir: &Path) -> fs::File {
    let folder = dir.join("config/codeumbrella");
    fs::create_dir_all(&folder).unwrap();
    let file = fs::File::create(folder.join("test.lock")).unwrap();
    file.lock().unwrap();
    file
}

/// The first line of the file `name` for which `is_it` is true.
fn line_of(folder: &Path, name: &str, is_it: impl Fn(&Value) -> bool) -> Value {
    let text = fs::read_to_string(folder.join(name)).unwrap();
    let read = |l: &str| serde_json::from_str::<Value>(l).ok();
    let line = text.lines().filter_map(read).find(is_it);
    line.unwrap_or_else(|| panic!("no such line in {name}: {text}"))
}

fn time_of(value: &Value) -> OffsetDateTime {
    let text = value.as_str().expect("no time");
    OffsetDateTime::parse(text, &Rfc3339).expect("a bad time")
}

/// The work starts at the time of the log line minus its `seconds`. If the
/// wait counts, that is the start of the wait. The time of the command itself
/// makes no difference, so a slow computer does not change the result.
#[test]
fn the_wait_does_not_count_in_the_time_of_a_command_step() {
    let dir = project();
    let held = hold(&dir);
    fs::write(dir.join("slow"), "").unwrap();
    let run = start(&dir);
    let folder = dir.join("project/.codeumbrella/runs").join(waiting(&dir));
    thread::sleep(HELD);
    drop(held);
    wait("the command of the step", || started(&dir) == 1);
    let state = fs::read_to_string(folder.join("state.json")).unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    fs::remove_file(dir.join("slow")).unwrap();
    done(&common::finish(run));
    let first = line_of(&folder, "events.jsonl", |l| l["event"] == "waits");
    let begin = time_of(&first["time"]);
    let since = (time_of(&state["since"]) - begin).as_seconds_f64();
    assert!(since > SHOWN, "`since` is the start of the wait: {since}");
    let line = line_of(&folder, "log.jsonl", |l| l["step"] == "one");
    let seconds = line["seconds"].as_f64().expect("no seconds");
    let work = (time_of(&line["time"]) - begin).as_seconds_f64() - seconds;
    assert!(work > SHOWN, "the wait is in `seconds`: {work}");
}

#[test]
fn a_command_step_waits_for_the_position_and_status_tells_it() {
    let dir = project();
    let held = hold(&dir);
    let run = start(&dir);
    let id = waiting(&dir);
    // `status` reads the commands of the run with `ps`.
    if !no_ps() {
        let status = done(&cu(&dir, &["status", &id]).output().unwrap());
        assert!(status.contains("waits for the test position"), "{status}");
    }
    assert_eq!(started(&dir), 0, "the command ran during the wait");
    drop(held);
    let said = done(&common::finish(run));
    assert!(said.contains("Done"), "{said}");
    assert_eq!(started(&dir), 1);
}

#[test]
fn a_killed_run_with_a_command_step_frees_the_position() {
    let dir = project();
    fs::write(dir.join("slow"), "").unwrap();
    let mut holder = start(&dir);
    wait("the command of the holder", || started(&dir) == 1);
    let next = start(&dir);
    waiting(&dir);
    assert_eq!(started(&dir), 1, "two commands work at the same time");
    holder.kill().unwrap();
    holder.wait().unwrap();
    wait("the command of the next run", || started(&dir) == 2);
    // The commands end. The one of the holder has no supervisor any more.
    fs::remove_file(dir.join("slow")).unwrap();
    let said = done(&common::finish(next));
    assert!(said.contains("Done"), "{said}");
}
