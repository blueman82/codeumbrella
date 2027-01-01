//! Tests of the conductor. With the block `conductor` in the sheet, one yes
//! for a goal starts the runs of its tasks. They start the built command in a
//! trial project with a simulated `claude`. No worker, no network. The `ps` is
//! also simulated, so each test works in a sandbox.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::{env, fs};

const QUEUE: &str = ".codeumbrella/queue";
const RUNS: &str = ".codeumbrella/runs";
const SHEET: &str = ".codeumbrella/graph.yaml";

/// The text of the goal, with two examples.
const TEXT: &str = "Make the parts.
E1. The tool has the part a.
E2: The tool has the part c.
";

/// The sentence of the question that tells what a yes does.
const STARTS: &str = "This yes also starts the runs of these tasks.";

const GOAL: [&str; 4] = ["--min-free-gb", "0", "goal", TEXT];
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The block that turns the conductor on.
const BLOCK: &str = "conductor: {max_runs: 2, after: fill, next: trial, again: try}\n";

/// The path of a goal, and then the path of a task.
const STEPS: &str = r#"start: copy
goal: list
steps:
  list: {type: command, run: [[shop, list, "{run}"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [[shop, fill, "{run}"]]}
  trial: {type: command, run: [[shop, trial, "{run}"]], next: work}
  work: {type: runs, next: try}
  try: {type: command, run: [[shop, try, "{run}"]], next: approve_goal}
  approve_goal: {type: person, next: end}
  end: {type: command, run: [[shop, end, "{run}"]]}

  copy: {type: command, run: [[shop, copy, "{run}"]], next: attack}
  attack: {role: attacker, provider: claude, model: m, effort: low, max_tries: 3, next: look_at_tests}
  look_at_tests: {type: person, next: build}
  build: {type: command, run: [[shop, build, "{run}"]], next: check}
  check: {type: fan, fan: [check_tests], next: push}
  check_tests: {role: checker, provider: claude, model: m, effort: low}
  push:
    type: command
    run:
      - [shop, push, "{run}"]
      - [git, -C, ".codeumbrella/runs/{run}/clean", remote, set-head, origin, --auto]
    next: approval
  approval: {type: person, next: merge}
  merge:
    type: command
    run:
      - [sh, -c, 'git -C "$1" remote set-head origin --auto && exec shop merge "$2"', sh, ".codeumbrella/runs/{run}/clean", "{run}"]
"#;

/// The command steps of the sheet. `$1` is the step and `$2` is the run id.
/// The merge of a part gives a bad result as many times as the file
/// `again.<part>` tells. With `no-push.<part>`, it writes only its record.
/// With the file `fault`, the test of the goal needs the file `repair.txt`.
/// With the file `half`, one try of the examples gives no line for `E2`.
///
/// Two runs can work at the same time. A local clone also copies the temporary
/// folder of a push at work, and that folder can go away. So each clone has
/// the option `--no-local`.
const SHOP: &str = r#"#!/bin/sh
set -eu
export FROM_SHOP=1
run=$2
d=.codeumbrella/runs/$run
c=$d/clean
origin=$CU_DATA/origin.git
g() { git -c user.name=t -c user.email=t@t -c commit.gpgsign=false "$@"; }
goal=$(jq -r '.goal // empty' "$d/state.json")
part=$(jq -r .task "$d/state.json" | sed -n 's/^Make part //p' | head -n 1)
case $1 in
list)
  mkdir -p "$d/papers/tasks"
  for f in "$CU_DATA"/tasks/*.txt; do
    sed "s/^Needs: /Needs: $run-/" "$f" > "$d/papers/tasks/$run-${f##*/}"
  done
  echo "The list is complete."
  ;;
fill)
  cp "$d"/papers/tasks/*.txt .codeumbrella/queue/
  ;;
trial)
  [ ! -f "$d/plan.md" ] || cp "$d/plan.md" "$CU_DATA/seen.md"
  [ ! -f "$CU_DATA/no-trial" ] || { echo "no trial branch" >&2; exit 1; }
  one=
  [ ! -f "$CU_DATA/one-branch" ] || one="--single-branch"
  [ -d "$c" ] || git clone -q --no-local $one "$origin" "$c"
  b=codeumbrella/$run
  git -C "$c" rev-parse -q --verify "refs/remotes/origin/$b" > /dev/null ||
    git -C "$c" push -q origin "HEAD:refs/heads/$b"
  ;;
join)
  git -C "$c" fetch -q origin
  git -C "$c" rev-parse "refs/remotes/origin/codeumbrella/$run" > "$d/at"
  ;;
prove)
  read -r at < "$d/at"
  echo "$at" >> "$CU_DATA/proved"
  [ ! -f "$CU_DATA/fault" ] || git -C "$c" cat-file -e "$at:repair.txt" ||
    { echo "the test of the goal is bad" >&2; exit 1; }
  ;;
try)
  echo try >> "$CU_DATA/tried"
  echo "E1: agrees: the part is there"
  if [ -f "$CU_DATA/half" ]; then
    rm "$CU_DATA/half"
  else
    echo "E2: agrees: the part is there"
  fi
  ;;
show)
  jq -r '.results["try"].summary' "$d/state.json" | grep '^E2: ' ||
    { echo "the example E2 has no result" >&2; exit 1; }
  ;;
end)
  git -C "$c" fetch -q origin
  git -C "$c" checkout -q -B end origin/master
  g -C "$c" merge -q --no-ff -m goal "origin/codeumbrella/$run"
  git -C "$c" push -q origin HEAD:refs/heads/master
  ;;
copy)
  echo "start $part" >> "$CU_DATA/times"
  w=$d/work
  git init -q "$w"
  if [ -z "$goal" ]; then
    git -C "$w" fetch -q "$origin" refs/heads/master
  else
    b=refs/remotes/origin/codeumbrella/$goal
    git -C "$w" fetch -q "$PWD/.codeumbrella/runs/$goal/clean" "$b"
  fi
  git -C "$w" checkout -q -b own FETCH_HEAD
  git -C "$w" remote add origin "$origin"
  ls "$w" > "$d/found"
  ;;
build)
  echo "$part" >> "$d/work/part-$part.txt"
  git -C "$d/work" add .
  g -C "$d/work" commit -q -m "part $part"
  ;;
push)
  git -C "$d/work" push -q origin "HEAD:refs/heads/codeumbrella/$run"
  rm -rf "$c"
  git clone -q --no-local "$origin" "$c"
  sha=$(git -C "$d/work" rev-parse HEAD)
  echo "$sha" > "$d/pushed"
  if [ -f "$CU_DATA/checks" ]; then
    sed "s/SHA/$sha/" "$CU_DATA/checks" > "$d/github-checks"
  fi
  if [ -f "$CU_DATA/local" ]; then
    sed "s/SHA/$sha/" "$CU_DATA/local" > "$d/local-checks"
  fi
  ;;
merge)
  n=0
  [ ! -f "$CU_DATA/again.$part" ] || read -r n < "$CU_DATA/again.$part"
  if [ "$n" -gt 0 ]; then
    echo $((n - 1)) > "$CU_DATA/again.$part"
    echo "a new change is there" >&2
    exit 1
  fi
  i=0
  while [ "$i" -lt 18000 ] && ! mkdir "$CU_DATA/merge.d" 2> /dev/null; do sleep 0.1; i=$((i + 1)); done
  [ "$i" -lt 18000 ] || exit 1
  trap 'rmdir "$CU_DATA/merge.d"' EXIT
  to=$(git -C "$c" symbolic-ref refs/remotes/origin/HEAD)
  to=${to#refs/remotes/origin/}
  git -C "$c" fetch -q origin
  git -C "$c" checkout -q -B join "origin/$to"
  g -C "$c" merge -q --no-ff -m "merge $part" "origin/codeumbrella/$run"
  [ -f "$CU_DATA/no-push.$part" ] ||
    git -C "$c" push -q origin "HEAD:refs/heads/$to"
  sha=$(git -C "$c" rev-parse HEAD)
  printf 'Branch: %s\nMerge commit: %s\n' "$to" "$sha" > "$d/merged"
  echo "end $part" >> "$CU_DATA/times"
  ;;
esac
"#;

/// The simulated `claude`. It keeps its step and its part in `calls`. A file
/// `<step>.<part>.hold` keeps it at work. Its reply is the file with the name
/// `<step>.<part>.once`, `<step>.<part>` or `good`. With `<step>.<part>.new`,
/// each start adds a line to the paper `spec`.
const CLAUDE: &str = r#"#!/bin/sh
text=$(cat)
papers=$(printf '%s\n' "$text" | sed -n 's/^Each paper is a folder in \(.*\)\.$/\1/p' | head -n 1)
step=$(printf '%s\n' "$text" | sed -n 's/^You do the step "\([a-z_]*\)".*/\1/p' | head -n 1)
part=$(printf '%s\n' "$text" | sed -n 's/^Task: Make part //p' | head -n 1)
cd "$CU_DATA" || exit 1
name=$step.$part
echo "$name" >> calls
[ ! -f "$name.new" ] || echo more >> "$papers/spec/new.md"
if [ -f "$name.hold" ]; then
  : > "$name.held"
  i=0
  while [ -f "$name.hold" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
fi
if [ -f "$name.once" ]; then
  mv "$name.once" "$name.used"
  cat "$name.used"
elif [ -f "$name" ]; then
  cat "$name"
else
  cat good
fi
"#;

/// A `ps` that finds no `process`. The sandbox of a worker blocks the usual one.
const NO_PS: &str = "#!/bin/sh\nexit 1\n";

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

/// A `df` of a full disk. With `--min-free-gb 0`, no command starts it. The
/// file `df.txt` gets one line for each start.
const FULL_DISK: &str = "#!/bin/sh
echo start >> \"$CU_DATA/df.txt\"
echo 'Filesystem blocks used left full at'
echo 'disk 100 99 1 99% /'
";

/// A `git` that keeps the words of each start, but not of a start by `shop`.
/// Then it starts the `git` of the computer. With the file `no-fetch`, each
/// fetch of the supervisor gives an error.
const GIT: &str = r#"#!/bin/sh
if [ -z "${FROM_SHOP-}" ]; then
  echo "protocol=${GIT_ALLOW_PROTOCOL-} $PWD $*" >> "$CU_DATA/git.txt"
  case " $* " in
  *" fetch "*)
    if [ -f "$CU_DATA/no-fetch" ]; then
      echo "the network is away" >&2
      exit 128
    fi
    ;;
  esac
