//! Tests of the step `clean_up`: the default sheet, runs with the built
//! command in a temp project. No Claude, no Codex and
//! no `gh`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The first command of the step `clean_up`.
const CLEAN: [&str; 4] = [
    "rm",
    "-rf",
    ".codeumbrella/runs/{run}/work",
    ".codeumbrella/runs/{run}/clean",
];

/// The folder of a different run in a test project.
const OTHER: &str = ".codeumbrella/runs/run-other";

/// A command that makes the folder `clean` of the run.
const MAKE_CLEAN: [&str; 2] = ["mkdir", ".codeumbrella/runs/{run}/clean"];

/// A command that makes the file `new-work.bundle` of the run.
const MAKE_BUNDLE: [&str; 2] = ["touch", ".codeumbrella/runs/{run}/new-work.bundle"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &roles()).unwrap()
}

/// The default sheet. Each command step gets a command that does nothing.
fn quiet_sheet() -> Graph {
    let mut graph = default_sheet();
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
    common::temp_folder("clean")
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

/// True if a step of the sheet goes to `to`: by `next` or by `on_bad`.
fn goes_to(graph: &Graph, from: &str, to: &str) -> bool {
    let step = graph.step(from).unwrap();
    let target = Some(to.to_owned());
    step.next == target || step.on_bad == target
}

#[test]
fn save_lessons_goes_to_clean_up_and_the_run_ends_after_it() {
    let graph = default_sheet();
    let merge = graph.step("merge").unwrap();
    assert_eq!(merge.next.as_deref(), Some("wait_for_merge"));
    let wait = graph.step("wait_for_merge").unwrap();
    assert_eq!(wait.next.as_deref(), Some("save_lessons"));
    let save = graph.step("save_lessons").unwrap();
    assert_eq!(save.next.as_deref(), Some("tidy_lessons"));
    let tidy = graph.step("tidy_lessons").unwrap();
    assert_eq!(tidy.next.as_deref(), Some("queue_follow_ups"));
    assert!(save.on_bad.is_none(), "{:?}", save.on_bad);
    let clean = graph.step("clean_up").unwrap();
    assert_eq!(clean.kind, Kind::Command);
    assert_eq!(clean.run.len(), 2, "{:?}", clean.run);
    assert!(clean.next.is_none(), "{:?}", clean.next);
    assert!(clean.on_bad.is_none(), "{:?}", clean.on_bad);
    assert!(clean.max_tries.is_none(), "{:?}", clean.max_tries);
    assert!(clean.reads.is_empty() && clean.writes.is_empty());
    assert!(clean.role.is_none() && clean.fan.is_empty());
    assert_ne!(graph.start, "clean_up");
    // Only `queue_follow_ups` goes to `clean_up`.
    for name in graph.steps.keys() {
        let goes = goes_to(&graph, name, "clean_up");
        assert_eq!(goes, name == "queue_follow_ups", "{name}");
    }
}

#[test]
fn the_first_command_of_clean_up_names_only_the_two_copies_of_its_run() {
    let graph = default_sheet();
    let clean = graph.step("clean_up").unwrap();
    assert_eq!(clean.run[0], CLEAN);
    let words = &clean.run[0];
    // The only option is `-rf`. The `f` accepts a folder that is not there.
    let options = words.iter().filter(|w| w.starts_with('-'));
    let options: Vec<&String> = options.collect();
    assert_eq!(options, ["-rf"], "{words:?}");
    // Each path is a full path in the folder of the run, with its id.
    for path in &words[2..] {
        let name = path.strip_prefix(".codeumbrella/runs/{run}/");
        let name = name.unwrap_or_else(|| panic!("{path}"));
        assert!(["work", "clean"].contains(&name), "{path}");
    }
    // No other step of the sheet removes a file or a folder.
    for (name, step) in &graph.steps {
        let mut all = step.run.iter().flatten();
        let removes = all.any(|w| w == "rm" || w == "rmdir");
        assert_eq!(removes, name == "clean_up", "{name}");
    }
}

// ---------------------------------------------------------------------
// A run of the quiet default sheet with a simulated worker
// ---------------------------------------------------------------------

/// A simulated worker. It writes its papers and gives a good result.
struct Good;

impl Worker for Good {
    fn run(&self, job: &Job) -> Result<Outcome> {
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

#[test]
fn a_run_of_the_quiet_default_sheet_ends_after_clean_up() {
    let graph = quiet_sheet();
    let top = folder();
    let dir = top.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    for at in ["look_at_tests", "approval"] {
        run.go(&graph, &roles(), &Good).unwrap();
        assert_eq!(run.state.at.as_deref(), Some(at));
        run.answer(true, "").unwrap();
    }
    run.go(&graph, &roles(), &Good).unwrap();
    assert_eq!(run.state.status, Status::Done);
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut steps = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        steps.push(value["step"].as_str().unwrap().to_owned());
    }
    let last = &steps[steps.len() - 6..];
    let want = [
        "merge",
        "wait_for_merge",
        "save_lessons",
        "tidy_lessons",
        "queue_follow_ups",
        "clean_up",
    ];
    assert_eq!(last, want, "{steps:?}");
}

// ---------------------------------------------------------------------
// Runs with the built command in a temp project
// ---------------------------------------------------------------------
/// Puts a simulated `muninn` in `dir/bin`, first on the `PATH` of `command`.
/// So the step `recall` reads no store of the person.
fn muninn_first(command: &mut Command, dir: &Path) {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = env::var("PATH").unwrap_or_default();
    command.env("PATH", format!("{}:{path}", tools.display()));
}

/// Starts the built command in `dir`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    muninn_first(&mut command, dir);
    command.output().unwrap()
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Runs `git` in a folder, with a name and an email.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
}

/// A new project: a git repo with the factory files and one file.
fn project() -> common::TempDir {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    fs::write(dir.join("keep.txt"), "x").unwrap();
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    dir
}

/// A sheet with six steps. `COPY` and `CLEAN` get the commands of the
/// steps `copy` and `clean_up` of the default sheet. `MAKE`, `MERGE` and
/// `SAVE` get the commands of a test.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: COPY
    next: make
  make:
    type: command
    run: MAKE
    next: approval
  approval:
    type: person
    next: merge
  merge:
    type: command
    run: MERGE
    next: save_lessons
  save_lessons:
    type: command
    run: SAVE
    next: clean_up
  clean_up:
    type: command
    run: CLEAN
";

/// The commands of a step of the default sheet, as a list for a sheet.
fn commands(name: &str) -> String {
    let graph = default_sheet();
    let step = graph.step(name).unwrap();
    serde_json::to_string(&step.run).unwrap()
}

/// A list of commands for a sheet.
fn list(run: &[&[&str]]) -> String {
    serde_json::to_string(run).unwrap()
}

/// The test sheet. `make` and `merge` are the commands of the steps
/// `make` and `merge`. The step `save_lessons` does nothing.
fn sheet(make: &str, merge: &str) -> String {
    let quiet = list(&[&["true"]]);
    let sheet = SHEET.replace("COPY", &commands("copy"));
    let sheet = sheet.replace("MAKE", make);
    let sheet = sheet.replace("MERGE", merge);
    let sheet = sheet.replace("SAVE", &quiet);
    sheet.replace("CLEAN", &commands("clean_up"))
}

/// The id of the run that an output names.
fn id(out: &Output) -> String {
    let text = all(out);
    let line = text.lines().find(|l| l.starts_with("Run:      "));
    let line = line.unwrap_or_else(|| panic!("no run: {text}"));
    line["Run:      ".len()..].to_owned()
}

/// The folder of the run `id` in the project `dir`.
fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// A project with the test sheet and the two copies of a different run.
/// It starts a run, and gives the project folder and the id of the run.
fn start(make: &str, merge: &str) -> (common::TempDir, String) {
    let dir = project();
    for copy in ["work", "clean"] {
        let other = dir.join(OTHER).join(copy);
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("file"), "x").unwrap();
    }
    let path = dir.join(".codeumbrella/graph.yaml");
    fs::write(path, sheet(make, merge)).unwrap();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let printed = all(&run);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    let id = id(&run);
    (dir, id)
}

