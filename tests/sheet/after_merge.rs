//! Tests of the default sheet after a merge of the default branch. The next
//! attack uses the new default commit. The step `check_limit` runs the line
//! `Limit check:` of the task. The tests use actual git folders and a
//! simulated worker. No network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// The run folder, as the sheet names it.
const RUN: &str = ".codeumbrella/runs/{run}";

/// The version script, as the sheet names it.
const SCRIPT: &str = ".codeumbrella/set-version";

/// The branch of the run.
const BRANCH: &str = "codeumbrella/run-1";

/// The step that stops a run for a limit that a builder cannot keep.
const STOP: &str = "look_for_outdated_test";

/// The file with the counted lines.
const CODE: &str = "code.txt";

/// The file with the limit of the project.
const PROJECT_LIMIT: &str = "limit.txt";

/// The limit of the task.
const LIMIT: usize = 2000;

/// A count of lines above the limit of the task. It is not above the new
/// limit of the project.
const TOO_MANY: usize = 2093;

/// A task with no line `Limit check:` at the start of a line.
const PLAIN: &str = "a task\nTest command: true\nSee Limit check: false";

/// The start of a task with a limit.
const LIMITED: &str = "a task\nTest command: true\nLimit check:";

/// The command of the limit. It prints the two limits and the count.
const COUNT: &str = r#"n=$(grep -c . code.txt); p=$(cat limit.txt); echo "task 2000, project $p, count $n"; test "$n" -le 2000"#;

/// The output of `COUNT` after the merge, with too many lines.
const NUMBERS: &str = "task 2000, project 2100, count 2093";

/// The line of a builder that cannot keep the limit.
const CANNOT: &str = "Limit check: I cannot make it smaller.";

/// The output of the version script of the project.
const VERSION: &str = "the version is set";

/// The start of each command of the sheet in a test. It keeps the git
/// settings of the computer out.
const NO_SETTINGS: [&str; 3] = [
    "env",
    "GIT_CONFIG_GLOBAL=/dev/null",
    "GIT_CONFIG_SYSTEM=/dev/null",
];

/// The steps of the default sheet that run their commands.
const REAL: [&str; 6] = [
    "mark",
    "copy_tests",
    "work_was_done",
    "take_master",
    "set_version",
    STOP,
];

/// The steps that `World::path` shows.
const SHOWN: [&str; 8] = [
    "build",
    "take_master",
    "set_version",
    "check_limit",
    "repair",
    "check",
    "run_tests",
    "plan",
];