fi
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

fn cu(dir: &Path, args: &[&str]) -> Output {
    common::output(&mut command(dir, args))
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its output.
fn good(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// Starts the command, which must give an error. Gives its output.
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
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

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The output line of `claude` for one result.
fn result(ok: bool, summary: &str) -> String {
    let said = json!({"ok": ok, "summary": summary});
    let mut line = json!({"type": "result", "is_error": false, "result": ""});
    line["structured_output"] = said;
    format!("{line}\n")
}

/// Sets the reply of the simulated `claude` with the name `name`.
fn reply(dir: &Path, name: &str, ok: bool, summary: &str) {
    let path = dir.join("bin").join(name);
    fs::write(path, result(ok, summary)).unwrap();
}

/// Removes the file `name` of the simulated tools.
fn drop_file(dir: &Path, name: &str) {
    let path = dir.join("bin").join(name);
    fs::remove_file(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
}

/// A project after `init`, with the block `block` in its sheet. Its `origin`
/// has the branch `master` with one commit and no file. Each run gets a record
/// with one good GitHub check.
fn project(block: &str) -> common::TempDir {
    let dir = common::temp_folder("conductor");
    let bin = dir.join("bin");
    fs::create_dir_all(bin.join("tasks")).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", NO_PS);
    common::put_tool(&bin, "shop", SHOP);
    common::put_tool(&bin, "claude", CLAUDE);
    reply(&dir, "good", true, "The work is good.");
    record(&dir, "SHA", &check("build", "good"), "");
    good(&dir, &["init"]);
    fs::write(dir.join(SHEET), format!("{block}{STEPS}")).unwrap();
    let branch = "--initial-branch=master";
    git(&bin, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(&dir, &["init", "--quiet", branch]);
    let args = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(&dir, &args);
    git(&dir, &["remote", "add", "origin", "bin/origin.git"]);
    git(&dir, &["push", "--quiet", "origin", "master"]);
    dir
}

/// Replaces a text that the sheet has one time.
fn change_sheet(dir: &Path, from: &str, to: &str) {
    let path = dir.join(SHEET);
    let text = read(&path);
    assert_eq!(text.matches(from).count(), 1, "{from}");
    fs::write(path, text.replace(from, to)).unwrap();
}

/// The block with a different maximum.
fn block(max: u32) -> String {
    BLOCK.replace("max_runs: 2", &format!("max_runs: {max}"))
}

/// Adds the task `name` to the list of the goal. The name `01-a.txt` gives the
/// part `a`. `needs` is a name of the list, or empty.
fn add(dir: &Path, name: &str, files: &str, needs: &str) {
    let part = part_of(name);
    let mut text = format!("Make part {part}\nPurpose: a part.\nFiles: {files}\n");
    if !needs.is_empty() {
        text = format!("{text}Needs: {needs}\n");
    }
    fs::write(dir.join("bin/tasks").join(name), text).unwrap();
}

/// The part of the task file name `name`.
fn part_of(name: &str) -> &str {
    let name = name.trim_end_matches(".txt");
    name.rsplit('-').next().unwrap_or_default()
}

/// Adds three tasks. The third needs the first.
fn three(dir: &Path) {
    add(dir, "01-a.txt", "part-a.txt", "");
    add(dir, "02-b.txt", "part-b.txt", "");
    add(dir, "03-c.txt", "part-c.txt", "01-a.txt");
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// The run folder that the output `text` names.
fn run_of(dir: &Path, text: &str) -> PathBuf {
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    dir.join(RUNS).join(id.trim())
}

/// Starts the goal. It waits at the list. Gives its run folder.
fn start(dir: &Path) -> PathBuf {
    let run = run_of(dir, &good(dir, &GOAL));
    is_at(&run, "Waiting", "look_at_tasks");
    run
}

/// The words of an answer to the question of the step `step`.
fn words<'a>(run: &'a Path, step: &'a str, yes: &'a str) -> [&'a str; 6] {
    ["--min-free-gb", "0", "answer", id(run), step, yes]
}

fn yes(dir: &Path, run: &Path, step: &str) {
    good(dir, &words(run, step, "yes"));
}

fn resume(dir: &Path, run: &Path) {
    good(dir, &["--min-free-gb", "0", "resume", id(run)]);
}

/// Starts the goal and gives the yes to its list. Gives its run folder.
fn conduct(dir: &Path) -> PathBuf {
    let goal = start(dir);
    yes(dir, &goal, "look_at_tasks");
    goal
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = read(&run.join("state.json"));
    serde_json::from_str(&text).expect("a notebook")
}

/// The run has the status `status` at the step `step`.
fn is_at(run: &Path, status: &str, step: &str) {
    let state = state(run);
    assert_eq!(state["status"], status, "{state}");
    assert_eq!(state["at"], step, "{state}");
}

fn is_done(run: &Path) {
    let state = state(run);
    assert_eq!(state["status"], "Done", "{state}");
}

/// The lines of a JSON file of a run.
fn lines(run: &Path, name: &str) -> Vec<Value> {
    let text = read(&run.join(name));
    let parse = |l: &str| serde_json::from_str(l).expect(name);
    text.lines().map(parse).collect()
}

/// The runs of the part `part`.
fn runs_of(dir: &Path, part: &str) -> Vec<PathBuf> {
    let start = format!("Make part {part}\n");
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join(RUNS)).unwrap() {
        let run = entry.unwrap().path();
        let task = state(&run)["task"].as_str().unwrap_or_default().to_owned();
        if format!("{task}\n").starts_with(&start) {
            found.push(run);
        }
    }
    found
}

/// The one run of the part `part`.
fn run_for(dir: &Path, part: &str) -> PathBuf {
    let mut found = runs_of(dir, part);
    assert_eq!(found.len(), 1, "{part}: {found:?}");
    found.remove(0)
}

/// The queue file of the task `name` of the goal.
fn queue_file(dir: &Path, goal: &Path, name: &str) -> PathBuf {
    dir.join(QUEUE).join(format!("{}-{name}", id(goal)))
}

/// The commit of a branch on `origin`.
fn tip(dir: &Path, branch: &str) -> String {
    let branch = format!("refs/heads/{branch}");
    git(&dir.join("bin/origin.git"), &["rev-parse", &branch])
}

/// The files of a branch on `origin`.
fn files(dir: &Path, branch: &str) -> Vec<String> {
    let origin = dir.join("bin/origin.git");
    let text = git(&origin, &["ls-tree", "--name-only", branch]);
    text.lines().map(str::to_owned).collect()
}

/// The name of the trial branch of the goal.
fn trial(goal: &Path) -> String {
    format!("codeumbrella/{}", id(goal))
}

/// `status` of the goal has a line with the name `name`, the task `task` and
/// each of `words`.
fn tells(dir: &Path, goal: &Path, name: &str, task: &str, words: &[&str]) {
    let text = good(dir, &["status", id(goal)]);
    let task = format!("{}-{task}", id(goal));
    let start = format!("{name:<10}");
    let has = |l: &&str| l.starts_with(&start) && l.contains(&task);
    let line = text.lines().find(has);
    let line = line.unwrap_or_else(|| panic!("no {name} {task}: {text}"));
    for word in words {
        assert!(line.contains(word), "no {word}: {line}");
    }
}

/// The largest number of runs that worked at the same time.
fn at_one_time(dir: &Path) -> usize {
    let (mut now, mut high) = (0_usize, 0);
    for line in read(&dir.join("bin/times")).lines() {
        if line.starts_with("start") {
            now += 1;
        } else {
            now -= 1;
        }
        high = high.max(now);
    }
    high
}

/// The starts of the worker with the name `name`.
fn calls(dir: &Path, name: &str) -> usize {
    let text = read(&dir.join("bin/calls"));
    text.lines().filter(|l| *l == name).count()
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

    /// Waits for the good end of the command.
    fn ends_good(mut self) {
        let out = common::finish(self.0.take().expect("a command"));
        assert!(out.status.success(), "{:?}", out.status);
    }

    /// Waits for the end of the command, also for a bad one.
    fn ends(mut self) {
        common::finish(self.0.take().expect("a command"));
    }

    /// Kills only this command. Its task commands stay at work.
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

/// Ends the command or the group with this number. It can be dead.
fn kill(number: &str) {
    let mut kill = Command::new("kill");
    kill.args(["-KILL", number]).stderr(Stdio::null());
    kill.status().expect("start kill");
}

/// The worker with the name `name` stays at work until `free`.
fn hold(dir: &Path, name: &str) {
    fs::write(dir.join(format!("bin/{name}.hold")), "").unwrap();
}

fn free(dir: &Path, name: &str) {
    drop_file(dir, &format!("{name}.hold"));
}

/// Waits until the worker with the name `name` is at its hold.
fn held(dir: &Path, name: &str) {
    let file = dir.join(format!("bin/{name}.held"));
    let ready = || file.exists();
    common::wait_for(common::SILENCE, name, || 0, ready);
}

/// Waits until the run of the part `part` has the status `status`. A new run
/// folder has no notebook for a short time.
fn becomes(dir: &Path, part: &str, status: &str) {
    let task = format!(r"Make part {part}\n");
    let status = format!("\"{status}\"");
    let ready = || {
        let runs = fs::read_dir(dir.join(RUNS)).unwrap();
        runs.flatten().any(|run| {
            let text = fs::read_to_string(run.path().join("state.json"));
            text.is_ok_and(|t| t.contains(&task) && t.contains(&status))
        })
    };
    common::wait_for(common::SILENCE, &task, || 0, ready);
}

/// The output of the command that did the task `name` of the goal.
fn task_output(goal: &Path, name: &str) -> String {
    let file = format!("{}-{name}.log", id(goal));
    read(&goal.join("task-output").join(file))
}

// ---------------------------------------------------------------------
// The setting
// ---------------------------------------------------------------------

/// A step after the answer, and the step of a `resume`, read the page of the
/// goal.
#[test]
fn a_later_step_sees_no_answered_question_and_no_ended_stop() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    let bad = dir.join("bin/no-trial");
    fs::write(&bad, "").unwrap();
    let seen = dir.join("bin/seen.md");
    let old = [
        "waits for your yes",
        "the goal waits",
        "the goal stopped",
        "this task can start",
        "codeumbrella run --next",
    ];
    let check = || {
        let text = read(&seen);
        for line in ["**You:** nothing at this time.", "| 1 | a | - | waits |"] {
            assert!(text.lines().any(|l| l == line), "no line {line}: {text}");
        }
        for words in old {
            assert!(!text.contains(words), "{words}: {text}");
        }
        fs::remove_file(&seen).unwrap();
    };
    yes(&dir, &goal, "look_at_tasks");
    check();
    let page = read(&goal.join("plan.md"));
    assert!(page.contains("the goal stopped"), "{page}");
    fs::remove_file(&bad).unwrap();
    resume(&dir, &goal);
    check();
}

/// Example E1 of the task.
#[test]
fn with_no_block_a_yes_fills_the_queue_and_starts_no_run() {
    let dir = project("");
    three(&dir);
    let goal = start(&dir);
    let note = state(&goal)["note"].to_string();
    assert!(!note.contains(STARTS), "{note}");
    yes(&dir, &goal, "look_at_tasks");
    is_done(&goal);
    for name in ["01-a.txt", "02-b.txt", "03-c.txt"] {
        assert!(queue_file(&dir, &goal, name).exists(), "{name}");
    }
    assert_eq!(fs::read_dir(dir.join(RUNS)).unwrap().count(), 1);
    // The person starts the first task, and it asks its question.
    let run = run_of(&dir, &good(&dir, &NEXT));
    is_at(&run, "Waiting", "look_at_tests");
    assert_eq!(state(&run)["goal"], Value::Null);
}

#[test]
fn the_question_tells_that_the_yes_also_starts_the_runs() {
    let dir = project(BLOCK);
    three(&dir);
    let goal = start(&dir);
    let note = state(&goal)["note"].as_str().unwrap().to_owned();
    let examples = [
        "E1. The tool has the part a.",
        "E2: The tool has the part c.",
    ];
    for word in examples {
        assert!(note.contains(word), "no {word}: {note}");
    }
    assert!(note.contains(&trial(&goal)), "{note}");
    // `status` shows only the start of a note.
    let shown = good(&dir, &["status", id(&goal)]);
    assert!(shown.contains(STARTS), "{shown}");
    let count = "2 runs at the same time";
    assert!(shown.contains(count), "{shown}");
}

#[test]
fn a_goal_with_no_example_tells_it_in_the_question() {
    let dir = project(BLOCK);
    three(&dir);
    let args = ["--min-free-gb", "0", "goal", "Make the parts."];
    let goal = run_of(&dir, &good(&dir, &args));
    let note = state(&goal)["note"].as_str().unwrap().to_owned();
    assert!(note.contains("The goal has no example."), "{note}");
}

/// With no test command, the full tests before the last question do nothing.
#[test]
fn a_goal_with_no_test_command_tells_it_in_the_question() {
    let dir = project(BLOCK);
    three(&dir);
    let told = "The goal has no test command.";
    let with = "Make the parts.\nTest command: true";
    for (text, has) in [("Make the parts.", true), (with, false)] {
        let args = ["--min-free-gb", "0", "goal", text];
        let goal = run_of(&dir, &good(&dir, &args));
        let note = state(&goal)["note"].as_str().unwrap().to_owned();
        assert_eq!(note.contains(told), has, "{note}");
    }
}

// ---------------------------------------------------------------------
// The work
// ---------------------------------------------------------------------

/// Examples E2 and E3 of the task.
#[test]
fn one_yes_does_three_tasks_and_a_second_yes_merges_them() {
    let dir = project(BLOCK);
    three(&dir);
    let first = tip(&dir, "master");
    let goal = conduct(&dir);
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        let run = run_for(&dir, part);
        is_done(&run);
        assert_eq!(state(&run)["goal"], id(&goal), "{part}");
    }
    assert_eq!(tip(&dir, "master"), first, "a merge with no yes");
    let parts = ["part-a.txt", "part-b.txt", "part-c.txt"];
    assert_eq!(files(&dir, &trial(&goal)), parts);
    // The third run started from a trial branch with the first part.
    let found = read(&run_for(&dir, "c").join("found"));
    assert!(found.contains("part-a.txt"), "{found}");
    yes(&dir, &goal, "approve_goal");
    is_done(&goal);
    assert_eq!(files(&dir, "master"), parts);
}

#[test]
fn a_no_at_the_end_merges_nothing() {
    let dir = project(BLOCK);
    three(&dir);
    let first = tip(&dir, "master");
    let goal = conduct(&dir);
    good(&dir, &words(&goal, "approve_goal", "no"));
    is_at(&goal, "Stopped", "approve_goal");
    assert_eq!(tip(&dir, "master"), first);
}

/// The record tells who gave each answer.
#[test]
fn the_record_tells_that_the_yes_of_the_goal_gave_the_answers() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = conduct(&dir);
    let run = run_for(&dir, "a");
    let mut steps = Vec::new();
    for event in lines(&run, "events.jsonl") {
        if event["event"] == "answered" {
            assert_eq!(event["by"], "goal", "{event}");
            assert_eq!(event["goal"], id(&goal), "{event}");
            assert_eq!(event["ok"], true, "{event}");
            steps.push(event["step"].as_str().unwrap().to_owned());
        }
    }
    assert_eq!(steps, ["look_at_tests", "approval"]);
    for line in lines(&run, "log.jsonl") {
        let text = line["summary"].as_str().unwrap_or_default();
        assert!(!text.contains("The person said"), "{line}");
        if line["step"] == "look_at_tests" || line["step"] == "approval" {
            assert!(text.contains(id(&goal)), "{line}");
        }
    }
    // The yes to the list is from the person.
    let events = lines(&goal, "events.jsonl");
    let own = events.iter().find(|e| e["event"] == "answered");
    let own = own.expect("the answer to the list");
    assert_eq!(own["by"], Value::Null, "{own}");
}

// ---------------------------------------------------------------------
// The sequence
// ---------------------------------------------------------------------

/// The names of the three files start with the same text, but no file is in
/// two tasks. So two runs work at the same time, and the third one waits.
#[test]
fn the_sheet_sets_the_maximum_of_runs_at_the_same_time() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "src/a", "");
    add(&dir, "02-b.txt", "src/ab", "");
    add(&dir, "03-c.txt", "src/abc", "");
    let goal = start(&dir);
    hold(&dir, "attack.a");
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.a");
    held(&dir, "attack.b");
    assert_eq!(runs_of(&dir, "c"), Vec::<PathBuf>::new());
    free(&dir, "attack.a");
    free(&dir, "attack.b");
    live.ends_good();
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(at_one_time(&dir), 2);
}