/// The steps of the log of a run, each with its result.
fn logged(dir: &Path, id: &str) -> Vec<(String, bool)> {
    let path = run_dir(dir, id).join("log.jsonl");
    let log = fs::read_to_string(path).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap().to_owned();
        found.push((step, value["ok"].as_bool().unwrap()));
    }
    found
}

/// The names of the steps of the log of a run.
fn names(dir: &Path, id: &str) -> Vec<String> {
    let steps = logged(dir, id);
    steps.into_iter().map(|(s, _)| s).collect()
}

/// Checks that the run stopped at a bad `clean_up`. `printed` is the output
/// of the command.
fn stopped_at_clean_up(dir: &Path, id: &str, printed: &str) {
    assert!(printed.contains("Status:   Stopped"), "{printed}");
    let note = printed.lines().find(|l| l.starts_with("Note:     "));
    let note = note.unwrap_or_else(|| panic!("no note: {printed}"));
    assert!(note.contains("clean_up"), "{note}");
    let steps = logged(dir, id);
    let bad = ("clean_up".to_owned(), false);
    assert_eq!(steps.last(), Some(&bad), "{steps:?}");
}

/// Checks that the run ended after a good `clean_up`, with no copy and with
/// its record. `printed` is the output of the command.
fn done_with_no_copy(dir: &Path, id: &str, printed: &str) {
    assert!(printed.contains("Status:   Done"), "{printed}");
    let steps = logged(dir, id);
    let good = ("clean_up".to_owned(), true);
    assert_eq!(steps.last(), Some(&good), "{steps:?}");
    let run = run_dir(dir, id);
    for name in ["work", "clean"] {
        assert!(!run.join(name).exists(), "{name} is there");
        let other = dir.join(OTHER).join(name).join("file");
        assert!(other.is_file(), "{} is gone", other.display());
    }
    for name in ["state.json", "log.jsonl"] {
        assert!(run.join(name).is_file(), "{name}");
    }
}

