//! Tests of a merge of `take_master` that stops. A merge with two changes to
//! one file stays open for the builder of `fix_merge`. The simulated builder
//! cannot write in `.github`. Actual git folders, no network and no worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The run folder, as the sheet names it.
const RUN: &str = ".codeumbrella/runs/{run}";

/// The branch of the run.
const BRANCH: &str = "codeumbrella/run-1";

/// The ref of the default branch in the work copy.
const MASTER: &str = "refs/remotes/origin/master";

/// The ref of the run branch from GitHub in the work copy.
const TRACK: &str = "refs/remotes/origin/codeumbrella/run-1";

/// The source file that two sides change.
const CODE: &str = "code.txt";

/// A source file that no side changes.
const OTHER: &str = "other.txt";

/// A file of `.github` that each project of these tests can have.
const CI: &str = ".github/workflows/ci.yml";

/// A new file of `.github`.
const NEW: &str = ".github/workflows/new.yml";

/// The text of a file after the repair of the builder.
const REPAIRED: &str = "mine and theirs\n";

/// The file that a hook of the work copy makes in the base folder.
const HOOKED: &str = "hook-ran";

/// The hooks that a merge, its end or its removal can start.
const HOOKS: [&str; 5] = [
    "pre-merge-commit",
    "post-merge",
    "post-checkout",
    "post-index-change",
    "reference-transaction",
];

/// The start of each git command of the sheet in a test. It keeps the git
/// settings of the computer out.
const PLAIN: [&str; 3] = [
    "env",
    "GIT_CONFIG_GLOBAL=/dev/null",
    "GIT_CONFIG_SYSTEM=/dev/null",
];

/// The steps of the default sheet that run their commands.
const REAL: [&str; 2] = ["take_master", "no_locked_files"];

/// The steps that `World::path` shows.
const SHOWN: [&str; 4] = ["take_master", "fix_merge", "no_locked_files", "push"];

/// The path of a run with one repair of the builder.
const ONE_REPAIR: [&str; 5] = [
    "take_master bad",
    "fix_merge good",
    "take_master good",
    "no_locked_files good",
    "push good",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Runs `git` in a folder with no settings of the computer and no hook.
/// Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "core.hooksPath=/dev/null"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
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
    head(dir)
}

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

/// The parents of the commit `HEAD` in a folder.
fn parents(dir: &Path) -> Vec<String> {
    let line = git(dir, &["rev-list", "--parents", "-n", "1", "HEAD"]);
    line.split(' ').skip(1).map(str::to_owned).collect()
}

/// The commit of the open merge in a folder. Empty with no open merge.
fn open_merge(dir: &Path) -> String {
    let read = fs::read_to_string(dir.join(".git/MERGE_HEAD"));
    read.unwrap_or_default().trim().to_owned()
}

/// The error of a command step, with no text of its command.
fn error_of(text: &str) -> String {
    let end = text.find("\nThe command `").unwrap_or(text.len());
    text[..end].to_owned()
}

/// Closes or opens a path and all that it holds for a write.
fn set_closed(path: &Path, closed: bool) {
    if !path.exists() {
        return;
    }
    let mode = match (path.is_dir(), closed) {
        (true, true) => 0o555,
        (true, false) => 0o755,
        (false, true) => 0o444,
        (false, false) => 0o644,
    };
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            set_closed(&entry.unwrap().path(), closed);
        }
    }
}

/// Adds a filter for each file to a work copy. Its command makes the file
/// `mark`. The changed file `OTHER` makes `git diff` start that command.
fn add_filter(work: &Path, mark: &Path) {
    let clean = format!("touch '{}' && cat", mark.display());
    git(work, &["config", "filter.x.clean", &clean]);
    let info = work.join(".git/info");
    fs::create_dir_all(&info).unwrap();
    fs::write(info.join("attributes"), "* filter=x\n").unwrap();
    fs::write(work.join(OTHER), "changed\n").unwrap();
}

/// What the simulated builder does with an open merge in its first try.
#[derive(Clone, Copy, Default, PartialEq)]
enum First {
    /// It repairs the files and commits.
    #[default]
    Commits,
    /// It repairs the files. It adds nothing and does not commit.
    Edits,
    /// It repairs and adds the files. It does not commit.
    Stages,
}

/// What the builder of `fix_merge` finds at its start.
struct Seen {
    open: String,
    head: String,
    error: String,
    code: String,
    status: String,
}

