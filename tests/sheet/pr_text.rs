//! Tests of the PR text of version 0.1.26: the paper `pr`, the role
//! `writer`, the step `write_pr`, the steps `find_pr` and `open_pr` with a
//! simulated `gh`. No Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, TASK, TRIAL, World};

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::symlink;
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

/// The three files of the role `writer`.
const FILES: [&str; 3] = [
    "roles/writer.md",
    "roles/writer.claude.json",
    "roles/writer.codex.txt",
];

/// The word that makes `gh` read the clean copy.
const GIT_DIR: &str = "GIT_DIR=.codeumbrella/runs/{run}/clean/.git";

/// The start of the first command of the step `find_pr`.
const VIEW: [&str; 6] = ["env", GIT_DIR, "gh", "pr", "view", "codeumbrella/{run}"];

/// The title file of the paper `pr`, from the project folder.
const TITLE: &str = ".codeumbrella/runs/{run}/papers/pr/title.txt";

/// The text file of the paper `pr`, from the project folder.
const BODY: &str = ".codeumbrella/runs/{run}/papers/pr/body.md";

/// The folder of the paper `pr`, after `/` in a Claude rule.
const PR_PATH: &str = "{project}/.codeumbrella/runs/{run}/papers/pr";

/// The write entry of the paper `pr` in the Claude settings.
const CLAUDE_ENTRY: &str = "Edit(/{project}/.codeumbrella/runs/{run}/papers/pr/**)";

/// The deny rule of the work copy in the Claude settings of the writer.
const WORK_DENY: &str = "Edit(/{project}/.codeumbrella/runs/{run}/work/**)";

/// The deny rule of the reviewer that the writer does not have.
const ALL_DENY: &str = "Edit(/{project}/**)";

/// The write entry of the paper `pr` in the Codex settings.
const CODEX_ENTRY: &str = r#""{project}/.codeumbrella/runs/{run}/papers/pr"="write""#;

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

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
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
    common::temp_folder("pr")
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
fn no_command_of_the_sheet_uses_fill() {
    let graph = common::default_sheet();
    for (name, step) in &graph.steps {
        for word in step.run.iter().flatten() {
            assert!(!word.starts_with("--fill"), "{name}: {word}");
        }
    }
}

#[test]
fn the_planner_steps_write_spec_tests_and_pr() {
    let graph = common::default_sheet();
    let mut names = vec!["plan".to_owned(), "correct_plan".to_owned()];
    names.extend([2, 3].map(|n| format!("correct_plan_{n}")));
    for name in &names {
        let step = graph.step(name).unwrap();
        assert_eq!(step.role.as_deref(), Some("planner"), "{name}");
        assert_eq!(step.writes, ["spec", "tests", "pr"], "{name}");
    }
}

#[test]
fn write_pr_is_a_worker_step_of_the_writer_after_learn_and_repair() {
    let graph = common::default_sheet();
    let step = graph.step("write_pr").unwrap();
    assert_eq!(step.kind, Kind::Worker);
    assert_eq!(step.role.as_deref(), Some("writer"));
    assert_eq!(step.reads, ["spec"]);
    assert_eq!(step.writes, ["pr"]);
    assert_eq!(step.next.as_deref(), Some("size_check"));
    assert!(step.on_bad.is_none(), "{:?}", step.on_bad);
    assert!(step.max_tries.is_none(), "{:?}", step.max_tries);
    let learn = graph.step("learn").unwrap();
    assert_eq!(learn.next.as_deref(), Some("look_for_stops"));
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    assert_eq!(repair.on_bad.as_deref(), Some("look_for_outdated_test"));
    assert_eq!(repair.max_tries, Some(3));
    assert_eq!(repair.role.as_deref(), Some("builder"));
    assert_eq!(repair.reads, ["spec"]);
    for name in graph.steps.keys() {
        let goes = goes_to(&graph, name, "write_pr");
        let after_repair = ["look_for_lesson", "correct_lesson"];
        let first = ["set_version", "check_limit"].contains(&name.as_str());
        let want = first || after_repair.contains(&name.as_str());
        assert_eq!(goes, want, "{name}");
    }
}

#[test]
fn check_review_reads_spec_and_pr_and_the_other_parts_keep_their_reads() {
    let graph = common::default_sheet();
    let reads = |name: &str| graph.step(name).unwrap().reads.clone();
    assert_eq!(reads("check_review"), ["spec", "pr", "lessons"]);
    assert_eq!(reads("check_tests"), ["spec", "tests"]);
    assert_eq!(reads("check_safety"), ["spec", "lessons"]);
    assert_eq!(reads("check_security"), ["spec"]);
    assert_eq!(reads("check_use"), ["spec"]);
}

/// True if a command uses `gh`: as a word, or in a script word.
fn uses_gh(words: &[String]) -> bool {
    let mut all = words.iter();
    all.any(|w| w == "gh" || w.starts_with("gh ") || w.contains(" gh "))
}

#[test]
fn each_command_with_gh_starts_with_the_word_git_dir() {
    let graph = common::default_sheet();
    let mut count = 0;
    for (name, step) in &graph.steps {
        for words in step.run.iter().filter(|w| uses_gh(w)) {
            count += 1;
            let head: Vec<&str> = words.iter().take(2).map(String::as_str).collect();
            assert_eq!(head, ["env", GIT_DIR], "{name}: {words:?}");
        }
    }
    assert!(count >= 4, "{count} commands with gh");
}

/// All the words of the commands of a step, from command `from` on.
fn words_of(graph: &Graph, name: &str, from: usize) -> Vec<String> {
    let step = graph.step(name).unwrap();
    let run = step.run.iter().skip(from).flatten();
    run.cloned().collect()
}

#[test]
fn find_pr_views_the_pr_first_and_then_puts_the_paper_into_it() {
    let graph = common::default_sheet();
    let find = graph.step("find_pr").unwrap();
    assert_eq!(find.run[0][..VIEW.len()], VIEW);
    assert!(find.run.len() >= 2, "{:?}", find.run);
    assert_eq!(find.on_bad.as_deref(), Some("open_pr"));
    assert_eq!(find.next.as_deref(), Some("show_github_checks"));
    assert!(find.reads.is_empty(), "{:?}", find.reads);
    let later = words_of(&graph, "find_pr", 1);
    for path in [TITLE, BODY] {
        let names = later.iter().any(|w| w.contains(path));
        assert!(names, "{path}: {later:?}");
    }
}

#[test]
fn open_pr_makes_the_pr_of_the_run_branch_with_the_paper() {
    let graph = common::default_sheet();
    let open = graph.step("open_pr").unwrap();
    assert_eq!(open.next.as_deref(), Some("show_github_checks"));
    assert!(open.reads.is_empty(), "{:?}", open.reads);
    let words = words_of(&graph, "open_pr", 0);
    for path in [TITLE, BODY, "codeumbrella/{run}"] {
        let names = words.iter().any(|w| w.contains(path));
        assert!(names, "{path}: {words:?}");
    }
}

