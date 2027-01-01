//! Tests of the step `look_for_outdated_test` of the default sheet. A merge
//! of the default branch can make an approved test incorrect. Then the run
//! goes to the planner, and the person looks at the new test. The tests use
//! actual git folders and a simulated worker. No network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::env;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The new step.
const STEP: &str = "look_for_outdated_test";

/// The run folder, as the sheet names it.
const RUN: &str = ".codeumbrella/runs/{run}";

/// The branch of the run.
const BRANCH: &str = "codeumbrella/run-1";

/// The source file that two sides change.
const CODE: &str = "code.txt";

/// The approved test file.
const TEST: &str = "tests/a.rs";

/// A file of a locked folder.
const CI: &str = ".github/workflows/ci.yml";

/// The text of the approved test.
const FIRST_TEST: &str = "one try\n";

/// The error of the approved test. No step runs a part of it.
const ERROR: &str = "left: 2 | right: 1 $(touch outdated-ran) `touch outdated-ran`";

/// The file that a command in `ERROR` makes.
const RAN: &str = "outdated-ran";

/// The summary of a bad repair that names the test with no proof.
const NAMED: &str = "Bad test:\ntests/a.rs, line 3.";

/// A simulated `git` or `jq`. It writes its words and `GIT_ALLOW_PROTOCOL` as
/// one line into `git.txt` or `jq.txt`. The file `git.fail` or `jq.fail` can
/// have the number of a call. That call gives an error. Each other call starts
/// the actual command.
const TOOL: &str = r#"#!/bin/sh
d=$(dirname "$0")
n=$(basename "$0")
printf '%s ' "protocol=${GIT_ALLOW_PROTOCOL-}" "$@" | tr '\n' ' ' >> "$d/$n.txt"
echo >> "$d/$n.txt"
calls=$(wc -l < "$d/$n.txt")
if [ -f "$d/$n.fail" ] && [ "$calls" -eq "$(cat "$d/$n.fail")" ]; then
  echo "$n has an error" >&2
  exit 128
