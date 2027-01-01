//! Tests of the steps of the default sheet for a goal with the block
//! `conductor`. They run the commands of a step in a trial project with a
//! simulated `gh`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Worker};
use codeumbrella::graph::{Graph, Kind, Step};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

/// A git hook that leaves a mark when it starts.
const HOOK: &str = r#"#!/bin/sh
echo hook >> "$CU_DATA/hook.txt"
"#;

/// The block that the comment of the default sheet gives.
const BLOCK: &str =
    "conductor: {max_runs: 2, after: queue_tasks, next: open_trial, again: copy_trial}\n";

/// The steps after the queue, in their sequence.
const PATH: [&str; 12] = [
    "open_trial",
    "do_tasks",
    "copy_trial",
    "test_goal",
    "try_goal",
    "open_goal_pr",
    "check_goal_pr",
    "show_goal",
    "approve_goal",
    "merge_goal",
    "wait_for_goal",
    "clean_goal",
];

/// The run of the goal, and a run of one of its tasks.
pub(crate) const GOAL: &str = "run-1";
pub(crate) const TASK: &str = "run-2";

/// The trial branch of the goal.
pub(crate) const TRIAL: &str = "codeumbrella/run-1";

/// The branch of the run of the task.
const OWN: &str = "codeumbrella/run-2";

/// The link of the simulated PR.
pub(crate) const LINK: &str = "https://github.com/o/r/pull/7";

/// The simulated `gh`. It keeps its words. There is no open PR.
const GH: &str = r#"#!/bin/sh
echo "$@" >> "$CU_DATA/gh.txt"
case "$1 $2" in
"pr list") echo 0 ;;
"pr view") echo "no pull requests found" >&2; exit 1 ;;
*) echo https://github.com/o/r/pull/7 ;;
esac
"#;

/// The simulated `gh` for an open PR of the goal. The PR is at the commit in
/// `pushed` and has one good check. The project has no merge queue.
const OPEN_GH: &str = r#"#!/bin/sh
echo "$@" >> "$CU_DATA/gh.txt"
sha=$(cat .codeumbrella/runs/run-1/pushed)
link=https://github.com/o/r
case "$1 $2:$*" in
"pr view:"*baseRefName*)
  echo "OPEN master $sha $link/pull/7 7"
  echo "Make it."
  ;;
"pr view:"*) echo "$sha" ;;
"pr checks:"*)
  run=$link/actions/runs/1
  echo '[{"name":"build","bucket":"pass","workflow":"ci","link":"'"$run"'"}]'
  ;;
"pr list:"*) echo '[]' ;;
"api graphql:"*) echo "false|false|$sha||none|" ;;
"api repos/"*) ;;
"pr edit:"*) ;;
*) echo "the simulated gh does not know: $1 $2" >&2; exit 1 ;;
esac
"#;

/// The simulated `gh` for a PR that GitHub removed from the merge queue.
const OUT_GH: &str = r#"#!/bin/sh
sha=$(cat .codeumbrella/runs/run-1/pushed)
case "$1 $2" in
"pr view") echo "OPEN|$sha||https://github.com/o/r/pull/7|master" ;;
"api graphql") echo "true|false|$sha||gone|A check was bad." ;;
*) echo "the simulated gh does not know: $1 $2" >&2; exit 1 ;;
esac
"#;

/// The simulated `sandbox-exec`. It has no walls and starts the command.
const SANDBOX: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  case $1 in
  -p | -D) shift 2 ;;
  *) break ;;
  esac
done
exec "$@"
"#;

/// The simulated `sleep`. It only moves the simulated clock.
const SLEEP: &str = r#"#!/bin/sh
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((c + $1)) > "$CU_DATA/clock"
"#;

/// The simulated `sleep` for a local check. It also waits a short time, so the
/// check ends before the time limit.
const SHORT_SLEEP: &str = r#"#!/bin/sh
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((c + $1)) > "$CU_DATA/clock"
exec /bin/sleep 0.05
"#;

/// A script `set-version` that reads the default branch, as a project can do.
/// It sets the next number in `version.txt` and commits it.
const SET_VERSION: &str = r#"set -e
cd "$1"
old=$(git show origin/master:version.txt)
echo $((old + 1)) > version.txt
git diff --quiet HEAD -- version.txt ||
  git -c user.name=t -c user.email=t@t commit --quiet -m Version version.txt
"#;

/// The simulated `date`. The seconds come from the simulated clock.
const DATE: &str = r#"#!/bin/sh
[ "$*" = "+%s" ] || exec /bin/date "$@"
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((1800000000 + c))
"#;

/// The default sheet with the block.
fn conducted() -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(root.join("graph.example.yaml")).unwrap();
    let dir = common::temp_folder("conducted");
    let path = dir.join("graph.yaml");
    fs::write(&path, format!("{BLOCK}{text}")).unwrap();
    Graph::load(&path, &root.join("roles")).unwrap()
}

// ---------------------------------------------------------------------
// The path
// ---------------------------------------------------------------------

#[test]
fn the_block_makes_the_path_from_the_queue_to_the_merge() {
    let graph = conducted();
    let mut found = Vec::new();
    let mut step = graph.step("queue_tasks").unwrap();
    while let Some(name) = &step.next {
        found.push(name.as_str());
        step = graph.step(name).unwrap();
    }
    assert_eq!(found, PATH);
}

/// This is a wall: only the yes of the person at the end goes to the merge.
#[test]
fn only_the_question_at_the_end_goes_to_the_merge_of_the_goal() {
    let graph = conducted();
    let question = graph.step("approve_goal").unwrap();
    assert_eq!(question.kind, Kind::Person);
    assert!(question.skip_if.is_empty(), "{:?}", question.skip_if);
    let is_target = |target: &Option<String>, name: &str| target.as_deref() == Some(name);
    for (name, step) in &graph.steps {
        let goes = is_target(&step.next, "merge_goal");
        assert_eq!(goes, name == "approve_goal", "{name}");
        let after = is_target(&step.next, "wait_for_goal");
        assert_eq!(after, name == "merge_goal", "{name}");
        for new in PATH {
            let back = new == "copy_trial" && AGAIN.contains(&name.as_str());
            assert_eq!(is_target(&step.on_bad, new), back, "{name} to {new}");
            let comes = is_target(&step.next, new);
            let is_own = PATH.contains(&name.as_str()) || name == "queue_tasks";
            assert!(!comes || is_own, "{name} goes to {new}");
        }
    }
}