/// A closing word also counts after `:` with no space and after `_`.
#[test]
fn the_check_of_the_title_refuses_these_forms_of_a_closing_word() {
    let graph = common::default_sheet();
    let dir = folder();
    let paper = dir.join(".codeumbrella/runs/run-1/papers/pr");
    fs::create_dir_all(&paper).unwrap();
    // The first command of `size_check`: `sh`, `-c`, the script and its words.
    let words = &graph.step("size_check").unwrap().run[0];
    let words: Vec<String> = words.iter().map(|w| w.replace("{run}", "run-1")).collect();
    let titles = [
        ("fix:GH-5", "fix:GH-5"),
        ("fix:o/r#5", "fix:o/r#5"),
        (
            "fixes http://github.com/o/r/issues/5",
            "fixes http://github.com/o/r/issues/5",
        ),
        ("_fix #5", "fix #5"),
    ];
    for (title, refused) in titles {
        fs::write(paper.join("title.txt"), format!("{title}\n")).unwrap();
        let mut command = Command::new(&words[0]);
        let out = command.args(&words[1..]).current_dir(&*dir).output();
        let out = out.unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{title}: {error}");
        let want = format!("title.txt has \"{refused}\".");
        assert!(error.contains(&want), "{title}: {error}");
    }
}

// ---------------------------------------------------------------------
// Runs of the quiet default sheet with a simulated worker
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

/// Checks the job of each call of `write_pr`.
fn writer_jobs(sim: &Sim, times: usize) {
    let calls = sim.calls("write_pr");
    assert_eq!(calls.len(), times, "{calls:?}");
    for call in calls {
        assert!(call.rules.ends_with("writer.md"), "{:?}", call.rules);
        assert_eq!(call.reads, ["spec"]);
        assert_eq!(call.writes, ["pr"]);
    }
}

#[test]
fn a_run_does_write_pr_after_learn_and_before_check() {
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
    writer_jobs(&sim, 1);
    let plan = sim.calls("plan");
    assert_eq!(plan.len(), 1, "{plan:?}");
    assert_eq!(plan[0].writes, ["spec", "tests", "pr"]);
    let review = sim.calls("check_review");
    assert_eq!(review.len(), 1, "{review:?}");
    assert_eq!(review[0].reads, ["spec", "pr", "lessons"]);
}

#[test]
fn a_repair_goes_to_write_pr_and_then_to_check() {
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
        ("check", true),
        ("run_tests", false),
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
    writer_jobs(&sim, 2);
    assert_eq!(sim.calls("learn").len(), 1);
}

#[test]
fn a_bad_repair_still_goes_to_the_plan() {
    let sim = Sim::new(&["check_tests", "repair"]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    let all = log(&run);
    let at = all.iter().position(|(s, ok)| s == "repair" && !ok);
    let at = at.unwrap_or_else(|| panic!("no bad repair: {all:?}"));
    let look = "look_for_outdated_test".to_owned();
    assert_eq!(all[at + 1], (look, true), "{all:?}");
    assert_eq!(all[at + 2], ("plan".to_owned(), true), "{all:?}");
    writer_jobs(&sim, 1);
}

#[test]
fn a_bad_result_of_write_pr_stops_the_run() {
    let sim = Sim::new(&["write_pr"]);
    let (run, _dir) = run_with(&sim);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("write_pr"));
    assert!(run.state.note.contains("write_pr"), "{}", run.state.note);
    assert!(sim.calls("check_tests").is_empty());
    writer_jobs(&sim, 1);
}

#[test]
fn after_a_no_at_approval_the_planner_and_the_writer_write_pr_again() {
    let graph = quiet_sheet();
    let sim = Sim::new(&[]);
    let (mut run, _dir) = run_with(&sim);
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    run.answer(false, "Say why.").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    run.answer(true, "").unwrap();
    run.go(&graph, &roles(), &sim).unwrap();
    assert_eq!(run.state.at.as_deref(), Some("approval"));
    let plan = sim.calls("plan");
    assert_eq!(plan.len(), 2, "{plan:?}");
    for call in plan {
        assert_eq!(call.writes, ["spec", "tests", "pr"]);
    }
    writer_jobs(&sim, 2);
}

// ---------------------------------------------------------------------
// The steps `find_pr` and `open_pr` with a simulated `gh`
// ---------------------------------------------------------------------

/// A simulated `gh`. It writes each call into `gh.log`: the value of
/// `GIT_DIR`, each word, and the text of each file that a word names.
///
/// These files in its folder tell it which PRs GitHub has:
///
/// - `open`: an open PR of the run branch. `pr create` makes this file.
/// - `closed`: an ended PR of that branch. The text is `CLOSED` or `MERGED`.
/// - `fork`: open PRs of forks with the same branch name. The text is their
///   count, and an empty text is one PR. They are newer than the other PRs.
///
/// A `pr list` gives the newest PRs first, and 30 PRs at the maximum. The
/// option `--limit` sets a different maximum.
///
/// These files give an error:
///
/// - `read-error`: `pr view` and `pr list` give an error.
/// - `read-empty`: `pr list` is good and prints nothing.
/// - `create-lost`: the next `pr create` makes the PR and gives an error.
const GH: &str = r#"#!/bin/sh
d="$CU_DATA"
echo "CALL GIT_DIR=$GIT_DIR" >> "$d/gh.log"
for a in "$@"; do
  echo "ARG $a" >> "$d/gh.log"
  if [ -f "$a" ]; then
    cat "$a" >> "$d/gh.log"
    echo >> "$d/gh.log"
  fi
done
verb="$1 $2"
expr=.
fields=
want=open
max=30
while [ $# -gt 0 ]; do
  case $1 in
    --jq | -q) expr=$2 ;;
    --json) fields=$2 ;;
    --state | -s) want=$2 ;;
    --limit | -L) max=$2 ;;
    --limit=*) max=${1#--limit=} ;;
  esac
  shift
done
row() {
  jq -nc --arg s "$1" --argjson x "$2" --argjson n "$3" --arg f "$fields" '
    {state: $s, isCrossRepository: $x, number: $n,
     url: "https://github.com/o/r/pull/\($n)"}
    | with_entries(select(.key as $k | $f | split(",") | index($k)))'
}
case $verb in
  "pr view" | "pr list")
    if [ -f "$d/read-error" ]; then
      echo "HTTP 502: Bad Gateway" >&2
      exit 1
    fi
    if [ -z "$fields" ]; then
      echo "a read with no --json" >&2
      exit 1
    fi
    ;;
