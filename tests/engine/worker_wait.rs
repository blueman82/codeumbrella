//! Tests of the wait for the end of a worker. The first pause is 10
//! milliseconds, and each next pause is two times as long, up to 500. The
//! tests start the built command with a simulated `claude`. No AI.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::{FIRST_PAUSE, next_pause};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

/// A sheet with a copy and one worker.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
";

/// A simulated `claude` that works for 0.2 seconds.
const CLAUDE: &str = r#"#!/bin/sh
sleep .2
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The tries for one short time. A busy computer makes a try longer.
const TRIES: u32 = 20;

/// The built command, with the simulated tools first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{old}", tools.display()));
    // The command writes its list of projects into the folder of the test.
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    let o = command.output().expect("start codeumbrella");
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{args:?}: {error}");
    o
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let status = command.args(args).current_dir(dir).status().unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A new project with the sheet and the simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("worker-wait");
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    common::simulated_ps(&tools);
    let claude = tools.join("claude");
    fs::write(&claude, CLAUDE).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&claude, mode).unwrap();
    cu(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    dir
}

/// Does one run. Gives the seconds of its worker from the log.
fn worker_seconds(dir: &Path) -> f64 {
    let o = cu(dir, &RUN);
    let text = String::from_utf8_lossy(&o.stdout);
    let line = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = line.expect("a line Run:").trim();
    let log = dir.join(".codeumbrella/runs").join(id).join("log.jsonl");
    let log = fs::read_to_string(log).unwrap();
    let last = log.lines().next_back().expect("a log line");
    let value: Value = serde_json::from_str(last).unwrap();
    assert_eq!(value["step"], "one", "{value}");
    assert_eq!(value["ok"], true, "{value}");
    value["worker_seconds"].as_f64().expect("no worker_seconds")
}

#[test]
fn the_pause_starts_at_10_milliseconds_and_doubles_to_500() {
    let mut pause = FIRST_PAUSE;
    let mut found = Vec::new();
    for _ in 0..9 {
        found.push(pause.as_millis());
        pause = next_pause(pause);
    }
    assert_eq!(found, [10, 20, 40, 80, 160, 320, 500, 500, 500]);
}

/// With a first pause of 500 milliseconds, no worker of 0.2 seconds ends in
/// less than 0.5 seconds. One good try is sufficient.
#[test]
fn a_short_worker_does_not_wait_half_a_second() {
    let dir = project();
    let mut best = f64::MAX;
    for _ in 0..TRIES {
        let took = worker_seconds(&dir);
        assert!(took >= 0.15, "the worker did not work: {took}");
        best = best.min(took);
        if best < 0.45 {
            return;
        }
    }
    panic!("the shortest of {TRIES} tries has {best} seconds");
}
