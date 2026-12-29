//! Tests of the repair after a kill. The next command for a run ends the
//! workers that stay, removes `lock` and writes Stopped. They start the real
//! command with a simulated `claude`. No worker, no network.
//!
//! The last four tests use `ps` and `pkill`. A sandbox blocks them.
//! There, each of these tests prints one line and ends good.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Lock;
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::Duration;
use std::{env, fs};

const REPAIRED: &str = "Repaired: the command of this run was dead.";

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
    let dir = common::temp_folder("repair");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    dir
}

fn tool(dir: &Path, name: &str, script: &str) {
    let text = format!("#!/bin/sh\n{script}\n");
    common::put_tool(&dir.join("bin"), name, &text);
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
    command.env("CU_DATA", &tools);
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

fn lacks(o: &Output, needle: &str) {
    assert!(!out(o).contains(needle), "{}", out(o));
}

const CLAUDE: &str = r#"echo called > "$CU_DATA/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `claude` that writes its number and then waits 600 seconds.
const CLAUDE_HANG: &str = r#"echo $$ > "$CU_DATA/worker.pid"
exec sleep 600"#;

/// A simulated `ps` that gives an error and no text.
const PS_BAD: &str = "echo 'ps: operation not permitted' >&2\nexit 1";

/// A simulated `ps` that gives a start time that no file has.
const PS_OTHER: &str =
    "case $* in\n*lstart*) echo Mon Jan 1 00:00:00 2001;;\n*) echo S sleep;;\nesac";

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
    provider: claude
    model: m
    effort: low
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

fn save(dir: &Path, id: &str, value: &Value) {
    let text = serde_json::to_vec_pretty(value).unwrap();
    fs::write(run_dir(dir, id).join("state.json"), text).unwrap();
}

fn set_status(dir: &Path, id: &str, status: &str) {
    let mut value = load(dir, id);
    value["status"] = Value::String(status.to_owned());
    save(dir, id, &value);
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

/// The names of the files `worker.<number>` in a folder.
fn worker_files(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let name = entry.unwrap().file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("worker.") {
            found.push(name);
        }
    }
    found
}

/// The names of the files in a folder, with no sizes.
fn names(dir: &Path) -> Vec<String> {
    listing(dir).into_iter().map(|(name, _)| name).collect()
}

/// A run that waits at the question. Gives the id.
fn waiting(dir: &Path) -> String {
    let run = cu(dir, &["--min-free-gb", "0", "run", "a task"]);
    says(&run, "Status:   Waiting");
    id(&run)
}

/// A run with this status and this text in `lock`. Gives the id and `at`.
fn with_lock(dir: &Path, status: &str, lock: &str) -> (String, String) {
    let id = waiting(dir);
    set_status(dir, &id, status);
    fs::write(run_dir(dir, &id).join("lock"), lock).unwrap();
    let at = text(&load(dir, &id), "at");
    assert_ne!(at, "");
    (id, at)
}

/// A run that says Running, with a dead number in `lock`.
fn dead_run(dir: &Path) -> (String, String) {
    with_lock(dir, "Running", &dead_number())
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

/// Waits until a command is dead.
fn dies(pid: u32) {
    let what = format!("the end of the command {pid}");
    common::wait_for(common::SILENCE, &what, || 0, || !alive(pid));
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
    let child = Command::new("sleep").arg("600").spawn().unwrap();
    let pid = child.id();
    cleanup.children.push(child);
    pid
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

/// The notebook says Stopped with the note of the repair, and `at` is the same.
fn assert_repaired(dir: &Path, id: &str, at: &str) {
    let value = load(dir, id);
    let note = format!("The command of the run ended at the step {at} with no result.");
    assert_eq!(text(&value, "status"), "Stopped", "{value}");
    assert_eq!(text(&value, "note"), note, "{value}");
    assert_eq!(text(&value, "at"), at, "{value}");
    assert!(!run_dir(dir, id).join("lock").exists(), "the lock is there");
}

/// The output of a command that repaired a run.
fn shows_repair(o: &Output, id: &str) {
    assert!(o.status.success(), "{}", out(o));
    says(o, REPAIRED);
    says(o, "Status:   Stopped");
    says(o, &format!("To continue: codeumbrella resume {id}"));
}

// Group 1: tests that work in a sandbox and outside it. The simulated `ps`
// lets them run in a sandbox. A test that uses the actual `ps` and `pgrep`
// calls `skip`, so it skips there.

#[test]
fn status_with_an_id_repairs_a_run_with_a_dead_command() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let status = cu(&dir, &["status", &id]);
    shows_repair(&status, &id);
    assert_repaired(&dir, &id, &at);
}

#[test]
fn status_with_no_id_repairs_the_newest_run() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let status = cu(&dir, &["status"]);
    shows_repair(&status, &id);
    assert_repaired(&dir, &id, &at);
}

#[test]
fn status_wait_repairs_a_run_with_a_dead_command_and_shows_it() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let wait = common::finish(spawn(&dir, &["status", "--wait", &id]));
    shows_repair(&wait, &id);
    assert_repaired(&dir, &id, &at);
    lacks(&wait, "is dead");
}

