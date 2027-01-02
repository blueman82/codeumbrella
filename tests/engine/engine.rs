//! Tests of the supervisor with a simulated worker. No Claude and no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, TaskPrint, Worker};
use codeumbrella::graph::Graph;
use codeumbrella::log;
use serde_json::json;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::parent_id;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::{env, fs};

/// A worker that follows a script and records the steps that it did.
#[derive(Default)]
struct Script {
    /// How many times each step gives a bad result before a good one.
    bad: Mutex<BTreeMap<String, u32>>,
    /// A step that changes the paper `tests`, which it must not do.
    cheat: Option<String>,
    /// The steps that ran, in sequence.
    calls: Mutex<Vec<String>>,
    /// The result sent to each worker.
    before: Mutex<BTreeMap<String, Outcome>>,
}

impl Worker for Script {
    fn run(&self, job: &Job) -> Result<Outcome> {
        if let Some(before) = job.before {
            self.before
                .lock()
                .unwrap()
                .insert(job.step.to_owned(), before.clone());
        }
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
        let papers = job.dir.join("papers");
        for paper in job.writes {
            fs::write(papers.join(paper).join("file.md"), job.step)?;
        }
        if self.cheat.as_deref() == Some(job.step) {
            fs::write(papers.join("tests").join("file.md"), "easy tests")?;
        }
        let mut bad = self.bad.lock().unwrap();
        let left = bad.entry(job.step.to_owned()).or_default();
        let ok = *left == 0;
        *left = left.saturating_sub(1);
        Ok(Outcome {
            ok,
            summary: format!("{} ran", job.step),
        })
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The sheet and the rules pages that come with the project.
/// Each command step gets a command that does nothing, so no test can push.
fn sheet() -> (Graph, PathBuf) {
    let roles = root().join("roles");
    let mut graph = common::default_sheet();
    for step in graph.steps.values_mut().filter(|s| !s.run.is_empty()) {
        step.run = vec![vec!["true".to_owned()]];
    }
    (graph, roles)
}

/// A new empty folder for one test run.
fn folder() -> common::TempDir {
    common::temp_folder("engine")
}

fn bad(step: &str, times: u32) -> Mutex<BTreeMap<String, u32>> {
    Mutex::new(BTreeMap::from([(step.to_owned(), times)]))
}

/// Parses a sheet from text and checks it.
fn check(text: &str) -> Result<()> {
    let graph: Graph = yaml_serde::from_str(text)?;
    graph.check(&root().join("roles"))
}

#[test]
fn a_good_run_stops_two_times_for_the_person_and_then_ends() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();

    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));

    // Open the run from the notebook, as a new start of the command does.
    let mut run = Run::open(dir.to_path_buf()).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));

    let mut run = Run::open(dir.to_path_buf()).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Done);
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups"
        ]
    );
    // The PR opens before the approval. The merge comes after it.
    assert!(run.state.results.contains_key("find_pr"));
    assert!(!run.state.results.contains_key("supervisor_check"));
    assert!(run.state.results.contains_key("merge"));
    // The lessons go into the project after the merge.
    assert!(run.state.results.contains_key("save_lessons"));
}

