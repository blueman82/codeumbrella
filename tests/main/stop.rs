//! Tests of the command `codeumbrella stop <run id>`. They start the real
//! command with a simulated `claude`. No worker, no network.
//!
//! The tests of group 2 use `ps` and `pkill`. A sandbox of a worker blocks them.
//! There, each of these tests prints one line and ends good.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// A new project with the factory files and a folder for simulated tools.
/// The path is the full one: on a Mac, `/private/var/...` and not `/var/...`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("stop");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    dir
}

fn tool(dir: &Path, name: &str, script: &str) {
    let bin = dir.join("bin");
    let path = bin.join(name);
    let script = script.replace("$PWD/bin", &bin.display().to_string());
    let body = format!("#!/bin/sh\n{script}\n");
    fs::write(&path, body).unwrap();
    set_mode(&path, 0o755);
}

fn set_mode(path: &Path, mode: u32) {
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, mode).unwrap();
}

/// The real command, with the simulated tools first on the PATH.
fn command(dir: &Path, args: &[&str]) -> Command {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    common::simulated_ps(&tools);
    let bin = dir.join("bin").display().to_string();
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{old}"));
    command
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

fn id(o: &Output) -> String {
    let all = out(o);
    let line = all.lines().find(|l| l.starts_with("Run:      "));
    let line = line.expect("a run");
    line["Run:      ".len()..].to_owned()
}

fn says(o: &Output, needle: &str) {
    assert!(out(o).contains(needle), "{}", out(o));
}

const CLAUDE: &str = r#"echo called > "$PWD/bin/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `claude` that writes its number and then waits 30 seconds.
const CLAUDE_HANG: &str = r#"echo $$ > "$PWD/bin/worker.pid"
exec sleep 30"#;

/// A simulated `ps` that gives an error and no text.
const PS_BAD: &str = "echo 'ps: operation not permitted' >&2\nexit 1";

/// A sheet: copy, a worker, a question.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: planner
    writes: [spec]
    next: ask
  ask:
    type: person
";

fn setup() -> common::TempDir {
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, SHEET).unwrap();
    dir
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

fn bytes(dir: &Path, id: &str) -> Vec<u8> {
    fs::read(run_dir(dir, id).join("state.json")).unwrap()
}

fn load(dir: &Path, id: &str) -> Value {
    serde_json::from_slice(&bytes(dir, id)).unwrap()
}

fn set_status(dir: &Path, id: &str, status: &str) {
    let mut value = load(dir, id);
    value["status"] = Value::String(status.to_owned());
    let text = serde_json::to_vec_pretty(&value).unwrap();
    let file = run_dir(dir, id).join("state.json");
    fs::write(file, text).unwrap();
}

fn text(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

/// The names of all files in a folder, with their sizes.
fn listing(dir: &Path) -> Vec<(String, u64)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let size = entry.metadata().unwrap().len();
        let name = entry.file_name().to_string_lossy().into_owned();
        found.push((name, size));
    }
    found.sort();
    found
}

/// A run that waits at the question. Gives the id.
fn waiting(dir: &Path) -> String {
    let run = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    says(&run, "Status:   Waiting");
    id(&run)
}

fn note(at: &str) -> String {
    format!("A person stopped the run at the step {at}.")
}

/// The six lines of a good `stop`.
fn six_lines(dir: &Path, id: &str, at: &str) -> String {
    let log = run_dir(dir, id).join("log.jsonl");
    let rule = "Resume only after the person says yes. An AI must not give this approval.";
    let lines = [
        format!("Run:      {id}"),
        "Status:   Stopped".to_owned(),
        format!("Note:     {}", note(at)),
        format!("To continue: codeumbrella resume {id}"),
        rule.to_owned(),
        format!("More:     {}", log.display()),
    ];
    format!("{}\n", lines.join("\n"))
}

/// The output of `stop` is the six lines.
fn shows(stop: &Output, dir: &Path, id: &str, at: &str) {
    let shown = String::from_utf8_lossy(&stop.stdout).into_owned();
    // The lines of the numbers of the workers come from `tests/run_total.rs`.
    let numbers = ["Workers:", "Time:", "Cost:", "No cost:"];
    let fact = |l: &&str| !numbers.iter().any(|n| l.starts_with(n));
    let shown: Vec<&str> = shown.lines().filter(fact).collect();
    assert_eq!(format!("{}\n", shown.join("\n")), six_lines(dir, id, at));
}

/// The notebook says Stopped with the note of the person, and `at` is the same.
fn assert_stopped(dir: &Path, id: &str, at: &str) {
    let value = load(dir, id);
    assert_eq!(text(&value, "status"), "Stopped", "{value}");
    assert_eq!(text(&value, "note"), note(at), "{value}");
    assert_eq!(text(&value, "at"), at, "{value}");
    let lock = run_dir(dir, id).join("lock");
    assert!(!lock.exists(), "the lock is there");
}

/// A run that says Running, with this text in `lock`. Gives the id and `at`.
fn running(dir: &Path, lock: Option<&str>) -> (String, String) {
    let id = waiting(dir);
    set_status(dir, &id, "Running");
    if let Some(lock) = lock {
        fs::write(run_dir(dir, &id).join("lock"), lock).unwrap();
    }
    let at = text(&load(dir, &id), "at");
    assert_ne!(at, "");
    (id, at)
}

