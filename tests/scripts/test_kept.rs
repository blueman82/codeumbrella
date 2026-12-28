//! Tests of the script `test-kept`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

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
    kept_with(top, id, &std::env::var("PATH").unwrap())
}

/// As `kept`, with the search path `path` for the script.
fn kept_with(top: &Path, id: &str, path: &str) -> bool {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-kept");
    let mut command = Command::new(script);
    command.arg(id).current_dir(top).env("PATH", path);
    command.output().unwrap().status.success()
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

/// A code folder with one commit, and a first run with a good result.
fn good_first(top: &Path, task: &str) -> PathBuf {
    let code = top.join("code");
    fs::create_dir_all(&code).unwrap();
    git(&code, &["init", "--quiet"]);
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    let first = new_run(top, "run-1", task);
    assert!(!kept(top, "run-1"));
    log(&first, true);
    first
}

#[test]
fn a_result_older_than_24_hours_is_not_used() {
    let top = common::temp_folder("test-kept-old");
    let task = "A.\nTest command: cargo test";
    let first = good_first(&top, task);
    let key = fs::File::options()
        .write(true)
        .open(first.join("test-kept.key"))
        .unwrap();
    let hours = |n: u64| SystemTime::now() - Duration::from_secs(n * 3600);
    key.set_modified(hours(25)).unwrap();
    new_run(&top, "run-2", task);
    assert!(!kept(&top, "run-2"), "25 hours");
    key.set_modified(hours(23)).unwrap();
    new_run(&top, "run-3", task);
    assert!(kept(&top, "run-3"), "23 hours");
}

#[test]
fn a_result_of_a_different_rust_version_is_not_used() {
    let top = common::temp_folder("test-kept-rust");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let bin = top.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("rustc"), "#!/bin/sh\necho rustc 0.0.1\n").unwrap();
    fs::set_permissions(bin.join("rustc"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    new_run(&top, "run-2", task);
    assert!(!kept_with(&top, "run-2", &path));
}

#[test]
fn a_new_bad_result_cancels_an_earlier_good_one() {
    let top = common::temp_folder("test-kept-bad");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let second = new_run(&top, "run-2", task);
    assert!(kept(&top, "run-2"));
    // A run that has the key and ran the test step with a bad result.
    fs::remove_file(second.join("test-kept.used")).unwrap();
    log(&second, false);
    new_run(&top, "run-3", task);
    assert!(!kept(&top, "run-3"));
}

/// A worker can write the work copy. So the script reads it only before a
/// worker ran, and it never runs `rustc` there.
#[test]
fn the_script_runs_no_tool_in_the_work_copy() {
    let top = common::temp_folder("test-kept-safe");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let (bin, seen) = (top.join("bin"), top.join("seen"));
    fs::create_dir_all(&bin).unwrap();
    let text = format!("#!/bin/sh\npwd -P >> '{}'\necho rustc 1\n", seen.display());
    fs::write(bin.join("rustc"), text).unwrap();
    fs::set_permissions(bin.join("rustc"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let root = fs::canonicalize(&*top).unwrap().display().to_string();
    new_run(&top, "run-2", task);
    kept_with(&top, "run-2", &path);
    assert_eq!(fs::read_to_string(&seen).unwrap(), format!("{root}\n"));
    // A second start of the step: the script ends at once.
    kept_with(&top, "run-2", &path);
    // A run with a worker that started.
    let third = new_run(&top, "run-3", task);
    fs::write(third.join("plan.1.trace.jsonl"), "").unwrap();
    assert!(!kept_with(&top, "run-3", &path));
    assert_eq!(fs::read_to_string(&seen).unwrap(), format!("{root}\n"));
}