#[test]
fn two_tasks_with_the_same_file_do_not_work_at_the_same_time() {
    let pairs = [
        ("src/x.rs", "docs/y.md, src/x.rs"),
        ("`src/X.rs`", "./src/x.rs"),
        ("src/", "src/x.rs"),
        ("src/x.rs", "src"),
        ("src/*.rs", "src/x.rs"),
    ];
    for (one, two) in pairs {
        let dir = project(BLOCK);
        add(&dir, "01-a.txt", one, "");
        add(&dir, "02-b.txt", two, "");
        let goal = conduct(&dir);
        is_at(&goal, "Waiting", "approve_goal");
        assert_eq!(at_one_time(&dir), 1, "{one} and {two}");
    }
}

/// The clean copy of the goal can be a clone of one branch. The third task
/// still starts from the merge of the first.
#[test]
fn a_clone_of_one_branch_gets_each_merge() {
    let dir = project(BLOCK);
    three(&dir);
    fs::write(dir.join("bin/one-branch"), "").unwrap();
    let goal = conduct(&dir);
    is_at(&goal, "Waiting", "approve_goal");
    let found = read(&run_for(&dir, "c").join("found"));
    assert!(found.contains("part-a.txt"), "{found}");
}

/// The folder has the name of the temporary folder of a push at work. Its link
/// has no target, so each copy of this folder gives an error. The goal and the
/// task each make one clone.
#[test]
fn a_clone_does_not_copy_the_temporary_folder_of_a_push() {
    let dir = project(BLOCK);
    let objects = dir.join("bin/origin.git/objects");
    let folder = objects.join("tmp_objdir-incoming-test");
    fs::create_dir(&folder).unwrap();
    symlink("no-file", folder.join("link")).unwrap();
    gets_the_approval(&dir);
}