/// The number of a command that is dead and collected.
fn dead_number() -> String {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id().to_string()
}

fn alive(pid: u32) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", &pid.to_string()]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

/// Waits some seconds until a command is dead.
fn dies(pid: u32) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while alive(pid) {
        if Instant::now() > end {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Ends its commands when the test ends, also after a failure.
#[derive(Default)]
struct Cleanup {
    children: Vec<Child>,
    pids: Vec<u32>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for child in &mut self.children {
            child.kill().ok();
            child.wait().ok();
        }
        for pid in &self.pids {
            let mut kill = Command::new("kill");
            kill.args(["-9", &pid.to_string()]).stderr(Stdio::null());
            kill.status().ok();
        }
    }
}

/// A live `sleep`. Its number is the one that a `lock` can hold.
fn sleeper(cleanup: &mut Cleanup) -> u32 {
    let child = Command::new("sleep").arg("30").spawn().unwrap();
    let pid = child.id();
    cleanup.children.push(child);
    pid
}

/// Waits for a child. After `seconds`, it kills the child and fails.
fn finish(mut child: Child, seconds: u64) -> Output {
    let end = Instant::now() + Duration::from_secs(seconds);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > end {
            child.kill().unwrap();
            panic!("the command did not end in {seconds} seconds");
        }
        thread::sleep(Duration::from_millis(50));
    }
    child.wait_with_output().unwrap()
}

fn spawn(dir: &Path, args: &[&str]) -> Child {
    let mut c = command(dir, args);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    c.spawn().unwrap()
}

/// True if this computer does not let the test use `ps` and `pgrep`.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let me = std::process::id().to_string();
    let mut ps = Command::new("ps");
    ps.args(["-o", "comm=", "-p", &me]);
    let ps = ps.output();
    let ps_ok = ps.is_ok_and(|o| o.status.success() && !o.stdout.is_empty());
    let mut pgrep = Command::new("pgrep");
    pgrep.args(["-P", &me]);
    let pgrep = pgrep.output();
    let pgrep_ok = pgrep.is_ok_and(|o| o.status.code().is_some_and(|c| c <= 1));
    let skipped = !(ps_ok && pgrep_ok);
    if skipped {
        eprintln!("skipped: ps or pgrep cannot run here");
    }
    skipped
}

// Group 1: tests that work in a sandbox and outside it. The simulated `ps`
// lets them run in a sandbox. A test that uses the actual `ps` and `pgrep`
// calls `skip`, so it skips there.

fn refuses_status(status: &str) {
    let dir = setup();
    let id = waiting(&dir);
    set_status(&dir, &id, status);
    let folder = run_dir(&dir, &id);
    let (state, files) = (bytes(&dir, &id), listing(&folder));
    let stop = cu(&dir, &["stop", &id]);
    assert!(!stop.status.success(), "{}", out(&stop));
    says(&stop, status);
    assert_eq!(bytes(&dir, &id), state);
    assert_eq!(listing(&folder), files);
}

#[test]
fn stop_on_a_run_with_status_done_gives_an_error() {
    refuses_status("Done");
}

#[test]
fn stop_on_a_run_with_status_stopped_gives_an_error() {
    refuses_status("Stopped");
}

#[test]
fn stop_on_a_run_id_with_no_notebook_names_the_id() {
    let dir = setup();
    let runs = dir.join(".codeumbrella/runs");
    // A new project has no folder for runs.
    fs::create_dir_all(&runs).unwrap();
    let files = listing(&runs);
    let stop = cu(&dir, &["stop", "run-1234567890"]);
    assert!(!stop.status.success(), "{}", out(&stop));
    says(&stop, "run-1234567890");
    assert_eq!(listing(&runs), files);
    assert!(!runs.join("run-1234567890").exists());
}

#[test]
fn stop_with_a_dead_number_in_the_lock_removes_the_lock_and_stops_the_run() {
    let dir = setup();
    let (id, at) = running(&dir, Some(&dead_number()));
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&dir, &id, &at);
    shows(&stop, &dir, &id, &at);
}

#[test]
fn stop_with_text_that_is_not_a_number_in_the_lock_stops_the_run() {
    let dir = setup();
    let (id, at) = running(&dir, Some("not a number\n"));
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&dir, &id, &at);
    says(&stop, "Status:   Stopped");
}

