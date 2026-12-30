//! Tests of a worker that stays after a kill of its command. The worker then
//! gets the kernel lock of the file `lock`. The person must be able to repair,
//! stop and continue that run. A live command keeps its run.
//!
//! They start the built command with a simulated `claude` and a simulated
//! `ps`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Lock;
use serde_json::{Value, json};
use std::fs::{File, TryLockError};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::{env, fs};

/// The id of a run folder that a test writes by hand.
const ID: &str = "run-1796000000-0009";

const RUNS: &str = ".codeumbrella/runs";
const REPAIRED: &str = "Repaired: the command of this run was dead.";

/// A sheet with one worker step.
const SHEET: &str = r#"start: copy
steps:
  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: one}
  one: {role: attacker, provider: claude, model: m, effort: low}
"#;

/// The simulated `claude`. With the file `hold.pl`, it becomes the leftover
/// worker. With no such file, it gives a good result.
const CLAUDE: &str = r#"#!/bin/sh
cat > /dev/null
if [ -f "$CU_DATA/hold.pl" ]; then exec /usr/bin/perl "$CU_DATA/hold.pl"; fi
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"good"}}'
"#;

/// The leftover worker. It waits for the kernel lock of `lock`, as a worker
/// can do with only the right to read. It gets that lock when its command dies.
const HOLD: &str = r#"use strict;
use Fcntl ':flock';
my $bin = $ENV{CU_DATA};
sub put {
  my ($name, $text) = @_;
  open(my $file, '>', "$bin/new") or die "new: $!";
  print $file $text;
  close($file) or die "new: $!";
  rename("$bin/new", "$bin/$name") or die "$name: $!";
}
open(my $lock, '<', '../lock') or die "lock: $!";
put('worker.pid', $$);
flock($lock, LOCK_EX) or die "flock: $!";
put('got', '');
sleep 600;
"#;

/// A `ps` that gives the same facts for each live command, and no list of all
/// commands. The condition `T` tells that a command does not start a new one.
const LIVE_PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" != -A ] || exit 0
kill -0 "${last#-p}" 2> /dev/null || exit 1
case "$*" in *stat=*) printf 'T ' ;; esac
case "$*" in *lstart=*) printf 'Mon Jan  1 08:00:00 2024 ' ;; esac
case "$*" in *comm=*) printf 'codeumbrella ' ;; esac
echo
"#;

/// A `ps` that finds no command, also not a live one.
const NO_PS: &str = "#!/bin/sh\nexit 1\n";

/// A `ps` that a sandbox refuses.
const BAD_PS: &str = "#!/bin/sh\necho 'ps: operation not permitted' >&2\nexit 1\n";