#[test]
fn a_second_status_after_the_repair_prints_no_repair_line() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    assert!(cu(&dir, &["status", &id]).status.success());
    let state = bytes(&dir, &id);
    let again = cu(&dir, &["status", &id]);
    assert!(again.status.success(), "{}", out(&again));
    lacks(&again, REPAIRED);
    says(&again, "Status:   Stopped");
    assert_eq!(bytes(&dir, &id), state);
    assert_repaired(&dir, &id, &at);
}

#[test]
fn resume_repairs_first_and_then_starts_the_same_step_again() {
    let dir = setup();
    let (id, _) = dead_run(&dir);
    let mut value = load(&dir, &id);
    value["at"] = Value::String("one".to_owned());
    save(&dir, &id, &value);
    let before = fs::read_dir(dir.join("bin")).unwrap().count();
    let resume = cu(&dir, &["resume", &id]);
    assert!(resume.status.success(), "{}", out(&resume));
    says(&resume, REPAIRED);
    says(&resume, "Status:   Waiting");
    lacks(&resume, "different command");
    let after = fs::read_dir(dir.join("bin")).unwrap().count();
    assert_eq!(after, before + 1, "the worker of the step did not start");
    assert!(!run_dir(&dir, &id).join("lock").exists());
}

#[test]
fn answer_on_a_waiting_run_with_a_dead_command_removes_the_lock_and_goes_on() {
    let dir = setup();
    let (id, at) = with_lock(&dir, "Waiting", &dead_number());
    let answer = cu(&dir, &["answer", &id, &at, "yes"]);
    assert!(answer.status.success(), "{}", out(&answer));
    let value = load(&dir, &id);
    assert_ne!(text(&value, "status"), "Stopped", "{value}");
    assert!(
        !text(&value, "note").contains("ended at the step"),
        "{value}"
    );
    assert!(!run_dir(&dir, &id).join("lock").exists());
}

#[test]
fn answer_on_a_running_run_repairs_it_and_then_has_no_open_question() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let answer = cu(&dir, &["answer", &id, &at, "yes"]);
    assert!(!answer.status.success(), "{}", out(&answer));
    says(&answer, "no open question");
    assert_repaired(&dir, &id, &at);
}

#[test]
fn a_dead_lock_on_a_done_run_is_removed_and_the_notebook_stays() {
    let dir = setup();
    let (id, _) = with_lock(&dir, "Done", &dead_number());
    let state = bytes(&dir, &id);
    let status = cu(&dir, &["status", &id]);
    assert!(status.status.success(), "{}", out(&status));
    assert!(!run_dir(&dir, &id).join("lock").exists());
    assert_eq!(bytes(&dir, &id), state);
}

