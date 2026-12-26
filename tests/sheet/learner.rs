//! Tests of the role `learner`: the steps `learn` and `save_lessons`, the
//! settings files and `init`. The worker is
//! simulated. No Claude and no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::{env, fs};

/// The fan parts of `check`, in the sequence of the sheet.
const PARTS: [&str; 5] = [
    "check_tests",
    "check_safety",
    "check_review",
    "check_security",
    "check_use",
];

/// The three files of the role `learner`.
const FILES: [&str; 3] = [
    "roles/learner.md",
    "roles/learner.claude.json",
    "roles/learner.codex.txt",
];

/// The write entry of the paper `lessons` in the Claude settings.
const CLAUDE_ENTRY: &str = "Edit(/{project}/.codeumbrella/runs/{run}/papers/lessons/**)";

/// The write entry of the paper `lessons` in the Codex settings, with the
/// separator after it.
const CODEX_ENTRY: &str = r#""{project}/.codeumbrella/runs/{run}/papers/lessons"="write", "#;

/// The write entry of the paper `follow_ups` in the Claude settings.
const CLAUDE_FOLLOW_UPS: &str = "Edit(/{project}/.codeumbrella/runs/{run}/papers/follow_ups/**)";

/// The write entry of the paper `follow_ups` in the Codex settings.
const CODEX_FOLLOW_UPS: &str =
    r#""{project}/.codeumbrella/runs/{run}/papers/follow_ups"="write", "#;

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
fn folder() -> common::TempDir {
    common::temp_folder("learner")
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
fn the_step_learn_comes_after_take_master_and_goes_to_set_version() {
    let graph = default_sheet();
    let learn = graph.step("learn").unwrap();
    assert_eq!(learn.kind, Kind::Worker);
    assert_eq!(learn.role.as_deref(), Some("learner"));
    assert_eq!(learn.reads, ["spec"]);
    assert_eq!(learn.writes, ["lessons"]);
    assert_eq!(learn.next.as_deref(), Some("look_for_stops"));
    assert!(learn.on_bad.is_none(), "{:?}", learn.on_bad);
    assert!(learn.max_tries.is_none(), "{:?}", learn.max_tries);
    assert!(learn.run.is_empty() && learn.fan.is_empty());
    assert!(learn.tool.is_none());
    assert!(learn.model.is_none() && learn.effort.is_none());
    // Only `take_master` goes to `learn`.
    for name in graph.steps.keys() {
        let goes = goes_to(&graph, name, "learn");
        assert_eq!(goes, name == "take_master", "{name}");
    }
}

#[test]
fn the_repair_goes_to_check_and_not_through_learn() {
    let graph = default_sheet();
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    let simplify = graph.step("simplify").unwrap();
    assert_eq!(simplify.next.as_deref(), Some("work_was_done"));
    let merge = graph.step("take_master").unwrap();
    assert_eq!(merge.next.as_deref(), Some("learn"));
    let build = graph.step("build").unwrap();
    assert_eq!(build.next.as_deref(), Some("look_for_no"));
}

#[test]
fn check_safety_reads_the_paper_lessons_and_the_other_parts_do_not() {
    let graph = default_sheet();
    let safety = graph.step("check_safety").unwrap();
    assert_eq!(safety.role.as_deref(), Some("safety"));
    assert_eq!(safety.reads, ["spec", "lessons"]);
    assert!(safety.writes.is_empty(), "{:?}", safety.writes);
    let tests = graph.step("check_tests").unwrap();
    assert_eq!(tests.reads, ["spec", "tests"]);
    let review = graph.step("check_review").unwrap();
    assert_eq!(review.reads, ["spec", "pr", "lessons"]);
    for name in ["check_security", "check_use"] {
        let part = graph.step(name).unwrap();
        assert_eq!(part.reads, ["spec"], "{name}");
    }
}

#[test]
fn merge_goes_to_save_lessons_and_save_lessons_goes_to_clean_up() {
    let graph = default_sheet();
    let merge = graph.step("merge").unwrap();
    assert_eq!(merge.next.as_deref(), Some("wait_for_merge"));
    let save = graph.step("save_lessons").unwrap();
    assert_eq!(save.kind, Kind::Command);
    let words: Vec<&String> = save.run.iter().flatten().collect();
    for part in ["merge-file", "--union", ".codeumbrella/lessons.md"] {
        assert!(words.iter().any(|w| w.contains(part)), "{part}: {words:?}");
    }
    assert_eq!(save.next.as_deref(), Some("tidy_lessons"));
    let tidy = graph.step("tidy_lessons").unwrap();
    assert_eq!(tidy.next.as_deref(), Some("queue_follow_ups"));
    let clean = graph.step("clean_up").unwrap();
    assert!(clean.next.is_none(), "{:?}", clean.next);
    assert!(save.on_bad.is_none(), "{:?}", save.on_bad);
    assert!(save.max_tries.is_none(), "{:?}", save.max_tries);
    assert!(save.reads.is_empty() && save.writes.is_empty());
    // Only `wait_for_merge` goes to `save_lessons`.
    for name in graph.steps.keys() {
        let goes = goes_to(&graph, name, "save_lessons");
        assert_eq!(goes, name == "wait_for_merge", "{name}");
    }
}

// ---------------------------------------------------------------------
// The settings files of the role `learner`
// ---------------------------------------------------------------------

#[test]
fn the_claude_settings_of_learner_are_those_of_the_simplifier_and_one_entry() {
    let mut learner = json("roles/learner.claude.json");
    let simplifier = json("roles/simplifier.claude.json");
    let entry = Value::from(CLAUDE_ENTRY);
    let allow = learner["permissions"]["allow"].as_array_mut();
    let allow = allow.expect("a list permissions.allow");
    let count = allow.iter().filter(|v| **v == entry).count();
    assert_eq!(count, 1, "{allow:?}");
    allow.retain(|v| *v != entry);
    // The entry of the paper `follow_ups` is the second entry.
    let follow = Value::from(CLAUDE_FOLLOW_UPS);
    allow.retain(|v| *v != follow);
    assert_eq!(learner, simplifier);
}

#[test]
fn the_codex_settings_of_learner_are_those_of_the_simplifier_and_one_entry() {
    let learner = text("roles/learner.codex.txt");
    let simplifier = text("roles/simplifier.codex.txt");
    let count = learner.matches(CODEX_ENTRY).count();
    assert_eq!(count, 1, "{learner}");
    let rest = learner.replacen(CODEX_ENTRY, "", 1);
    // The entry of the paper `follow_ups` is the second entry.
    assert_eq!(rest.replacen(CODEX_FOLLOW_UPS, "", 1), simplifier);
    assert!(!learner.contains(":tmpdir"), "{learner}");
    assert!(!learner.contains("danger"), "{learner}");
}

// ---------------------------------------------------------------------
// The built command: `init`, `init --update` and `save_lessons`
// ---------------------------------------------------------------------

/// Starts the built command in `dir`, with `dir/bin` first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("PATH", path);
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
fn init_writes_the_three_files_of_learner_and_no_lessons_file() {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    for rel in FILES {
        assert_eq!(written(&dir, rel), text(rel), "{rel}");
    }
    let lessons = dir.join(".codeumbrella/lessons.md");
    assert!(!lessons.exists(), "init wrote lessons.md");
}

#[test]
fn init_update_writes_the_three_files_into_a_project_of_before() {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    for rel in FILES {
        let path = dir.join(".codeumbrella").join(rel);
        fs::remove_file(path).unwrap();
    }
    let out = cu(&dir, &["init", "--update"]);
    assert!(out.status.success(), "{}", all(&out));
    for rel in FILES {
        assert_eq!(written(&dir, rel), text(rel), "{rel}");
    }
}

#[test]
fn init_update_does_not_change_the_lessons_file() {
    let dir = folder();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    let lessons = dir.join(".codeumbrella/lessons.md");
    let mine = "Runs read to: run-1\n\n- An entry. (19 November 2026)\n";
    fs::write(&lessons, mine).unwrap();
    let out = cu(&dir, &["init", "--update"]);
    assert!(out.status.success(), "{}", all(&out));
    assert_eq!(fs::read_to_string(&lessons).unwrap(), mine);
    let before = dir.join(".codeumbrella/lessons.md.before");
    assert!(!before.exists(), "init --update made a copy");
    assert!(!all(&out).contains("lessons.md"), "{}", all(&out));
}

/// Runs `git` in a folder, with a name and an email. Gives the output text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A new project: a git repo with the factory files, and a folder `bin`
/// for the simulated tools.
fn project() -> common::TempDir {
    let dir = folder();
    fs::create_dir_all(dir.join("bin")).unwrap();
    let out = cu(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    dir
}

/// Writes a simulated tool: a shell script in the `bin` folder of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let bin = dir.join("bin");
    // Workers start in the work folder, so the script needs the full path.
    let script = script.replace("$PWD/bin", &bin.display().to_string());
    let path = bin.join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
}

/// The id of the run that an output names.
fn id(out: &Output) -> String {
    let text = all(out);
    let line = text.lines().find(|l| l.starts_with("Run:      "));
    let line = line.unwrap_or_else(|| panic!("no run: {text}"));
    line["Run:      ".len()..].to_owned()
}

/// The text that the simulated learner writes into the paper `lessons`.
const LESSONS: &str = "Runs read to: run-1\n\n- A lesson. (run-1, 19 November 2026)\n";

/// A simulated `claude`. From the work copy, it writes the file of the
/// paper `lessons`. Then it gives a good result.
const CLAUDE: &str = r#"cp "$PWD/bin/lessons.md" ../papers/lessons/lessons.md
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `gh` that records its words and gives a good result.
const GH: &str = r#"echo "$@" >> "$PWD/bin/gh.txt""#;

/// A simulated `gh` that records its words and gives an error.
const GH_BAD: &str = r#"echo "$@" >> "$PWD/bin/gh.txt"
exit 1"#;

/// The commands of the simulated step `merge`, as a list for a small sheet.
/// They run `gh`, and then write the files `pushed` and `merged` of the run.
/// The tests of the commands of the default sheet are in `merge_head.rs`.
pub fn merge_commands() -> String {
    let write = r#"cd .codeumbrella/runs/{run} &&
printf %s "$1" > pushed && printf %s "$2" > merged"#;
    let record = ["sh", "-c", write, "sh", common::PUSHED, common::RECORD];
    serde_json::json!([["gh", "pr", "merge"], record]).to_string()
}

/// A sheet with five steps. `COPY` and `SAVE` get the commands of the steps
/// `copy` and `save_lessons` of the default sheet. `MERGE` gets the commands
/// of `merge_commands`.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: COPY
    next: learn
  learn:
    role: learner
    writes: [lessons]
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
";

/// The commands of a step of the default sheet, as a list for a sheet.
fn commands(name: &str) -> String {
    let graph = default_sheet();
    let step = graph.step(name).unwrap();
    serde_json::to_string(&step.run).unwrap()
}

/// The small sheet, with two steps of the default sheet.
fn lessons_sheet() -> String {
    let sheet = SHEET.replace("COPY", &commands("copy"));
    let sheet = sheet.replace("MERGE", &merge_commands());
    sheet.replace("SAVE", &commands("save_lessons"))
}

/// The steps of the log of a run, in sequence.
fn logged(dir: &Path, id: &str) -> Vec<String> {
    let rel = format!(".codeumbrella/runs/{id}/log.jsonl");
    let log = fs::read_to_string(dir.join(rel)).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        found.push(value["step"].as_str().unwrap().to_owned());
    }
    found
}