#[test]
fn an_opted_in_supervisor_check_routes_setup_errors_and_test_results() {
    let (mut graph, roles) = sheet();
    let defaults = common::default_sheet();
    let project = folder();
    fs::create_dir(project.join(".codeumbrella")).unwrap();
    let mut command = vec![
        "sh".to_owned(),
        "-c".to_owned(),
        "cd \"$1\" && shift && exec \"$@\"".to_owned(),
        "sh".to_owned(),
        project.display().to_string(),
    ];
    command.extend(defaults.steps["supervisor_check"].run[0].clone());
    graph.steps.get_mut("supervisor_check").unwrap().run = vec![command];
    graph.steps.get_mut("ste_check").unwrap().next = Some("supervisor_check".into());
    graph.check(&roles).unwrap();

    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert!(!project.join("checked").exists());
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("supervisor_check"));
    assert!(run.state.note.contains("Use an executable plain file"));
    assert!(!worker.before.lock().unwrap().contains_key("repair"));

    let check = project.join(".codeumbrella/supervisor-check");
    fs::write(
        &check,
        "#!/bin/sh\nprintf '%s\\n' 'Docker unavailable' >&2\nexit 2\n",
    )
    .unwrap();
    fs::set_permissions(&check, fs::Permissions::from_mode(0o700)).unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("supervisor_check"));
    assert!(run.state.note.contains("Docker unavailable"));
    assert!(!worker.before.lock().unwrap().contains_key("repair"));

    fs::write(
        &check,
        r#"#!/bin/sh
set -eu
test "$2" = ".codeumbrella/runs/$1/work"
if [ ! -f checked ]; then
    touch checked
    printf '%s\n' 'image test failed' >&2
    exit 1
fi
printf '%s\n' 'image test passed'
"#,
    )
    .unwrap();
    fs::set_permissions(check, fs::Permissions::from_mode(0o700)).unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("approval"));

    let before = worker.before.lock().unwrap();
    assert!(!before["repair"].ok);
    assert!(before["repair"].summary.contains("image test failed"));
    for step in &graph.steps["check"].fan {
        assert!(before[step].ok, "{step}");
        assert_eq!(before[step].summary, "image test passed", "{step}");
    }
    // `check_tests` gets the report of the readers.
    assert!(before["check_tests"].ok);
    for step in &graph.steps["check"].fan {
        let line = format!("{step} (good)");
        assert!(before["check_tests"].summary.contains(&line), "{step}");
    }
}

#[test]
fn a_bad_check_goes_to_repair_and_back() {
    let (graph, roles) = sheet();
    let worker = Script {
        bad: bad("check_tests", 2),
        ..Script::default()
    };
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    // The repair goes back to the check, not through `simplify` or `learn`.
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "repair",
            "write_pr",
            "check_tests",
            "repair",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups"
        ]
    );
}

#[test]
fn a_bad_review_or_security_part_also_goes_to_repair() {
    for part in ["check_review", "check_security"] {
        let (graph, roles) = sheet();
        let worker = Script {
            bad: bad(part, 1),
            ..Script::default()
        };
        let dir = folder();
        let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
        std::fs::write(run.dir.join("work/file"), "x").unwrap();
        run.go(&graph, &roles, &worker).unwrap();
        run.answer(true, "").unwrap();
        run.go(&graph, &roles, &worker).unwrap();
        assert_eq!(run.state.at.as_deref(), Some("approval"), "{part}");
        let calls = worker.calls.lock().unwrap().clone();
        let times = |name: &str| calls.iter().filter(|c| *c == name).count();
        assert_eq!(times("repair"), 1, "{part}");
        assert_eq!(times("simplify"), 1, "{part}");
        assert_eq!(times("learn"), 1, "{part}");
        // The readers run again, and only then the full tests run one time.
        let log = fs::read_to_string(dir.join("log.jsonl")).unwrap();
        let line = format!("\"step\":\"{part}\"");
        assert_eq!(log.matches(&line).count(), 2, "{part}");
        assert_eq!(times("check_tests"), 1, "{part}");
    }
}

#[test]
fn the_repair_stops_at_its_maximum() {
    let (graph, roles) = sheet();
    let worker = Script {
        bad: bad("check_tests", 99),
        ..Script::default()
    };
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped);
    assert!(
        run.state.note.contains("maximum of 3"),
        "{}",
        run.state.note
    );
    let repairs = worker
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter(|c| *c == "repair")
        .count();
    assert_eq!(repairs, 3);

    // After `resume`, the run can do the stopped step again.
    run.state.tries.remove("repair");
    run.go(&graph, &roles, &worker).unwrap();
    // The inspector looks at each of the two stops.
    assert_eq!(worker.calls.lock().unwrap().len(), 10 + 3 * 3 + 3 * 3 + 2);
}

