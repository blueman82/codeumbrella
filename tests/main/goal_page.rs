//! Tests of the page `plan.md` of a goal. They start the built command in a
//! trial project with a simulated `ps`. No worker, no network.
//!
//! Some tests start a goal with small command steps. The other tests write the
//! files of the goal `run-900` and of its task runs by hand. Then they start
//! `status`, which writes the page.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::{CHANGED, Lock};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::{env, fs};

const QUEUE: &str = ".codeumbrella/queue";
const RUNS: &str = ".codeumbrella/runs";
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The step with the question about the list.
const LIST: &str = "look_at_tasks";

/// The id of the goal that a test writes by hand.
const ID: &str = "run-900";

/// The words of the line for the person about the stopped task 3.
const STOPPED: [&str; 3] = ["task 3 stopped", "yes", "`codeumbrella resume run-903`"];

/// The text of the goal, with three examples.
const TEXT: &str = "Add a settings file.
E1. The tool reads the file.
E2: The tool shows the file.
E3. The tool writes the file.
Test command: true
";

/// The tasks of the goal that a test writes by hand, each with its purpose.
const TASKS: [(&str, &str); 3] = [
    ("01-read-settings", "Read the settings in one position."),
    ("02-use-settings", "Use the settings in the tool."),
    ("03-show-settings", "Show the settings to the person."),
];

/// The PR title of a complete task.
const TITLE: &str = "Add one reader for the settings file.";

/// The cause of a stopped task.
const CAUSE: &str = "The same test was bad 3 times.";

/// The last line of each page.
const LAST: &str = "Indented text is from a task or a worker. Nobody checked it.";

/// The line of a goal with no block `conductor`.
const TO_QUEUE: &str = "The tasks go to the queue after your yes. No run starts by itself.";

/// The line of a task that can start and that waited for no other task.
const START: &str = "**You:** a task can start. Run `codeumbrella run --next`.";

/// The line of a task that can start after the merge of a different task.
const PULL: &str = "**You:** a task can start. Run `git pull`, then `codeumbrella run --next`.";

/// Characters that no page has.
const HIDDEN: [char; 9] = [
    '\r',
    '\u{ad}',
    '\u{200b}',
    '\u{200d}',
    '\u{202e}',
    '\u{2060}',
    '\u{2066}',
    '\u{feff}',
    '\u{e0041}',
];

/// A text of one line that tries to change the page.
const HOSTILE: &str = "evil\r# evil ``` <!-- evil --> [evil](https://evil.example) \
    ![evil](https://evil.example/i.png) | \u{200b}\u{202e}\u{feff}\u{e0041}evil";

/// The block that turns the conductor on.
const BLOCK: &str = "conductor: {max_runs: 2, after: fill, next: trial, again: fresh}\n";

/// The path of a goal, and then the path of a task.
const STEPS: &str = r#"start: copy
goal: list
steps:
  list: {type: command, run: [[shop, list, "{run}"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [[shop, fill, "{run}"]]}
  trial: {type: command, run: [[shop, trial, "{run}"]], next: work}
  work: {type: runs, next: fresh}
  fresh: {type: command, run: [["true"]], next: test_goal}
  test_goal: {type: command, run: [[echo, "The tests are good."]], next: try_goal}
  try_goal: {type: command, run: [[echo, "E1: agrees: it is there"]], next: open_goal_pr}
  open_goal_pr: {type: command, run: [[echo, "https://github.com/o/r/pull/7"]], next: approve_goal}
  approve_goal: {type: person}

  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: merge}
  merge: {type: command, run: [[shop, merge, "{run}"]]}
"#;

/// The command steps of the sheet. `$1` is the step and `$2` is the run id.
/// With the file `no-page`, the goal cannot write its page. The file
/// `hold.<part>` keeps a task at work, and `held.<part>` tells that it is there.
/// With the file `no-merge`, each task run stops.
const SHOP: &str = r#"#!/bin/sh
set -eu
run=$2
d=.codeumbrella/runs/$run
origin=$CU_DATA/origin.git
case $1 in
list)
  mkdir -p "$d/papers/tasks"
  for f in "$CU_DATA"/tasks/*.txt; do
    sed "s/^Needs: /Needs: $run-/" "$f" > "$d/papers/tasks/$run-${f##*/}"
  done
  [ ! -f "$CU_DATA/no-page" ] || mkdir "$d/plan.lock"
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
  goal=$(jq -r '.goal // empty' "$d/state.json")
  part=$(jq -r .task "$d/state.json" | sed -n 's/^Make part //p' | head -n 1)
  if [ -f "$CU_DATA/hold.$part" ]; then
    : > "$CU_DATA/held.$part"
    i=0
    while [ -f "$CU_DATA/hold.$part" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
  fi
  [ ! -f "$CU_DATA/no-merge" ] || { echo "no merge" >&2; exit 1; }
  mkdir -p "$d/papers/pr"
  echo "Add the part $part." > "$d/papers/pr/title.txt"
  new=2222222222222222222222222222222222222222
  if [ -n "$goal" ]; then
    i=0
    while [ "$i" -lt 36000 ] && ! mkdir "$CU_DATA/merge.d" 2> /dev/null; do sleep 0.05; i=$((i + 1)); done
    [ "$i" -lt 36000 ] || exit 1
    trap 'rmdir "$CU_DATA/merge.d"' EXIT
    b=refs/heads/codeumbrella/$goal
    tip=$(git -C "$origin" rev-parse "$b")
    new=$(git -C "$origin" -c user.name=t -c user.email=t@t commit-tree -p "$tip" -m "$part" "$tip^{tree}")
    [ -f "$CU_DATA/no-push" ] || git -C "$origin" update-ref "$b" "$new"
  fi
  printf 'Branch: b\nMerge commit: %s\n' "$new" > "$d/merged"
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

/// A project with the block `block` in its sheet, and with no task.
fn project(block: &str) -> common::TempDir {
    let dir = common::temp_folder("goal-page");
    let bin = dir.join("bin");
    fs::create_dir_all(bin.join("tasks")).unwrap();
    fs::create_dir_all(dir.join(RUNS)).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", PS);
    common::put_tool(&bin, "shop", SHOP);
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, format!("{block}{STEPS}")).unwrap();
    dir
}

