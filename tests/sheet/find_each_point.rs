//! Tests: the steps `mark` and `work_was_done`, and the repair that changes no file. Also the
//! build with no commit after a no. The worker is simulated. The two new
//! steps run `git` in a test project.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::{env, fs};

/// `check_tests` and the four parts of the fan `check`. The fan parts run at
/// the same time, and `check_tests` runs after them.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

const WORK: &str = ".codeumbrella/runs/{run}/work";

/// A simulated `ps` that gives an error and no text.
const PS_BAD: &str = "#!/bin/sh\necho 'ps: operation not permitted' >&2\nexit 1\n";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty project folder. The path is the full one: on a Mac,
/// `/private/var/...` and not `/var/...`.
fn project() -> common::TempDir {
    common::temp_folder("point")
}

/// Runs `git` in a folder, with a name and an email. Gives the output text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// The default sheet for a run in the project `dir`. The steps `mark` and
/// `work_was_done` run their `git` commands there. Each other command step
/// does nothing.
fn sheet(dir: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let full = format!("{}/.codeumbrella/runs/{{run}}", dir.display());
    for (name, step) in &mut graph.steps {
        if ["mark", "work_was_done"].contains(&name.as_str()) {
            for word in step.run.iter_mut().flatten() {
                *word = word.replace(".codeumbrella/runs/{run}", &full);
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A run in the project `dir`. Its work copy has one commit.
fn start(dir: &Path, graph: &Graph) -> Run {
    let folder = dir.join(".codeumbrella/runs/run-1");
    let run = Run::start(folder, "a task", graph).unwrap();
    let work = run.dir.join("work");
    git(&work, &["init", "--quiet"]);
    fs::write(work.join("file"), "x").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "--quiet", "-m", "first"]);
    run
}

/// A simulated worker. It writes its papers and gives a good result. It
/// makes one commit in the work copy for each step name in `commits`, in
/// that order. It gives one bad result for each step name in `bad`.
struct Sim {
    commits: Mutex<Vec<&'static str>>,
    bad: Mutex<Vec<&'static str>>,
    made: Mutex<Vec<String>>,
    got: Mutex<Vec<(String, String)>>,
}

impl Sim {
    fn new(commits: &[&'static str]) -> Self {
        Self {
            commits: Mutex::new(commits.to_vec()),
            bad: Mutex::default(),
            made: Mutex::default(),
            got: Mutex::default(),
        }
    }

    /// The results before each call of the step `step`.
    fn got(&self, step: &str) -> Vec<String> {
        let got = self.got.lock().unwrap();
        let mine = got.iter().filter(|(s, _)| s == step);
        mine.map(|(_, before)| before.clone()).collect()
    }

    /// True one time for each name of the step in `bad`.
    fn is_bad(&self, step: &str) -> bool {
        let mut bad = self.bad.lock().unwrap();
        let at = bad.iter().position(|s| *s == step);
        at.map(|at| bad.remove(at)).is_some()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let entry = (job.step.to_owned(), before);
        self.got.lock().unwrap().push(entry);
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let mut commits = self.commits.lock().unwrap();
        if commits.first().is_some_and(|s| *s == job.step) {
            commits.remove(0);
            let work = job.dir.join("work");
            fs::write(work.join(job.step), job.step)?;
            git(&work, &["add", "-A"]);
            git(&work, &["commit", "--quiet", "-m", job.step]);
            let head = git(&work, &["rev-parse", "HEAD"]);
            self.made.lock().unwrap().push(head);
        }
        Ok(Outcome {
            ok: !self.is_bad(job.step),
            summary: format!("{} ran", job.step),
        })
    }
}

/// The steps in the log, with their results. The steps of `PARTS` are not in
/// it.
fn steps(run: &Run) -> Vec<(String, bool)> {
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap().to_owned();
        if !PARTS.contains(&step.as_str()) {
            found.push((step, value["ok"].as_bool().unwrap()));
        }
    }
    found
}

/// The steps after the last answer at `look_at_tests`.
fn after_yes(run: &Run) -> Vec<(String, bool)> {
    let all = steps(run);
    let at = all.iter().rposition(|(s, _)| s == "look_at_tests");
    all[at.expect("no answer at look_at_tests") + 1..].to_vec()
}

fn pairs(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    list.iter().map(|(s, ok)| ((*s).to_owned(), *ok)).collect()
}

/// Answers the open question and goes on.
fn answer(run: &mut Run, graph: &Graph, worker: &Sim, ok: bool) {
    let roles = root().join("roles");
    let words = if ok { "" } else { "Change the heading." };
    run.answer(ok, words).unwrap();
    run.go(graph, &roles, worker).unwrap();
}

/// Does the run to `look_at_tests`, answers yes, and goes on.
fn to_build(run: &mut Run, graph: &Graph, worker: &Sim) {
    let roles = root().join("roles");
    run.go(graph, &roles, worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(run, graph, worker, true);
}

/// A no at the PR question, then the run waits at `look_at_tests`.
fn no_at_approval(run: &mut Run, graph: &Graph, worker: &Sim) {
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    answer(run, graph, worker, false);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
}

/// The path after a yes, for a build that goes to the PR question.
fn good_path() -> Vec<(String, bool)> {
    pairs(&[
        ("mark", true),
        ("copy_tests", true),
        ("build", true),
        ("look_for_no", true),
        ("simplify", true),
        ("work_was_done", true),
        ("take_master", true),
        ("learn", true),
        ("look_for_stops", true),
        ("set_version", true),
        ("write_pr", true),
        ("size_check", true),
        ("ste_check", true),
        ("check", true),
        ("run_tests", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ])
}

#[test]
fn with_no_commit_work_was_done_is_bad_and_the_run_stops_after_do_work() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&[]);
    to_build(&mut run, &graph, &worker);
    let after = after_yes(&run);
    let names: Vec<&str> = after.iter().map(|(s, _)| s.as_str()).collect();
    let head = [
        "mark",
        "copy_tests",
        "build",
        "look_for_no",
        "simplify",
        "work_was_done",
        "do_work",
    ];
    assert_eq!(names.get(..7), Some(&head[..]), "{after:?}");
    assert!(!after[5].1, "{after:?}");
    let tries = names.iter().filter(|s| **s == "do_work").count();
    assert_eq!(tries, 3, "{after:?}");
    // The builder in `do_work` gets the error text of git.
    let got = worker.got("do_work");
    let first = got[0].to_lowercase();
    assert!(first.contains("empty bundle"), "{got:?}");
    // The run never gets to the merge of master or the PR question.
    assert!(!names.contains(&"take_master"), "{names:?}");
    assert_eq!(run.state.status, Status::Stopped);
    assert!(!run.dir.join("new-work.bundle").exists());
}

#[test]
fn a_commit_of_do_work_passes_the_second_check_and_goes_to_take_master() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&["do_work"]);
    to_build(&mut run, &graph, &worker);
    let path = pairs(&[
        ("mark", true),
        ("copy_tests", true),
        ("build", true),
        ("look_for_no", true),
        ("simplify", true),
        ("work_was_done", false),
        ("do_work", true),
        ("work_was_done", true),
        ("take_master", true),
        ("learn", true),
        ("look_for_stops", true),
        ("set_version", true),
        ("write_pr", true),
        ("size_check", true),
        ("ste_check", true),
        ("check", true),
        ("run_tests", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    assert_eq!(after_yes(&run), path);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
}

#[test]
fn with_a_new_commit_work_was_done_is_good_and_changes_no_file() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let work = run.dir.join("work");
    let first = git(&work, &["rev-parse", "HEAD"]);
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    assert_eq!(after_yes(&run), good_path());
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    // `mark` wrote the commit of the yes into the git name.
    let mark = git(&work, &["rev-parse", "refs/codeumbrella/before"]);
    assert_eq!(mark, first);
    // The bundle is in the run folder, not in the work copy.
    assert!(run.dir.join("new-work.bundle").is_file());
    assert!(!work.join("new-work.bundle").exists());
    // The step changes no file of the work copy.
    assert_eq!(git(&work, &["status", "--porcelain"]), "");
    let made = worker.made.lock().unwrap().clone();
    assert_eq!(git(&work, &["rev-parse", "HEAD"]), made[0]);
}

#[test]
fn after_a_no_a_build_with_no_commit_goes_to_the_checks() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let work = run.dir.join("work");
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    let made = worker.made.lock().unwrap().clone();

    no_at_approval(&mut run, &graph, &worker);
    answer(&mut run, &graph, &worker, true);

    // `mark` ran again, and the builder made no commit after it.
    let mark = git(&work, &["rev-parse", "refs/codeumbrella/before"]);
    assert_eq!(mark, made[0]);
    assert_eq!(git(&work, &["rev-parse", "HEAD"]), made[0]);
    assert_eq!(after_yes(&run), good_path(), "{}", run.state.note);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    assert!(worker.got("do_work").is_empty(), "do_work ran");
    // The yes at the tests question gave the plan new tries. The build used no try.
    assert_eq!(run.state.tries.get("plan"), Some(&0));
}

#[test]
fn after_a_second_no_a_build_with_no_commit_goes_to_the_checks_too() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    for _ in 0..2 {
        no_at_approval(&mut run, &graph, &worker);
        answer(&mut run, &graph, &worker, true);
        assert_eq!(after_yes(&run), good_path(), "{}", run.state.note);
    }
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    assert_eq!(run.state.tries.get("plan"), Some(&0));
}