fi
PATH=${PATH#*:}
export PATH
exec "$n" "$@"
"#;

/// The start of each command of the sheet in a test. It keeps the git
/// settings of the computer out.
const PLAIN: [&str; 3] = [
    "env",
    "GIT_CONFIG_GLOBAL=/dev/null",
    "GIT_CONFIG_SYSTEM=/dev/null",
];

/// The steps of the default sheet that run their commands.
const REAL: [&str; 7] = [
    "ste_check_plan",
    "mark",
    "copy_tests",
    "work_was_done",
    "take_master",
    "no_locked_files",
    STEP,
];

/// The steps that `World::path` shows.
const SHOWN: [&str; 8] = [
    "build",
    "repair",
    "take_master",
    "fix_merge",
    STEP,
    "plan",
    "correct_plan",
    "check",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The line of a builder that gives the proof for one test.
fn proof(file: &str, test: &str) -> String {
    format!("Outdated test: {file} | {test} | {CODE}:1 | {ERROR}")
}

/// Runs `git` in a folder with no settings of the computer.
fn git_out(dir: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let out = command.args(args).output().unwrap();
    let mut text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if !out.status.success() {
        text.push_str(&String::from_utf8_lossy(&out.stderr));
    }
    (out.status.success(), text)
}

/// As `git_out`, for a command that must be good. Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let (ok, text) = git_out(dir, args);
    assert!(ok, "git {args:?}: {text}");
    text
}

/// Makes a commit with these files in a git folder. Gives the commit.
fn commit(dir: &Path, files: &[(&str, &str)]) -> String {
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    git(dir, &["add", "--all", "--force"]);
    git(dir, &["commit", "--quiet", "-m", "a commit"]);
    git(dir, &["rev-parse", "HEAD"])
}

/// Tells if a merge is open in a work copy.
fn is_open(work: &Path) -> bool {
    work.join(".git/MERGE_HEAD").exists()
}

/// What the simulated builder does with an open merge.
#[derive(Clone, Copy)]
enum Does {
    /// It repairs the file and commits.
    Commits,
    /// It changes nothing.
    Keeps,
    /// It removes the merge.
    Removes,
}

/// One scripted result of a step.
struct Reply {
    step: &'static str,
    ok: bool,
    does: Does,
    summary: String,
}

/// A simulated worker. A step gives its scripted results first, and then
/// good results. It records each step with the result before it.
#[derive(Default)]
struct Sim {
    replies: Mutex<Vec<Reply>>,
    calls: Mutex<Vec<(String, String)>>,
}

impl Sim {
    /// Adds a result of the step `step`.
    fn add(&self, step: &'static str, ok: bool, does: Does, summary: &str) {
        let summary = summary.to_owned();
        let reply = Reply {
            step,
            ok,
            does,
            summary,
        };
        self.replies.lock().unwrap().push(reply);
    }

    /// Adds a bad result of the step `step`.
    fn bad(&self, step: &'static str, does: Does, summary: &str) {
        self.add(step, false, does, summary);
    }

    /// The results before each run of the step `name`.
    fn got(&self, name: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let mine = calls.iter().filter(|(s, _)| s == name);
        mine.map(|(_, before)| before.clone()).collect()
    }

    /// The next scripted result of the step `name`.
    fn next(&self, name: &str) -> Option<Reply> {
        let mut replies = self.replies.lock().unwrap();
        let at = replies.iter().position(|r| r.step == name)?;
        Some(replies.remove(at))
    }
}

/// The first plan writes all papers. Each plan after it changes only the
/// approved test.
fn plan(papers: &Path, count: usize) {
    let put = |rel: &str, body: &str| {
        let path = papers.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    };
    if count == 1 {
        put("spec/spec.md", "the spec\n");
        put("tests/README.md", "how\n");
        put("tests/tests/a.rs", FIRST_TEST);
        put("pr/title.txt", "title\n");
        put("pr/body.md", "body\n");
    } else {
        put("tests/tests/a.rs", &new_test(count));
    }
}

/// The text of the approved test after the plan with this number.
fn new_test(count: usize) -> String {
    format!("two tries, plan {count}\n")
}

fn fix_merge(work: &Path, does: Does) {
    if !is_open(work) {
        return;
    }
    match does {
        Does::Commits => {
            commit(work, &[(CODE, "mine and theirs\n")]);
        }
        Does::Keeps => {}
        Does::Removes => {
            git(work, &["merge", "--abort"]);
        }
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let entry = (job.step.to_owned(), before);
        self.calls.lock().unwrap().push(entry);
        let count = self.got(job.step).len();
        let papers = job.dir.join("papers");
        let work = job.dir.join("work");
        let reply = self.next(job.step);
        match job.step {
            "plan" => plan(&papers, count),
            "build" if count == 1 => {
                commit(&work, &[(CODE, "mine\n")]);
            }
            "fix_merge" => {
                let does = reply.as_ref().map_or(Does::Commits, |r| r.does);
                fix_merge(&work, does);
            }
            _ => {
                for paper in job.writes {
                    fs::write(papers.join(paper).join("file.md"), job.step)?;
                }
            }
        }
        Ok(match reply {
            Some(r) => Outcome {
                ok: r.ok,
                summary: r.summary,
            },
            None => Outcome {
                ok: true,
                summary: format!("{} ran", job.step),
            },
        })
    }
}

/// Makes the commands of a step work in the project folder of the test.
fn fill(commands: &mut [Vec<String>], full: &str) {
    for words in commands {
        for word in words.iter_mut() {
            *word = word.replace(RUN, full);
        }
        let mut all = PLAIN.map(str::to_owned).to_vec();
        all.append(words);
        *words = all;
    }
}

/// The default sheet for a run in `project`. The steps of `REAL` and the
/// line `skip_if` run their commands there. Each other command step does
/// nothing.
fn sheet(project: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let full = format!("{}/{RUN}", project.display());
    for (name, step) in &mut graph.steps {
        fill(&mut step.skip_if, &full);
        if REAL.contains(&name.as_str()) {
            fill(&mut step.run, &full);
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// The count of the setups that made [`SETUP`].
static FULL_SETUPS: AtomicU32 = AtomicU32::new(0);

/// The folder of a new [`World`]. Each test gets a copy of it.
static SETUP: LazyLock<common::Kept> = LazyLock::new(|| {
    FULL_SETUPS.fetch_add(1, Ordering::SeqCst);
    let base = common::temp_folder("outdated");
    World::make(&base);
    common::Kept::read(&base)
});

/// A server copy, a project with that `origin`, and a run with a work copy.
pub struct World {
    base: common::TempDir,
    server: PathBuf,
    /// The work copy of the run.
    pub work: PathBuf,
    graph: Graph,
    sim: Sim,
    run: Run,
}

impl World {
    /// Makes a copy of the shared setup.
    pub fn new() -> Self {
        let base = common::temp_folder("outdated");
        SETUP.write(&base);
        let project = base.join("project");
        let run = Run::open(project.join(RUN.replace("{run}", "run-1"))).unwrap();
        let work = run.dir.join("work");
        // The files of the copy have new times, so git reads them again.
        git(&work, &["status", "--porcelain"]);
        Self {
            server: base.join("server.git"),
            work,
            graph: sheet(&project),
            sim: Sim::default(),
            run,
            base,
        }
    }

    /// How many times this `process` made the shared setup.
    pub fn full_setups() -> u32 {
        FULL_SETUPS.load(Ordering::SeqCst)
    }

    /// Makes the first folders in `base`.
    fn make(base: &Path) {
        let server = base.join("server.git");
        let project = base.join("project");
        fs::create_dir_all(&server).unwrap();
        fs::create_dir_all(&project).unwrap();
        let branch = "--initial-branch=master";
        git(&server, &["init", "--quiet", "--bare", branch]);
        git(&project, &["init", "--quiet", branch]);
        commit(&project, &[(CODE, "base\n")]);
        let url = server.display().to_string();
        git(&project, &["remote", "add", "origin", &url]);
        git(&project, &["push", "--quiet", "origin", "master"]);
        let graph = sheet(&project);
        let folder = project.join(RUN.replace("{run}", "run-1"));
        let run = Run::start(folder, "a task", &graph).unwrap();
        // The step `copy` clones the project folder into `work`.
        let work = run.dir.join("work");
        let to = work.display().to_string();
        git(&project, &["clone", "--quiet", "--no-hardlinks", ".", &to]);
        git(&work, &["config", "user.name", "t"]);
        git(&work, &["config", "user.email", "t@t"]);
        git(&work, &["checkout", "--quiet", "-b", BRANCH]);
    }

    /// Makes a commit with these files on top of `master` of the server.
    /// Moves the branch `branch` of the server to it. Gives the commit.
    fn push(&self, branch: &str, files: &[(&str, &str)]) -> String {
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let other = self.base.join(format!("other-{n}"));
        let from = self.server.display().to_string();
        let to = other.display().to_string();
        git(&self.base, &["clone", "--quiet", &from, &to]);
        let made = commit(&other, files);
        let target = format!("HEAD:refs/heads/{branch}");
        git(&other, &["push", "--quiet", "origin", &target]);
        made
    }

    /// Puts the command of `TOOL` with the name `tool` first on the PATH of
    /// the new step. Gives the file with its calls.
    fn watch(&mut self, tool: &str) -> PathBuf {
        let bin = self.base.join("bin");
        fs::create_dir_all(&bin).unwrap();
        common::put_tool(&bin, tool, TOOL);
        let old = env::var("PATH").unwrap();
        let word = format!("PATH={}:{old}", bin.display());
        let step = self.graph.steps.get_mut(STEP).expect("no new step");
        for words in &mut step.run {
            // The first word is `env`.
            words.insert(1, word.clone());
        }
        bin.join(format!("{tool}.txt"))
    }

    /// Goes on until the run waits, stops or ends.
    fn go(&mut self) {
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
        assert!(!root().join(RAN).exists(), "a part of a summary ran");
    }

    /// Says yes to the open tests question and goes on.
    fn yes(&mut self) {
        self.waits_at("look_at_tests");
        self.run.answer(true, "").unwrap();
        self.go();
    }

    fn note(&self) -> &str {
        &self.run.state.note
    }

    /// Checks that the run waits at the question `step`.
    fn waits_at(&self, step: &str) {
        let state = &self.run.state;
        let note = self.note();
        assert_eq!(state.at.as_deref(), Some(step), "{note}");
        assert_eq!(state.status, Status::Waiting, "{note}");
    }

    /// Checks that the run stopped at the step `step`.
    fn stopped_at(&self, step: &str) {
        let state = &self.run.state;
        let note = self.note();
        assert_eq!(state.at.as_deref(), Some(step), "{note}");
        assert_eq!(state.status, Status::Stopped, "{note}");
    }

    /// The count of the plans.
    fn plans(&self) -> usize {
        self.sim.got("plan").len()
    }

    /// The text of the approved test in the work copy.
    fn test(&self) -> String {
        fs::read_to_string(self.work.join(TEST)).unwrap()
    }

    /// Tells if the run branch has this commit.
    fn has(&self, commit: &str) -> bool {
        let words = ["merge-base", "--is-ancestor", commit, BRANCH];
        git_out(&self.work, &words).0
    }

    /// The steps of `SHOWN` and the tests question in the full log, each with
    /// `good` or `bad`.
    fn full_path(&self) -> Vec<String> {
        let log = fs::read_to_string(self.run.dir.join("log.jsonl")).unwrap();
        let mut found = Vec::new();
        for line in log.lines() {
            let value: Value = serde_json::from_str(line).unwrap();
            let step = value["step"].as_str().unwrap();
            if step == "look_at_tests" || SHOWN.contains(&step) {
                let good = value["ok"].as_bool().unwrap();
                let word = if good { "good" } else { "bad" };
                found.push(format!("{step} {word}"));
            }
        }
        found
    }

    /// The part of `full_path` after the last line of the tests question.
    fn path(&self) -> Vec<String> {
        let mut found = Vec::new();
        for step in self.full_path() {
            if step.starts_with("look_at_tests ") {
                found.clear();
            } else {
                found.push(step);
            }
        }
        found
    }
}

/// The path of a run, with the word `STEP` as the name of the new step.
fn path_of(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.replace("STEP", STEP)).collect()
}

/// Goes from the start to the second tests question. The default branch made
/// the approved test incorrect. The builder completed the merge and gave the
/// summary `summary`. Gives the commit of the server.
fn to_new_question(w: &mut World, summary: &str) -> String {
    let tip = w.push("master", &[(CODE, "theirs\n")]);
    w.sim.bad("fix_merge", Does::Commits, summary);
    w.go();
    w.yes();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 2, "{}", w.note());
    tip
}

/// A new run at the second tests question, with a proof for one test. Gives
/// the run and the commit of the server.
fn at_new_question() -> (World, String) {
    let mut w = World::new();
    let line = proof(TEST, "one_try");
    let summary = format!("The merge has its commit.\n{line}");
    let tip = to_new_question(&mut w, &summary);
    (w, tip)
}

/// Checks that the note of the tests question has the three facts. The status
/// cuts a note, so the facts come before the result of the attack.
fn shows_the_facts(note: &str, tip: &str) {
    for fact in [tip, TEST, "one_try", ERROR] {
        assert!(note.contains(fact), "no {fact}: {note}");
    }
    let fact = note.find(tip).unwrap();
    let attack = note.find("attack_risks ran");
    assert!(attack.is_some_and(|at| fact < at), "{note}");
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn the_new_step_sends_a_run_to_the_plan_or_back_to_fix_merge() {
    let graph = common::default_sheet();
    let step = graph.step(STEP).expect("no new step");
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("plan"));
    assert_eq!(step.on_bad.as_deref(), Some("fix_merge"));
    assert_eq!(step.on_bad_exit, Some(1));
    assert_eq!(step.max_tries, Some(20));
    assert!(step.run.iter().all(|w| w[0] == "sh"), "not sh");
    assert_eq!(graph.step("fix_merge").unwrap().max_tries, Some(3));
    for name in ["build", "repair", "fix_merge"] {
        let from = graph.step(name).unwrap();
        assert_eq!(from.on_bad.as_deref(), Some(STEP), "{name}");
    }
    for name in ["look_at_tests", "approval"] {
        let resets = &graph.step(name).unwrap().reset_tries;
        assert!(resets.iter().any(|s| s == STEP), "{name}: {resets:?}");
    }
    let inspector = graph.inspector.as_ref().expect("no inspector");
    let list = &inspector.no_start;
    assert!(list.iter().any(|s| s == STEP), "{list:?}");
}

// ---------------------------------------------------------------------
// An approved test that the merge made incorrect
// ---------------------------------------------------------------------

#[test]
fn an_outdated_test_goes_to_the_plan_and_the_person_sees_the_new_test() {
    let (mut w, tip) = at_new_question();
    let want = [
        "build good",
        "take_master bad",
        "fix_merge bad",
        "STEP good",
        "plan good",
    ];
    assert_eq!(w.path(), path_of(&want), "{}", w.note());
    // The merge commit stays, and the test file did not change.
    assert!(w.has(&tip), "the merge is not in the branch");
    assert!(!is_open(&w.work), "a merge is open");
    assert_eq!(w.test(), FIRST_TEST);
    // The planner and the person get the three facts.
    let got = w.sim.got("plan");
    for fact in [tip.as_str(), TEST, "one_try", ERROR] {
        assert!(got[1].contains(fact), "no {fact}: {}", got[1]);
    }
    shows_the_facts(w.note(), &tip);

    w.yes();
    w.waits_at("approval");
    assert_eq!(w.test(), new_test(2));
    assert!(w.has(&tip), "the merge is not in the branch");
    let want = ["build good", "take_master good", "check good"];
    assert_eq!(w.path(), want, "{}", w.note());
}

/// Gives the sheet of the run a line `ste`. Then the step `ste_check_plan`
/// runs its full command.
fn add_checker(w: &mut World) {
    let checker = ["sh", "-c", "echo '0 violations'"];
    w.graph.ste = checker.map(str::to_owned).to_vec();
}

#[test]
fn the_person_gets_the_facts_also_with_a_checker_of_plain_words() {
    let mut w = World::new();
    add_checker(&mut w);
    let tip = to_new_question(&mut w, &proof(TEST, "one_try"));
    shows_the_facts(w.note(), &tip);
}

/// The person says yes to the new test, and then no to the PR. The next tests
/// question is for a different cause.
#[test]
fn the_facts_of_an_earlier_cycle_do_not_show_again() {
    for with_checker in [false, true] {
        let mut w = World::new();
        if with_checker {
            add_checker(&mut w);
        }
        let tip = to_new_question(&mut w, &proof(TEST, "one_try"));
        shows_the_facts(w.note(), &tip);
        w.yes();
        w.waits_at("approval");
        w.run.answer(false, "Change the spec.").unwrap();
        w.go();
        w.waits_at("look_at_tests");
        assert_eq!(w.plans(), 3);
        let note = w.note();
        assert!(note.contains("attack_risks ran"), "{note}");
        for fact in [tip.as_str(), "one_try", ERROR] {
            assert!(!note.contains(fact), "{with_checker}: {note}");
        }
    }
}

/// The merge of the first commit is open. The default branch then gets a
/// second commit. The proof is for the merge of the first commit.
#[test]
fn a_new_default_commit_does_not_change_the_commit_of_an_open_merge() {
    let mut w = World::new();
    let tip = w.push("master", &[(CODE, "theirs\n")]);
    let error = "code.txt has an error.";
    for _ in 0..3 {
        w.sim.bad("fix_merge", Does::Keeps, error);
    }
    w.go();
    w.yes();
    w.stopped_at("fix_merge");
    let second = w.push("master", &[("new.txt", "more\n")]);
    // `take_master` finds the open merge and gives it to the builder again.
    w.sim.add("fix_merge", true, Does::Keeps, "done");
    let line = proof(TEST, "one_try");
    w.sim.bad("fix_merge", Does::Commits, &line);
    // `resume` sets the count of the stopped step to 0.
    w.run.state.tries.remove("fix_merge");
    w.go();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 2);
    shows_the_facts(w.note(), &tip);
    assert!(!w.note().contains(&second), "{}", w.note());
}

/// Without the commit of the default branch, no step can show it.
#[test]
fn a_write_error_of_the_commit_file_stops_the_run_before_the_merge() {
    let mut w = World::new();
    let tip = w.push("master", &[("new.txt", "theirs\n")]);
    // A folder with the name of the file gives a write error.
    let file = w.run.dir.join("default-commit.txt");
    fs::create_dir(file).unwrap();
    w.go();
    w.yes();
    w.stopped_at("take_master");
    assert_eq!(w.path(), ["build good", "take_master bad"]);
    assert!(!w.has(&tip), "the merge is in the branch");
    assert!(!is_open(&w.work), "a merge is open");
}

// ---------------------------------------------------------------------
// The commands of the new step
// ---------------------------------------------------------------------

/// Goes on after a proof of the step `step`. The call with the number `fail`
/// of the command `tool` gives an error. With 0, no call does. Gives the run
/// and the count of the calls.
fn with_error(step: &'static str, tool: &str, fail: usize) -> (World, usize) {
    let mut w = World::new();
    let calls = w.watch(tool);
    let file = calls.with_extension("fail");
    fs::write(file, fail.to_string()).unwrap();
    if step == "fix_merge" {
        w.push("master", &[(CODE, "theirs\n")]);
    } else {
        w.push("master", &[("new.txt", "theirs\n")]);
        w.sim.bad("check_tests", Does::Keeps, "tests/a.rs is bad.");
    }
    w.sim.bad(step, Does::Commits, &proof(TEST, "one_try"));
    w.go();
    w.yes();
    let log = fs::read_to_string(calls).unwrap_or_default();
    (w, log.lines().count())
}

/// Checks that an error of each call of `tool` stops the run. Such an error
/// is not a refused proof, so no worker starts after it.
fn each_error_stops_the_run(tool: &str) {
    for step in ["fix_merge", "repair"] {
        let (w, calls) = with_error(step, tool, 0);
        w.waits_at("look_at_tests");
        assert!(calls > 0, "{step}: no call of {tool}");
        for fail in 1..=calls {
            let (w, _) = with_error(step, tool, fail);
            w.stopped_at(STEP);
            assert_eq!(w.plans(), 1, "{step}: call {fail} of {tool}");
        }
    }
}

#[test]
fn a_git_error_in_the_new_step_stops_the_run() {
    each_error_stops_the_run("git");
}

#[test]
fn a_jq_error_in_the_new_step_stops_the_run() {
    each_error_stops_the_run("jq");
}

#[test]
fn each_git_call_of_the_new_step_has_the_safety_options() {
    let mut w = World::new();
    let calls = w.watch("git");
    let line = proof(TEST, "one_try");
    to_new_question(&mut w, &line);
    // The same test again: the step also compares the earlier lines.
    w.sim.bad("build", Does::Keeps, &line);
    w.yes();
    w.stopped_at(STEP);
    let log = fs::read_to_string(calls).expect("no git call");
    assert!(!log.is_empty(), "no git call");
    for call in log.lines() {
        assert!(call.starts_with("protocol=none "), "{call}");
        for option in [
            "-c core.fsmonitor=false ",
            "-c core.hooksPath=/dev/null ",
            "--no-replace-objects ",
        ] {
            assert!(call.contains(option), "{option}: {call}");
        }
    }
}

#[test]
fn a_bad_build_with_no_proof_line_starts_no_git() {
    let mut w = World::new();
    let calls = w.watch("git");
    w.sim.bad("build", Does::Keeps, NAMED);
    w.go();
    w.yes();
    assert_eq!(w.plans(), 2, "{}", w.note());
    assert_eq!(w.sim.got("plan")[1], NAMED);
    assert!(!calls.exists(), "the step started git");
}

// ---------------------------------------------------------------------
// A refused proof of `build` or `repair`
// ---------------------------------------------------------------------

/// No merge is open, so the run goes to the planner and not to `fix_merge`.
#[test]
fn a_refused_proof_of_build_or_repair_goes_to_the_plan_with_no_change() {
    let no_file = proof("tests/none.rs", "one_try");
    let not_full = "Outdated test: tests/a.rs | one_try".to_owned();
    // In the first build, no merge of the default branch came before.
    let no_merge = proof(TEST, "one_try");
    let cases = [
        ("build", &no_file),
        ("build", &not_full),
        ("build", &no_merge),
        ("repair", &no_file),
        ("repair", &not_full),
    ];
    for (step, summary) in cases {
        let mut w = World::new();
        w.push("master", &[("new.txt", "theirs\n")]);
        if step == "repair" {
            w.sim.bad("check_tests", Does::Keeps, "tests/a.rs is bad.");
        }
        w.sim.bad(step, Does::Keeps, summary);
        w.go();
        w.yes();
        let about = format!("{step}, {summary}: {}", w.note());
        assert_eq!(w.plans(), 2, "{about}");
        assert_eq!(&w.sim.got("plan")[1], summary, "{about}");
        assert!(w.sim.got("fix_merge").is_empty(), "{about}");
        // The new step refused the proof, and the run went on to the plan.
        let bad = format!("{step} bad");
        let want = path_of(&[bad.as_str(), "STEP good", "plan good"]);
        let path = w.full_path();
        assert!(path.windows(3).any(|p| p == want), "{about}: {path:?}");
    }
}

// ---------------------------------------------------------------------
// Each other bad `fix_merge`
// ---------------------------------------------------------------------

#[test]
fn a_code_error_goes_to_fix_merge_again_until_the_third_try() {
    let mut w = World::new();
    w.push("master", &[(CODE, "theirs\n")]);
    let summary = "code.txt has an error: E0308.";
    for _ in 0..3 {
        w.sim.bad("fix_merge", Does::Commits, summary);
    }
    w.go();
    w.yes();
    w.stopped_at("fix_merge");
    let want = [
        "build good",
        "take_master bad",
        "fix_merge bad",
        "STEP bad",
        "fix_merge bad",
        "STEP bad",
        "fix_merge bad",
        "STEP bad",
    ];
    assert_eq!(w.path(), path_of(&want), "{}", w.note());
    assert!(w.note().contains("maximum of 3 tries"), "{}", w.note());
    assert_eq!(w.plans(), 1);
    // The next try gets the report of the try before.
    let got = w.sim.got("fix_merge");
    assert!(got[1].contains(summary), "{}", got[1]);
}

/// Checks that the first bad `fix_merge` went to `fix_merge` again. The run
/// then got to the PR question with no second plan.
fn went_to_fix_merge(w: &World, about: &str) {
    let path = w.path();
    let want = path_of(&["fix_merge bad", "STEP bad", "fix_merge good"]);
    assert_eq!(path.get(2..5), Some(&want[..]), "{about}: {path:?}");
    assert_eq!(w.plans(), 1, "{about}");
    w.waits_at("approval");
}

/// The next try gets the summary of the builder, and then the cause.
#[test]
fn a_refused_proof_gives_its_cause_to_the_next_try() {
    let no_file = proof("tests/none.rs", "one_try");
    let not_full = "Outdated test: tests/a.rs | one_try".to_owned();
    let open = proof(TEST, "one_try");
    let cases = [
        (no_file, Does::Commits),
        (not_full, Does::Commits),
        (open, Does::Keeps),
    ];
    let mut texts: Vec<String> = Vec::new();
    for (line, does) in cases {
        let summary = format!("I looked at it.\n{line}");
        let mut w = World::new();
        w.push("master", &[(CODE, "theirs\n")]);
        w.sim.bad("fix_merge", does, &summary);
        w.go();
        w.yes();
        went_to_fix_merge(&w, &summary);
        let got = w.sim.got("fix_merge");
        let start = format!("Error: {summary}\n");
        let rest = got[1].strip_prefix(&start).unwrap_or_default();
        let cause = rest.lines().next().unwrap_or_default();
        assert!(!cause.is_empty(), "{summary}: {}", got[1]);
        // The supervisor writes this line after the error of a command.
        assert!(!cause.starts_with("The command `"), "{}", got[1]);
        // Each condition has its own cause.
        assert!(!texts.iter().any(|t| t == cause), "{cause}");
        texts.push(cause.to_owned());
    }
    assert!(texts[0].contains("tests/none.rs"), "{}", texts[0]);
}

#[test]
fn a_proof_with_no_merge_commit_does_not_go_to_the_plan() {
    for (does, about) in [(Does::Keeps, "open"), (Does::Removes, "removed")] {
        let mut w = World::new();
        let tip = w.push("master", &[(CODE, "theirs\n")]);
        w.sim.bad("fix_merge", does, &proof(TEST, "one_try"));
        w.go();
        w.yes();
        went_to_fix_merge(&w, about);
        assert_eq!(w.test(), FIRST_TEST, "{about}");
        assert!(w.has(&tip), "{about}: no merge");
    }
}

/// The default branch is in the run branch. The second merge, of the run
/// branch from GitHub, is open.
#[test]
fn a_proof_with_an_open_merge_of_the_run_branch_does_not_go_to_the_plan() {
    let mut w = World::new();
    w.push(BRANCH, &[(CODE, "branch\n")]);
    let tip = w.push("master", &[("new.txt", "theirs\n")]);
    let line = proof(TEST, "one_try");
    w.sim.bad("fix_merge", Does::Keeps, &line);
    w.go();
    w.yes();
    went_to_fix_merge(&w, "the run branch");
    assert_eq!(w.test(), FIRST_TEST);
    assert!(w.has(&tip), "no merge");
}

#[test]
fn a_proof_for_a_file_that_is_not_a_paper_test_does_not_go_to_the_plan() {
    let files = ["tests/none.rs", "README.md", "../spec/spec.md", "tests"];
    let mut summaries: Vec<String> = Vec::new();
    for file in files {
        summaries.push(proof(file, "one_try"));
    }
    // One good line does not help a second line with an incorrect file.
    let good = proof(TEST, "one_try");
    summaries.push(format!("{good}\n{}", summaries[0]));
    for summary in summaries {
        let mut w = World::new();
        w.push("master", &[(CODE, "theirs\n")]);
        w.sim.bad("fix_merge", Does::Commits, &summary);
        w.go();
        w.yes();
        went_to_fix_merge(&w, &summary);
        assert_eq!(w.test(), FIRST_TEST, "{summary}");
    }
}

/// The step `copy_tests` also refuses a link in the paper. It does nothing in
/// this test, so the run gets to the new step.
#[test]
fn a_proof_for_a_link_in_the_paper_does_not_go_to_the_plan() {
    // A link to a file, and a file in a link to a folder.
    for file in ["tests/link.rs", "more/a.rs"] {
        let mut w = World::new();
        let copy = w.graph.steps.get_mut("copy_tests").unwrap();
        copy.run = vec![vec!["true".to_owned()]];
        w.push("master", &[(CODE, "theirs\n")]);
        let line = proof(file, "one_try");
        w.sim.bad("fix_merge", Does::Commits, &line);
        w.go();
        // The answer of the person accepts the papers of this moment.
        let paper = w.run.dir.join("papers/tests");
        if file == "more/a.rs" {
            symlink("tests", paper.join("more")).unwrap();
        } else {
            symlink("a.rs", paper.join(file)).unwrap();
        }
        assert!(paper.join(file).is_file(), "{file}");
        w.yes();
        went_to_fix_merge(&w, file);
    }
}

#[test]
fn a_line_that_is_not_a_full_proof_does_not_go_to_the_plan() {
    let summaries = [
        // No error, and then an empty error.
        "Outdated test: tests/a.rs | one_try | code.txt:1".to_owned(),
        "Outdated test: tests/a.rs | one_try | code.txt:1 | ".to_owned(),
        // The words are not at the start of a line.
        format!("I found this. {}", proof(TEST, "one_try")),
    ];
    for summary in summaries {
        let mut w = World::new();
        w.push("master", &[(CODE, "theirs\n")]);
        w.sim.bad("fix_merge", Does::Commits, &summary);
        w.go();
        w.yes();
        went_to_fix_merge(&w, &summary);
        assert_eq!(w.test(), FIRST_TEST, "{summary}");
    }
}

// ---------------------------------------------------------------------
// The same test again
// ---------------------------------------------------------------------

/// After the yes, the merge is in the branch. So the builder finds the same
/// bad test in `build` or in `repair`.
#[test]
fn the_same_test_with_the_same_commit_stops_the_run_for_the_person() {
    for step in ["build", "repair"] {
        let (mut w, tip) = at_new_question();
        if step == "repair" {
            w.sim.bad("check_tests", Does::Keeps, "tests/a.rs is bad.");
        }
        w.sim.bad(step, Does::Keeps, &proof(TEST, "one_try"));
        w.yes();
        w.stopped_at(STEP);
        assert_eq!(w.plans(), 2, "{step}");
        let note = w.note();
        for fact in [tip.as_str(), TEST, "one_try", ERROR] {
            assert!(note.contains(fact), "{step}: no {fact}: {note}");
        }

        // `resume` sets the count of the stopped step to 0. The person said
        // yes to it, so the planner corrects the test one more time.
        w.run.state.tries.remove(STEP);
        w.go();
        assert_eq!(w.plans(), 3, "{step}: {}", w.note());
        w.waits_at("look_at_tests");
        assert_eq!(w.test(), new_test(2), "{step}");

        // The next bad result of the same test stops the run again.
        w.sim.bad("build", Does::Keeps, &proof(TEST, "one_try"));
        w.yes();
        w.stopped_at(STEP);
        assert_eq!(w.plans(), 3, "{step}");
    }
}

/// The step compares each proof line, not only the first line.
#[test]
fn a_repeated_test_in_the_second_proof_line_stops_the_run() {
    let one = proof(TEST, "one_try");
    let two = proof(TEST, "two_tries");
    let three = proof(TEST, "three_tries");
    let both = format!("{one}\n{two}");
    let cases = [
        // The new summary has the repeated test in its second line.
        (one.clone(), format!("{two}\n{one}"), "one_try"),
        // The earlier summary had the repeated test in its second line.
        (both.clone(), two.clone(), "two_tries"),
        // The two summaries have it in their second line.
        (both, format!("{three}\n{two}"), "two_tries"),
    ];
    for (first, again, name) in cases {
        let mut w = World::new();
        let tip = to_new_question(&mut w, &first);
        w.sim.bad("build", Does::Keeps, &again);
        w.yes();
        w.stopped_at(STEP);
        assert_eq!(w.plans(), 2, "{again}");
        for fact in [tip.as_str(), TEST, name, ERROR] {
            assert!(w.note().contains(fact), "no {fact}: {}", w.note());
        }
    }
}

/// The same test is the same file and the same test name. The other parts of
/// the line can change.
#[test]
fn the_same_test_with_a_different_error_and_line_stops_the_run() {
    let (mut w, tip) = at_new_question();
    let start = format!("Outdated test: {TEST} | one_try");
    let line = format!("{start} | new.txt:7 | a new error");
    w.sim.bad("build", Does::Keeps, &line);
    w.yes();
    w.stopped_at(STEP);
    assert_eq!(w.plans(), 2);
    for fact in [tip.as_str(), TEST, "one_try", "a new error"] {
        assert!(w.note().contains(fact), "no {fact}: {}", w.note());
    }
}

/// The step compares with each earlier output, not only with the last one.
#[test]
fn a_test_that_comes_again_after_a_different_test_stops_the_run() {
    let (mut w, tip) = at_new_question();
    w.sim.bad("build", Does::Keeps, &proof(TEST, "two_tries"));
    w.yes();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 3);
    w.sim.bad("build", Does::Keeps, &proof(TEST, "one_try"));
    w.yes();
    w.stopped_at(STEP);
    assert_eq!(w.plans(), 3);
    for fact in [tip.as_str(), TEST, "one_try", ERROR] {
        assert!(w.note().contains(fact), "no {fact}: {}", w.note());
    }
}

