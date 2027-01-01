//! Tests of the follow-up tasks of a run. They test four new steps
//! and the settings of the learner.
//! A simulated worker does the work of the AI. The tests use no Claude,
//! no Codex and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::lessons_keep::{stop_at, stopped};

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::{env, fs};

/// The run of the step tests.
const ID: &str = "run-1795000000-0007";

/// The paper `follow_ups` of the run `ID`.
const PAPER: &str = ".codeumbrella/runs/run-1795000000-0007/papers/follow_ups";

/// The queue of the project.
const QUEUE: &str = ".codeumbrella/queue";

/// `check_tests` and the four parts of the fan `check`.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// A follow-up task.
const TASK_A: &str = "Make the temp file with a name that no user can guess.

Purpose: no different user can put a link in the place of the file.
Cause: the `security` checker gave a note about the temp file.
Files: `src/main.rs`

Test command: `cargo test --offline`
";

/// A second follow-up task.
const TASK_B: &str = "Refuse a link in the paper.

Purpose: no file of the person goes into the queue.
Cause: the `safety` checker gave a note about a link.
Files: `graph.example.yaml`

Test command: `cargo test --offline`
";

/// The write entry of the paper `follow_ups` in the Claude settings.
const CLAUDE_ENTRY: &str = "Edit(/{project}/.codeumbrella/runs/{run}/papers/follow_ups/**)";

/// The write entry of the paper `lessons` in the Claude settings.
const CLAUDE_LESSONS: &str = "Edit(/{project}/.codeumbrella/runs/{run}/papers/lessons/**)";

/// The write entry of the paper `follow_ups` in the Codex settings, with
/// the separator after it.
const CODEX_ENTRY: &str = r#""{project}/.codeumbrella/runs/{run}/papers/follow_ups"="write", "#;

/// The write entry of the paper `lessons` in the Codex settings.
const CODEX_LESSONS: &str = r#""{project}/.codeumbrella/runs/{run}/papers/lessons"="write", "#;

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
    common::temp_folder("follow")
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

/// The names of the steps that go to `to`, in the sequence of the names.
fn ways_to(graph: &Graph, to: &str) -> Vec<String> {
    let mut found = Vec::new();
    for name in graph.steps.keys() {
        if goes_to(graph, name, to) {
            found.push(name.clone());
        }
    }
    found.sort();
    found
}

#[test]
fn push_goes_to_follow_up_and_follow_up_to_check_follow_ups() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.next.as_deref(), Some("run_tests"));
    let tests = graph.step("run_tests").unwrap();
    assert_eq!(tests.next.as_deref(), Some("no_locked_files"));
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    let push = graph.step("push").unwrap();
    assert_eq!(push.next.as_deref(), Some("follow_up"));
    let follow = graph.step("follow_up").unwrap();
    assert_eq!(follow.kind, Kind::Worker);
    assert_eq!(follow.role.as_deref(), Some("learner"));
    assert_eq!(follow.reads, ["spec"]);
    assert_eq!(follow.writes, ["follow_ups"]);
    assert_eq!(follow.next.as_deref(), Some("check_follow_ups"));
    assert!(follow.on_bad.is_none(), "{:?}", follow.on_bad);
    assert!(follow.max_tries.is_none(), "{:?}", follow.max_tries);
    assert_eq!(ways_to(&graph, "follow_up"), ["push"]);
}

/// A learner can commit in the work copy. So no worker step comes
/// between `check` and `push`: a commit gets no push before a check.
#[test]
fn no_worker_step_comes_between_check_and_push() {
    let graph = common::default_sheet();
    let locked = graph.step("no_locked_files").unwrap();
    assert_eq!(locked.kind, Kind::Command);
    assert_eq!(locked.next.as_deref(), Some("push"));
    assert_eq!(ways_to(&graph, "run_tests"), ["check"]);
    assert_eq!(ways_to(&graph, "no_locked_files"), ["run_tests"]);
    assert_eq!(ways_to(&graph, "push"), ["no_locked_files"]);
    let push = graph.step("push").unwrap();
    assert_eq!(push.kind, Kind::Command);
    // The step after the push is the new learner step.
    assert_eq!(push.next.as_deref(), Some("follow_up"));
    for name in ["follow_up", "correct_follow_ups"] {
        let step = graph.step(name).unwrap();
        assert_eq!(step.kind, Kind::Worker, "{name}");
        let to_push = goes_to(&graph, name, "push");
        assert!(!to_push, "{name} goes to push");
        let to_locked = goes_to(&graph, name, "no_locked_files");
        assert!(!to_locked, "{name} goes to no_locked_files");
    }
}

