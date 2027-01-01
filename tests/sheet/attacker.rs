//! Tests of the plan attacker: its step in the sheet, its role files, and its
//! settings. They also test the role files of the checker of its results. The
//! worker is simulated. No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::{env, fs};

const FILES: [&str; 6] = [
    "roles/attacker.md",
    "roles/attacker.claude.json",
    "roles/attacker.codex.txt",
    "roles/verifier.md",
    "roles/verifier.claude.json",
    "roles/verifier.codex.txt",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

fn folder() -> common::TempDir {
    common::temp_folder("attacker")
}

fn cu(dir: &Path, args: &[&str]) -> bool {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start codeumbrella")
        .status
        .success()
}

#[test]
fn the_default_sheet_has_the_attack_step_between_the_plan_and_the_person() {
    let graph = common::default_sheet();
    let attack = graph.step("attack_plan").unwrap();
    assert_eq!(attack.kind, Kind::Fan);
    assert_eq!(attack.role.as_deref(), Some("attacker"));
    assert_eq!(attack.fan, ["attack_risks", "attack_tests"]);
    assert_eq!(attack.writes, [] as [String; 0]);
    for name in &attack.fan {
        let part = graph.step(name).unwrap();
        assert_eq!(part.kind, Kind::Worker, "{name}");
        assert_eq!(part.role.as_deref(), Some("attacker"), "{name}");
        assert_eq!(part.reads, ["spec", "tests", "pr"], "{name}");
        assert_eq!(part.writes, [] as [String; 0], "{name}");
    }
    let plan = graph.step("plan").unwrap();
    assert_eq!(plan.next.as_deref(), Some("attack_plan"));
    assert_eq!(plan.max_tries, Some(3));
    // The attacks are in one line. A checker looks at the result of each of the
    // first three. After a bad check, the planner corrects the plan. After the
    // last good attack, a fresh attacker looks one time. Its correction gets
    // one attack. Then the words get a check, and the person sees the tests.
    let line = [
        ("attack_plan", "check_attack", "check_attack"),
        ("check_attack", "correct_plan", "before_fresh_attack"),
        ("correct_plan", "", "attack_plan_2"),
        ("attack_plan_2", "check_attack_2", "check_attack_2"),
        ("check_attack_2", "correct_plan_2", "before_fresh_attack"),
        ("correct_plan_2", "", "attack_plan_3"),
        ("attack_plan_3", "check_attack_3", "check_attack_3"),
        ("check_attack_3", "correct_plan_3", "before_fresh_attack"),
        ("correct_plan_3", "", "attack_plan_4"),
        ("attack_plan_4", "ste_check_plan", "before_fresh_attack"),
        ("before_fresh_attack", "", "fresh_attack"),
        ("fresh_attack", "check_fresh_attack", "ste_check_plan"),
        ("check_fresh_attack", "correct_plan_4", "ste_check_plan"),
        ("correct_plan_4", "", "attack_plan_5"),
        ("attack_plan_5", "ste_check_plan", "ste_check_plan"),
    ];
    for (name, on_bad, next) in line {
        let step = graph.step(name).unwrap();
        let role = match name.split('_').next() {
            Some("correct") => Some("planner"),
            Some("check") => Some("verifier"),
            // No AI hides the result.
            Some("before") => None,
            _ => Some("attacker"),
        };
        assert_eq!(step.role.as_deref(), role, "{name}");
        let planner = role == Some("planner");
        assert_eq!(!step.writes.is_empty(), planner, "{name}");
        assert_eq!(step.on_bad.as_deref().unwrap_or(""), on_bad, "{name}");
        assert_eq!(step.next.as_deref(), Some(next), "{name}");
    }
    // Only `plan` goes to the first attack. Thus a circle is not possible.
    for (name, step) in &graph.steps {
        let to_attack = [&step.next, &step.on_bad].contains(&&Some("attack_plan".to_owned()));
        assert_eq!(to_attack, name == "plan", "{name}");
    }
}

#[test]
fn the_role_files_exist_and_init_writes_them() {
    for rel in FILES {
        assert!(!text(rel).trim().is_empty(), "{rel} is empty");
    }
    let dir = folder();
    fs::create_dir_all(&dir).unwrap();
    assert!(cu(&dir, &["init"]));
    for rel in FILES {
        let written = dir.join(".codeumbrella").join(rel);
        assert_eq!(fs::read_to_string(&written).unwrap(), text(rel), "{rel}");
    }
    // `init --update` puts a missing file back.
    for rel in ["roles/attacker.codex.txt", "roles/verifier.md"] {
        let gone = dir.join(".codeumbrella").join(rel);
        fs::remove_file(&gone).unwrap();
        assert!(cu(&dir, &["init", "--update"]));
        assert_eq!(fs::read_to_string(&gone).unwrap(), text(rel), "{rel}");
    }
}

/// The checker of the attack has the walls of the attacker. It can do a small
/// trial in the temp folder, and it can write no paper.
#[test]
fn the_verifier_has_the_settings_of_the_attacker() {
    let claude = text("roles/verifier.claude.json");
    assert_eq!(claude, text("roles/attacker.claude.json"));
    let codex = text("roles/verifier.codex.txt");
    assert_eq!(codex, text("roles/attacker.codex.txt"));
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

#[test]
fn the_attacker_has_a_shell_in_the_sandbox_and_writes_only_in_the_temp_folder() {
    let file = json("roles/attacker.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    assert_eq!(allow, ["Read", "Glob", "Grep", "Bash"]);
    let deny = list(&file["permissions"]["deny"]);
    assert!(deny.contains(&"Edit(/{project}/**)"), "{deny:?}");
    assert!(deny.contains(&"Bash(git push *)"), "{deny:?}");
    for rule in ["WebFetch", "WebSearch"] {
        assert!(deny.contains(&rule), "{rule}");
    }
    assert!(!allow.iter().any(|a| a.starts_with("Edit")), "{allow:?}");
    assert!(!allow.contains(&"Write"), "{allow:?}");
    assert_eq!(file["disableAllHooks"], true);
    assert_eq!(file["sandbox"]["enabled"], true);
    assert_eq!(file["sandbox"]["allowUnsandboxedCommands"], false);
    assert_eq!(file["sandbox"]["failIfUnavailable"], true);
    let network = file["sandbox"]["network"].as_object().expect("network");
    assert_eq!(network.keys().collect::<Vec<_>>(), ["allowLocalBinding"]);
    let keys = list(&file["sandbox"]["filesystem"]["denyRead"]);
    for key in ["~/.ssh", "~/.config/gh", "~/.netrc", "~/.git-credentials"] {
        assert!(keys.contains(&key), "{key}");
    }
    assert!(keys.contains(&"~/Library/Keychains"));
    // The settings are the same as the settings of the safety checker.
    assert_eq!(file, json("roles/safety.claude.json"));
    let codex = text("roles/attacker.codex.txt");
    assert!(codex.starts_with("{extends=\":read-only\""), "{codex}");
    // One more entry than the safety checker: write in the temp folder.
    assert_eq!(codex.matches("\"write\"").count(), 1, "{codex}");
    assert!(!codex.contains("danger"));
    let safety = text("roles/safety.codex.txt");
    assert_eq!(codex.replace(", \":tmpdir\"=\"write\"", ""), safety);
}

/// A worker that gives a bad result for one step a set number of times.
struct Script {
    bad_step: &'static str,
    bad_times: Mutex<u32>,
    calls: Mutex<Vec<String>>,
}

impl Script {
    fn new(bad_step: &'static str, bad_times: u32) -> Self {
        Self {
            bad_step,
            bad_times: Mutex::new(bad_times),
            calls: Mutex::default(),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Worker for Script {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // The parts of the fan run at the same time, so their order is not fixed.
        if ![
            "check_safety",
            "check_review",
            "check_security",
            "check_use",
            "attack_tests",
            "attack_tests_2",
            "attack_tests_3",
        ]
        .contains(&job.step)
        {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        for paper in job.writes {
            fs::write(job.dir.join("papers").join(paper).join("file.md"), job.step)?;
        }
        let mut left = self.bad_times.lock().unwrap();
        let mut ok = true;
        // The last attack has one attacker, with its own name.
        let last = self.bad_step == "attack_risks" && job.step == "attack_plan_4";
        if job.step.starts_with(self.bad_step) || last {
            ok = *left == 0;
            *left = left.saturating_sub(1);
        }
        // The checker agrees with the attack before it.
        if job.step.starts_with("check_attack") {
            ok = job.before.is_none_or(|b| b.ok);
        }
        Ok(Outcome {
            ok,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The default sheet, with a command that does nothing in each command step.
fn sheet() -> (Graph, PathBuf) {
    let roles = root().join("roles");
    let mut graph = common::default_sheet();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    (graph, roles)
}

#[test]
fn a_good_attack_result_goes_to_the_person() {
    let (graph, roles) = sheet();
    let worker = Script::new("attack_risks", 0);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
}

#[test]
fn one_bad_attack_gets_one_correction_and_a_second_attack() {
    let (graph, roles) = sheet();
    let worker = Script::new("attack_risks", 1);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "correct_plan",
            "attack_risks_2",
            "check_attack_2",
            "fresh_attack"
        ]
    );
}

#[test]
fn an_attacker_that_is_always_bad_gets_four_attacks_and_then_the_person_sees_the_tests() {
    let (graph, roles) = sheet();
    let worker = Script::new("attack_risks", 99);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "correct_plan",
            "attack_risks_2",
            "check_attack_2",
            "correct_plan_2",
            "attack_risks_3",
            "check_attack_3",
            "correct_plan_3",
            "attack_plan_4"
        ]
    );
    assert!(!run.state.results.contains_key("build"));
}

#[test]
fn a_no_from_the_person_still_goes_to_the_planner_and_the_attacker() {
    let (graph, roles) = sheet();
    let worker = Script::new("attack_risks", 0);
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(false, "The tests are too easy.").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
}

#[test]
fn the_four_version_numbers_are_the_same() {
    let cargo = text("Cargo.toml");
    let line = cargo
        .lines()
        .find(|l| l.starts_with("version = \""))
        .expect("version line");
    let version = line
        .trim_start_matches("version = \"")
        .trim_end_matches('"');
    let lock = text("Cargo.lock");
    let (_, after) = lock
        .split_once("name = \"codeumbrella\"\n")
        .expect("package");
    let locked = after.lines().next().expect("version line");
    assert_eq!(locked, format!("version = \"{version}\""));
    for rel in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"] {
        assert_eq!(json(rel)["version"], version, "{rel}");
    }
}

/// Counts as `grep -v -E '^\s*(//|$)' <file> | wc -l` does.
fn code_lines(rel: &str) -> usize {
    let page = text(rel);
    let lines = page.lines().map(str::trim);
    lines
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .count()
}

#[test]
fn the_code_obeys_the_limits_for_lines() {
    let supervisor = ["graph", "engine", "main", "log", "lib"];
    let total: usize = supervisor
        .iter()
        .map(|name| code_lines(&format!("src/{name}.rs")))
        .sum();
    assert!(total <= 10000, "the supervisor has {total} lines");
    for part in ["claude", "codex"] {
        let lines = code_lines(&format!("src/{part}.rs"));
        assert!(lines <= 400, "{part} has {lines} lines");
    }
}

// ---------------------------------------------------------------------
// The commit from before the build
// ---------------------------------------------------------------------

/// Runs `git` in a folder, with a name and an email. Gives the output text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = command.args(args).output().expect("start git");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Writes a file `name` in the folder and commits it.
fn commit(dir: &Path, name: &str) {
    fs::write(dir.join(name), name).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "--quiet", "-m", name]);
}

/// A new project with one commit. The path is the full one.
fn project() -> common::TempDir {
    let dir = folder();
    git(&dir, &["init", "--quiet"]);
    commit(&dir, "file");
    dir
}

/// The default sheet for a run in the project `dir`. The steps `copy` and
/// `mark` run their commands there. Each other command step does nothing.
fn git_sheet(dir: &Path) -> Graph {
    let mut graph = common::default_sheet();
    let top = dir.display().to_string();
    let full = format!("{top}/.codeumbrella/runs/{{run}}");
    for (name, step) in &mut graph.steps {
        if ["copy", "mark"].contains(&name.as_str()) {
            for word in step.run.iter_mut().flatten() {
                if word == "." {
                    word.clone_from(&top);
                }
                *word = word.replace(".codeumbrella/runs/{run}", &full);
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A simulated worker. The builder commits a file `build` and gives a bad
/// result. The attacker looks for that file in the commit from before.
#[derive(Default)]
struct BadBuild {
    calls: Mutex<Vec<String>>,
    looked: Mutex<Vec<String>>,
}

impl Worker for BadBuild {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // `attack_tests` starts beside `attack_risks`, in each sequence.
        let beside = job.step.starts_with("attack_tests");
        if !beside {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let work = job.dir.join("work");
        let mut ok = true;
        if job.step == "build" {
            commit(&work, "build");
            ok = false;
        }
        if job.step.starts_with("attack") {
            let noted = fs::read_to_string(job.dir.join("first-yes.txt"));
            // With no file, the commit of the start of the run.
            let before = noted.unwrap_or_else(|_| {
                let all = git(&work, &["log", "-g", "--format=%H", "HEAD"]);
                all.lines().last().unwrap_or_default().to_owned()
            });
            let before = before.trim().to_owned();
            let files = git(&work, &["ls-tree", "--name-only", &before]);
            ok = !files.lines().any(|l| l == "build");
            if !beside {
                self.looked.lock().unwrap().push(before);
            }
        }
        Ok(Outcome {
            ok,
            summary: format!("{} ran", job.step),
        })
    }
}

/// A run in the project `dir` that waits at `look_at_tests`.
fn to_the_tests(dir: &Path, graph: &Graph, worker: &BadBuild) -> Run {
    let place = dir.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(place, "a task", graph).unwrap();
    run.go(graph, &root().join("roles"), worker).unwrap();
    let note = run.state.note.clone();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"), "{note}");
    run
}

#[test]
fn after_a_bad_build_with_a_commit_the_attack_sees_the_code_from_before() {
    let dir = project();
    let first = git(&dir, &["rev-parse", "HEAD"]);
    let graph = git_sheet(&dir);
    let worker = BadBuild::default();
    let mut run = to_the_tests(&dir, &graph, &worker);
    run.answer(true, "").unwrap();
    run.go(&graph, &root().join("roles"), &worker).unwrap();

    let note = run.state.note.clone();
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"), "{note}");
    let calls = worker.calls.lock().unwrap().clone();
    let want = [
        "test_before",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
        "build",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
    ];
    assert_eq!(calls, want);
    // The work copy holds the commit of the bad build.
    let work = run.dir.join("work");
    assert_ne!(git(&work, &["rev-parse", "HEAD"]), first);
    let wrote = fs::read_to_string(run.dir.join("first-yes.txt"));
    let wrote = wrote.expect("no file first-yes.txt");
    assert_eq!(wrote.trim(), first);
    let looked = worker.looked.lock().unwrap().clone();
    assert_eq!(looked, [first.clone(), first]);
}

/// Does only the step `mark`.
fn mark_alone(run: &mut Run, dir: &Path) {
    let mut graph = git_sheet(dir);
    let step = graph.steps.get_mut("mark").unwrap();
    step.next = None;
    run.state.at = Some("mark".to_owned());
    let worker = BadBuild::default();
    run.go(&graph, &root().join("roles"), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

#[test]
fn mark_writes_the_file_only_in_its_first_time() {
    let dir = project();
    let first = git(&dir, &["rev-parse", "HEAD"]);
    let graph = git_sheet(&dir);
    let mut run = to_the_tests(&dir, &graph, &BadBuild::default());
    let work = run.dir.join("work");
    let file = run.dir.join("first-yes.txt");

    mark_alone(&mut run, &dir);
    let wrote = fs::read_to_string(&file).expect("no first-yes.txt");
    assert_eq!(wrote.trim(), first);

    // With the file there, `mark` keeps it, also with no git name.
    commit(&work, "build");
    git(&work, &["update-ref", "-d", "refs/codeumbrella/before"]);
    mark_alone(&mut run, &dir);
    let kept = fs::read_to_string(&file).expect("no first-yes.txt");
    assert_eq!(kept.trim(), first);

    // With the git name there, this is not the first time of `mark`.
    fs::remove_file(&file).unwrap();
    mark_alone(&mut run, &dir);
    assert!(!file.exists(), "mark wrote the file in a second time");
}