#[test]
fn status_with_an_empty_lock_changes_no_file() {
    let dir = setup();
    let (id, _) = with_lock(&dir, "Running", "");
    let folder = run_dir(&dir, &id);
    let (state, files) = (bytes(&dir, &id), listing(&folder));
    let status = cu(&dir, &["status", &id]);
    assert!(status.status.success(), "{}", out(&status));
    lacks(&status, REPAIRED);
    assert_eq!(bytes(&dir, &id), state);
    assert_eq!(listing(&folder), files);
    assert!(folder.join("lock").exists());
}

// The write of `lock` on a full disk. A size limit of 0 for each file gives
// the same write error.

/// The shell ignores the signal of the size limit. A write then gives the
/// error `File too large`, and the command goes on.
const NO_SIGNAL: &str = "trap '' XFSZ;";

/// The number of the signal of the size limit, on macOS.
const XFSZ: i32 = 25;

/// The words that say that a different command has the run.
const NOT_THE_CAUSE: [&str; 4] = [
    "different command",
    "another command",
    "has a file lock",
    "remove the file",
];

/// Starts the command `args` with a size limit of 0 for each file that it
/// writes. With `NO_SIGNAL` in `first`, each write gives an error. With an
/// empty `first`, the first write ends the command, as a sudden stop does.
fn full_disk(dir: &Path, first: &str, args: &[&str]) -> Output {
    let limit = "ulimit -c 0; ulimit -f 0 && exec \"$0\" \"$@\"";
    let text = format!("{first} {limit}");
    let bin = dir.join("bin").display().to_string();
    let old = env::var("PATH").unwrap();
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", text.as_str()]);
    shell.arg(env!("CARGO_BIN_EXE_codeumbrella")).args(args);
    shell.current_dir(dir).env("PATH", format!("{bin}:{old}"));
    shell.output().unwrap()
}

#[test]
fn a_full_disk_gives_the_cause_and_leaves_no_lock() {
    let dir = setup();
    let id = waiting(&dir);
    let at = text(&load(&dir, &id), "at");
    let folder = run_dir(&dir, &id);
    let rows = [
        ("Waiting", "answer"),
        ("Waiting", "stop"),
        ("Stopped", "resume"),
        ("Stopped", "requeue"),
        ("Stopped", "clean"),
    ];
    for (status, word) in rows {
        set_status(&dir, &id, status);
        let (state, files) = (bytes(&dir, &id), listing(&folder));
        let mut args = vec![word, id.as_str()];
        if word == "answer" {
            args.extend([at.as_str(), "yes"]);
        }
        let o = full_disk(&dir, NO_SIGNAL, &args);
        let all = out(&o);
        // `clean` tells the error in a line and goes on with the next run.
        assert_eq!(o.status.success(), word == "clean", "{word}: {all}");
        let path = folder.join("lock").display().to_string();
        let mut lines = all.lines();
        let told = lines.any(|l| l.contains(&path) && l.contains("File too large"));
        assert!(told, "{word}: no line with {path} and the cause: {all}");
        for words in NOT_THE_CAUSE {
            assert!(!all.contains(words), "{word}: {words:?}: {all}");
        }
        assert_eq!(listing(&folder), files, "{word}: {all}");
        assert_eq!(bytes(&dir, &id), state, "{word}: {all}");
    }
    // With free space, the run goes on.
    set_status(&dir, &id, "Waiting");
    let answer = cu(&dir, &["answer", &id, &at, "yes"]);
    assert!(answer.status.success(), "{}", out(&answer));
    says(&answer, "Status:   Done");
}

#[test]
fn a_sudden_stop_in_the_write_of_the_lock_does_not_stop_the_next_command() {
    let dir = setup();
    let id = waiting(&dir);
    let at = text(&load(&dir, &id), "at");
    let words = ["answer", id.as_str(), at.as_str(), "yes"];
    let ended = full_disk(&dir, "", &words);
    let signal = ended.status.signal();
    assert_eq!(signal, Some(XFSZ), "{}", out(&ended));
    let lock = run_dir(&dir, &id).join("lock");
    assert!(!lock.exists(), "a lock with no text is there");
    let answer = cu(&dir, &words);
    assert!(answer.status.success(), "{}", out(&answer));
    says(&answer, "Status:   Done");
    assert!(!lock.exists(), "the lock stays");
}