/// A record of a merge is not sufficient. The trial branch must have it.
#[test]
fn a_task_waits_for_the_merge_commit_on_the_trial_branch() {
    let dir = project(BLOCK);
    three(&dir);
    fs::write(dir.join("bin/no-push.a"), "").unwrap();
    let goal = conduct(&dir);
    is_done(&run_for(&dir, "a"));
    assert_eq!(files(&dir, &trial(&goal)), ["part-b.txt"]);
    assert_eq!(runs_of(&dir, "c"), Vec::<PathBuf>::new());
    is_at(&goal, "Stopped", "work");
    tells(&dir, &goal, "Waits:", "03-c.txt", &["01-a.txt"]);
}

// ---------------------------------------------------------------------
// The rule for the two answers
// ---------------------------------------------------------------------

/// The goal starts with one task. Its run waits for the person at `step`, and
/// `status` of the goal tells `word` and the two next commands.
fn waits_at(dir: &Path, step: &str, word: &str) -> PathBuf {
    add(dir, "01-a.txt", "part-a.txt", "");
    let first = tip(dir, "master");
    let goal = conduct(dir);
    let run = run_for(dir, "a");
    is_at(&run, "Waiting", step);
    is_at(&goal, "Stopped", "work");
    let answer = format!("codeumbrella answer {} {step} yes", id(&run));
    let next = format!("codeumbrella resume {}", id(&goal));
    let words = [step, word, answer.as_str(), next.as_str()];
    tells(dir, &goal, "Waits:", "01-a.txt", &words);
    let cause = state(&run)["goal_cause"].to_string();
    assert!(cause.contains(word), "no {word}: {cause}");
    assert_eq!(tip(dir, "master"), first, "{word}");
    goal
}

#[test]
fn an_attack_that_is_not_complete_gets_no_yes() {
    let dir = project(BLOCK);
    let text = "Not complete: one part had no check.";
    reply(&dir, "attack.a", true, text);
    let goal = waits_at(&dir, "look_at_tests", "Not complete:");
    // The person answers, and then the goal goes on.
    yes(&dir, &run_for(&dir, "a"), "look_at_tests");
    is_at(&run_for(&dir, "a"), "Waiting", "approval");
    resume(&dir, &goal);
    is_done(&run_for(&dir, "a"));
    is_at(&goal, "Waiting", "approve_goal");
}

#[test]
fn a_run_with_no_attacker_gets_no_yes_for_its_tests() {
    let dir = project(BLOCK);
    change_sheet(&dir, "role: attacker", "role: reviewer");
    waits_at(&dir, "look_at_tests", "attacker");
}

/// Puts a planner step that writes the paper `paper` before the step `next`.
fn add_planner(dir: &Path, paper: &str, next: &str) {
    let to = format!("next: {next}}}");
    change_sheet(dir, &to, "next: plan}");
    let worker = "role: planner, provider: claude, model: m, effort: low";
    let plan = format!("  plan: {{{worker}, writes: [{paper}], {to}\n");
    let attack = "  attack: {role";
    change_sheet(dir, attack, &format!("{plan}{attack}"));
}

/// This is a wall. The attack was for a different plan. Each attack gets a
/// new plan after it here, so the run stops the circle after 3 new attacks.
#[test]
fn a_plan_that_always_changes_after_the_attack_gets_no_yes() {
    for paper in ["spec", "tests"] {
        let dir = project(BLOCK);
        add_planner(&dir, paper, "look_at_tests");
        change_sheet(&dir, "effort: low, max_tries: 3, ", "effort: low, ");
        waits_at(&dir, "look_at_tests", "changed after the attack");
        assert_eq!(calls(&dir, "attack.a"), 4, "{paper}");
    }
}

/// A bad attack goes to a planner step that writes the spec. The question
/// comes directly after that step, with no attack between them.
fn correct_after_attack(dir: &Path) {
    let from = "max_tries: 3, next: look_at_tests}";
    let to = "max_tries: 3, on_bad: fix, next: look_at_tests}";
    change_sheet(dir, from, to);
    let worker = "role: planner, provider: claude, model: m, effort: low";
    let more = "writes: [spec], max_tries: 3, next: look_at_tests";
    let attack = "  attack: {role";
    let fix = format!("  fix: {{{worker}, {more}}}\n{attack}");
    change_sheet(dir, attack, &fix);
}

/// The count of the questions of the step `step` of a run.
fn questions(run: &Path, step: &str) -> usize {
    let events = lines(run, "events.jsonl");
    let is_question = |e: &&Value| e["event"] == "asked" && e["step"] == step;
    events.iter().filter(is_question).count()
}

/// Adds a command step `note` that does nothing and goes to `next`.
fn add_note(dir: &Path, next: &str) {
    let run = r#"run: [[shop, note, "{run}"]]"#;
    let build = "  build:";
    let note = format!("  note: {{type: command, max_tries: 9, {run}, next: {next}}}\n");
    change_sheet(dir, build, &format!("{note}{build}"));
}

/// No step changes the plan after the bad attack, so there is no new attack.
#[test]
fn a_bad_attack_with_no_changed_plan_gets_no_yes() {
    let dir = project(BLOCK);
    add_note(&dir, "look_at_tests");
    let from = "max_tries: 3, next: look_at_tests}";
    let to = "max_tries: 3, on_bad: note, next: look_at_tests}";
    change_sheet(&dir, from, to);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    waits_at(&dir, "look_at_tests", "The plan has a fault.");
    assert_eq!(calls(&dir, "attack.a"), 1);
}

#[test]
fn a_corrected_plan_gets_a_new_attack_and_then_the_yes() {
    let dir = project(BLOCK);
    correct_after_attack(&dir);
    reply(&dir, "attack.a.once", false, "The plan has a fault.");
    gets_the_approval(&dir);
    assert_eq!(calls(&dir, "fix.a"), 1);
    assert_eq!(calls(&dir, "attack.a"), 2);
    assert_eq!(questions(&run_for(&dir, "a"), "look_at_tests"), 1);
}

/// The correction step has a maximum of 3 tries, and it works 4 times here.
/// The run must come to the question, and must not stop at that step.
#[test]
fn a_plan_with_only_bad_attacks_comes_to_the_question() {
    let dir = project(BLOCK);
    correct_after_attack(&dir);
    // In the default sheet, the last attack step has no `max_tries`.
    let from = "max_tries: 3, on_bad: fix";
    change_sheet(&dir, from, "on_bad: fix");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    waits_at(&dir, "look_at_tests", "changed after the attack");
    assert_eq!(calls(&dir, "attack.a"), 4);
    assert_eq!(calls(&dir, "fix.a"), 4);
}

/// A run with no goal has its usual path.
#[test]
fn a_corrected_plan_of_a_run_of_the_person_gets_no_new_attack() {
    let dir = project(BLOCK);
    correct_after_attack(&dir);
    reply(&dir, "attack.z.once", false, "The plan has a fault.");
    let args = ["--min-free-gb", "0", "run", "Make part z"];
    let run = run_of(&dir, &good(&dir, &args));
    is_at(&run, "Waiting", "look_at_tests");
    assert_eq!(calls(&dir, "attack.z"), 1);
    // The run of a goal with the same sheet gets the new attack.
    reply(&dir, "attack.a.once", false, "The plan has a fault.");
    gets_the_approval(&dir);
    assert_eq!(calls(&dir, "attack.a"), 2);
}

#[test]
fn a_plan_from_before_the_attack_gets_the_yes() {
    let dir = project(BLOCK);
    add_planner(&dir, "spec", "attack");
    gets_the_approval(&dir);
}

/// The person can change a paper while the run waits.
#[test]
fn a_paper_that_changed_during_the_wait_gets_no_yes() {
    let dir = project(BLOCK);
    add_planner(&dir, "spec", "attack");
    add(&dir, "01-a.txt", "part-a.txt", "");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    let run = run_for(&dir, "a");
    drop_file(&dir, "attack.a");
    resume(&dir, &run);
    is_at(&run, "Waiting", "look_at_tests");
    fs::write(run.join("papers/spec/more.md"), "More.\n").unwrap();
    resume(&dir, &goal);
    is_at(&run, "Waiting", "look_at_tests");
    let cause = ["changed after the attack"];
    tells(&dir, &goal, "Waits:", "01-a.txt", &cause);
    // The first attack was bad, and the second one was good.
    assert_eq!(calls(&dir, "attack.a"), 2);
}