#[test]
fn stop_with_no_lock_file_stops_the_run_and_prints_the_resume_line() {
    let dir = setup();
    let (id, at) = running(&dir, None);
    let stop = cu(&dir, &["stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&dir, &id, &at);
    let line = format!("To continue: codeumbrella resume {id}\n");
    says(&stop, &line);
}

#[test]
fn stop_needs_no_sheet_and_ignores_the_option_tool() {
    let dir = setup();
    let (id, at) = running(&dir, None);
    let before = load(&dir, &id)["tool"].clone();
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::remove_file(sheet).unwrap();
    let stop = cu(&dir, &["--tool", "codex", "stop", &id]);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&dir, &id, &at);
    // The notebook of a run keeps its tool: `stop` does not write it.
    assert_eq!(load(&dir, &id)["tool"], before);
}

#[test]
fn stop_with_a_ps_that_fails_gives_an_error_and_changes_nothing() {
    let dir = setup();
    tool(&dir, "ps", PS_BAD);
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let number = pid.to_string();
    let (id, _) = running(&dir, Some(&number));
    let lock = run_dir(&dir, &id).join("lock");
    let state = bytes(&dir, &id);
    let stop = cu(&dir, &["stop", &id]);
    assert!(!stop.status.success(), "{}", out(&stop));
    let all = out(&stop).to_lowercase();
    assert!(all.contains("sandbox"), "{all}");
    assert_eq!(fs::read_to_string(&lock).unwrap(), number);
    assert_eq!(bytes(&dir, &id), state);
    assert!(alive(pid), "the sleep was ended");
}

// The start time in `lock`, with a simulated `ps`.

/// The start time that the simulated `ps` gives with `TZ=UTC`.
const START: &str = "Mon Jan  1 08:00:00 2024";

/// The same moment in a different time zone.
const LOCAL: &str = "Mon Jan  1 00:00:00 2024";

/// A start time that is not `START`.
const OTHER: &str = "Sun Dec 31 08:00:00 2023";

/// A simulated `ps` that gives the same facts for each number. It reads them
/// from files, and prints them in one line, as the actual `ps` does. A file
/// that is not there gives an error.
const PS_FACTS: &str = r#"fact() {
    text=$(cat "$PWD/bin/ps.$1") || exit 1
    printf '%s ' "$text"
}
zone=local
if test "$TZ" = UTC; then zone=utc; fi
case "$*" in *stat=*) printf 'S ' ;; esac
case "$*" in *lstart=*) fact $zone ;; esac
case "$*" in *comm=*) fact comm ;; esac
echo"#;

/// A project with `PS_FACTS`. Each command has the start time `START` and
/// the name `comm`.
fn facts(comm: &str) -> common::TempDir {
    let dir = setup();
    tool(&dir, "ps", PS_FACTS);
    let files = [("utc", START), ("local", LOCAL), ("comm", comm)];
    for (name, body) in files {
        let file = dir.join(format!("bin/ps.{name}"));
        fs::write(file, format!("{body}\n")).unwrap();
    }
    dir
}

/// `status` repairs a run with this `lock`. The command `pid` stays live.
fn repairs(dir: &Path, lock: &str, pid: u32) {
    for words in [&["status"][..], &["status", "--wait"]] {
        let (id, _) = running(dir, Some(lock));
        let mut args = words.to_vec();
        args.push(&id);
        let status = finish(spawn(dir, &args), 20);
        assert!(status.status.success(), "{}", out(&status));
        says(&status, "Repaired: the command of this run was dead.");
        says(&status, "Status:   Stopped");
        assert!(!run_dir(dir, &id).join("lock").exists(), "{lock:?}");
        assert!(alive(pid), "{words:?} ended the command of {lock:?}");
    }
}

/// `status` reads a run with this `lock` as active, and changes no file.
fn stays_active(dir: &Path, lock: &str) {
    let (id, _) = running(dir, Some(lock));
    let folder = run_dir(dir, &id);
    let (state, files) = (bytes(dir, &id), listing(&folder));
    let mut status = command(dir, &["status", &id]);
    status.env("TZ", "America/Los_Angeles");
    let status = status.output().unwrap();
    assert!(status.status.success(), "{}", out(&status));
    says(&status, "Status:   Running");
    assert_eq!(bytes(dir, &id), state, "{lock:?}");
    assert_eq!(listing(&folder), files, "{lock:?}");
    let kept = fs::read_to_string(folder.join("lock")).unwrap();
    assert_eq!(kept, lock);
}

/// On Linux, a `lock` with the time of `ps` is one of an earlier version.
#[test]
fn a_lock_with_a_different_start_time_or_name_is_dead() {
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    for (comm, start) in [("codeumbrella", OTHER), ("sleep", START)] {
        let dir = facts(comm);
        let lock = format!("{pid}\n{start}\n");
        repairs(&dir, &lock, pid);
        let (id, at) = running(&dir, Some(&lock));
        let stop = finish(spawn(&dir, &["stop", &id]), 20);
        assert!(stop.status.success(), "{}", out(&stop));
        assert_stopped(&dir, &id, &at);
        assert!(alive(pid), "stop ended the command of {lock:?}");
    }
}

/// On Linux, a `lock` with the time of `ps` is one of an earlier version.
#[test]
fn a_lock_that_agrees_keeps_its_run() {
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let dir = facts("codeumbrella");
    // The count of the spaces has no effect. The path of the name also not.
    stays_active(&dir, &format!("{pid}\n{START}\n"));
    stays_active(&dir, &format!("{pid}\nMon Jan 1 08:00:00 2024"));
    let comm = "/usr/local/bin/codeumbrella\n";
    fs::write(dir.join("bin/ps.comm"), comm).unwrap();
    stays_active(&dir, &format!("{pid}\n{START}\n"));
    assert!(alive(pid), "status ended the command");
}

#[test]
fn a_lock_with_only_a_number_reads_the_name() {
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let dir = facts("codeumbrella");
    for end in ["", "\n", "\n\n"] {
        stays_active(&dir, &format!("{pid}{end}"));
    }
    let dir = facts("sleep");
    repairs(&dir, &pid.to_string(), pid);
}

