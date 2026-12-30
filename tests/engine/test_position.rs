//! Tests of the line `one_at_a_time`: only one such step works at a time,
//! with one lock of the system for all projects. A simulated worker or a
//! simulated `claude`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, WAITS, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;
use std::{env, fs, thread};

/// Waits until `ready` is true.
fn wait(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// Takes the lock of the file `path`, as a different run does.
fn hold(path: &Path) -> fs::File {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(path).unwrap();
    file.lock().unwrap();
    file
}

/// Tells if the lock of the file `path` is free.
fn free(path: &Path) -> bool {
    fs::File::create(path).unwrap().try_lock().is_ok()
}

/// A run in `dir` with the sheet `steps` and the position `dir/test.lock`.
fn run_in(dir: &Path, name: &str, steps: &str) -> (Run, Graph, PathBuf) {
    let roles = dir.join("roles");
    fs::create_dir_all(&roles).unwrap();
    fs::write(roles.join("checker.md"), "rules").unwrap();
    let sheet = dir.join("graph.yaml");
    fs::write(&sheet, steps).unwrap();
    let graph = Graph::load(&sheet, &roles).unwrap();
    let mut run = Run::start(dir.join(name), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.position = Some(dir.join("test.lock"));
    (run, graph, roles)
}

const ONE: &str = "start: one
steps:
  one:
    role: checker
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
";

const FAN: &str = "start: check
steps:
  check:
    type: fan
    fan: [check_tests, check_other]
  check_tests:
    role: checker
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
  check_other:
    role: checker
    provider: claude
    model: m
    effort: low
";

/// A simulated worker from a function of the step name.
struct Does<F>(F);

impl<F: Fn(&str) + Sync> Worker for Does<F> {
    fn run(&self, job: &Job) -> Result<Outcome> {
        (self.0)(job.step);
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

#[test]
fn two_runs_do_not_work_in_the_step_at_the_same_time() {
    let dir = common::temp_folder("position");
    let (inside, most) = (AtomicU32::new(0), AtomicU32::new(0));
    let worker = Does(|_: &str| {
        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
        most.fetch_max(now, Ordering::SeqCst);
        thread::sleep(Duration::from_millis(300));
        inside.fetch_sub(1, Ordering::SeqCst);
    });
    thread::scope(|scope| {
        for name in ["run-1", "run-2"] {
            let (mut run, graph, roles) = run_in(&dir, name, ONE);
            let worker = &worker;
            scope.spawn(move || {
                run.go(&graph, &roles, worker).unwrap();
                assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
            });
        }
    });
    assert_eq!(most.load(Ordering::SeqCst), 1);
}

#[test]
fn other_fan_parts_do_not_wait_and_the_position_is_free_after_the_part() {
    let dir = common::temp_folder("position-fan");
    let (mut run, graph, roles) = run_in(&dir, "run-1", FAN);
    let lock = dir.join("test.lock");
    let held = hold(&lock);
    let started = Mutex::new(Vec::new());
    let end = AtomicBool::new(false);
    let worker = Does(|step: &str| {
        started.lock().unwrap().push(step.to_owned());
        if step == "check_other" {
            wait("the end of the test", || end.load(Ordering::SeqCst));
        }
    });
    thread::scope(|scope| {
        let done = scope.spawn(|| run.go(&graph, &roles, &worker).unwrap());
        wait("the other part", || !started.lock().unwrap().is_empty());
        wait("the wait", || dir.join("run-1/waits_for_position").exists());
        assert_eq!(*started.lock().unwrap(), ["check_other"]);
        drop(held);
        wait("the test part", || started.lock().unwrap().len() == 2);
        // The other part still works, and the position is free.
        wait("a free position", || free(&lock));
        end.store(true, Ordering::SeqCst);
        done.join().unwrap();
    });
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

#[test]
fn a_lock_file_that_does_not_open_stops_no_run() {
    let dir = common::temp_folder("position-bad");
    let (mut run, graph, roles) = run_in(&dir, "run-1", ONE);
    run.position = Some(dir.to_path_buf());
    run.go(&graph, &roles, &Does(|_: &str| {})).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

#[test]
fn a_lock_error_after_a_wait_leaves_no_sign_of_the_wait() {
    let dir = common::temp_folder("position-late");
    let (mut run, graph, roles) = run_in(&dir, "run-1", ONE);
    let (path, mark) = (dir.join("test.lock"), run.dir.join(WAITS));
    let _held = hold(&path);
    run.position = Some(path.clone());
    let works = Does(|_: &str| assert!(!mark.exists(), "the worker works with the sign"));
    thread::scope(|scope| {
        let end = scope.spawn(|| run.go(&graph, &roles, &works));
        wait("the sign of the wait", || mark.exists());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        end.join().unwrap().unwrap();
    });
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

/// A sheet with the kept result of `test_before`, as the default sheet.
const KEPT: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: test_before
  test_before:
    role: planner
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
    skip_if:
      - [sh, -c, '.codeumbrella/test-kept {run}']
";

/// A simulated `claude`. It adds a line to `../../../../../started`, the file
/// next to the project. Then it works while the file `slow` is there.
const CLAUDE: &str = r#"#!/bin/sh
top=../../../../..
echo $$ >> $top/started
i=0
while test -e $top/slow && [ $i -lt 18000 ]; do sleep .1; i=$((i + 1)); done
sleep 1
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "A.\nTest command: true"];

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
    command
}

fn done(o: &Output) -> String {
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{error}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn start(dir: &Path) -> Child {
    let mut command = cu(dir, &RUN);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command.spawn().unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let status = command.args(args).current_dir(dir).status().unwrap();
    assert!(status.success(), "git {args:?}");
}

fn project() -> common::TempDir {
    let dir = common::temp_folder("position-cli");
    for name in ["bin", "tmp", "project"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::simulated_ps(&dir.join("bin"));
    common::put_tool(&dir.join("bin"), "claude", CLAUDE);
    done(&cu(&dir, &["init"]).output().unwrap());
    let project = dir.join("project");
    fs::write(project.join(".codeumbrella/graph.yaml"), KEPT).unwrap();
    git(&project, &["init", "--quiet"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "--quiet", "-m", "x"]);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-kept");
    fs::copy(script, project.join(".codeumbrella/test-kept")).unwrap();
    dir
}

/// Ends a child and waits for it, if `stop` did not end it.
fn end(mut child: Child) {
    child.kill().ok();
    child.wait().unwrap();
}

/// The lines of the file `name` of each run, as JSON.
fn lines(dir: &Path, name: &str) -> Vec<(String, Value)> {
    let runs = dir.join("project/.codeumbrella/runs");
    let mut found = Vec::new();
    for run in fs::read_dir(runs).into_iter().flatten().flatten() {
        let id = run.file_name().to_string_lossy().into_owned();
        let text = fs::read_to_string(run.path().join(name)).unwrap_or_default();
        let each = text.lines().filter_map(|l| serde_json::from_str(l).ok());
        found.extend(each.map(|l| (id.clone(), l)));
    }
    found
}

/// The run that waits for the position.
fn waiting(dir: &Path) -> String {
    let mut id = None;
    wait("a run that waits", || {
        let found = lines(dir, "events.jsonl");
        let found = found.iter().find(|(_, l)| l["event"] == "waits");
        id = found.map(|(id, _)| id.clone());
        id.is_some()
    });
    id.unwrap()
}

fn started(dir: &Path) -> Vec<String> {
    let text = fs::read_to_string(dir.join("started")).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

#[test]
fn the_second_run_on_the_same_commit_skips_the_test_of_the_start() {
    let dir = project();
    let (first, second) = (start(&dir), start(&dir));
    for child in [first, second] {
        let said = done(&common::finish(child));
        assert!(said.contains("Done"), "{said}");
    }
    assert_eq!(started(&dir).len(), 1, "one worker for two runs");
}

#[test]
fn stop_ends_a_run_that_waits_and_the_wait_is_no_worker_time() {
    let dir = project();
    let held = hold(&dir.join("config/codeumbrella/test.lock"));
    let waits = start(&dir);
    let id = waiting(&dir);
    // `status` and `stop` read the commands of the run with `ps`.
    if !no_ps() {
        let status = done(&cu(&dir, &["status", &id]).output().unwrap());
        assert!(status.contains("waits for the test position"), "{status}");
        let said = done(&cu(&dir, &["stop", &id]).output().unwrap());
        assert!(said.contains("Stopped"), "{said}");
    }
    end(waits);
    let waits = start(&dir);
    thread::sleep(Duration::from_secs(3));
    assert!(
        started(&dir).is_empty(),
        "a worker started with no position"
    );
    drop(held);
    done(&common::finish(waits));
    let log = lines(&dir, "log.jsonl");
    let mut seconds = log.iter().filter_map(|(_, l)| l["worker_seconds"].as_f64());
    let seconds = seconds.next().expect("no worker_seconds");
    assert!(seconds < 3.0, "the wait is in the worker time: {seconds}");
}

#[test]
fn a_killed_holder_frees_the_position() {
    let dir = project();
    fs::write(dir.join("slow"), "").unwrap();
    let mut holder = start(&dir);
    wait("the worker of the holder", || !started(&dir).is_empty());
    let next = start(&dir);
    waiting(&dir);
    holder.kill().unwrap();
    holder.wait().unwrap();
    wait("the worker of the next run", || started(&dir).len() == 2);
    // The workers end. The one of the holder has no command any more.
    fs::remove_file(dir.join("slow")).unwrap();
    done(&common::finish(next));
}

/// A test of this project runs below `check_tests`, which holds the position.
/// So a project in the temp folder must not wait for it.
#[test]
fn a_project_in_the_temp_folder_takes_no_position() {
    let dir = project();
    let _held = hold(&dir.join("config/codeumbrella/test.lock"));
    let mut command = cu(&dir, &RUN);
    command.env("TMPDIR", dir.path());
    let said = done(&common::output(&mut command));
    assert!(said.contains("Done"), "{said}");
}

/// True if this computer does not let the test use `ps`.
#[allow(clippy::print_stderr)]
pub fn no_ps() -> bool {
    let me = std::process::id().to_string();
    let ps = Command::new("ps").args(["-o", "comm=", "-p", &me]).output();
    let skipped = !ps.is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
    if skipped {
        eprintln!("skipped: ps cannot run here");
    }
    skipped
}