#[test]
fn the_safety_checker_reads_the_paper_in_check_follow_ups() {
    let graph = common::default_sheet();
    let look = graph.step("check_follow_ups").unwrap();
    assert_eq!(look.kind, Kind::Worker);
    assert_eq!(look.role.as_deref(), Some("safety"));
    assert_eq!(look.reads, ["spec", "follow_ups"]);
    assert!(look.writes.is_empty(), "{:?}", look.writes);
    assert_eq!(look.next.as_deref(), Some("find_pr"));
    assert_eq!(look.on_bad.as_deref(), Some("correct_follow_ups"));
    assert!(look.max_tries.is_none(), "{:?}", look.max_tries);
    let want = ["correct_follow_ups", "follow_up"];
    assert_eq!(ways_to(&graph, "check_follow_ups"), want);
    let find = ways_to(&graph, "find_pr");
    assert_eq!(find, ["check_follow_ups"]);
}

#[test]
fn correct_follow_ups_has_three_tries_and_goes_back_to_the_check() {
    let graph = common::default_sheet();
    let fix = graph.step("correct_follow_ups").unwrap();
    assert_eq!(fix.kind, Kind::Worker);
    assert_eq!(fix.role.as_deref(), Some("learner"));
    assert_eq!(fix.reads, ["spec"]);
    assert_eq!(fix.writes, ["follow_ups"]);
    assert_eq!(fix.max_tries, Some(3));
    assert_eq!(fix.next.as_deref(), Some("check_follow_ups"));
    assert!(fix.on_bad.is_none(), "{:?}", fix.on_bad);
    let from = ways_to(&graph, "correct_follow_ups");
    assert_eq!(from, ["check_follow_ups"]);
}

#[test]
fn queue_follow_ups_is_a_command_step_between_tidy_lessons_and_clean_up() {
    let graph = common::default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    assert_eq!(step.kind, Kind::Command);
    assert!(!step.run.is_empty(), "no command");
    assert_eq!(step.next.as_deref(), Some("clean_up"));
    assert!(step.on_bad.is_none(), "{:?}", step.on_bad);
    assert!(step.max_tries.is_none(), "{:?}", step.max_tries);
    assert!(step.reads.is_empty() && step.writes.is_empty());
    assert!(step.role.is_none() && step.fan.is_empty());
    let tidy = graph.step("tidy_lessons").unwrap();
    assert_eq!(tidy.next.as_deref(), Some("queue_follow_ups"));
    let from = ways_to(&graph, "queue_follow_ups");
    assert_eq!(from, ["tidy_lessons"]);
    assert_eq!(ways_to(&graph, "clean_up"), ["queue_follow_ups"]);
    let seed = text("fuzz/seeds/fuzz_sheet/graph.example.yaml");
    let same = seed == text("graph.example.yaml");
    assert!(same, "the fuzz seed is not a copy of the sheet");
}

#[test]
fn queue_follow_ups_uses_no_rm_and_no_rmdir() {
    let graph = common::default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    for words in &step.run {
        for word in words {
            let split = |c: char| !c.is_alphanumeric();
            for part in word.split(split) {
                let bad = part == "rm" || part == "rmdir";
                assert!(!bad, "{part}: {word}");
            }
        }
    }
}

#[test]
fn the_person_steps_reset_correct_follow_ups() {
    let graph = common::default_sheet();
    for name in ["look_at_tests", "approval"] {
        let resets = &graph.step(name).unwrap().reset_tries;
        assert!(resets.iter().any(|s| s == "correct_follow_ups"), "{name}");
    }
}

// ---------------------------------------------------------------------
// Runs of the default sheet with a simulated worker
// ---------------------------------------------------------------------