/// The two steps that go back to the tests and to the question.
const AGAIN: [&str; 2] = ["merge_goal", "wait_for_goal"];

/// A branch can move after the last question. Then the tests, the examples
/// and the question come again, and the person changes no file.
#[test]
fn a_moved_branch_brings_the_tests_and_the_question_again() {
    let graph = conducted();
    for name in AGAIN {
        let step = graph.step(name).unwrap();
        assert_eq!(step.on_bad.as_deref(), Some("copy_trial"), "{name}");
        assert_eq!(step.on_bad_exit, Some(3), "{name}");
    }
    assert_eq!(graph.step("copy_trial").unwrap().max_tries, Some(3));
    let question = graph.step("approve_goal").unwrap();
    assert_eq!(question.reset_tries, ["copy_trial"]);
}

/// Each other bad result of a new step stops the goal.
#[test]
fn a_bad_result_after_the_queue_stops_the_goal() {
    let graph = conducted();
    for name in PATH {
        let step = graph.step(name).unwrap();
        let goes = step.on_bad.is_some();
        assert_eq!(goes, AGAIN.contains(&name), "{name}: {:?}", step.on_bad);
        assert!(step.skip_if.is_empty(), "{name}: {:?}", step.skip_if);
        let is_person = step.kind == Kind::Person;
        assert_eq!(is_person, name == "approve_goal", "{name}");
    }
    let inspector = graph.inspector.as_ref().unwrap();
    let is_there = inspector.no_start.iter().any(|n| n == "do_tasks");
    assert!(is_there, "{:?}", inspector.no_start);
}

/// So the merge of the goal has each wall of the merge of a task.
#[test]
fn the_goal_uses_the_commands_of_the_usual_merge() {
    let graph = conducted();
    let pairs = [
        ("merge_goal", "merge"),
        ("wait_for_goal", "wait_for_merge"),
        ("check_goal_pr", "show_github_checks"),
    ];
    for (new, usual) in pairs {
        let (new, usual) = (graph.step(new).unwrap(), graph.step(usual).unwrap());
        assert_eq!(new.run, usual.run);
    }
}

#[test]
fn a_checker_and_a_user_look_at_the_trial_branch() {
    let graph = conducted();
    let tests = graph.step("test_goal").unwrap();
    assert_eq!(tests.role.as_deref(), Some("checker"));
    let has_codes = tests.exit_codes && tests.full_tests;
    assert!(has_codes && tests.one_at_a_time, "{tests:?}");
    let user = graph.step("try_goal").unwrap();
    assert_eq!(user.role.as_deref(), Some("user"));
    for step in [tests, user] {
        assert!(step.writes.is_empty(), "{:?}", step.writes);
    }
}

// ---------------------------------------------------------------------
// The commands
// ---------------------------------------------------------------------

/// Runs `git` in `dir` with no settings of the computer. Gives its output.
pub(crate) fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The count of the setups that made [`SETUP`].
static FULL_SETUPS: AtomicU32 = AtomicU32::new(0);

/// The folder of a new [`World`]. Each test gets a copy of it.
static SETUP: LazyLock<common::Kept> = LazyLock::new(|| {
    FULL_SETUPS.fetch_add(1, Ordering::SeqCst);
    common::Kept::read(&World::make().base)
});

/// The count of the setups that made [`TESTED`].
static FULL_TESTED: AtomicU32 = AtomicU32::new(0);

/// The folder of a tested goal. Each test gets a copy of it.
static TESTED: LazyLock<common::Kept> = LazyLock::new(|| {
    FULL_TESTED.fetch_add(1, Ordering::SeqCst);
    let world = World::new();
    for name in ["open_trial", "copy_trial", "open_goal_pr"] {
        world.step(name, GOAL).unwrap();
    }
    common::Kept::read(&world.base)
});

/// Runs `git status` in each work tree of the folder `top`. The files of a
/// copy have new times, so git reads them again.
fn read_again(top: &Path) {
    let mut todo = vec![top.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let entry = entry.unwrap();
            if entry.file_name() == ".git" {
                git(&next, &["status", "--porcelain"]);
            } else if entry.file_type().unwrap().is_dir() {
                todo.push(entry.path());
            }
        }
    }
}

/// A project with an `origin`, and the run folders of a goal and of a task.
pub(crate) struct World {
    pub(crate) base: common::TempDir,
    pub(crate) project: PathBuf,
    pub(crate) graph: Graph,
    /// The value of the line `checks` of the sheet.
    checks: &'static str,
    /// `true`: the environment gives a git name to each step.
    pub(crate) has_name: bool,
}

impl World {
    /// Gives a copy of the shared setup.
    pub(crate) fn new() -> Self {
        Self::copy_of(&SETUP)
    }

    /// How many times this `process` made the setup of [`World::new`].
    pub(crate) fn full_setups() -> u32 {
        FULL_SETUPS.load(Ordering::SeqCst)
    }

    /// Writes a copy of `kept` to a new folder.
    pub(crate) fn copy_of(kept: &common::Kept) -> Self {
        let world = Self::at(common::temp_folder("g"));
        kept.write(&world.base);
        read_again(&world.base);
        world
    }

    /// The [`World`] in the folder `base`. The names of the folders are short.
    /// So the first 300 characters of a question have space for more than its
    /// path.
    fn at(base: common::TempDir) -> Self {
        let project = base.join("p");
        Self {
            base,
            project,
            graph: common::default_sheet(),
            checks: "github",
            has_name: true,
        }
    }