/// A project with the conductor and the parts `a` and `b`. The part `b` waits
/// for the part `a` if `needs` tells it.
fn conducted(needs: bool) -> common::TempDir {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "");
    add(&dir, "02-b.txt", if needs { "01-a.txt" } else { "" });
    let branch = "--initial-branch=master";
    let bin = dir.join("bin");
    git(&bin, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(&dir, &["init", "--quiet", branch]);
    let args = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(&dir, &args);
    git(&dir, &["push", "--quiet", "bin/origin.git", "master"]);
    dir
}

/// Adds the task `name` to the list of the goal. The name `01-a.txt` gives the
/// part `a`. `needs` is a name of the list, or empty.
fn add(dir: &Path, name: &str, needs: &str) {
    let part = &name[3..name.len() - 4];
    let mut text = format!("Make part {part}\nPurpose: the part {part}.\nFiles: {part}.txt\n");
    if !needs.is_empty() {
        text = format!("{text}Needs: {needs}\n");
    }
    fs::write(dir.join("bin/tasks").join(name), text).unwrap();
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// Starts the goal. It waits at the list. Gives its run folder.
fn start(dir: &Path) -> PathBuf {
    let text = good(dir, &["--min-free-gb", "0", "goal", TEXT]);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    dir.join(RUNS).join(id.trim())
}

/// The words of the yes to the question of the step `step`.
fn yes<'a>(goal: &'a Path, step: &'a str) -> [&'a str; 6] {
    ["--min-free-gb", "0", "answer", id(goal), step, "yes"]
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

/// The page of the goal.
fn page(goal: &Path) -> String {
    read(&goal.join("plan.md"))
}

/// The page of the goal after `status`.
fn shown(dir: &Path, goal: &Path) -> String {
    good(dir, &["status", id(goal)]);
    page(goal)
}

/// The page has each line of `want`.
fn has(page: &str, want: &[&str]) {
    for line in want {
        assert!(page.lines().any(|l| l == *line), "no line {line}: {page}");
    }
}

/// One line that starts with `start` has each of `words`.
fn one_line(page: &str, start: &str, words: &[&str]) {
    let mut lines = page.lines().filter(|l| l.starts_with(start));
    let found = lines.any(|l| words.iter().all(|w| l.contains(w)));
    assert!(found, "no line {start} with {words:?}: {page}");
}

/// One line for the person has each of `words`.
fn tells(page: &str, words: &[&str]) {
    one_line(page, "**You:** ", words);
}

/// The part of the page about the goal.
fn goal_part(page: &str) -> &str {
    let (_, part) = page.split_once("\n## Goal\n").expect("a goal part");
    part
}

/// Waits until the page has each of the lines `want`.
fn becomes(goal: &Path, want: &[&str]) {
    let ready = || {
        let text = fs::read_to_string(goal.join("plan.md"));
        let text = text.unwrap_or_default();
        want.iter().all(|line| text.lines().any(|l| l == *line))
    };
    common::wait_for(common::SILENCE, &format!("{want:?}"), || 0, ready);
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

    fn works(&mut self) -> bool {
        let child = self.0.as_mut().expect("a command");
        child.try_wait().expect("read the command").is_none()
    }

    /// Waits for the good end of the command.
    fn ends_good(mut self) {
        let out = common::finish(self.0.take().expect("a command"));
        assert!(out.status.success(), "{:?}", out.status);
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let mut kill = Command::new("kill");
            kill.args(["-KILL", &format!("-{}", child.id())]);
            kill.stderr(Stdio::null()).status().ok();
            child.kill().ok();
            child.wait().ok();
        }
    }
}

// ---------------------------------------------------------------------
// The files of a goal, by hand
// ---------------------------------------------------------------------

/// The file name of the task `number` of the goal `run-900`.
fn task_name(number: usize) -> String {
    format!("{ID}-{}.txt", TASKS[number - 1].0)
}

/// The path of that task file in the paper `tasks`.
fn paper(goal: &Path, number: usize) -> PathBuf {
    goal.join("papers/tasks").join(task_name(number))
}

