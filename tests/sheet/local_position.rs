//! Tests of the test position in the steps with the local checks. A local
//! check waits for the same lock as `check_tests`. The commands of the default
//! sheet run with simulated tools. The helper `Local` is in `local_checks.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::local_checks::{LOCAL, Local};
use crate::merge_checks::{base, lock};

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, WAITS, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use std::{fs, thread};

/// Runs the words after `$2` in the folder `$1`. The simulated tools of the
/// folder `$2` come first on the `PATH`.
const WRAP: &str = r#"cd "$1" && PATH="$2:$PATH" && export PATH &&
export CU_PROJECT="$1" CU_DATA="$2/../data" CU_SERVER="$2/../server.git" &&
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null &&
shift 2 && exec "$@""#;

/// A local check that works until the file `go` is there.
const STAYS: &str = "echo x >> DATA/ran
i=0
while [ ! -e DATA/go ] && [ $i -lt 600 ]; do /bin/sleep 0.05; i=$((i + 1)); done
";

/// The sheet of a different run: a test step, and then a merge.
const OTHER: &str = "start: test
steps:
  test:
    role: checker
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
    next: merge
  merge:
    type: command
    run: [['true']]
";

/// Waits until the file `$1` goes away. With no end, the result is bad.
const UNTIL: &str = r#"i=0
while [ -e "$1" ] && [ $i -lt 1200 ]; do sleep 0.1; i=$((i + 1)); done
[ ! -e "$1" ]"#;

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Waits until `ready` is true.
fn wait(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// Takes the lock of the file `path`, as a different run does.
fn hold(path: &Path) -> fs::File {
    let file = fs::File::create(path).unwrap();
    file.lock().unwrap();
    file
}

/// Tells if the lock of the file `path` is free.
fn free(path: &Path) -> bool {
    fs::File::create(path).unwrap().try_lock().is_ok()
}

/// Each event of a wait for the position, with its step.
fn waits(dir: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(dir.join("events.jsonl"));
    let mut found = Vec::new();
    for line in text.unwrap_or_default().lines() {
        let event: Value = serde_json::from_str(line).unwrap();
        if event["why"] == "position" {
            let part = |name: &str| event[name].as_str().unwrap().to_owned();
            found.push((part("event"), part("step")));
        }
    }
    found
}

/// The two events of one wait of the step `step`.
fn one_wait(step: &str) -> Vec<(String, String)> {
    let event = |name: &str| (name.to_owned(), step.to_owned());
    vec![event("waits"), event("took_position")]
}

/// The default sheet with local checks. Its steps from
/// `wait_for_joined_checks` to `wait_for_merge` run their commands in the
/// project of the folder `top`. The run ends after them.
fn merge_sheet(top: &Path) -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(root.join("graph.example.yaml"));
    let path = top.join("merge.yaml");
    fs::write(&path, text.unwrap() + LOCAL).unwrap();
    let mut graph = Graph::load(&path, &roles()).unwrap();
    let project = top.join("project").display().to_string();
    let bin = top.join("bin").display().to_string();
    let front = ["sh", "-c", WRAP, "sh", &project, &bin];
    let front = front.map(str::to_owned);
    for name in ["wait_for_joined_checks", "merge", "wait_for_merge"] {
        let step = graph.steps.get_mut(name).unwrap();
        for words in &mut step.run {
            *words = front.iter().chain(&*words).cloned().collect();
        }
        step.on_bad = None;
    }
    let last = graph.steps.get_mut("wait_for_merge").unwrap();
    last.next = None;
    graph
}

/// The sheet `OTHER`. Its merge waits until the file `lock` goes away.
fn other_sheet(lock: &Path) -> Graph {
    let mut graph: Graph = yaml_serde::from_str(OTHER).unwrap();
    let lock = lock.display().to_string();
    let words = ["sh", "-c", UNTIL, "sh", &lock];
    let merge = graph.steps.get_mut("merge").unwrap();
    merge.run = vec![words.map(str::to_owned).to_vec()];
    graph
}

/// The simulated checker of the other run. It sets `inside`, and it works
/// until `go` is true.
struct Tests<'a> {
    inside: &'a AtomicBool,
    go: &'a AtomicBool,
}

impl Worker for Tests<'_> {
    fn run(&self, _job: &Job) -> Result<Outcome> {
        self.inside.store(true, Ordering::SeqCst);
        wait("the end of the test", || self.go.load(Ordering::SeqCst));
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

/// The worker of a run that has only command steps.
struct Nobody;

impl Worker for Nobody {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("the step {} needs no worker", job.step)
    }
}