esac
case $verb in
  "pr view")
    if [ -f "$d/open" ]; then
      found=$(row OPEN false 7)
    elif [ -f "$d/closed" ]; then
      found=$(row "$(cat "$d/closed")" false 5)
    else
      echo "no pull requests found for branch" >&2
      exit 1
    fi
    printf '%s\n' "$found" | jq -r "$expr"
    ;;
  "pr list")
    if [ -f "$d/read-empty" ]; then exit 0; fi
    n=0
    if [ -f "$d/fork" ]; then
      n=$(cat "$d/fork")
      n=${n:-1}
    fi
    {
      while [ "$n" -gt 0 ]; do
        row OPEN true $((n + 7))
        n=$((n - 1))
      done
      if [ -f "$d/open" ]; then row OPEN false 7; fi
      if [ -f "$d/closed" ] && [ "$want" != open ]; then
        row "$(cat "$d/closed")" false 5
      fi
    } | jq -sc --argjson m "$max" '.[:$m]' | jq -rc "$expr"
    ;;
  "pr create")
    if [ -f "$d/open" ]; then
      echo "a pull request for this branch already exists" >&2
      exit 1
    fi
    touch "$d/open"
    if [ -f "$d/create-lost" ]; then
      rm "$d/create-lost"
      echo "read: connection reset by peer" >&2
      exit 1
    fi
    echo https://github.com/o/r/pull/7
    ;;
  "pr edit")
    echo https://github.com/o/r/pull/7
    ;;
  *)
    echo "the simulated gh does not know: $verb" >&2
    exit 1
    ;;
esac
"#;

/// A sheet with the steps `find_pr` and `open_pr`. `FIND_RUN` and
/// `OPEN_RUN` get the commands of these steps of the default sheet.
const SHEET: &str = r"start: wait
steps:
  wait:
    type: person
    max_tries: 3
    next: find_pr
  find_pr:
    type: command
    run: FIND_RUN
    on_bad: open_pr
    next: approval
  open_pr:
    type: command
    run: OPEN_RUN
    max_tries: 2
    next: approval
  approval:
    type: person
    on_bad: wait
";

/// The title of the first try.
const FIRST_TITLE: &str = "Each PR gets a set structure and a checklist";

/// The title of the second try.
const SECOND_TITLE: &str = "The PR text gets a writer and a checklist";

/// A PR text with the 8 parts. `word` is in its first part.
fn pr_text(word: &str) -> String {
    let parts = [
        format!("## Purpose\n\nThe person sees the purpose. {word}\n"),
        "## Cause\n\nThe PR text was the commit text.\n".to_owned(),
        "Example: a PR had a branch name as its title.\n".to_owned(),
        "## How this PR prevents it\n\n- The sheet reads the paper.\n".to_owned(),
        "- The tests get a simulated `gh`.\n".to_owned(),
        "Version 0.1.26.\n".to_owned(),
        "## The sheet\n\n- `graph.example.yaml`\n".to_owned(),
        "## Checks\n\n- `cargo test`: the exit code is 0.\n".to_owned(),
    ];
    parts.join("\n")
}