/// What the simulated worker saw in one call of a step.
#[derive(Clone, Debug)]
struct Seen {
    step: String,
    rules: PathBuf,
    reads: Vec<String>,
    writes: Vec<String>,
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
        let seen = Seen {
            step: job.step.to_owned(),
            rules: job.rules.to_path_buf(),
            reads: job.reads.to_vec(),
            writes: job.writes.to_vec(),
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

/// The steps of the log after the last yes at `look_at_tests`. The fan
/// parts are not in it.
fn after_yes(run: &Run) -> Vec<(String, bool)> {
    let all = log(run);
    let at = all.iter().rposition(|(s, _)| s == "look_at_tests");
    let at = at.unwrap_or_else(|| panic!("no look_at_tests: {all:?}"));
    let after = all[at + 1..].iter();
    let steps = after.filter(|(s, _)| !PARTS.contains(&s.as_str()));
    steps.cloned().collect()
}

fn pairs(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    list.iter().map(|(s, ok)| ((*s).to_owned(), *ok)).collect()
}

/// Checks each call of a learner step that writes the paper `follow_ups`.
fn learner_calls(sim: &Sim, step: &str, times: usize) {
    let calls = sim.calls(step);
    assert_eq!(calls.len(), times, "{step}: {calls:?}");
    for call in calls {
        let rules = call.rules.display();
        assert!(call.rules.ends_with("learner.md"), "{rules}");
        assert_eq!(call.reads, ["spec"]);
        assert_eq!(call.writes, ["follow_ups"]);
    }
}

/// Checks each call of `check_follow_ups`.
fn safety_calls(sim: &Sim, times: usize) {
    let calls = sim.calls("check_follow_ups");
    assert_eq!(calls.len(), times, "{calls:?}");
    for call in calls {
        let rules = call.rules.display();
        assert!(call.rules.ends_with("safety.md"), "{rules}");
        assert_eq!(call.reads, ["spec", "follow_ups"]);
        assert!(call.writes.is_empty(), "{:?}", call.writes);
    }
}

#[test]
fn after_the_push_the_run_goes_to_follow_up_and_then_to_find_pr() {
    let sim = Sim::new(&[]);
    let (run, _dir) = run_with(&sim);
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
    learner_calls(&sim, "follow_up", 1);
    safety_calls(&sim, 1);
    learner_calls(&sim, "correct_follow_ups", 0);
}

#[test]
fn a_bad_check_of_the_tasks_goes_to_correct_follow_ups_and_back() {
    let sim = Sim::new(&["check_follow_ups"]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    let path = pairs(&[
        ("check", true),
        ("run_tests", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", false),
        ("correct_follow_ups", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    let steps = after_yes(&run);
    let last = &steps[steps.len() - path.len()..];
    assert_eq!(last, path, "{steps:?}");
    learner_calls(&sim, "follow_up", 1);
    safety_calls(&sim, 2);
    learner_calls(&sim, "correct_follow_ups", 1);
}

#[test]
fn a_fourth_bad_check_of_the_tasks_stops_the_run() {
    let bad = ["check_follow_ups"; 4];
    let sim = Sim::new(&bad);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Stopped);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("correct_follow_ups"));
    let note = &run.state.note;
    assert!(note.contains("correct_follow_ups"), "{note}");
    learner_calls(&sim, "follow_up", 1);
    safety_calls(&sim, 4);
    learner_calls(&sim, "correct_follow_ups", 3);
    assert!(sim.calls("check_tests").len() == 1, "one check");
}

/// A no at `approval` starts a new cycle. The yes at `look_at_tests`
/// gives `correct_follow_ups` new tries, so the counts do not add up.
#[test]
fn a_new_cycle_gives_correct_follow_ups_new_tries() {
    let mut graph = quiet_sheet();
    for step in graph.steps.values_mut() {
        step.skip_if.clear();
    }
    let sim = Sim::new(&["check_follow_ups"; 3]);
    let top = folder();
    let dir = top.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    learner_calls(&sim, "correct_follow_ups", 3);
    run.answer(false, "a change").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    sim.bad.lock().unwrap().push("check_follow_ups");
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Waiting, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("approval"), "{note}");
    learner_calls(&sim, "follow_up", 2);
    learner_calls(&sim, "correct_follow_ups", 4);
}

#[test]
fn after_a_yes_at_approval_queue_follow_ups_comes_before_clean_up() {
    let graph = quiet_sheet();
    let sim = Sim::new(&[]);
    let (mut run, _dir) = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.status, Status::Done);
    let steps: Vec<String> = log(&run).into_iter().map(|(s, _)| s).collect();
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
// The commands of the step `queue_follow_ups`
// ---------------------------------------------------------------------

/// A folder with the empty paper folder of the run `ID`.
fn place() -> common::TempDir {
    let dir = folder();
    fs::create_dir_all(dir.join(PAPER)).unwrap();
    common::merge_record(&dir.join(".codeumbrella/runs").join(ID));
    dir
}

/// Writes a file, and makes its folder first.
fn put(dir: &Path, rel: &str, content: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// The text of a file, with its path in the message of an error.
fn read(path: &Path) -> String {
    let found = fs::read_to_string(path);
    found.unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Runs the commands of `queue_follow_ups` in `dir`, as the supervisor
/// does. The tools in the folder `bin` of `dir` come first. Gives the error
/// text of a bad result, and nothing for a good result.
fn queue_error(dir: &Path) -> Option<String> {
    let path = env::var("PATH").unwrap_or_default();
    let path = format!("{}:{path}", dir.join("bin").display());
    let graph = common::default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    for words in &step.run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        command.env("CU_DATA", dir.join("bin"));
        let out = command.env("PATH", &path).output().unwrap();
        if !out.status.success() {
            let text = String::from_utf8_lossy(&out.stderr);
            return Some(text.into_owned());
        }
    }
    None
}

/// Runs the commands of `queue_follow_ups` in `dir`. `false` means a bad
/// result.
fn queue_step(dir: &Path) -> bool {
    queue_error(dir).is_none()
}

/// Each entry below `dir`: a folder, a link with its target, or a file
/// with its text.
fn snapshot(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let kind = fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_symlink() {
            let target = fs::read_link(&path).unwrap();
            found.push((path, format!("link to {}", target.display())));
        } else if kind.is_dir() {
            found.push((path.clone(), "a folder".to_owned()));
            found.extend(snapshot(&path));
        } else {
            let bytes = fs::read(&path).unwrap();
            let content = String::from_utf8_lossy(&bytes).into_owned();
            found.push((path, content));
        }
    }
    found.sort();
    found
}

/// True if the name ends in `.txt`, with small letters.
fn is_txt(name: &str) -> bool {
    let ext = Path::new(name).extension();
    ext.is_some_and(|e| e == "txt")
}

/// The names of the entries of the queue, in byte order.
fn queue_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir.join(QUEUE)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

#[test]
fn one_task_file_gives_one_new_file_in_the_queue() {
    let dir = place();
    put(&dir, &format!("{PAPER}/1-temp-file.txt"), TASK_A);
    let before = snapshot(&dir);
    assert!(queue_step(&dir), "the step must be good");
    let names = queue_names(&dir);
    assert_eq!(names.len(), 1, "{names:?}");
    let name = &names[0];
    assert!(is_txt(name), "{name}");
    assert!(name.contains(ID), "{name}");
    assert_eq!(read(&dir.join(QUEUE).join(name)), TASK_A);
    // Each entry of before stays the same.
    let after = snapshot(&dir);
    for entry in &before {
        assert!(after.contains(entry), "{entry:?}: {after:?}");
    }
    // A new entry is in the queue, or it is a record in the run folder.
    let queue = dir.join(QUEUE);
    let run = dir.join(".codeumbrella/runs").join(ID);
    for (path, _) in &after {
        let new = !before.iter().any(|(p, _)| p == path);
        let record = path.starts_with(&run) && !path.starts_with(run.join("papers"));
        let good = path.starts_with(&queue) || record;
        assert!(!new || good, "{} is new", path.display());
    }
}

#[test]
fn the_new_files_sort_after_each_task_that_waits() {
    let dir = place();
    let waiting = ["01-a.txt", "zz.txt", "~last.txt", "ü-last.txt"];
    for name in waiting {
        put(&dir, &format!("{QUEUE}/{name}"), name);
    }
    put(&dir, &format!("{PAPER}/1-a.txt"), TASK_A);
    put(&dir, &format!("{PAPER}/2-b.txt"), TASK_B);
    assert!(queue_step(&dir), "the step must be good");
    let names = queue_names(&dir);
    assert_eq!(names.len(), 6, "{names:?}");
    // Each task that waited stays with its text.
    for name in waiting {
        assert_eq!(read(&dir.join(QUEUE).join(name)), name);
    }
    let mut added = names.clone();
    added.retain(|n| !waiting.contains(&n.as_str()));
    assert_eq!(added.len(), 2, "{names:?}");
    for name in &added {
        assert!(is_txt(name), "{name}");
        assert!(name.contains(ID), "{name}");
        for old in waiting {
            let later = name.as_bytes() > old.as_bytes();
            assert!(later, "{name} does not sort after {old}");
        }
    }
    // The new files keep the sequence of the paper.
    let first = read(&dir.join(QUEUE).join(&added[0]));
    let second = read(&dir.join(QUEUE).join(&added[1]));
    assert_eq!([first, second], [TASK_A, TASK_B]);
}

/// The maximum of tool starts that a test counts in the step.
const MOST: usize = 60;

/// The text of the task that waits before the first try.
const WAITING: &str = "a task";

/// The text of a task that comes into the queue between the two tries.
const OTHER: &str = "a task of a different run";

/// Takes each task out of the queue, in sequence. As `run --next` does, one
/// move makes the file the `task.txt` of a run. Gives the new paths.
fn take_all(dir: &Path) -> Vec<PathBuf> {
    let mut taken = Vec::new();
    for name in queue_names(dir) {
        let run = dir.join(format!(".codeumbrella/runs/run-of-{name}"));
        fs::create_dir(&run).unwrap();
        let task = run.join("task.txt");
        fs::rename(dir.join(QUEUE).join(name), &task).unwrap();
        taken.push(task);
    }
    taken
}

/// Each file has one hard link. `requeue` refuses a `task.txt` with two.
fn assert_one_link(files: &[PathBuf], note: &str) {
    for file in files {
        let links = fs::symlink_metadata(file).unwrap().nlink();
        assert_eq!(links, 1, "{note}: {}", file.display());
    }
}

/// The full path of each file of the queue, in sequence.
fn queue_files(dir: &Path) -> Vec<PathBuf> {
    let queue = dir.join(QUEUE);
    let names = queue_names(dir);
    names.iter().map(|name| queue.join(name)).collect()
}

/// Does the second try after a stop, and one more try after the end. Between
/// the tries, the queue changes as `change` tells: `take` or `add`.
fn second_try(dir: &Path, change: &str, note: &str) {
    let mut taken = Vec::new();
    if change == "take" {
        taken = take_all(dir);
    } else if change == "add" {
        put(dir, &format!("{QUEUE}/~other.txt"), OTHER);
    }
    let before = queue_names(dir);
    for _ in 0..2 {
        assert!(queue_step(dir), "{note}: a bad second try");
        // Each good start ends with one link, not only the last start.
        assert_one_link(&taken, note);
        assert_one_link(&queue_files(dir), note);
    }
    for name in queue_names(dir) {
        if !before.contains(&name) {
            let after = before.iter().all(|b| *b < name);
            assert!(after, "{note}: {name} is not after {before:?}");
        }
    }
    taken.extend(take_all(dir));
    let mut texts: Vec<String> = taken.iter().map(|t| read(t)).collect();
    texts.retain(|t| t != OTHER);
    assert_eq!(texts, [WAITING, TASK_A, TASK_B], "{note}");
    // The tasks are out of the queue. No try adds them again.
    assert!(queue_step(dir), "{note}: a bad last try");
    assert_eq!(queue_names(dir), Vec::<String>::new(), "{note}");
}

/// Stops the step at each start of a tool, and then starts it again.
fn stop_and_start_again(change: &str) {
    for when in ["before", "after"] {
        let mut stops = 0;
        for at in 1..=MOST {
            let note = format!("{change}, {when} {at}");
            let dir = place();
            put(&dir, &format!("{QUEUE}/01-a.txt"), WAITING);
            put(&dir, &format!("{PAPER}/1-a.txt"), TASK_A);
            put(&dir, &format!("{PAPER}/2-b.txt"), TASK_B);
            stop_at(&dir, at, when);
            let good = queue_step(&dir);
            if !stopped(&dir) {
                assert!(good, "{note}: a bad step with no stop");
                break;
            }
            stops += 1;
            // No file of the queue has only a part of a task.
            for name in queue_names(&dir) {
                let text = read(&dir.join(QUEUE).join(&name));
                let full = [WAITING, TASK_A, TASK_B].contains(&text.as_str());
                assert!(full, "{note}: {name}: {text:?}");
            }
            second_try(&dir, change, &note);
        }
        assert!((1..MOST).contains(&stops), "{change}, {when}: {stops}");
    }
}

#[test]
fn a_stop_and_a_second_start_add_each_task_one_time() {
    stop_and_start_again("keep");
}

#[test]
fn a_second_start_does_not_add_a_task_that_a_different_run_took() {
    stop_and_start_again("take");
}

#[test]
fn a_second_start_adds_its_tasks_after_a_task_that_came_later() {
    stop_and_start_again("add");
}

/// A simulated `mv`. Like `mv -n` of macOS, it looks for the file before it
/// moves. A different run puts a file with the same name there after the look.
/// The move then replaces that file.
const LATE_MV: &str = r#"#!/bin/sh
while [ $# -gt 2 ]; do shift; done
case "$2" in
*.codeumbrella/queue/?*)
  [ ! -e "$2" ] || exit 0
  : > "$CU_DATA/came"
  echo other > "$2" ;;
esac
exec /bin/mv -f "$1" "$2"
"#;

/// A simulated `ln`. Immediately before the first new link in the queue, a
/// different run puts a file with the same name there.
const LATE_LN: &str = r#"#!/bin/sh
for to in "$@"; do :; done
case "$to" in
*.codeumbrella/queue/?*)
  if [ ! -e "$CU_DATA/came" ]; then
    : > "$CU_DATA/came"
    echo other > "$to"
  fi ;;
esac
exec /bin/ln "$@"
"#;

/// The texts of the tasks in the queue, in sequence.
fn queue_texts(dir: &Path) -> Vec<String> {
    let names = queue_names(dir);
    let texts = names.iter().map(|n| read(&dir.join(QUEUE).join(n)));
    texts.collect()
}

/// A folder with one task that waits and two files in the paper. It also has
/// the folder `bin` for the simulated tools.
fn place_with_two_tasks() -> common::TempDir {
    let dir = place();
    fs::create_dir(dir.join("bin")).unwrap();
    put(&dir, &format!("{QUEUE}/01-a.txt"), WAITING);
    put(&dir, &format!("{PAPER}/1-a.txt"), TASK_A);
    put(&dir, &format!("{PAPER}/2-b.txt"), TASK_B);
    dir
}

/// One start with no stop is sufficient. `requeue` then works for a run that
/// takes one of the tasks.
#[test]
fn one_good_start_leaves_one_hard_link_for_each_task() {
    let dir = place_with_two_tasks();
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(queue_texts(&dir), [WAITING, TASK_A, TASK_B]);
    assert_one_link(&queue_files(&dir), "one start");
}

#[test]
fn a_file_that_comes_in_the_last_moment_stays() {
    let dir = place_with_two_tasks();
    common::put_tool(&dir.join("bin"), "mv", LATE_MV);
    common::put_tool(&dir.join("bin"), "ln", LATE_LN);
    assert!(queue_step(&dir), "the step must be good");
    assert!(dir.join("bin/came").exists(), "no different file came");
    let want = [WAITING, "other\n", TASK_A, TASK_B];
    assert_eq!(queue_texts(&dir), want);
}

#[test]
fn an_error_of_ln_stops_the_step_and_a_second_start_adds_each_task() {
    let dir = place_with_two_tasks();
    let bad = "#!/bin/sh\necho 'no more links' >&2\nexit 1\n";
    let tool = common::put_tool(&dir.join("bin"), "ln", bad);
    let error = queue_error(&dir).expect("the step must be bad");
    let start = "refused, no new file in the queue: ";
    let line = error.lines().find(|l| l.starts_with(start));
    let line = line.unwrap_or_else(|| panic!("no {start:?}: {error}"));
    let end = format!("-a.{ID}.txt");
    assert!(line.ends_with(&end), "{line}");
    assert_eq!(queue_texts(&dir), [WAITING]);
    fs::remove_file(tool).unwrap();
    assert!(queue_step(&dir), "the second start must be good");
    assert_eq!(queue_texts(&dir), [WAITING, TASK_A, TASK_B]);
}

/// A simulated `jq`. For it, this moment is always the first millisecond of
/// 2026 in UTC. It gives all other work to the installed `jq`.
const FIXED_JQ: &str = r#"#!/bin/sh
PATH=${PATH#*:}
count=$#
i=0
for word in "$@"; do
  i=$((i + 1))
  [ "$i" -lt "$count" ] || word="def now: 1767225600.0005; $word"
  shift
  set -- "$@" "$word"
done
exec jq "$@"
"#;

/// The last name of the queue, and the new name without the run id. This
/// moment is the one of `FIXED_JQ`.
const SAME_MOMENT: [(&str, &str); 3] = [
    ("20260101-000000-000-z", "20260101-000000-001-a"),
    ("~20260101-000000-000-z", "~20260101-000000-001-a"),
    // The time before this moment gives the time of this moment.
    ("20251231-235959-999-z", "20260101-000000-000-a"),
];

#[test]
fn a_name_after_the_same_millisecond_gets_the_next_one_and_no_sign() {
    for (last, want) in SAME_MOMENT {
        let dir = place();
        fs::create_dir(dir.join("bin")).unwrap();
        common::put_tool(&dir.join("bin"), "jq", FIXED_JQ);
        let last = format!("{last}.txt");
        put(&dir, &format!("{QUEUE}/{last}"), WAITING);
        put(&dir, &format!("{PAPER}/1-a.txt"), TASK_A);
        assert!(queue_step(&dir), "{last}: the step must be good");
        let want = format!("{want}.{ID}.txt");
        assert_eq!(queue_names(&dir), [last, want]);
    }
}

#[test]
fn a_paper_with_no_file_changes_nothing() {
    let dir = place();
    put(&dir, &format!("{QUEUE}/01-a.txt"), "a task");
    let before = snapshot(&dir);
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(snapshot(&dir), before);
}

#[test]
fn a_run_with_no_paper_folder_changes_nothing() {
    let dir = folder();
    put(&dir, &format!("{QUEUE}/01-a.txt"), "a task");
    let run = dir.join(".codeumbrella/runs").join(ID);
    common::merge_record(&run);
    let before = snapshot(&dir);
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(snapshot(&dir), before);
}

/// A place with one good task in the paper and one task in the queue. The
/// file `outside.txt` is not a part of the paper.
fn place_with_good_task() -> common::TempDir {
    let dir = place();
    put(&dir, &format!("{PAPER}/1-good.txt"), TASK_A);
    put(&dir, &format!("{QUEUE}/01-a.txt"), "a task");
    put(&dir, "outside.txt", TASK_B);
    dir
}

/// The step gives a bad result and changes no file and no folder.
fn assert_refused(dir: &Path) {
    let before = snapshot(dir);
    assert!(!queue_step(dir), "the step must refuse the paper");
    assert_eq!(snapshot(dir), before);
}

#[test]
fn a_link_to_a_file_in_the_paper_is_refused() {
    let dir = place_with_good_task();
    let link = dir.join(PAPER).join("2-link.txt");
    symlink(dir.join("outside.txt"), link).unwrap();
    assert_refused(&dir);
}

#[test]
fn a_link_to_a_folder_in_the_paper_is_refused() {
    let dir = place_with_good_task();
    put(&dir, "other/2-x.txt", TASK_B);
    let link = dir.join(PAPER).join("2-folder.txt");
    symlink(dir.join("other"), link).unwrap();
    assert_refused(&dir);
}

#[test]
fn a_paper_folder_that_is_a_link_is_refused() {
    let dir = place_with_good_task();
    let paper = dir.join(PAPER);
    let other = dir.join("other");
    fs::rename(&paper, &other).unwrap();
    symlink(&other, &paper).unwrap();
    assert_refused(&dir);
}

#[test]
fn a_file_with_a_second_hard_link_is_refused() {
    let dir = place_with_good_task();
    let link = dir.join(PAPER).join("2-hard.txt");
    fs::hard_link(dir.join("outside.txt"), link).unwrap();
    assert_refused(&dir);
}

#[test]
fn a_folder_in_the_paper_is_refused() {
    let dir = place_with_good_task();
    put(&dir, &format!("{PAPER}/sub/2-x.txt"), TASK_B);
    assert_refused(&dir);
}

#[test]
fn a_name_with_other_characters_is_refused() {
    for name in ["2 b.txt", "2-b\nc.txt", "2-$b.txt"] {
        let dir = place_with_good_task();
        put(&dir, &format!("{PAPER}/{name}"), TASK_B);
        assert_refused(&dir);
    }
}

#[test]
fn a_name_that_does_not_end_in_txt_is_refused() {
    for name in ["2-b.md", "2-b", "2-b.txt.sh"] {
        let dir = place_with_good_task();
        put(&dir, &format!("{PAPER}/{name}"), TASK_B);
        assert_refused(&dir);
    }
}

#[test]
fn more_than_three_files_are_refused() {
    let dir = place_with_good_task();
    for name in ["2-b.txt", "3-c.txt", "4-d.txt"] {
        put(&dir, &format!("{PAPER}/{name}"), TASK_B);
    }
    assert_refused(&dir);
}

#[test]
fn three_files_are_good() {
    let dir = place_with_good_task();
    for name in ["2-b.txt", "3-c.txt"] {
        put(&dir, &format!("{PAPER}/{name}"), TASK_B);
    }
    assert!(queue_step(&dir), "the step must be good");
    let names = queue_names(&dir);
    assert_eq!(names.len(), 4, "{names:?}");
    assert_eq!(names[0], "01-a.txt");
}

// ---------------------------------------------------------------------
// The line `Needs:` of a follow-up task
// ---------------------------------------------------------------------

/// The events of the run `ID`.
const EVENTS: &str = ".codeumbrella/runs/run-1795000000-0007/events.jsonl";

/// The event of the start of a run. The queue file has this name.
fn start_line(name: &Value) -> String {
    format!("{{\"event\": \"started\", \"queue_file\": {name}}}\n")
}

/// The text of a follow-up task that waits for the queue task `name`.
fn with_needs(task: &str, name: &str) -> String {
    format!("{task}Needs: {name}\n")
}

/// Checks the queue after the step. Each task has a line for `name`.
fn assert_needs(dir: &Path, name: &str) {
    let [first, second] = [TASK_A, TASK_B].map(|t| with_needs(t, name));
    let want = [WAITING.to_owned(), first, second];
    assert_eq!(queue_texts(dir), want, "{name:?}");
}

#[test]
fn each_follow_up_task_waits_for_the_queue_task_of_its_run() {
    let odd = r#"~ü "x" \n %s $HOME `id`.txt"#;
    for name in ["01-a.txt", "my task.txt", odd] {
        let dir = place_with_two_tasks();
        put(&dir, EVENTS, &start_line(&Value::from(name)));
        assert!(queue_step(&dir), "{name}: the step must be good");
        assert_needs(&dir, name);
        assert_one_link(&queue_files(&dir), name);
    }
}

#[test]
fn a_task_with_no_last_line_end_gets_the_line_on_its_own_line() {
    let dir = place();
    put(&dir, EVENTS, &start_line(&Value::from("01-a.txt")));
    put(&dir, &format!("{PAPER}/1-a.txt"), "Do the work.");
    assert!(queue_step(&dir), "the step must be good");
    let want = "Do the work.\nNeeds: 01-a.txt\n";
    assert_eq!(queue_texts(&dir), [want]);
}

/// A run that did not come from the queue has no name. `codeumbrella queue`
/// reads one line and removes the spaces at its two ends, also each Unicode
/// space. So a name that changes there would hold the task with no end.
#[test]
fn with_no_usable_name_the_task_gets_no_line() {
    let mut values = vec![Value::Null, Value::from(7)];
    for name in [
        "",
        " a.txt",
        "a.txt ",
        "a\nb.txt",
        "a\u{7}b.txt",
        "\u{a0}a.txt",
        "a.txt\u{85}",
        "a.txt\u{2003}",
        "a.txt\u{3000}",
    ] {
        values.push(Value::from(name));
    }
    for value in values {
        let dir = place_with_two_tasks();
        put(&dir, EVENTS, &start_line(&value));
        assert!(queue_step(&dir), "{value}: the step must be good");
        let want = [WAITING, TASK_A, TASK_B];
        assert_eq!(queue_texts(&dir), want, "{value}");
    }
}

/// A stop can leave a part of a line. The first event `started` has the name.
#[test]
fn a_bad_line_in_the_events_does_not_hide_the_name() {
    let dir = place_with_two_tasks();
    let first = start_line(&Value::from("01-a.txt"));
    let second = start_line(&Value::from("02-b.txt"));
    let asked = "{\"event\": \"asked\"}\n";
    let events = format!("{{\"event\": \"sta\n{asked}{first}{second}");
    put(&dir, EVENTS, &events);
    assert!(queue_step(&dir), "the step must be good");
    assert_needs(&dir, "01-a.txt");
}

#[test]
fn events_that_the_step_cannot_read_do_not_stop_it() {
    let dir = place_with_two_tasks();
    fs::create_dir(dir.join(EVENTS)).unwrap();
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(queue_texts(&dir), [WAITING, TASK_A, TASK_B]);
}

/// The merge commit of a goal task is only in the trial branch. So the
/// default branch does not get it, and a line would hold the task with no end.
#[test]
fn a_goal_task_adds_no_line() {
    let dir = place_with_two_tasks();
    put(&dir, EVENTS, &start_line(&Value::from("01-a.txt")));
    let state = format!(".codeumbrella/runs/{ID}/state.json");
    put(&dir, &state, r#"{"task": "t", "goal": "run-1"}"#);
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(queue_texts(&dir), [WAITING, TASK_A, TASK_B]);
}

/// The step stops at each start of a tool. After the second start, each task
/// has one line and not two.
#[test]
fn a_stop_and_a_second_start_give_each_task_one_line() {
    let mut stops = 0;
    for at in 1..=MOST {
        let dir = place_with_two_tasks();
        put(&dir, EVENTS, &start_line(&Value::from("01-a.txt")));
        stop_at(&dir, at, "after");
        let good = queue_step(&dir);
        if !stopped(&dir) {
            assert!(good, "{at}: a bad step with no stop");
            break;
        }
        stops += 1;
        assert!(queue_step(&dir), "{at}: a bad second start");
        assert_needs(&dir, "01-a.txt");
    }
    assert!((1..MOST).contains(&stops), "{stops}");
}

// ---------------------------------------------------------------------
// The settings of the learner
// ---------------------------------------------------------------------

#[test]
fn the_claude_settings_of_learner_have_one_entry_for_each_paper() {
    let mut learner = json("roles/learner.claude.json");
    let simplifier = json("roles/simplifier.claude.json");
    let allow = learner["permissions"]["allow"].as_array_mut();
    let allow = allow.expect("a list permissions.allow");
    for entry in [CLAUDE_ENTRY, CLAUDE_LESSONS] {
        let entry = Value::from(entry);
        let count = allow.iter().filter(|v| **v == entry).count();
        assert_eq!(count, 1, "{entry}: {allow:?}");
        allow.retain(|v| *v != entry);
    }
    assert_eq!(learner, simplifier);
}

#[test]
fn the_codex_settings_of_learner_have_one_entry_for_each_paper() {
    let learner = text("roles/learner.codex.txt");
    let simplifier = text("roles/simplifier.codex.txt");
    for entry in [CODEX_ENTRY, CODEX_LESSONS] {
        let count = learner.matches(entry).count();
        assert_eq!(count, 1, "{entry}: {learner}");
    }
    let rest = learner.replacen(CODEX_ENTRY, "", 1);
    assert_eq!(rest.replacen(CODEX_LESSONS, "", 1), simplifier);
}

#[test]
fn no_other_role_gets_the_paper_follow_ups() {
    let entries = fs::read_dir(roles()).unwrap();
    let mut seen = 0;
    for entry in entries {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        let settings = name.ends_with(".claude.json") || name.ends_with(".codex.txt");
        if !settings {
            continue;
        }
        seen += 1;
        let has = read(&path).contains("follow_ups");
        assert_eq!(has, name.starts_with("learner."), "{name}");
    }
    assert!(seen > 2, "no settings files");
}

// ---------------------------------------------------------------------
// The rules pages
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The chat page and the documents
// ---------------------------------------------------------------------