/// A project with the small sheet and the simulated tools. It starts a run
/// and gives the project folder and the id of the run.
fn lessons_run(gh: &str) -> (common::TempDir, String) {
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "gh", gh);
    fs::write(dir.join("bin/lessons.md"), LESSONS).unwrap();
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, lessons_sheet()).unwrap();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(all(&run).contains("Status:   Waiting"), "{}", all(&run));
    let id = id(&run);
    (dir, id)
}

#[test]
fn after_a_yes_at_approval_the_project_gets_the_text_of_the_paper() {
    let (dir, id) = lessons_run(GH);
    let saved = dir.join(".codeumbrella/lessons.md");
    assert!(!saved.exists(), "lessons.md is there before the merge");
    let paper = format!(".codeumbrella/runs/{id}/papers/lessons/lessons.md");
    assert_eq!(fs::read_to_string(dir.join(&paper)).unwrap(), LESSONS);

    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    assert!(all(&yes).contains("Status:   Done"), "{}", all(&yes));
    assert_eq!(fs::read_to_string(&saved).unwrap(), LESSONS);
    let gh = fs::read_to_string(dir.join("bin/gh.txt")).unwrap();
    assert!(gh.contains("pr merge"), "{gh}");
    // The copy comes after the merge, and the run ends after it.
    let steps = logged(&dir, &id);
    let last = &steps[steps.len() - 2..];
    assert_eq!(last, ["merge", "save_lessons"], "{steps:?}");
    // Git does not see the file.
    let rel = ".codeumbrella/lessons.md";
    git(&dir, &["check-ignore", "--quiet", rel]);
}