/// The start value of a live command on Linux. A change of the clock does
/// not change it.
fn boot_value(pid: u32) -> String {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let (_, after) = stat.rsplit_once(')').unwrap();
    let ticks = after.split_whitespace().nth(19).unwrap();
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    format!("boot {} {ticks}", boot.trim())
}

#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "it needs `/proc` of Linux")]
fn a_lock_with_a_value_of_proc_has_no_effect_of_the_clock() {
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let dir = facts("codeumbrella");
    let value = boot_value(pid);
    for time in [START, OTHER] {
        fs::write(dir.join("bin/ps.utc"), time).unwrap();
        stays_active(&dir, &format!("{pid}\n{value}\n"));
    }
    // A different start of the computer, and then a different start time.
    let words: Vec<&str> = value.split(' ').collect();
    let (boot, ticks) = (words[1], words[2]);
    let other = "00000000-0000-4000-8000-000000000000";
    repairs(&dir, &format!("{pid}\nboot {other} {ticks}\n"), pid);
    repairs(&dir, &format!("{pid}\nboot {boot} 1{ticks}\n"), pid);
}

#[test]
fn an_error_of_ps_for_the_name_or_the_start_time_changes_no_file() {
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let lock = format!("{pid}\n{START}\n");
    for fact in ["utc", "comm"] {
        let dir = facts("codeumbrella");
        let (id, _) = running(&dir, Some(&lock));
        fs::remove_file(dir.join(format!("bin/ps.{fact}"))).unwrap();
        let folder = run_dir(&dir, &id);
        let (state, files) = (bytes(&dir, &id), listing(&folder));
        for word in ["stop", "status"] {
            let o = finish(spawn(&dir, &[word, &id]), 20);
            assert!(!o.status.success(), "{fact} {word}: {}", out(&o));
            says(&o, "sandbox");
            assert_eq!(bytes(&dir, &id), state, "{fact} {word}");
            assert_eq!(listing(&folder), files, "{fact} {word}");
        }
        let kept = fs::read_to_string(folder.join("lock")).unwrap();
        assert_eq!(kept, lock, "{fact}");
        assert!(alive(pid), "{fact}: the command was ended");
    }
}

/// The first command locks the run folder, so the supervisor cannot write
/// the record of the second one. The third command opens the folder again.
const LOCKED_FOLDER: &str = r"start: one
steps:
  one:
    type: command
    run:
      - [chmod, '555', '.codeumbrella/runs/{run}']
      - [bin/check]
      - [chmod, '755', '.codeumbrella/runs/{run}']
";

/// True if this user can write into each folder, as root can.
#[allow(clippy::print_stderr)]
fn writes_into_each_folder(dir: &Path) -> bool {
    let probe = dir.join("probe");
    fs::create_dir(&probe).unwrap();
    set_mode(&probe, 0o555);
    let can = fs::write(probe.join("x"), "").is_ok();
    set_mode(&probe, 0o755);
    if can {
        eprintln!("skipped: this user can write into each folder");
    }
    can
}

#[test]
fn a_write_error_of_the_record_prints_one_line_and_the_step_goes_on() {
    let dir = facts("codeumbrella");
    if writes_into_each_folder(&dir) {
        return;
    }
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, LOCKED_FOLDER).unwrap();
    tool(&dir, "check", "echo $$ > bin/check.pid");
    let words = ["--min-free-gb", "0", "run", "a task"];
    let run = finish(spawn(&dir, &words), 60);
    // The guard can then remove the folder, also after a bad result.
    for entry in fs::read_dir(dir.join(".codeumbrella/runs")).unwrap() {
        set_mode(&entry.unwrap().path(), 0o755);
    }
    says(&run, "Status:   Done");
    let record = format!("worker.{}", number_in(&dir, "bin/check.pid"));
    let path = run_dir(&dir, &id(&run)).join(&record);
    let start = format!("cannot write the record {}", path.display());
    let want = format!("{start}: Permission denied (os error 13)");
    let error = String::from_utf8_lossy(&run.stderr);
    let name = format!("/{record}:");
    let told: Vec<&str> = error.lines().filter(|l| l.contains(&name)).collect();
    assert_eq!(told, [want], "{error}");
}

// Group 2: tests that use the `ps` and `pkill` of the computer.

fn has_lock(entry: &fs::DirEntry) -> bool {
    entry.path().join("lock").exists()
}

/// Starts a run whose worker hangs. Gives the id of the run, the number of the
/// command of the run and the number of the worker.
fn active(dir: &Path, cleanup: &mut Cleanup) -> (String, u32, u32) {
    tool(dir, "claude", CLAUDE_HANG);
    active_with_pid(dir, cleanup)
}

