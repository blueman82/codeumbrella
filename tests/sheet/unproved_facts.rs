//! Tests of facts that no step examined. A git call with no sandbox starts
//! no fetch. A refused summary is not a proof. A limit must have a test
//! command. The tests run commands of the default sheet. No network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::{env, fs};

/// The run folder from the project folder.
const RUN: &str = ".codeumbrella/runs/run-1";

/// The branch of the run.
const BRANCH: &str = "codeumbrella/run-1";

/// The step that reads a proof of a builder.
const LOOK: &str = "look_for_outdated_test";

/// The paper test of the run.
const TEST: &str = "tests/a.rs";

/// The start of the output for an accepted proof.
const PROOF: &str = "Merged commit: ";

/// The file that a command in a task text makes. No step runs a task text.
const RAN: &str = "limit-task-ran";

/// The count of characters of a note that `codeumbrella status` shows.
const NOTE_CHARS: usize = 300;

/// A simulated `git`. It writes `GIT_ALLOW_PROTOCOL` and its words as one
/// line into `git.txt` of its folder. Then it starts the actual `git`.
const GIT: &str = r#"#!/bin/sh
echo "protocol=${GIT_ALLOW_PROTOCOL-} $*" >> "${0%/*}/git.txt"
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Writes a file and makes its folder.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Runs the actual `git` with no settings of the computer. Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Makes a commit with one new file in a git folder. Gives the commit.
fn commit(dir: &Path, name: &str) -> String {
    put(&dir.join(name), "text\n");
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "--quiet", "-m", name]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A project with a run and the simulated `git` in `bin`. The work copy is
/// on the branch of the run. The clean copy is a clone of its first commit.
fn project() -> common::TempDir {
    let dir = common::temp_folder("facts");
    let tool = dir.join("bin/git");
    put(&tool, GIT);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&tool, mode).unwrap();
    let run = dir.join(RUN);
    let work = run.join("work");
    put(&work.join("AGENTS.md"), "a rule\n");
    put(&work.join("docs/rules/a.md"), "a rule\n");
    git(&work, &["init", "--quiet", "--initial-branch=master"]);
    commit(&work, "first.txt");
    git(&run, &["clone", "--quiet", "work", "clean"]);
    git(&work, &["checkout", "--quiet", "-b", BRANCH]);
    let papers = run.join("papers");
    put(&papers.join("spec/spec.md"), "the spec\n");
    put(&papers.join("tests/README.md"), "how\n");
    put(&papers.join("tests").join(TEST), "one\n");
    dir
}

/// The commands of a step, as the supervisor starts them with no line `ste`.
/// For a person step, these are the commands of `skip_if`.
fn commands(name: &str) -> Vec<Vec<String>> {
    let graph = common::default_sheet();
    let step = graph.step(name).unwrap();
    let mut found = Vec::new();
    for words in step.run.iter().chain(&step.skip_if) {
        let words = words.iter().filter(|w| w.as_str() != "{ste}");
        found.push(words.map(|w| w.replace("{run}", "run-1")).collect());
    }
    found
}

/// Runs one command in the project, with the folder `bin` first on `PATH`.
fn start(dir: &Path, words: &[String]) -> Output {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new("env");
    command.arg(format!("PATH={}:{path}", bin.display()));
    command.args(words).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.env_remove("GIT_ALLOW_PROTOCOL");
    command.output().unwrap()
}

/// Runs each command of a step. Each one must be good. Gives the summary,
/// as the supervisor makes it: the trimmed output of the last command.
fn step(dir: &Path, name: &str) -> String {
    let mut summary = String::new();
    for words in commands(name) {
        let out = start(dir, &words);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {error}");
        let text = String::from_utf8_lossy(&out.stdout);
        text.trim().clone_into(&mut summary);
    }
    summary
}

/// One line of a run log, with the layout of the log.
fn entry(name: &str, ok: bool, summary: &str) -> String {
    let line = json!({
        "ok": ok,
        "seconds": 1,
        "step": name,
        "summary": summary,
        "time": "2026-12-25T10:00:00Z"
    });
    line.to_string()
}

/// Writes the log of the run.
fn write_log(dir: &Path, log: &[String]) {
    let text = log.join("\n") + "\n";
    fs::write(dir.join(RUN).join("log.jsonl"), text).unwrap();
}

/// Adds the lines of a good plan and a good attack, and writes the log.
fn plan_again(dir: &Path, log: &mut Vec<String>) {
    log.push(entry("plan", true, "planned"));
    log.push(entry("attack_plan", true, "looked"));
    log.push(entry("check_attack", true, "looked"));
    log.push(entry("fresh_attack", true, "looked"));
    write_log(dir, log);
}