/// Starts the built command in `dir`, with `bin` first on the PATH.
fn cu(dir: &Path, bin: &Path, args: &[&str]) -> Output {
    fs::create_dir_all(bin).unwrap();
    common::simulated_muninn(bin);
    let path = env::var("PATH").unwrap_or_default();
    let path = format!("{}:{path}", bin.display());
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("PATH", path);
    command.env("CU_DATA", bin);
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

/// A folder with the simulated `gh`.
fn bin() -> common::TempDir {
    let dir = folder();
    common::put_tool(&dir, "gh", GH);
    dir
}

/// The commands of a step of the default sheet, as a list for a sheet.
fn commands(name: &str) -> String {
    let graph = common::default_sheet();
    let step = graph.step(name).unwrap();
    serde_json::to_string(&step.run).unwrap()
}

/// The id of the run that an output names.
fn id(out: &Output) -> String {
    let text = all(out);
    let line = text.lines().find(|l| l.starts_with("Run:      "));
    let line = line.unwrap_or_else(|| panic!("no run: {text}"));
    line["Run:      ".len()..].to_owned()
}

/// A project with the test sheet, a folder with the simulated `gh`, and
/// a run that waits at the step `wait`.
fn start() -> (common::TempDir, common::TempDir, String) {
    let dir = folder();
    let bin = bin();
    let out = cu(&dir, &bin, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    fs::write(dir.join("keep.txt"), "x").unwrap();
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    let sheet = SHEET.replace("FIND_RUN", &commands("find_pr"));
    let sheet = sheet.replace("OPEN_RUN", &commands("open_pr"));
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let run = cu(&dir, &bin, &["--min-free-gb", "0", "run", "a task"]);
    let printed = all(&run);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    let id = id(&run);
    (dir, bin, id)
}

/// Writes the two files of the paper `pr` of the run `id`.
fn write_paper(dir: &Path, id: &str, title: &str, body: &str) {
    let paper = dir.join(".codeumbrella/runs").join(id).join("papers/pr");
    fs::create_dir_all(&paper).unwrap();
    fs::write(paper.join("title.txt"), format!("{title}\n")).unwrap();
    fs::write(paper.join("body.md"), body).unwrap();
}

/// The text that the simulated `gh` wrote. Empty if it had no call.
fn gh_log(bin: &Path) -> String {
    fs::read_to_string(bin.join("gh.log")).unwrap_or_default()
}

/// How many times `gh` got this word.
fn words_in(log: &str, word: &str) -> usize {
    let line = format!("ARG {word}");
    log.lines().filter(|l| *l == line).count()
}

/// Checks that each call of `gh` read the clean copy of the run `id`.
fn reads_the_clean_copy(log: &str, id: &str) {
    let want = format!("CALL GIT_DIR=.codeumbrella/runs/{id}/clean/.git");
    let calls: Vec<&str> = log.lines().filter(|l| l.starts_with("CALL ")).collect();
    assert!(!calls.is_empty(), "no call of gh: {log}");
    for call in calls {
        assert_eq!(call, want, "{log}");
    }
}

/// The names of the steps of the log of a run, with each result.
fn logged(dir: &Path, id: &str) -> Vec<(String, bool)> {
    let path = dir.join(".codeumbrella/runs").join(id).join("log.jsonl");
    let log = fs::read_to_string(path).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap().to_owned();
        found.push((step, value["ok"].as_bool().unwrap()));
    }
    found
}

/// Sends a yes at `wait`. The run must then wait at `approval`.
fn yes_at_wait(dir: &Path, bin: &Path, id: &str) {
    let yes = cu(dir, bin, &["answer", id, "wait", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    assert!(printed.contains("approval"), "{printed}");
}

#[test]
fn the_first_try_opens_the_pr_with_the_title_and_the_text_of_the_paper() {
    let (dir, bin, id) = start();
    write_paper(&dir, &id, FIRST_TITLE, &pr_text("first-try"));
    yes_at_wait(&dir, &bin, &id);
    let log = gh_log(&bin);
    assert!(log.contains(FIRST_TITLE), "{log}");
    assert!(log.contains(&pr_text("first-try")), "{log}");
    assert!(log.contains(&format!("codeumbrella/{id}")), "{log}");
    assert!(!log.contains("--fill"), "{log}");
    reads_the_clean_copy(&log, &id);
    let steps = logged(&dir, &id);
    let open = ("open_pr".to_owned(), true);
    assert!(steps.contains(&open), "{steps:?}");
}

#[test]
fn after_a_no_the_second_try_puts_the_new_text_into_the_open_pr() {
    let (dir, bin, id) = start();
    write_paper(&dir, &id, FIRST_TITLE, &pr_text("first-try"));
    yes_at_wait(&dir, &bin, &id);
    // GitHub has the PR of the run at this time.
    fs::write(bin.join("open"), "").unwrap();
    fs::remove_file(bin.join("gh.log")).unwrap();
    let why = "Say why.";
    let no = cu(&dir, &bin, &["answer", &id, "approval", "no", why]);
    let printed = all(&no);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    write_paper(&dir, &id, SECOND_TITLE, &pr_text("second-try"));
    yes_at_wait(&dir, &bin, &id);
    let log = gh_log(&bin);
    assert!(log.contains(SECOND_TITLE), "{log}");
    assert!(log.contains(&pr_text("second-try")), "{log}");
    assert!(!log.contains(FIRST_TITLE), "{log}");
    assert!(!log.contains("first-try"), "{log}");
    reads_the_clean_copy(&log, &id);
    // The second try makes no new PR.
    for line in log.lines() {
        assert_ne!(line, "ARG create", "{log}");
        let makes = line.starts_with("ARG ") && line.ends_with("/pulls");
        assert!(!makes, "{log}");
    }
    let steps = logged(&dir, &id);
    let opens = steps.iter().filter(|(s, _)| s == "open_pr").count();
    assert_eq!(opens, 1, "{steps:?}");
    let last = steps.iter().rev().find(|(s, _)| s == "find_pr");
    assert_eq!(last, Some(&("find_pr".to_owned(), true)), "{steps:?}");
}

/// GitHub makes the PR, but its answer does not come back. The second try of
/// the same step then finds that PR.
#[test]
fn after_a_lost_answer_a_second_start_uses_the_pr_that_is_there() {
    let (dir, bin, id) = start();
    write_paper(&dir, &id, FIRST_TITLE, &pr_text("first-try"));
    fs::write(bin.join("create-lost"), "").unwrap();
    let yes = cu(&dir, &bin, &["answer", &id, "wait", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Stopped"), "{printed}");
    let steps = logged(&dir, &id);
    let bad = ("open_pr".to_owned(), false);
    assert_eq!(steps.last(), Some(&bad), "{steps:?}");
    assert!(bin.join("open").exists(), "GitHub has no PR");
    fs::remove_file(bin.join("gh.log")).unwrap();
    let again = cu(&dir, &bin, &["resume", &id]);
    let printed = all(&again);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    assert!(printed.contains("approval"), "{printed}");
    let log = gh_log(&bin);
    assert_eq!(words_in(&log, "create"), 0, "{log}");
    assert_eq!(words_in(&log, "edit"), 1, "{log}");
    assert!(log.contains(FIRST_TITLE), "{log}");
    assert!(log.contains(&pr_text("first-try")), "{log}");
    reads_the_clean_copy(&log, &id);
}

// ---------------------------------------------------------------------
// A link in the paper `pr` gives no text to `gh`
// ---------------------------------------------------------------------

/// The text of a file of the person outside the project.
const SECRET: &str = "SECRET-KEY-of-the-person";

/// A file outside the project with the secret text.
fn secret(dir: &Path) -> PathBuf {
    let path = dir.join("id_key");
    fs::write(&path, format!("{SECRET}\n")).unwrap();
    path
}

/// The folder of the paper `pr` of the run `id`.
fn paper_dir(dir: &Path, id: &str) -> PathBuf {
    let runs = dir.join(".codeumbrella/runs");
    runs.join(id).join("papers/pr")
}

/// Sends a yes at `wait`. Then checks that `gh` got no secret text and
/// made or changed no PR, and that the steps of the log from `from` on
/// have no good `find_pr` or `open_pr`, and a bad `open_pr`.
fn refused(dir: &Path, bin: &Path, id: &str, from: usize) {
    let yes = cu(dir, bin, &["answer", id, "wait", "yes"]);
    let printed = all(&yes);
    assert!(!printed.contains(SECRET), "{printed}");
    let log = gh_log(bin);
    assert!(!log.contains(SECRET), "{log}");
    for line in log.lines() {
        for word in ["ARG create", "ARG edit", "ARG api"] {
            assert_ne!(line, word, "{log}");
        }
        let makes = line.starts_with("ARG ") && line.contains("/pulls");
        assert!(!makes, "{log}");
    }
    let steps = logged(dir, id);
    let later = &steps[from..];
    let bad = ("open_pr".to_owned(), false);
    assert!(later.contains(&bad), "{steps:?}");
    for (step, ok) in later {
        let pr = step == "open_pr" || step == "find_pr";
        let good = pr && *ok;
        assert!(!good, "{steps:?}");
    }
}

#[test]
fn a_title_that_is_a_symbolic_link_gives_a_bad_step() {
    let (dir, bin, id) = start();
    write_paper(&dir, &id, FIRST_TITLE, &pr_text("first-try"));
    let title = paper_dir(&dir, &id).join("title.txt");
    fs::remove_file(&title).unwrap();
    let keys = folder();
    symlink(secret(&keys), &title).unwrap();
    refused(&dir, &bin, &id, 0);
}

#[test]
fn a_text_that_is_a_hard_link_gives_a_bad_step() {
    let (dir, bin, id) = start();
    write_paper(&dir, &id, FIRST_TITLE, &pr_text("first-try"));
    let body = paper_dir(&dir, &id).join("body.md");
    fs::remove_file(&body).unwrap();
    let keys = folder();
    fs::hard_link(secret(&keys), &body).unwrap();
    refused(&dir, &bin, &id, 0);
}

#[test]
fn a_paper_folder_that_is_a_symbolic_link_gives_a_bad_step() {
    let (dir, bin, id) = start();
    let other = folder();
    let line = format!("{SECRET}\n");
    fs::write(other.join("title.txt"), &line).unwrap();
    fs::write(other.join("body.md"), &line).unwrap();
    let paper = paper_dir(&dir, &id);
    fs::remove_dir_all(&paper).ok();
    fs::create_dir_all(paper.parent().unwrap()).unwrap();
    symlink(&other, &paper).unwrap();
    refused(&dir, &bin, &id, 0);
}

/// Opens the PR with the first text and says no at `approval`. Then the
/// paper gets `body` as the second text. It gives the count of log lines
/// from before the second text.
fn second_text(dir: &Path, bin: &Path, id: &str, body: &str) -> usize {
    write_paper(dir, id, FIRST_TITLE, &pr_text("first-try"));
    yes_at_wait(dir, bin, id);
    // GitHub has the PR of the run at this time.
    fs::write(bin.join("open"), "").unwrap();
    fs::remove_file(bin.join("gh.log")).unwrap();
    let why = "Say why.";
    let no = cu(dir, bin, &["answer", id, "approval", "no", why]);
    let printed = all(&no);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    write_paper(dir, id, SECOND_TITLE, body);
    logged(dir, id).len()
}

#[test]
fn after_a_no_a_linked_title_gives_no_text_to_the_open_pr() {
    let (dir, bin, id) = start();
    let from = second_text(&dir, &bin, &id, &pr_text("second-try"));
    let title = paper_dir(&dir, &id).join("title.txt");
    fs::remove_file(&title).unwrap();
    let keys = folder();
    symlink(secret(&keys), &title).unwrap();
    refused(&dir, &bin, &id, from);
    let steps = logged(&dir, &id);
    let bad = ("find_pr".to_owned(), false);
    assert!(steps[from..].contains(&bad), "{steps:?}");
}

/// A simulated `gh` for the step `show_github_checks`. The PR has a different
/// commit, so the step sends two texts and does not wait. The first `pr edit`
/// puts the file `NEXT` in the position of `BODY`.
const CHANGES_BODY: &str = r#"#!/bin/sh
case "$1 $2" in
  "pr view") echo 2222222222222222222222222222222222222222 ;;
  "pr edit")
    cat "$5" >> "$CU_LOG"
    if [ -e "$CU_NEXT" ]; then mv -f "$CU_NEXT" "$CU_BODY"; fi
    ;;
  *) exit 1 ;;
esac
"#;

#[test]
fn a_text_that_changes_in_the_wait_for_the_checks_does_not_go_to_github() {
    let graph = common::default_sheet();
    let words = graph.step("show_github_checks").unwrap().run.last();
    let words = words.unwrap().iter().map(|w| w.replace("{run}", "run-1"));
    let words: Vec<String> = words.collect();
    for change in ["link", "heading"] {
        let dir = folder();
        let run = dir.join(".codeumbrella/runs/run-1");
        write_paper(&dir, "run-1", FIRST_TITLE, &pr_text("first-try"));
        fs::write(run.join("pushed"), "1".repeat(40)).unwrap();
        let state = r#"{"results": {"find_pr": {"ok": true, "summary": "PR"}}}"#;
        fs::write(run.join("state.json"), state).unwrap();
        let (next, log) = (dir.join("next"), dir.join("log"));
        if change == "link" {
            symlink(secret(&dir), &next).unwrap();
        } else {
            fs::write(&next, format!("## For the person\n\n{SECRET}\n")).unwrap();
        }
        let body = paper_dir(&dir, "run-1").join("body.md");
        let tools = dir.join("bin");
        fs::create_dir(&tools).unwrap();
        common::put_tool(&tools, "gh", CHANGES_BODY);
        let path = env::var("PATH").unwrap_or_default();
        let path = format!("{}:{path}", tools.display());
        let mut command = Command::new(&words[0]);
        command
            .args(&words[1..])
            .current_dir(&dir)
            .env("PATH", path)
            .env("CU_LOG", &log)
            .env("CU_NEXT", &next)
            .env("CU_BODY", &body);
        let out = command.output().unwrap();
        assert!(out.status.success(), "{change}: {}", all(&out));
        // The paper changed between the two texts.
        let paper = fs::read_to_string(&body).unwrap();
        assert!(paper.contains(SECRET), "{change}: {paper}");
        let sent = fs::read_to_string(&log).unwrap();
        assert!(!sent.contains(SECRET), "{change}: {sent}");
        assert_eq!(sent.matches("first-try").count(), 2, "{change}: {sent}");
    }
}

// ---------------------------------------------------------------------
// The two headings that do not go to GitHub
// ---------------------------------------------------------------------

/// The words of the two headings.
const HEADINGS: [&str; 2] = ["For the person", "PR text checklist"];

/// The three steps that refuse such a heading.
const REFUSING: [&str; 3] = ["size_check", "find_pr", "open_pr"];

/// The id of the run of `Alone`.
const ALONE: &str = "run-1";

/// The count of characters of a stop note that `status` shows.
const SHOWN: usize = 300;

/// A folder with the paper `pr` and an empty work copy, and a folder with
/// the simulated `gh`. The test starts the commands of a step by itself.
struct Alone {
    dir: common::TempDir,
    bin: common::TempDir,
}

impl Alone {
    fn new() -> Self {
        let dir = folder();
        let bin = bin();
        // GitHub has the PR of the run, so `find_pr` changes it.
        fs::write(bin.join("open"), "").unwrap();
        write_paper(&dir, ALONE, FIRST_TITLE, "");
        let work = dir.join(".codeumbrella/runs").join(ALONE).join("work");
        fs::create_dir_all(&work).unwrap();
        let branch = format!("codeumbrella/{ALONE}");
        git(&work, &["init", "--quiet"]);
        git(&work, &["checkout", "--quiet", "-b", &branch]);
        git(&work, &["commit", "--quiet", "--allow-empty", "-m", "a"]);
        Self { dir, bin }
    }

    /// The same, with a usual text in the paper. GitHub has only the PRs that
    /// these files of the simulated `gh` tell.
    fn with(files: &[(&str, &str)]) -> Self {
        let alone = Self::new();
        alone.body(pr_text("usual").as_bytes());
        fs::remove_file(alone.bin.join("open")).unwrap();
        for (name, content) in files {
            fs::write(alone.bin.join(name), content).unwrap();
        }
        alone
    }

    /// Puts a new text into the paper, and removes the log of `gh`.
    fn body(&self, body: &[u8]) {
        let path = paper_dir(&self.dir, ALONE).join("body.md");
        fs::write(path, body).unwrap();
        fs::remove_file(self.bin.join("gh.log")).ok();
    }

    /// Runs the commands of a step of the default sheet, in sequence. The
    /// first bad command ends the step and gives its error text.
    fn step(&self, name: &str) -> Result<(), String> {
        let path = env::var("PATH").unwrap_or_default();
        let path = format!("{}:{path}", self.bin.display());
        let graph = common::default_sheet();
        for words in &graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", ALONE));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(&self.dir);
            command.env("CU_DATA", &*self.bin);
            let out = command.env("PATH", &path).output().unwrap();
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                return Err(error.into_owned());
            }
        }
        Ok(())
    }

    /// Checks that each of the three steps refuses `body` and names the
    /// heading with the words `name`. `gh` makes and changes no PR.
    fn refuses(&self, body: &[u8], name: &str) {
        self.body(body);
        let shown = String::from_utf8_lossy(body);
        let heading = format!("## {name}");
        for step in REFUSING {
            let Err(error) = self.step(step) else {
                panic!("{step} accepts {shown:?}");
            };
            assert!(error.contains(&heading), "{step}: {shown:?}: {error}");
        }
        self.sends_nothing(&shown);
    }

    /// Checks that `gh` made and changed no PR for the text `shown`.
    fn sends_nothing(&self, shown: &str) {
        let log = gh_log(&self.bin);
        for line in log.lines() {
            let sends = line == "ARG create" || line == "ARG edit";
            assert!(!sends, "{shown:?}: {log}");
        }
    }

    /// Checks that the three steps accept `body`. `gh` then gets the same
    /// text two times: for `edit` and for `create`.
    fn accepts(&self, body: &str) {
        self.body(body.as_bytes());
        let open = self.bin.join("open");
        fs::write(&open, "").unwrap();
        for step in REFUSING {
            // With no open PR, `open_pr` makes one.
            if step == "open_pr" {
                fs::remove_file(&open).unwrap();
            }
            let done = self.step(step);
            assert_eq!(done, Ok(()), "{step}: {body:?}");
        }
        let log = gh_log(&self.bin);
        for word in ["ARG create", "ARG edit"] {
            assert!(log.lines().any(|l| l == word), "{word}: {log}");
        }
        assert_eq!(log.matches(body).count(), 2, "{body:?}: {log}");
    }
}