/// The path of today between the two questions.
const TODAY: [&str; 26] = [
    "mark",
    "copy_tests",
    "build",
    "look_for_no",
    "simplify",
    "work_was_done",
    "take_master",
    "learn",
    "look_for_stops",
    "set_version",
    "write_pr",
    "size_check",
    "ste_check",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
    "check",
    "check_tests",
    "run_tests",
    "no_locked_files",
    "push",
    "follow_up",
    "check_follow_ups",
    "find_pr",
    "show_github_checks",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A task with the limit command `command`.
fn limited(command: &str) -> String {
    format!("{LIMITED} {command}")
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

/// Makes a commit with one file in a git folder. Gives the commit.
fn commit(dir: &Path, name: &str, text: &str) -> String {
    fs::write(dir.join(name), text).unwrap();
    git(dir, &["add", "--all"]);
    git(dir, &["commit", "--quiet", "-m", name]);
    git(dir, &["rev-parse", "HEAD"])
}

/// The commit that the attacker uses, by rule 5 of its rules page.
fn base(dir: &Path) -> String {
    let work = dir.join("work");
    let read = |name: &str| {
        let text = fs::read_to_string(dir.join(name)).ok()?;
        Some(text.trim().to_owned())
    };
    let Some(first) = read("first-yes.txt") else {
        return git(&work, &["rev-parse", "HEAD"]);
    };
    let Some(tip) = read("default-commit.txt") else {
        return first;
    };
    let words = ["merge-base", "--is-ancestor", &tip, &first];
    if git_out(&work, &words).0 {
        return first;
    }
    tip
}

/// Runs the limit command of the task in the work copy. Gives its output
/// and its exit code.
fn run_limit(job: &Job) -> Option<(String, i64)> {
    let mut lines = job.task.lines();
    let text = lines.find_map(|l| l.strip_prefix("Limit check:"))?;
    let mut command = Command::new("sh");
    command.args(["-c", text]).current_dir(job.dir.join("work"));
    let out = command.output().unwrap();
    let output = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Some((output, i64::from(out.status.code().unwrap())))
}

/// A marked command of the `trace` of a checker.
fn shell(command: &str, code: i64) -> Shell {
    Shell {
        command: format!(": test_command; {command}"),
        exit: Some(code),
        hidden: None,
    }
}

/// A simulated worker.
#[derive(Default)]
struct Sim {
    /// The count of code lines that the first build commits.
    lines: usize,
    /// `repair` makes the code as short as the limit.
    cuts: bool,
    /// The builder step that says that it cannot keep the limit.
    cannot: Option<&'static str>,
    /// The first `check_tests` and the first `repair` name a bad test.
    bad_test: bool,
    calls: Mutex<Vec<String>>,
    /// The commit of each attack.
    bases: Mutex<Vec<String>>,
}

impl Sim {
    fn count(&self, step: &str) -> usize {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.as_str() == step).count()
    }
}

/// Writes the papers of the planner.
fn plan(papers: &Path) {
    let files = [
        ("spec/spec.md", "the spec\n"),
        ("tests/tests/a.rs", "a test\n"),
        ("pr/body.md", "body\n"),
    ];
    for (name, text) in files {
        let path = papers.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Worker for Sim {
    /// The two checker steps have the marked commands in their `trace`. The
    /// worker says that all is good. The exit code tells the actual result.
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let result = self.run(job);
        if !["check_limit", "check_tests"].contains(&job.step) {
            return (result, Numbers::default());
        }
        let Some((output, code)) = run_limit(job) else {
            return (result, Numbers::default());
        };
        let mut shells = vec![shell("sh limit.sh", code)];
        if job.step == "check_tests" {
            shells.push(shell("true", 0));
        }
        let numbers = Numbers {
            shells: Some(shells),
            ..Numbers::default()
        };
        let result = result.map(|o| Outcome {
            ok: o.ok,
            summary: format!("{}\n{output}", o.summary),
        });
        (result, numbers)
    }

    fn run(&self, job: &Job) -> Result<Outcome> {
        self.calls.lock().unwrap().push(job.step.to_owned());
        let first = self.count(job.step) == 1;
        let papers = job.dir.join("papers");
        let work = job.dir.join("work");
        match job.step {
            "plan" if first => plan(&papers),
            "build" | "fix_merge" if first => {
                commit(&work, CODE, &"mine\n".repeat(self.lines));
            }
            "repair" if self.cuts => {
                commit(&work, CODE, &"mine\n".repeat(LIMIT));
            }
            "attack_risks" => {
                self.bases.lock().unwrap().push(base(job.dir));
            }
            "plan" => {}
            _ => {
                for paper in job.writes {
                    fs::write(papers.join(paper).join("file.md"), job.step)?;
                }
            }
        }
        let names_test = ["check_tests", "repair"].contains(&job.step);
        let (ok, summary) = if self.cannot == Some(job.step) {
            (false, format!("I looked at it.\n{CANNOT}"))
        } else if self.bad_test && first && names_test {
            (false, "tests/a.rs is bad.".to_owned())
        } else {
            (true, format!("{} ran", job.step))
        };
        Ok(Outcome { ok, summary })
    }
}

/// The default sheet for a run in `project`. The steps of `REAL` run their
/// commands there. Each other command step does nothing. The tests question
/// always comes.
fn sheet(project: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let full = format!("{}/{RUN}", project.display());
    let script = format!("{}/{SCRIPT}", project.display());
    let place = |w: &String| w.replace(RUN, &full).replace(SCRIPT, &script);
    for (name, step) in &mut graph.steps {
        if !step.skip_if.is_empty() {
            step.skip_if = vec![vec!["false".to_owned()]];
        }
        if REAL.contains(&name.as_str()) {
            for words in &mut step.run {
                let mut all = NO_SETTINGS.map(str::to_owned).to_vec();
                all.extend(words.iter().map(place));
                *words = all;
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A server copy, a project with that `origin`, and a run with a work copy.
struct World {
    base: common::TempDir,
    work: PathBuf,
    graph: Graph,
    sim: Sim,
    run: Run,
}

impl World {
    /// With `ahead`, the project has a commit that the server does not have.
    fn new(task: &str, sim: Sim, ahead: bool) -> Self {
        let base = common::temp_folder("after-merge");
        let server = base.join("server.git");
        let project = base.join("project");
        fs::create_dir_all(&server).unwrap();
        fs::create_dir_all(project.join(".codeumbrella")).unwrap();
        let branch = "--initial-branch=master";
        git(&server, &["init", "--quiet", "--bare", branch]);
        git(&project, &["init", "--quiet", branch]);
        fs::write(project.join(".gitignore"), ".codeumbrella\n").unwrap();
        let script = format!("echo '{VERSION}'\n");
        fs::write(project.join(SCRIPT), script).unwrap();
        fs::write(project.join(PROJECT_LIMIT), "2000\n").unwrap();
        commit(&project, CODE, "base\n");
        let url = server.display().to_string();
        git(&project, &["remote", "add", "origin", &url]);
        git(&project, &["push", "--quiet", "origin", "master"]);
        if ahead {
            commit(&project, "local.txt", "local\n");
        }
        let graph = sheet(&project);
        let folder = project.join(RUN.replace("{run}", "run-1"));
        let run = Run::start(folder, task, &graph).unwrap();
        // The step `copy` clones the project folder into `work`.
        let work = run.dir.join("work");
        let to = work.display().to_string();
        git(&project, &["clone", "--quiet", "--no-hardlinks", ".", &to]);
        git(&work, &["config", "user.name", "t"]);
        git(&work, &["config", "user.email", "t@t"]);
        git(&work, &["checkout", "--quiet", "-b", BRANCH]);
        Self {
            base,
            work,
            graph,
            sim,
            run,
        }
    }

    /// Makes a commit with one file on `master` of the server.
    fn push(&self, name: &str, text: &str) -> String {
        let other = self.base.join("other");
        let to = other.display().to_string();
        git(&self.base, &["clone", "--quiet", "server.git", &to]);
        let made = commit(&other, name, text);
        git(&other, &["push", "--quiet", "origin", "HEAD:master"]);
        made
    }

    /// Goes on until the run waits, stops or ends.
    fn go(&mut self) {
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
    }

    /// Goes to the tests question, says yes, and goes on.
    fn build(&mut self) {
        self.go();
        self.is_at("look_at_tests", Status::Waiting);
        self.run.answer(true, "").unwrap();
        self.go();
    }

    /// Checks the step and the status of the run.
    fn is_at(&self, step: &str, status: Status) {
        let state = &self.run.state;
        let note = &state.note;
        assert_eq!(state.at.as_deref(), Some(step), "{note}");
        assert_eq!(state.status, status, "{note}");
    }

    /// The text of a file of the run folder.
    fn file(&self, name: &str) -> String {
        let path = self.run.dir.join(name);
        let text = fs::read_to_string(&path);
        let text = text.unwrap_or_else(|e| panic!("{name}: {e}"));
        text.trim().to_owned()
    }

    /// The lines of the log after the first answer.
    fn log(&self) -> Vec<Value> {
        let text = self.file("log.jsonl");
        let lines = text.lines().map(|l| serde_json::from_str(l).unwrap());
        let all: Vec<Value> = lines.collect();
        let at = all.iter().position(|l| l["step"] == "look_at_tests");
        all[at.expect("no answer") + 1..].to_vec()
    }

    /// The steps of `SHOWN` in the log, each with `good` or `bad`.
    fn path(&self) -> Vec<String> {
        let mut found = Vec::new();
        for line in self.log() {
            let step = line["step"].as_str().unwrap();
            if SHOWN.contains(&step) {
                let good = line["ok"] == true;
                let word = if good { "good" } else { "bad" };
                found.push(format!("{step} {word}"));
            }
        }
        found
    }

    /// The summary of the first line of `check_limit` in the log.
    fn limit_result(&self) -> String {
        let log = self.log();
        let line = log.iter().find(|l| l["step"] == "check_limit");
        let line = line.expect("no check_limit in the log");
        line["summary"].as_str().unwrap().to_owned()
    }
}

// ---------------------------------------------------------------------
// The commit for the next attack. These tests are good before the code.
// ---------------------------------------------------------------------

#[test]
fn after_a_merge_the_next_attack_uses_the_new_default_commit() {
    let sim = Sim {
        lines: 10,
        bad_test: true,
        ..Sim::default()
    };
    let mut w = World::new(PLAIN, sim, false);
    let first = git(&w.work, &["rev-parse", "HEAD"]);
    let tip = w.push("field.txt", "field\n");
    w.build();
    w.is_at("look_at_tests", Status::Waiting);
    assert_eq!(w.file("first-yes.txt"), first);
    assert_eq!(w.file("default-commit.txt"), tip);
    // The commit has the new field and no code of the run.
    let field = format!("{tip}:field.txt");
    assert_eq!(git(&w.work, &["show", &field]), "field");
    let code = format!("{tip}:{CODE}");
    assert_eq!(git(&w.work, &["show", &code]), "base");
    let bases = w.sim.bases.lock().unwrap().clone();
    assert_eq!(bases, [first, tip]);
}

#[test]
fn with_no_merge_the_next_attack_uses_the_commit_of_the_first_yes() {
    for ahead in [false, true] {
        let sim = Sim {
            lines: 10,
            bad_test: true,
            ..Sim::default()
        };
        let mut w = World::new(PLAIN, sim, ahead);
        let first = git(&w.work, &["rev-parse", "HEAD"]);
        w.build();
        w.is_at("look_at_tests", Status::Waiting);
        assert_eq!(w.file("first-yes.txt"), first);
        let same = w.file("default-commit.txt") == first;
        assert_eq!(same, !ahead, "the server is behind: {ahead}");
        let bases = w.sim.bases.lock().unwrap().clone();
        assert_eq!(bases, [first.clone(), first], "{ahead}");
    }
}

// ---------------------------------------------------------------------
// The sheet and the look for the line
// ---------------------------------------------------------------------

#[test]
fn the_sheet_runs_check_limit_with_the_checker_and_the_exit_codes() {
    let graph = common::default_sheet();
    let check = graph.step("check_limit").expect("no check_limit");
    assert_eq!(check.kind, Kind::Worker);
    assert_eq!(check.role.as_deref(), Some("checker"));
    assert!(check.exit_codes, "no exit_codes");
    assert_eq!(check.next.as_deref(), Some("write_pr"));
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    assert_eq!(check.max_tries, Some(20));
    assert!(check.writes.is_empty(), "{:?}", check.writes);
    let set = graph.step("set_version").unwrap();
    assert_eq!(set.next.as_deref(), Some("write_pr"));
    assert_eq!(set.on_bad.as_deref(), Some("check_limit"));
    assert_eq!(set.on_bad_exit, Some(77));
}

/// Runs the last command of `set_version` for the run folder `dir`. The
/// version script does nothing.
fn look(dir: &Path) -> Option<i32> {
    fs::create_dir_all(dir.join(".codeumbrella")).unwrap();
    fs::write(dir.join(SCRIPT), "exit 0\n").unwrap();
    // The step looks for links in the folder `.git` of the work copy.
    let mut init = Command::new("git");
    init.args(["init", "--quiet"]).arg(dir.join("work"));
    assert!(init.status().unwrap().success(), "no git work copy");
    let graph = common::default_sheet();
    let step = graph.step("set_version").unwrap();
    let words = step.run.last().unwrap();
    let full = dir.display().to_string();
    let words: Vec<String> = words.iter().map(|w| w.replace(RUN, &full)).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    command.output().unwrap().status.code()
}

#[test]
fn only_a_line_with_the_fixed_start_goes_to_check_limit() {
    let dir = common::temp_folder("limit-line");
    assert_eq!(look(&dir), Some(2), "no notebook");
    let file = dir.join("state.json");
    fs::write(&file, "not JSON").unwrap();
    assert_eq!(look(&dir), Some(2), "a bad notebook");
    let tasks = [
        ("a task", 0),
        (PLAIN, 0),
        ("a task\nlimit check: false", 0),
        ("a task\nLimit check: false", 77),
        ("Limit check: false\na task", 77),
        ("a task\nLimit check: false\nTest command: true", 77),
    ];
    for (task, code) in tasks {
        let state = json!({"task": task}).to_string();
        fs::write(&file, state).unwrap();
        assert_eq!(look(&dir), Some(code), "{task}");
    }
}

// ---------------------------------------------------------------------
// The limit of the task after a merge
// ---------------------------------------------------------------------

/// A run with the limit command `COUNT`. The default branch changes the
/// limit of the project to 2100.
fn with_limit(sim: Sim) -> World {
    let w = World::new(&limited(COUNT), sim, false);
    w.push(PROJECT_LIMIT, "2100\n");
    w
}

#[test]
fn a_broken_limit_goes_to_repair_and_a_shorter_code_gets_to_approval() {
    let mut w = with_limit(Sim {
        lines: TOO_MANY,
        cuts: true,
        ..Sim::default()
    });
    w.build();
    w.is_at("approval", Status::Waiting);
    let want = [
        "build good",
        "take_master good",
        "set_version bad",
        "check_limit bad",
        "repair good",
        "check good",
        "run_tests good",
    ];
    assert_eq!(w.path(), want);
    let result = w.limit_result();
    assert!(result.contains(NUMBERS), "{result}");
}

#[test]
fn code_at_the_limit_uses_no_try_of_repair() {
    let mut w = with_limit(Sim {
        lines: LIMIT,
        ..Sim::default()
    });
    w.build();
    w.is_at("approval", Status::Waiting);
    let want = [
        "build good",
        "take_master good",
        "set_version bad",
        "check_limit good",
        "check good",
        "run_tests good",
    ];
    assert_eq!(w.path(), want);
    assert_eq!(w.sim.count("repair"), 0);
}

/// The builder says that its work is good, but the code stays too long.
#[test]
fn a_limit_that_stays_broken_does_not_get_to_approval() {
    let mut w = with_limit(Sim {
        lines: TOO_MANY,
        ..Sim::default()
    });
    w.build();
    w.is_at("repair", Status::Stopped);
    assert_eq!(w.sim.count("repair"), 3);
    assert_eq!(w.sim.count("follow_up"), 0);
    let result = w.limit_result();
    assert!(result.contains(NUMBERS), "{result}");
}

#[test]
fn a_repair_that_cannot_keep_the_limit_stops_with_the_three_numbers() {
    let mut w = with_limit(Sim {
        lines: TOO_MANY,
        cannot: Some("repair"),
        ..Sim::default()
    });
    w.build();
    w.is_at(STOP, Status::Stopped);
    let note = w.run.state.note.clone();
    assert!(note.contains(CANNOT), "{note}");
    assert!(note.contains(NUMBERS), "{note}");
    assert_eq!(w.sim.count("repair"), 1);
    assert_eq!(w.sim.count("plan"), 1);
}

/// Without a new word of the person, no planner starts for the limit.
#[test]
fn each_builder_step_stops_for_the_limit_and_resume_goes_on() {
    for step in ["build", "repair", "fix_merge"] {
        let sim = Sim {
            lines: TOO_MANY,
            cannot: Some(step),
            ..Sim::default()
        };
        let mut w = World::new(&limited(COUNT), sim, false);
        if step == "fix_merge" {
            w.push(CODE, "theirs\n");
        }
        w.build();
        w.is_at(STOP, Status::Stopped);
        let note = w.run.state.note.clone();
        assert!(note.contains(CANNOT), "{step}: {note}");
        assert_eq!(w.sim.count("plan"), 1, "{step}");

        // `resume` sets the count of the stopped step to 0.
        w.run.state.tries.remove(STOP);
        w.go();
        if step == "fix_merge" {
            assert_eq!(w.sim.count(step), 2);
            w.is_at(STOP, Status::Stopped);
        } else {
            assert_eq!(w.sim.count("plan"), 2, "{step}");
            w.is_at("look_at_tests", Status::Waiting);
        }
    }
}

/// The supervisor starts no part of the line. Only the worker runs it.
#[test]
fn no_command_step_runs_a_part_of_the_limit_line() {
    let name = "limit-line-ran";
    let command = format!("touch {name}; $(touch {name}) `touch {name}`");
    let sim = Sim {
        lines: 10,
        ..Sim::default()
    };
    let mut w = World::new(&limited(&command), sim, false);
    w.build();
    w.is_at("approval", Status::Waiting);
    assert_eq!(w.sim.count("check_limit"), 1);
    assert!(w.work.join(name).exists(), "the worker did not run it");
    assert!(!root().join(name).exists(), "a command step ran it");
}

// ---------------------------------------------------------------------
// The behaviour of today. These tests are good before the code.
// ---------------------------------------------------------------------

#[test]
fn a_task_with_no_limit_line_has_the_path_of_today() {
    let sim = Sim {
        lines: TOO_MANY,
        ..Sim::default()
    };
    let mut w = World::new(PLAIN, sim, false);
    w.push(PROJECT_LIMIT, "2100\n");
    w.build();
    w.is_at("approval", Status::Waiting);
    let log = w.log();
    let steps = log.iter().map(|l| l["step"].as_str().unwrap());
    let steps: Vec<&str> = steps.collect();
    assert_eq!(steps, TODAY);
    assert!(log.iter().all(|l| l["ok"] == true), "{log:?}");
    let set = log.iter().find(|l| l["step"] == "set_version");
    assert_eq!(set.unwrap()["summary"], VERSION);
}

/// Also an error with the exit code 77 is an error of the script.
#[test]
fn an_error_of_the_version_script_stops_the_run() {
    for (task, code) in [
        (PLAIN.to_owned(), 1),
        (limited(COUNT), 1),
        (limited(COUNT), 77),
    ] {
        let sim = Sim {
            lines: 10,
            ..Sim::default()
        };
        let mut w = World::new(&task, sim, false);
        let script = w.base.join("project").join(SCRIPT);
        let text = format!("echo 'no version' >&2; exit {code}\n");
        fs::write(script, text).unwrap();
        w.build();
        w.is_at("set_version", Status::Stopped);
        let note = &w.run.state.note;
        assert!(note.contains("no version"), "{note}");
        assert_eq!(w.sim.count("check_limit"), 0, "{task}");
        assert_eq!(w.sim.count("write_pr"), 0, "{task}");
    }
}