/// Makes a run folder with a notebook. `at` is the step.
fn put_run(dir: &Path, id: &str, status: &str, at: &str) -> PathBuf {
    let run = dir.join(RUNS).join(id);
    fs::create_dir_all(&run).unwrap();
    let state = json!({
        "task": TEXT, "status": status, "at": at, "note": "", "answer": null,
        "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    if status == "Done" {
        set(&run, "at", &Value::Null);
    }
    run
}

/// Makes the goal `run-900` with its three tasks after the yes. Tasks 2 and 3
/// wait for task 1. With `conducts`, it has the notebook of the conductor.
fn put_goal(dir: &Path, conducts: bool, status: &str, at: &str) -> PathBuf {
    let goal = put_run(dir, ID, status, at);
    fs::create_dir_all(goal.join("papers/tasks")).unwrap();
    let mut prints = BTreeMap::new();
    for (at, (name, purpose)) in TASKS.iter().enumerate() {
        let mut text = format!("Do {name}\nPurpose: {purpose}\nFiles: {name}.txt\n");
        if at > 0 {
            text = format!("{text}Needs: {}\n", task_name(1));
        }
        fs::write(paper(&goal, at + 1), &text).unwrap();
        let mut hasher = DefaultHasher::new();
        text.as_bytes().hash(&mut hasher);
        prints.insert(task_name(at + 1), hasher.finish());
    }
    let answer = json!({"ok": true, "summary": "The person said yes. "});
    set(&goal, "results", &json!({"look_at_tasks": answer}));
    if conducts {
        set(&goal, "goal_tasks", &json!(prints));
        set(&goal, "conducting", &json!(true));
    }
    goal
}

/// Makes the run `id` of the task `number`. `cost` has the minutes and the
/// dollars. A run that is `Done` gets the record of its merge and its PR title.
fn put_task(goal: &Path, id: &str, number: usize, status: &str, cost: (f64, f64)) -> PathBuf {
    let dir = goal.ancestors().nth(3).expect("the project folder");
    let run = put_run(dir, id, status, "approval");
    let total = json!({"workers": 1, "seconds": cost.0 * 60.0, "dollars": cost.1});
    set(&run, "total", &total);
    set(&run, "note", &json!(CAUSE));
    if state(goal)["conducting"] == true {
        set(&run, "goal", &json!(ID));
    }
    fs::copy(paper(goal, number), run.join("task.txt")).unwrap();
    add_event(&run, "started", &task_name(number));
    if status == "Done" {
        let record = "Branch: b\nMerge commit: 2222222222222222222222222222222222222222\n";
        fs::write(run.join("merged"), record).unwrap();
        put_title(&run, TITLE);
    }
    run
}

fn put_title(run: &Path, title: &str) {
    fs::create_dir_all(run.join("papers/pr")).unwrap();
    let text = format!("{title}\n");
    fs::write(run.join("papers/pr/title.txt"), text).unwrap();
}

/// Adds an event of a queue task to a run.
fn add_event(run: &Path, event: &str, file: &str) {
    let path = run.join("events.jsonl");
    let before = fs::read_to_string(&path).unwrap_or_default();
    let time = "2026-01-01T00:00:00Z";
    let line = json!({"seq": 1, "time": time, "event": event, "queue_file": file});
    fs::write(path, format!("{before}{line}\n")).unwrap();
}

/// Puts the task `number` into the queue, with `more` after its text.
fn put_queued(dir: &Path, goal: &Path, number: usize, more: &str) {
    let text = read(&paper(goal, number));
    fs::create_dir_all(dir.join(QUEUE)).unwrap();
    let path = dir.join(QUEUE).join(task_name(number));
    fs::write(path, format!("{text}{more}")).unwrap();
}

/// Writes the log of the goal. A row has the step, its result and its text.
fn put_log(goal: &Path, rows: &[(&str, bool, &str)]) {
    let mut text = String::new();
    for (step, ok, summary) in rows {
        let time = "2026-01-01T00:00:00Z";
        let line = json!({"time": time, "step": step, "ok": ok, "summary": summary});
        text.push_str(&line.to_string());
        text.push('\n');
    }
    fs::write(goal.join("log.jsonl"), text).unwrap();
}

/// The line of the page that starts with `start`.
fn line_of(page: &str, start: &str) -> String {
    let line = page.lines().find(|l| l.starts_with(start));
    let line = line.unwrap_or_else(|| panic!("no line {start}: {page}"));
    line.to_owned()
}

/// The names in the goal folder that start with `plan`.
fn plan_files(goal: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(goal).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if name.starts_with("plan") {
            names.push(name);
        }
    }
    names.sort();
    names
}

// ---------------------------------------------------------------------
// The question about the list
// ---------------------------------------------------------------------

/// The note has the path directly after its usual start.
#[test]
fn the_question_and_status_name_the_page() {
    for block in ["", BLOCK] {
        let dir = project(block);
        add(&dir, "01-a.txt", "");
        let goal = start(&dir);
        let path = goal.join("plan.md").display().to_string();
        let note = state(&goal)["note"].as_str().unwrap().to_owned();
        let head = format!("Add a settings file. ({}): ", id(&goal));
        let rest = note.strip_prefix(&head);
        let rest = rest.unwrap_or_else(|| panic!("no head: {note}"));
        let at = rest.find(&path);
        assert!(at.is_some_and(|at| at < 40), "{note}");
        let shown = good(&dir, &["status", id(&goal)]);
        let line = format!("Plan:     {path}");
        has(&shown, &[&line]);
        let note = line_of(&shown, "Note:");
        assert!(note.contains(&path), "{note}");
    }
}

#[test]
fn the_page_at_the_question_has_the_tasks_and_the_exact_commands() {
    for block in ["", BLOCK] {
        let dir = project(block);
        add(&dir, "01-a.txt", "");
        add(&dir, "02-b.txt", "01-a.txt");
        let goal = start(&dir);
        let page = page(&goal);
        let id = id(&goal);
        let want = [
            "**0 of 2 tasks complete.**",
            "| 1 | a | - | waits for your yes |",
            "| 2 | b | 1 | waits for your yes |",
            "    the part a.",
            "    the part b.",
            LAST,
        ];
        has(&page, &want);
        let answer = format!("`codeumbrella answer {id} look_at_tasks yes`");
        let no = format!("`codeumbrella answer {id} look_at_tasks no \"why\"`");
        tells(&page, &[&answer, &no]);
        let edit = format!(
            "A later edit of a task file shows only after `codeumbrella status {id}` or your answer."
        );
        has(&page, &[&edit]);
        let to_queue = page.lines().any(|l| l == TO_QUEUE);
        assert_eq!(to_queue, block.is_empty(), "{page}");
    }
}

#[test]
fn an_edit_of_a_task_file_shows_after_status_and_after_the_answer() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    let goal = start(&dir);
    let file = goal.join(format!("papers/tasks/{}-01-a.txt", id(&goal)));
    let first = read(&file);
    let second = first.replace("the part a.", "a second text.");
    fs::write(&file, second).unwrap();
    let text = shown(&dir, &goal);
    has(&text, &["    a second text."]);
    let third = first.replace("the part a.", "a third text.");
    fs::write(&file, third).unwrap();
    good(&dir, &yes(&goal, LIST));
    let text = page(&goal);
    has(&text, &["    a third text.", "| 1 | a | - | waits |"]);
    assert!(!text.contains("A later edit"), "{text}");
}