fn active_with_pid(dir: &Path, cleanup: &mut Cleanup) -> (String, u32, u32) {
    let runner = spawn(dir, &["--min-free-gb", "0", "run", "a task"]);
    let runner_pid = runner.id();
    cleanup.children.push(runner);
    let runs = dir.join(".codeumbrella/runs");
    let pid_file = dir.join("bin/worker.pid");
    let end = Instant::now() + Duration::from_secs(15);
    while Instant::now() < end {
        let first = fs::read_dir(&runs).ok().and_then(|mut d| d.next());
        let first = first.and_then(Result::ok);
        let pid = fs::read_to_string(&pid_file).unwrap_or_default();
        let worker = pid.trim().parse::<u32>();
        let locked = first.as_ref().is_some_and(has_lock);
        if let (Some(entry), Ok(worker), true) = (first, worker, locked) {
            cleanup.pids.push(worker);
            let id = entry.file_name().to_string_lossy().into_owned();
            return (id, runner_pid, worker);
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("the worker did not start");
}

/// How many times the simulated `claude` ran to the end.
fn calls(dir: &Path) -> usize {
    let entries = fs::read_dir(dir.join("bin")).unwrap();
    let names = entries.filter_map(Result::ok).map(|e| e.file_name());
    let prefix = "claude.";
    let found = names.filter(|n| n.to_string_lossy().starts_with(prefix));
    found.count()
}

#[test]
fn stop_on_an_active_run_ends_the_command_and_its_worker() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, runner, worker) = active(&dir, &mut cleanup);
    let file = run_dir(&dir, &id).join("lock");
    let lock = fs::read_to_string(file).unwrap();
    // Line 2 is the start time.
    let first = lock.lines().next().unwrap_or_default();
    assert_eq!(first, runner.to_string(), "{lock:?}");
    let at = text(&load(&dir, &id), "at");
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    // The test is the parent of the command, so it collects the dead command.
    let end = Instant::now() + Duration::from_secs(5);
    while cleanup.children[0].try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "the command of the run is alive");
        thread::sleep(Duration::from_millis(50));
    }
    assert!(dies(worker), "the worker is alive");
    assert_stopped(&dir, &id, &at);
    shows(&stop, &dir, &id, &at);
}

/// The words of a text. The count of the spaces has no effect.
fn words(text: &str) -> Vec<&str> {
    text.split_whitespace().collect()
}

/// The start value of a live command. On macOS, the actual `ps` gives it.
fn start_of(pid: u32) -> String {
    if cfg!(target_os = "linux") {
        return boot_value(pid);
    }
    let mut ps = Command::new("/bin/ps");
    ps.args(["-o", "lstart=", "-p", &pid.to_string()]);
    let o = ps.env("TZ", "UTC").env("LC_ALL", "C").output().unwrap();
    assert!(o.status.success(), "{}", out(&o));
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

#[test]
fn a_different_start_time_in_the_lock_protects_the_second_run() {
    if skip() {
        return;
    }
    let (first, second) = (setup(), setup());
    let mut cleanup = Cleanup::default();
    let (other, runner, worker) = active(&second, &mut cleanup);
    // The live command wrote its number and its start time.
    let file = run_dir(&second, &other).join("lock");
    let live = fs::read_to_string(&file).unwrap();
    let want = format!("{runner} {}", start_of(runner));
    assert_eq!(words(&live), words(&want));
    // The first run has the same number, from a command of an earlier day.
    let lock = format!("{runner}\nThu Jan  1 00:00:00 2015\n");
    repairs(&first, &lock, runner);
    let (id, at) = running(&first, Some(&lock));
    let stop = finish(spawn(&first, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&first, &id, &at);
    // The second run works as before.
    let ended = cleanup.children[0].try_wait().unwrap();
    assert!(ended.is_none(), "the second run ended: {ended:?}");
    assert!(alive(worker), "the worker of the second run ended");
    assert_eq!(fs::read_to_string(&file).unwrap(), live);
    let status = cu(&second, &["status", &other]);
    says(&status, "Status:   Running");
}

/// A simulated `ps` that gives a different year in each start. On Linux, the
/// actual `ps` gives a different time after each change of the clock.
const PS_CLOCK: &str = r#"text=$(/bin/ps "$@") || exit 1
case "$2" in
    *lstart=*) ;;
    *) printf '%s\n' "$text"; exit ;;
esac
echo >> "$PWD/bin/clock"
count=$(wc -l < "$PWD/bin/clock")
year=$((2000 + count))
printf '%s\n' "$text" | sed "s/[0-9][0-9][0-9][0-9] *\$/$year/""#;

/// Waits until the live command `pid` has its record in the run folder.
fn wait_record(dir: &Path, id: &str, pid: u32) {
    let record = run_dir(dir, id).join(format!("worker.{pid}"));
    let end = Instant::now() + Duration::from_secs(5);
    while !fs::metadata(&record).is_ok_and(|m| m.len() > 0) {
        assert!(Instant::now() < end, "the command has no record");
        thread::sleep(Duration::from_millis(20));
    }
}

/// `status` reads the live run as active. Then `stop` ends it, and after a
/// hard kill `status` ends its worker.
#[test]
#[cfg_attr(not(target_os = "linux"), ignore = "it needs `/proc` of Linux")]
fn a_clock_change_does_not_hide_a_live_command() {
    if skip() {
        return;
    }
    for word in ["stop", "status"] {
        let dir = setup();
        tool(&dir, "ps", PS_CLOCK);
        let mut cleanup = Cleanup::default();
        let (id, runner, worker) = active(&dir, &mut cleanup);
        wait_record(&dir, &id, worker);
        let state = bytes(&dir, &id);
        let shown = cu(&dir, &["status", &id]);
        says(&shown, "Status:   Running");
        assert_eq!(bytes(&dir, &id), state, "{}", out(&shown));
        assert!(alive(runner) && alive(worker), "status ended a command");
        if word == "status" {
            cleanup.children[0].kill().unwrap();
            cleanup.children[0].wait().unwrap();
        }
        let ended = finish(spawn(&dir, &[word, &id]), 30);
        assert!(ended.status.success(), "{word}: {}", out(&ended));
        says(&ended, "Status:   Stopped");
        assert!(dies(worker), "{word}: the worker is alive");
        assert_eq!(records(&dir, &id), Vec::<String>::new(), "{word}");
    }
}