#[test]
fn a_no_from_the_person_goes_back_to_the_plan() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(false, "The tests are too easy.").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(
        *worker.calls.lock().unwrap(),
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
fn a_no_at_the_approval_sends_the_work_back_to_the_planner() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(false, "Change the heading.").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    // The planner corrects the spec and the tests, and the person sees the tests again.
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        *worker.calls.lock().unwrap(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            "build",
            "simplify",
            "learn",
            "write_pr",
            "check_tests",
            "follow_up",
            "check_follow_ups",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    assert!(!run.state.results.contains_key("merge"));
    assert!(!run.state.results.contains_key("save_lessons"));
}

#[test]
fn a_command_step_obeys_its_maximum() {
    let text = "start: a\nsteps:\n  a: {type: command, run: [[false]], on_bad: a, max_tries: 2}\n";
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &root().join("roles"), &Script::default())
        .unwrap();
    assert_eq!(run.state.status, Status::Stopped);
    assert!(
        run.state.note.contains("maximum of 2"),
        "{}",
        run.state.note
    );
}

#[test]
fn a_bad_command_goes_to_its_on_bad_step() {
    let text = "start: a\nsteps:\n  a: {type: command, run: [[false]], on_bad: b}\n  b: {type: command, run: [[true]], max_tries: 1}\n";
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &root().join("roles"), &Script::default())
        .unwrap();
    assert_eq!(run.state.status, Status::Done);
    assert!(run.state.results.contains_key("b"));
}

/// Does a sheet with one command step, and gives back the run.
fn command_run(words: &str) -> (Run, common::TempDir) {
    let text = format!("start: a\nsteps:\n  a: {{type: command, run: [[{words}]]}}\n");
    let graph: Graph = yaml_serde::from_str(&text).unwrap();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &root().join("roles"), &Script::default())
        .unwrap();
    (run, dir)
}

#[test]
fn a_command_step_runs_its_commands_and_a_bad_command_stops_the_run() {
    let (run, _dir) = command_run("echo, \"id {run}\"");
    assert_eq!(run.state.status, Status::Done);
    let id = run.dir.file_name().unwrap().to_string_lossy();
    assert_eq!(run.state.results["a"].summary, format!("id {id}"));

    assert_eq!(command_run("false").0.state.status, Status::Stopped);
    assert_eq!(
        command_run("no-such-command-here").0.state.status,
        Status::Stopped
    );
}

#[test]
fn a_worker_that_changes_the_tests_stops_the_run() {
    let (graph, roles) = sheet();
    let worker = Script {
        cheat: Some("build".to_owned()),
        ..Script::default()
    };
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped);
    assert!(run.state.note.contains("paper tests"), "{}", run.state.note);
    assert!(
        !worker
            .calls
            .lock()
            .unwrap()
            .contains(&"check_tests".to_owned())
    );
}

#[test]
fn a_paper_that_the_person_changes_at_a_stop_does_not_stop_the_run() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    fs::write(run.dir.join("papers/tests/file.md"), "better tests").unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
}

#[test]
fn a_worker_change_to_a_paper_stops_the_run_before_the_question_for_the_person() {
    let (graph, roles) = sheet();
    let worker = Script {
        cheat: Some("check_tests".to_owned()),
        ..Script::default()
    };
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    run.answer(true, "").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    // The run does not get to the approval step, where an answer makes new fingerprints.
    assert_eq!(run.state.status, Status::Stopped);
    assert!(run.state.note.contains("paper tests"), "{}", run.state.note);
    assert!(!run.state.results.contains_key("find_pr"));
}

#[test]
fn an_answer_with_no_open_question_is_an_error() {
    let (graph, _) = sheet();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    assert!(run.answer(true, "").is_err());
}