// ---------------------------------------------------------------------
// The git calls in the work copy
// ---------------------------------------------------------------------

/// Checks the calls of the simulated `git` since the last check. The step
/// used each command of `wanted`, and no call can start a fetch.
fn no_fetch(dir: &Path, wanted: &[&str]) {
    let file = dir.join("bin/git.txt");
    let calls = fs::read_to_string(&file).expect("no git call");
    fs::remove_file(&file).unwrap();
    for word in wanted {
        let has = |line: &str| line.split(' ').any(|w| w == *word);
        assert!(calls.lines().any(has), "no {word}: {calls}");
    }
    for call in calls.lines() {
        assert!(call.starts_with("protocol=none "), "{call}");
    }
}

#[test]
fn no_git_call_of_mark_can_start_a_fetch() {
    let dir = project();
    step(&dir, "mark");
    no_fetch(&dir, &["rev-parse", "update-ref"]);
    // With a commit that no check saw, the step makes a list and a bundle.
    commit(&dir.join(RUN).join("work"), "built.txt");
    step(&dir, "mark");
    no_fetch(&dir, &["rev-list", "diff", "bundle", "update-ref"]);
}

#[test]
fn no_git_call_of_skip_if_can_start_a_fetch() {
    let dir = project();
    step(&dir, "mark");
    no_fetch(&dir, &[]);
    put(&dir.join(RUN).join("papers/tests").join(TEST), "two\n");
    let mut log = vec![entry("build", false, "Bad test: tests/a.rs")];
    plan_again(&dir, &mut log);
    let said = step(&dir, "look_at_tests");
    assert!(said.starts_with("No tests question."), "{said}");
    no_fetch(&dir, &["rev-list"]);
}

#[test]
fn no_git_call_of_work_was_done_can_start_a_fetch() {
    let dir = project();
    let run = dir.join(RUN);
    let work = run.join("work");
    step(&dir, "mark");
    no_fetch(&dir, &[]);
    commit(&work, "built.txt");
    step(&dir, "work_was_done");
    no_fetch(&dir, &["rev-list", "bundle", "diff"]);
    // With no new commit and no bundle, the step looks at the base.
    git(&work, &["update-ref", "refs/codeumbrella/before", "HEAD"]);
    fs::remove_file(run.join("new-work.bundle")).unwrap();
    let said = step(&dir, "work_was_done");
    assert_eq!(said, "The change is only in the paper tests.");
    no_fetch(&dir, &["rev-list", "merge-base", "bundle", "diff"]);
}

#[test]
fn no_git_call_of_size_check_can_start_a_fetch() {
    let dir = project();
    commit(&dir.join(RUN).join("work"), "docs/rules/b.md");
    let said = step(&dir, "size_check");
    assert!(said.contains("docs/rules/b.md: 1 lines"), "{said}");
    no_fetch(&dir, &["rev-parse", "diff", "ls-tree", "cat-file"]);
}

// ---------------------------------------------------------------------
// A refused summary that looks as an accepted proof
// ---------------------------------------------------------------------

/// The line of a builder that gives the proof for one test.
fn proof(file: &str) -> String {
    format!("Outdated test: {file} | one_try | code.txt:1 | an error")
}

/// Runs the step `LOOK` for the last line of the log. Adds its line to the
/// log, as the supervisor does. Gives its summary.
fn look(dir: &Path, log: &mut Vec<String>) -> String {
    write_log(dir, log);
    let said = step(dir, LOOK);
    log.push(entry(LOOK, true, &said));
    said
}

/// The supervisor removes white space at the start of an output. So a
/// summary with white space first must not become a proof.
#[test]
fn a_refused_summary_gives_no_fact_at_the_tests_question() {
    for name in ["build", "repair"] {
        for space in ["", "\n \t", "\u{a0}"] {
            let dir = project();
            let text = format!("{PROOF}1234567\nI looked at it.");
            let summary = format!("{space}{text}");
            let mut log = vec![entry(name, false, &summary)];
            let said = look(&dir, &mut log);
            // The planner gets the full summary, but not as a proof.
            assert!(said.contains(&text), "{name}: {said}");
            assert!(!said.starts_with(PROOF), "{name}: {said}");
            plan_again(&dir, &mut log);
            let shown = step(&dir, "ste_check_plan");
            let want = "looked\ncheck_attack (good): looked\nfresh_attack (good): looked";
            assert_eq!(shown, want, "{name} {space:?}");
        }
    }
}

#[test]
fn skip_if_does_not_count_a_refused_summary_as_a_proof() {
    let dir = project();
    step(&dir, "mark");
    put(&dir.join(RUN).join("papers/tests").join(TEST), "two\n");
    let summary = format!("{PROOF}1234567\nBad test: tests/a.rs");
    let mut log = vec![entry("build", false, &summary)];
    look(&dir, &mut log);
    plan_again(&dir, &mut log);
    let said = step(&dir, "look_at_tests");
    let want = "No tests question. Changed paper tests: tests/a.rs";
    assert_eq!(said, want);
}