#[test]
fn a_bad_merge_writes_no_lessons_file_into_the_project() {
    let (dir, id) = lessons_run(GH_BAD);
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    assert!(all(&yes).contains("Status:   Stopped"), "{}", all(&yes));
    let saved = dir.join(".codeumbrella/lessons.md");
    assert!(!saved.exists(), "lessons.md after a bad merge");
    let steps = logged(&dir, &id);
    let found = steps.iter().any(|s| s == "save_lessons");
    assert!(!found, "{steps:?}");
}

/// A simulated `sleep` for a step that waits for the lock of the lessons. It
/// puts a link in the position of the paper, and then removes the lock.
const SWAP: &str = r"for p in .codeumbrella/runs/*/papers/lessons/lessons.md; do
  ln -sf $PWD/bin/private.md $p
done
rm .codeumbrella/lessons.lock";

#[test]
fn a_paper_that_becomes_a_link_in_the_wait_for_the_lock_is_refused() {
    let (dir, id) = lessons_run(GH);
    fs::write(dir.join("bin/private.md"), "- A private text.\n").unwrap();
    tool(&dir, "sleep", SWAP);
    let lock = dir.join(".codeumbrella/lessons.lock");
    fs::write(&lock, "run-1795000000-0001 1\n").unwrap();

    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    let output = all(&yes);
    assert!(output.contains("Status:   Stopped"), "{output}");
    assert!(output.contains("refused, a link"), "{output}");
    let saved = dir.join(".codeumbrella/lessons.md");
    assert!(!saved.exists(), "the text of the link is in lessons.md");
    assert!(!lock.exists(), "the refused step keeps its lock");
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

/// Checks the job of each call of `learn`.
fn learn_jobs(sim: &Sim, times: usize) {
    let calls = sim.calls("learn");
    assert_eq!(calls.len(), times, "{calls:?}");
    for call in calls {
        assert!(call.rules.ends_with("learner.md"), "{:?}", call.rules);
        assert_eq!(call.reads, ["spec"]);
        assert_eq!(call.writes, ["lessons"]);
    }
}

#[test]
fn a_run_does_learn_after_simplify_and_check_after_learn() {
    let graph = quiet_sheet();
    let sim = Sim::new(&[]);
    let (mut run, _dir) = run_with(&sim);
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
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    assert_eq!(after_yes(&run), path);
    learn_jobs(&sim, 1);
    // The safety checker gets the paper `lessons`.
    let safety = sim.calls("check_safety");
    assert_eq!(safety.len(), 1, "{safety:?}");
    assert_eq!(safety[0].reads, ["spec", "lessons"]);
    // After a yes at `approval`, the run does `merge`, `wait_for_merge`,
    // `save_lessons` and `clean_up`.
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

#[test]
fn a_bad_check_goes_to_repair_and_back_to_check_with_no_learn() {
    let sim = Sim::new(&["check_tests"]);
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
        ("check", false),
        ("repair", true),
        ("look_for_lesson", true),
        ("write_pr", true),
        ("size_check", true),
        ("ste_check", true),
        ("check", true),
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    assert_eq!(after_yes(&run), path);
    learn_jobs(&sim, 1);
}

#[test]
fn after_a_no_at_approval_the_run_does_learn_again_before_check() {
    let graph = quiet_sheet();
    let sim = Sim::new(&[]);
    let (mut run, _dir) = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    run.answer(false, "Change the heading.").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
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
        ("no_locked_files", true),
        ("push", true),
        ("follow_up", true),
        ("check_follow_ups", true),
        ("find_pr", true),
        ("show_github_checks", true),
    ]);
    assert_eq!(after_yes(&run), path);
    learn_jobs(&sim, 2);
}

#[test]
fn a_bad_result_of_learn_stops_the_run() {
    let sim = Sim::new(&["learn"]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("learn"));
    assert!(run.state.note.contains("learn"), "{}", run.state.note);
    assert!(sim.calls("check_tests").is_empty());
    learn_jobs(&sim, 1);
}

// ---------------------------------------------------------------------
// The rules page of the learner
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The rules pages of the other roles
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The chat page and the documents
// ---------------------------------------------------------------------