    /// Makes the folders, the `origin` and the project.
    fn make() -> Self {
        let world = Self::at(common::temp_folder("g"));
        let (base, project) = (&world.base, &world.project);
        fs::create_dir_all(base.join("bin")).unwrap();
        common::put_tool(&base.join("bin"), "gh", GH);
        let branch = "--initial-branch=master";
        git(base, &["init", "--quiet", "--bare", branch, "origin.git"]);
        git(base, &["init", "--quiet", branch, "p"]);
        let origin = base.join("origin.git").display().to_string();
        git(project, &["remote", "add", "origin", &origin]);
        world.commit("master", "first.txt", "first\n");
        git(&world.project, &["pull", "--quiet", "origin", "master"]);
        world.notebook(GOAL, &json!({"task": "Make it.\nE1. It works."}));
        world
    }

    /// A goal with a tested commit on its trial branch and an open PR. The
    /// last question comes only for such a goal.
    pub(crate) fn tested() -> Self {
        Self::copy_of(&TESTED)
    }

    /// How many times this `process` made the setup of [`World::tested`].
    pub(crate) fn full_tested() -> u32 {
        FULL_TESTED.load(Ordering::SeqCst)
    }

    pub(crate) fn run(&self, id: &str) -> PathBuf {
        self.project.join(".codeumbrella/runs").join(id)
    }

    /// Writes the notebook of a run, and makes its folders.
    pub(crate) fn notebook(&self, id: &str, state: &serde_json::Value) {
        let run = self.run(id);
        fs::create_dir_all(run.join("work")).unwrap();
        fs::create_dir_all(run.join("papers/pr")).unwrap();
        fs::write(run.join("state.json"), state.to_string()).unwrap();
    }

    /// Puts a commit with one file on a branch of `origin`. Gives the commit.
    pub(crate) fn commit(&self, branch: &str, name: &str, text: &str) -> String {
        self.change(branch, |copy| {
            let path = copy.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        })
    }

    /// Puts a commit with the changes of `change` on a branch of `origin`.
    /// Gives the commit.
    pub(crate) fn change(&self, branch: &str, change: impl Fn(&Path)) -> String {
        let other = common::temp_folder("other");
        let origin = self.base.join("origin.git").display().to_string();
        git(&other, &["init", "--quiet"]);
        let from = format!("refs/heads/{branch}");
        if !self.tip(branch).is_empty() {
            git(&other, &["fetch", "--quiet", &origin, &from]);
            git(&other, &["checkout", "--quiet", "FETCH_HEAD"]);
        }
        change(&other);
        git(&other, &["add", "--all"]);
        git(&other, &["commit", "--quiet", "-m", "a change"]);
        let to = format!("HEAD:{from}");
        git(&other, &["push", "--quiet", &origin, &to]);
        git(&other, &["rev-parse", "HEAD"])
    }

    /// The commit of a branch of `origin`. Empty with no such branch.
    pub(crate) fn tip(&self, branch: &str) -> String {
        let name = format!("refs/heads/{branch}");
        let format = "--format=%(objectname)";
        let origin = self.base.join("origin.git");
        git(&origin, &["for-each-ref", format, &name])
    }

    /// Runs one command of a step for the run `id`, as the supervisor does. In
    /// a run of a goal, the trial branch is the target.
    pub(crate) fn start(&self, words: &[String], id: &str) -> Output {
        let fill = |w: &String| {
            let word = w.replace("{run}", id).replace("{checks}", self.checks);
            let word = word.replace("{macos_opt_in}", "true");
            match word.as_str() {
                _ if id != TASK => word,
                "--auto" => TRIAL.to_owned(),
                _ => {
                    let new = format!("set-head origin {TRIAL}");
                    word.replace("set-head origin --auto", &new)
                }
            }
        };
        let words: Vec<String> = words.iter().map(fill).collect();
        let bin = self.base.join("bin");
        let path = env::var("PATH").unwrap_or_default();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(&self.project);
        command.env("PATH", format!("{}:{path}", bin.display()));
        command.env("CU_DATA", &bin).env("HOME", &*self.base);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        for who in ["AUTHOR", "COMMITTER"] {
            let (name, email) = (format!("GIT_{who}_NAME"), format!("GIT_{who}_EMAIL"));
            if self.has_name {
                command.env(name, "t").env(email, "t@t");
            } else {
                command.env_remove(name).env_remove(email);
            }
        }
        common::output(&mut command)
    }

    /// Runs the step `name` for the run `id`, up to its first bad command.
    /// Gives the output of the last command.
    fn output(&self, name: &str, id: &str) -> Output {
        let step: &Step = self.graph.step(name).unwrap();
        let mut last = None;
        for words in &step.run {
            let out = self.start(words, id);
            let ok = out.status.success();
            last = Some(out);
            if !ok {
                break;
            }
        }
        last.expect("a step with a command")
    }

