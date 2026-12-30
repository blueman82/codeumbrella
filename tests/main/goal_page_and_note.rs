//! Tests of small facts on the page `plan.md` of a goal and in the line
//! `Note:` of `status`. They start the built command in a trial project with
//! simulated tools. No worker, no network.
//!
//! Some tests start a goal with small command steps. The other tests write the
//! files of the goal `run-900` by hand.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::{CHANGED, Lock};
use serde_json::{Value, json};
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::{env, fs};

const QUEUE: &str = ".codeumbrella/queue";
const RUNS: &str = ".codeumbrella/runs";

/// The step with the question about the list.
const LIST: &str = "look_at_tasks";

/// The id of the goal that a test writes by hand, its task and its task run.
const GOAL: &str = "run-900";
const FILE: &str = "run-900-01-a.txt";
const TASK: &str = "run-901";

/// The files of a run folder that the page reads.
const FILES: [&str; 4] = ["state.json", "events.jsonl", "lock", "merged"];

/// The line `Next:` of a stopped task while the command of the goal works.
const WORKS: &str = "Next: this task can start again after the goal stops. \
                     The goal works on its other tasks.";

/// The line `Next:` of a stopped task after a change of a paper of the goal.
const PAPER: &str = "Next: a person must put the paper of the goal back first.";

/// The path of a goal, and then the path of a task.
const SHEET: &str = r#"conductor: {max_runs: 2, after: fill, next: trial, again: fresh}
start: copy
goal: list
steps:
  list: {type: command, run: [[shop, list, "{run}"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [[shop, fill, "{run}"]]}
  trial: {type: command, run: [[shop, trial, "{run}"]], next: work}
  work: {type: runs, next: fresh}
  fresh: {type: command, run: [["true"]], next: approve_goal}
  approve_goal: {type: person}

  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: merge}
  merge: {type: command, run: [[shop, merge, "{run}"]]}
"#;

/// The command steps of the sheet. `$1` is the step and `$2` is the run id. No
/// test comes to the merge of a task.
const SHOP: &str = r#"#!/bin/sh
set -eu
run=$2
d=.codeumbrella/runs/$run
origin=$CU_DATA/origin.git
case $1 in
list)
  mkdir -p "$d/papers/tasks"
  for f in "$CU_DATA"/tasks/*.txt; do
    cp "$f" "$d/papers/tasks/$run-${f##*/}"
  done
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
  echo "no merge" >&2
  exit 1
  ;;
esac
"#;

/// A `ps` that gives the same facts for each live command, and no list of all
/// commands. The condition `T` tells that a command does not start a new one.
const PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" != -A ] || exit 0
kill -0 "${last#-p}" 2> /dev/null || exit 1
case "$*" in *stat=*) printf 'T ' ;; esac
case "$*" in *lstart=*) printf 'Mon Jan  1 08:00:00 2024 ' ;; esac
case "$*" in *comm=*) printf 'codeumbrella ' ;; esac
echo
"#;

/// A `df` that waits for the file `go`. No test makes it, so each task command
/// waits before it takes its task from the queue.
const DF: &str = r#"#!/bin/sh
i=0
while [ -d "$CU_DATA" ] && [ ! -f "$CU_DATA/go" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
echo 'Filesystem blocks used left full at'
echo 'disk 100 1 99999999999 1% /'
"#;

/// A `df` of a full disk, so each task command ends before it has a run.
const FULL_DF: &str = r"#!/bin/sh
echo 'Filesystem blocks used left full at'
echo 'disk 100 99 1 99% /'
";

/// A `git` whose fetch makes the file `fetching` and then has no end. For each
/// other work it starts the `git` of the computer.
const SLOW_GIT: &str = r#"#!/bin/sh
case " $* " in
*" fetch "*)
  : > "$CU_DATA/fetching"
  i=0
  while [ -d "$CU_DATA" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
  exit 128
  ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// A `git` whose fetch gives an error. For each other work it starts the `git`
/// of the computer.
const GIT: &str = r#"#!/bin/sh
case " $* " in
*" fetch "*)
  echo "the network is away" >&2
  exit 128
  ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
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

/// Runs `git` in `dir` with no settings of the computer.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    assert!(out.status.success(), "git {args:?}: {}", all(&out));
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The name of a project folder with a long path.
fn long() -> String {
    "long-folder-name-".repeat(12)
}