/// A bad result of the fan goes to the step `step`.
fn check_goes_to(dir: &Path, step: &str) {
    let next = "fan: [check_tests], next: push";
    let back = format!("fan: [check_tests], on_bad: {step}, next: push");
    change_sheet(dir, next, &back);
}

/// This is a wall. The person said no, and a new attack of the same plan is
/// good. The rule must not say yes to that plan.
#[test]
fn a_no_of_the_person_gets_no_yes_of_the_rule() {
    let dir = project(BLOCK);
    let from = "look_at_tests: {type: person, next: build}";
    let to = "look_at_tests: {type: person, on_bad: attack, next: build}";
    change_sheet(&dir, from, to);
    let text = "Not complete: one part had no check.";
    reply(&dir, "attack.a.once", true, text);
    let goal = waits_at(&dir, "look_at_tests", "Not complete:");
    let run = run_for(&dir, "a");
    good(&dir, &words(&run, "look_at_tests", "no"));
    is_at(&run, "Waiting", "look_at_tests");
    assert_eq!(calls(&dir, "attack.a"), 2);
    assert_eq!(questions(&run, "look_at_tests"), 2);
    resume(&dir, &goal);
    is_at(&run, "Waiting", "look_at_tests");
    is_at(&goal, "Stopped", "work");
    tells(&dir, &goal, "Waits:", "01-a.txt", &["second time"]);
    let cause = state(&run)["goal_cause"].to_string();
    assert!(cause.contains("second time"), "{cause}");
}

/// The two papers did not change, so a second yes can go in a circle.
#[test]
fn a_question_that_comes_a_second_time_goes_to_the_person() {
    let dir = project(BLOCK);
    check_goes_to(&dir, "attack");
    reply(&dir, "check_tests.a.once", false, "A test is bad.");
    waits_at(&dir, "look_at_tests", "second time");
}

#[test]
fn a_changed_plan_gets_a_second_yes() {
    let dir = project(BLOCK);
    add_planner(&dir, "spec", "attack");
    let from = "writes: [spec], next: attack}";
    let to = "writes: [spec], max_tries: 3, next: attack}";
    change_sheet(&dir, from, to);
    check_goes_to(&dir, "plan");
    fs::write(dir.join("bin/plan.a.new"), "").unwrap();
    reply(&dir, "check_tests.a.once", false, "A test is bad.");
    gets_the_approval(&dir);
    assert_eq!(calls(&dir, "plan.a"), 2);
    assert_eq!(questions(&run_for(&dir, "a"), "look_at_tests"), 2);
}

/// The merge of the part `a` gives a bad result `count` times. Then the run
/// goes to `step`, and the question `approval` comes again.
fn merge_again(dir: &Path, step: &str, count: u32) {
    fs::write(dir.join("bin/again.a"), format!("{count}\n")).unwrap();
    let path = dir.join(SHEET);
    let text = read(&path);
    fs::write(path, format!("{text}    on_bad: {step}\n")).unwrap();
}

/// Two runs at the same time can each change one more file, for example a
/// changelog. Then the second one gets a new commit and a new question.
#[test]
fn a_new_commit_gets_a_new_approval() {
    let dir = project(BLOCK);
    let build = "build: {type: command, ";
    change_sheet(&dir, build, &format!("{build}max_tries: 9, "));
    merge_again(&dir, "build", 1);
    gets_the_approval(&dir);
    assert_eq!(questions(&run_for(&dir, "a"), "approval"), 2);
}

#[test]
fn a_question_gets_three_yeses_at_the_maximum() {
    let dir = project(BLOCK);
    let build = "build: {type: command, ";
    change_sheet(&dir, build, &format!("{build}max_tries: 9, "));
    merge_again(&dir, "build", 3);
    waits_at(&dir, "approval", "3 times");
    assert_eq!(questions(&run_for(&dir, "a"), "approval"), 4);
}

#[test]
fn an_approval_for_the_same_commit_goes_to_the_person() {
    let dir = project(BLOCK);
    let push = "  push:\n";
    change_sheet(&dir, push, &format!("{push}    max_tries: 9\n"));
    merge_again(&dir, "push", 1);
    waits_at(&dir, "approval", "second time");
}

#[test]
fn a_run_with_no_check_gets_no_approval() {
    let dir = project(BLOCK);
    change_sheet(&dir, "next: check}", "next: push}");
    waits_at(&dir, "approval", "check");
}

/// This is a wall. A sheet with no fan step has no checkers.
#[test]
fn a_sheet_with_no_fan_step_gets_no_approval() {
    let dir = project(BLOCK);
    let worker = "role: checker, provider: claude, model: m, effort: low";
    change_sheet(&dir, &format!("  check_tests: {{{worker}}}\n"), "");
    let fan = "check: {type: fan, fan: [check_tests], ";
    let command = r#"check: {type: command, run: [[shop, sure, "{run}"]], "#;
    change_sheet(&dir, fan, command);
    waits_at(&dir, "approval", "no fan step");
}

/// This is a wall. The checkers gave a result, but it is bad.
#[test]
fn a_run_with_a_bad_check_gets_no_approval() {
    let dir = project(BLOCK);
    add_note(&dir, "push");
    check_goes_to(&dir, "note");
    reply(&dir, "check_tests.a", false, "A test is bad.");
    waits_at(&dir, "approval", "check");
}

/// This is a wall. The merge step reads the target branch from this ref.
#[test]
fn a_run_that_goes_to_the_default_branch_gets_no_approval() {
    let dir = project(BLOCK);
    let next = "    next: approval\n";
    let ref_name = "refs/remotes/origin";
    let folder = r#"".codeumbrella/runs/{run}/clean""#;
    let set = format!("symbolic-ref, {ref_name}/HEAD, {ref_name}/master");
    let line = format!("      - [git, -C, {folder}, {set}]\n{next}");
    change_sheet(&dir, next, &line);
    waits_at(&dir, "approval", "master");
}