    /// Runs the step `name` for the run `id`. The error has the text of the
    /// first bad command.
    pub(crate) fn step(&self, name: &str, id: &str) -> Result<String, String> {
        let out = self.output(name, id);
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).into_owned())
        }
    }

    /// The step `name` of the goal goes back to the tests. The error names no
    /// change of the notebook by hand. Gives the error.
    fn goes_back(&self, name: &str) -> String {
        let out = self.output(name, GOAL);
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(3), "{name}: {error}");
        assert!(!error.contains("state.json"), "{error}");
        assert!(!self.gh().contains("pr merge"), "{}", self.gh());
        error
    }

    /// Changes a simulated tool. `put_tool` makes a link, so the first one
    /// goes away.
    fn tool(&self, name: &str, text: &str) {
        let bin = self.base.join("bin");
        fs::remove_file(bin.join(name)).ok();
        common::put_tool(&bin, name, text);
    }

    /// Writes the script `set-version` of the project.
    fn set_version(&self) {
        let path = self.project.join(".codeumbrella/set-version");
        fs::write(path, SET_VERSION).unwrap();
    }

    /// The text of a file of a branch of `origin`.
    fn text(&self, branch: &str, name: &str) -> String {
        let origin = self.base.join("origin.git");
        git(&origin, &["show", &format!("{branch}:{name}")])
    }

    /// Makes the run of a task with one commit on its branch. Gives the commit.
    fn task(&self) -> String {
        self.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
        self.step("copy", TASK).unwrap();
        let work = self.run(TASK).join("work");
        git(&work, &["checkout", "--quiet", "-B", OWN]);
        fs::write(work.join("own.txt"), "own\n").unwrap();
        git(&work, &["add", "."]);
        git(&work, &["commit", "--quiet", "-m", "own"]);
        self.head(TASK)
    }

    /// The words of each start of the simulated `gh`.
    pub(crate) fn gh(&self) -> String {
        let text = fs::read_to_string(self.base.join("bin/gh.txt"));
        text.unwrap_or_default()
    }

    /// The commit of the work copy of a run.
    fn head(&self, id: &str) -> String {
        git(&self.run(id).join("work"), &["rev-parse", "HEAD"])
    }
}

/// A second start of the step must not remove the merges of the tasks.
#[test]
fn the_trial_branch_starts_at_the_default_branch_and_stays() {
    let world = World::new();
    let first = world.tip("master");
    world.step("open_trial", GOAL).unwrap();
    assert_eq!(world.tip(TRIAL), first);
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "new.txt", "new\n");
    world.step("open_trial", GOAL).unwrap();
    assert_eq!(world.tip(TRIAL), part);
}

/// A usual run copies the project folder. A run of a goal starts from the
/// trial branch.
#[test]
fn a_run_of_a_goal_starts_from_the_trial_branch() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    let clean = world.run(GOAL).join("clean");
    git(&clean, &["fetch", "--quiet", "origin"]);
    let state = json!({"task": "A part.", "goal": GOAL});
    world.notebook(TASK, &state);
    world.step("copy", TASK).unwrap();
    assert_eq!(world.head(TASK), part);
    // The attacker takes the first entry of this record as the start.
    let work = world.run(TASK).join("work");
    let record = git(&work, &["log", "-g", "--format=%H", "HEAD"]);
    assert_eq!(record.lines().last(), Some(part.as_str()), "{record}");
    let target = git(&work, &["rev-parse", "refs/remotes/origin/HEAD"]);
    assert_eq!(target, part);
    // A different name in the config stops the step `take_master`.
    let args = ["config", "--local", "--name-only", "--list"];
    for name in git(&work, &args).lines() {
        let usual = ["core.", "remote.origin.", "branch."];
        assert!(usual.iter().any(|u| name.starts_with(u)), "{name}");
    }
    // A script of the project can read the default branch by its name.
    let own = git(&work, &["rev-parse", "refs/remotes/origin/master"]);
    assert_eq!(own, world.tip("master"));
    world.notebook("run-3", &json!({"task": "A usual task."}));
    world.step("copy", "run-3").unwrap();
    assert_eq!(world.head("run-3"), world.tip("master"));
}

/// A script of the project can read the default branch in each copy. But no
/// step of a run of a goal sets a version. Only `copy_trial` does that.
#[test]
fn set_version_finds_the_default_branch_in_a_run_of_a_goal() {
    let world = World::new();
    world.commit("master", "version.txt", "4\n");
    world.set_version();
    world.step("open_trial", GOAL).unwrap();
    world.task();
    world.step("set_version", TASK).unwrap();
    let work = world.run(TASK).join("work");
    assert_eq!(git(&work, &["show", "HEAD:version.txt"]), "4");
    let head = world.head(TASK);
    let origin = world.base.join("origin.git").display().to_string();
    let to = format!("HEAD:refs/heads/{OWN}");
    git(&work, &["push", "--quiet", &origin, &to]);
    // A different task of the goal merged during this run.
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    let run = world.run(TASK);
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.step("join_master", TASK).unwrap();
    let tip = world.tip(OWN);
    let is_in = ["merge-base", "--is-ancestor", &part, &tip];
    git(Path::new(&origin), &is_in);
    assert_eq!(world.text(OWN, "version.txt"), "4");
    for name in ["joined", "versions"] {
        let copy = run.join("clean").join(name);
        let own = git(&copy, &["rev-parse", "refs/remotes/origin/master"]);
        assert_eq!(own, world.tip("master"), "{name}");
    }
}

/// Two other PRs merge during the goal, and each one sets a version. With a
/// version from the task run, the merge of the default branch has a `conflict`.
#[test]
fn two_new_versions_on_the_default_branch_give_no_conflict() {
    let world = World::new();
    world.commit("master", "version.txt", "4\n");
    git(&world.project, &["pull", "--quiet", "origin", "master"]);
    world.set_version();
    world.step("copy_goal", GOAL).unwrap();
    world.step("open_trial", GOAL).unwrap();
    world.task();
    world.step("set_version", TASK).unwrap();
    let work = world.run(TASK).join("work");
    let origin = world.base.join("origin.git").display().to_string();
    let to = format!("HEAD:refs/heads/{TRIAL}");
    git(&work, &["push", "--quiet", &origin, &to]);
    for version in ["5\n", "6\n"] {
        world.commit("master", "version.txt", version);
    }
    world.step("copy_trial", GOAL).unwrap();
    assert_eq!(world.text(TRIAL, "version.txt"), "7");
    assert_eq!(world.text(TRIAL, "own.txt"), "own");
}

/// A clone of one branch gets only that branch with a plain fetch.
#[test]
fn a_clone_of_one_branch_finds_the_trial_branch() {
    let world = World::new();
    let one = "+refs/heads/master:refs/remotes/origin/master";
    git(&world.project, &["config", "remote.origin.fetch", one]);
    world.step("open_trial", GOAL).unwrap();
    let head = world.task();
    for name in ["take_master", "no_locked_files"] {
        world.step(name, TASK).unwrap();
        let clean = world.run(TASK).join("clean");
        let target = git(&clean, &["symbolic-ref", "refs/remotes/origin/HEAD"]);
        assert_eq!(target, format!("refs/remotes/origin/{TRIAL}"), "{name}");
    }
    assert_eq!(world.head(TASK), head);
}