/// A simulated worker. The step `build` commits a change of `CODE`. The step
/// `fix_merge` repairs an open merge with `.github` closed for a write. It
/// starts no merge.
#[derive(Default)]
struct Sim {
    first: First,
    /// The step `build` makes this path. It stops the merge with no conflict.
    block: Option<&'static str>,
    /// The step `fix_merge` adds a filter to the config of the work copy. The
    /// command of the filter makes this file.
    filter: Option<PathBuf>,
    built: Mutex<String>,
    seen: Mutex<Vec<Seen>>,
}

impl Sim {
    fn build(&self, work: &Path) {
        let made = commit(work, &[(CODE, "mine\n")]);
        *self.built.lock().unwrap() = made;
        if let Some(name) = self.block {
            if name.starts_with(".git/") {
                fs::create_dir_all(work.join(name)).unwrap();
            } else {
                fs::write(work.join(name), "in the way\n").unwrap();
            }
        }
    }

    /// Gives `true` for a good result.
    fn fix_merge(&self, work: &Path, error: String) -> bool {
        let open = open_merge(work);
        let is_open = !open.is_empty();
        let found = Seen {
            open,
            head: head(work),
            error,
            code: fs::read_to_string(work.join(CODE)).unwrap(),
            status: git(work, &["status", "--porcelain"]),
        };
        let mut seen = self.seen.lock().unwrap();
        seen.push(found);
        let first = seen.len() == 1;
        drop(seen);
        if is_open {
            let github = work.join(".github");
            set_closed(&github, true);
            self.repair(work, first);
            set_closed(&github, false);
            if let Some(mark) = &self.filter {
                add_filter(work, mark);
            }
            return true;
        }
        // With no open merge, the builder removes what the error names.
        let Some(name) = self.block else {
            return false;
        };
        let path = work.join(name);
        if path.is_dir() {
            fs::remove_dir(&path).ok();
        } else {
            fs::remove_file(&path).ok();
        }
        !path.exists()
    }