#[test]
fn a_local_check_waits_for_the_position() {
    let mut local = Local::new(LOCAL);
    local.check("test", "echo x >> DATA/ran\n");
    let top = base(&local.flow);
    let ran = top.join("data/ran");
    let dir = local.flow.run.dir.clone();
    let position = top.join("test.lock");
    let held = hold(&position);
    local.flow.run.position = Some(position);
    thread::scope(|scope| {
        let step = scope.spawn(|| local.ask());
        let sign = dir.join(WAITS);
        wait("the wait", || sign.exists() || step.is_finished());
        assert!(!step.is_finished(), "the step did not wait");
        // A check with no position starts in this time.
        thread::sleep(Duration::from_millis(500));
        assert!(!ran.exists(), "the check ran during the wait");
        drop(held);
    });
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    assert_eq!(local.flow.data("ran"), "x\n");
    assert_eq!(waits(&dir), one_wait("show_github_checks"));
}

#[test]
fn a_run_has_the_position_only_while_its_checks_run() {
    let mut local = Local::new(LOCAL);
    local.check("test", STAYS);
    let top = base(&local.flow);
    let ran = top.join("data/ran");
    let dir = local.flow.run.dir.clone();
    let position = top.join("test.lock");
    local.flow.run.position = Some(position.clone());
    thread::scope(|scope| {
        let step = scope.spawn(|| local.ask());
        wait("the check", || ran.exists() || step.is_finished());
        let used = !free(&position);
        fs::write(top.join("data/go"), "").unwrap();
        step.join().unwrap();
        assert!(used, "the check ran with no position");
    });
    // The run waits for the person now, and a different run can test.
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    assert!(free(&position), "the position is not free");
    // With a free position there is no wait, so no event comes.
    let found = waits(&dir);
    assert!(found.is_empty(), "{found:?}");
}

/// The step then only waits for GitHub, which can use an hour.
#[test]
fn with_the_checks_of_github_the_step_takes_no_position() {
    let mut local = Local::new("");
    let dir = local.flow.run.dir.clone();
    let position = base(&local.flow).join("test.lock");
    let held = hold(&position);
    local.flow.run.position = Some(position);
    thread::scope(|scope| {
        let step = scope.spawn(|| local.ask());
        let sign = dir.join(WAITS);
        wait("the end", || sign.exists() || step.is_finished());
        drop(held);
    });
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad."), "{note}");
    let found = waits(&dir);
    assert!(found.is_empty(), "{found:?}");
}

/// The first run has the lock of the merge and waits for the position. The
/// second run has the position, and its next step waits for that lock.
#[test]
fn two_runs_with_the_merge_lock_and_the_position_both_end() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    let pushed = local.flow.pushed();
    let top = base(&local.flow);
    let merge_lock = lock(&local.flow);
    fs::write(&merge_lock, "run-1\n").unwrap();
    let position = top.join("test.lock");

    let graph = merge_sheet(&top);
    let run = &mut local.flow.run;
    run.position = Some(position.clone());
    run.state.at = Some("wait_for_joined_checks".to_owned());
    run.state.tries.clear();
    let dir = run.dir.clone();

    let other_graph = other_sheet(&merge_lock);
    let folder = top.join("other");
    let mut other = Run::start(folder, "a task", &other_graph).unwrap();
    fs::write(other.dir.join("work/file"), "x").unwrap();
    other.position = Some(position);

    let (inside, go) = (AtomicBool::new(false), AtomicBool::new(false));
    let tests = Tests {
        inside: &inside,
        go: &go,
    };
    thread::scope(|scope| {
        let second = scope.spawn(|| other.go(&other_graph, &roles(), &tests));
        wait("the other test", || inside.load(Ordering::SeqCst));
        let first = scope.spawn(|| run.go(&graph, &roles(), &Nobody));
        let sign = dir.join(WAITS);
        wait("the wait", || sign.exists() || first.is_finished());
        go.store(true, Ordering::SeqCst);
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
    });
    assert_eq!(other.state.status, Status::Done, "{}", other.state.note);
    let state = &local.flow.run.state;
    assert_eq!(state.status, Status::Done, "{}", state.note);
    assert_eq!(local.flow.merges(), [pushed]);
    assert_eq!(waits(&dir), one_wait("wait_for_joined_checks"));
}

/// A step that waits for the lock of the merge must not have the position.
/// If it has, two runs can wait for each other with no end.
#[test]
fn the_steps_with_local_checks_use_the_position_and_the_merge_steps_do_not() {
    let graph = common::default_sheet();
    for (name, uses) in [
        ("show_github_checks", true),
        ("wait_for_joined_checks", true),
        ("check_goal_pr", true),
        ("merge", false),
        ("wait_for_merge", false),
        ("merge_goal", false),
        ("wait_for_goal", false),
    ] {
        let step = graph.step(name).unwrap();
        assert_eq!(step.one_at_a_time, uses, "{name}");
    }
}