#[test]
fn the_pr_of_a_run_of_a_goal_goes_to_the_trial_branch() {
    let base = format!("--base {TRIAL}");
    for (state, has_base) in [
        (json!({"task": "A part.", "goal": GOAL}), true),
        (json!({"task": "A usual task."}), false),
    ] {
        let world = World::new();
        world.notebook(TASK, &state);
        let paper = world.run(TASK).join("papers/pr");
        fs::write(paper.join("title.txt"), "A part\n").unwrap();
        fs::write(paper.join("body.md"), "## Purpose\n\nA part.\n").unwrap();
        world.step("open_pr", TASK).unwrap();
        let words = world.gh();
        assert!(words.contains("pr create"), "{words}");
        assert_eq!(words.contains(&base), has_base, "{words}");
    }
}

#[test]
fn the_end_of_a_goal_puts_the_default_branch_into_the_trial_branch() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    let new = world.commit("master", "new.txt", "new\n");
    world.step("copy_trial", GOAL).unwrap();
    let tip = world.tip(TRIAL);
    let origin = world.base.join("origin.git");
    for commit in [&part, &new] {
        let args = ["merge-base", "--is-ancestor", commit, &tip];
        git(&origin, &args);
    }
    assert_eq!(world.head(GOAL), tip, "the copy for the tests");
    assert_eq!(world.tip("master"), new, "the default branch changed");
}

/// The user checker clones this branch from the work copy. The step can start
/// again after a new commit, and then the branch must move.
#[test]
fn the_work_copy_of_a_goal_has_the_trial_branch() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    for name in ["part.txt", "late.txt"] {
        world.commit(TRIAL, name, "a part\n");
        world.step("copy_trial", GOAL).unwrap();
        let scratch = common::temp_folder("scratch");
        let work = world.run(GOAL).join("work").display().to_string();
        let words = ["clone", "--quiet", "--branch", TRIAL, &work, "copy"];
        git(&scratch, &words);
        let head = git(&scratch.join("copy"), &["rev-parse", "HEAD"]);
        assert_eq!(head, world.tip(TRIAL), "{name}");
    }
}

/// This is a wall. A worker can write the git folder of the work copy, and the
/// step has no sandbox. So the step starts no hook of that folder.
#[test]
fn a_hook_in_the_work_copy_of_a_goal_does_not_start() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    let hooks = world.run(GOAL).join("work/.git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    for name in ["post-checkout", "reference-transaction"] {
        common::put_tool(&hooks, name, HOOK);
    }
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.step("copy_trial", GOAL).unwrap();
    assert_eq!(world.head(GOAL), part);
    assert!(!world.base.join("bin/hook.txt").exists(), "a hook started");
}

/// This is a wall. A filter in the git config can start a command.
#[test]
fn a_changed_config_of_the_work_copy_stops_the_end_of_a_goal() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    let before = world.head(GOAL);
    let work = world.run(GOAL).join("work");
    git(&work, &["config", "filter.x.smudge", "cat"]);
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "new.txt", "new\n");
    let error = world.step("copy_trial", GOAL).unwrap_err();
    assert!(error.contains("filter.x.smudge"), "{error}");
    assert_eq!(world.tip(TRIAL), part);
    assert_eq!(world.head(GOAL), before);
    // The person does the repair of the error, and the step goes on.
    let next = format!("codeumbrella resume {GOAL}");
    for word in ["runs/run-1/work", next.as_str()] {
        assert!(error.contains(word), "no {word}: {error}");
    }
    fs::remove_dir_all(&work).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    assert_eq!(world.head(GOAL), world.tip(TRIAL));
}

/// The script of the project can have a fault. Then no branch changes.
#[test]
fn a_bad_version_script_stops_the_end_of_a_goal() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "new.txt", "new\n");
    let path = world.project.join(".codeumbrella/set-version");
    fs::write(path, "echo a bad script >&2\nexit 1\n").unwrap();
    let error = world.step("copy_trial", GOAL).unwrap_err();
    let next = format!("codeumbrella resume {GOAL}");
    for word in ["a bad script", next.as_str()] {
        assert!(error.contains(word), "no {word}: {error}");
    }
    assert_eq!(world.tip(TRIAL), part);
}

#[test]
fn a_conflict_at_the_end_of_a_goal_changes_no_branch() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "first.txt", "a part\n");
    let new = world.commit("master", "first.txt", "new\n");
    let error = world.step("copy_trial", GOAL).unwrap_err();
    // The note tells the repair: the merge, the push and the next command.
    let next = format!("codeumbrella resume {GOAL}");
    for word in ["first.txt", "master", TRIAL, "push", next.as_str()] {
        assert!(error.contains(word), "no {word}: {error}");
    }
    assert_eq!(world.tip(TRIAL), part);
    assert_eq!(world.tip("master"), new);
}

/// The person does the repair of the note, and then types `resume`.
#[test]
fn the_end_of_a_goal_goes_on_after_a_repaired_conflict() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.commit(TRIAL, "first.txt", "a part\n");
    let new = world.commit("master", "first.txt", "new\n");
    world.step("copy_trial", GOAL).unwrap_err();
    let scratch = common::temp_folder("repair");
    let origin = world.base.join("origin.git").display().to_string();
    let words = ["clone", "--quiet", "--branch", TRIAL, &origin, "copy"];
    git(&scratch, &words);
    let copy = scratch.join("copy");
    // This merge keeps the file of the trial branch.
    let words = ["merge", "-q", "-s", "ours", "-m", "fix", "origin/master"];
    git(&copy, &words);
    git(&copy, &["push", "--quiet", "origin", TRIAL]);
    let repaired = git(&copy, &["rev-parse", "HEAD"]);
    world.step("copy_trial", GOAL).unwrap();
    assert_eq!(world.tip(TRIAL), repaired);
    assert_eq!(world.head(GOAL), repaired);
    let file = world.run(GOAL).join("work/first.txt");
    assert_eq!(fs::read_to_string(file).unwrap(), "a part\n");
    assert_eq!(world.tip("master"), new);
}

