//! Tests of the script `test-kept`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap();
    assert!(done.success(), "git {args:?}");
}

/// A new run in `top` with `task`. Gives its folder.
fn new_run(top: &Path, id: &str, task: &str) -> PathBuf {
    let run = top.join(".codeumbrella/runs").join(id);
    let work = run.join("work");
    fs::create_dir_all(&work).unwrap();
    git(
        &work,
        &[
            "clone",
            "--quiet",
            &top.join("code").display().to_string(),
            ".",
        ],
    );
    let state = serde_json::json!({ "task": task }).to_string();
    fs::write(run.join("state.json"), state).unwrap();
    run
}

/// `true`: the script lets the run `id` go past `test_before`.
fn kept(top: &Path, id: &str) -> bool {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-kept");
    let done = Command::new(script).arg(id).current_dir(top).output();
    done.unwrap().status.success()
}

fn log(run: &Path, ok: bool) {
    let line = serde_json::json!({ "step": "test_before", "ok": ok }).to_string();
    fs::write(run.join("log.jsonl"), line).unwrap();
}

#[test]
fn only_a_good_result_of_the_same_commit_and_command_is_used_one_time_removed() {
    let top = common::temp_folder("test-kept");
    let code = top.join("code");
    fs::create_dir_all(&code).unwrap();
    git(&code, &["init", "--quiet"]);
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    let task = "A.\nTest command: cargo test";

    let first = new_run(&top, "run-1", task);
    assert!(!kept(&top, "run-1"), "no earlier run");
    log(&first, false);
    new_run(&top, "run-2", task);
    assert!(!kept(&top, "run-2"), "a bad result is not kept");
    log(&first, true);
    let third = new_run(&top, "run-3", task);
    assert!(kept(&top, "run-3"));
    // A run that used a result is no source.
    log(&third, true);
    log(&first, false);
    new_run(&top, "run-4", task);
    assert!(!kept(&top, "run-4"));
    log(&first, true);
    new_run(&top, "run-5", "A.\nTest command: cargo test --lib");
    assert!(!kept(&top, "run-5"), "a different command");
    new_run(&top, "run-6", "A.");
    assert!(!kept(&top, "run-6"), "no test command");
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "y"]);
    new_run(&top, "run-7", task);
    assert!(!kept(&top, "run-7"), "a different commit");
}