/// A kill can leave the second file `lock.<number>`, also as a second name
/// of `lock`. A new command can get the same number.
#[test]
fn a_second_file_with_the_same_number_does_no_harm() {
    let dir = common::temp_folder("second-file");
    let number = std::process::id().to_string();
    let second = dir.join(format!("lock.{number}"));
    let path = dir.join("lock");
    fs::write(&second, "an earlier text").unwrap();
    fs::hard_link(&second, &path).unwrap();
    // The lock of the earlier command stays as it is.
    let error = Lock::take(&dir).unwrap_err();
    let error = format!("{error:#}");
    let want = "a different command works on this run";
    assert!(error.contains(want), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "an earlier text");
    assert_eq!(names(&dir), ["lock"], "{error}");
    // With no lock, the second file of before has no effect.
    fs::rename(&path, &second).unwrap();
    let lock = Lock::take(&dir).unwrap();
    let held = fs::read_to_string(&path).unwrap();
    assert_eq!(held.lines().next(), Some(number.as_str()), "{held:?}");
    assert_eq!(names(&dir), ["lock"], "{held:?}");
    drop(lock);
    assert_eq!(names(&dir), Vec::<String>::new());
}

fn ps_fails_and_nothing_changes(args: &[&str]) {
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    let (id, _) = with_lock(&dir, "Running", &pid.to_string());
    tool(&dir, "ps", PS_BAD);
    let folder = run_dir(&dir, &id);
    let (state, files) = (bytes(&dir, &id), listing(&folder));
    let mut words = args.to_vec();
    words.push(&id);
    let o = cu(&dir, &words);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(out(&o).to_lowercase().contains("sandbox"), "{}", out(&o));
    assert_eq!(bytes(&dir, &id), state);
    assert_eq!(listing(&folder), files);
    assert!(alive(pid), "the sleep was ended");
}

#[test]
fn status_with_a_live_number_and_a_ps_that_fails_changes_no_file() {
    ps_fails_and_nothing_changes(&["status"]);
}

#[test]
fn resume_with_a_live_number_and_a_ps_that_fails_changes_no_file() {
    ps_fails_and_nothing_changes(&["resume"]);
}

#[test]
fn the_repair_removes_a_worker_file_with_a_dead_number() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let file = format!("worker.{}", dead_number());
    let path = run_dir(&dir, &id).join(&file);
    fs::write(&path, "Mon Jan  1 00:00:00 2001\n").unwrap();
    let status = cu(&dir, &["status", &id]);
    shows_repair(&status, &id);
    assert!(!path.exists(), "the worker file is there");
    assert_repaired(&dir, &id, &at);
}

#[test]
fn the_repair_keeps_a_live_command_with_a_different_start_time() {
    let dir = setup();
    let (id, at) = dead_run(&dir);
    let mut cleanup = Cleanup::default();
    let pid = sleeper(&mut cleanup);
    tool(&dir, "ps", PS_OTHER);
    let path = run_dir(&dir, &id).join(format!("worker.{pid}"));
    fs::write(&path, "Thu Jan  1 00:00:00 1970\n").unwrap();
    let status = cu(&dir, &["status", &id]);
    shows_repair(&status, &id);
    assert!(!path.exists(), "the worker file is there");
    assert!(alive(pid), "the sleep was ended");
    assert_repaired(&dir, &id, &at);
}

// Group 2: tests that use the `ps` and `pkill` of the computer.

