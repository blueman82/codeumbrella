//! Tests of the follow-up tasks of a run. They test four new steps,
//! the settings of the learner, the rules pages and the documents.
//! A simulated worker does the work of the AI. The tests use no Claude,
//! no Codex and no network.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The run of the step tests.
const ID: &str = "run-1795000000-0007";

/// The paper `follow_ups` of the run `ID`.
const PAPER: &str = ".codeumbrella/runs/run-1795000000-0007/papers/follow_ups";

/// The queue of the project.
const QUEUE: &str = ".codeumbrella/queue";

/// The fan parts of `check`, in the sequence of the sheet.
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

/// The sentences of rule 21 of the learner page.
const LEARNER_RULE: [&str; 26] = [
    "The steps `follow_up` and `correct_follow_ups` come after the checks and the push.",
    "In these steps, do only rules 1, 21 and 22.",
    "In the step `learn`, write no follow-up task.",
    "In the step `follow_up`, first remove each file of the paper `follow_ups`.",
    "Such a file comes from an earlier cycle, and the run can have repaired its note.",
    "Read the last line of each checker in `../log.jsonl`: `check_tests`, `check_safety`, `check_review`, `check_security` and `check_use`.",
    "A follow-up task comes only from a note of a checker that the run did not repair.",
    "Write no task from your own idea.",
    "Write each task as one text file in the paper `follow_ups`.",
    "Name each file with a number, a short name and `.txt`, for example `1-temp-file.txt`.",
    "Use only letters, digits, `.`, `_` and `-` in a name.",
    "Write 3 tasks at the maximum, and name each other note in your summary.",
    "A task file starts with one sentence that tells the work.",
    "Then it has the lines `Purpose:`, `Cause:`, `Files:` and `Test command:`.",
    "The line `Cause:` names the checker and its note.",
    "Put each path and each command of a task file in code marks.",
    "Copy the line `Test command:` from the task of this run.",
    "Write no task that a file of `../../../queue/` has.",
    "A task must not make a rule, a check, a test or a wall weaker.",
    "Work in `.github`, `.claude` or `.codeumbrella` is no task.",
    "Name it in your summary.",
    "Change no file of the work copy, and commit nothing.",
    "With no such note, write no file and give `ok: true`.",
    "In the step `correct_follow_ups`, the result before is the report of `check_follow_ups`.",
    "Correct or remove each task file that the report names.",
    "Each task file is a text for the person. Check it with the command of rule 22.",
];

/// The sentences of rule 9 of the safety page.
const SAFETY_RULE: [&str; 9] = [
    "The step `check_follow_ups` checks the paper `follow_ups`.",
    "In that step, do only rules 1, 8 and 9.",
    "Read each file of the paper, and read `../log.jsonl` from the work copy.",
    "Give `ok: false` for a task that makes a rule, a check, a test or a wall weaker.",
    "Give `ok: false` for a task with no note in the last line of its checker in the log.",
    "Give `ok: false` for a task with work in `.github`, `.claude` or `.codeumbrella`.",
    "Give `ok: false` for more than 3 task files.",
    "Name each such file and its cause in your summary.",
    "A paper with no file gives `ok: true`.",
];

const SKILL: &str = "skills/codeumbrella/SKILL.md";

/// The sentences of the new item of the chat page for `approval`.
const CHAT_APPROVAL: [&str; 3] = [
    "At the question `approval`, read each file of the paper `follow_ups` of the run.",
    "Show the person its first sentence and its line `Purpose:`.",
    "After the merge, the step `queue_follow_ups` puts these tasks into the queue.",
];

/// The sentences of the part about work that is not in the run.
const CHAT_RULE: [&str; 3] = [
    "If a worker can do it, write it as a task at the end of the queue.",
    "A note of a checker that the run did not repair is not such work.",
    "The step `follow_up` writes it as a task.",
];