/// A lock of an earlier version has only the number.
#[test]
fn stop_with_only_a_number_in_the_lock_ends_the_command() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, runner, worker) = active(&dir, &mut cleanup);
    let at = text(&load(&dir, &id), "at");
    let lock = run_dir(&dir, &id).join("lock");
    fs::write(lock, runner.to_string()).unwrap();
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    let end = Instant::now() + Duration::from_secs(5);
    while cleanup.children[0].try_wait().unwrap().is_none() {
        assert!(Instant::now() < end, "the command of the run is alive");
        thread::sleep(Duration::from_millis(50));
    }
    assert!(dies(worker), "the worker is alive");
    assert_stopped(&dir, &id, &at);
}

fn check_project(script: &str) -> common::TempDir {
    let dir = setup();
    let sheet = r"start: supervisor_check
steps:
  supervisor_check:
    type: command
    run: [[bin/check]]
";
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    tool(&dir, "check", script);
    dir
}

/// A simulated `git push`. It has a child, and it adds its number to
/// `bin/starts`. It ends good when the file `bin/go` is there, or bad after
/// 30 seconds.
const PUSH: &str = r"sleep 30 &
echo $! > bin/child.pid
echo $$ >> bin/starts
echo $$ > bin/worker.pid
for i in $(seq 600); do
    if test -f bin/go; then kill $!; exit 0; fi
    sleep .05
done
exit 1";

/// The number in a file of the project.
fn number_in(dir: &Path, file: &str) -> u32 {
    let text = fs::read_to_string(dir.join(file)).unwrap();
    text.trim().parse().unwrap()
}

/// The count of the starts of `PUSH`.
fn starts(dir: &Path) -> usize {
    let text = fs::read_to_string(dir.join("bin/starts")).unwrap();
    text.lines().count()
}

/// The records of workers and commands in the run folder.
fn records(dir: &Path, id: &str) -> Vec<String> {
    let files = listing(&run_dir(dir, id)).into_iter();
    let names = files.map(|(name, _)| name);
    names.filter(|n| n.starts_with("worker.")).collect()
}

/// A run whose supervisor got a hard kill while `PUSH` works. Gives the id,
/// the number of `PUSH` and the number of its child.
fn killed_push(dir: &Path, cleanup: &mut Cleanup) -> (String, u32, u32) {
    let (id, _, push) = active_with_pid(dir, cleanup);
    let child = number_in(dir, "bin/child.pid");
    cleanup.pids.push(child);
    // The record comes a short time after the start of the command.
    wait_record(dir, &id, push);
    cleanup.children[0].kill().unwrap();
    cleanup.children[0].wait().unwrap();
    assert!(alive(push) && alive(child), "the kill ended the command");
    assert_eq!(starts(dir), 1);
    (id, push, child)
}

#[test]
fn status_ends_the_command_of_a_step_after_a_hard_kill() {
    if skip() {
        return;
    }
    let dir = check_project(PUSH);
    let mut cleanup = Cleanup::default();
    let (id, push, child) = killed_push(&dir, &mut cleanup);
    let status = finish(spawn(&dir, &["status", &id]), 30);
    assert!(status.status.success(), "{}", out(&status));
    says(&status, "Repaired: the command of this run was dead.");
    says(&status, "Status:   Stopped");
    assert!(dies(push), "the command of the step is alive");
    assert!(dies(child), "the child of the command is alive");
    assert_eq!(records(&dir, &id), Vec::<String>::new());
    // The step then starts one time.
    fs::write(dir.join("bin/go"), "").unwrap();
    let resume = finish(spawn(&dir, &["resume", &id]), 30);
    assert!(resume.status.success(), "{}", out(&resume));
    says(&resume, "Status:   Done");
    assert_eq!(starts(&dir), 2);
    assert_eq!(records(&dir, &id), Vec::<String>::new());
}

#[test]
fn resume_after_a_hard_kill_starts_only_one_command() {
    if skip() {
        return;
    }
    let dir = check_project(PUSH);
    let mut cleanup = Cleanup::default();
    let (id, push, child) = killed_push(&dir, &mut cleanup);
    cleanup.children.push(spawn(&dir, &["resume", &id]));
    let end = Instant::now() + Duration::from_secs(20);
    while starts(&dir) < 2 {
        assert!(Instant::now() < end, "resume did not start the step");
        thread::sleep(Duration::from_millis(20));
    }
    // The first command ended before the second one started.
    let both = alive(push) || alive(child);
    // `PUSH` writes this file last, so wait until it has the new number.
    while number_text(&dir) == push.to_string() {
        assert!(Instant::now() < end, "no number of the second command");
        thread::sleep(Duration::from_millis(20));
    }
    cleanup.pids.push(number_in(&dir, "bin/worker.pid"));
    cleanup.pids.push(number_in(&dir, "bin/child.pid"));
    assert!(!both, "two commands of the step work at the same time");
    fs::write(dir.join("bin/go"), "").unwrap();
    let resume = finish(cleanup.children.pop().unwrap(), 30);
    assert!(resume.status.success(), "{}", out(&resume));
    says(&resume, "Status:   Done");
    assert_eq!(starts(&dir), 2);
}