#[test]
fn a_no_for_the_tests_before_the_first_build_gives_no_free_check() {
    let dir = project();
    let graph = sheet(&dir);
    let roles = root().join("roles");
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&[]);
    run.go(&graph, &roles, &worker).unwrap();
    answer(&mut run, &graph, &worker, false);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(&mut run, &graph, &worker, true);
    let after = after_yes(&run);
    let bad = ("work_was_done".to_owned(), false);
    let good = ("work_was_done".to_owned(), true);
    assert!(after.contains(&bad), "{after:?}");
    assert!(!after.contains(&good), "{after:?}");
    assert_eq!(run.state.status, Status::Stopped);
}

#[test]
fn after_a_no_a_bad_result_of_the_builder_goes_to_the_plan() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    no_at_approval(&mut run, &graph, &worker);
    worker.bad.lock().unwrap().push("build");
    answer(&mut run, &graph, &worker, true);
    let head = pairs(&[
        ("mark", true),
        ("copy_tests", true),
        ("build", false),
        ("look_for_outdated_test", true),
        ("plan", true),
    ]);
    let after = after_yes(&run);
    assert_eq!(after.get(..5), Some(&head[..]), "{after:?}");
    // The yes gave the plan new tries. The new plan used one.
    assert_eq!(run.state.tries.get("plan"), Some(&1));
}

