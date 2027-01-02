//! Tests of the fifth checker `check_use` and its role `user`: the sheet,
//! the settings files and `init`. The worker
//! is simulated. No Claude and no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::{env, fs};

/// `check_tests` and the four parts of the fan `check`.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The three files of the role `user`.
const FILES: [&str; 3] = [
    "roles/user.md",
    "roles/user.claude.json",
    "roles/user.codex.txt",
];

/// The network entry of the Codex settings of `user`.
const NETWORK: &str = r#"network={enabled=true, mode="limited", allow_local_binding=true}, "#;

/// The start of the Codex settings of the attacker.
const READ_ONLY: &str = r#"{extends=":read-only", "#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The default sheet. Each command step gets a command that does nothing.
fn quiet_sheet() -> Graph {
    let mut graph = common::default_sheet();
    for step in graph.steps.values_mut() {
        if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A new empty folder. The path is the full one: on a Mac,
/// `/private/var/...` and not `/var/...`.
fn folder() -> common::TempDir {
    common::temp_folder("user")
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn the_check_is_a_fan_of_four_parts_in_this_sequence() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.kind, Kind::Fan);
    assert_eq!(check.fan, PARTS[1..]);
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    assert_eq!(check.next.as_deref(), Some("run_tests"));
    let tests = graph.step("run_tests").unwrap();
    assert_eq!(tests.kind, Kind::Fan);
    assert_eq!(tests.fan, PARTS[..1]);
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    assert_eq!(tests.next.as_deref(), Some("no_locked_files"));
}

#[test]
fn check_use_has_the_role_user_reads_only_spec_and_writes_no_paper() {
    let graph = common::default_sheet();
    let part = graph.step("check_use").unwrap();
    assert_eq!(part.kind, Kind::Worker);
    assert_eq!(part.role.as_deref(), Some("user"));
    assert_eq!(part.reads, ["spec"]);
    assert!(part.writes.is_empty(), "{:?}", part.writes);
    assert!(part.run.is_empty() && part.fan.is_empty());
    assert!(part.next.is_none() && part.on_bad.is_none());
    assert!(part.max_tries.is_none());
}

/// The two attackers of each of the first three attacks.
const ATTACKERS: [&str; 6] = [
    "attack_risks",
    "attack_tests",
    "attack_risks_2",
    "attack_tests_2",
    "attack_risks_3",
    "attack_tests_3",
];

/// The checks of the attacks, and the steps of the fresh attacker.
const TEAM: [&str; 8] = [
    "check_attack",
    "check_attack_2",
    "check_attack_3",
    "before_fresh_attack",
    "fresh_attack",
    "check_fresh_attack",
    "correct_plan_4",
    "attack_plan_5",
];

#[test]
fn the_sheet_has_its_expected_steps_and_only_the_check_fan_uses_check_use() {
    let graph = common::default_sheet();
    let mut names: Vec<&str> = graph.steps.keys().map(String::as_str).collect();
    names.sort_unstable();
    let mut want = vec![
        "copy",
        "plan",
        "attack_plan",
        "correct_plan",
        "attack_plan_2",
        "correct_plan_2",
        "attack_plan_3",
        "correct_plan_3",
        "attack_plan_4",
        "ste_check_plan",
        "correct_words",
        "required_checks",
        "look_at_tests",
        "mark",
        "copy_tests",
        "build",
        "look_for_no",
        "check_no",
        "simplify",
        "take_master",
        "test_before",
        "recall",
        "fix_merge",
        "look_for_outdated_test",
        "do_work",
        "same_master",
        "join_master",
        "check_joined",
        "wait_for_joined_checks",
        "learn",
        "look_for_stops",
        "check_lessons",
        "correct_lessons",
        "set_version",
        "check_limit",
        "write_pr",
        "size_check",
        "ste_check",
        "supervisor_check",
        "check",
        "run_tests",
        "work_was_done",
        "check_tests",
        "check_safety",
        "check_review",
        "check_security",
        "check_use",
        "repair",
        "look_for_lesson",
        "correct_lesson",
        "no_locked_files",
        "push",
        "find_pr",
        "open_pr",
        "show_github_checks",
        "approval",
        "merge",
        "wait_for_merge",
        "save_lessons",
        "tidy_lessons",
        "clean_up",
        "follow_up",
        "check_follow_ups",
        "correct_follow_ups",
        "queue_follow_ups",
        "copy_goal",
        "propose_tasks",
        "sequence_tasks",
        "look_at_tasks",
        "queue_tasks",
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
    want.extend(ATTACKERS);
    want.extend(TEAM);
    want.sort_unstable();
    assert_eq!(names, want);
    // Only the fan of `check` names the new step.
    for (name, step) in &graph.steps {
        let targets = [&step.next, &step.on_bad];
        let goes = targets.contains(&&Some("check_use".to_owned()));
        assert!(!goes, "{name} goes to check_use");
        let fans = step.fan.iter().any(|f| f == "check_use");
        assert_eq!(fans, name == "check", "{name}");
    }
}

// ---------------------------------------------------------------------
// The settings files of the role `user`
// ---------------------------------------------------------------------

#[test]
fn the_claude_settings_of_user_are_those_of_the_attacker() {
    let user = text("roles/user.claude.json");
    assert_eq!(user, text("roles/attacker.claude.json"));
    // The file is correct JSON with the sandbox on.
    let file = json("roles/user.claude.json");
    assert_eq!(file["sandbox"]["enabled"], true);
    assert_eq!(file["disableAllHooks"], true);
}

#[test]
fn the_codex_settings_of_user_are_those_of_the_attacker_and_the_network_entry() {
    let user = text("roles/user.codex.txt");
    let attacker = text("roles/attacker.codex.txt");
    assert_eq!(user.matches(NETWORK).count(), 1, "{user}");
    assert_eq!(user.replacen(NETWORK, "", 1), attacker);
    let after = user.strip_prefix(READ_ONLY);
    let first = after.is_some_and(|a| a.starts_with(NETWORK));
    assert!(first, "the entry is not after the first entry: {user}");
    assert!(user.contains("allow_local_binding=true"), "{user}");
    assert!(user.contains(r#"":tmpdir"="write""#), "{user}");
    assert!(!user.contains("danger"), "{user}");
}

// ---------------------------------------------------------------------
// `init` and `init --update`
// ---------------------------------------------------------------------

fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.output().unwrap()
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

fn written(dir: &Path, rel: &str) -> String {
    let path = dir.join(".codeumbrella").join(rel);
    let read = fs::read_to_string(&path);
    read.unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

#[test]
fn init_writes_the_three_files_of_user() {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    for rel in FILES {
        assert_eq!(written(&dir, rel), text(rel), "{rel}");
    }
}

#[test]
fn init_update_writes_the_three_files_into_a_project_of_before() {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    // A project of before has no files of the role `user`.
    for rel in FILES {
        let path = dir.join(".codeumbrella").join(rel);
        fs::remove_file(path).unwrap();
    }
    let out = cu(&dir, &["init", "--update"]);
    assert!(out.status.success(), "{}", all(&out));
    let printed = all(&out);
    for rel in FILES {
        assert_eq!(written(&dir, rel), text(rel), "{rel}");
        assert!(printed.contains(rel), "{rel}: {printed}");
    }
}

// ---------------------------------------------------------------------
// The rules page of the role `user`
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The chat page and the documents
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// Runs with a simulated worker
// ---------------------------------------------------------------------

/// What the simulated worker saw in one call of a step.
#[derive(Clone, Debug)]
struct Seen {
    step: String,
    rules: PathBuf,
    reads: Vec<String>,
    writes: Vec<String>,
    before: String,
}

/// A simulated worker. It writes its papers. Each step in `bad` gives one
/// bad result, and each other call gives a good result.
struct Sim {
    bad: Mutex<Vec<&'static str>>,
    seen: Mutex<Vec<Seen>>,
}

impl Sim {
    fn new(bad: &[&'static str]) -> Self {
        Self {
            bad: Mutex::new(bad.to_vec()),
            seen: Mutex::default(),
        }
    }

    /// Each call of the step `step`, in sequence.
    fn calls(&self, step: &str) -> Vec<Seen> {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|s| s.step == step).cloned().collect()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let seen = Seen {
            step: job.step.to_owned(),
            rules: job.rules.to_path_buf(),
            reads: job.reads.to_vec(),
            writes: job.writes.to_vec(),
            before,
        };
        self.seen.lock().unwrap().push(seen);
        for paper in job.writes {
            let path = job.dir.join("papers").join(paper);
            fs::write(path.join("file.md"), job.step)?;
        }
        let mut bad = self.bad.lock().unwrap();
        let at = bad.iter().position(|s| *s == job.step);
        if let Some(at) = at {
            bad.remove(at);
        }
        Ok(Outcome {
            ok: at.is_none(),
            summary: format!("{} ran", job.step),
        })
    }
}

/// A run with the quiet default sheet. It goes to `look_at_tests`, gets a
/// yes, and goes on.
fn run_with(sim: &Sim) -> (Run, common::TempDir) {
    let graph = quiet_sheet();
    let top = folder();
    let dir = top.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (run, top)
}

/// The lines of the log: each step with its result.
fn log(run: &Run) -> Vec<(String, bool)> {
    let text = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut found = Vec::new();
    for line in text.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap().to_owned();
        found.push((step, value["ok"].as_bool().unwrap()));
    }
    found
}

/// The steps of the log after the yes at `look_at_tests`. The steps of
/// `PARTS` are not in it.
fn after_yes(run: &Run) -> Vec<(String, bool)> {
    let all = log(run);
    let at = all.iter().rposition(|(s, _)| s == "look_at_tests");
    let at = at.unwrap_or_else(|| panic!("no look_at_tests: {all:?}"));
    let after = all[at + 1..].iter();
    let steps = after.filter(|(s, _)| !PARTS.contains(&s.as_str()));
    steps.cloned().collect()
}

/// The results of one fan part in the log, in sequence.
fn part_results(run: &Run, part: &str) -> Vec<bool> {
    let all = log(run);
    let mine = all.iter().filter(|(s, _)| s == part);
    mine.map(|(_, ok)| *ok).collect()
}

fn pairs(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    list.iter().map(|(s, ok)| ((*s).to_owned(), *ok)).collect()
}

/// Checks the job of each call of `check_use`.
fn check_use_jobs(sim: &Sim, times: usize) {
    let calls = sim.calls("check_use");
    assert_eq!(calls.len(), times, "{calls:?}");
    for call in calls {
        assert!(call.rules.ends_with("user.md"), "{:?}", call.rules);
        assert_eq!(call.reads, ["spec"]);
        assert!(call.writes.is_empty(), "{:?}", call.writes);
    }
}

#[test]
fn a_bad_check_use_alone_goes_to_repair_with_its_report() {
    let sim = Sim::new(&["check_use"]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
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
    assert_eq!(after_yes(&run), path);
    assert_eq!(part_results(&run, "check_use"), [false, true]);
    for part in &PARTS[1..4] {
        assert_eq!(part_results(&run, part), [true, true], "{part}");
    }
    // The full tests run only after the good readers.
    assert_eq!(part_results(&run, "check_tests"), [true]);
    // The builder in `repair` gets the report of the fan.
    let repair = sim.calls("repair");
    assert_eq!(repair.len(), 1, "{repair:?}");
    let got = &repair[0].before;
    assert!(got.contains("check_use (bad)"), "{got}");
    assert!(got.contains("check_safety (good)"), "{got}");
    assert!(!got.contains("check_tests"), "{got}");
    check_use_jobs(&sim, 2);
}

#[test]
fn with_good_workers_the_run_goes_from_check_to_the_locked_files() {
    let sim = Sim::new(&[]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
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
    for part in PARTS {
        assert_eq!(part_results(&run, part), [true], "{part}");
    }
    assert!(sim.calls("repair").is_empty());
    check_use_jobs(&sim, 1);
}