#[test]
fn after_clean_up_the_copies_are_gone_and_the_record_stays() {
    let make = list(&[&MAKE_CLEAN, &MAKE_BUNDLE]);
    let merge = list(&[&["true"]]);
    let (dir, id) = start(&make, &merge);
    let run = run_dir(&dir, &id);
    assert!(run.join("work/.git").is_dir(), "no work copy");
    assert!(run.join("clean").is_dir(), "no clean copy");
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Done"), "{printed}");
    assert!(!run.join("work").exists(), "work is there");
    assert!(!run.join("clean").exists(), "clean is there");
    for name in ["state.json", "log.jsonl", "new-work.bundle"] {
        assert!(run.join(name).is_file(), "{name}");
    }
    assert!(run.join("papers").is_dir(), "papers");
    let steps = logged(&dir, &id);
    let last = steps.last().unwrap();
    assert_eq!(last, &("clean_up".to_owned(), true), "{steps:?}");
}

#[test]
fn clean_up_keeps_the_project_and_the_copies_of_a_different_run() {
    let make = list(&[&MAKE_CLEAN]);
    let merge = list(&[&["true"]]);
    let (dir, id) = start(&make, &merge);
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Done"), "{printed}");
    for copy in ["work", "clean"] {
        let file = dir.join(OTHER).join(copy).join("file");
        assert!(file.is_file(), "{}", file.display());
    }
    assert!(dir.join("keep.txt").is_file(), "keep.txt");
    assert!(dir.join(".git").is_dir(), ".git");
    let sheet = dir.join(".codeumbrella/graph.yaml");
    assert!(sheet.is_file(), "graph.yaml");
    assert!(run_dir(&dir, &id).is_dir(), "the run folder");
}