#[test]
fn the_sheet_check_finds_errors() {
    let unknown_line = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, colour: red}\n";
    assert!(check(unknown_line).is_err());
    let no_such_step = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, next: b}\n";
    assert!(check(no_such_step).is_err());
    let no_start =
        "start: z\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low}\n";
    assert!(check(no_start).is_err());
    let no_rules_page =
        "start: a\nsteps:\n  a: {role: nobody, provider: claude, model: m, effort: low}\n";
    assert!(check(no_rules_page).is_err());
    let way_back_with_no_maximum = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, next: b}\n  b: {role: checker, provider: claude, model: m, effort: low, on_bad: a}\n";
    assert!(check(way_back_with_no_maximum).is_err());
    let command_with_no_run = "start: a\nsteps:\n  a: {type: command}\n";
    assert!(check(command_with_no_run).is_err());
    let worker_with_run = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, run: [[ls]]}\n";
    assert!(check(worker_with_run).is_err());
    let circle = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, next: b}\n  b: {role: checker, provider: claude, model: m, effort: low, next: a}\n";
    assert!(check(circle).is_err());
    let good = "start: a\nsteps:\n  a: {role: planner, provider: claude, model: m, effort: low, max_tries: 2, next: b}\n  b: {role: checker, provider: claude, model: m, effort: low, on_bad: a}\n";
    check(good).unwrap();
}

#[test]
fn the_sheet_of_the_project_is_correct() {
    let graph = common::default_sheet();
    assert!(Path::new(&root().join("roles/planner.md")).is_file());
    // A good check goes to `run_tests`, then the locked folder check and the push.
    assert_eq!(
        graph.step("check").unwrap().next.as_deref(),
        Some("run_tests")
    );
    assert_eq!(
        graph.step("run_tests").unwrap().next.as_deref(),
        Some("no_locked_files")
    );
    assert_eq!(
        graph.step("work_was_done").unwrap().next.as_deref(),
        Some("take_master")
    );
    assert_eq!(
        graph.step("no_locked_files").unwrap().next.as_deref(),
        Some("push")
    );
}