#[test]
fn after_a_build_with_no_commit_a_bad_review_goes_to_repair() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    no_at_approval(&mut run, &graph, &worker);
    worker.bad.lock().unwrap().push("check_review");
    answer(&mut run, &graph, &worker, true);
    let path = pairs(&[
        ("mark", true),
        ("copy_tests", true),
        ("build", true),
        ("look_for_no", true),
        ("simplify", true),
        ("work_was_done", true),
        ("take_master", true),
        ("learn", true),
        ("look_for_stops", true),
        ("set_version", true),
        ("write_pr", true),
        ("size_check", true),
        ("ste_check", true),
        ("check", false),
        ("repair", true),
        ("look_for_lesson", true),
        ("write_pr", true),
        ("size_check", true),
        ("ste_check", true),
        ("check", true),
        ("run_tests", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    assert_eq!(after_yes(&run), path, "{}", run.state.note);
    let got = worker.got("repair");
    assert!(got[0].contains("check_review (bad)"), "{got:?}");
}

/// Does only the step `work_was_done`. Gives the status of the run.
fn check_alone(run: &mut Run, dir: &Path) -> Status {
    let mut graph = sheet(dir);
    let step = graph.steps.get_mut("work_was_done").unwrap();
    step.next = None;
    step.on_bad = None;
    run.state.at = Some("work_was_done".to_owned());
    let roles = root().join("roles");
    run.go(&graph, &roles, &Sim::new(&[])).unwrap();
    run.state.status
}

#[test]
fn after_an_earlier_good_check_an_error_of_git_is_still_a_bad_result() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let work = run.dir.join("work");
    let worker = Sim::new(&["build"]);
    to_build(&mut run, &graph, &worker);
    git(&work, &["update-ref", "refs/codeumbrella/before", "HEAD"]);
    let status = check_alone(&mut run, &dir);
    assert_eq!(status, Status::Done, "{}", run.state.note);
    // With no git name of `mark`, git cannot count the commits.
    git(&work, &["update-ref", "-d", "refs/codeumbrella/before"]);
    let status = check_alone(&mut run, &dir);
    assert_eq!(status, Status::Stopped, "{}", run.state.note);
}

#[test]
fn the_default_sheet_has_mark_before_build_and_work_was_done_after_simplify() {
    let graph = common::default_sheet();
    let mark = graph.step("mark").unwrap();
    assert_eq!(mark.kind, Kind::Command);
    let hooks = [
        "env",
        "GIT_ALLOW_PROTOCOL=none",
        "git",
        "-c",
        "core.hooksPath=/dev/null",
    ];
    let words = ["-C", WORK, "update-ref"];
    let ends = ["refs/codeumbrella/before", "HEAD"];
    let all = hooks.iter().chain(&words).chain(&ends);
    let all: Vec<&str> = all.copied().collect();
    // The first command keeps the work of a builder. The last command
    // writes the git name, as before.
    assert_eq!(mark.run.len(), 2, "{:?}", mark.run);
    assert_eq!(mark.run[1], all);
    let keep = mark.run[0].join(" ");
    let wanted = [
        "refs/codeumbrella/before..HEAD",
        "new-work.bundle",
        "files.txt",
        "core.fsmonitor=false",
        "core.hooksPath=/dev/null",
        "--no-ext-diff",
        "--no-textconv",
    ];
    for word in wanted {
        assert!(keep.contains(word), "{word}: {keep}");
    }
    assert_eq!(mark.next.as_deref(), Some("copy_tests"));
    let tests = graph.step("look_at_tests").unwrap();
    assert_eq!(tests.next.as_deref(), Some("mark"));
    assert_eq!(tests.on_bad.as_deref(), Some("plan"));

    let done = graph.step("work_was_done").unwrap();
    assert_eq!(done.kind, Kind::Command);
    let first = done.run[0].join(" ");
    let wanted = [
        "bundle",
        "../new-work.bundle",
        "refs/codeumbrella/before..HEAD",
        "core.fsmonitor=false",
        "core.hooksPath=/dev/null",
    ];
    for word in wanted {
        assert!(first.contains(word), "{word}: {first}");
    }
    assert_eq!(done.on_bad.as_deref(), Some("do_work"));
    assert_eq!(done.next.as_deref(), Some("take_master"));
    let build = graph.step("build").unwrap();
    assert_eq!(build.on_bad.as_deref(), Some("look_for_outdated_test"));
    let check = graph.step("check").unwrap();
    assert_eq!(check.next.as_deref(), Some("run_tests"));
    let tests = graph.step("run_tests").unwrap();
    assert_eq!(tests.next.as_deref(), Some("no_locked_files"));
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));

    // Each new step has one way in.
    let ways = [
        ("mark", "look_at_tests"),
        ("copy_tests", "mark"),
        ("build", "copy_tests"),
        ("no_locked_files", "run_tests"),
    ];
    for (name, step) in &graph.steps {
        let targets = [&step.next, &step.on_bad];
        for (to, from) in ways {
            let goes = targets.contains(&&Some(to.to_owned()));
            let again = to == "build" && name == "check_no";
            assert_eq!(goes, name == from || again, "{name} to {to}");
        }
    }
}

