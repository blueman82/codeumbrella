//! Tests of the rules that make a run faster, with no weaker check: the whole
//! test command of a checker, the kept results of a fan after a change of one
//! paper, and `skip_if` of a worker step. A simulated worker. No AI.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

const ID: &str = "run-1796000000-0001";
const TASK: &str = "Fix it.\nTest command: cargo fmt --check && cargo test --offline";

/// A checker with the check of the whole test command.
const CHECK: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true, full_tests: true}
";

/// A fan, then a repair. `repair` and `write` write their paper.
const FAN: &str = r"start: first
steps:
  first: {role: writer, provider: claude, model: m, effort: low, writes: [pr, lessons], next: check}
  check:
    type: fan
    fan: [tests, review, safety]
    keep_if_only: [pr]
    on_bad: repair
  tests: {role: checker, provider: claude, model: m, effort: low}
  review: {role: reviewer, provider: claude, model: m, effort: low, reads: [pr]}
  safety: {role: safety, provider: claude, model: m, effort: low}
  repair: {role: builder, provider: claude, model: m, effort: low, writes: [pr, lessons], max_tries: 1, next: check}
";

/// What the step `repair` changes.
#[derive(Clone, Copy, PartialEq)]
enum Change {
    Text,
    Code,
    Commit,
    Lessons,
    Nothing,
}