/// One check of the record of the GitHub checks.
fn check(name: &str, result: &str) -> String {
    format!(r#"{{"name":"{name}","workflow":"ci","result":"{result}"}}"#)
}

/// One line of the record of the GitHub checks. The commit `SHA` becomes the
/// pushed commit of the run.
fn record_line(commit: &str, checks: &str, missing: &str) -> String {
    let line = format!(r#"{{"commit":"{commit}","checks":[{checks}],"missing":[{missing}]}}"#);
    format!("{line}\n")
}

/// Sets the record of the GitHub checks of each run.
fn record(dir: &Path, commit: &str, checks: &str, missing: &str) {
    let line = record_line(commit, checks, missing);
    fs::write(dir.join("bin/checks"), line).unwrap();
}

/// A commit that no run has.
const OTHER: &str = "1111111111111111111111111111111111111111";

/// A goal with one task gets both answers of the rule.
fn gets_the_approval(dir: &Path) {
    add(dir, "01-a.txt", "part-a.txt", "");
    let goal = conduct(dir);
    is_at(&goal, "Waiting", "approve_goal");
    is_done(&run_for(dir, "a"));
}

#[test]
fn a_check_with_a_bad_result_gets_no_approval() {
    let gone = r#"{"name":"late","workflow":"ci"}"#;
    let good = check("unit", "good");
    let bad = check("build", "bad");
    let open = check("build", "no result");
    let cases = [
        (format!("{good},{bad}"), "", "build"),
        (format!("{good},{open}"), "", "build"),
        (good, gone, "late"),
    ];
    for (checks, missing, name) in cases {
        let dir = project(BLOCK);
        record(&dir, "SHA", &checks, missing);
        waits_at(&dir, "approval", name);
    }
}

/// An error of `gh` gives no record, and that is not a good check.
#[test]
fn a_run_with_no_good_check_gets_no_approval() {
    let good = check("build", "good");
    let skipped = check("build", "skipped");
    let cases = [
        None,
        Some(("SHA", "")),
        Some(("SHA", skipped.as_str())),
        Some((OTHER, good.as_str())),
    ];
    for case in cases {
        let dir = project(BLOCK);
        match case {
            Some((commit, checks)) => record(&dir, commit, checks, ""),
            None => drop_file(&dir, "checks"),
        }
        waits_at(&dir, "approval", "no good check");
    }
}

/// The bad line is for an earlier commit, so it does not count.
#[test]
fn good_and_skipped_checks_get_the_approval() {
    let dir = project(BLOCK);
    let before = record_line(OTHER, &check("build", "bad"), "");
    let both = [check("build", "good"), check("docs", "skipped")];
    let now = record_line("SHA", &both.join(","), "");
    fs::write(dir.join("bin/checks"), before + &now).unwrap();
    gets_the_approval(&dir);
}

/// Only the last line for the commit counts.
#[test]
fn a_bad_record_after_a_good_one_gets_no_approval() {
    let dir = project(BLOCK);
    let before = record_line("SHA", &check("build", "good"), "");
    let now = record_line("SHA", &check("build", "bad"), "");
    fs::write(dir.join("bin/checks"), before + &now).unwrap();
    waits_at(&dir, "approval", "build");
}

/// A project with the line `checks: local`. `text` is the record of its local
/// checks. The record of the GitHub checks is there too, and does not count.
fn local_project(text: Option<&str>) -> common::TempDir {
    let dir = project(BLOCK);
    let start = "start: copy\n";
    change_sheet(&dir, start, &format!("checks: local\n{start}"));
    if let Some(text) = text {
        fs::write(dir.join("bin/local"), text).unwrap();
    }
    dir
}

#[test]
fn good_local_checks_get_the_approval() {
    let dir = local_project(Some("commit SHA\ngood unit\ngood build\n"));
    // With local checks, there is no record of the GitHub checks.
    drop_file(&dir, "checks");
    gets_the_approval(&dir);
}

#[test]
fn local_checks_with_no_good_result_get_no_approval() {
    let other = format!("commit {OTHER}\ngood unit\n");
    let cases = [
        (Some("commit SHA\ngood unit\nbad build\n"), "build"),
        (Some("commit SHA\ngood unit\nlate build\n"), "build"),
        (Some("commit SHA\n"), "no good check"),
        (Some(other.as_str()), "no good check"),
        (None, "no good check"),
    ];
    for (text, word) in cases {
        let dir = local_project(text);
        waits_at(&dir, "approval", word);
    }
}

/// Only two questions have a rule. A different one is for the person.
#[test]
fn a_different_question_of_a_run_goes_to_the_person() {
    let dir = project(BLOCK);
    change_sheet(&dir, "next: look_at_tests}", "next: more}");
    let from = "  look_at_tests:";
    let more = "  more: {type: person, next: look_at_tests}\n";
    change_sheet(&dir, from, &format!("{more}{from}"));
    waits_at(&dir, "more", "more");
}

// ---------------------------------------------------------------------
// A stop, a change and a new start
// ---------------------------------------------------------------------

/// Example E4 of the task.
#[test]
fn a_stop_holds_only_the_tasks_that_need_it() {
    let dir = project(BLOCK);
    three(&dir);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "work");
    is_at(&run_for(&dir, "a"), "Stopped", "attack");
    is_done(&run_for(&dir, "b"));
    assert_eq!(runs_of(&dir, "c"), Vec::<PathBuf>::new());
    assert!(queue_file(&dir, &goal, "03-c.txt").exists());
    let b = run_for(&dir, "b");
    tells(&dir, &goal, "Done:", "02-b.txt", &[id(&b)]);
    let cause = ["The plan has a fault."];
    tells(&dir, &goal, "Waits:", "01-a.txt", &cause);
    tells(&dir, &goal, "Waits:", "03-c.txt", &["01-a.txt"]);
    let shown = good(&dir, &["status", id(&goal)]);
    assert!(shown.contains("\nGoal:     1 of 3 tasks\n"), "{shown}");
    // The person repairs the cause, and the goal goes on.
    drop_file(&dir, "attack.a");
    resume(&dir, &run_for(&dir, "a"));
    is_at(&run_for(&dir, "a"), "Waiting", "look_at_tests");
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        is_done(&run_for(&dir, part));
    }
    assert_eq!(calls(&dir, "attack.b"), 1);
    let shown = good(&dir, &["status", id(&goal)]);
    assert!(shown.contains("\nGoal:     3 of 3 tasks\n"), "{shown}");
}

/// The note has a line for each task that is not complete, with its cause.
#[test]
fn the_note_of_a_stopped_goal_names_each_task_that_is_not_complete() {
    let dir = project(BLOCK);
    three(&dir);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "work");
    let note = state(&goal)["note"].as_str().unwrap().to_owned();
    // The cause of the third task is the first task, so its line names two.
    let is_named = |l: &&str| l.contains("01-a.txt");
    let named = note.lines().filter(is_named);
    let (third, first): (Vec<&str>, Vec<&str>) = named.partition(|l| l.contains("03-c.txt"));
    assert_eq!((first.len(), third.len()), (1, 1), "{note}");
    assert!(first[0].contains("The plan has a fault."), "{note}");
    assert!(!note.contains("02-b.txt"), "{note}");
}

/// `codeumbrella clean` keeps the copies that a stopped goal uses. It removes
/// those of a complete task run.
#[test]
fn a_stopped_goal_goes_on_after_the_command_clean() {
    let dir = project(BLOCK);
    three(&dir);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "work");
    let first = run_for(&dir, "a");
    good(&dir, &["clean"]);
    assert!(goal.join("clean").exists(), "no copy of the goal");
    assert!(first.join("work").exists(), "no copy of the task run");
    let complete = run_for(&dir, "b").join("work");
    assert!(!complete.exists(), "the copy of a complete run stays");
    drop_file(&dir, "attack.a");
    resume(&dir, &first);
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        is_done(&run_for(&dir, part));
    }
    let parts = ["part-a.txt", "part-b.txt", "part-c.txt"];
    assert_eq!(files(&dir, &trial(&goal)), parts);
}

/// The first task run stopped, and the goal is at work or its command is dead.
/// The command must not remove the work of that run.
#[test]
fn the_command_clean_keeps_a_stopped_run_of_a_goal_that_is_running() {
    let dir = project(BLOCK);
    three(&dir);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = start(&dir);
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.b");
    becomes(&dir, "a", "Stopped");
    let first = run_for(&dir, "a");
    // With a lock, the command keeps the copies for a different cause.
    let is_free = || !first.join("lock").exists();
    common::wait_for(common::SILENCE, "no lock", || 0, is_free);
    is_at(&goal, "Running", "work");
    good(&dir, &["clean"]);
    assert!(first.join("work").exists(), "no copy during the work");
    let second = lock_number(&run_for(&dir, "b"));
    drop(live);
    kill(&second);
    is_at(&goal, "Running", "work");
    good(&dir, &["clean"]);
    assert!(first.join("work").exists(), "no copy after the kill");
    free(&dir, "attack.b");
    drop_file(&dir, "attack.a");
    resume(&dir, &first);
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
}

/// A person who gives up a goal names it, and the disk gets free.
#[test]
fn the_command_clean_with_the_id_of_a_stopped_goal_removes_its_copies() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "work");
    good(&dir, &["clean", id(&goal)]);
    assert!(!goal.join("clean").exists(), "the copy stays");
}

/// A project with one task. It has three more steps between the runs and the
/// last question. The step `join` takes the commit of the trial branch. It has
/// one try, so a second start needs a new count of its tries.
fn repair_project() -> common::TempDir {
    let dir = project(&BLOCK.replace("again: try", "again: join"));
    add(&dir, "01-a.txt", "part-a.txt", "");
    let work = "work: {type: runs, next: try}";
    change_sheet(&dir, work, &work.replace("try", "join"));
    let shop = |step: &str, more: &str, next: &str| {
        let run = format!(r#"run: [[shop, {step}, "{{run}}"]]"#);
        format!("  {step}: {{type: command, {more}{run}, next: {next}}}\n")
    };
    let join = shop("join", "max_tries: 1, ", "prove");
    let new = join + &shop("prove", "", "try") + &shop("show", "", "approve_goal");
    let old = shop("try", "", "approve_goal");
    change_sheet(&dir, &old, &(new + &shop("try", "", "show")));
    dir
}

/// Pushes a commit with the file `repair.txt` to the trial branch, as a person
/// does. Gives the commit.
fn push_repair(dir: &Path, goal: &Path) -> String {
    let copy = dir.join("repair");
    let branch = trial(goal);
    let words = ["clone", "-q", "-b", &branch, "bin/origin.git", "repair"];
    git(dir, &words);
    fs::write(copy.join("repair.txt"), "a repair\n").unwrap();
    git(&copy, &["add", "."]);
    git(&copy, &["commit", "--quiet", "-m", "repair"]);
    git(&copy, &["push", "--quiet", "origin", &branch]);
    tip(dir, &branch)
}

/// The test of the goal must get the commit of the repair.
#[test]
fn a_repair_after_a_bad_test_of_the_goal_gets_the_test() {
    let dir = repair_project();
    fs::write(dir.join("bin/fault"), "").unwrap();
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "prove");
    let first = tip(&dir, &trial(&goal));
    let repaired = push_repair(&dir, &goal);
    assert_ne!(first, repaired);
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    let proved = read(&dir.join("bin/proved"));
    let commits: Vec<&str> = proved.lines().collect();
    assert_eq!(commits, [first, repaired]);
    assert_eq!(runs_of(&dir, "a").len(), 1);
}

/// The step that shows the examples reads the same result again. So the
/// examples must run again.
#[test]
fn an_example_with_no_result_runs_again_after_a_new_start() {
    let dir = repair_project();
    fs::write(dir.join("bin/half"), "").unwrap();
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "show");
    let tried = || read(&dir.join("bin/tried")).lines().count();
    assert_eq!(tried(), 1);
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(tried(), 2);
    // A stop at the question itself gives only the question again.
    good(&dir, &words(&goal, "approve_goal", "no"));
    is_at(&goal, "Stopped", "approve_goal");
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(tried(), 2);
}