#[test]
fn the_same_test_name_in_a_different_file_goes_to_the_plan() {
    let (mut w, _) = at_new_question();
    // The answer of the person accepts the papers of this moment.
    let paper = w.run.dir.join("papers/tests");
    fs::write(paper.join("tests/b.rs"), "a second test\n").unwrap();
    let line = proof("tests/b.rs", "one_try");
    w.sim.bad("build", Does::Keeps, &line);
    w.yes();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 3);
    assert!(w.note().contains("tests/b.rs"), "{}", w.note());
}

#[test]
fn a_different_test_with_the_same_commit_goes_to_the_plan() {
    let (mut w, _) = at_new_question();
    w.sim.bad("build", Does::Keeps, &proof(TEST, "two_tries"));
    w.yes();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 3);
    assert_eq!(w.test(), new_test(2));
}

#[test]
fn the_same_test_with_a_new_commit_goes_to_the_plan() {
    let (mut w, _) = at_new_question();
    let tip = w.push("master", &[(CODE, "theirs again\n")]);
    let line = proof(TEST, "one_try");
    w.sim.bad("fix_merge", Does::Commits, &line);
    w.yes();
    w.waits_at("look_at_tests");
    assert_eq!(w.plans(), 3);
    assert!(w.note().contains(&tip), "{}", w.note());
}