#[test]
fn a_run_that_stops_at_the_merge_keeps_its_copies() {
    let make = list(&[&MAKE_CLEAN]);
    let merge = list(&[&["false"]]);
    let (dir, id) = start(&make, &merge);
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Stopped"), "{printed}");
    let run = run_dir(&dir, &id);
    assert!(run.join("work/.git").is_dir(), "work is gone");
    assert!(run.join("clean").is_dir(), "clean is gone");
    let steps = names(&dir, &id);
    assert!(!steps.contains(&"save_lessons".to_owned()), "{steps:?}");
    assert!(!steps.contains(&"clean_up".to_owned()), "{steps:?}");
}

#[test]
fn a_no_at_the_approval_keeps_the_copies() {
    let make = list(&[&MAKE_CLEAN]);
    let merge = list(&[&["true"]]);
    let (dir, id) = start(&make, &merge);
    let run = run_dir(&dir, &id);
    // The run waits for the person. The copies are there.
    assert!(run.join("work/.git").is_dir(), "work is gone");
    let no = cu(&dir, &["answer", &id, "approval", "no"]);
    let printed = all(&no);
    assert!(printed.contains("Status:   Stopped"), "{printed}");
    assert!(run.join("work/.git").is_dir(), "work is gone");
    assert!(run.join("clean").is_dir(), "clean is gone");
    let steps = names(&dir, &id);
    assert!(!steps.contains(&"clean_up".to_owned()), "{steps:?}");
}

#[test]
fn with_no_folder_clean_the_step_is_good_and_the_run_ends() {
    let make = list(&[&MAKE_BUNDLE]);
    let merge = list(&[&["true"]]);
    let (dir, id) = start(&make, &merge);
    let run = run_dir(&dir, &id);
    assert!(!run.join("clean").exists(), "clean is there");
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    done_with_no_copy(&dir, &id, &all(&yes));
    assert!(run.join("new-work.bundle").is_file(), "the bundle");
}

/// The simulated `rm` removes one or two copies of the run, and then a
/// signal ends it. So the step stops after a part of its work.
#[test]
fn a_second_start_after_a_stop_in_the_remove_ends_the_run() {
    for copies in ["work", "clean", "work clean"] {
        let make = list(&[&MAKE_CLEAN]);
        let merge = list(&[&["true"]]);
        let (dir, id) = start(&make, &merge);
        let tool = dir.join("bin/rm");
        let script = format!(
            "#!/bin/sh\ncd '{}' && /bin/rm -rf {copies}\nkill -9 $$\n",
            run_dir(&dir, &id).display()
        );
        fs::write(&tool, script).unwrap();
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tool, mode).unwrap();
        let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
        stopped_at_clean_up(&dir, &id, &all(&yes));
        for copy in copies.split(' ') {
            let path = run_dir(&dir, &id).join(copy);
            assert!(!path.exists(), "{} is there", path.display());
        }
        fs::remove_file(&tool).unwrap();
        let again = cu(&dir, &["resume", &id]);
        done_with_no_copy(&dir, &id, &all(&again));
    }
}

/// The computer does not let `rm` remove a file from a locked folder.
#[test]
fn a_different_error_of_the_remove_stops_the_run() {
    let make = list(&[&MAKE_CLEAN]);
    let merge = list(&[&["true"]]);
    let (dir, id) = start(&make, &merge);
    let locked = run_dir(&dir, &id).join("work/locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("file"), "x").unwrap();
    let mode = fs::Permissions::from_mode;
    fs::set_permissions(&locked, mode(0o555)).unwrap();
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    // The guard of the temp folder must be able to remove the folder.
    fs::set_permissions(&locked, mode(0o755)).unwrap();
    stopped_at_clean_up(&dir, &id, &all(&yes));
    let again = cu(&dir, &["resume", &id]);
    done_with_no_copy(&dir, &id, &all(&again));
}

// ---------------------------------------------------------------------
// The documents
// ---------------------------------------------------------------------