/// A PR text with `lines` between two usual parts.
fn between(lines: &str) -> String {
    format!("Text.\n\n{lines}\n\n## Checks\n\nText.\n")
}

/// An error of `gh` does not tell that there is no PR.
#[test]
fn an_error_in_the_look_for_the_pr_makes_no_pr() {
    let alone = Alone::with(&[("read-error", "")]);
    for step in ["find_pr", "open_pr"] {
        let error = alone.step(step).unwrap_err();
        assert!(error.contains("HTTP 502"), "{step}: {error}");
    }
    alone.sends_nothing("an error of gh");
}

/// A good look for no PR prints a count. No output at all is not a count.
#[test]
fn an_empty_answer_in_the_look_for_the_pr_makes_no_pr() {
    let alone = Alone::with(&[("read-empty", "")]);
    let error = alone.step("open_pr").unwrap_err();
    assert!(!error.trim().is_empty(), "a bad step with no error text");
    alone.sends_nothing("an empty answer");
}

#[test]
fn a_closed_pr_and_a_merged_pr_are_not_the_open_pr() {
    for state in ["CLOSED", "MERGED"] {
        let alone = Alone::with(&[("closed", state)]);
        assert!(alone.step("find_pr").is_err(), "find_pr: {state}");
        alone.sends_nothing(state);
        assert_eq!(alone.step("open_pr"), Ok(()), "{state}");
        let log = gh_log(&alone.bin);
        assert_eq!(words_in(&log, "create"), 1, "{state}: {log}");
        assert_eq!(words_in(&log, "edit"), 0, "{state}: {log}");
    }
}