/// If not, the PR of the goal can have the version of a different PR. The
/// work copy is a clone of the project folder, so its default branch is old.
#[test]
fn the_end_of_a_goal_sets_the_version_of_the_trial_branch() {
    let world = World::new();
    world.commit("master", "version.txt", "4\n");
    git(&world.project, &["pull", "--quiet", "origin", "master"]);
    world.set_version();
    world.step("copy_goal", GOAL).unwrap();
    let work = world.run(GOAL).join("work");
    let old = git(&work, &["show", "origin/master:version.txt"]);
    assert_eq!(old, "4", "the work copy is not an old clone");
    world.step("open_trial", GOAL).unwrap();
    world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "version.txt", "7\n");
    world.step("copy_trial", GOAL).unwrap();
    assert_eq!(world.text(TRIAL, "version.txt"), "8");
    assert_eq!(world.head(GOAL), world.tip(TRIAL));
    assert_eq!(world.text("master", "version.txt"), "7");
}

/// A worker can change the work copy and commit there. The version commit and
/// the tests must not get that work.
#[test]
fn a_change_of_a_worker_does_not_get_into_the_trial_branch() {
    let world = World::new();
    world.commit("master", "version.txt", "4\n");
    world.step("open_trial", GOAL).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    let work = world.run(GOAL).join("work");
    fs::write(work.join("own.txt"), "own\n").unwrap();
    git(&work, &["add", "own.txt"]);
    git(&work, &["commit", "--quiet", "-m", "own"]);
    // One change is in the index, and one is only in its file.
    fs::write(work.join("version.txt"), "90\n").unwrap();
    git(&work, &["add", "version.txt"]);
    fs::write(work.join("first.txt"), "a different text\n").unwrap();
    // This script commits each changed file.
    let script = SET_VERSION.replace("Version version.txt", "Version -a");
    let path = world.project.join(".codeumbrella/set-version");
    fs::write(path, script).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.step("copy_trial", GOAL).unwrap();
    let tip = world.tip(TRIAL);
    assert_eq!(world.head(GOAL), tip);
    let args = ["diff", "--name-only", "--no-renames", &part, &tip];
    let origin = world.base.join("origin.git");
    assert_eq!(git(&origin, &args), "version.txt");
    assert_eq!(world.text(TRIAL, "version.txt"), "5");
    let args = ["status", "--porcelain", "--untracked-files=no"];
    assert_eq!(git(&work, &args), "");
}

/// The PR goes to the default branch, and the merge gets the tested commit.
#[test]
fn the_pr_of_the_goal_has_the_tested_commit() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.commit(TRIAL, "part.txt", "a part\n");
    world.step("copy_trial", GOAL).unwrap();
    let shown = world.step("open_goal_pr", GOAL).unwrap();
    assert!(shown.contains(LINK), "{shown}");
    let words = world.gh();
    let head = format!("--head {TRIAL}");
    assert!(words.contains("pr create"), "{words}");
    assert!(words.contains(&head), "{words}");
    assert!(!words.contains("--base codeumbrella/"), "{words}");
    for name in ["pushed", "tested"] {
        let text = fs::read_to_string(world.run(GOAL).join(name)).unwrap();
        assert_eq!(text.trim(), world.tip(TRIAL), "{name}");
    }
    // A local check gets the code from this branch of the clean copy.
    let clean = world.run(GOAL).join("clean");
    let branch = format!("refs/heads/{TRIAL}");
    assert_eq!(git(&clean, &["rev-parse", &branch]), world.tip(TRIAL));
}

/// The error of a stop tells the person how the goal goes on.
pub(crate) fn tells_the_next_step(error: &str) {
    let next = format!("codeumbrella resume {GOAL}");
    for word in ["push", TRIAL, next.as_str()] {
        assert!(error.contains(word), "no {word}: {error}");
    }
}

/// The checker of the full tests can write into the work copy. Then the user
/// checker did not look at the commit.
#[test]
fn a_change_with_no_commit_stops_the_goal_before_the_pr() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    let file = world.run(GOAL).join("work/first.txt");
    fs::write(file, "a different text\n").unwrap();
    let error = world.step("open_goal_pr", GOAL).unwrap_err();
    assert!(error.contains("first.txt"), "{error}");
    tells_the_next_step(&error);
    assert!(!world.gh().contains("pr create"), "{}", world.gh());
}

/// A commit that came after the tests must not get to the question.
#[test]
fn a_new_commit_on_the_trial_branch_stops_the_goal_before_the_pr() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    world.commit(TRIAL, "late.txt", "late\n");
    let error = world.step("open_goal_pr", GOAL).unwrap_err();
    tells_the_next_step(&error);
    assert!(!world.gh().contains("pr create"), "{}", world.gh());
}

/// A goal with an open PR, at the step `at`. Its notebook has only the result
/// of `open_goal_pr`, because a goal does not do `find_pr` or `open_pr`.
fn with_open_pr(at: &str) -> World {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.commit(TRIAL, "part.txt", "a part\n");
    world.step("copy_trial", GOAL).unwrap();
    let shown = world.step("open_goal_pr", GOAL).unwrap();
    let opened = json!({"ok": true, "summary": shown.trim()});
    let state = json!({
        "task": "Make it.\nE1. It works.",
        "status": "Running",
        "at": at,
        "results": {"open_goal_pr": opened},
    });
    world.notebook(GOAL, &state);
    for (name, text) in [("gh", OPEN_GH), ("sleep", SLEEP), ("date", DATE)] {
        world.tool(name, text);
    }
    world
}