    fn repair(&self, work: &Path, first: bool) {
        let names = git(work, &["diff", "--name-only", "--diff-filter=U"]);
        for name in names.lines() {
            fs::write(work.join(name), REPAIRED).unwrap();
        }
        if first && self.first == First::Edits {
            return;
        }
        git(work, &["add", "--all"]);
        if first && self.first == First::Stages {
            return;
        }
        git(work, &["commit", "--quiet", "--no-edit"]);
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let work = job.dir.join("work");
        let mut ok = true;
        if job.step == "build" {
            self.build(&work);
        } else if job.step == "fix_merge" {
            let error = job.before.map(|o| error_of(&o.summary));
            ok = self.fix_merge(&work, error.unwrap_or_default());
        }
        Ok(Outcome {
            ok,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The default sheet for a run in `project`. The steps of `REAL` run their
/// commands there. Each other command step does nothing.
fn sheet(project: &Path) -> Graph {
    let path = root().join("graph.example.yaml");
    let mut graph = Graph::load(&path, &root().join("roles")).unwrap();
    let full = format!("{}/{RUN}", project.display());
    for (name, step) in &mut graph.steps {
        if REAL.contains(&name.as_str()) {
            for word in step.run.iter_mut().flatten() {
                *word = word.replace(RUN, &full);
            }
            for words in &mut step.run {
                let mut all = PLAIN.map(str::to_owned).to_vec();
                all.append(words);
                *words = all;
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A server copy, a project with that `origin`, and a run with a work copy.
/// The work copy has the hooks of `HOOKS`.
struct World {
    base: common::TempDir,
    server: PathBuf,
    work: PathBuf,
    graph: Graph,
    sim: Sim,
    run: Run,
}

impl World {
    /// The first commit has the file `CODE` and the files `more`.
    fn new(more: &[(&str, &str)]) -> Self {
        let base = common::temp_folder("open-merge");
        let server = base.join("server.git");
        let project = base.join("project");
        fs::create_dir_all(&server).unwrap();
        fs::create_dir_all(&project).unwrap();
        let branch = "--initial-branch=master";
        git(&server, &["init", "--quiet", "--bare", branch]);
        git(&project, &["init", "--quiet", branch]);
        let mut files = vec![(CODE, "base\n")];
        files.extend_from_slice(more);
        commit(&project, &files);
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
        let world = Self {
            base,
            server,
            work,
            graph,
            sim: Sim::default(),
            run,
        };
        world.add_hooks();
        world
    }

    fn add_hooks(&self) {
        let mark = self.base.join(HOOKED);
        let body = format!("#!/bin/sh\ntouch '{}'\n", mark.display());
        let folder = self.work.join(".git/hooks");
        fs::create_dir_all(&folder).unwrap();
        for name in HOOKS {
            let path = folder.join(name);
            fs::write(&path, &body).unwrap();
            let open = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&path, open).unwrap();
        }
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

    /// Does the run to the tests question, answers yes, and goes on.
    fn go(&mut self) {
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
        let at = self.run.state.at.as_deref();
        assert_eq!(at, Some("look_at_tests"), "{}", self.note());
        self.run.answer(true, "").unwrap();
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
        let hooked = self.base.join(HOOKED).exists();
        assert!(!hooked, "a hook of the work copy ran");
    }

    fn note(&self) -> &str {
        &self.run.state.note
    }

    /// The commit of the step `build`.
    fn built(&self) -> String {
        self.sim.built.lock().unwrap().clone()
    }

    /// The text of a file in the work copy.
    fn text(&self, name: &str) -> String {
        let read = fs::read_to_string(self.work.join(name));
        read.unwrap_or_else(|e| panic!("cannot read {name}: {e}"))
    }

    /// The steps of `SHOWN` in the log, each with `good` or `bad`.
    fn path(&self) -> Vec<String> {
        let log = fs::read_to_string(self.run.dir.join("log.jsonl")).unwrap();
        let mut found = Vec::new();
        for line in log.lines() {
            let value: Value = serde_json::from_str(line).unwrap();
            let step = value["step"].as_str().unwrap();
            if SHOWN.contains(&step) {
                let good = value["ok"].as_bool().unwrap();
                let word = if good { "good" } else { "bad" };
                found.push(format!("{step} {word}"));
            }
        }
        found
    }

    /// Checks that the run is at the PR question with nothing open. The
    /// folder `.github` is the one of the default branch.
    fn is_at_approval(&self) {
        let state = &self.run.state;
        assert_eq!(state.status, Status::Waiting, "{}", self.note());
        assert_eq!(state.at.as_deref(), Some("approval"), "{}", self.note());
        assert_eq!(open_merge(&self.work), "");
        assert_eq!(git(&self.work, &["status", "--porcelain"]), "");
        let words = ["diff", "--name-only", MASTER, "HEAD", "--", ".github"];
        assert_eq!(git(&self.work, &words), "");
    }

    /// Checks that the run stopped at the first try of `take_master`, with
    /// no builder and no open merge.
    fn stopped_at_the_first_try(&self) {
        let state = &self.run.state;
        let note = self.note();
        assert_eq!(state.status, Status::Stopped, "{note}");
        assert_eq!(state.at.as_deref(), Some("take_master"), "{note}");
        let start = note.starts_with("Step take_master: Error:");
        assert!(start, "{note}");
        assert_eq!(self.path(), ["take_master bad"], "{note}");
        let builders = self.sim.seen.lock().unwrap().len();
        assert_eq!(builders, 0, "a builder started");
        assert_eq!(open_merge(&self.work), "", "a merge stays open");
    }
}

/// The default branch changes the source file and two files of `.github`.
/// The builder repairs only the source file.
#[test]
fn a_conflict_in_a_source_file_keeps_the_merge_open_with_the_github_files() {
    let mut w = World::new(&[(CI, "base\n")]);
    let files = [(CODE, "theirs\n"), (CI, "theirs\n"), (NEW, "new\n")];
    let tip = w.push("master", &files);
    w.go();
    assert_eq!(w.path(), ONE_REPAIR, "{}", w.note());
    w.is_at_approval();
    let seen = w.sim.seen.lock().unwrap();
    assert_eq!(seen[0].open, tip, "not the open merge of master");
    assert_eq!(seen[0].head, w.built());
    let error = &seen[0].error;
    assert!(error.contains(MASTER), "{error}");
    assert!(error.contains(CODE), "{error}");
    // Git merged this file, so the builder has no work in it.
    assert!(!error.contains(CI), "{error}");
    assert_eq!(parents(&w.work), [w.built(), tip]);
    assert_eq!(w.text(CODE), REPAIRED);
    assert_eq!(w.text(CI), "theirs\n");
    assert_eq!(w.text(NEW), "new\n");
}

/// The first merge is good. The merge of the run branch from GitHub stops.
#[test]
fn a_conflict_with_the_run_branch_from_github_keeps_that_merge_open() {
    let mut w = World::new(&[(CI, "base\n")]);
    let other = w.push(BRANCH, &[(CODE, "branch\n")]);
    let tip = w.push("master", &[(CI, "theirs\n"), (NEW, "new\n")]);
    w.go();
    assert_eq!(w.path(), ONE_REPAIR, "{}", w.note());
    w.is_at_approval();
    let seen = w.sim.seen.lock().unwrap();
    assert_eq!(seen[0].open, other, "not the open merge of the run branch");
    let error = &seen[0].error;
    assert!(error.contains(TRACK), "{error}");
    assert!(error.contains(CODE), "{error}");
    // The merge of the default branch is a commit of the branch.
    let merged = seen[0].head.clone();
    assert_eq!(parents(&w.work), [merged, other]);
    let words = ["merge-base", "--is-ancestor", &tip, &seen[0].head];
    git(&w.work, &words);
    assert_eq!(w.text(CI), "theirs\n");
}

#[test]
fn a_conflict_in_each_of_the_two_merges_gets_two_repairs() {
    let mut w = World::new(&[]);
    let other = w.push(BRANCH, &[(CODE, "branch\n")]);
    let tip = w.push("master", &[(CODE, "theirs\n")]);
    w.go();
    let path = [
        "take_master bad",
        "fix_merge good",
        "take_master bad",
        "fix_merge good",
        "take_master good",
        "no_locked_files good",
        "push good",
    ];
    assert_eq!(w.path(), path, "{}", w.note());
    w.is_at_approval();
    let seen = w.sim.seen.lock().unwrap();
    assert_eq!(seen[0].open, tip);
    assert_eq!(seen[1].open, other);
}

/// Checks that the error of a locked file tells the person what to do. The
/// person merges by hand in the work copy and takes the file of the default
/// branch. If not, `no_locked_files` stops the run again.
fn tells_the_next_step(error: &str) {
    let from = format!("from {MASTER}");
    let words = [
        "by hand",
        "runs/run-1/work",
        "codeumbrella resume run-1",
        from.as_str(),
    ];
    for word in words {
        assert!(error.contains(word), "no `{word}`: {error}");
    }
}

/// Each file is new on the two sides. The source file has a conflict too,
/// and the file of the locked folder decides.
#[test]
fn a_conflict_in_a_locked_folder_stops_the_run_at_the_first_try() {
    let names = [
        CI,
        ".GitHub/ci.yml",
        ".Claude/settings.json",
        ".codeumbrella/graph.yaml",
    ];
    for name in names {
        let mut w = World::new(&[]);
        commit(&w.work, &[(name, "mine\n")]);
        w.push("master", &[(name, "theirs\n"), (CODE, "theirs\n")]);
        w.go();
        w.stopped_at_the_first_try();
        let error = error_of(w.note());
        assert!(error.contains(name), "{name}: {error}");
        assert!(error.contains(MASTER), "{name}: {error}");
        let cause = error.contains("no worker can write");
        assert!(cause, "{name}: {error}");
        tells_the_next_step(&error);
        // The branch has the commit from before the merge.
        assert_eq!(head(&w.work), w.built(), "{name}");
        let status = git(&w.work, &["status", "--porcelain"]);
        assert_eq!(status, "", "{name}");
        assert_eq!(w.text(name), "mine\n", "{name}");
        assert_eq!(w.text(CODE), "mine\n", "{name}");
    }
}

#[test]
fn the_error_names_each_locked_file_with_a_conflict() {
    let names = [CI, NEW, ".claude/settings.json"];
    let mut w = World::new(&[]);
    commit(&w.work, &names.map(|n| (n, "mine\n")));
    w.push("master", &names.map(|n| (n, "theirs\n")));
    w.go();
    w.stopped_at_the_first_try();
    let error = error_of(w.note());
    for name in names {
        assert!(error.contains(name), "{name}: {error}");
        assert_eq!(w.text(name), "mine\n", "{name}");
    }
    assert_eq!(head(&w.work), w.built());
}

/// The merge of the default branch is good and stays in the branch. Only the
/// second merge goes away.
#[test]
fn a_locked_conflict_with_the_run_branch_stops_the_run_at_the_first_try() {
    let mut w = World::new(&[(CI, "base\n")]);
    w.push(BRANCH, &[(CI, "branch\n")]);
    let tip = w.push("master", &[(CI, "theirs\n")]);
    w.go();
    w.stopped_at_the_first_try();
    let error = error_of(w.note());
    assert!(error.contains(CI), "{error}");
    assert!(error.contains(TRACK), "{error}");
    tells_the_next_step(&error);
    assert_eq!(parents(&w.work), [w.built(), tip]);
    assert_eq!(git(&w.work, &["status", "--porcelain"]), "");
    assert_eq!(w.text(CI), "theirs\n");
}

/// Git writes these names in quotation marks in a usual list of files. The
/// second text of a row is the part of the name that the error must show.
#[test]
fn a_locked_file_name_that_git_quotes_stops_the_run_at_the_first_try() {
    let rows = [
        (".github/é.yml", ".github/é.yml"),
        (".github/a\"b.yml", "b.yml"),
    ];
    for (name, shown) in rows {
        let mut w = World::new(&[]);
        commit(&w.work, &[(name, "mine\n")]);
        w.push("master", &[(name, "theirs\n")]);
        w.go();
        w.stopped_at_the_first_try();
        let error = error_of(w.note());
        assert!(error.contains(shown), "{name}: {error}");
        assert_eq!(head(&w.work), w.built(), "{name}");
        assert_eq!(w.text(name), "mine\n", "{name}");
    }
}

/// `no_locked_files` looks only at the three folders at the top of the
/// project. So does this check.
#[test]
fn a_conflict_in_a_file_that_is_not_locked_goes_to_the_builder() {
    let names = [".github.md", "docs/.github/a.md"];
    let mut w = World::new(&[]);
    commit(&w.work, &names.map(|n| (n, "mine\n")));
    w.push("master", &names.map(|n| (n, "theirs\n")));
    w.go();
    assert_eq!(w.path(), ONE_REPAIR, "{}", w.note());
    w.is_at_approval();
    let seen = w.sim.seen.lock().unwrap();
    for name in names {
        let error = &seen[0].error;
        assert!(error.contains(name), "{name}: {error}");
        assert_eq!(w.text(name), REPAIRED, "{name}");
    }
}

/// An untracked file stops the merge before its start. A folder with the
/// name `MERGE_MSG` stops it after git merged each file.
#[test]
fn a_merge_error_with_no_conflict_keeps_no_open_merge() {
    let blocks = [("new.txt", "?? new.txt"), (".git/MERGE_MSG", "")];
    for (block, status) in blocks {
        let mut w = World::new(&[]);
        w.sim.block = Some(block);
        let tip = w.push("master", &[("new.txt", "theirs\n")]);
        w.go();
        assert_eq!(w.path(), ONE_REPAIR, "{block}: {}", w.note());
        w.is_at_approval();
        let seen = w.sim.seen.lock().unwrap();
        assert_eq!(seen[0].open, "", "{block}: a merge stays open");
        assert_eq!(seen[0].head, w.built(), "{block}");
        assert_eq!(seen[0].status, status, "{block}");
        let error = &seen[0].error;
        assert!(error.contains(MASTER), "{block}: {error}");
        assert_eq!(parents(&w.work), [w.built(), tip], "{block}");
        assert_eq!(w.text("new.txt"), "theirs\n", "{block}");
    }
}

/// The builder gives a good result with no commit. The step then finds the
/// open merge at its start, and the builder gets it again.
#[test]
fn an_open_merge_at_the_start_keeps_the_work_of_the_builder() {
    let tries = [
        (First::Edits, "UU code.txt"),
        (First::Stages, "M  code.txt"),
    ];
    for (first, status) in tries {
        let mut w = World::new(&[]);
        w.sim.first = first;
        let tip = w.push("master", &[(CODE, "theirs\n")]);
        w.go();
        let path = [
            "take_master bad",
            "fix_merge good",
            "take_master bad",
            "fix_merge good",
            "take_master good",
            "no_locked_files good",
            "push good",
        ];
        assert_eq!(w.path(), path, "{status}: {}", w.note());
        w.is_at_approval();
        let seen = w.sim.seen.lock().unwrap();
        assert_eq!(seen[1].open, tip, "{status}: not the same merge");
        assert_eq!(seen[1].head, w.built(), "{status}");
        assert_eq!(seen[1].code, REPAIRED, "{status}: the work is gone");
        assert_eq!(seen[1].status, status);
        let error = &seen[1].error;
        assert!(error.contains(&tip), "{status}: {error}");
        if first == First::Edits {
            assert!(error.contains(CODE), "{status}: {error}");
        }
        assert_eq!(parents(&w.work), [w.built(), tip], "{status}");
    }
}

/// The step has no sandbox. So the config check comes before each git command
/// that can start a filter, also with an open merge.
#[test]
fn an_open_merge_with_a_refused_config_stops_the_run_and_starts_no_filter() {
    let mut w = World::new(&[(OTHER, "base\n")]);
    let mark = w.base.join("filter-ran");
    w.sim.first = First::Edits;
    w.sim.filter = Some(mark.clone());
    let tip = w.push("master", &[(CODE, "theirs\n")]);
    w.go();
    assert!(!mark.exists(), "the filter ran");
    // The exit status 1 starts a second builder. The exit status 2 does not.
    let path = ["take_master bad", "fix_merge good", "take_master bad"];
    assert_eq!(w.path(), path, "{}", w.note());
    let state = &w.run.state;
    assert_eq!(state.status, Status::Stopped, "{}", w.note());
    assert_eq!(state.at.as_deref(), Some("take_master"));
    let error = error_of(w.note());
    assert!(error.starts_with("Step take_master: Error:"), "{error}");
    assert!(error.contains("filter.x.clean"), "{error}");
    assert_eq!(open_merge(&w.work), tip, "the merge is gone");
    assert_eq!(head(&w.work), w.built());
    assert_eq!(w.text(CODE), REPAIRED, "the work is gone");
    // The filter is not a dead one: `git diff` starts it.
    git(&w.work, &["diff", "--name-only"]);
    assert!(mark.exists(), "the filter of this test does not work");
}

#[test]
fn a_merge_with_no_conflict_works_as_before() {
    let mut w = World::new(&[(CI, "base\n")]);
    let files = [(CI, "theirs\n"), (NEW, "new\n"), ("a.txt", "a\n")];
    let tip = w.push("master", &files);
    w.go();
    let path = ["take_master good", "no_locked_files good", "push good"];
    assert_eq!(w.path(), path, "{}", w.note());
    w.is_at_approval();
    assert_eq!(parents(&w.work), [w.built(), tip]);
    assert_eq!(w.text(CODE), "mine\n");
    assert_eq!(w.text(CI), "theirs\n");
}

/// The wall: a commit of the run branch on GitHub changes `.github`. An open
/// merge that the builder commits does not go around it.
#[test]
fn a_github_change_of_the_run_branch_stops_at_no_locked_files() {
    let clean: &[(&str, &str)] = &[(CI, "branch\n")];
    let both: &[(&str, &str)] = &[(CI, "branch\n"), (CODE, "branch\n")];
    let merged = ["take_master good", "no_locked_files bad"];
    let repaired = [
        "take_master bad",
        "fix_merge good",
        "take_master good",
        "no_locked_files bad",
    ];
    let rows = [(clean, &merged[..]), (both, &repaired[..])];
    for (files, path) in rows {
        let mut w = World::new(&[(CI, "base\n")]);
        w.push(BRANCH, files);
        w.go();
        assert_eq!(w.path(), path, "{}", w.note());
        let state = &w.run.state;
        assert_eq!(state.status, Status::Stopped, "{}", w.note());
        assert_eq!(state.at.as_deref(), Some("no_locked_files"));
        assert_eq!(w.text(CI), "branch\n");
    }
}

/// Makes one command of `take_master` give an error.
fn break_step(w: &World, kind: &str) {
    match kind {
        "no server" => {
            fs::rename(&w.server, w.base.join("gone")).unwrap();
        }
        "no default branch" => {
            let words = ["symbolic-ref", "HEAD", "refs/heads/none"];
            git(&w.server, &words);
        }
        "a config name" => {
            git(&w.work, &["config", "filter.x.smudge", "cat"]);
        }
        "a locked ref" => {
            let folder = w.work.join(".git/refs/remotes/origin");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("master.lock"), "").unwrap();
        }
        _ => panic!("no such kind: {kind}"),
    }
}

/// Git gives the exit status 1 for some of these errors. No builder can
/// repair them, so the run stops.
#[test]
fn an_error_of_a_different_command_stops_the_run_at_the_first_try() {
    let kinds = [
        "no server",
        "no default branch",
        "a config name",
        "a locked ref",
    ];
    for kind in kinds {
        let mut w = World::new(&[]);
        w.push("master", &[("new.txt", "theirs\n")]);
        break_step(&w, kind);
        w.go();
        let note = w.note();
        let at = w.run.state.at.as_deref();
        assert_eq!(at, Some("take_master"), "{kind}: {note}");
        w.stopped_at_the_first_try();
        assert_eq!(head(&w.work), w.built(), "{kind}");
        assert!(!w.work.join("new.txt").exists(), "{kind}: a merge");
    }
}