/// The text of `bin/worker.pid`. An empty file reads as the first number,
/// because a new command makes the file empty before it writes.
fn number_text(dir: &Path) -> String {
    let text = fs::read_to_string(dir.join("bin/worker.pid")).unwrap();
    if !text.trim().is_empty() {
        return text.trim().to_owned();
    }
    let starts = fs::read_to_string(dir.join("bin/starts")).unwrap();
    starts.lines().next().unwrap_or_default().to_owned()
}

#[test]
fn a_failed_process_listing_releases_the_paused_runner() {
    if skip() {
        return;
    }
    let dir = check_project(CLAUDE_HANG);
    tool(
        &dir,
        "ps",
        r#"case " $* " in
    *" -A "*) exit 2 ;;
esac
exec /bin/ps "$@""#,
    );
    let mut cleanup = Cleanup::default();
    let (id, runner, child) = active_with_pid(&dir, &mut cleanup);
    let failed = finish(spawn(&dir, &["stop", &id]), 20);
    assert!(!failed.status.success(), "{}", out(&failed));
    says(&failed, "cannot inspect processes with ps");
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        let state = Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", &runner.to_string()])
            .output()
            .unwrap();
        assert!(state.status.success());
        if !String::from_utf8_lossy(&state.stdout)
            .trim()
            .starts_with('T')
        {
            break;
        }
        assert!(
            Instant::now() < end,
            "the runner stayed paused after the stop error"
        );
        thread::sleep(Duration::from_millis(20));
    }
    assert!(alive(child));
    assert!(run_dir(&dir, &id).join("lock").exists());

    fs::remove_file(dir.join("bin/ps")).unwrap();
    let retry = finish(spawn(&dir, &["stop", &id]), 20);
    assert!(retry.status.success(), "{}", out(&retry));
    assert!(dies(child));
    assert_stopped(&dir, &id, "supervisor_check");
}

#[test]
fn stop_ends_the_child_of_a_supervisor_check() {
    if skip() {
        return;
    }
    let dir = setup();
    let sheet = r"start: supervisor_check
steps:
  supervisor_check:
    type: command
    run: [[bin/supervisor-check]]
";
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    tool(
        &dir,
        "supervisor-check",
        r"sh -c 'echo $$ > bin/worker.pid; exec sleep 30' &
wait",
    );
    let mut cleanup = Cleanup::default();
    let (id, _, child) = active_with_pid(&dir, &mut cleanup);
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    assert!(dies(child), "the check child is alive");
    assert_stopped(&dir, &id, "supervisor_check");
}

#[test]
fn stop_ends_a_child_started_after_the_first_process_listing() {
    if skip() {
        return;
    }
    let dir = check_project(
        r"echo $$ > bin/worker.pid
while test ! -f bin/proceed; do sleep .02; done
sleep 30 &
echo $! > bin/child.pid
wait",
    );
    tool(
        &dir,
        "ps",
        r#"case " $* " in
    *" -A "*)
        if test ! -f bin/first-list; then
            /bin/ps "$@" > bin/first-list || exit $?
            : > bin/proceed
            for i in $(seq 200); do
                if test -s bin/child.pid; then cat bin/first-list; exit; fi
                sleep .01
            done
            exit 1
        fi ;;
esac
exec /bin/ps "$@""#,
    );
    let mut cleanup = Cleanup::default();
    let (id, _, _) = active_with_pid(&dir, &mut cleanup);
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    let child: u32 = fs::read_to_string(dir.join("bin/child.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    cleanup.pids.push(child);
    let first = fs::read_to_string(dir.join("bin/first-list")).unwrap();
    assert!(
        !first
            .lines()
            .any(|row| row.split_whitespace().next() == Some(&child.to_string()))
    );
    assert!(stop.status.success(), "{}", out(&stop));
    assert!(
        dies(child),
        "a child that started after the first process listing is alive"
    );
    assert_stopped(&dir, &id, "supervisor_check");
}

#[test]
fn stop_ends_recorded_children_after_their_parent_exits() {
    reparented_stop(false);
}

#[test]
fn retry_ends_recorded_children_after_a_later_listing_fails() {
    reparented_stop(true);
}

fn reparented_stop(fail_scan: bool) {
    if skip() {
        return;
    }
    let dir = check_project(
        r"sleep 30 &
echo $! > bin/child-one.pid
sleep 30 &
echo $! > bin/child-two.pid
echo $$ > bin/worker.pid
while test ! -f bin/leave; do sleep .02; done",
    );
    if fail_scan {
        fs::write(dir.join("bin/fail-once"), "").unwrap();
    }
    tool(
        &dir,
        "ps",
        r#"case " $* " in
    *" -A "*)
        if test ! -f bin/first-list; then
            /bin/ps "$@" > bin/first-list || exit $?
            : > bin/leave
            parent=$(cat bin/worker.pid)
            for i in $(seq 200); do
                state=$(/bin/ps -o stat= -p "$parent")
                case $state in Z*|"") cat bin/first-list; exit ;; esac
                sleep .01
            done
            exit 1
        fi
        if test -f bin/fail-once; then
            rm bin/fail-once
            exit 2
        fi ;;
esac
exec /bin/ps "$@""#,
    );
    let mut cleanup = Cleanup::default();
    let (id, _, parent) = active_with_pid(&dir, &mut cleanup);
    let children = ["bin/child-one.pid", "bin/child-two.pid"].map(|file| {
        fs::read_to_string(dir.join(file))
            .unwrap()
            .trim()
            .parse::<u32>()
            .unwrap()
    });
    cleanup.pids.extend(children);
    let first = finish(spawn(&dir, &["stop", &id]), 30);
    let stop = if fail_scan {
        assert!(!first.status.success(), "{}", out(&first));
        says(&first, "cannot inspect processes with ps");
        for child in children {
            let receipt = run_dir(&dir, &id).join(format!("stop.{child}"));
            assert!(receipt.is_file() && alive(child));
        }
        finish(spawn(&dir, &["stop", &id]), 30)
    } else {
        first
    };
    let list = fs::read_to_string(dir.join("bin/first-list")).unwrap();
    let pids: Vec<_> = list
        .lines()
        .filter_map(|row| row.split_whitespace().next()?.parse::<u32>().ok())
        .collect();
    assert!(pids.contains(&parent) && children.iter().all(|child| pids.contains(child)));
    assert!(stop.status.success(), "{}", out(&stop));
    assert!(
        children.into_iter().all(dies),
        "a reparented check command is alive"
    );
    assert_stopped(&dir, &id, "supervisor_check");
}