// ---------------------------------------------------------------------
// The page during the work
// ---------------------------------------------------------------------

/// The page changes at each turn of the conductor. The test starts no
/// `status`, because `status` also writes the page.
#[test]
fn each_turn_of_the_conductor_writes_the_page() {
    let dir = conducted(false);
    let goal = start(&dir);
    for part in ["a", "b"] {
        fs::write(dir.join(format!("bin/hold.{part}")), "").unwrap();
    }
    let live = Live::start(&dir, &yes(&goal, LIST));
    let rows = ["| 1 | a | - | at work |", "| 2 | b | - | at work |"];
    becomes(&goal, &rows);
    for part in ["a", "b"] {
        let held = dir.join(format!("bin/held.{part}"));
        common::wait_for(common::SILENCE, part, || 0, || held.exists());
    }
    fs::remove_file(dir.join("bin/hold.a")).unwrap();
    becomes(&goal, &["| 1 | a | - | complete |", rows[1]]);
    fs::remove_file(dir.join("bin/hold.b")).unwrap();
    live.ends_good();
}

#[test]
fn a_goal_at_its_last_question_shows_each_result() {
    let dir = conducted(true);
    let goal = start(&dir);
    good(&dir, &yes(&goal, LIST));
    let text = page(&goal);
    let want = [
        "**2 of 2 tasks complete.**",
        "| 1 | a | - | complete |",
        "| 2 | b | 1 | complete |",
        "    Add the part a.",
        "    Add the part b.",
        "Example 1: good",
        "Example 2: not run",
    ];
    has(&text, &want);
    let line = line_of(&text, "Full test:");
    assert!(line.starts_with("Full test: good."), "{line}");
    assert!(line.contains("https://github.com/o/r/pull/7"), "{line}");
    let answer = format!("`codeumbrella answer {} approve_goal yes`", id(&goal));
    tells(&text, &[&answer]);
    let not_yet = "\nNot yet merged into your project. ";
    assert!(text.contains(not_yet), "{text}");
    good(&dir, &yes(&goal, "approve_goal"));
    let text = page(&goal);
    assert!(!text.contains("Not yet merged"), "{text}");
    has(&text, &["**You:** nothing at this time."]);
}

/// With no conductor, the command of a task run writes the page of its goal.
#[test]
fn a_task_run_with_no_conductor_writes_the_page_of_its_goal() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    let goal = start(&dir);
    good(&dir, &yes(&goal, LIST));
    has(&page(&goal), &[START]);
    good(&dir, &NEXT);
    let text = page(&goal);
    has(&text, &["| 1 | a | - | complete |", "    Add the part a."]);
    has(&text, &["**You:** nothing at this time."]);
    assert!(!text.contains("Not yet merged"), "{text}");
}

#[test]
fn a_requeue_writes_the_page() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    put_task(&goal, "run-901", 1, "Stopped", (1.0, 0.5));
    // The `status` of a task run also writes the page of its goal.
    good(&dir, &["status", "run-901"]);
    has(&page(&goal), &["| 1 | read-settings | - | stopped |"]);
    good(&dir, &["requeue", "run-901"]);
    has(&page(&goal), &["| 1 | read-settings | - | waits |"]);
}

/// The page changes after the `resume` and at the end of its command. No other
/// command writes the page at this time.
#[test]
fn a_resume_of_a_task_run_writes_the_page() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    let goal = start(&dir);
    good(&dir, &yes(&goal, LIST));
    let bad = dir.join("bin/no-merge");
    fs::write(&bad, "").unwrap();
    let text = good(&dir, &NEXT);
    has(&page(&goal), &["| 1 | a | - | stopped |"]);
    fs::remove_file(&bad).unwrap();
    let hold = dir.join("bin/hold.a");
    fs::write(&hold, "").unwrap();
    let run = line_of(&text, "Run:");
    let run = run.trim_start_matches("Run:").trim();
    let live = Live::start(&dir, &["--min-free-gb", "0", "resume", run]);
    becomes(&goal, &["| 1 | a | - | at work |"]);
    fs::remove_file(&hold).unwrap();
    live.ends_good();
    has(&page(&goal), &["| 1 | a | - | complete |"]);
}

#[test]
fn a_stop_and_a_resume_of_a_goal_write_the_page() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    let goal = start(&dir);
    good(&dir, &["stop", id(&goal)]);
    let resume = format!("`codeumbrella resume {}`", id(&goal));
    tells(&page(&goal), &["stopped", "yes", &resume]);
    good(&dir, &["--min-free-gb", "0", "resume", id(&goal)]);
    let answer = format!("`codeumbrella answer {} look_at_tasks yes`", id(&goal));
    tells(&page(&goal), &[&answer]);
}