// ---------------------------------------------------------------------
// A merge with no conflict
// ---------------------------------------------------------------------

/// A checker finds the bad test, and `repair` gives a bad result.
fn bad_repair(w: &mut World, summary: &str) {
    w.sim.bad("check_tests", Does::Keeps, "tests/a.rs is bad.");
    w.sim.bad("repair", Does::Keeps, summary);
    w.go();
    w.yes();
    assert_eq!(w.plans(), 2, "{}", w.note());
    // The planner gets the report of the repair.
    let got = w.sim.got("plan");
    assert!(got[1].contains(summary), "{}", got[1]);
}

/// A new run after a bad repair. Gives the run and the commit of the server.
fn after_bad_repair(new_master: bool, summary: &str) -> (World, String) {
    let mut w = World::new();
    let mut tip = String::new();
    if new_master {
        tip = w.push("master", &[("new.txt", "theirs\n")]);
    }
    bad_repair(&mut w, summary);
    (w, tip)
}

#[test]
fn a_bad_repair_after_a_merge_always_brings_the_tests_question() {
    let (w, _) = after_bad_repair(true, NAMED);
    w.waits_at("look_at_tests");
    assert_eq!(w.test(), FIRST_TEST);
    // With no merge after the yes, the question stays away.
    let (w, _) = after_bad_repair(false, NAMED);
    w.waits_at("approval");
    assert_eq!(w.test(), new_test(2));
}