/// A person puts the task of a stopped run back into the queue.
#[test]
fn a_task_that_went_back_to_the_queue_starts_a_new_run() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    good(&dir, &["requeue", id(&run_for(&dir, "a"))]);
    drop_file(&dir, "attack.a");
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    assert_eq!(runs_of(&dir, "a").len(), 2);
}

/// A kill can come before the task file goes to its run. That folder has a
/// notebook and no `task.txt`, so it is no run of the task.
#[test]
fn a_run_folder_with_no_task_file_does_not_count() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    let name = format!("{}-01-a.txt", id(&goal));
    let mut half = state(&goal);
    let task = goal.join("papers/tasks").join(&name);
    half["task"] = json!(read(&task));
    half["status"] = json!("Running");
    half["at"] = json!("copy");
    half["goal"] = json!(id(&goal));
    let folder = dir.join(RUNS).join("run-1-1");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("state.json"), half.to_string()).unwrap();
    let mut event = json!({"seq": 1, "time": "2025-12-01T11:10:00Z"});
    event["event"] = json!("started");
    event["queue_file"] = json!(name);
    fs::write(folder.join("events.jsonl"), format!("{event}\n")).unwrap();
    yes(&dir, &goal, "look_at_tasks");
    is_at(&goal, "Waiting", "approve_goal");
    let runs = runs_of(&dir, "a");
    let own: Vec<&PathBuf> = runs.iter().filter(|r| **r != folder).collect();
    assert_eq!(own.len(), 1, "{runs:?}");
    is_done(own[0]);
}

/// A full disk refuses each start. A second try of the same goal command
/// would never end.
#[test]
fn a_task_that_cannot_start_gets_one_try() {
    let dir = project(BLOCK);
    three(&dir);
    common::put_tool(&dir.join("bin"), "df", FULL_DISK);
    let goal = start(&dir);
    // With no option, the usual limit of the free space counts.
    good(&dir, &["answer", id(&goal), "look_at_tasks", "yes"]);
    is_at(&goal, "Stopped", "work");
    tells(&dir, &goal, "Waits:", "01-a.txt", &["free"]);
    // The third task needs the first, so it has no try.
    let tries = read(&dir.join("bin/df.txt"));
    assert_eq!(tries.lines().count(), 2, "{tries}");
    for name in ["01-a.txt", "02-b.txt", "03-c.txt"] {
        assert!(queue_file(&dir, &goal, name).exists(), "{name}");
    }
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
}

/// The network can go away during the work. The work of now goes on.
#[test]
fn an_error_of_the_fetch_holds_only_new_starts() {
    let dir = project(BLOCK);
    common::put_tool(&dir.join("bin"), "git", GIT);
    three(&dir);
    let goal = start(&dir);
    hold(&dir, "attack.a");
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.a");
    held(&dir, "attack.b");
    fs::write(dir.join("bin/no-fetch"), "").unwrap();
    free(&dir, "attack.a");
    becomes(&dir, "a", "Done");
    free(&dir, "attack.b");
    live.ends();
    is_done(&run_for(&dir, "b"));
    assert_eq!(runs_of(&dir, "c"), Vec::<PathBuf>::new());
    is_at(&goal, "Stopped", "work");
    let note = state(&goal)["note"].to_string();
    assert!(note.contains("the network is away"), "{note}");
}

/// The goal looks at the run folders after each end of a task run.
#[test]
fn a_task_that_the_person_repairs_during_the_work_goes_on() {
    let dir = project(BLOCK);
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    three(&dir);
    let goal = start(&dir);
    reply(&dir, "attack.a", false, "The plan has a fault.");
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.b");
    becomes(&dir, "a", "Stopped");
    drop_file(&dir, "attack.a");
    // The first command of this run can hold its lock for a short time.
    let first = run_for(&dir, "a");
    let args = ["--min-free-gb", "0", "resume", id(&first)];
    let ready = || cu(&dir, &args).status.success();
    common::wait_for(common::SILENCE, "the repair", || 0, ready);
    free(&dir, "attack.b");
    live.ends_good();
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        is_done(&run_for(&dir, part));
    }
    assert_eq!(calls(&dir, "attack.a"), 2);
}

/// The text of a worker must not change what the terminal shows.
#[test]
fn status_of_a_goal_shows_no_terminal_code_of_a_worker() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let text = "\u{1b}[31mThe plan\u{202e} is bad.\nGoal:     9 of 9 tasks";
    reply(&dir, "attack.a", false, text);
    let goal = conduct(&dir);
    let cause = ["The plan", "is bad."];
    tells(&dir, &goal, "Waits:", "01-a.txt", &cause);
    let shown = good(&dir, &["status", id(&goal)]);
    for code in ["\u{1b}", "[31m", "\u{202e}", "\nGoal:     9"] {
        assert!(!shown.contains(code), "{code:?}: {shown:?}");
    }
}

/// This is a wall. The yes was for a different text.
#[test]
fn a_task_that_changed_after_the_yes_does_not_start() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    add(&dir, "02-b.txt", "part-b.txt", "01-a.txt");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    let file = queue_file(&dir, &goal, "02-b.txt");
    let text = read(&file);
    fs::write(&file, format!("{text}Do more.\n")).unwrap();
    drop_file(&dir, "attack.a");
    resume(&dir, &run_for(&dir, "a"));
    resume(&dir, &goal);
    is_done(&run_for(&dir, "a"));
    is_at(&goal, "Stopped", "work");
    assert_eq!(runs_of(&dir, "b"), Vec::<PathBuf>::new());
    let cause = ["changed after the yes"];
    tells(&dir, &goal, "Waits:", "02-b.txt", &cause);
    // With the text of the yes, the task starts.
    fs::write(&file, text).unwrap();
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    is_done(&run_for(&dir, "b"));
}

#[test]
fn a_run_with_a_changed_task_gets_no_yes() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    reply(&dir, "attack.a", false, "The plan has a fault.");
    let goal = conduct(&dir);
    let run = run_for(&dir, "a");
    let task = run.join("task.txt");
    let text = read(&task);
    fs::write(&task, format!("{text}Do more.\n")).unwrap();
    drop_file(&dir, "attack.a");
    resume(&dir, &run);
    resume(&dir, &goal);
    is_at(&run, "Waiting", "look_at_tests");
    let cause = ["changed after the yes"];
    tells(&dir, &goal, "Waits:", "01-a.txt", &cause);
}

/// The number of the command that has the lock of `run`: the first line of its
/// file `lock`.
///
/// # Panics
///
/// With no file `lock`, or with no number in its first line.
pub fn lock_number(run: &Path) -> String {
    let path = run.join("lock");
    let text = read(&path);
    let number = text.lines().next().filter(|line| !line.is_empty());
    let number = number.unwrap_or_else(|| panic!("no number in {}", path.display()));
    number.to_owned()
}

/// Example E5 of the task. The kill ends the command of the goal and the
/// command of the second task.
#[test]
fn after_a_kill_no_task_runs_a_second_time() {
    let dir = project(&block(1));
    three(&dir);
    let goal = start(&dir);
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.b");
    let second = lock_number(&run_for(&dir, "b"));
    drop(live);
    kill(&second);
    is_done(&run_for(&dir, "a"));
    is_at(&goal, "Running", "work");
    free(&dir, "attack.b");
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        is_done(&run_for(&dir, part));
    }
    assert_eq!(calls(&dir, "attack.a"), 1);
    assert_eq!(calls(&dir, "check_tests.a"), 1);
}

/// The kill ends only the command of the goal, and its task command stays.
/// The next start ends that command, so no two workers do the same task.
#[test]
fn after_a_kill_of_only_the_goal_command_a_worker_starts_one_time() {
    let dir = project(&block(1));
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    three(&dir);
    let goal = start(&dir);
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.b");
    live.dies();
    drop_file(&dir, "attack.b.held");
    let args = ["--min-free-gb", "0", "resume", id(&goal)];
    let live = Live::start(&dir, &args);
    held(&dir, "attack.b");
    assert_eq!(calls(&dir, "attack.b"), 2);
    free(&dir, "attack.b");
    live.ends_good();
    is_at(&goal, "Waiting", "approve_goal");
    for part in ["a", "b", "c"] {
        is_done(&run_for(&dir, part));
    }
    assert_eq!(calls(&dir, "attack.a"), 1);
    assert_eq!(calls(&dir, "attack.b"), 2);
}

/// The person stopped the task run once, and it went on. That old stop does not
/// hide a later kill.
#[test]
fn an_old_stop_of_a_task_run_does_not_hide_a_kill() {
    let dir = project(BLOCK);
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    hold(&dir, "attack.a");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.a");
    let task = run_for(&dir, "a");
    let stopped = json!({"step": "attack", "why": "person_stop"});
    codeumbrella::log::event(&task, "stopped", stopped);
    let resumed = json!({"step": "attack", "by": "person"});
    codeumbrella::log::event(&task, "resumed", resumed);
    drop_file(&dir, "attack.a.held");
    kill(&lock_number(&task));
    held(&dir, "attack.a");
    assert_eq!(calls(&dir, "attack.a"), 2);
    free(&dir, "attack.a");
    live.ends_good();
    is_at(&goal, "Waiting", "approve_goal");
}