/// A person can open a PR from a fork with the same branch name. That PR is
/// not the PR of the run.
#[test]
fn a_pr_of_a_fork_is_not_the_pr_of_the_run() {
    let alone = Alone::with(&[("fork", "")]);
    assert_eq!(alone.step("open_pr"), Ok(()));
    let log = gh_log(&alone.bin);
    assert_eq!(words_in(&log, "create"), 1, "{log}");
    assert_eq!(words_in(&log, "edit"), 0, "{log}");
    // With the PR of the run too, the step changes that PR.
    let alone = Alone::with(&[("fork", ""), ("open", "")]);
    assert_eq!(alone.step("open_pr"), Ok(()));
    let log = gh_log(&alone.bin);
    assert_eq!(words_in(&log, "create"), 0, "{log}");
    assert_eq!(words_in(&log, "edit"), 1, "{log}");
}

/// The actual `gh` has this maximum too. Without it, the next test shows
/// nothing.
#[test]
fn the_simulated_gh_obeys_its_maximum() {
    let bin = bin();
    fs::write(bin.join("fork"), "40").unwrap();
    let cases: [(&[&str], &str); 4] = [
        (&[], "30"),
        (&["-L", "10"], "10"),
        (&["--limit", "35"], "35"),
        (&["--limit=100"], "40"),
    ];
    for (more, want) in cases {
        let mut command = Command::new(bin.join("gh"));
        command.env("CU_DATA", &*bin);
        command.args(["pr", "list", "--json", "number", "--jq", "length"]);
        let out = command.args(more).output().unwrap();
        assert_eq!(all(&out).trim(), want, "{more:?}");
    }
}

/// The PRs of the forks are newer, so they come first in the list. Their
/// count is above the 30 of `gh` and above the 100 of one page of GitHub.
#[test]
fn many_prs_of_forks_do_not_hide_the_pr_of_the_run() {
    let alone = Alone::with(&[("fork", "120"), ("open", "")]);
    assert_eq!(alone.step("open_pr"), Ok(()));
    let log = gh_log(&alone.bin);
    assert_eq!(words_in(&log, "create"), 0, "{log}");
    assert_eq!(words_in(&log, "edit"), 1, "{log}");
    assert!(log.contains("ARG --limit\nARG 1000\n"), "{log}");
    // With no PR of the run, the step makes one.
    let alone = Alone::with(&[("fork", "120")]);
    assert_eq!(alone.step("open_pr"), Ok(()));
    let log = gh_log(&alone.bin);
    assert_eq!(words_in(&log, "create"), 1, "{log}");
    assert_eq!(words_in(&log, "edit"), 0, "{log}");
}

#[test]
fn each_shape_of_a_heading_is_refused() {
    let alone = Alone::new();
    for name in HEADINGS {
        let (large, small) = (name.to_uppercase(), name.to_lowercase());
        let shapes = [
            format!("## {name}"),
            format!("# {name}"),
            format!("### {name}"),
            format!("###### {name}"),
            format!("   ## {name}"),
            format!("## {name}  "),
            format!("## {name}\t"),
            format!("## {name}\r"),
            format!("##\t{name}"),
            format!("##   {name}"),
            format!("## {name} ##"),
            format!("## {large}"),
            format!("## {small}"),
            format!("{name}\n---"),
            format!("{name}\n==="),
        ];
        for shape in &shapes {
            alone.refuses(between(shape).as_bytes(), name);
        }
        // The heading is the first line and the last line, with no line end.
        alone.refuses(shapes[0].as_bytes(), name);
    }
}

