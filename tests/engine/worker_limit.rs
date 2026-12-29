//! Tests of the two time limits of a worker: with no new output, and in
//! total. A child test starts a simulated `claude` or `codex` with limits of
//! seconds. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::claude::Claude;
use codeumbrella::codex::Codex;
use codeumbrella::engine::{Job, Over, Worker, over_limit};
use codeumbrella::graph::Provider;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, io, io::Write};

const DIR: &str = "CU_LIMIT_DIR";
const SECONDS: &str = "CU_LIMIT_SECONDS";
const PROVIDER: &str = "CU_LIMIT_PROVIDER";

/// The last line of a good simulated `claude`.
const REPLY: &str = r#"echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

#[test]
fn the_decision_has_a_limit_with_no_output_and_a_limit_in_total() {
    let s = Duration::from_secs;
    for (quiet, total, limit, over) in [
        (0, 0, 30, None),
        (29, 29, 30, None),
        (29, 89, 30, None),
        (30, 30, 30, Some(Over::Silent)),
        (30, 90, 30, Some(Over::Silent)),
        (0, 90, 30, Some(Over::Total)),
        (29, 91, 30, Some(Over::Total)),
    ] {
        let found = over_limit(s(quiet), s(total), s(limit));
        assert_eq!(found, over, "quiet {quiet}, total {total}, limit {limit}");
    }
}

/// Does one worker step in a child of `work`, and prints its result.
#[test]
fn limit_child() {
    let Some(dir) = env::var_os(DIR) else {
        return;
    };
    let dir = Path::new(&dir);
    let seconds = env::var(SECONDS).unwrap().parse().unwrap();
    let time_limit = Duration::from_secs(seconds);
    let codex = env::var(PROVIDER).unwrap() == "codex";
    let rules = dir.join("roles/checker.md");
    let run = dir.join("run");
    let job = Job {
        task: "a task",
        step: "one",
        ste: &[],
        rules: &rules,
        dir: &run,
        reads: &[],
        writes: &[],
        provider: Some(if codex {
            Provider::Codex
        } else {
            Provider::Claude
        }),
        model: None,
        effort: None,
        before: None,
        changed: &[],
    };
    let result = if codex {
        Codex { time_limit }.run(&job)
    } else {
        Claude { time_limit }.run(&job)
    };
    let text = match result {
        Ok(outcome) => format!("ended: {}", outcome.summary),
        Err(e) => format!("error: {e:#}"),
    };
    writeln!(io::stdout(), "{text}").unwrap();
}

/// A new folder with a run, the rules page and the simulated tool `name`.
fn folder(name: &str, script: &str) -> common::TempDir {
    let dir = common::temp_folder("worker-limit");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    fs::create_dir_all(dir.join("roles")).unwrap();
    for file in ["checker.md", "checker.claude.json", "checker.codex.txt"] {
        fs::copy(repo.join(file), dir.join("roles").join(file)).unwrap();
    }
    fs::create_dir_all(dir.join("run/work")).unwrap();
    fs::create_dir_all(dir.join("bin")).unwrap();
    common::put_tool(&dir.join("bin"), name, &format!("#!/bin/sh\n{script}\n"));
    dir
}

/// Runs the worker step in a child process with a limit of `seconds` with no
/// new output. Gives its output.
fn work(dir: &Path, provider: &str, seconds: u64) -> String {
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["worker_limit::limit_child", "--exact", "--nocapture"]);
    command.current_dir(dir).env(DIR, dir);
    command
        .env(SECONDS, seconds.to_string())
        .env(PROVIDER, provider);
    command.env("PATH", format!("{}:{old}", dir.join("bin").display()));
    let o = common::output(&mut command);
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    assert!(o.status.success(), "{text}");
    text
}

#[test]
fn a_claude_worker_with_regular_output_lives_longer_than_the_silence_limit() {
    let lines = "for i in $(seq 1 20); do echo '{}'; sleep .2; done";
    let dir = folder("claude", &format!("{lines}\n{REPLY}"));
    let said = work(&dir, "claude", 3);
    assert!(said.contains("ended: done"), "{said}");
}

#[test]
fn a_codex_worker_with_regular_output_lives_longer_than_the_silence_limit() {
    let script = r#"while [ $# -gt 0 ]; do
  [ "$1" != --output-last-message ] || out=$2
  shift
done
for i in $(seq 1 20); do echo '{}'; sleep .2; done
echo '{"ok":true,"summary":"done"}' > "$out""#;
    let dir = folder("codex", script);
    let said = work(&dir, "codex", 3);
    assert!(said.contains("ended: done"), "{said}");
}

#[test]
fn a_silent_worker_stops_with_the_text_of_no_new_output() {
    let dir = folder("claude", "exec sleep 600");
    let said = work(&dir, "claude", 1);
    let text = "the worker did not end in 0 minutes with no new output";
    assert!(said.contains(text), "{said}");
}

#[test]
fn a_worker_with_endless_output_stops_at_the_total_limit() {
    let dir = folder("claude", "while :; do echo '{}'; sleep .1; done");
    let said = work(&dir, "claude", 2);
    let text = "the worker did not end in 0 minutes in total";
    assert!(said.contains(text), "{said}");
}

/// True if this computer does not let the test use `ps`.
#[allow(clippy::print_stderr)]
fn no_ps() -> bool {
    let me = std::process::id().to_string();
    let ps = Command::new("ps").args(["-o", "comm=", "-p", &me]).output();
    let skipped = !ps.is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
    if skipped {
        eprintln!("skipped: ps cannot run here");
    }
    skipped
}

/// The position of a step is free only after this: the commands that the
/// worker started end at the limit, also a command of a command.
#[test]
fn a_worker_at_its_limit_leaves_no_child_command() {
    if no_ps() {
        return;
    }
    let script = "sh -c 'sleep 600 & echo $! > ../sleeper; wait' &\nwait";
    let dir = folder("claude", script);
    let said = work(&dir, "claude", 3);
    assert!(said.contains("with no new output"), "{said}");
    let id = fs::read_to_string(dir.join("run/sleeper")).unwrap();
    let mut kill = Command::new("kill");
    kill.args(["-0", id.trim()]).stderr(Stdio::null());
    let live = kill.status().unwrap().success();
    assert!(!live, "the command {id} of the worker did not end");
}