/// Starts a run whose worker hangs. Gives the id of the run, the number of the
/// command of the run and the number of the worker.
fn active(dir: &Path, cleanup: &mut Cleanup) -> (String, u32, u32) {
    tool(dir, "claude", CLAUDE_HANG);
    let runner = spawn(dir, &["--min-free-gb", "0", "run", "a task"]);
    let runner_pid = runner.id();
    cleanup.children.push(runner);
    let runs = dir.join(".codeumbrella/runs");
    let pid_file = dir.join("bin/worker.pid");
    let mut found = None;
    let started = || {
        let first = fs::read_dir(&runs).ok().and_then(|mut d| d.next());
        let first = first.and_then(Result::ok);
        let pid = fs::read_to_string(&pid_file).unwrap_or_default();
        let worker = pid.trim().parse::<u32>();
        if let (Some(entry), Ok(worker)) = (first, worker) {
            let folder = entry.path();
            let marked = folder.join(format!("worker.{worker}")).exists();
            if folder.join("lock").exists() && marked {
                cleanup.pids.push(worker);
                let id = entry.file_name().to_string_lossy().into_owned();
                found = Some((id, runner_pid, worker));
                return true;
            }
        }
        false
    };
    common::wait_for(common::SILENCE, "the start of the worker", || 0, started);
    found.unwrap()
}

/// Waits until the test collects the dead command of the run.
fn collect(cleanup: &mut Cleanup) {
    let mut ended = || cleanup.children[0].try_wait().unwrap().is_some();
    common::wait_for(common::SILENCE, "the end of the run", || 0, &mut ended);
}

#[test]
fn status_ends_the_worker_that_stays_after_a_hard_kill_of_the_run_command() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, runner, worker) = active(&dir, &mut cleanup);
    let folder = run_dir(&dir, &id);
    let at = text(&load(&dir, &id), "at");
    let mut kill = Command::new("kill");
    kill.args(["-9", &runner.to_string()]);
    assert!(kill.status().unwrap().success());
    collect(&mut cleanup);
    assert!(alive(worker), "the worker ended with its parent");
    assert!(folder.join("lock").exists());
    let status = common::finish(spawn(&dir, &["status", &id]));
    shows_repair(&status, &id);
    dies(worker);
    assert!(worker_files(&folder).is_empty(), "a worker file is there");
    assert_repaired(&dir, &id, &at);
}

/// The record of this worker has the start time of `ps`.
#[test]
fn resume_repairs_a_worker_whose_child_exits_after_the_process_listing() {
    if skip() {
        return;
    }
    let dir = setup();
    let (id, _) = dead_run(&dir);
    let mut state = load(&dir, &id);
    state["at"] = Value::String("one".to_owned());
    save(&dir, &id, &state);

    let mut cleanup = Cleanup::default();
    let mut worker = Command::new("sh")
        .args(["-c", "sleep 600 & echo $!; wait"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let parent = worker.id().to_string();
    let mut child = String::new();
    let output = worker.stdout.take().unwrap();
    cleanup.children.push(worker);
    BufReader::new(output).read_line(&mut child).unwrap();
    let child = child.trim().parse::<u32>().unwrap();
    cleanup.pids.push(child);
    fs::write(dir.join("bin/child.pid"), child.to_string()).unwrap();
    let stamp = Command::new("/bin/ps")
        .args(["-o", "lstart=", "-p", &parent])
        .output()
        .unwrap();
    assert!(stamp.status.success());
    let folder = run_dir(&dir, &id);
    fs::write(folder.join(format!("worker.{parent}")), stamp.stdout).unwrap();

    tool(
        &dir,
        "ps",
        r#"child=$(cat bin/child.pid)
if test "$3" = "-A"; then
    /bin/ps "$@" > bin/listing || exit $?
    kill -TERM "$child" || exit $?
    for i in $(seq 12000); do
        state=$(/bin/ps -o stat= -p "$child")
        case $state in Z*|"") cat bin/listing; exit ;; esac
        sleep .01
    done
    exit 1
fi
exec /bin/ps "$@""#,
    );
    let resumed = common::finish(spawn(&dir, &["resume", &id]));
    let listing = fs::read_to_string(dir.join("bin/listing")).unwrap();
    assert!(listing.lines().any(|row| {
        row.split_whitespace().next().and_then(|id| id.parse().ok()) == Some(child)
    }));
    assert!(resumed.status.success(), "{}", out(&resumed));
    says(&resumed, REPAIRED);
    says(&resumed, "Status:   Waiting");
    assert!(!folder.join(format!("stop.{child}")).exists());
}

#[test]
fn stop_on_an_active_run_removes_the_worker_files() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, _, worker) = active(&dir, &mut cleanup);
    let stop = common::finish(spawn(&dir, &["stop", &id]));
    assert!(stop.status.success(), "{}", out(&stop));
    collect(&mut cleanup);
    dies(worker);
    let folder = run_dir(&dir, &id);
    assert!(worker_files(&folder).is_empty(), "a worker file is there");
    assert!(!folder.join("lock").exists());
}