/// No merge came after the yes. But the line `skip_if` cannot count the
/// merges, so the question comes.
#[test]
fn an_error_of_the_merge_count_always_gives_the_tests_question() {
    // No file, a file with no commit in it, and an empty file.
    for change in ["rm -f", "echo none >", ": >"] {
        let mut w = World::new();
        let file = w.run.dir.join("said-yes/commit");
        let text = format!("{change} '{}'", file.display());
        let words = ["sh", "-c", &text].map(str::to_owned).to_vec();
        let mark = w.graph.steps.get_mut("mark").unwrap();
        mark.run.push(words);
        bad_repair(&mut w, NAMED);
        w.waits_at("look_at_tests");
        assert_eq!(w.test(), FIRST_TEST, "{change}");
    }
}

#[test]
fn a_bad_repair_with_a_proof_shows_the_facts_to_the_person() {
    let (mut w, tip) = after_bad_repair(true, &proof(TEST, "one_try"));
    w.waits_at("look_at_tests");
    shows_the_facts(w.note(), &tip);
    assert_eq!(w.test(), FIRST_TEST);

    // After the yes, each checker runs again.
    w.yes();
    w.waits_at("approval");
    assert_eq!(w.test(), new_test(2));
    let readers = &w.graph.step("check").unwrap().fan;
    let tests = &w.graph.step("run_tests").unwrap().fan;
    assert!(!readers.is_empty() && !tests.is_empty(), "no checker");
    for name in readers.iter().chain(tests) {
        assert_eq!(w.sim.got(name).len(), 2, "{name}");
    }
}

// ---------------------------------------------------------------------
// A locked folder
// ---------------------------------------------------------------------

/// This test is good before the code. It keeps the stop of today.
#[test]
fn two_changes_to_a_protected_file_stop_the_run_and_start_no_planner() {
    let mut w = World::new();
    commit(&w.work, &[(CI, "mine\n")]);
    w.push("master", &[(CI, "theirs\n")]);
    w.go();
    w.yes();
    w.stopped_at("take_master");
    assert_eq!(w.path(), ["build good", "take_master bad"]);
    assert_eq!(w.plans(), 1);
    assert!(!is_open(&w.work), "a merge is open");
}