/// The record is there, but the common branch of the goal does not have the
/// commit. The page then agrees with the count of `status`. The notes have the
/// words `trial branch`, and the page has plain words.
#[test]
fn a_merge_that_is_not_in_the_goal_is_not_complete() {
    let dir = conducted(true);
    fs::write(dir.join("bin/no-push"), "").unwrap();
    let goal = start(&dir);
    good(&dir, &yes(&goal, LIST));
    let text = page(&goal);
    assert!(text.contains("\n**0 of 2 tasks complete."), "{text}");
    assert!(!text.contains("| complete |"), "{text}");
    let cause = "    The branch of the goal does not have the merge of this task.";
    has(&text, &[cause]);
    let cause = "the branch of the goal does not have its merge commit";
    assert!(goal_part(&text).contains(cause), "{text}");
    for word in ["trial branch", "E1", "cover"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
}

// ---------------------------------------------------------------------
// The parts of the page
// ---------------------------------------------------------------------

/// The page of the example in the task. Task 1 has two runs, because the first
/// one went back to the queue.
#[test]
fn the_page_has_each_part_in_its_sequence() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Running", "work");
    let back = put_task(&goal, "run-901", 1, "Stopped", (10.0, 0.6));
    add_event(&back, "requeued", &task_name(1));
    put_task(&goal, "run-902", 1, "Done", (8.0, 0.5));
    let second = put_task(&goal, "run-904", 2, "Running", (0.0, 0.0));
    put_task(&goal, "run-903", 3, "Stopped", (14.0, 2.1));
    let own = Lock::take(&goal).expect("take the lock");
    let live = Lock::take(&second).expect("take the lock");
    let text = shown(&dir, &goal);
    drop((own, live));
    let first = "Not yet merged into your project. 18 min, $1.10. ";
    let first = format!("{first}[task](papers/tasks/{})", task_name(1));
    let third = format!("14 min, $2.10. [task](papers/tasks/{})", task_name(3));
    let title = format!("    {TITLE}");
    let cause = format!("    {CAUSE}");
    let want: &[&str] = &[
        "# Goal run-900",
        "    Add a settings file.",
        "[full goal](task.txt)",
        "**1 of 3 tasks complete. 1 stopped.**",
        "| # | Task | Waits for | State |",
        "| 1 | read-settings | - | complete |",
        "| 2 | use-settings | 1 | at work |",
        "| 3 | show-settings | 1 | stopped |",
        "## 1 read-settings: complete",
        &first,
        "    Read the settings in one position.",
        "Done:",
        &title,
        "## 2 use-settings: at work",
        "## 3 show-settings: stopped",
        &third,
        "Cause:",
        &cause,
        "## Goal",
        "Full test: not done. Pull request (the change for your yes): none yet.",
        "Example 1: not tried",
        "Example 2: not tried",
        "Example 3: not tried",
    ];
    let mut lines = text.lines();
    for line in want {
        assert!(lines.any(|l| l == *line), "no {line} there: {text}");
    }
    assert_eq!(text.lines().next_back(), Some(LAST), "{text}");
    tells(&text, &STOPPED);
    let time = line_of(&text, "Updated: ");
    assert!(time.ends_with(" UTC."), "{time}");
}

/// The link of the page names a file with the full text of the goal.
#[test]
fn the_link_of_the_goal_has_the_full_text() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    shown(&dir, &goal);
    assert_eq!(read(&goal.join("task.txt")), TEXT);
}

#[test]
fn a_stopped_task_with_no_conductor_gives_its_command() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    put_task(&goal, "run-901", 1, "Done", (1.0, 0.1));
    put_queued(&dir, &goal, 2, "");
    put_task(&goal, "run-903", 3, "Stopped", (1.0, 0.1));
    let text = shown(&dir, &goal);
    has(&text, &["**1 of 3 tasks complete. 1 stopped.**"]);
    has(&text, &["| 2 | use-settings | 1 | waits |"]);
    has(&text, &["Cause:", &format!("    {CAUSE}")]);
    tells(&text, &STOPPED);
    let (_, part) = text.split_once("\n## 3 ").expect("a part of task 3");
    one_line(part, "Next: ", &["`codeumbrella resume run-903`"]);
    // `run --next` refuses task 2 until the project has the merge of task 1.
    has(&text, &[PULL]);
}

/// Task 2 waits for task 1, and task 1 is not complete.
#[test]
fn a_task_that_cannot_start_gives_no_command_to_start_it() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    put_task(&goal, "run-901", 1, "Stopped", (1.0, 0.1));
    put_queued(&dir, &goal, 2, "");
    let text = shown(&dir, &goal);
    has(&text, &["| 2 | use-settings | 1 | waits |"]);
    one_line(&text, "Next: ", &["waits for task 1"]);
    assert!(!text.contains("run --next"), "{text}");
}

/// A stopped goal also gets its own command after the one of the task. Its
/// cause is in the part of the goal.
#[test]
fn a_stopped_goal_gives_the_commands_of_the_task_and_of_the_goal() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "work");
    put_task(&goal, "run-903", 3, "Stopped", (1.0, 0.1));
    set(&goal, "note", &json!("The disk is full."));
    let text = shown(&dir, &goal);
    has(goal_part(&text), &["Cause:", "    The disk is full."]);
    let at = |id: &str| text.find(&format!("`codeumbrella resume {id}`"));
    let (task, own) = (at("run-903"), at(ID));
    assert!(task.is_some() && task < own, "{text}");
}

#[test]
fn a_task_with_a_question_gives_the_command_of_the_answer() {
    for conducts in [false, true] {
        let dir = project(if conducts { BLOCK } else { "" });
        let status = if conducts { "Stopped" } else { "Done" };
        let goal = put_goal(&dir, conducts, status, "work");
        let run = put_task(&goal, "run-901", 1, "Waiting", (1.0, 0.1));
        let cause = "the target is not the trial branch";
        set(&run, "goal_cause", &json!(cause));
        let text = shown(&dir, &goal);
        has(&text, &["    the target is not the branch of the goal"]);
        has(&text, &["| 1 | read-settings | - | waits for you |"]);
        let yes = "`codeumbrella answer run-901 approval yes`";
        let no = "`codeumbrella answer run-901 approval no \"why\"`";
        tells(&text, &["task 1", yes, no]);
        good(&dir, &["stop", "run-901"]);
        has(&page(&goal), &["| 1 | read-settings | - | stopped |"]);
    }
}

#[test]
fn a_task_that_changed_after_the_yes_shows_it() {
    for conducts in [false, true] {
        let dir = project(if conducts { BLOCK } else { "" });
        let status = if conducts { "Stopped" } else { "Done" };
        let goal = put_goal(&dir, conducts, status, "work");
        put_queued(&dir, &goal, 1, "One more line.\n");
        let text = shown(&dir, &goal);
        let row = "| 1 | read-settings | - | changed after your yes |";
        has(&text, &[row, "Cause:"]);
        assert!(!text.contains("One more line."), "{text}");
        let back = "Put the approved text back into its queue file.";
        tells(&text, &["task 1 changed after your yes.", back]);
        one_line(&text, "Next: ", &["approved text"]);
        // With no conductor, this command also starts the changed text.
        assert_eq!(text.contains("run --next"), !conducts, "{text}");
    }
}