#[test]
fn a_worker_file_has_the_start_time_of_the_worker() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, _, worker) = active(&dir, &mut cleanup);
    let file = run_dir(&dir, &id).join(format!("worker.{worker}"));
    let held = fs::read_to_string(file).unwrap();
    let mut ps = Command::new("ps");
    ps.args(["-o", "lstart=", "-p", &worker.to_string()]);
    let shown = String::from_utf8(ps.output().unwrap().stdout).unwrap();
    assert_ne!(shown.trim(), "");
    assert_eq!(held.trim(), shown.trim());
}

#[test]
fn status_changes_no_file_while_a_live_codeumbrella_has_the_lock() {
    if skip() {
        return;
    }
    let dir = setup();
    let mut cleanup = Cleanup::default();
    let (id, runner, worker) = active(&dir, &mut cleanup);
    let folder = run_dir(&dir, &id);
    let (state, files) = (bytes(&dir, &id), names(&folder));
    let status = common::finish(spawn(&dir, &["status", &id]));
    assert!(status.status.success(), "{}", out(&status));
    lacks(&status, REPAIRED);
    assert_eq!(bytes(&dir, &id), state);
    assert_eq!(names(&folder), files);
    assert!(folder.join("lock").exists());
    assert!(alive(runner), "the command of the run was ended");
    assert!(alive(worker), "the worker was ended");
}

// Group 3: a Running run with no `lock`. A live command always has a lock,
// so only an old notebook and an old or missing heartbeat mean a dead run.

/// A run that says Running, with no `lock` and a notebook that is `old` seconds old.
fn lockless_run(dir: &Path, old: u64) -> (String, String) {
    let (id, at) = with_lock(dir, "Running", "");
    let folder = run_dir(dir, &id);
    fs::remove_file(folder.join("lock")).unwrap();
    set_age(&folder.join("state.json"), old);
    (id, at)
}

/// Makes the change time of a file `seconds` older than now.
fn set_age(path: &Path, seconds: u64) {
    let time = std::time::SystemTime::now() - Duration::from_secs(seconds);
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(time).unwrap();
}

/// The `event` and `why` of each line of `events.jsonl`.
fn events(dir: &Path, id: &str) -> Vec<(String, String)> {
    let file = fs::read_to_string(run_dir(dir, id).join("events.jsonl")).unwrap();
    let lines = file
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap());
    lines
        .map(|v| (text(&v, "event"), text(&v, "why")))
        .collect()
}

#[test]
fn a_running_run_with_no_lock_and_no_heartbeat_is_stopped() {
    let dir = setup();
    let (id, at) = lockless_run(&dir, 3600);
    let status = cu(&dir, &["status", &id]);
    shows_repair(&status, &id);
    assert_repaired(&dir, &id, &at);
    let found = events(&dir, &id);
    assert!(
        found.contains(&("repaired".into(), String::new())),
        "{found:?}"
    );
    assert!(
        found.contains(&("stopped".into(), "kill".into())),
        "{found:?}"
    );
}

#[test]
fn a_running_run_with_no_lock_and_an_old_heartbeat_is_stopped() {
    let dir = setup();
    let (id, at) = lockless_run(&dir, 3600);
    let alive = run_dir(&dir, &id).join("alive");
    fs::write(&alive, "1").unwrap();
    set_age(&alive, 3600);
    let status = cu(&dir, &["status", &id]);
    shows_repair(&status, &id);
    assert_repaired(&dir, &id, &at);
    assert!(!alive.exists(), "the old heartbeat is still there");
}