/// Makes the built command for `dir`, with the simulated tools first.
fn command(dir: &Path, args: &[&str]) -> Command {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("CU_DATA", &bin);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    common::output(&mut command(dir, args))
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its output.
#[track_caller]
fn good(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// Starts the command, which must give an error. Gives its output.
#[track_caller]
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(!out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// A folder with the simulated tools and this `ps`.
fn folder(ps: &str) -> common::TempDir {
    let dir = common::temp_folder("leftover-lock");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(dir.join(RUNS)).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", ps);
    common::put_tool(&bin, "claude", CLAUDE);
    dir
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json"));
    serde_json::from_str(&text.expect("a notebook")).expect("a notebook")
}

/// Tells if a command has the kernel lock of the file `lock`.
fn has_kernel_lock(run: &Path) -> bool {
    let file = File::open(run.join("lock")).expect("open the lock");
    matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

fn alive(number: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", number]).stderr(Stdio::null());
    kill.status().expect("start kill").success()
}

/// Waits until `ready` is true.
fn waits_for(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// The two commands of a test. The end of the guard ends them.
struct Pair {
    command: Child,
    worker: Option<String>,
}

impl Drop for Pair {
    fn drop(&mut self) {
        self.command.kill().ok();
        self.command.wait().ok();
        if let Some(number) = &self.worker {
            let mut kill = Command::new("kill");
            kill.args(["-KILL", number]).stderr(Stdio::null());
            kill.status().ok();
        }
    }
}

/// Starts a run, kills only its command, and waits until its worker has the
/// kernel lock. Gives the run folder and the two commands.
fn leftover(dir: &Path) -> (PathBuf, Pair) {
    good(dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let bin = dir.join("bin");
    fs::write(bin.join("hold.pl"), HOLD).unwrap();
    let mut command = command(dir, &["--min-free-gb", "0", "run", "a task"]);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    command.stderr(Stdio::null()).process_group(0);
    let mut pair = Pair {
        command: command.spawn().expect("start codeumbrella"),
        worker: None,
    };
    waits_for("the worker", || bin.join("worker.pid").exists());
    let number = fs::read_to_string(bin.join("worker.pid")).unwrap();
    pair.worker = Some(number.clone());
    let mut runs = fs::read_dir(dir.join(RUNS)).unwrap();
    let run = runs.next().expect("a run").unwrap().path();
    let record = run.join(format!("worker.{number}"));
    waits_for("the record of the worker", || record.exists());
    assert!(!bin.join("got").exists(), "two commands have the lock");

    pair.command.kill().expect("kill the command");
    pair.command.wait().expect("the end of the command");
    waits_for("the lock of the worker", || bin.join("got").exists());
    fs::remove_file(bin.join("hold.pl")).unwrap();
    assert!(alive(&number), "the worker ended with its command");
    assert!(has_kernel_lock(&run), "the worker has no kernel lock");
    (run, pair)
}

/// The command `word` works on a run whose leftover worker has the lock. The
/// worker ends, and the run then has the status `status`.
fn works(word: &str, status: &str) -> String {
    let dir = folder(LIVE_PS);
    let (run, pair) = leftover(&dir);
    let id = run.file_name().unwrap().to_str().unwrap();
    let said = good(&dir, &[word, id]);
    assert_eq!(state(&run)["status"], status, "{said}");
    assert!(!run.join("lock").exists(), "the lock stays: {said}");
    let number = pair.worker.as_deref().unwrap();
    waits_for("the end of the worker", || !alive(number));
    said
}

#[test]
fn status_repairs_a_run_whose_leftover_worker_has_the_lock() {
    let said = works("status", "Stopped");
    assert!(said.contains(REPAIRED), "{said}");
}

#[test]
fn stop_ends_a_run_whose_leftover_worker_has_the_lock() {
    works("stop", "Stopped");
}

#[test]
fn resume_continues_a_run_whose_leftover_worker_has_the_lock() {
    let said = works("resume", "Done");
    assert!(said.contains(REPAIRED), "{said}");
}

// ---------------------------------------------------------------------
// The number in the file `lock`
// ---------------------------------------------------------------------

/// Writes a run with the status Running and this text in `lock`. The test has
/// the kernel lock of that file until the end of the value.
fn held_run(dir: &Path, text: &str) -> (PathBuf, File) {
    let run = dir.join(RUNS).join(ID);
    fs::create_dir_all(&run).unwrap();
    let notebook = json!({
        "task": "a task", "status": "Running", "at": "one", "note": "",
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), notebook.to_string()).unwrap();
    fs::write(run.join("lock"), text).unwrap();
    let file = File::open(run.join("lock")).unwrap();
    file.try_lock().expect("take the kernel lock");
    (run, file)
}

/// The number of a command that ended. The test waits for its end.
fn dead_number() -> String {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id().to_string()
}

/// A `lock` of an earlier version has no start time.
#[test]
fn a_kernel_lock_does_not_count_when_the_command_in_lock_is_dead() {
    let number = dead_number();
    let with_start = format!("{number}\nMon Jan  1 08:00:00 2024\n");
    for text in [&number, &with_start] {
        let dir = folder(LIVE_PS);
        let (run, _file) = held_run(&dir, text);
        assert!(!Lock::is_held(&run), "{text:?}");
        let said = good(&dir, &["status", ID]);
        assert!(said.contains(REPAIRED), "{text:?}: {said}");
        assert_eq!(state(&run)["status"], "Stopped", "{said}");
        assert!(!run.join("lock").exists(), "the lock stays: {said}");
    }
}

/// Ends its command when the test ends.
struct Sleeper(Child);

impl Drop for Sleeper {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// The command with this number is live, and `ps` does not find it. No second
/// command works on its run.
#[track_caller]
fn keeps_its_run(text: &str) {
    for ps in [NO_PS, BAD_PS] {
        let dir = folder(ps);
        let (run, _file) = held_run(&dir, text);
        let before = state(&run);
        assert!(Lock::is_held(&run), "{ps}");
        let said = good(&dir, &["status", ID]);
        assert!(!said.contains(REPAIRED), "{ps}: {said}");
        let said = refused(&dir, &["stop", ID]);
        assert!(said.contains("with no sandbox"), "{ps}: {said}");
        refused(&dir, &["resume", ID]);
        let lock = fs::read_to_string(run.join("lock")).unwrap();
        assert_eq!(lock, text, "{ps}");
        assert_eq!(state(&run), before, "{ps}");
    }
}

/// This is a wall. An empty answer of `ps` is no proof that the command is
/// dead. This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_the_command_in_lock_is_live() {
    let sleeper = Command::new("sleep").arg("600").spawn().unwrap();
    let sleeper = Sleeper(sleeper);
    keeps_its_run(&sleeper.0.id().to_string());
}

/// This is a wall. The command 1 is always live, and only the main user of the
/// computer can send it a signal. So `kill -0` gives an error that is no proof
/// of a dead command. A sandbox gives the same error for each live command.
/// This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_the_computer_refuses_kill() {
    let mut kill = Command::new("kill");
    kill.args(["-0", "1"]).env("LC_ALL", "C");
    let out = common::output(&mut kill);
    let said = all(&out);
    assert!(!out.status.success(), "the main user runs this test");
    assert!(said.contains("not permitted"), "{said}");
    keeps_its_run("1");
}

/// This is a wall. With no number, nothing tells that the command is dead.
/// This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_lock_has_no_number() {
    for text in ["", "no number", "0", "-1"] {
        let dir = folder(LIVE_PS);
        let (run, _file) = held_run(&dir, text);
        let before = state(&run);
        assert!(Lock::is_held(&run), "{text:?}");
        let said = good(&dir, &["status", ID]);
        assert!(!said.contains(REPAIRED), "{text:?}: {said}");
        assert!(run.join("lock").exists(), "{text:?}: {said}");
        assert_eq!(state(&run), before, "{text:?}");
    }
}