#[test]
fn a_timed_out_stop_keeps_the_lock_until_its_child_ends() {
    if skip() {
        return;
    }
    let dir = setup();
    let sheet = r"start: supervisor_check
steps:
  supervisor_check:
    type: command
    run: [[bin/check]]
";
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    tool(
        &dir,
        "check",
        r#"sh -c '
trap "" TERM
trap "trap - TERM; : > bin/allow-stop" USR1
echo $$ > bin/worker.pid
while :; do sleep 1; done
' &
wait"#,
    );
    let mut cleanup = Cleanup::default();
    let (id, _, child) = active_with_pid(&dir, &mut cleanup);
    let stop = command(&dir, &["stop", &id])
        .env("TZ", "UTC")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let receipt = run_dir(&dir, &id).join(format!("stop.{child}"));
    let end = Instant::now() + Duration::from_secs(4);
    while !receipt.exists() {
        assert!(Instant::now() < end, "stop did not record the child");
        thread::sleep(Duration::from_millis(20));
    }
    says(&cu(&dir, &["status", &id]), "Status:   Running");
    let stop = finish(stop, 20);
    assert!(!stop.status.success(), "{}", out(&stop));
    says(&stop, "did not end in 10 seconds");
    assert!(alive(child));

    let status = command(&dir, &["status", &id])
        .env("TZ", "America/Los_Angeles")
        .output()
        .unwrap();
    assert!(status.status.success(), "{}", out(&status));
    says(&status, "Status:   Running");
    assert!(run_dir(&dir, &id).join("lock").exists());
    let resume = cu(&dir, &["resume", &id]);
    assert!(!resume.status.success(), "{}", out(&resume));
    says(&resume, "a different command works on this run");

    // A runner that ends on its own may have already written Stopped and released its lock.
    set_status(&dir, &id, "Stopped");
    fs::remove_file(run_dir(&dir, &id).join("lock")).unwrap();
    let status = cu(&dir, &["status", &id]);
    assert!(!status.status.success(), "{}", out(&status));
    says(&status, "the run still has commands to stop");
    let resume = cu(&dir, &["resume", &id]);
    assert!(!resume.status.success(), "{}", out(&resume));
    says(&resume, "the run still has commands to stop");

    let restore = Command::new("kill")
        .args(["-USR1", &child.to_string()])
        .status()
        .unwrap();
    assert!(restore.success());
    let end = Instant::now() + Duration::from_secs(4);
    while !dir.join("bin/allow-stop").exists() {
        assert!(
            Instant::now() < end,
            "the child did not restore its signal handler"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let retry = finish(spawn(&dir, &["stop", &id]), 20);
    assert!(retry.status.success(), "{}", out(&retry));
    assert!(dies(child));
    assert_stopped(&dir, &id, "supervisor_check");
}

#[test]
fn resume_after_stop_starts_the_same_step_again() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, _, _) = active(&dir, &mut cleanup);
    let at = text(&load(&dir, &id), "at");
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    assert_stopped(&dir, &id, &at);
    tool(&dir, "claude", CLAUDE);
    let resume = finish(spawn(&dir, &["resume", &id]), 60);
    assert!(resume.status.success(), "{}", out(&resume));
    says(&resume, "Status:   Waiting");
    assert_eq!(calls(&dir), 1, "the worker of the step did not start again");
}

#[test]
fn stop_does_not_end_a_live_command_that_is_not_codeumbrella() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let (id, at) = running(&dir, Some(&pid.to_string()));
    let stop = finish(spawn(&dir, &["stop", &id]), 30);
    assert!(stop.status.success(), "{}", out(&stop));
    assert!(alive(pid), "the sleep was ended");
    assert_stopped(&dir, &id, &at);
}
