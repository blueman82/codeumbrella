//! Tests of a goal after a kill of one of its commands. Some tests have a task
//! that is not in the trial branch. They start the built command in a trial
//! project with a simulated `claude` and a simulated `ps`. No worker, no
//! network.
//!
//! The goal has one task, and its run has no question. So each test looks only
//! at the start, the kill and the end of the two commands. One test starts no
//! command and looks only at the file `lock`. One test has a second task.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Lock;
use serde_json::Value;
use std::fs::TryLockError;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::{env, fs, thread};

const RUNS: &str = ".codeumbrella/runs";
const FREE: [&str; 2] = ["--min-free-gb", "0"];

/// How many times the test of the file `lock` takes the lock.
const ROUNDS: usize = 100;

/// The end of the name of the one task file.
const TASK: &str = "01-a.txt";

const SHEET: &str = r#"conductor: {max_runs: 2,after: fill, next: trial, again: try}
start: copy
goal: list
steps:
  list: {type: command, run: [[shop, list, "{run}"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [[shop, fill, "{run}"]]}
  trial: {type: command, run: [[shop, trial, "{run}"]], next: work}
  work: {type: runs, next: try}
  try: {type: command, run: [["true"]], next: approve_goal}
  approve_goal: {type: person}

  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: attack}
  attack: {role: attacker, provider: claude, model: m, effort: low, next: merge}
  merge: {type: command, run: [[shop, merge, "{run}"]]}
"#;

/// The command steps of the sheet. `$1` is the step and `$2` is the run id.
/// With the file `no-push`, the merge writes only its record. With the file
/// `two`, the list has a second task.
const SHOP: &str = r#"#!/bin/sh
set -eu
run=$2
d=.codeumbrella/runs/$run
origin=$CU_DATA/origin.git
case $1 in
list)
  mkdir -p "$d/papers/tasks"
  printf 'Make part a\nPurpose: a part.\nFiles: a.txt\n' > "$d/papers/tasks/$run-01-a.txt"
  [ ! -f "$CU_DATA/two" ] ||
    printf 'Make part b\nPurpose: a part.\nFiles: b.txt\n' > "$d/papers/tasks/$run-02-b.txt"
  ;;