#[test]
fn a_running_run_with_no_lock_and_a_fresh_heartbeat_stays_running() {
    let dir = setup();
    let (id, _) = lockless_run(&dir, 3600);
    fs::write(run_dir(&dir, &id).join("alive"), "1").unwrap();
    let state = bytes(&dir, &id);
    let status = cu(&dir, &["status", &id]);
    assert!(status.status.success(), "{}", out(&status));
    lacks(&status, REPAIRED);
    assert_eq!(bytes(&dir, &id), state);
}

#[test]
fn a_running_run_with_no_lock_and_a_fresh_notebook_stays_running() {
    // A command that starts a run writes the notebook, then takes the lock.
    let dir = setup();
    let (id, _) = lockless_run(&dir, 0);
    let state = bytes(&dir, &id);
    let status = cu(&dir, &["status", &id]);
    assert!(status.status.success(), "{}", out(&status));
    lacks(&status, REPAIRED);
    assert_eq!(bytes(&dir, &id), state);
}

#[test]
fn a_waiting_run_with_no_lock_is_not_repaired() {
    let dir = setup();
    let id = waiting(&dir);
    set_age(&run_dir(&dir, &id).join("state.json"), 3600);
    let state = bytes(&dir, &id);
    let status = cu(&dir, &["status", &id]);
    lacks(&status, REPAIRED);
    assert_eq!(bytes(&dir, &id), state);
}

/// A kill gives the run of a task no note. The status of its goal still tells
/// why the task waits.
#[test]
fn the_status_of_a_goal_tells_the_cause_of_a_killed_task_run() {
    let dir = setup();
    let (task, _) = dead_run(&dir);
    let run = run_dir(&dir, &task);
    let mut state = load(&dir, &task);
    state["note"] = Value::String(String::new());
    save(&dir, &task, &state);
    fs::write(run.join("task.txt"), "a task").unwrap();
    let line = r#"{"event": "started", "queue_file": "01-a.txt"}"#;
    fs::write(run.join("events.jsonl"), format!("{line}\n")).unwrap();
    let goal = waiting(&dir);
    let mut state = load(&dir, &goal);
    state["conducting"] = Value::Bool(true);
    state["goal_tasks"] = serde_json::json!({"01-a.txt": 1});
    save(&dir, &goal, &state);
    let status = cu(&dir, &["status", &goal]);
    says(
        &status,
        "Waits:    01-a.txt  the command of its run ended\n",
    );
}

/// A command of the person can work on a task run when the goal ends. The note
/// of the goal must not tell that this command ended.
#[test]
fn a_goal_tells_that_a_command_works_on_its_task_run() {
    let dir = setup();
    // The block `conductor` needs a step of the type runs after the list.
    let sheet = format!(
        "conductor: {{max_runs: 2, after: ask, next: work, again: try}}\ngoal: copy\n{SHEET}  \
         work: {{type: runs, next: try}}\n  try: {{type: command, run: [[\"true\"]]}}\n"
    );
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let mut cleanup = Cleanup::default();
    let (task, _) = with_lock(&dir, "Running", &sleeper(&mut cleanup).to_string());
    let run = run_dir(&dir, &task);
    fs::write(run.join("task.txt"), "a task").unwrap();
    let line = r#"{"event": "started", "queue_file": "01-a.txt"}"#;
    fs::write(run.join("events.jsonl"), format!("{line}\n")).unwrap();
    let goal = waiting(&dir);
    let mut state = load(&dir, &goal);
    state["at"] = Value::String("work".to_owned());
    state["status"] = Value::String("Stopped".to_owned());
    state["conducting"] = Value::Bool(true);
    state["goal_tasks"] = serde_json::json!({"01-a.txt": 1});
    save(&dir, &goal, &state);
    tool(&dir, "ps", PS_BAD);
    let done = cu(&dir, &["--min-free-gb", "0", "resume", &goal]);
    // The cause comes before the fetch error, whose length the path sets.
    let cause = "01-a.txt: a command still works on its run cannot read the trial branch";
    says(&done, cause);
    lacks(&done, "the command of its run ended");
}