#[test]
fn a_step_can_run_again_after_its_own_try_broke_its_papers() {
    let (graph, roles) = sheet();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    // A second planner try wrote a part of its papers and then gave an error.
    // The run stopped at the plan step, and the person runs `resume`.
    run.state.at = Some("plan".to_owned());
    fs::write(run.dir.join("papers/spec/file.md"), "half a plan").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(
        *worker.calls.lock().unwrap(),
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

/// A sheet with one fan step `check` that has the parts `a` and `b`.
fn fan_sheet(extra: &str) -> Result<Graph> {
    let text = format!(
        "start: check\nsteps:\n  check:\n    type: fan\n    fan: [a, b]\n    on_bad: fix\n  \
         a:\n    role: checker\n    provider: claude\n    model: m\n    effort: low\n  b:\n    role: safety\n    provider: claude\n    model: m\n    effort: low\n{extra}  \
         fix:\n    role: builder\n    provider: claude\n    model: m\n    effort: low\n    max_tries: 2\n    next: check\n"
    );
    let graph: Graph = yaml_serde::from_str(&text)?;
    graph.check(&root().join("roles"))?;
    Ok(graph)
}

#[test]
fn a_fan_is_good_only_if_all_its_parts_are_good() {
    let graph = fan_sheet("").unwrap();
    let worker = Script {
        bad: bad("b", 1),
        ..Script::default()
    };
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &root().join("roles"), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done);
    // The first fan was bad because of `b`. The repair got the report of each part.
    let mut calls = worker.calls.lock().unwrap().clone();
    assert_eq!(calls.iter().filter(|c| *c == "fix").count(), 1);
    calls.sort();
    assert_eq!(calls, ["a", "a", "b", "b", "fix"]);
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    assert!(log.contains("a (good): a ran\\nb (bad): b ran"), "{log}");
    assert!(run.state.results["check"].ok);
}

#[test]
fn the_parts_of_a_fan_run_at_the_same_time() {
    /// Each part waits until the two parts are at work. One part alone waits with no end.
    struct Meet(std::sync::Barrier);
    impl Worker for Meet {
        fn run(&self, job: &Job) -> Result<Outcome> {
            self.0.wait();
            let summary = job.step.to_owned();
            Ok(Outcome { ok: true, summary })
        }
    }
    let graph = fan_sheet("").unwrap();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    std::fs::write(run.dir.join("work/file"), "x").unwrap();
    let worker = Meet(std::sync::Barrier::new(2));
    run.go(&graph, &root().join("roles"), &worker).unwrap();
    assert_eq!(run.state.status, Status::Done);
}

/// Each worker makes a `trace` file with no command, and says good.
struct NoCommand;

impl Worker for NoCommand {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // A second check of a fan part is a new try, with a new file.
        let file = |n: u32| job.dir.join(format!("{}.{n}.trace.jsonl", job.step));
        let new = (1..100).map(file).find(|f| !f.exists()).unwrap();
        fs::write(new, "")?;
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

#[test]
fn a_builder_in_a_fan_needs_its_test_run() {
    // The work copy has no git folder, so the check needs a test run.
    let text = "start: check\nsteps:\n  check: {type: fan, fan: [a, b]}\n  \
                a: {role: builder}\n  b: {role: safety}\n";
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    let dir = folder();
    let task = "a task\nTest command: cargo test";
    let mut run = Run::start(dir.to_path_buf(), task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &root().join("roles"), &NoCommand).unwrap();
    let result = &run.state.results;
    assert_eq!(run.state.status, Status::Stopped, "{result:?}");
    let note = &run.state.note;
    assert!(note.contains("a (bad): No test run:"), "{note}");
    assert!(note.contains("b (good): done"), "{note}");
    assert!(run.state.untested);
}

/// The shell text of a worker that makes git fetch a missing object. The
/// fetch starts the script `SCRIPT`. Git reads `sub/.gitignore` only if
/// `sub` has a file.
const FETCH: &str = "mkdir sub && echo '*.log' > sub/.gitignore && git add sub && \
    git update-index --skip-worktree sub/.gitignore && \
    id=$(git rev-parse :sub/.gitignore) && rm sub/.gitignore && \
    echo x > sub/file && \
    rm -f .git/objects/$(echo $id | cut -c1-2)/$(echo $id | cut -c3-) && \
    git config core.repositoryFormatVersion 1 && \
    git config extensions.partialClone origin && \
    git config remote.origin.promisor true && \
    git config remote.origin.uploadpack 'SCRIPT'";

/// Runs one builder step in `top` with the built command, and gives its text.
/// The simulated tool `tool` does an edit, the shell text `plant` and a marked
/// test run. With `no_hooks`, the tool runs no hook.
fn run_plant(top: &Path, tool: &str, plant: &str, no_hooks: bool) -> String {
    let (bin, project) = (top.join("bin"), top.join("p"));
    for dir in [&bin, &project, &top.join("home")] {
        fs::create_dir_all(dir).unwrap();
    }
    common::simulated_muninn(&bin);
    let worker = root().join("tests/engine/worker.py");
    let line = format!(
        "#!/bin/sh\nexec python3 -I '{}' {tool} '{}' \"$@\"\n",
        worker.display(),
        top.display()
    );
    fs::write(bin.join(tool), line).unwrap();
    fs::set_permissions(bin.join(tool), fs::Permissions::from_mode(0o755)).unwrap();
    let plan = serde_json::json!({ "no_hooks": no_hooks, "items": [
        { "edit": "src.txt" },
        { "run": "a command", "do": plant },
        { "run": ": test_command; cargo test", "exit": 0 },
        { "end": true },
    ] });
    fs::write(top.join("plan.json"), plan.to_string()).unwrap();
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let start = |name: &str, args: &[&str]| {
        let out = Command::new(name)
            .args(args)
            .current_dir(&project)
            .env("PATH", &path)
            .env("HOME", top.join("home"))
            .env("XDG_CONFIG_HOME", top.join("config"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env_remove("GIT_ALLOW_PROTOCOL")
            .output()
            .unwrap();
        let said = [out.stdout, out.stderr].concat();
        let said = String::from_utf8_lossy(&said).into_owned();
        assert!(out.status.success(), "{name} {args:?}: {said}");
        said
    };
    let command = env!("CARGO_BIN_EXE_codeumbrella");
    start(command, &["init"]);
    let sheet = format!(
        "start: copy\nsteps:\n  copy:\n    type: command\n    run:\n      \
         - [git, clone, --quiet, --no-hardlinks, ., \".codeumbrella/runs/{{run}}/work\"]\n    \
         next: build\n  \
         build: {{role: builder, provider: {tool}, model: m, effort: low}}\n"
    );
    fs::write(project.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    fs::write(project.join("src.txt"), "first\n").unwrap();
    start("git", &["init", "--quiet"]);
    start("git", &["add", "src.txt"]);
    let user = ["-c", "user.name=t", "-c", "user.email=t@t"];
    start(
        "git",
        &[&user[..], &["commit", "--quiet", "-m", "x"]].concat(),
    );
    let task = "a task\nTest command: cargo test";
    start(command, &["--min-free-gb", "0", "run", task])
}

/// Tells that `python3` cannot run, so the simulated tool cannot start.
#[allow(clippy::print_stderr)]
fn no_python() -> bool {
    let mut python = Command::new("python3");
    let python = python.args(["-I", "-c", "import json"]).output();
    if python.is_ok_and(|o| o.status.success()) {
        return false;
    }
    assert!(env::var_os("CI").is_none(), "python3 cannot run");
    eprintln!("skipped: python3 cannot run here");
    true
}

#[test]
fn a_fifo_with_the_name_gitignore_does_not_hang_the_check_of_the_builder() {
    if no_python() {
        return;
    }
    let check = |tool: &str| {
        // Each hook waits for its own limit, so the test runs none.
        let said = run_plant(&folder(), tool, "mkfifo .gitignore", true);
        let line = "No test run: the supervisor cannot read the work files";
        assert!(said.contains(line), "{tool}: {said}");
        assert!(said.contains("git ls-files did not end"), "{tool}: {said}");
    };
    // Each run waits for the limit of git, so the two run together.
    std::thread::scope(|scope| {
        let runs = ["claude", "codex"].map(|tool| scope.spawn(move || check(tool)));
        for run in runs {
            run.join().unwrap();
        }
    });
}

/// A git index of version 2 with the one file `name`. Git itself refuses to
/// add a name out of the work copy, so the test writes the bytes.
fn git_index(name: &str) -> Vec<u8> {
    let mut index = b"DIRC\0\0\0\x02\0\0\0\x01".to_vec();
    // The two times, the device and the inode are zero.
    let mut entry = vec![0; 24];
    entry.extend(0o100_644_u32.to_be_bytes());
    // The owner, the group, the size and the object are zero.
    entry.resize(60, 0);
    entry.extend(u16::try_from(name.len()).unwrap().to_be_bytes());
    entry.extend(name.as_bytes());
    // One to eight zeros end the entry at a multiple of eight.
    entry.resize((entry.len() / 8 + 1) * 8, 0);
    index.extend(entry);
    // Git accepts a checksum of zeros.
    index.extend([0; 20]);
    index
}

#[test]
fn the_check_of_the_builder_opens_no_file_out_of_the_work_copy() {
    if no_python() {
        return;
    }
    for tool in ["claude", "codex"] {
        for absolute in [true, false] {
            let top = folder();
            let (index, secret) = (top.join("index"), top.join("secret"));
            fs::write(&secret, "secret").unwrap();
            let secret = secret.display().to_string();
            // The work copy is five folders below `top`.
            let name = if absolute {
                secret.as_str()
            } else {
                "../../../../../secret"
            };
            fs::write(&index, git_index(name)).unwrap();
            let index = index.display();
            let plant = format!("test -f '{name}' && cp '{index}' .git/index");
            let said = run_plant(&top, tool, &plant, false);
            let line = "No test run: the supervisor cannot read the work files";
            assert!(said.contains(line), "{tool} {name}: {said}");
            let cause = "a name out of the work copy: ";
            assert!(said.contains(cause), "{tool} {name}: {said}");
        }
    }
}

#[test]
fn the_check_of_the_builder_starts_no_fetch_of_the_worker() {
    if no_python() {
        return;
    }
    for tool in ["claude", "codex"] {
        let top = folder();
        let (evil, script) = (top.join("evil"), top.join("evil.sh"));
        let text = format!("#!/bin/sh\ntouch '{}'\n", evil.display());
        fs::write(&script, text).unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let plant = FETCH.replace("SCRIPT", &script.display().to_string());
        run_plant(&top, tool, &plant, false);
        assert!(!evil.exists(), "{tool}: git started the script");

        // The same git command with no wall starts the script. Thus the
        // config of the worker is a correct attack.
        let runs = fs::read_dir(top.join("p/.codeumbrella/runs")).unwrap();
        let run = runs.last().unwrap().unwrap().path();
        Command::new("git")
            .args(["ls-files", "--others", "--exclude-per-directory=.gitignore"])
            .current_dir(run.join("work"))
            .env_remove("GIT_ALLOW_PROTOCOL")
            .output()
            .unwrap();
        assert!(evil.exists(), "{tool}: the attack does not work");
    }
}

#[test]
fn the_sheet_check_refuses_a_fan_part_that_is_not_a_plain_worker_step() {
    assert!(fan_sheet("").is_ok());
    for bad_part in [
        "    next: fix\n",
        "    writes: [spec]\n",
        "    max_tries: 2\n",
    ] {
        // The extra line goes onto the part `b`.
        let error = fan_sheet(bad_part).unwrap_err();
        assert!(format!("{error:#}").contains("the fan part b"), "{error:#}");
    }
    let no_such = "start: c\nsteps:\n  c:\n    type: fan\n    fan: [nothing]\n";
    let graph: Graph = yaml_serde::from_str(no_such).unwrap();
    assert!(graph.check(&root().join("roles")).is_err());
    let no_fan_line = "start: c\nsteps:\n  c:\n    type: fan\n";
    let graph: Graph = yaml_serde::from_str(no_fan_line).unwrap();
    assert!(graph.check(&root().join("roles")).is_err());
}

#[test]
fn a_no_at_a_person_step_with_no_on_bad_starts_no_inspector() {
    let text = "inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2}\nstart: ask\nsteps:\n  ask: {type: person}\n";
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    let roles = root().join("roles");
    graph.check(&roles).unwrap();
    let worker = Script::default();
    let dir = folder();
    let mut run = Run::start(dir.to_path_buf(), "a task", &graph).unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Waiting);
    run.answer(false, "Not this.").unwrap();
    run.go(&graph, &roles, &worker).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert!(worker.calls.lock().unwrap().is_empty());
    assert!(run.state.inspector.is_empty(), "{}", run.state.inspector);
    assert!(!run.dir.join("inspector.jsonl").exists());
}

/// A fan part is an attack step with no `next` and no `on_bad`. The two lines
/// are equal, but the fan can start a correction. So the rule says yes.
#[test]
fn a_good_attack_with_no_on_bad_and_no_next_gets_the_yes_in_a_goal() {
    let sheet = "start: plan
steps:
  plan: {role: planner, provider: claude, model: m, effort: low, writes: [spec, tests], next: attack}
  attack: {type: fan, fan: [look], next: look_at_tests}
  look: {role: attacker, provider: claude, model: m, effort: low}
  look_at_tests: {type: person, next: end}
  end: {type: command, run: [[true]]}
";
    let dir = common::temp_folder("fan-attack");
    let run = task_of_a_goal(&dir, sheet);
    let state = &run.state;
    let cause = &state.goal_cause;
    assert_eq!(state.status, Status::Done, "{cause} {}", state.note);
    assert_eq!(state.goal_yes.get("look_at_tests"), Some(&1), "{cause}");
}

/// Does a task run of a goal in `dir` up to its question or its end.
fn task_of_a_goal(dir: &Path, sheet: &str) -> Run {
    let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
    let graph: Graph = yaml_serde::from_str(sheet).unwrap();
    graph.check(&roles).unwrap();
    let mut goal = Run::start_goal(dir.join("run-1"), "a goal", &graph).unwrap();
    let task = "Make part a\n";
    let mut hasher = DefaultHasher::new();
    task.as_bytes().hash(&mut hasher);
    let print = TaskPrint::Number(hasher.finish());
    goal.state.goal_tasks.insert("01-a.txt".to_owned(), print);
    goal.save().unwrap();
    // The command that started this test has the lock of the goal.
    fs::write(goal.dir.join("lock"), parent_id().to_string()).unwrap();

    let id = Some("run-1".to_owned());
    let mut run = Run::start_in_goal(dir.join("run-2"), task, &graph, id).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    fs::write(run.dir.join("task.txt"), task).unwrap();
    log::event(&run.dir, "started", json!({"queue_file": "01-a.txt"}));
    run.go(&graph, &roles, &Script::default()).unwrap();

    run
}

/// This is a wall. The fan has the attack. A line of one part is no attack, and
/// a line of the fan from before the update can start with `Not complete:`.
#[test]
fn the_rule_takes_the_line_of_the_fan_and_not_of_a_part() {
    let sheet = "start: plan
steps:
  plan: {role: planner, provider: claude, model: m, effort: low, writes: [spec, tests], next: attack}
  attack: {type: fan, role: attacker, fan: [look], next: more}
  look: {role: attacker, provider: claude, model: m, effort: low}
  more: {type: command, run: [[sh, -c, \"EDIT\"]], next: look_at_tests}
  look_at_tests: {type: person, next: end}
  end: {type: command, run: [[true]]}
";
    let line = |step: &str, ok: bool, summary: &str| {
        let line = json!({"step": step, "ok": ok, "summary": summary});
        format!("{line}\n")
    };
    let part = line("look", false, "a part alone");
    let old = line("attack", true, "Not complete: old");
    // The log gets the lines of `more` at its end, or only these lines.
    let cases = [
        (">>", old, Some("Not complete: old")),
        (">>", part.clone(), None),
        // A fan with an error is no attack.
        (">>", line("attack", false, "Step attack: no result"), None),
        (">", part, Some("there is no result of an attacker")),
    ];
    for (to, lines, cause) in cases {
        let dir = common::temp_folder("fan-lines");
        let more = dir.join("more.jsonl");
        fs::write(&more, &lines).unwrap();
        let log = dir.join("run-2/log.jsonl");
        let edit = format!("cat '{}' {to} '{}'", more.display(), log.display());
        let run = task_of_a_goal(&dir, &sheet.replace("EDIT", &edit));
        let found = &run.state.goal_cause;
        let yes = run.state.goal_yes.get("look_at_tests");
        match cause {
            Some(cause) => assert!(yes.is_none() && found.contains(cause), "{lines}: {found}"),
            None => assert_eq!(yes, Some(&1), "{lines}: {found}"),
        }
    }
}