fill)
  mkdir -p .codeumbrella/queue
  cp "$d"/papers/tasks/*.txt .codeumbrella/queue/
  ;;
trial)
  git clone -q "$origin" "$d/clean"
  git -C "$d/clean" push -q origin "HEAD:refs/heads/codeumbrella/$run"
  ;;
merge)
  goal=$(jq -r .goal "$d/state.json")
  b=refs/heads/codeumbrella/$goal
  tip=$(git -C "$origin" rev-parse "$b")
  new=$(git -C "$origin" -c user.name=t -c user.email=t@t commit-tree -p "$tip" -m part "$tip^{tree}")
  [ -f "$CU_DATA/no-push" ] || git -C "$origin" update-ref "$b" "$new"
  printf 'Branch: codeumbrella/%s\nMerge commit: %s\n' "$goal" "$new" > "$d/merged"
  ;;
esac
"#;

/// The simulated `claude`. It adds a line to `calls`. The file `hold` keeps it
/// at work, and the file `held` tells that it is there. The second task has no
/// hold.
const CLAUDE: &str = r#"#!/bin/sh
text=$(cat)
echo call >> "$CU_DATA/calls"
hold=yes
case $text in *'Make part b'*) hold=no ;; esac
if [ "$hold" = yes ] && [ -f "$CU_DATA/hold" ]; then
  : > "$CU_DATA/held"
  i=0
  while [ -f "$CU_DATA/hold" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
fi
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"good"}}'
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

/// A `df` of a disk with much space. Its first start keeps the number of the
/// command that started it, and waits for the file `go`.
const SLOW_DF: &str = r#"#!/bin/sh
echo start >> "$CU_DATA/df.txt"
if [ ! -f "$CU_DATA/df.pid" ]; then
  echo $PPID > "$CU_DATA/df.new"
  mv "$CU_DATA/df.new" "$CU_DATA/df.pid"
  i=0
  while [ -d "$CU_DATA" ] && [ ! -f "$CU_DATA/go" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
fi
echo 'Filesystem blocks used left full at'
echo 'disk 100 1 99999999999 1% /'
"#;

/// Makes the built command for `dir`, with the simulated tools first.
fn command(dir: &Path, args: &[&str]) -> Command {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("CU_DATA", &bin);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its output.
fn good(dir: &Path, args: &[&str]) -> String {
    let out = common::output(&mut command(dir, args));
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// Starts the command, which must give an error. Gives its output.
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = common::output(&mut command(dir, args));
    assert!(!out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// Runs `git` in `dir` with no settings of the computer. Gives its output.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    assert!(out.status.success(), "git {args:?}: {}", all(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A project after `init`, with the sheet of this file and the tool `ps`.
fn project(ps: &str) -> common::TempDir {
    let dir = common::temp_folder("goal-kills");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", ps);
    common::put_tool(&bin, "shop", SHOP);
    common::put_tool(&bin, "claude", CLAUDE);
    good(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let branch = "--initial-branch=master";
    git(&bin, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(&dir, &["init", "--quiet", branch]);
    let args = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(&dir, &args);
    git(&dir, &["remote", "add", "origin", "bin/origin.git"]);
    git(&dir, &["push", "--quiet", "origin", "master"]);
    dir
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// Starts the goal. It waits at the list. Gives its run folder.
fn start(dir: &Path) -> PathBuf {
    let args = [&FREE[..], &["goal", "Make the parts."]].concat();
    let text = good(dir, &args);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    dir.join(RUNS).join(id.trim())
}

/// The words of the yes to the list, with no limit of the free space.
fn yes(goal: &Path) -> Vec<&str> {
    [&FREE[..], &["answer", id(goal), "look_at_tasks", "yes"]].concat()
}

fn resume(goal: &Path) -> Vec<&str> {
    [&FREE[..], &["resume", id(goal)]].concat()
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json"));
    serde_json::from_str(&text.expect("a notebook")).expect("a notebook")
}

/// The run has the status `status` at the step `step`.
fn is_at(run: &Path, status: &str, step: &str) {
    let state = state(run);
    assert_eq!(state["status"], status, "{state}");
    assert_eq!(state["at"], step, "{state}");
}

/// The one run of the task of the goal `goal`.
fn task_run(dir: &Path, goal: &Path) -> PathBuf {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join(RUNS)).unwrap() {
        let run = entry.unwrap().path();
        if state(&run)["goal"] == id(goal) {
            found.push(run);
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

/// The starts of the worker.
fn calls(dir: &Path) -> usize {
    let text = fs::read_to_string(dir.join("bin/calls"));
    text.unwrap_or_default().lines().count()
}

fn put(dir: &Path, name: &str) {
    fs::write(dir.join("bin").join(name), "").unwrap();
}

fn drop_file(dir: &Path, name: &str) {
    let path = dir.join("bin").join(name);
    fs::remove_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
}

/// Waits until the file `path` is there.
fn comes(path: &Path) {
    let what = path.display().to_string();
    common::wait_for(common::SILENCE, &what, || 0, || path.exists());
}

/// The number of the command that has the lock of `run`.
fn lock_number(run: &Path) -> String {
    let text = fs::read_to_string(run.join("lock")).expect("a lock");
    text.lines().next().expect("a number").to_owned()
}

/// Tells if the command with this number is live. A sandbox can refuse `kill`.
/// That error is no proof of an end, so the command then counts as live.
fn is_live(number: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", number]).env("LC_ALL", "C");
    let out = common::output(&mut kill);
    out.status.success() || !all(&out).contains("No such process")
}

/// Waits until the run has no lock and its command `number` ended. The command
/// removes the file `lock` first, and then it writes the page of the goal.
fn is_free(run: &Path, number: &str) {
    let ready = || !run.join("lock").exists() && !is_live(number);
    common::wait_for(common::SILENCE, "the end of the command", || 0, ready);
}

/// Ends the command or the group with this number. It can be dead.
fn kill(number: &str) {
    let mut kill = Command::new("kill");
    kill.args(["-KILL", number]).stderr(Stdio::null());
    kill.status().expect("start kill");
}

/// Kills only the command that has the lock of `run`. Its worker stays.
fn kill_command(run: &Path) {
    kill(&lock_number(run));
}

/// A command that works while the test looks. The end of the guard ends the
/// full group of the command.
struct Live(Option<Child>);

impl Live {
    fn start(dir: &Path, args: &[&str]) -> Self {
        let mut command = command(dir, args);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        command.stderr(Stdio::null()).process_group(0);
        Self(Some(command.spawn().expect("start codeumbrella")))
    }

    /// Waits for the end of the command. Tells if it was good.
    fn ends(mut self) -> bool {
        let out = common::finish(self.0.take().expect("a command"));
        out.status.success()
    }

    /// Waits for the end of the command, or for the second start of the
    /// worker. So a fault does not hold the test for a long time.
    fn ends_or_works(&mut self, dir: &Path) {
        let child = self.0.as_mut().expect("a command");
        let ready = || calls(dir) > 1 || child.try_wait().unwrap().is_some();
        common::wait_for(common::SILENCE, "the end", || 0, ready);
    }

    /// Kills only this command. Its task command stays at work.
    fn dies(mut self) {
        let mut child = self.0.take().expect("a command");
        child.kill().expect("kill the command");
        child.wait().expect("the end of the command");
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            kill(&format!("-{}", child.id()));
            child.kill().ok();
            child.wait().ok();
        }
    }
}

/// `status` of the goal has a line with the name `name` for the task, with
/// each of `words`.
fn tells(dir: &Path, goal: &Path, name: &str, words: &[&str]) {
    let text = good(dir, &["status", id(goal)]);
    let start = format!("{name:<10}{}-{TASK}", id(goal));
    let line = text.lines().find(|l| l.starts_with(&start));
    let line = line.unwrap_or_else(|| panic!("no {name}: {text}"));
    for word in words {
        assert!(line.contains(word), "no {word}: {line}");
    }
}

/// `status` of the goal gives the exact command after a kill of its task.
fn tells_the_command(dir: &Path, goal: &Path) {
    let next = format!("codeumbrella resume {}", id(goal));
    tells(dir, goal, "Waits:", &[&next]);
}

/// A goal whose worker is at its hold. Gives the command and the two runs.
fn at_work(dir: &Path) -> (Live, PathBuf, PathBuf) {
    let goal = start(dir);
    put(dir, "hold");
    let live = Live::start(dir, &yes(&goal));
    comes(&dir.join("bin/held"));
    let task = task_run(dir, &goal);
    (live, goal, task)
}

// ---------------------------------------------------------------------
// A kill of only the command of a task
// ---------------------------------------------------------------------

/// The person types nothing. The goal starts the task again in the same run.
#[test]
fn a_kill_of_only_a_task_command_starts_the_task_again() {
    let dir = project(LIVE_PS);
    let (live, goal, task) = at_work(&dir);
    drop_file(&dir, "held");
    kill_command(&task);
    comes(&dir.join("bin/held"));
    assert_eq!(calls(&dir), 2);
    assert_eq!(task_run(&dir, &goal), task);
    drop_file(&dir, "hold");
    assert!(live.ends(), "a bad end of the goal command");
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(state(&task)["status"], "Done");
    assert_eq!(calls(&dir), 2);
}

/// A task that always gets a kill must not start in a circle.
#[test]
fn a_second_kill_of_a_task_command_stops_the_goal_and_tells_the_command() {
    let dir = project(LIVE_PS);
    let (live, goal, task) = at_work(&dir);
    for _ in 0..2 {
        comes(&dir.join("bin/held"));
        drop_file(&dir, "held");
        kill_command(&task);
    }
    assert!(live.ends(), "a bad end of the goal command");
    is_at(&goal, "Stopped", "work");
    assert_eq!(calls(&dir), 2);
    tells_the_command(&dir, &goal);
    // The person types that command.
    drop_file(&dir, "hold");
    good(&dir, &resume(&goal));
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(task_run(&dir, &goal), task);
    assert_eq!(calls(&dir), 3);
}

/// The kill comes while the task is still in the queue.
#[test]
fn a_kill_before_the_task_has_a_run_starts_the_task_again() {
    let dir = project(LIVE_PS);
    common::put_tool(&dir.join("bin"), "df", SLOW_DF);
    let goal = start(&dir);
    // With no option, the task command starts `df` before it makes a run.
    let args = ["answer", id(&goal), "look_at_tasks", "yes"];
    let live = Live::start(&dir, &args);
    let number = dir.join("bin/df.pid");
    comes(&number);
    kill(fs::read_to_string(number).unwrap().trim());
    assert!(live.ends(), "a bad end of the goal command");
    put(&dir, "go");
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(state(&task_run(&dir, &goal))["status"], "Done");
    let starts = fs::read_to_string(dir.join("bin/df.txt")).unwrap();
    assert_eq!(starts.lines().count(), 2, "{starts}");
}

/// With no `ps`, the goal cannot end the worker of the dead command. So it
/// starts no second worker, and it tells the command.
#[test]
fn a_kill_with_no_ps_starts_no_second_worker_and_tells_the_command() {
    let dir = project(NO_PS);
    let (mut live, goal, task) = at_work(&dir);
    kill_command(&task);
    live.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1);
    assert!(live.ends(), "a bad end of the goal command");
    is_at(&goal, "Stopped", "work");
    tells_the_command(&dir, &goal);
    drop_file(&dir, "hold");
    good(&dir, &resume(&goal));
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(state(&task)["status"], "Done");
}

/// The goal is `Stopped`, and `status` gives the command. The goal saw the end
/// of the task command, so no text tells that this command works.
fn tells_no_live_command(dir: &Path, goal: &Path) {
    is_at(goal, "Stopped", "work");
    tells_the_command(dir, goal);
    let shown = good(dir, &["status", id(goal)]);
    assert!(!shown.contains("a command still works"), "{shown}");
}

/// A sandbox refuses `ps`. The file `lock` of the dead command stays, and `ps`
/// cannot tell that its command is dead.
#[test]
fn a_kill_when_ps_gives_an_error_tells_the_command_and_no_live_command() {
    let dir = project(BAD_PS);
    let (mut live, goal, task) = at_work(&dir);
    kill_command(&task);
    live.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1, "a second worker started");
    assert!(live.ends(), "a bad end of the goal command");
    tells_no_live_command(&dir, &goal);
    // The person types that command in the same sandbox.
    let mut again = Live::start(&dir, &resume(&goal));
    again.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1, "a second worker started");
    assert!(again.ends(), "a bad end of the resume");
    tells_no_live_command(&dir, &goal);
    // With no sandbox, `ps` gives an answer.
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    drop_file(&dir, "hold");
    good(&dir, &resume(&goal));
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(task_run(&dir, &goal), task);
    assert_eq!(calls(&dir), 2);
}

/// The person stops one task run. That is no kill, so it does not go on.
#[test]
fn a_stop_of_a_task_run_by_the_person_starts_no_new_command() {
    let dir = project(LIVE_PS);
    let (live, goal, task) = at_work(&dir);
    let stop = Live::start(&dir, &["stop", id(&task)]);
    assert!(live.ends(), "a bad end of the goal command");
    assert!(stop.ends(), "a bad end of stop");
    is_at(&goal, "Stopped", "work");
    is_at(&task, "Stopped", "attack");
    assert_eq!(calls(&dir), 1);
}

// ---------------------------------------------------------------------
// A kill of only the command of the goal
// ---------------------------------------------------------------------

/// This is a wall. The task command is live, and `ps` does not find it.
#[test]
fn no_second_command_works_on_a_task_run_that_ps_does_not_find() {
    let dir = project(NO_PS);
    let (live, goal, task) = at_work(&dir);
    live.dies();
    let mut again = Live::start(&dir, &resume(&goal));
    again.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1, "two workers do the same task");
    assert!(again.ends(), "a bad end of the resume");
    is_at(&goal, "Stopped", "work");
    let note = state(&goal)["note"].to_string();
    let cause = "a command still works on its run";
    assert!(note.contains(cause), "no {cause}: {note}");
    tells(&dir, &goal, "At work:", &[id(&task)]);
    // The person cannot start a second command on the task run too.
    let mut own = Live::start(&dir, &resume(&task));
    own.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1, "two commands work on the task run");
    assert!(!own.ends(), "the second command had a good end");
    // The first command does its work, and then the goal goes on. The file
    // `lock` can go away immediately, so the test reads its number first.
    let number = lock_number(&task);
    drop_file(&dir, "hold");
    is_free(&task, &number);
    assert_eq!(state(&task)["status"], "Done");
    good(&dir, &resume(&goal));
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(calls(&dir), 1);
}

/// This is a wall. A sandbox refuses `ps`.
#[test]
fn no_second_command_works_on_a_task_run_when_ps_gives_an_error() {
    let dir = project(BAD_PS);
    let (live, goal, task) = at_work(&dir);
    live.dies();
    let mut again = Live::start(&dir, &resume(&goal));
    again.ends_or_works(&dir);
    assert_eq!(calls(&dir), 1, "two workers do the same task");
    again.ends();
    let number = lock_number(&task);
    drop_file(&dir, "hold");
    is_free(&task, &number);
    assert_eq!(state(&task)["status"], "Done");
    assert_eq!(calls(&dir), 1);
}

/// A thread holds the lock of the page, so the command cannot end after it
/// removed its file `lock`. The thread sets `released` before it releases the
/// page. So a wait for the end of the command always sees `released`.
#[test]
fn is_free_waits_for_the_command_that_still_writes_the_page() {
    let dir = project(NO_PS);
    let (live, goal, task) = at_work(&dir);
    live.dies();
    let page = fs::File::create(goal.join("plan.lock")).unwrap();
    page.lock().unwrap();
    let number = lock_number(&task);
    drop_file(&dir, "hold");
    let released = AtomicBool::new(false);
    let waited = thread::scope(|scope| {
        scope.spawn(|| {
            let ready = || !task.join("lock").exists();
            common::wait_for(common::SILENCE, "no lock", || 0, ready);
            // A wait for only the file `lock` gets to its end in this time.
            for _ in 0..5 {
                good(&dir, &["queue"]);
            }
            released.store(true, Ordering::SeqCst);
            page.unlock().unwrap();
        });
        is_free(&task, &number);
        released.load(Ordering::SeqCst)
    });
    assert!(waited, "the wait ended before the end of the command");
}

/// The live run `run` keeps its file `lock` and its notebook after each
/// command of the person.
fn keeps_its_lock(dir: &Path, run: &Path) {
    let lock = || fs::read_to_string(run.join("lock")).expect("a lock");
    let (first, before) = (lock(), state(run));
    let shown = good(dir, &["status", id(run)]);
    assert!(shown.contains("Status:   Running"), "{shown}");
    assert_eq!(lock(), first, "status changed the lock");
    let error = refused(dir, &["stop", id(run)]);
    assert!(error.contains("with no sandbox"), "{error}");
    assert_eq!(lock(), first, "stop changed the lock");
    let at = before["at"].as_str().expect("a step");
    let answer = [&FREE[..], &["answer", id(run), at, "yes"]].concat();
    for args in [resume(run), answer] {
        refused(dir, &args);
        assert_eq!(lock(), first, "{args:?} changed the lock");
    }
    assert_eq!(state(run), before);
}

/// This is a wall. A command that removes the file `lock` of a live command
/// lets a second command start.
#[test]
fn no_command_removes_the_lock_of_a_live_command_that_ps_does_not_find() {
    for ps in [NO_PS, BAD_PS] {
        let dir = project(ps);
        let (live, goal, task) = at_work(&dir);
        keeps_its_lock(&dir, &goal);
        keeps_its_lock(&dir, &task);
        drop_file(&dir, "hold");
        assert!(live.ends(), "a bad end of the goal command");
        is_at(&goal, "Waiting", "approve_goal");
        assert_eq!(state(&task)["status"], "Done");
        assert_eq!(calls(&dir), 1, "two workers did the same task");
    }
}

/// Tells if the file `path` has a kernel lock. `None`: no file has that name.
fn has_kernel_lock(path: &Path) -> Option<bool> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => panic!("{}: {e}", path.display()),
    };
    match file.try_lock() {
        Ok(()) => {
            // The command can end after the open. Then the name went away
            // first, and this file does not count.
            let number = file.metadata().expect("read the file").ino();
            let named = fs::metadata(path).map(|data| data.ino());
            (named.ok() == Some(number)).then_some(false)
        }
        Err(TryLockError::WouldBlock) => Some(true),
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

/// This is a wall. With a name and no kernel lock, a second command can see
/// the file of a dead command. So a thread takes the lock again and again,
/// and the test looks at the file all the time.
#[test]
fn the_file_lock_has_its_kernel_lock_for_as_long_as_it_has_its_name() {
    let dir = common::temp_folder("kernel-lock");
    let path = dir.join("lock");
    let looks = AtomicU32::new(0);
    let mut bad = 0;
    thread::scope(|scope| {
        let command = scope.spawn(|| {
            for _ in 0..ROUNDS {
                let before = looks.load(Ordering::SeqCst);
                let held = Lock::take(&dir).expect("take the lock");
                let ready = || looks.load(Ordering::SeqCst) > before;
                common::wait_for(common::SILENCE, "a look", || 0, ready);
                drop(held);
            }
        });
        while !command.is_finished() {
            if let Some(is_locked) = has_kernel_lock(&path) {
                bad += u32::from(!is_locked);
                looks.fetch_add(1, Ordering::SeqCst);
            }
        }
    });
    assert_eq!(bad, 0, "the file had its name and no kernel lock");
}

// ---------------------------------------------------------------------
// A task that is not in the trial branch
// ---------------------------------------------------------------------

/// Moves the trial branch on `origin` back to its start, and tells the clean
/// copy of the goal. Gives the commit of the task.
fn move_back(dir: &Path, goal: &Path) -> String {
    let branch = format!("refs/heads/codeumbrella/{}", id(goal));
    let origin = dir.join("bin/origin.git");
    let commit = git(&origin, &["rev-parse", &branch]);
    git(&origin, &["update-ref", &branch, "refs/heads/master"]);
    git(&goal.join("clean"), &["fetch", "--quiet", "origin"]);
    commit
}

/// The record of a merge is not sufficient for the end of the task runs.
#[test]
fn a_merge_that_is_not_in_the_trial_branch_stops_the_goal() {
    let dir = project(LIVE_PS);
    put(&dir, "no-push");
    let goal = start(&dir);
    good(&dir, &yes(&goal));
    is_at(&goal, "Stopped", "work");
    let task = task_run(&dir, &goal);
    let record = fs::read_to_string(task.join("merged")).unwrap();
    let commit = record.lines().last().unwrap_or_default();
    let commit = commit.trim_start_matches("Merge commit: ");
    let note = state(&goal)["note"].to_string();
    for word in [TASK, commit] {
        assert!(note.contains(word), "no {word}: {note}");
    }
}

/// A person moves the trial branch back after the end of the task runs.
#[test]
fn status_counts_only_the_tasks_that_are_in_the_trial_branch() {
    let dir = project(LIVE_PS);
    let goal = start(&dir);
    good(&dir, &yes(&goal));
    is_at(&goal, "Waiting", "approve_goal");
    tells(&dir, &goal, "Done:", &[]);
    let shown = good(&dir, &["status", id(&goal)]);
    assert!(shown.contains("\nGoal:     1 of 1 task\n"), "{shown}");
    let commit = move_back(&dir, &goal);
    tells(&dir, &goal, "Waits:", &[&commit]);
    let shown = good(&dir, &["status", id(&goal)]);
    assert!(shown.contains("\nGoal:     0 of 1 task\n"), "{shown}");
}

/// The first task is at work for the full test. The goal gets the trial branch
/// at the end of the second task, so `status` counts that task immediately.
#[test]
fn status_counts_a_merged_task_while_a_different_task_works() {
    let dir = project(LIVE_PS);
    put(&dir, "two");
    let goal = start(&dir);
    put(&dir, "hold");
    let live = Live::start(&dir, &yes(&goal));
    comes(&dir.join("bin/held"));
    let shown = || good(&dir, &["status", id(&goal)]);
    let done = format!("\nDone:     {}-02-b.txt", id(&goal));
    let ready = || shown().contains(&done);
    common::wait_for(common::SILENCE, "the second task", || 0, ready);
    let text = shown();
    assert!(text.contains("\nGoal:     1 of 2 tasks\n"), "{text}");
    tells(&dir, &goal, "At work:", &["attack"]);
    drop_file(&dir, "hold");
    assert!(live.ends(), "a bad end of the goal command");
    is_at(&goal, "Waiting", "approve_goal");
}

/// A goal that is `Done` needs its trial branch no more, and `clean` removes
/// the clean copy. Then `status` can use only the record of the task.
#[test]
fn status_uses_the_record_of_a_task_after_the_end_or_with_no_clean_copy() {
    for is_done in [false, true] {
        let dir = project(LIVE_PS);
        let goal = start(&dir);
        good(&dir, &yes(&goal));
        let commit = move_back(&dir, &goal);
        tells(&dir, &goal, "Waits:", &[&commit]);
        if is_done {
            let answer = ["answer", id(&goal), "approve_goal", "yes"];
            good(&dir, &[&FREE[..], &answer].concat());
            assert_eq!(state(&goal)["status"], "Done");
        } else {
            fs::remove_dir_all(goal.join("clean")).unwrap();
        }
        tells(&dir, &goal, "Done:", &[]);
        let shown = good(&dir, &["status", id(&goal)]);
        assert!(shown.contains("\nGoal:     1 of 1 task\n"), "{shown}");
    }
}