/// GitHub ends the comment block at the first `-->`. The backticks in the
/// block are no fence, so the last comment is open. The steps refuse the text
/// with that comment and the text with only the first comments.
#[test]
fn a_comment_block_after_an_open_comment_in_text_hides_no_comment() {
    let alone = Alone::new();
    for start in ["Text <!-- a\n\n<!--", "Text <!-- a\n   <!-- b"] {
        for fence in ["```", "~~~"] {
            let block = format!("{start}\n{fence}\n-->");
            let hidden = format!("{block}\n\n<!-- hidden");
            for body in [between(&block), between(&hidden)] {
                alone.body(body.as_bytes());
                for step in REFUSING {
                    let Err(error) = alone.step(step) else {
                        panic!("{step} accepts {body:?}");
                    };
                    assert!(error.contains("<!--"), "{step}: {body:?}: {error}");
                }
                alone.sends_nothing(&body);
            }
        }
    }
}

#[test]
fn a_heading_after_a_code_block_is_refused() {
    let alone = Alone::new();
    let blocks = [
        "```\ntext\n```",
        "```\ntext\n```  ",
        "```\ntext\n`````",
        "  ```\ntext\n ```",
        "````\n```\n````",
        "~~~\n```\n~~~",
        "```\ntext\n``` text\n```",
        "```a``` text",
    ];
    for name in HEADINGS {
        for block in blocks {
            let lines = format!("{block}\n## {name}");
            alone.refuses(between(&lines).as_bytes(), name);
        }
    }
}

#[test]
fn a_byte_that_is_not_utf_8_hides_no_heading() {
    let alone = Alone::new();
    for name in HEADINGS {
        let mut body = b"\xff\xfe text\n\n".to_vec();
        body.extend(format!("## {name}\n").as_bytes());
        alone.refuses(&body, name);
    }
}

#[test]
fn an_error_of_awk_gives_a_bad_result() {
    let alone = Alone::new();
    let usual = pr_text("usual");
    let heading = between("## For the person");
    for code in [1, 2, 127] {
        // This `awk` is first on the PATH. It reads nothing and stops.
        let script = format!("#!/bin/sh\necho 'awk: error' >&2\nexit {code}\n");
        common::put_tool(&alone.bin, "awk", &script);
        for body in [&usual, &heading] {
            alone.body(body.as_bytes());
            for step in REFUSING {
                let done = alone.step(step);
                assert!(done.is_err(), "{step}: exit code {code}: {body:?}");
            }
            alone.sends_nothing(body);
        }
    }
}

#[test]
fn a_text_that_is_no_heading_goes_to_github() {
    let alone = Alone::new();
    alone.accepts(&pr_text("usual"));
    for name in HEADINGS {
        let shapes = [
            format!("```\n## {name}\n```"),
            format!("```markdown\n## {name}\n```"),
            format!("~~~\n## {name}\n~~~"),
            format!("````\n```\n## {name}\n```\n````"),
            format!("~~~\n```\n## {name}\n~~~"),
            format!("```\n{name}\n---\n```"),
            format!("    ## {name}"),
            format!("\t## {name}"),
            format!("The part `## {name}` is not here."),
            format!("##{name}"),
            format!("####### {name}"),
            format!("## {name} today"),
            format!("{name}\n\n---"),
        ];
        for shape in &shapes {
            alone.accepts(&between(shape));
        }
    }
}

#[test]
fn the_checklist_file_does_not_go_to_github() {
    let alone = Alone::new();
    let path = paper_dir(&alone.dir, ALONE).join("checklist.md");
    fs::write(path, "- [ ] OPEN-ITEM\n").unwrap();
    alone.accepts(&pr_text("usual"));
    let log = gh_log(&alone.bin);
    assert!(!log.contains("OPEN-ITEM"), "{log}");
}

/// Checks the stop note of the run `id`. The part that `status` shows has
/// the heading with the words `name` and the next step.
fn the_note_names(dir: &Path, id: &str, name: &str) {
    let path = dir.join(".codeumbrella/runs").join(id).join("state.json");
    let state = fs::read_to_string(path).unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["at"], "open_pr", "{state}");
    let note = state["note"].as_str().unwrap();
    let shown: String = note.chars().take(SHOWN).collect();
    let heading = format!("## {name}");
    for word in [heading.as_str(), "write_pr", "state.json", "resume"] {
        assert!(shown.contains(word), "{word}: {note}");
    }
}

#[test]
fn a_new_pr_gets_no_text_with_one_of_the_headings() {
    for name in HEADINGS {
        let (dir, bin, id) = start();
        let body = format!("{}\n## {name}\n\n- A line.\n", pr_text("first-try"));
        write_paper(&dir, &id, FIRST_TITLE, &body);
        refused(&dir, &bin, &id, 0);
        the_note_names(&dir, &id, name);
    }
}

#[test]
fn an_open_pr_gets_no_text_with_one_of_the_headings() {
    for name in HEADINGS {
        let (dir, bin, id) = start();
        let body = format!("{}\n## {name}\n\n- A line.\n", pr_text("second-try"));
        let from = second_text(&dir, &bin, &id, &body);
        refused(&dir, &bin, &id, from);
        let steps = logged(&dir, &id);
        let bad = ("find_pr".to_owned(), false);
        assert!(steps[from..].contains(&bad), "{steps:?}");
        the_note_names(&dir, &id, name);
    }
}

// ---------------------------------------------------------------------
// The walls of the writer and of the planner
// ---------------------------------------------------------------------

/// True if a deny rule with a full path holds the folder of the paper.
fn covers_the_paper(rule: &str) -> bool {
    let Some(path) = rule.strip_prefix("Edit(/") else {
        return false;
    };
    let path = path.trim_end_matches(')').trim_end_matches("**");
    PR_PATH.starts_with(path.trim_end_matches('/'))
}

#[test]
fn the_claude_writer_has_the_walls_of_the_reviewer_and_one_write_entry() {
    let writer = json("roles/writer.claude.json");
    let reviewer = json("roles/reviewer.claude.json");
    assert_eq!(writer["sandbox"], reviewer["sandbox"]);
    assert_eq!(writer["disableAllHooks"], true);
    let allow = list(&writer["permissions"]["allow"]);
    let is_edit = |a: &&str| a.starts_with("Edit") || a.starts_with("Write");
    let edits: Vec<&str> = allow.iter().copied().filter(is_edit).collect();
    assert_eq!(edits, [CLAUDE_ENTRY], "{allow:?}");
    let deny = list(&writer["permissions"]["deny"]);
    let theirs = list(&reviewer["permissions"]["deny"]);
    for rule in theirs.iter().filter(|r| **r != ALL_DENY) {
        assert!(deny.contains(rule), "{rule}: {deny:?}");
    }
    assert!(deny.contains(&WORK_DENY), "{deny:?}");
    for rule in &deny {
        assert!(!covers_the_paper(rule), "{rule}");
    }
}