/// The last question shows this result, with the commit and the PR link.
#[test]
fn the_checks_of_the_goal_pr_come_after_the_new_pr_step() {
    let world = with_open_pr("check_goal_pr");
    let shown = world.step("check_goal_pr", GOAL).unwrap();
    let tip = world.tip(TRIAL);
    for word in ["Checks: 1 good, 0 bad", tip.as_str(), LINK] {
        assert!(shown.contains(word), "no {word}: {shown}");
    }
    let record = world.run(GOAL).join("github-checks");
    let record = fs::read_to_string(record).unwrap();
    assert!(record.contains(&tip), "{record}");
}

/// A goal at `check_goal_pr` with `checks: local`. Its one check has the name
/// `unit` and runs `command`.
fn with_local_check(command: &str) -> World {
    let mut world = with_open_pr("check_goal_pr");
    world.checks = "local";
    world.tool("sleep", SHORT_SLEEP);
    world.tool("sandbox-exec", SANDBOX);
    let home = world.project.join(".codeumbrella");
    let unit = home.join("local-checks/unit");
    fs::create_dir_all(&unit).unwrap();
    fs::write(unit.join("command"), command).unwrap();
    fs::create_dir_all(home.join("roles")).unwrap();
    let role = "roles/checker.claude.json";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    fs::copy(root.join(role), home.join(role)).unwrap();
    world
}

/// No repair step comes after this step in a goal. So the person must know
/// what to do. `status` cuts the text, so the next step comes first.
#[test]
fn a_bad_check_of_the_goal_pr_tells_the_next_step() {
    let world = with_local_check("echo a bad part; exit 1\n");
    let error = world.step("check_goal_pr", GOAL).unwrap_err();
    let (next, report) = error.split_once("Fault: Local | unit").unwrap();
    tells_the_next_step(next);
    assert!(report.contains("a bad part"), "{error}");
}

/// With `checks: github`, the person gets the same text.
#[test]
fn a_bad_github_check_of_the_goal_pr_tells_the_next_step() {
    let world = with_open_pr("check_goal_pr");
    let gh = OPEN_GH.replace(r#""bucket":"pass""#, r#""bucket":"fail""#);
    let gh = gh.replace("actions/runs/1", "actions/runs/1/job/2");
    let view = "\"run view:\"*) echo a bad part ;;\n\"pr list:\"*)";
    world.tool("gh", &gh.replace("\"pr list:\"*)", view));
    let error = world.step("check_goal_pr", GOAL).unwrap_err();
    let (next, _) = error.split_once("Fault: GitHub | build").unwrap();
    tells_the_next_step(next);
}

/// A fault of the setup needs no push. The person repairs it on the computer.
#[test]
fn a_fault_of_the_setup_of_the_goal_checks_tells_the_command() {
    let world = with_local_check("\n");
    let error = world.step("check_goal_pr", GOAL).unwrap_err();
    assert!(error.contains("a local check has no command"), "{error}");
    let next = format!("codeumbrella resume {GOAL}");
    assert!(error.contains(&next), "{error}");
}

/// With `checks: local`, a check runs on the commit of the trial branch.
#[test]
fn the_local_checks_of_the_goal_run_on_the_trial_branch() {
    let world = with_local_check("test -f part.txt\n");
    world.step("check_goal_pr", GOAL).unwrap();
    let record = world.run(GOAL).join("local-checks");
    let record = fs::read_to_string(record).unwrap();
    let commit = format!("commit {}", world.tip(TRIAL));
    for line in [commit.as_str(), "good unit"] {
        assert!(record.lines().any(|l| l == line), "{record}");
    }
}

/// This is a wall. The yes was for a commit with no such change. The tests,
/// the examples and the question must come again.
#[test]
fn a_new_commit_on_the_default_branch_stops_the_merge_of_the_goal() {
    let world = with_open_pr("merge_goal");
    let new = world.commit("master", "new.txt", "new\n");
    let error = world.goes_back("merge_goal");
    assert!(error.contains("new commit"), "{error}");
    assert_eq!(world.tip("master"), new);
}

/// A goal has no step `write_pr` on its path, so it goes to its own step.
#[test]
fn a_commit_with_no_test_stops_the_merge_of_the_goal() {
    let world = with_open_pr("merge_goal");
    let tested = world.run(GOAL).join("tested");
    fs::write(tested, format!("{}\n", world.tip("master"))).unwrap();
    tells_the_next_step(&world.goes_back("merge_goal"));
}

/// There is no record of the local checks for the commit.
#[test]
fn a_commit_with_no_local_check_stops_the_merge_of_the_goal() {
    let mut world = with_open_pr("merge_goal");
    world.checks = "local";
    tells_the_next_step(&world.goes_back("merge_goal"));
}

/// GitHub can remove the PR from its merge queue. The person then looks at
/// the question again before a second merge.
#[test]
fn a_removal_from_the_merge_queue_brings_the_question_again() {
    let world = with_open_pr("wait_for_goal");
    world.tool("gh", OUT_GH);
    let tip = world.tip(TRIAL);
    let queue = format!("Commit: {tip}\nBefore: none\nEntered: 1\n");
    fs::write(world.run(GOAL).join("merge-queue"), queue).unwrap();
    let error = world.goes_back("wait_for_goal");
    assert!(error.contains("A check was bad."), "{error}");
    tells_the_next_step(&error);
}

/// The notebook of a goal at the last question.
fn at_the_end(task: &str, said: &str) -> serde_json::Value {
    let checks = format!("Checks: 1 good, 0 bad\nCommit: 1\n{LINK}");
    let results = json!({
        "try_goal": {"ok": true, "summary": said},
        "check_goal_pr": {"ok": true, "summary": checks},
    });
    json!({"task": task, "results": results})
}

#[test]
fn the_last_question_shows_each_example_and_its_result() {
    let world = World::tested();
    let task = "Make it.\nE1. It starts.\nE2: It ends.\nTest command: true";
    let said = "E1: agrees: it started\nE2: agrees: it ended";
    world.notebook(GOAL, &at_the_end(task, said));
    let shown = world.step("show_goal", GOAL).unwrap();
    let words = [
        "E1. It starts.",
        "E1: agrees: it started",
        "E2: It ends.",
        "E2: agrees: it ended",
        "Checks: 1 good, 0 bad",
        LINK,
    ];
    for word in words {
        assert!(shown.contains(word), "no {word}: {shown}");
    }
}

/// A bad example does not stop the goal. The person sees it first.
#[test]
fn the_last_question_shows_the_bad_examples_first() {
    let world = World::tested();
    let task = "Make it.\nE1. It starts.\nE2. It ends.\nE3. It waits.";
    let said = "E1: agrees: it started\nE2: differs: no end\nNot run: E3: no tool";
    world.notebook(GOAL, &at_the_end(task, said));
    let shown = world.step("show_goal", GOAL).unwrap();
    let first = format!("Examples: 1 of 3 good. PR: {LINK}");
    assert_eq!(shown.lines().next(), Some(first.as_str()), "{shown}");
    let place = |word: &str| {
        let at = shown.find(word);
        at.unwrap_or_else(|| panic!("no {word}: {shown}"))
    };
    let good = place("E1: agrees");
    assert!(place("E2: differs: no end") < good, "{shown}");
    assert!(place("Not run: E3: no tool") < good, "{shown}");
    // What a no does, and how to make one more change after it.
    let next = format!("codeumbrella resume {GOAL}");
    for word in ["A no merges nothing", TRIAL, next.as_str()] {
        place(word);
    }
}

/// The cost of a goal is the cost of all its runs.
#[test]
fn the_last_question_shows_the_cost_of_all_runs_of_the_goal() {
    let world = World::tested();
    let mut state = at_the_end("Make it.", "No example.");
    state["total"] = json!({"dollars": 1.0, "seconds": 60.0});
    world.notebook(GOAL, &state);
    let runs = [
        ("run-2", GOAL, "Done", 2.0, 120.0),
        ("run-3", GOAL, "Stopped", 0.5, 60.0),
        ("run-4", "run-9", "Done", 100.0, 6000.0),
    ];
    for (id, goal, status, dollars, seconds) in runs {
        let mut state = json!({"task": "A part.", "goal": goal, "status": status});
        state["total"] = json!({"dollars": dollars, "seconds": seconds});
        world.notebook(id, &state);
    }
    let shown = world.step("show_goal", GOAL).unwrap();
    for word in ["3.50 dollars", "4.0 worker minutes"] {
        assert!(shown.contains(word), "no {word}: {shown}");
    }
}

/// A question has no worker.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("a worker for the step {}", job.step)
    }
}