/// A project in the folder `name` of a temp folder, with no task. The first
/// value keeps the temp folder.
fn project(name: &str) -> (common::TempDir, PathBuf) {
    let base = common::temp_folder("goal-facts");
    let dir = base.join(name);
    let bin = dir.join("bin");
    fs::create_dir_all(bin.join("tasks")).unwrap();
    fs::create_dir_all(dir.join(RUNS)).unwrap();
    fs::create_dir_all(dir.join(QUEUE)).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", PS);
    common::put_tool(&bin, "shop", SHOP);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    (base, dir)
}

/// Makes the `origin` of the project, for the trial branch.
fn put_origin(dir: &Path) {
    let bin = dir.join("bin");
    let branch = "--initial-branch=master";
    git(&bin, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(dir, &["init", "--quiet", branch]);
    let args = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(dir, &args);
    git(dir, &["push", "--quiet", "bin/origin.git", "master"]);
}

/// Puts `count` tasks into the list of the goal: `01-a.txt`, `02-b.txt` and so
/// on.
fn add(dir: &Path, count: usize) {
    for (at, part) in ('a'..='h').take(count).enumerate() {
        let name = format!("0{}-{part}.txt", at + 1);
        let text = format!("Make part {part}\nPurpose: a part.\nFiles: {part}.txt\n");
        fs::write(dir.join("bin/tasks").join(name), text).unwrap();
    }
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// Starts the goal `text`. It waits at the list. Gives its run folder.
fn start(dir: &Path, text: &str) -> PathBuf {
    let shown = good(dir, &["--min-free-gb", "0", "goal", text]);
    let id = shown.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {shown}"));
    dir.join(RUNS).join(id.trim())
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = read(&run.join("state.json"));
    serde_json::from_str(&text).expect("a notebook")
}

/// Sets one field of the notebook of a run.
fn set(run: &Path, field: &str, value: &Value) {
    let mut state = state(run);
    state[field] = value.clone();
    fs::write(run.join("state.json"), state.to_string()).unwrap();
}

/// The page of the goal after `status`.
fn page(dir: &Path, goal: &Path) -> String {
    good(dir, &["status", id(goal)]);
    read(&goal.join("plan.md"))
}

/// Tells if the page has each of the lines `want`.
fn has(page: &str, want: &[&str]) -> bool {
    want.iter().all(|line| page.lines().any(|l| l == *line))
}

/// The line `Note:` of `status`.
fn note_line(dir: &Path, goal: &Path) -> String {
    let shown = good(dir, &["status", id(goal)]);
    let line = shown.lines().find(|l| l.starts_with("Note:"));
    let line = line.unwrap_or_else(|| panic!("no line: {shown}"));
    line.to_owned()
}

/// A command that works while the test looks. The end of the guard ends the
/// full group of the command.
struct Live(Child);

impl Live {
    fn start(dir: &Path, args: &[&str]) -> Self {
        let mut command = command(dir, args);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        command.stderr(Stdio::null()).process_group(0);
        Self(command.spawn().expect("start codeumbrella"))
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let mut kill = Command::new("kill");
        kill.args(["-KILL", &format!("-{}", self.0.id())]);
        kill.stderr(Stdio::null()).status().ok();
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

// ---------------------------------------------------------------------
// The files of a goal, by hand
// ---------------------------------------------------------------------

/// Makes a run folder with a notebook. `at` is the step.
fn put_run(dir: &Path, id: &str, status: &str, at: &str) -> PathBuf {
    let run = dir.join(RUNS).join(id);
    fs::create_dir_all(&run).unwrap();
    let state = json!({
        "task": "Add a file.", "status": status, "at": at, "note": "", "answer": null,
        "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    run
}

/// Makes the goal `run-900` with one task after the yes.
fn put_goal(dir: &Path, status: &str) -> PathBuf {
    let goal = put_run(dir, GOAL, status, "work");
    let tasks = goal.join("papers/tasks");
    fs::create_dir_all(&tasks).unwrap();
    let text = "Make part a\nPurpose: a part.\nFiles: a.txt\n";
    fs::write(tasks.join(FILE), text).unwrap();
    let answer = json!({"ok": true, "summary": "The person said yes. "});
    set(&goal, "results", &json!({LIST: answer}));
    goal
}

/// Makes the complete run `run-901` of the task of the goal.
fn put_task(dir: &Path, goal: &Path) {
    let run = put_run(dir, TASK, "Done", "merge");
    let task = goal.join("papers/tasks").join(FILE);
    fs::copy(task, run.join("task.txt")).unwrap();
    let line = json!({"seq": 1, "event": "started", "queue_file": FILE});
    fs::write(run.join("events.jsonl"), format!("{line}\n")).unwrap();
    let record = "Branch: b\nMerge commit: 2222222222222222222222222222222222222222\n";
    fs::write(run.join("merged"), record).unwrap();
}

// ---------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------

/// The command of the task ended before it had a run. While the goal works on
/// its other tasks, `resume` of the goal gives an error.
#[test]
fn a_stopped_task_names_the_resume_of_the_goal_only_if_the_goal_can_go_on() {
    let resume = format!("codeumbrella resume {GOAL}");
    let kill = format!("its command got a kill. To start the task again, run `{resume}`");
    for cause in ["the disk is full", &kill] {
        let (_base, dir) = project("p");
        let goal = put_goal(&dir, "Running");
        let task = read(&goal.join("papers/tasks").join(FILE));
        fs::write(dir.join(QUEUE).join(FILE), task).unwrap();
        set(&goal, "conducting", &json!(true));
        set(&goal, "goal_tasks", &json!({FILE: 1}));
        set(&goal, "goal_failed", &json!({FILE: cause}));

        let own = Lock::take(&goal).expect("take the lock");
        let text = page(&dir, &goal);
        drop(own);
        assert!(!text.contains(&resume), "{text}");
        assert!(has(&text, &["| 1 | a | - | stopped |"]), "{text}");
        let you = "**You:** nothing at this time.";
        assert!(has(&text, &[you, WORKS]), "{text}");
        let first = cause.split('.').next().unwrap_or_default();
        let first = format!("    {first}");
        assert!(text.lines().any(|l| l.starts_with(&first)), "{text}");

        // A changed paper also keeps the goal from its work.
        set(&goal, "status", &json!("Stopped"));
        let changed = format!("The paper tasks is {CHANGED}");
        set(&goal, "note", &json!(changed));
        let text = page(&dir, &goal);
        assert!(!text.contains(&resume), "{text}");
        assert!(has(&text, &[PAPER]), "{text}");
        assert!(!text.contains("**You:** task 1"), "{text}");

        set(&goal, "note", &json!("The disk is full."));
        let text = page(&dir, &goal);
        let mut next = text.lines().filter(|l| l.starts_with("Next: "));
        assert!(next.any(|l| l.contains(&resume)), "{text}");
    }
}

/// Each task has a live command, and its file is in the queue. Only the goal
/// knows its commands, but `status` and each task command write the page too.
#[test]
fn a_page_of_a_different_command_shows_a_started_task_at_work() {
    let (_base, dir) = project("p");
    put_origin(&dir);
    add(&dir, 2);
    common::put_tool(&dir.join("bin"), "df", DF);
    let goal = start(&dir, "Add a file.");
    // With no option, a task command starts `df` before it takes its task.
    let live = Live::start(&dir, &["answer", id(&goal), LIST, "yes"]);
    let path = goal.join("plan.md");
    let now = || fs::read_to_string(&path).unwrap_or_default();
    let rows = ["| 1 | a | - | at work |", "| 2 | b | - | at work |"];
    let ready = || has(&now(), &rows);
    common::wait_for(common::SILENCE, "two tasks at work", || 0, ready);
    let text = page(&dir, &goal);
    assert!(has(&text, &rows), "{text}");
    let names = ["01-a", "02-b"].map(|n| format!("{}-{n}.txt", id(&goal)));
    assert_eq!(state(&goal)["goal_started"], json!(names));

    // After a kill of all commands, no task is at work.
    drop(live);
    let rows = ["| 1 | a | - | waits |", "| 2 | b | - | waits |"];
    let args = ["status", id(&goal)];
    let ready = || {
        let out = common::output(&mut command(&dir, &args));
        out.status.success() && has(&now(), &rows)
    };
    common::wait_for(common::SILENCE, "two tasks that wait", || 0, ready);
}

/// A full disk ends the task command. Then the notebook has no list. The test
/// writes a list by hand, as a kill of the goal keeps it. The next start of the
/// goal removes that list before its first fetch.
#[test]
fn the_list_of_started_tasks_goes_away_at_an_end_and_at_a_new_start() {
    let (_base, dir) = project("p");
    put_origin(&dir);
    add(&dir, 1);
    let bin = dir.join("bin");
    common::put_tool(&bin, "df", FULL_DF);
    let goal = start(&dir, "Add a file.");
    good(&dir, &["answer", id(&goal), LIST, "yes"]);
    let name = format!("{}-01-a.txt", id(&goal));
    let ended = state(&goal);
    let cause = ended["goal_failed"][&name].as_str().unwrap_or_default();
    assert!(cause.contains("No run started"), "{ended}");
    assert!(ended.get("goal_started").is_none(), "{ended}");

    set(&goal, "goal_started", &json!([name]));
    common::put_tool(&bin, "git", SLOW_GIT);
    let live = Live::start(&dir, &["resume", id(&goal)]);
    let fetching = || bin.join("fetching").exists();
    common::wait_for(common::SILENCE, "a fetch", || 0, fetching);
    let text = page(&dir, &goal);
    assert!(has(&text, &["| 1 | a | - | waits |"]), "{text}");
    let again = state(&goal);
    assert!(again.get("goal_started").is_none(), "{again}");
    drop(live);
}

/// A kill of only the goal keeps its list, its status and its file `lock`. The
/// `status` of a task run writes the page, but it does not repair the goal.
#[test]
fn the_list_of_started_tasks_counts_only_for_a_live_running_goal() {
    let (_base, dir) = project("p");
    let goal = put_goal(&dir, "Running");
    put_task(&dir, &goal);
    set(&dir.join(RUNS).join(TASK), "status", &json!("Stopped"));
    set(&goal, "conducting", &json!(true));
    set(&goal, "goal_tasks", &json!({FILE: 1}));
    set(&goal, "goal_started", &json!([FILE]));
    let shows = |word: &str| {
        good(&dir, &["status", TASK]);
        let text = read(&goal.join("plan.md"));
        let row = format!("| 1 | a | - | {word} |");
        assert!(has(&text, &[&row]), "not {word}: {text}");
    };

    let own = Lock::take(&goal).expect("take the lock");
    shows("at work");
    set(&goal, "status", &json!("Stopped"));
    shows("stopped");
    set(&goal, "status", &json!("Running"));
    drop(own);
    shows("stopped");

    // No live command has this number.
    fs::write(goal.join("lock"), "99999999\n").unwrap();
    shows("stopped");
    assert_eq!(state(&goal)["status"], "Running");
}

/// The Finder of a Mac makes such a file. It is not a run folder.
#[test]
fn a_plain_file_next_to_the_run_folders_does_not_stop_the_page() {
    let (_base, dir) = project("p");
    let goal = put_goal(&dir, "Done");
    put_task(&dir, &goal);
    fs::write(dir.join(RUNS).join(".DS_Store"), "a file").unwrap();
    let text = page(&dir, &goal);
    assert!(has(&text, &["| 1 | a | - | complete |"]), "{text}");
}

/// `status` is good, but there is no page. One line names `file`.
fn gives_no_page(dir: &Path, goal: &Path, file: &str) {
    let out = common::output(&mut command(dir, &["status", GOAL]));
    assert!(out.status.success(), "{file}: {}", all(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("Plan:"), "{file}: {stdout}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.lines().count(), 1, "{file}: {stderr}");
    assert!(stderr.contains(file), "no {file}: {stderr}");
    assert!(!goal.join("plan.md").exists(), "{file}: the page stays");
}

/// A link can show a file that is not in the run folder.
#[test]
fn the_page_follows_no_link_to_a_file_of_a_run() {
    for run in [GOAL, TASK] {
        for name in FILES {
            let (_base, dir) = project("p");
            let goal = put_goal(&dir, "Done");
            put_task(&dir, &goal);
            let text = page(&dir, &goal);
            assert!(has(&text, &["| 1 | a | - | complete |"]), "{text}");
            let file = dir.join(RUNS).join(run).join(name);
            let away = dir.join("away");
            if file.exists() {
                fs::rename(&file, &away).unwrap();
            } else {
                fs::write(&away, "a private text\n").unwrap();
            }
            symlink(&away, &file).unwrap();
            gives_no_page(&dir, &goal, &format!("{run}/{name}"));
        }
    }
}

#[test]
fn the_page_follows_no_link_to_a_run_folder() {
    let (_base, dir) = project("p");
    let goal = put_goal(&dir, "Done");
    put_task(&dir, &goal);
    page(&dir, &goal);
    let run = dir.join(RUNS).join(TASK);
    let away = dir.join("away");
    fs::rename(&run, &away).unwrap();
    symlink(&away, &run).unwrap();
    gives_no_page(&dir, &goal, TASK);
}

/// A run with no goal has no page, so a link in a different run gives no line.
#[test]
fn a_run_with_no_goal_gives_no_line_about_a_link() {
    let (_base, dir) = project("p");
    put_run(&dir, "run-800", "Stopped", "copy");
    let other = put_run(&dir, "run-801", "Stopped", "copy");
    let away = dir.join("away");
    fs::rename(other.join("state.json"), &away).unwrap();
    symlink(&away, other.join("state.json")).unwrap();
    let shown = good(&dir, &["status", "run-800"]);
    assert!(!shown.contains("cannot write the page"), "{shown}");
}

// ---------------------------------------------------------------------
// The line `Note:`
// ---------------------------------------------------------------------

/// The part `Plan:` comes in full, and then 300 characters of the question.
#[test]
fn the_path_of_the_page_uses_none_of_the_300_characters() {
    for name in ["p".to_owned(), long()] {
        let (_base, dir) = project(&name);
        add(&dir, 1);
        let example = "\u{e9}".repeat(300);
        let goal = start(&dir, &format!("Add a file.\nE1. {example}"));
        let note = state(&goal)["note"].as_str().unwrap().to_owned();
        let path = goal.join("plan.md").display().to_string();
        let first = format!("Add a file. ({}): Plan: {path} . ", id(&goal));
        let rest = note.strip_prefix(&first);
        let rest = rest.unwrap_or_else(|| panic!("no page: {note}"));
        let rest: String = rest.chars().take(300).collect();
        let want = format!("Note:     {first}{rest}");
        assert_eq!(note_line(&dir, &goal), want);
    }
}

/// Only the first path does not count, so the line has a maximum.
#[test]
fn the_first_path_of_the_run_folder_uses_none_of_the_300_characters() {
    let (_base, dir) = project(&long());
    let goal = put_run(&dir, GOAL, "Waiting", "approve_goal");
    let path = goal.display().to_string();
    let before = "Step approve_goal is for you. Look at ";
    let more = "\u{e9}".repeat(400);
    let after = format!("/papers/ and at the result. {path} {more}");
    let cut: String = after.chars().take(300 - before.len()).collect();
    for head in [format!("Add a file. ({GOAL}): "), String::new()] {
        let note = format!("{head}{before}{path}{after}");
        set(&goal, "note", &json!(note));
        let want = format!("Note:     {head}{before}{path}{cut}");
        assert_eq!(note_line(&dir, &goal), want);
    }
}

/// Eight causes are longer than 300 characters. `status` shows each cause in a
/// line of its task, but only the line `Note:` has the error.
#[test]
fn status_keeps_the_error_of_the_fetch_and_the_cause_of_each_task() {
    let (_base, dir) = project(&long());
    put_origin(&dir);
    add(&dir, 8);
    let goal = start(&dir, "Add a file.");
    common::put_tool(&dir.join("bin"), "git", GIT);
    let args = ["--min-free-gb", "0", "answer", id(&goal), LIST, "yes"];
    good(&dir, &args);
    assert_eq!(state(&goal)["status"], "Stopped");
    let line = note_line(&dir, &goal);
    assert!(line.contains("the network is away"), "{line}");
    let shown = good(&dir, &["status", id(&goal)]);
    for (at, part) in ('a'..='h').enumerate() {
        let name = format!("{}-0{}-{part}.txt", id(&goal), at + 1);
        let want = format!("Waits:    {name}  it did not start");
        assert!(shown.lines().any(|l| l == want), "no {name}: {shown}");
    }
}

/// Causes of 100 characters come before the error of the fetch. With one more
/// character, the error comes first.
#[test]
fn the_length_of_the_causes_sets_the_position_of_the_error() {
    let (_base, dir) = project("p");
    put_origin(&dir);
    add(&dir, 1);
    let goal = start(&dir, "Add a file.");
    common::put_tool(&dir.join("bin"), "git", GIT);
    let args = ["--min-free-gb", "0", "answer", id(&goal), LIST, "yes"];
    good(&dir, &args);

    // The task goes from the queue into a stopped run, whose note is its cause.
    let file = format!("{}-01-a.txt", id(&goal));
    let run = put_run(&dir, TASK, "Stopped", "merge");
    let task = dir.join(QUEUE).join(&file);
    fs::rename(task, run.join("task.txt")).unwrap();
    let line = json!({"seq": 1, "event": "started", "queue_file": file});
    fs::write(run.join("events.jsonl"), format!("{line}\n")).unwrap();
    let start = format!("{file}: ");
    for count in [100, 101] {
        let note = "\u{e9}".repeat(count - start.len());
        set(&run, "note", &json!(note));
        good(&dir, &["--min-free-gb", "0", "resume", id(&goal)]);
        let line = note_line(&dir, &goal);
        let want = if count == 100 {
            format!("{start}{note} cannot read the trial branch")
        } else {
            format!("the network is away {start}{note}")
        };
        assert!(line.contains(&want), "{count}: {line}");
    }
}