/// A `resume` does not help while a paper is not as its writer left it.
#[test]
fn a_task_with_a_changed_paper_gives_no_resume() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let run = put_task(&goal, "run-903", 3, "Stopped", (1.0, 0.1));
    set(&run, "note", &json!(format!("The paper spec {CHANGED}")));
    let text = shown(&dir, &goal);
    tells(&text, &["task 3", "paper"]);
    assert!(!text.contains("codeumbrella resume"), "{text}");
}

/// The command of the task ended before it had a run.
#[test]
fn a_task_that_the_conductor_cannot_start_gives_the_resume_of_the_goal() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "work");
    put_queued(&dir, &goal, 1, "");
    let mut failed = json!({});
    failed[task_name(1)] = json!("the disk is full");
    set(&goal, "goal_failed", &failed);
    let text = shown(&dir, &goal);
    has(&text, &["| 1 | read-settings | - | stopped |"]);
    has(&text, &["Cause:", "    the disk is full"]);
    tells(&text, &["task 1", "yes", "`codeumbrella resume run-900`"]);
}

/// The queue step is complete, but a person removed the queue files. The task
/// 2 waits for two tasks, and one of them is not in this goal.
#[test]
fn a_task_that_is_away_shows_as_not_found() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let more = "Needs: run-100-01-a.txt\n";
    let text = read(&paper(&goal, 2));
    fs::write(paper(&goal, 2), format!("{text}{more}")).unwrap();
    let text = shown(&dir, &goal);
    has(&text, &["| 1 | read-settings | - | not found |"]);
    has(&text, &["| 2 | use-settings | 1, other | not found |"]);
}

/// A link can show a file that is not in the run folder.
#[test]
fn the_page_follows_no_link() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let run = put_task(&goal, "run-901", 1, "Done", (1.0, 0.1));
    let secret = dir.join("secret");
    fs::write(&secret, "a private text\n").unwrap();
    let title = run.join("papers/pr/title.txt");
    fs::remove_file(&title).unwrap();
    symlink(&secret, &title).unwrap();
    let text = shown(&dir, &goal);
    assert!(!text.contains("a private text"), "{text}");
    has(&text, &["Done: the run has no title."]);
}

/// `Done` with no record of a merge is not a complete task.
#[test]
fn a_task_with_no_merge_record_is_not_complete() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let run = put_task(&goal, "run-901", 1, "Done", (1.0, 0.1));
    fs::remove_file(run.join("merged")).unwrap();
    let text = shown(&dir, &goal);
    assert!(text.contains("\n**0 of 3 tasks complete."), "{text}");
    assert!(!text.contains("| complete |"), "{text}");
    tells(&text, &["task 1", "`codeumbrella status run-901`"]);
}

#[test]
fn a_worker_with_no_cost_shows_on_the_page() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    for (number, no_cost) in [(1, 1), (2, 3)] {
        let id = format!("run-90{number}");
        let run = put_task(&goal, &id, number, "Done", (6.0, 0.5));
        let dollars = if no_cost == 3 { 0.0 } else { 0.5 };
        let total = json!({
            "workers": 3, "seconds": 360.0, "dollars": dollars, "no_cost": no_cost,
        });
        set(&run, "total", &total);
    }
    let text = shown(&dir, &goal);
    let some = "6 min, $0.50 and 1 worker with no known cost. ";
    assert!(text.contains(&format!("\n{some}")), "{text}");
    let none = "6 min, cost not known. ";
    assert!(text.contains(&format!("\n{none}")), "{text}");
}

// ---------------------------------------------------------------------
// The test, the examples and the PR of the goal
// ---------------------------------------------------------------------

/// The last entry counts, and only after the last step of `again`.
#[test]
fn the_full_test_is_the_last_one_after_the_last_new_copy() {
    let new = ("fresh", true, "");
    let good = ("test_goal", true, "good");
    let bad = ("test_goal", false, "bad");
    let rows: [(&[_], &str); 4] = [
        (&[new, good, bad], "Full test: bad."),
        (&[new, bad, good], "Full test: good."),
        (&[new, good, new], "Full test: not done."),
        (&[new, bad, new, good], "Full test: good."),
    ];
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "test_goal");
    for (log, want) in rows {
        put_log(&goal, log);
        let line = line_of(&shown(&dir, &goal), "Full test:");
        assert!(line.starts_with(want), "{log:?}: {line}");
    }
}

/// A test step with no test command does nothing and has a good result.
#[test]
fn a_goal_with_no_test_command_has_no_good_full_test() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Waiting", "approve_goal");
    set(&goal, "task", &json!("Add a settings file."));
    put_log(&goal, &[("fresh", true, ""), ("test_goal", true, "good")]);
    let line = line_of(&shown(&dir, &goal), "Full test:");
    assert!(line.starts_with("Full test: not done."), "{line}");
}

/// The step `try_goal` is good, also if an example differs.
#[test]
fn an_example_is_good_only_if_it_agrees_and_does_not_differ() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Waiting", "approve_goal");
    let new = ("fresh", true, "");
    let first = "E1: agrees: a\nE2: agrees: b\nE3: agrees: c";
    let first = ("try_goal", true, first);
    let second = "E1: agrees: a\nE2: agrees: b\nE2: differs: b\nNot run: E3: no tool";
    put_log(&goal, &[new, first, ("try_goal", true, second)]);
    let want = ["Example 1: good", "Example 2: bad", "Example 3: not run"];
    has(&shown(&dir, &goal), &want);
    // A new copy starts the examples again.
    put_log(&goal, &[new, first, new]);
    let want = [1, 2, 3].map(|n| format!("Example {n}: not tried"));
    has(&shown(&dir, &goal), &want.each_ref().map(String::as_str));
}