/// `status` cuts the text of a question, so the important facts come first.
#[test]
fn status_shows_the_count_of_the_examples_and_the_pr() {
    let world = World::tested();
    let task = "Make it.\nE1. It starts.\nE2. It ends.";
    let said = "E1: agrees: it started\nE2: differs: no end";
    let mut state = at_the_end(task, said);
    world.notebook(GOAL, &state);
    let shown = world.step("show_goal", GOAL).unwrap();
    let more = json!({
        "status": "Running",
        "at": "approve_goal",
        "note": "",
        "tries": {},
        "prints": {},
        "last": {"ok": true, "summary": shown.trim()},
    });
    for (key, value) in more.as_object().unwrap() {
        state[key] = value.clone();
    }
    world.notebook(GOAL, &state);
    let mut run = Run::open(world.run(GOAL)).unwrap();
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    run.go(&world.graph, &roles, &NoWorker).unwrap();
    let tool = env!("CARGO_BIN_EXE_codeumbrella").to_owned();
    let words = [tool, "status".to_owned(), GOAL.to_owned()];
    let out = world.start(&words, GOAL);
    let text = String::from_utf8_lossy(&out.stdout);
    let note = text.lines().find(|l| l.starts_with("Note:"));
    let note = note.unwrap_or_else(|| panic!("no note: {text}"));
    for word in ["approve_goal", "Examples: 1 of 2 good.", LINK] {
        assert!(note.contains(word), "no {word}: {note}");
    }
}

/// The result of `E10` is not the result of `E1`.
#[test]
fn an_example_with_no_result_stops_the_goal_before_the_question() {
    let world = World::tested();
    let task = "Make it.\nE1. It starts.\nE10. It ends.";
    let said = "E10: agrees: it ended";
    world.notebook(GOAL, &at_the_end(task, said));
    let error = world.step("show_goal", GOAL).unwrap_err();
    assert!(error.contains("E1 "), "{error}");
    assert!(!error.contains("E10"), "{error}");
    tells_the_next_step(&error);
}

#[test]
fn a_goal_with_no_example_tells_it_at_the_end() {
    let world = World::tested();
    world.notebook(GOAL, &at_the_end("Make it.", "No example."));
    let shown = world.step("show_goal", GOAL).unwrap();
    assert!(shown.contains("The goal has no example."), "{shown}");
}

#[test]
fn the_last_step_removes_the_two_copies_of_the_goal() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    world.step("clean_goal", GOAL).unwrap();
    for name in ["work", "clean"] {
        assert!(!world.run(GOAL).join(name).exists(), "{name}");
    }
    assert!(world.run(GOAL).join("state.json").exists());
}

/// The line of a result has only digits. A line with more text is a fault of
/// the command, and it does not show.
#[test]
fn a_result_with_text_in_its_line_number_does_not_show() {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    let command = world.project.join(".codeumbrella/find-keys");
    let text = "#!/bin/sh\necho 1FAKE-VALUE test-rule part.txt\nexit 3\n";
    fs::write(&command, text).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&command, mode).unwrap();
    let error = world.step("copy_trial", GOAL).unwrap_err();
    assert!(!error.contains("FAKE-VALUE"), "{error}");
    assert!(error.contains("find-keys"), "{error}");
    assert_eq!(world.tip(TRIAL), part);
}