struct Sim {
    change: Change,
    /// The marked commands of a checker, each with its exit code.
    commands: Vec<(&'static str, i64)>,
    steps: Mutex<Vec<String>>,
    /// A file that the step `tests` writes, as a parallel run can.
    marker: Option<PathBuf>,
}

impl Sim {
    fn new(change: Change, commands: &[(&'static str, i64)]) -> Self {
        Self {
            change,
            commands: commands.to_vec(),
            steps: Mutex::default(),
            marker: None,
        }
    }
}

impl Worker for Sim {
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let shells = self.commands.iter().map(|(text, code)| Shell {
            command: format!(": test_command; {text}"),
            exit: Some(*code),
            hidden: None,
        });
        let numbers = Numbers {
            shells: Some(shells.collect()),
            ..Numbers::default()
        };
        (self.run(job), numbers)
    }

    fn run(&self, job: &Job) -> Result<Outcome> {
        let count = {
            let mut steps = self.steps.lock().unwrap();
            steps.push(job.step.to_owned());
            steps.iter().filter(|s| *s == job.step).count()
        };
        let paper =
            |name: &str, text: &str| fs::write(job.dir.join("papers").join(name).join("x"), text);
        let work = job.dir.join("work");
        if job.step == "first" {
            paper("pr", "one")?;
            paper("lessons", "one")?;
        }
        if job.step == "repair" {
            let lessons = if self.change == Change::Lessons {
                "two"
            } else {
                "one"
            };
            paper("lessons", lessons)?;
            paper(
                "pr",
                if self.change == Change::Nothing {
                    "one"
                } else {
                    "two"
                },
            )?;
            if self.change == Change::Code {
                fs::write(work.join("file"), "two")?;
            }
            if self.change == Change::Commit {
                git(
                    &work,
                    &["commit", "--quiet", "--allow-empty", "-m", "again"],
                );
            }
        }
        if let Some(marker) = self.marker.as_ref().filter(|_| job.step == "tests") {
            fs::write(marker, "")?;
        }
        // `tests` is bad one time.
        Ok(Outcome {
            ok: !(job.step == "tests" && count == 1),
            summary: "said".to_owned(),
        })
    }
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap();
    assert!(done.success(), "git {args:?}");
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn graph(text: &str) -> Graph {
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&root().join("roles")).unwrap();
    graph
}

/// Runs `sheet` in a project with two test targets. `script`: the project has
/// the script `test-cover`.
fn go(sheet: &str, sim: &Sim, script: bool) -> (Run, common::TempDir) {
    go_with(sheet, sim, script, |_| {})
}

/// As `go`. `change` gets the project folder before the run.
fn go_with(
    sheet: &str,
    sim: &Sim,
    script: bool,
    change: impl FnOnce(&Path),
) -> (Run, common::TempDir) {
    go_for(TASK, sheet, sim, script, change)
}

/// As `go_with`, for the task text `task`.
fn go_for(
    task: &str,
    sheet: &str,
    sim: &Sim,
    script: bool,
    change: impl FnOnce(&Path),
) -> (Run, common::TempDir) {
    let top = common::temp_folder("speed");
    let graph = graph(sheet);
    let project = top.join(".codeumbrella");
    fs::create_dir_all(project.join("runs")).unwrap();
    if script {
        fs::copy(
            root().join("scripts/test-cover"),
            project.join("test-cover"),
        )
        .unwrap();
    }
    let mut run = Run::start(project.join("runs").join(ID), task, &graph).unwrap();
    let work = run.dir.join("work");
    fs::create_dir_all(work.join("tests/b")).unwrap();
    for name in ["Cargo.toml", "file", "tests/a.rs", "tests/b/main.rs"] {
        fs::write(work.join(name), "").unwrap();
    }
    git(&work, &["init", "--quiet"]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "--quiet", "-m", "x"]);
    change(&top);
    run.go(&graph, &root().join("roles"), sim).unwrap();
    (run, top)
}

fn check(commands: &[(&'static str, i64)], script: bool) -> Status {
    let sim = Sim::new(Change::Nothing, commands);
    go(CHECK, &sim, script).0.state.status
}

const FMT: (&str, i64) = ("cargo fmt --check", 0);
const A: (&str, i64) = ("cargo test --offline --test a", 0);
const B: (&str, i64) = ("cargo test --offline --test b", 0);

#[test]
fn a_checker_needs_each_part_of_the_test_command_in_full() {
    assert_eq!(
        check(&[FMT, ("cargo test --offline", 0)], true),
        Status::Done
    );
    assert_eq!(check(&[FMT, A, B], true), Status::Done);
    for part in [
        vec![FMT, A],
        vec![A, B],
        vec![FMT, A, ("cargo test --offline --test b one_name", 0)],
        vec![FMT, ("cargo test --offline -- --ignored", 0)],
    ] {
        assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
    }
    // With no script, the check is as before.
    assert_eq!(check(&[FMT, A], false), Status::Done);
}

/// The steps after the repair.
fn after_repair(change: Change) -> Vec<String> {
    let sim = Sim::new(change, &[]);
    let (_run, _top) = go(FAN, &sim, false);
    let mut steps = sim.steps.lock().unwrap().clone();
    let at = steps.iter().position(|s| s == "repair").unwrap();
    let mut after = steps.split_off(at + 1);
    after.sort();
    after
}

#[test]
fn only_a_change_of_the_text_paper_keeps_the_good_results() {
    // `review` reads the paper, so it looks again.
    assert_eq!(after_repair(Change::Text), ["review", "tests"]);
    for change in [
        Change::Code,
        Change::Commit,
        Change::Lessons,
        Change::Nothing,
    ] {
        assert_eq!(after_repair(change), ["review", "safety", "tests"]);
    }
}

#[test]
fn a_worker_step_with_a_good_skip_if_starts_no_worker() {
    let sheet = |command: &str| {
        format!(
            "start: a\nsteps:\n  a: {{role: checker, provider: claude, model: m, effort: low, skip_if: [[{command}]]}}\n"
        )
    };
    for (command, starts) in [("'true'", 0), ("'false'", 1)] {
        let sim = Sim::new(Change::Nothing, &[]);
        let (run, _top) = go(&sheet(command), &sim, false);
        assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
        assert_eq!(sim.steps.lock().unwrap().len(), starts, "{command}");
    }
}

/// The summary of the checker in the log of the run.
fn summary(run: &Run) -> String {
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let line: serde_json::Value = serde_json::from_str(log.lines().next_back().unwrap()).unwrap();
    line["summary"].as_str().unwrap().to_owned()
}

#[test]
fn a_broken_script_is_not_read_as_a_partial_run() {
    let crash = "#!/bin/sh\necho boom-cause >&2\nexit 1\n";
    // The first script cannot start: it has no `x` mode.
    for (text, mode, cause) in [(crash, 0o644, "ermission"), (crash, 0o755, "boom-cause")] {
        let sim = Sim::new(Change::Nothing, &[FMT, A, B]);
        let (run, _top) = go_with(CHECK, &sim, false, |top| {
            let script = top.join(".codeumbrella/test-cover");
            fs::write(&script, text).unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(mode)).unwrap();
        });
        assert_eq!(run.state.status, Status::Stopped);
        let said = summary(&run);
        assert!(said.contains("test-cover` did not work"), "{said}");
        assert!(said.contains(cause), "{said}");
        assert!(!said.contains("does not count"), "{said}");
    }
}

#[test]
fn the_message_tells_why_runs_in_parts_cannot_count() {
    let sim = Sim::new(Change::Nothing, &[FMT, A, B]);
    let (run, _top) = go_with(CHECK, &sim, true, |top| {
        let manifest = top
            .join(".codeumbrella/runs")
            .join(ID)
            .join("work/Cargo.toml");
        fs::write(manifest, "[workspace]\n").unwrap();
    });
    let said = summary(&run);
    assert!(said.contains("[workspace]"), "{said}");
}

#[test]
fn a_run_out_of_the_root_does_not_count() {
    for part in [
        "cd sub && cargo test --offline",
        "(cd sub && cargo test --offline)",
        "pushd sub; cargo test --offline",
        "cargo test --offline --manifest-path sub/Cargo.toml",
    ] {
        assert_eq!(check(&[FMT, (part, 0)], true), Status::Stopped, "{part}");
    }
}

#[test]
fn a_step_with_a_bad_try_does_not_skip() {
    let kept = common::temp_folder("speed-marker");
    let marker = kept.join("marker");
    let sheet = format!(
        "start: tests\nsteps:\n  tests: {{role: checker, provider: claude, model: m, effort: low, on_bad: tests, max_tries: 2, skip_if: [[test, -e, '{}']]}}\n",
        marker.display()
    );
    let mut sim = Sim::new(Change::Nothing, &[]);
    sim.marker = Some(marker);
    let (run, _top) = go(&sheet, &sim, false);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(sim.steps.lock().unwrap().len(), 2);
}

#[test]
fn a_kept_result_has_a_line_in_the_log() {
    let sim = Sim::new(Change::Text, &[]);
    let (run, _top) = go(FAN, &sim, false);
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let lines = log.lines().filter(|l| l.contains("\"safety\""));
    let lines: Vec<&str> = lines.collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(lines[1].contains("Kept from the check before"), "{log}");
}

const WHOLE: (&str, i64) = ("cargo test --offline", 0);
/// A command that names no target of the project.
const NOPE: (&str, i64) = ("cargo test --offline --test nope", 101);
/// A bad run of a target that exists.
const BAD_B: (&str, i64) = ("cargo test --offline --test b", 101);
/// Commands that start no test, because a target name is incorrect or missing.
const WRONG: [&str; 6] = [
    "cargo test --offline --test nope",
    "cargo test --offline --test=nope",
    "cargo test --offline --test nope one_name -- --exact",
    "cargo test --offline --test a --test nope",
    "cargo test --offline --test",
    "cargo test --offline --test 2>&1",
];

/// A bad run of a target that exists stays bad, also with good runs before it
/// or after it. So a test with a random result does not become good.
#[test]
fn a_bad_run_of_a_target_that_exists_stays_bad_after_good_runs() {
    let bad = [
        "cargo test --offline --test a",
        "cargo test --offline --test b",
        "cargo test --offline",
        "cargo test --offline --test a --test nope --test b one_name && cargo test --offline --test a",
        // The name of a target that the script cannot read as one.
        "cargo test --offline --test \"a\"",
        "cargo test --offline --test 'a'",
        "cargo test --offline --test=\"a\"",
        "cargo test --offline --test a*",
        "cargo test --offline --test $T",
        // After `--`, the word goes to the tests, and they run.
        "cargo test --offline -- --test one_name",
        "cargo test --offline # --test nope",
        // A word that the script does not know.
        "cargo test --offline -p other --test nope",
        "cargo test --offline --manifest-path x/Cargo.toml --test nope",
        // A different command in the same line.
        "cargo test --offline && cargo test --offline --test nope",
        "cd sub && cargo test --offline --test nope",
        // With `--tests`, `cargo` runs each test target and reads no name.
        "cargo test --offline --tests --test nope",
        "cargo test --offline --test nope --tests",
        "cargo test --offline --tests --test=nope",
        // A `--test` with no name, next to a target that exists.
        "cargo test --offline --test --test b",
        "cargo test --offline --test -q --test b",
        "cargo test --offline --test b --test",
        "cargo test --offline --test=b --test",
        "cargo test --offline --test --test=b",
        // The shell removes `2>&1`, so `cargo` does not see it.
        "cargo test --offline --test 2>&1 --test b",
    ];
    for command in bad {
        let run = (command, 101);
        for part in [[FMT, run, WHOLE], [FMT, WHOLE, run]] {
            assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
        }
    }
}

/// `--all-targets` includes `--tests`. The script knows this word only if the
/// test command of the task has it.
#[test]
fn a_bad_run_of_all_targets_stays_bad_with_a_wrong_name() {
    let task = "Fix it.\nTest command: cargo test --offline --all-targets";
    let whole: (&str, i64) = ("cargo test --offline --all-targets", 0);
    let run = ("cargo test --offline --all-targets --test nope", 101);
    for (part, status) in [
        (vec![whole], Status::Done),
        (vec![run, whole], Status::Stopped),
        (vec![whole, run], Status::Stopped),
    ] {
        let sim = Sim::new(Change::Nothing, &part);
        let (found, _top) = go_for(task, CHECK, &sim, true, |_| {});
        assert_eq!(found.state.status, status, "{part:?}");
    }
}

/// With these words, `cargo` looks for the name before it starts a test.
#[test]
fn a_wrong_name_next_to_a_different_target_word_starts_no_test() {
    for command in [
        "cargo test --offline --lib --test nope",
        "cargo test --offline --bins --test nope",
        "cargo test --offline --doc --test nope",
        "cargo test --offline --examples --test nope",
    ] {
        let bad = (command, 101);
        for part in [[FMT, bad, WHOLE], [FMT, WHOLE, bad]] {
            assert_eq!(check(&part, true), Status::Done, "{part:?}");
        }
    }
}

/// Such a command starts no test. So the good runs before it and after it
/// count together.
#[test]
fn a_command_that_names_no_target_is_good_in_each_position() {
    for command in WRONG {
        let bad = (command, 101);
        for part in [
            vec![FMT, bad, A, B],
            vec![FMT, A, bad, B],
            vec![FMT, A, B, bad],
            vec![FMT, bad, WHOLE],
            vec![FMT, WHOLE, bad],
        ] {
            assert_eq!(check(&part, true), Status::Done, "{part:?}");
        }
    }
    // Three such commands in one list.
    assert_eq!(check(&[NOPE, FMT, A, NOPE, B, NOPE], true), Status::Done);
}

#[test]
fn a_command_that_names_no_target_replaces_no_good_run() {
    for part in [
        vec![FMT, NOPE, A],
        vec![FMT, A, NOPE],
        vec![FMT, B, NOPE, B],
        vec![A, NOPE, B],
    ] {
        assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
    }
    for command in WRONG {
        let bad = (command, 101);
        let part = [FMT, bad, A];
        assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
        // With no script, the supervisor cannot know the targets.
        for part in [
            vec![FMT, bad, WHOLE],
            vec![FMT, A, bad, B],
            vec![FMT, WHOLE, bad],
        ] {
            assert_eq!(check(&part, false), Status::Stopped, "{part:?}");
        }
    }
    // The shell could not start it, or a signal killed it.
    for code in [126, 127, 137] {
        let killed = (NOPE.0, code);
        for part in [[FMT, killed, WHOLE], [FMT, WHOLE, killed]] {
            assert_eq!(check(&part, true), Status::Stopped, "{part:?}");
        }
    }
}

/// The list also has a command that names no target. The message names the bad
/// run of the target, because that run is the cause.
#[test]
fn a_bad_run_of_a_target_stays_bad_next_to_a_wrong_name() {
    for part in [
        vec![FMT, NOPE, A, BAD_B, B],
        vec![FMT, A, NOPE, BAD_B, B],
        vec![FMT, A, B, NOPE, BAD_B],
        vec![FMT, BAD_B, NOPE, A, B],
        vec![FMT, BAD_B, WHOLE, NOPE],
    ] {
        let sim = Sim::new(Change::Nothing, &part);
        let (run, _top) = go(CHECK, &sim, true);
        assert_eq!(run.state.status, Status::Stopped, "{part:?}");
        let said = summary(&run);
        assert!(said.contains("Exit code 101:"), "{part:?} {said}");
        assert!(said.contains(BAD_B.0), "{part:?} {said}");
    }
    // The target has no good run.
    assert_eq!(check(&[FMT, A, NOPE, BAD_B], true), Status::Stopped);
}

/// A simulated script gives the same exit status for each question.
#[test]
fn only_the_exit_status_4_of_the_script_makes_a_bad_command_good() {
    for (code, status) in [
        (0, Status::Stopped),
        (1, Status::Stopped),
        (3, Status::Stopped),
        (4, Status::Done),
    ] {
        let sim = Sim::new(Change::Nothing, &[FMT, A, NOPE, B]);
        let (run, _top) = go_with(CHECK, &sim, false, |top| {
            let script = top.join(".codeumbrella/test-cover");
            fs::write(&script, format!("#!/bin/sh\nexit {code}\n")).unwrap();
            fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        });
        assert_eq!(run.state.status, status, "exit status {code}");
    }
}

/// The script does not know each target of this project.
#[test]
fn a_wrong_target_stays_bad_if_the_script_cannot_know_the_targets() {
    for part in [[FMT, NOPE, WHOLE], [FMT, WHOLE, NOPE]] {
        let sim = Sim::new(Change::Nothing, &part);
        let (run, _top) = go_with(CHECK, &sim, true, |top| {
            let work = top.join(".codeumbrella/runs").join(ID).join("work");
            fs::write(work.join("Cargo.toml"), "[[test]]\n").unwrap();
        });
        assert_eq!(run.state.status, Status::Stopped, "{part:?}");
    }
}

/// Runs the commands `part` in a project with a package below the root. That
/// package has the test target `nope` in `file`.
fn check_below(file: &str, part: &[(&'static str, i64)]) -> Status {
    let sim = Sim::new(Change::Nothing, part);
    let (run, _top) = go_with(CHECK, &sim, true, |top| {
        let work = top.join(".codeumbrella/runs").join(ID).join("work/sub");
        let path = work.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
        // Only a file with a different name needs its line in `Cargo.toml`.
        let named = if file.ends_with("other.rs") {
            "nope"
        } else {
            "x"
        };
        let text = format!("[[test]]\nname = \"{named}\"\n");
        fs::write(work.join("Cargo.toml"), text).unwrap();
    });
    run.state.status
}

/// A checker can go into a package below the root first. The supervisor does
/// not see that, so a target of that package is a target that exists.
#[test]
fn a_bad_run_of_a_target_of_a_package_below_the_root_stays_bad() {
    for file in ["tests/nope.rs", "tests/nope/main.rs", "other.rs"] {
        for part in [[FMT, NOPE, WHOLE], [FMT, WHOLE, NOPE]] {
            let status = check_below(file, &part);
            assert_eq!(status, Status::Stopped, "{file} {part:?}");
        }
    }
}