/// The new sentences of the part `## The sheet` of `AGENTS.md`.
const SHEET_LINES: [&str; 10] = [
    "The worker step `follow_up` comes after `push` and before `check_follow_ups`.",
    "The learner writes the paper `follow_ups` there.",
    "The worker step `check_follow_ups` uses the role `safety`.",
    "A bad result goes to the learner step `correct_follow_ups`, and then to `check_follow_ups` again.",
    "`correct_follow_ups` has `max_tries: 3`.",
    "The command step `queue_follow_ups` has no AI.",
    "It comes after `tidy_lessons` and before `clean_up`.",
    "`push` goes to `follow_up`, and `check_follow_ups` goes to `find_pr`.",
    "A yes at `look_at_tests` or at `approval` gives `correct_follow_ups` new tries.",
    "- `check` goes to `no_locked_files`. Only `same_master` goes to `merge`.",
];

/// The new sentences of the part `## Safety rules` of `AGENTS.md`.
const SAFETY_LINES: [&str; 14] = [
    "The learner writes the follow-up tasks of a run, from 30 November 2026.",
    "The cause: in this project, the `security` checker of PR 88 gave a note about a temp file.",
    "Only the log kept it, and a chat wrote the task by hand.",
    "A follow-up task comes only from a note of a checker that the run did not repair.",
    "A run writes 3 follow-up tasks at the maximum.",
    "The limit stops a circle with no end.",
    "A run of a follow-up task can also write follow-up tasks.",
    "A follow-up task cannot make a rule, a check, a test or a wall weaker.",
    "The safety checker reads the paper in the step `check_follow_ups`.",
    "The steps `follow_up` and `correct_follow_ups` come after the push.",
    "Thus no commit of the learner goes to GitHub before a new check.",
    "Only the step `queue_follow_ups` writes follow-up tasks into `.codeumbrella/queue/`.",
    "It refuses a paper with a symbolic link, a second hard link or a folder in it.",
    "Each refusal comes before the first copy.",
];

/// The new sentences of `ARCHITECTURE.md`.
const ARCH_LINES: [&str; 4] = [
    "The step `follow_up` comes after the checks and the push.",
    "The learner writes a task for each note of a checker that the run did not repair.",
    "The safety checker reads these tasks in the step `check_follow_ups`.",
    "After the merge, the step `queue_follow_ups` copies them into `.codeumbrella/queue/`.",
];

/// The new sentences of `README.md`.
const README_LINES: [&str; 4] = [
    "At the PR question, the chat shows each follow-up task of the run.",
    "It shows the first sentence and the line `Purpose:` of each task.",
    "After the merge, the step `queue_follow_ups` puts these tasks into the queue.",
    "Then it puts the follow-up tasks into the queue.",
];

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
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-follow-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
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
    let graph = default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.next.as_deref(), Some("no_locked_files"));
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
    let graph = default_sheet();
    let locked = graph.step("no_locked_files").unwrap();
    assert_eq!(locked.kind, Kind::Command);
    assert_eq!(locked.next.as_deref(), Some("push"));
    assert_eq!(ways_to(&graph, "no_locked_files"), ["check"]);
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
    let graph = default_sheet();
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
    let graph = default_sheet();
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
    let graph = default_sheet();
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
    let graph = default_sheet();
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
    let graph = default_sheet();
    for (name, step) in &graph.steps {
        let want: &[&str] = match name.as_str() {
            "look_at_tests" => &["repair", "correct_follow_ups"],
            "approval" => &["take_master", "fix_merge", "correct_follow_ups"],
            _ => &[],
        };
        assert_eq!(step.reset_tries, want, "{name}");
    }
}

/// The comment lines right above the step `name` in the default sheet.
fn comment_above(name: &str) -> String {
    let sheet = text("graph.example.yaml");
    let lines: Vec<&str> = sheet.lines().collect();
    let head = format!("  {name}:");
    let at = lines.iter().position(|l| *l == head);
    let at = at.unwrap_or_else(|| panic!("no line {head}"));
    let mut found = Vec::new();
    for line in lines[..at].iter().rev() {
        if !line.trim_start().starts_with('#') {
            break;
        }
        found.push(*line);
    }
    found.reverse();
    found.join("\n").to_lowercase()
}

/// The comment above the step `name` has each word.
fn comment_has(name: &str, words: &[&str]) {
    let comment = comment_above(name);
    for word in words {
        assert!(comment.contains(word), "{name}: {word}: {comment}");
    }
}