#[test]
fn the_codex_writer_is_the_reviewer_with_one_write_entry() {
    let writer = text("roles/writer.codex.txt");
    let reviewer = text("roles/reviewer.codex.txt");
    assert_eq!(writer.matches("\"write\"").count(), 1, "{writer}");
    assert!(writer.contains(CODEX_ENTRY), "{writer}");
    let before = format!("{CODEX_ENTRY}, ");
    let after = format!(", {CODEX_ENTRY}");
    let without = writer.replacen(&before, "", 1).replacen(&after, "", 1);
    assert_eq!(without, reviewer);
}

#[test]
fn the_planner_can_write_the_paper_pr_and_has_no_shell() {
    let file = json("roles/planner.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    assert!(allow.contains(&CLAUDE_ENTRY), "{allow:?}");
    let deny = list(&file["permissions"]["deny"]);
    assert!(deny.contains(&"Bash"), "{deny:?}");
    let codex = text("roles/planner.codex.txt");
    assert!(codex.contains(CODEX_ENTRY), "{codex}");
    assert!(codex.starts_with("{extends=\":read-only\""), "{codex}");
}

#[test]
fn init_puts_the_three_files_of_the_writer_into_a_project() {
    let dir = folder();
    let out = cu(&dir, &bin(), &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    for rel in FILES {
        let path = dir.join(".codeumbrella").join(rel);
        let read = fs::read_to_string(&path);
        let copy = read.unwrap_or_else(|e| panic!("{rel}: {e}"));
        assert_eq!(copy, text(rel), "{rel}");
    }
}

// ---------------------------------------------------------------------
// The rules pages
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The documents and the version
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// No link to a chat transcript
// ---------------------------------------------------------------------

// ---------------------------------------------------------------------
// The lists of the PR of a goal
// ---------------------------------------------------------------------

/// A goal with one complete task that has the spec `spec`. Gives the world
/// and the merge commit of the task.
fn goal_of_one_task(spec: &str) -> (World, String) {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let commit = world.commit(TRIAL, "a.txt", "a\n");
    let state = serde_json::json!({"task": "A part.", "goal": GOAL, "status": "Done"});
    world.notebook(TASK, &state);
    let run = world.run(TASK);
    fs::create_dir_all(run.join("papers/spec")).unwrap();
    fs::write(run.join("papers/spec/spec.md"), spec).unwrap();
    fs::write(run.join("task.txt"), "A part.\n").unwrap();
    let start = serde_json::json!({"event": "started", "queue_file": "run-1-01-a.txt"});
    fs::write(run.join("events.jsonl"), format!("{start}\n")).unwrap();
    fs::write(run.join("merged"), format!("Merge commit: {commit}\n")).unwrap();
    let goal = serde_json::json!({"task": "Make it.", "goal_tasks": {"run-1-01-a.txt": 1}});
    world.notebook(GOAL, &goal);
    (world, commit)
}

/// Gives the PR text of the goal.
fn goal_body(world: &World) -> String {
    for name in ["copy_trial", "open_goal_pr"] {
        world.step(name, GOAL).unwrap();
    }
    fs::read_to_string(world.run(GOAL).join("papers/pr/body.md")).unwrap()
}

#[test]
fn a_heading_line_in_a_code_block_does_not_end_the_manual_steps() {
    let spec = "## For the person\n\n```x``` first\n~~~~\n~~~\n# one\n~~~~\n\
                - second\n  ```sh\n# two\n## For the person\n  ```\n- third\n\n\
                ## Examples\n\n- not a step\n";
    let body = goal_body(&goal_of_one_task(spec).0);
    for word in ["first", "# one", "second", "# two", "third"] {
        assert!(body.contains(word), "no {word}: {body}");
    }
    assert!(!body.contains("not a step"), "{body}");
    assert!(
        !body.contains("are not known\n    run-1-01-a.txt"),
        "{body}"
    );
}

#[test]
fn a_code_block_with_no_end_makes_the_manual_steps_not_known() {
    let spec = "```\n## For the person\n\n- a step\n";
    let body = goal_body(&goal_of_one_task(spec).0);
    assert!(
        body.contains("run-1-01-a.txt: manual steps are not known"),
        "{body}"
    );
}

#[test]
fn a_long_list_of_the_goal_pr_is_cut_and_tells_it() {
    let long = "x".repeat(400);
    let steps: Vec<String> = (0..60).map(|n| format!("- step {n} {long}")).collect();
    let steps = steps.join("\n");
    let body = goal_body(&goal_of_one_task(&format!("## For the person\n{steps}\n")).0);
    assert!(body.contains("- step 49 "), "{body}");
    assert!(!body.contains("- step 50 "), "{body}");
    assert!(!body.contains(&long), "{body}");
    let note = "This list leaves out 10 of its lines. The result of show_goal";
    assert!(body.contains(note), "{body}");
}

#[test]
fn a_cut_task_list_of_the_goal_pr_points_to_the_git_log() {
    let (world, commit) = goal_of_one_task("");
    let run = world.run(TASK);
    let mut tasks = serde_json::Map::new();
    for n in 0..51 {
        let name = format!("run-1-{n:02}-a.txt");
        let copy = world.run(&format!("run-2-{n:02}"));
        fs::create_dir_all(&copy).unwrap();
        for file in ["state.json", "task.txt", "merged"] {
            fs::copy(run.join(file), copy.join(file)).unwrap();
        }
        let start = serde_json::json!({"event": "started", "queue_file": name});
        fs::write(copy.join("events.jsonl"), format!("{start}\n")).unwrap();
        tasks.insert(name, 1.into());
    }
    let goal = serde_json::json!({"task": "Make it.", "goal_tasks": tasks});
    world.notebook(GOAL, &goal);
    let body = goal_body(&world);
    assert_eq!(body.matches(&commit).count(), 51, "{body}");
    let note = format!(
        "This list leaves out 1 of its lines. The git log of the branch {TRIAL} has each merge commit."
    );
    assert!(body.contains(&note), "{body}");
}

#[test]
fn a_task_with_no_merge_commit_did_not_merge() {
    let (world, _) = goal_of_one_task("");
    fs::remove_file(world.run(TASK).join("merged")).unwrap();
    let error = world.step("copy_trial", GOAL).unwrap_err();
    assert!(error.contains("did not merge"), "{error}");
    assert!(!error.contains("push"), "{error}");
}