/// With no `alive`, a different run sees a task run as dead.
#[test]
fn a_task_run_has_the_heartbeat_of_a_usual_run() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    hold(&dir, "attack.a");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.a");
    let alive = run_for(&dir, "a").join("alive");
    common::wait_for(common::SILENCE, "alive", || 0, || alive.exists());
    free(&dir, "attack.a");
    live.ends_good();
}

/// The goal command prints one line at the start and one at the end.
#[test]
fn the_output_of_each_task_run_goes_into_a_file_of_the_goal() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    let text = good(&dir, &words(&goal, "look_at_tasks", "yes"));
    let name = format!("{}-01-a.txt", id(&goal));
    for start in ["Start:", "End:"] {
        let is_line = |l: &&str| l.starts_with(start) && l.contains(&name);
        assert_eq!(text.lines().filter(is_line).count(), 1, "{text}");
    }
    let own = format!("{:<10}{}", "Run:", id(&run_for(&dir, "a")));
    assert!(!text.contains(&own), "{text}");
    let output = task_output(&goal, "01-a.txt");
    assert!(output.contains(&own), "{output}");
    // The person gave no such option. With it, Hollis refuses the command.
    let first = output.lines().next().unwrap_or_default();
    assert!(first.contains("goal-task"), "{output}");
    for option in ["--roles", "--sheet", "--step-minutes"] {
        assert!(!first.contains(option), "{first}");
    }
}

// ---------------------------------------------------------------------
// The walls
// ---------------------------------------------------------------------

/// Example E6 of the task.
#[test]
fn a_run_of_the_person_keeps_its_two_questions() {
    let dir = project(BLOCK);
    let args = ["--min-free-gb", "0", "run", "Make part z"];
    let run = run_of(&dir, &good(&dir, &args));
    is_at(&run, "Waiting", "look_at_tests");
    yes(&dir, &run, "look_at_tests");
    is_at(&run, "Waiting", "approval");
    assert_eq!(files(&dir, "master"), Vec::<String>::new());
    yes(&dir, &run, "approval");
    is_done(&run);
    assert_eq!(files(&dir, "master"), ["part-z.txt"]);
}

/// Only the command of the goal starts a run of the goal. The full disk keeps
/// the task in the queue. It needs no other task, so nothing else holds it.
#[test]
fn a_direct_start_of_a_task_of_the_goal_gives_an_error() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    common::put_tool(&dir.join("bin"), "df", FULL_DISK);
    let goal = start(&dir);
    good(&dir, &["answer", id(&goal), "look_at_tasks", "yes"]);
    is_at(&goal, "Stopped", "work");
    let file = queue_file(&dir, &goal, "01-a.txt");
    let name = file.file_name().unwrap().to_str().unwrap();
    let args = ["--min-free-gb", "0", "goal-task", id(&goal), name];
    refused(&dir, &args);
    // The goal is at work, but a different command has it.
    let path = goal.join("state.json");
    let text = read(&path).replace("\"Stopped\"", "\"Running\"");
    fs::write(&path, text).unwrap();
    is_at(&goal, "Running", "work");
    fs::write(goal.join("lock"), "1").unwrap();
    refused(&dir, &args);
    assert_eq!(runs_of(&dir, "a"), Vec::<PathBuf>::new());
    assert!(file.exists(), "the task left the queue");
}

#[test]
fn run_next_of_the_person_starts_no_task_of_the_goal() {
    let dir = project(BLOCK);
    three(&dir);
    fs::write(dir.join("bin/no-trial"), "").unwrap();
    let goal = conduct(&dir);
    is_at(&goal, "Stopped", "trial");
    let shown = good(&dir, &["queue"]);
    let is_held = |l: &&str| l.trim_start().starts_with("Held:");
    let causes: Vec<&str> = shown.lines().filter(is_held).collect();
    assert_eq!(causes.len(), 3, "{shown}");
    for cause in causes {
        assert!(cause.contains(id(&goal)), "{cause}");
    }
    refused(&dir, &NEXT);
    let own = dir.join(QUEUE).join("zz-own.txt");
    fs::write(&own, "Make part z\nFiles: z.txt\n").unwrap();
    let run = run_of(&dir, &good(&dir, &NEXT));
    is_at(&run, "Waiting", "look_at_tests");
    assert_eq!(state(&run)["goal"], Value::Null);
    // The person repairs the cause, and the goal does its tasks.
    drop_file(&dir, "no-trial");
    resume(&dir, &goal);
    is_at(&goal, "Waiting", "approve_goal");
}

#[test]
fn a_stop_of_the_goal_ends_a_run_that_waits() {
    let dir = project(BLOCK);
    let text = "Not complete: one part had no check.";
    reply(&dir, "attack.a", true, text);
    let goal = waits_at(&dir, "look_at_tests", "Not complete:");
    good(&dir, &["stop", id(&goal)]);
    let run = run_for(&dir, "a");
    is_at(&run, "Stopped", "look_at_tests");
    is_at(&goal, "Stopped", "work");
    refused(&dir, &words(&run, "look_at_tests", "yes"));
}

/// The words of a yes to the list, after the options `options`.
fn yes_with<'a>(goal: &'a Path, options: &[&'a str]) -> Vec<&'a str> {
    let yes = words(goal, "look_at_tasks", "yes");
    [options, &yes[..]].concat()
}

/// The default sheet and the default folder of the rules pages are not there.
/// The disk is full, so the default limit of the free space gives an error.
#[test]
fn a_run_of_the_goal_gets_the_options_of_the_goal_command() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    fs::rename(dir.join(SHEET), dir.join("other.yaml")).unwrap();
    let roles = dir.join(".codeumbrella/roles");
    fs::rename(roles, dir.join("other-roles")).unwrap();
    common::put_tool(&dir.join("bin"), "df", FULL_DISK);
    let options = ["--sheet", "other.yaml", "--roles", "other-roles"];
    good(&dir, &yes_with(&goal, &options));
    is_at(&goal, "Waiting", "approve_goal");
    is_done(&run_for(&dir, "a"));
    let output = task_output(&goal, "01-a.txt");
    let first = output.lines().next().unwrap_or_default();
    for option in ["--sheet other.yaml", "--roles other-roles"] {
        assert!(first.contains(option), "no {option}: {first}");
    }
}

/// With a limit of 0 minutes, a worker with no output stops immediately.
#[test]
fn a_worker_of_the_goal_gets_the_time_limit_of_the_goal_command() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    let goal = start(&dir);
    hold(&dir, "attack.a");
    good(&dir, &yes_with(&goal, &["--step-minutes", "0"]));
    is_at(&run_for(&dir, "a"), "Stopped", "attack");
    is_at(&goal, "Stopped", "work");
    let cause = ["did not end in 0 minutes"];
    tells(&dir, &goal, "Waits:", "01-a.txt", &cause);
}

/// This is a wall. A git config or a hook can start a command with no
/// sandbox. The test does not look at two commands from before. One is the
/// `set-head` of the sheet, and one reads `HEAD` for a fan.
#[test]
fn each_git_command_of_the_goal_starts_no_hook() {
    let dir = project(BLOCK);
    add(&dir, "01-a.txt", "part-a.txt", "");
    add(&dir, "02-b.txt", "part-b.txt", "01-a.txt");
    common::put_tool(&dir.join("bin"), "git", GIT);
    let goal = conduct(&dir);
    is_at(&goal, "Waiting", "approve_goal");
    let text = read(&dir.join("bin/git.txt"));
    let other = ["set-head", "--git-dir=.git rev-parse --verify HEAD"];
    let is_new = |l: &&str| !other.iter().any(|o| l.contains(o));
    let found: Vec<&str> = text.lines().filter(is_new).collect();
    assert!(found.iter().any(|l| l.contains(" fetch ")), "{text}");
    let walls = ["-c core.hooksPath=/dev/null", "-c core.fsmonitor=false"];
    for line in found {
        for wall in walls {
            assert!(line.contains(wall), "no {wall}: {line}");
        }
        let closed = line.starts_with("protocol=none ");
        assert!(closed || line.contains(" fetch "), "{line}");
        for part in ["a", "b"] {
            let work = format!("{}/work", id(&run_for(&dir, part)));
            assert!(!line.contains(&work), "{line}");
        }
    }
}

#[test]
fn status_shows_the_work_and_a_stop_of_the_goal_ends_its_runs() {
    let dir = project(BLOCK);
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    three(&dir);
    let goal = start(&dir);
    hold(&dir, "attack.a");
    hold(&dir, "attack.b");
    let live = Live::start(&dir, &words(&goal, "look_at_tasks", "yes"));
    held(&dir, "attack.a");
    held(&dir, "attack.b");
    let (a, b) = (run_for(&dir, "a"), run_for(&dir, "b"));
    tells(&dir, &goal, "At work:", "01-a.txt", &[id(&a), "attack"]);
    tells(&dir, &goal, "At work:", "02-b.txt", &[id(&b), "attack"]);
    tells(&dir, &goal, "Waits:", "03-c.txt", &["01-a.txt"]);
    // The test is the parent of the goal command, so it collects its end.
    let stop = Live::start(&dir, &["stop", id(&goal)]);
    live.ends();
    stop.ends_good();
    is_at(&goal, "Stopped", "work");
    is_at(&a, "Stopped", "attack");
    is_at(&b, "Stopped", "attack");
    assert_eq!(runs_of(&dir, "c"), Vec::<PathBuf>::new());
}