/// Only the steps with no AI give the link, and only a link of a PR.
#[test]
fn the_page_shows_only_a_full_link_of_a_pull_request() {
    let link = "https://github.com/o/r/pull/7";
    let long = format!("a word\n{link}\nmore");
    let two = "https://e.example/pull/7)[x](https://e.example";
    let (open, check, none) = ("open_goal_pr", "check_goal_pr", "none yet");
    let rows = [
        (open, true, link, link),
        (check, true, link, link),
        (open, true, long.as_str(), link),
        (open, false, link, none),
        (check, false, link, none),
        ("try_goal", true, link, none),
        (open, true, "http://github.com/o/r/pull/7", none),
        (open, true, "github.com/o/r/pull/7", none),
        (open, true, "https://github.com/o/r/issues/7", none),
        (open, true, two, none),
    ];
    let new = ("fresh", true, "");
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Waiting", "approve_goal");
    for (step, ok, summary, want) in rows {
        put_log(&goal, &[new, (step, ok, summary)]);
        let text = line_of(&shown(&dir, &goal), "Full test:");
        let (_, found) = text.split_once("(the change for your yes): ").unwrap();
        assert_eq!(found.trim_end_matches('.'), want, "{step} {ok} {summary}");
    }
    // The good entry before a bad one counts.
    let other = "https://github.com/o/r/pull/9";
    put_log(&goal, &[new, (open, true, link), (check, false, other)]);
    let text = line_of(&shown(&dir, &goal), "Full test:");
    assert!(text.contains(link), "{text}");
    assert!(!text.contains(other), "{text}");
}

// ---------------------------------------------------------------------
// Data
// ---------------------------------------------------------------------

/// The hostile text is only in indented blocks. An empty line comes before
/// each block, so Markdown shows it as it is.
#[test]
fn hostile_text_stays_in_its_indented_block() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "work");
    set(&goal, "task", &json!(format!("{HOSTILE}\nE1. evil")));
    for number in 1..=3 {
        let text = format!("evil\nPurpose: {HOSTILE}\nFiles: evil\nNeeds: | evil |\n");
        fs::write(paper(&goal, number), text).unwrap();
    }
    let odd = goal.join("papers/tasks/run-900-04-| evil.txt");
    fs::write(odd, "evil").unwrap();
    let done = put_task(&goal, "run-901", 1, "Done", (1.0, 0.1));
    put_title(&done, HOSTILE);
    let bad = put_task(&goal, "run-902", 2, "Stopped", (1.0, 0.1));
    let note = format!("{HOSTILE}\n# evil\n```\n<!-- evil\n\n| evil | evil |");
    set(&bad, "note", &json!(note));
    set(&goal, "note", &json!(note));
    put_log(&goal, &[("fresh", true, ""), ("test_goal", false, HOSTILE)]);
    let text = shown(&dir, &goal);
    let lines: Vec<&str> = text.lines().collect();
    let mut blocks = 0;
    for (at, line) in lines.iter().enumerate() {
        if line.starts_with("    ") {
            blocks += 1;
            assert!(at > 0 && lines[at - 1].is_empty(), "{line}: {text}");
        } else {
            for word in ["evil", "```", "<!--"] {
                assert!(!line.contains(word), "{word}: {line}");
            }
        }
    }
    // The goal, three purposes, one title and one cause.
    assert!(blocks >= 6, "{blocks}: {text}");
    for c in HIDDEN {
        assert!(!text.contains(c), "{c:?}: {text:?}");
    }
    let headings = lines.iter().filter(|l| l.starts_with('#')).count();
    assert_eq!(headings, 5, "{text}");
}

/// The cut counts characters, and it comes after the hidden ones are away.
#[test]
fn a_text_has_300_characters_at_the_maximum() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let long = "\u{200b}\u{e9}".repeat(400);
    let text = format!("Do it\nPurpose: {long}\n");
    fs::write(paper(&goal, 1), text).unwrap();
    let want = format!("    {}", "\u{e9}".repeat(300));
    has(&shown(&dir, &goal), &[&want]);
}

/// A goal from an earlier version has only the first fields of the notebook.
#[test]
fn a_goal_from_an_earlier_version_gets_no_error() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let shown = good(&dir, &["status", ID]);
    assert!(!shown.contains("cannot"), "{shown}");
    has(&page(&goal), &["**0 of 3 tasks complete.**"]);
    // With no list of tasks, there is no page.
    let first = put_run(&dir, "run-800", "Stopped", "propose_tasks");
    let shown = good(&dir, &["status", "run-800"]);
    assert!(!shown.contains("Plan:"), "{shown}");
    assert_eq!(plan_files(&first), Vec::<String>::new());
}

/// `status` also works with a bad sheet, as before.
#[test]
fn a_bad_sheet_does_not_stop_status_or_the_page() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "work");
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, "start: [").unwrap();
    has(&shown(&dir, &goal), &["**0 of 3 tasks complete.**", LAST]);
    // Before the yes, the page does not guess that there is no conductor.
    let goal = put_goal(&dir, false, "Waiting", LIST);
    set(&goal, "results", &json!({}));
    let text = shown(&dir, &goal);
    has(&text, &["| 1 | read-settings | - | waits for your yes |"]);
    assert!(!text.contains(TO_QUEUE), "{text}");
}

// ---------------------------------------------------------------------
// The write
// ---------------------------------------------------------------------