#[test]
fn a_refused_summary_does_not_count_as_an_earlier_proof() {
    let dir = project();
    let run = dir.join(RUN);
    let tip = git(&run.join("work"), &["rev-parse", "HEAD"]);
    put(&run.join("default-commit.txt"), &format!("{tip}\n"));
    // The first line names no paper test, so the step refuses the proof.
    let (none, good) = (proof("tests/none.rs"), proof(TEST));
    let summary = format!("{PROOF}{tip}\n{none}\n{good}");
    let mut log = vec![entry("repair", false, &summary)];
    look(&dir, &mut log);
    // Then the first accepted proof for the same test goes to the plan.
    log.push(entry("build", false, &good));
    let said = look(&dir, &mut log);
    assert_eq!(said, format!("{PROOF}{tip}\n{good}"));
    // An accepted proof counts, so the same test then stops the run.
    log.push(entry("build", false, &good));
    write_log(&dir, &log);
    let out = start(&dir, &commands(LOOK)[0]);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
}

// ---------------------------------------------------------------------
// A limit with no test command
// ---------------------------------------------------------------------

/// A simulated worker. It gives good results and keeps the step names.
#[derive(Default)]
struct Sim {
    calls: Mutex<Vec<String>>,
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The default sheet. The step `copy` runs its commands for the project
/// `dir`. Each other command step does nothing.
fn copy_sheet(dir: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let project = dir.display().to_string();
    let factory = format!("{project}/.codeumbrella");
    for (name, step) in &mut graph.steps {
        if name == "copy" {
            for word in step.run.iter_mut().flatten() {
                if word == "." {
                    word.clone_from(&project);
                } else {
                    *word = word.replace(".codeumbrella", &factory);
                }
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A new run with this task in a git project.
fn new_run(task: &str) -> (Run, Graph, common::TempDir) {
    let dir = common::temp_folder("limit");
    git(&dir, &["init", "--quiet"]);
    commit(&dir, "first.txt");
    let graph = copy_sheet(&dir);
    let run = Run::start(dir.join(RUN), task, &graph).unwrap();
    (run, graph, dir)
}

#[test]
fn a_limit_with_no_test_command_stops_the_run_before_the_first_worker() {
    let command = format!("a task\nLimit check: $(touch {RAN}) `touch {RAN}`");
    let tasks = [
        "a task\nLimit check: true",
        "Limit check: true\na task",
        // The words are not at the start of a line.
        "a task\nLimit check: true\nSee Test command: true",
        "a task\n Test command: true\nLimit check: true",
        command.as_str(),
    ];
    let roles = root().join("roles");
    for task in tasks {
        let (mut run, graph, _dir) = new_run(task);
        let sim = Sim::default();
        // The second time is as a `resume`. The person gets the same note.
        for _ in 0..2 {
            run.go(&graph, &roles, &sim).unwrap();
            let note = &run.state.note;
            assert_eq!(run.state.status, Status::Stopped, "{task}: {note}");
            assert_eq!(run.state.at.as_deref(), Some("copy"), "{task}: {note}");
            let shown: String = note.chars().take(NOTE_CHARS).collect();
            for word in ["`Limit check:`", "`Test command:", "new run"] {
                assert!(shown.contains(word), "{task}: no {word}: {note}");
            }
        }
        // Only the inspector looked at the two stops.
        let calls = sim.calls.lock().unwrap().clone();
        assert_eq!(calls, ["inspect", "inspect"], "{task}");
        assert!(!root().join(RAN).exists(), "a part of the task ran");
    }
}

/// This test is good before the code. It keeps the path of today.
#[test]
fn each_other_task_goes_on_to_the_tests_question() {
    let tasks = [
        "a task",
        "a task\nTest command: true",
        "a task\nTest command: true\nLimit check: true",
        "Limit check: true\nTest command: true",
        "a task\nSee Limit check: true",
    ];
    let roles = root().join("roles");
    for task in tasks {
        let (mut run, graph, _dir) = new_run(task);
        run.go(&graph, &roles, &Sim::default()).unwrap();
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Waiting, "{task}: {note}");
        let at = run.state.at.as_deref();
        assert_eq!(at, Some("look_at_tests"), "{task}: {note}");
        assert!(run.dir.join("work/first.txt").is_file(), "{task}");
        let lessons = run.dir.join("lessons.before.md");
        assert!(lessons.is_file(), "{task}: no {}", lessons.display());
    }
}