/// The number of a command that is dead and collected.
fn dead_number() -> u32 {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id()
}

fn alive(pid: u32) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", &pid.to_string()]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

/// Writes a file `worker.<number>` with a dead number. Gives its path.
fn dead_file(dir: &Path) -> PathBuf {
    let path = dir.join(format!("worker.{}", dead_number()));
    fs::write(&path, "Mon Jan  1 00:00:00 2001\n").unwrap();
    path
}

/// The position of a file in the order of `read_dir`.
fn position(dir: &Path, file: &Path) -> Option<usize> {
    let mut entries = fs::read_dir(dir).unwrap();
    entries.position(|e| e.unwrap().path() == file)
}

/// A dead worker file that comes before the live one in the order of
/// `read_dir`. The code of today then removes it before the error.
fn dead_first(dir: &Path, live_file: &Path) -> PathBuf {
    for _ in 0..50 {
        let path = dead_file(dir);
        if position(dir, &path) < position(dir, live_file) {
            return path;
        }
        fs::remove_file(&path).unwrap();
    }
    // The order did not help. The test then checks the files all the same.
    dead_file(dir)
}

/// The command `status <id>` in `dir`, with `bin` first on the PATH.
fn status(dir: &Path, bin: &Path, id: &str) -> Output {
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["status", id]).current_dir(dir);
    command.env("PATH", path).output().unwrap()
}

#[test]
fn status_with_a_ps_that_fails_removes_no_worker_file() {
    let dir = project();
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let ps = bin.join("ps");
    fs::write(&ps, PS_BAD).unwrap();
    fs::set_permissions(&ps, fs::Permissions::from_mode(0o755)).unwrap();

    let folder = dir.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(folder, "a task", &common::default_sheet()).unwrap();
    run.state.status = Status::Running;
    run.save().unwrap();
    let lock = run.dir.join("lock");
    fs::write(&lock, dead_number().to_string()).unwrap();
    let mut sleep = Command::new("sleep").arg("600").spawn().unwrap();
    let live_file = run.dir.join(format!("worker.{}", sleep.id()));
    fs::write(&live_file, "Thu Jan  1 00:00:00 1970\n").unwrap();
    let dead = dead_first(&run.dir, &live_file);
    let notebook = run.dir.join("state.json");
    let before = fs::read(&notebook).unwrap();

    let out = status(&dir, &bin, "run-1");
    let lives = alive(sleep.id());
    sleep.kill().ok();
    sleep.wait().ok();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let all = format!("{stdout}{}", String::from_utf8_lossy(&out.stderr));
    assert!(!out.status.success(), "{all}");
    assert!(all.to_lowercase().contains("sandbox"), "{all}");
    assert!(dead.exists(), "the dead worker file is gone");
    assert!(live_file.exists(), "the live worker file is gone");
    assert!(lock.exists(), "the lock is gone");
    assert_eq!(fs::read(&notebook).unwrap(), before);
    assert!(lives, "the sleep was ended");
}