/// A folder with the name of the lock makes each write bad.
#[test]
fn a_bad_write_removes_the_page_and_gives_one_line() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    shown(&dir, &goal);
    let lock = goal.join("plan.lock");
    fs::remove_file(&lock).unwrap();
    fs::create_dir(&lock).unwrap();
    let out = common::output(&mut command(&dir, &["status", ID]));
    assert!(out.status.success(), "{}", all(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("Plan:"), "{stdout}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(stderr.contains("plan.md"), "{stderr}");
    assert!(!goal.join("plan.md").exists(), "the page stays");
}

/// A folder with a file has the name of the page, so the rename is bad.
#[test]
fn a_bad_rename_keeps_no_temporary_file() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    fs::create_dir(goal.join("plan.md")).unwrap();
    fs::write(goal.join("plan.md/file"), "").unwrap();
    let shown = good(&dir, &["status", ID]);
    assert!(!shown.contains("Plan:"), "{shown}");
    assert_eq!(plan_files(&goal), ["plan.lock", "plan.md"]);
}

#[test]
fn a_bad_write_does_not_stop_the_goal_and_the_note_names_no_page() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    fs::write(dir.join("bin/no-page"), "").unwrap();
    let goal = start(&dir);
    let state_now = state(&goal);
    assert_eq!(state_now["status"], "Waiting", "{state_now}");
    let note = state_now["note"].as_str().unwrap();
    assert!(note.contains("look_at_tasks"), "{note}");
    assert!(!note.contains("plan.md"), "{note}");
    good(&dir, &yes(&goal, LIST));
    assert_eq!(state(&goal)["status"], "Done");
}

/// The test has the lock, so `status` waits. It reads the files only after it
/// gets the lock, so the page has the edit.
#[test]
fn a_write_waits_for_the_lock_and_then_reads() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let lock = fs::File::create(goal.join("plan.lock")).unwrap();
    lock.lock().unwrap();
    let mut live = Live::start(&dir, &["status", ID]);
    // A command with no page gets to its end in this time.
    for _ in 0..5 {
        good(&dir, &["queue"]);
    }
    assert!(live.works(), "a write with no lock");
    assert!(!goal.join("plan.md").exists(), "a write with no lock");
    let text = read(&paper(&goal, 1));
    let text = text.replace("one position", "two positions");
    fs::write(paper(&goal, 1), text).unwrap();
    lock.unlock().unwrap();
    live.ends_good();
    has(&page(&goal), &["    Read the settings in two positions."]);
}

/// Two task commands end while the test has the lock of the page. Each one
/// releases its run before it waits for that lock. So the last page shows no
/// ended task at work.
#[test]
fn a_task_command_releases_its_run_before_it_writes_the_page() {
    let dir = project("");
    add(&dir, "01-a.txt", "");
    add(&dir, "02-b.txt", "");
    let goal = start(&dir);
    good(&dir, &yes(&goal, LIST));
    let mut live = Vec::new();
    for part in ["a", "b"] {
        fs::write(dir.join(format!("bin/hold.{part}")), "").unwrap();
        live.push(Live::start(&dir, &NEXT));
        let held = dir.join(format!("bin/held.{part}"));
        common::wait_for(common::SILENCE, part, || 0, || held.exists());
    }
    let lock = fs::File::create(goal.join("plan.lock")).unwrap();
    lock.lock().unwrap();
    for part in ["a", "b"] {
        let mark = dir.join(format!("bin/hold.{part}"));
        fs::remove_file(mark).unwrap();
    }
    for entry in fs::read_dir(dir.join(RUNS)).unwrap() {
        let run = entry.unwrap().path();
        if run == goal || !run.join("state.json").exists() {
            continue;
        }
        let free = || state(&run)["status"] == "Done" && !Lock::is_held(&run);
        common::wait_for(common::SILENCE, "a free run", || 0, free);
    }
    for command in &mut live {
        assert!(command.works(), "a write with no lock");
    }
    lock.unlock().unwrap();
    for command in live {
        command.ends_good();
    }
    has(&page(&goal), &["**2 of 2 tasks complete.**"]);
}

#[test]
fn many_writers_at_the_same_time_make_one_full_page() {
    let dir = project("");
    let goal = put_goal(&dir, false, "Done", "");
    let mut live = Vec::new();
    for _ in 0..8 {
        live.push(Live::start(&dir, &["status", ID]));
    }
    for command in live {
        command.ends_good();
    }
    let text = page(&goal);
    has(&text, &["# Goal run-900"]);
    assert_eq!(text.lines().next_back(), Some(LAST), "{text}");
    assert_eq!(plan_files(&goal), ["plan.lock", "plan.md"]);
}

// ---------------------------------------------------------------------
// The `resume` of the goal and links in run folders
// ---------------------------------------------------------------------

/// The note of a goal has the causes of its tasks below its first line. A
/// cause with these words does not tell of a paper of the goal.
#[test]
fn the_cause_of_a_task_with_a_changed_paper_keeps_the_resume_of_the_goal() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Stopped", "work");
    put_queued(&dir, &goal, 1, "");
    let cause = format!("the paper tasks is {CHANGED}");
    set(&goal, "goal_failed", &json!({task_name(1): cause}));
    let note = format!(
        "Step work: tasks are not complete.\n{}: {cause}",
        task_name(1)
    );
    set(&goal, "note", &json!(note));
    let text = shown(&dir, &goal);
    let resume = format!("`codeumbrella resume {ID}`");
    assert!(line_of(&text, "Next: ").contains(&resume), "{text}");
    assert!(
        line_of(&text, "**You:** the goal stopped.").contains(&resume),
        "{text}"
    );
}

/// The page reads each run folder of the project, so a link in a run that is
/// not part of the goal also stops the page.
#[test]
fn a_link_in_a_run_that_is_not_part_of_the_goal_stops_the_page() {
    let dir = project(BLOCK);
    let goal = put_goal(&dir, true, "Done", "");
    shown(&dir, &goal);
    let other = put_run(&dir, "run-800", "Stopped", "copy");
    let away = dir.join("away");
    fs::write(&away, "a private text\n").unwrap();
    symlink(&away, other.join("events.jsonl")).unwrap();
    let out = good(&dir, &["status", ID]);
    assert!(out.contains("run-800/events.jsonl"), "{out}");
    assert!(!goal.join("plan.md").exists(), "{out}");
}