#[test]
fn the_comments_of_the_sheet_tell_the_new_steps() {
    let follow = [
        "follow-up task",
        "note",
        "checker",
        "learner",
        "`follow_ups`",
        "push",
        "commit",
        "find_pr",
        "clean_up",
        "old",
        "remove",
    ];
    comment_has("follow_up", &follow);
    let look = ["safety", "weaker", "correct_follow_ups"];
    comment_has("check_follow_ups", &look);
    let queue = [
        "no ai",
        "`.codeumbrella/queue/`",
        "run --next",
        "symbolic link",
        "hard link",
    ];
    comment_has("queue_follow_ups", &queue);
    comment_has("same_master", &["follow_up", "check_follow_ups"]);
    comment_has("clean_up", &["queue_follow_ups"]);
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
fn run_with(sim: &Sim) -> Run {
    let graph = quiet_sheet();
    let dir = folder().join(".codeumbrella/runs/run-1");
    let mut run = Run::start(dir, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    run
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
    let run = run_with(&sim);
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
        ("set_version", true),
        ("write_pr", true),
        ("ste_check", true),
        ("check", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
    ]);
    assert_eq!(after_yes(&run), path);
    learner_calls(&sim, "follow_up", 1);
    safety_calls(&sim, 1);
    learner_calls(&sim, "correct_follow_ups", 0);
}

#[test]
fn a_bad_check_of_the_tasks_goes_to_correct_follow_ups_and_back() {
    let sim = Sim::new(&["check_follow_ups"]);
    let run = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    let path = pairs(&[
        ("check", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", false),
        ("correct_follow_ups", true),
        ("check_follow_ups", true),
        ("find_pr", true),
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
    let run = run_with(&sim);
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
    let dir = folder().join(".codeumbrella/runs/run-1");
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
    let mut run = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.status, Status::Done);
    let steps: Vec<String> = log(&run).into_iter().map(|(s, _)| s).collect();
    let last = &steps[steps.len() - 5..];
    let want = [
        "merge",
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
fn place() -> PathBuf {
    let dir = folder();
    fs::create_dir_all(dir.join(PAPER)).unwrap();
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
/// does. `false` means a bad result.
fn queue_step(dir: &Path) -> bool {
    let graph = default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    for words in &step.run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        let out = command.output().unwrap();
        if !out.status.success() {
            return false;
        }
    }
    true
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
    // Out of the queue, no file changed and no file is new.
    let queue = dir.join(QUEUE);
    let after = snapshot(&dir).into_iter();
    let others: Vec<_> = after.filter(|(p, _)| !p.starts_with(&queue)).collect();
    assert_eq!(others, before);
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
    fs::create_dir_all(run).unwrap();
    let before = snapshot(&dir);
    assert!(queue_step(&dir), "the step must be good");
    assert_eq!(snapshot(&dir), before);
}

/// A place with one good task in the paper and one task in the queue. The
/// file `outside.txt` is not a part of the paper.
fn place_with_good_task() -> PathBuf {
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

/// The rule with this number in the text of a page, with its sub-points.
/// An empty text if the page has no such rule.
fn rule_in(page: &str, number: usize) -> String {
    let head = format!("{number}. ");
    let next = format!("{}. ", number + 1);
    let mut found = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        let goes_on = inside && !line.is_empty() && !line.starts_with(&next);
        inside = line.starts_with(&head) || goes_on;
        if inside {
            found.push(line);
        }
    }
    found.join("\n")
}

/// The text has each sentence.
fn has_all(found: &str, sentences: &[&str], name: &str) {
    for sentence in sentences {
        assert!(found.contains(sentence), "{name}: {sentence}");
    }
}

#[test]
fn rule_21_of_the_learner_tells_the_steps_of_the_follow_up_tasks() {
    let page = text("roles/learner.md");
    let rule = rule_in(&page, 21);
    has_all(&rule, &LEARNER_RULE, "learner, rule 21");
    let words = rule_in(&page, 22);
    let plain = "22. Plain words for a person.";
    assert!(words.starts_with(plain), "rule 22: {words}");
}

#[test]
fn rule_9_of_the_safety_page_checks_the_paper_follow_ups() {
    let page = text("roles/safety.md");
    let rule = rule_in(&page, 9);
    assert!(rule.starts_with("9. "), "no rule 9: {page}");
    has_all(&rule, &SAFETY_RULE, "safety, rule 9");
}

// ---------------------------------------------------------------------
// The chat page and the documents
// ---------------------------------------------------------------------

/// The list items and the paragraphs of a page.
fn items(page: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut open = false;
    for line in page.lines() {
        let new = line.starts_with("- ") || line.starts_with('#');
        if line.trim().is_empty() {
            open = false;
        } else if open && !new {
            if let Some(last) = found.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
        } else {
            found.push(line.to_owned());
            open = true;
        }
    }
    found
}

/// The text of the part `## title` of a document.
fn section(rel: &str, title: &str) -> String {
    let page = text(rel);
    let head = format!("## {title}");
    let mut found = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with("## ") {
            inside = line == head;
        } else if inside {
            found.push(line);
        }
    }
    assert!(!found.is_empty(), "{rel}: no part {title}");
    found.join("\n")
}

#[test]
fn the_chat_shows_each_follow_up_task_at_the_approval() {
    let page = text(SKILL);
    let all = items(&page);
    let one = |i: &String| CHAT_APPROVAL.iter().all(|s| i.contains(s));
    assert!(all.iter().any(one), "no item has {CHAT_APPROVAL:?}");
    let part = section(SKILL, "Work that is not in the run");
    has_all(&part, &CHAT_RULE, SKILL);
}

#[test]
fn agents_md_has_the_paper_the_test_file_and_the_sheet_lines() {
    let words = section("AGENTS.md", "Words");
    let head = "| Paper `follow_ups` |";
    let row = words.lines().any(|l| l.starts_with(head));
    assert!(row, "no row for the paper follow_ups");
    let structure = section("AGENTS.md", "Structure");
    let name = "`tests/follow_ups.rs`";
    let line = structure.lines().find(|l| l.contains(name));
    let found = line.is_some_and(|l| l.starts_with('|'));
    assert!(found, "no row for the tests");
    let sheet = section("AGENTS.md", "The sheet");
    has_all(&sheet, &SHEET_LINES, "AGENTS.md, The sheet");
}

#[test]
fn the_safety_rules_of_agents_md_tell_the_follow_up_tasks() {
    let rules = section("AGENTS.md", "Safety rules");
    has_all(&rules, &SAFETY_LINES, "AGENTS.md, Safety rules");
}

/// The position of the first line that starts with `start`.
fn line_at(lines: &[&str], start: &str) -> usize {
    let at = lines.iter().position(|l| l.starts_with(start));
    at.unwrap_or_else(|| panic!("no line {start}"))
}

#[test]
fn the_architecture_shows_the_new_steps_on_the_path() {
    let path = section("ARCHITECTURE.md", "The path of a task");
    let lines: Vec<&str> = path.lines().collect();
    let push = line_at(&lines, "push");
    let follow = line_at(&lines, "follow_up");
    let look = line_at(&lines, "check_follow_ups");
    let you = line_at(&lines, "YOU: PR?");
    assert!(push < follow && follow < look, "{path}");
    assert!(look < you, "{path}");
    assert!(path.contains("correct_follow_ups"), "{path}");
    let find = line_at(&lines, "find_pr");
    assert!(look < find && find < you, "{path}");
    let push_line = lines[push];
    let stale = push_line.contains("find the PR");
    assert!(!stale, "{push_line}");
    let tidy = line_at(&lines, "tidy_lessons");
    let queue = line_at(&lines, "queue_follow_ups");
    let clean = line_at(&lines, "clean_up");
    assert!(tidy < queue && queue < clean, "{path}");
    has_all(&text("ARCHITECTURE.md"), &ARCH_LINES, "ARCHITECTURE.md");
}

#[test]
fn the_readme_tells_the_follow_up_tasks() {
    let readme = text("README.md");
    has_all(&readme, &README_LINES, "README.md");
    // A table row is one line, so the test reads the lines.
    let row = readme.lines().find(|l| l.starts_with("| The PR |"));
    let row = row.expect("the row The PR");
    let queue = row.find("Then it puts the follow-up tasks into the queue.");
    let clean = row.find("`clean_up`");
    let both = queue.zip(clean);
    assert!(both.is_some_and(|(q, c)| q < c), "{row}");
}
