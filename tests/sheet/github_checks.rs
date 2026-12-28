//! Tests of the step `show_github_checks`. It writes the results of the
//! GitHub checks into the text of the open PR. The clock, `sleep` and `gh`
//! are simulated, so no test waits. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::{Result, bail};
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

/// The step of these tests.
const STEP: &str = "show_github_checks";

/// The PR link that the step before prints.
const LINK: &str = "https://github.com/o/r/pull/7";

/// The commit in the file `pushed`.
const SHA: &str = "1111111111111111111111111111111111111111";

/// A different commit.
const OTHER: &str = "2222222222222222222222222222222222222222";

/// The text of `body.md` in the paper `pr`.
const BODY: &str = "## Purpose\n\nA text with `code` and $(no command).\n";

/// The heading of the part of this step.
const HEADING: &str = "## GitHub checks";

/// The sentence of the first text.
const PENDING: &str = "There is no result at this time.";

/// The start of each link of a simulated check.
const RUNS: &str = "https://github.com/o/r/actions/runs/";

/// The time limit of the step in seconds.
const LIMIT: u64 = 3600;

/// The limit for the first check, and for errors of `gh`, in seconds.
const FIRST: u64 = 300;

/// The time after a limit in which the step must end.
const SLACK: u64 = 120;

/// Runs the words after `$2` in the folder `$1`. The simulated tools of the
/// folder `$2` come first on the `PATH`.
const WRAP: &str = r#"cd "$1" && PATH="$2:$PATH" && export PATH && shift 2 && exec "$@""#;

/// Prints the output of the step before: the commit and the PR link.
const BEFORE: &str = r#"if [ -f "$1/pushed" ]; then echo "Commit: $(cat "$1/pushed")"
else echo "No SHA: no file pushed"; fi
echo https://github.com/o/r/pull/7"#;

/// The simulated `gh`. Its files are in the folder `DATA`:
///
/// - `calls` has each call.
/// - `checks-<time>` is the answer of `pr checks` from that time on. It is
///   a JSON list, `NONE` or `ERROR`.
/// - `head-<time>` is the commit of the PR from that time on.
/// - `mergeable-<time>` is the field `mergeable` from that time on.
/// - `swap-<time>` becomes the commit of the PR in a read of the checks.
/// - `view-error` and `refuse-edit` give an error of these two calls.
/// - `refuse-mergeable` gives an error of each read of `mergeable`.
/// - `text-<number>` is the text of each `pr edit`.
const GH: &str = r#"#!/bin/sh
d="DATA"
{ printf '%s' "$*" | tr '\n' ' '; echo; } >> "$d/calls"
now=$(cat "$d/clock" 2>/dev/null || echo 0)
bad() { echo "HTTP 502: Bad Gateway" >&2; exit 1; }
at() {
  best=
  top=-1
  for f in "$d/$1"-*; do
    t=${f##*-}
    if [ "$t" -le "$now" ] && [ "$t" -gt "$top" ]; then best=$f; top=$t; fi
  done
  cat "$best"
}
verb="$1 $2"
expr=.
fields=
file=
while [ $# -gt 0 ]; do
  case $1 in
    --jq | -q) expr=$2; shift ;;
    --json) fields=$2; shift ;;
    --body-file | -F) file=$2; shift ;;
  esac
  shift
done
case $verb in
  "pr view")
    [ ! -f "$d/view-error" ] || bad
    case $fields in
      *mergeable*) [ ! -f "$d/refuse-mergeable" ] || bad ;;
    esac
    jq -n --arg h "$(at head)" --arg m "$(at mergeable)" --arg f "$fields" '
      {headRefOid: $h, mergeable: $m, url: "https://github.com/o/r/pull/7"}
      | with_entries(select(.key as $k | $f | split(",") | index($k)))
    ' | jq -rc "$expr"
    ;;
  "pr checks")
    answer=$(at checks)
    for f in "$d"/swap-*; do
      if [ -f "$f" ] && [ "$now" -ge "${f##*-}" ]; then mv "$f" "$d/head-$now"; fi
    done
    case $answer in
      ERROR) bad ;;
      NONE) echo "no checks reported on the 'codeumbrella/run-1' branch" >&2; exit 1 ;;
    esac
    printf '%s\n' "$answer" | jq -rc "$expr" || exit 1
    case $answer in
      *'"bucket":"fail"'* | *'"bucket":"cancel"'*) exit 1 ;;
      *'"bucket":"pending"'*) exit 8 ;;
    esac
    ;;
  "pr edit")
    [ ! -f "$d/refuse-edit" ] || bad
    n=1
    while [ -f "$d/text-$n" ]; do n=$((n + 1)); done
    cat "$file" > "$d/text-$n"
    echo https://github.com/o/r/pull/7
    ;;
  "pr list") echo '[]' | jq -rc "$expr" ;;
  *) echo "the simulated gh does not know: $verb" >&2; exit 1 ;;
esac
"#;

/// The simulated `sleep`. It only moves the simulated clock.
const SLEEP: &str = r#"#!/bin/sh
c=$(cat "DATA/clock" 2>/dev/null || echo 0)
echo $((c + ${1%s})) > "DATA/clock"
"#;

/// The simulated `date`. The seconds come from the simulated clock.
const DATE: &str = r#"#!/bin/sh
[ "$*" = "+%s" ] || exec /bin/date "$@"
c=$(cat "DATA/clock" 2>/dev/null || echo 0)
echo $((1800000000 + c))
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

/// The default sheet. Only the step of these tests runs its own commands.
/// The step `find_pr` prints the commit and the link.
fn sheet(project: &Path, bin: &Path, run: &Path) -> Graph {
    let [project, bin, run] = [project, bin, run].map(|p| p.display().to_string());
    let mut graph = default_sheet();
    for (name, step) in &mut graph.steps {
        if name == STEP {
            for words in &mut step.run {
                let mut all = owned(&["sh", "-c", WRAP, "sh", &project, &bin]);
                all.append(words);
                *words = all;
            }
        } else if name == "find_pr" {
            step.run = vec![owned(&["sh", "-c", BEFORE, "sh", &run])];
        } else if !step.run.is_empty() {
            step.run = vec![owned(&["true"])];
        }
    }
    graph
}

/// No step of these tests has a worker.
struct NoWorker;

impl Worker for NoWorker {
    fn run(&self, job: &Job) -> Result<Outcome> {
        bail!("no worker for the step {}", job.step)
    }
}

/// One check as `gh pr checks` gives it.
fn check(name: &str, bucket: &str, link: &str) -> Value {
    json!({"name": name, "bucket": bucket, "link": link, "workflow": "ci"})
}

/// A check with a usual link that ends with its name.
fn usual(name: &str, bucket: &str) -> Value {
    check(name, bucket, &format!("{RUNS}{name}"))
}

/// A run with the paper `pr` and a file `pushed`, and the simulated tools.
struct World {
    base: common::TempDir,
    graph: Graph,
    run: Run,
}

impl World {
    fn new() -> Self {
        let base = common::temp_folder("checks");
        let names = ["project", "bin", "data"];
        let [project, bin, data] = names.map(|n| base.join(n));
        for dir in [&project, &bin, &data] {
            fs::create_dir_all(dir).unwrap();
        }
        for (name, text) in [("gh", GH), ("sleep", SLEEP), ("date", DATE)] {
            let text = text.replace("DATA", &data.display().to_string());
            let path = bin.join(name);
            fs::write(&path, text).unwrap();
            let mode = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&path, mode).unwrap();
        }
        let dir = project.join(".codeumbrella/runs/run-1");
        let graph = sheet(&project, &bin, &dir);
        let run = Run::start(dir, "a task", &graph).unwrap();
        let world = Self { base, graph, run };
        fs::create_dir_all(world.paper("")).unwrap();
        fs::write(world.paper("title.txt"), "A title\n").unwrap();
        fs::write(world.paper("body.md"), BODY).unwrap();
        world.pushed(SHA);
        world.put("head-0", SHA);
        world.put("mergeable-0", "MERGEABLE");
        world
    }

    /// A world with these checks from the start.
    fn with(checks: &[Value]) -> Self {
        let world = Self::new();
        world.checks(0, checks);
        world
    }

    /// The path of a file of the paper `pr`.
    fn paper(&self, name: &str) -> PathBuf {
        self.run.dir.join("papers/pr").join(name)
    }

    /// Writes the commit into the file `pushed`.
    fn pushed(&self, sha: &str) {
        fs::write(self.run.dir.join("pushed"), format!("{sha}\n")).unwrap();
    }

    /// Writes a file of the simulated `gh`.
    fn put(&self, name: &str, text: &str) {
        let path = self.base.join("data").join(name);
        fs::write(path, format!("{text}\n")).unwrap();
    }

    /// The text of a file of the simulated `gh`. Empty with no such file.
    fn data(&self, name: &str) -> String {
        let path = self.base.join("data").join(name);
        fs::read_to_string(path).unwrap_or_default()
    }

    /// GitHub gives these checks from this time on.
    fn checks(&self, time: u64, checks: &[Value]) {
        let text = serde_json::to_string(checks).unwrap();
        self.put(&format!("checks-{time}"), &text);
    }

    /// The seconds of the simulated clock.
    fn clock(&self) -> u64 {
        self.data("clock").trim().parse().unwrap_or(0)
    }

    /// Continues the run at `find_pr`. The step must not change `body.md`.
    fn go(&mut self) {
        let path = self.paper("body.md");
        let before = fs::read(&path).unwrap();
        self.run.state.at = Some("find_pr".to_owned());
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &NoWorker).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before, "body.md changed");
    }

    /// Goes to the PR question. Gives the line about the checks, which is
    /// before the commit and the link.
    fn asks(&mut self) -> String {
        self.go();
        let state = &self.run.state;
        assert_eq!(state.status, Status::Waiting, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
        let last = state.last.clone().unwrap().summary;
        assert!(state.note.ends_with(&last), "{}", state.note);
        let lines: Vec<&str> = last.lines().collect();
        assert_eq!(lines.len(), 3, "{last}");
        assert!(lines[0].starts_with("Checks: "), "{last}");
        assert_eq!(lines[2], LINK, "{last}");
        if self.run.dir.join("pushed").exists() {
            let commit = fs::read_to_string(self.run.dir.join("pushed")).unwrap();
            assert_eq!(lines[1], format!("Commit: {}", commit.trim()), "{last}");
        }
        lines[0].to_owned()
    }

    /// The part of this step in each text that `gh` got, in sequence. Each
    /// text must have `body.md` first and the part one time.
    fn parts(&self) -> Vec<String> {
        let texts = (1..).map(|n| self.data(&format!("text-{n}")));
        let texts = texts.take_while(|t| !t.is_empty());
        let part = |text: String| {
            assert_eq!(text.matches(HEADING).count(), 1, "{text}");
            let end = text.strip_prefix(BODY);
            let end = end.unwrap_or_else(|| panic!("no body.md first: {text}"));
            assert!(end.trim_start().starts_with(HEADING), "{text}");
            end.trim().to_owned()
        };
        texts.map(part).collect()
    }

    /// The part of the last text.
    fn last_part(&self) -> String {
        let parts = self.parts();
        assert!(!parts.is_empty(), "no text: {}", self.data("calls"));
        parts[parts.len() - 1].clone()
    }
}

/// The one line of a text with this word.
fn line(text: &str, word: &str) -> String {
    let found: Vec<&str> = text.lines().filter(|l| l.contains(word)).collect();
    assert_eq!(found.len(), 1, "{word}: {text}");
    found[0].to_owned()
}

/// The text of a line that is not between two backticks.
fn outside(line: &str) -> String {
    line.split('`').step_by(2).collect()
}

/// Checks the line of a check: its result and its usual link.
fn shows(text: &str, name: &str, result: &str) {
    let found = line(text, &format!("`{name}`"));
    assert!(found.contains(&format!("{RUNS}{name}")), "{found}");
    assert!(outside(&found).contains(result), "{result}: {found}");
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn the_step_is_between_the_pr_and_the_question() {
    let graph = default_sheet();
    let step = graph.step(STEP).unwrap();
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("approval"));
    assert!(step.on_bad.is_none(), "{:?}", step.on_bad);
    for name in ["find_pr", "open_pr"] {
        let before = graph.step(name).unwrap();
        assert_eq!(before.next.as_deref(), Some(STEP), "{name}");
    }
    // The walls of `open_pr` come first.
    let open = graph.step("open_pr").unwrap();
    assert_eq!(step.run[..2], open.run[..2]);
}

// ---------------------------------------------------------------------
// The results
// ---------------------------------------------------------------------

#[test]
fn pending_checks_that_become_good_go_into_the_text() {
    let pending = [usual("lint", "pending"), usual("build", "pending")];
    let mut world = World::with(&pending);
    world.checks(600, &[usual("lint", "pass"), usual("build", "pass")]);
    let told = world.asks();
    assert!(told.contains("2 good"), "{told}");
    assert!(told.contains("0 bad"), "{told}");
    // The status shows the first 300 characters of the note.
    assert!(told.chars().count() <= 40, "{told}");
    let time = world.clock();
    assert!((600..LIMIT).contains(&time), "{time}");
    let parts = world.parts();
    assert!(parts.len() >= 2, "{parts:?}");
    assert!(parts[0].contains(SHA), "{}", parts[0]);
    assert!(parts[0].contains(PENDING), "{}", parts[0]);
    assert!(!parts[0].contains("good"), "{}", parts[0]);
    let last = world.last_part();
    assert!(last.contains(SHA), "{last}");
    assert!(!last.contains(PENDING), "{last}");
    shows(&last, "lint", "good");
    shows(&last, "build", "good");
}

#[test]
fn a_bad_check_and_a_skipped_check_go_to_the_question() {
    let mut world = World::with(&[
        usual("lint", "pass"),
        usual("build", "fail"),
        usual("deploy", "skipping"),
        usual("fuzz", "cancel"),
    ]);
    let told = world.asks();
    for word in ["1 good", "2 bad", "1 skipped", "build", "fuzz"] {
        assert!(told.contains(word), "{word}: {told}");
    }
    for word in ["lint", "deploy"] {
        assert!(!told.contains(word), "{word}: {told}");
    }
    let last = world.last_part();
    shows(&last, "lint", "good");
    shows(&last, "build", "bad");
    shows(&last, "deploy", "skipped");
    shows(&last, "fuzz", "bad");
    let skipped = outside(&line(&last, "`deploy`"));
    assert!(!skipped.contains("good"), "{skipped}");
}

/// Each new check is less than 120 seconds after the change before it.
#[test]
fn a_check_that_starts_after_the_first_ones_counts() {
    let (lint, build) = (usual("lint", "pass"), usual("build", "pass"));
    let mut world = World::with(std::slice::from_ref(&lint));
    world.checks(90, &[lint.clone(), build.clone()]);
    let late = usual("late", "pending");
    world.checks(180, &[lint.clone(), build.clone(), late]);
    world.checks(900, &[lint, build, usual("late", "fail")]);
    let told = world.asks();
    assert!(told.contains("2 good"), "{told}");
    assert!(told.contains("1 bad"), "{told}");
    assert!(told.contains("late"), "{told}");
    shows(&world.last_part(), "late", "bad");
}

/// A changed result starts the 120 seconds again, not only a new name.
#[test]
fn a_check_that_starts_after_a_changed_result_counts() {
    let lint = usual("lint", "pass");
    let mut world = World::with(&[usual("lint", "pending")]);
    world.checks(600, std::slice::from_ref(&lint));
    world.checks(660, &[lint.clone(), usual("late", "pending")]);
    world.checks(900, &[lint, usual("late", "fail")]);
    let told = world.asks();
    assert!(told.contains("1 good"), "{told}");
    assert!(told.contains("1 bad"), "{told}");
    shows(&world.last_part(), "late", "bad");
}

/// A changed link also starts the 120 seconds again.
#[test]
fn a_check_that_starts_after_a_changed_link_counts() {
    let lint = usual("lint", "pass");
    let first = check("lint", "pass", &format!("{RUNS}1"));
    let mut world = World::with(&[first]);
    world.checks(90, std::slice::from_ref(&lint));
    world.checks(180, &[lint.clone(), usual("late", "pending")]);
    world.checks(900, &[lint, usual("late", "fail")]);
    let told = world.asks();
    assert!(told.contains("1 good"), "{told}");
    assert!(told.contains("1 bad"), "{told}");
    shows(&world.last_part(), "late", "bad");
}

// ---------------------------------------------------------------------
// No result, a time limit or an error
// ---------------------------------------------------------------------

#[test]
fn with_no_check_the_step_ends_after_the_short_limit() {
    for answer in ["NONE", "[]"] {
        let mut world = World::new();
        world.put("checks-0", answer);
        let told = world.asks();
        assert!(told.contains("none on GitHub"), "{answer}: {told}");
        let last = world.last_part();
        let cause = "GitHub shows no check for this commit.";
        assert!(last.contains(cause), "{answer}: {last}");
        assert!(!last.contains(PENDING), "{answer}: {last}");
        let time = world.clock();
        assert!((FIRST..=FIRST + SLACK).contains(&time), "{answer}: {time}");
    }
}

#[test]
fn a_first_check_before_the_short_limit_counts() {
    let mut world = World::new();
    world.put("checks-0", "NONE");
    world.checks(240, &[usual("lint", "pass")]);
    let told = world.asks();
    assert!(told.contains("1 good"), "{told}");
    shows(&world.last_part(), "lint", "good");
}

/// A result with a name that the step does not know is not a good result.
#[test]
fn the_time_limit_ends_the_step_and_the_text_tells_it() {
    let checks = [
        usual("lint", "pass"),
        usual("build", "pending"),
        usual("other", "strange"),
    ];
    let mut world = World::with(&checks);
    let told = world.asks();
    for word in ["1 good", "0 bad", "2 with no result", "time limit"] {
        assert!(told.contains(word), "{word}: {told}");
    }
    let last = world.last_part();
    let cause = "The time limit of 60 minutes ended.";
    assert!(last.contains(cause), "{last}");
    shows(&last, "lint", "good");
    shows(&last, "build", "no result");
    shows(&last, "other", "no result");
    let time = world.clock();
    assert!((LIMIT..=LIMIT + SLACK).contains(&time), "{time}");
}

#[test]
fn an_error_of_gh_goes_to_the_question() {
    for name in ["checks-0", "view-error"] {
        let mut world = World::with(&[usual("lint", "pass")]);
        world.put(name, "ERROR");
        let told = world.asks();
        assert!(told.contains("error of gh"), "{name}: {told}");
        assert!(!told.contains("good"), "{name}: {told}");
        let last = world.last_part();
        assert!(last.contains("error of gh"), "{name}: {last}");
        assert!(!last.contains("lint"), "{name}: {last}");
        assert!(!last.contains(PENDING), "{name}: {last}");
        let time = world.clock();
        assert!((FIRST..=FIRST + SLACK).contains(&time), "{name}: {time}");
    }
}

#[test]
fn a_short_error_of_gh_does_not_end_the_step() {
    let mut world = World::with(&[usual("lint", "pending")]);
    world.put("checks-600", "ERROR");
    world.checks(720, &[usual("lint", "pass")]);
    let told = world.asks();
    assert!(told.contains("1 good"), "{told}");
    shows(&world.last_part(), "lint", "good");
}

#[test]
fn an_error_of_the_edit_goes_to_the_question() {
    let mut world = World::with(&[usual("lint", "fail")]);
    world.put("refuse-edit", "on");
    let told = world.asks();
    assert!(told.contains("1 bad"), "{told}");
    assert!(told.contains("lint"), "{told}");
    let missing = "The PR text does not show this.";
    assert!(told.contains(missing), "{told}");
}

// ---------------------------------------------------------------------
// A merge `conflict`
// ---------------------------------------------------------------------

/// GitHub starts no checks for such a PR, so a wait has no use.
#[test]
fn a_merge_conflict_with_no_check_ends_the_step_immediately() {
    for answer in ["NONE", "[]"] {
        let mut world = World::new();
        world.put("checks-0", answer);
        world.put("mergeable-0", "CONFLICTING");
        let told = world.asks();
        let last = world.last_part();
        for text in [&told, &last] {
            for word in ["merge `conflict`", "GitHub starts no checks"] {
                assert!(text.contains(word), "{answer}: {word}: {text}");
            }
            for word in ["none on GitHub", "shows no check"] {
                assert!(!text.contains(word), "{answer}: {word}: {text}");
            }
        }
        // The person sees what a yes does, and the status shows the link.
        assert!(told.contains("`take_master`"), "{answer}: {told}");
        assert!(told.chars().count() <= 120, "{answer}: {told}");
        assert!(last.contains(SHA), "{answer}: {last}");
        assert!(!last.contains(PENDING), "{answer}: {last}");
        assert_eq!(world.clock(), 0, "{answer}: the step waited");
    }
}

/// GitHub needs some time to find the `conflict`. The step ends at the first
/// read that shows it.
#[test]
fn a_conflict_after_an_unknown_answer_ends_the_step() {
    let mut world = World::new();
    world.put("checks-0", "NONE");
    world.put("mergeable-0", "UNKNOWN");
    world.put("mergeable-60", "CONFLICTING");
    let told = world.asks();
    assert!(told.contains("merge `conflict`"), "{told}");
    let time = world.clock();
    assert!((60..=90).contains(&time), "{time}");
}

/// Only the answer `CONFLICTING` is a `conflict`. An error of the read
/// changes nothing.
#[test]
fn a_different_answer_about_the_merge_is_no_conflict() {
    for answer in ["MERGEABLE", "UNKNOWN", "", "strange", "ERROR"] {
        let mut world = World::new();
        world.put("checks-0", "NONE");
        world.put("mergeable-0", answer);
        if answer == "ERROR" {
            world.put("mergeable-0", "CONFLICTING");
            world.put("refuse-mergeable", "on");
        }
        let told = world.asks();
        assert!(told.contains("none on GitHub"), "{answer}: {told}");
        assert!(!told.contains("conflict"), "{answer}: {told}");
        let last = world.last_part();
        let cause = "GitHub shows no check for this commit.";
        assert!(last.contains(cause), "{answer}: {last}");
        assert!(!last.contains("conflict"), "{answer}: {last}");
        let time = world.clock();
        assert!((FIRST..=FIRST + SLACK).contains(&time), "{answer}: {time}");
    }
}

/// The step looks for a `conflict` only if GitHub reports no check. An error
/// in the read of the checks does not tell that.
#[test]
fn a_conflict_does_not_hide_a_check_or_an_error() {
    let mut world = World::with(&[usual("lint", "pass")]);
    world.put("mergeable-0", "CONFLICTING");
    let told = world.asks();
    assert!(told.contains("1 good"), "{told}");
    assert!(!told.contains("conflict"), "{told}");
    shows(&world.last_part(), "lint", "good");

    let mut world = World::new();
    world.put("checks-0", "ERROR");
    world.put("mergeable-0", "CONFLICTING");
    let told = world.asks();
    assert!(told.contains("error of gh"), "{told}");
    assert!(!told.contains("conflict"), "{told}");
}

// ---------------------------------------------------------------------
// The commit
// ---------------------------------------------------------------------

/// Checks that the run has no result, because the PR has a different commit.
fn no_result(world: &mut World, when: &str) {
    let told = world.asks();
    assert!(told.contains("different commit"), "{when}: {told}");
    assert!(!told.contains("good"), "{when}: {told}");
    for part in world.parts() {
        assert!(!part.contains("lint"), "{when}: {part}");
        assert!(!part.contains("good"), "{when}: {part}");
    }
    let last = world.last_part();
    assert!(last.contains("different commit"), "{when}: {last}");
}

#[test]
fn a_different_commit_in_the_pr_gives_no_result() {
    let mut world = World::with(&[usual("lint", "pass")]);
    world.put("head-0", OTHER);
    no_result(&mut world, "from the start");
}

/// The `conflict` can be one of the different commit. The commit differs
/// from the start, or it changes in the read of the checks.
#[test]
fn a_conflict_does_not_hide_a_different_commit() {
    for name in ["head-0", "swap-0"] {
        let mut world = World::new();
        world.put("checks-0", "NONE");
        world.put("mergeable-0", "CONFLICTING");
        world.put(name, OTHER);
        no_result(&mut world, name);
        let last = world.last_part();
        assert!(!last.contains("conflict"), "{name}: {last}");
    }
}

/// The commit changes in a read of the checks. The last such read is the one
/// that gives the results, so the step reads the commit again after it.
#[test]
fn a_commit_that_changes_in_a_read_gives_no_result() {
    let mut world = World::with(&[usual("lint", "pass")]);
    world.asks();
    let end = world.clock();
    assert!(end > 0, "the step did not wait for a new check");
    for time in (0..=end).step_by(30) {
        let mut world = World::with(&[usual("lint", "pass")]);
        world.put(&format!("swap-{time}"), OTHER);
        no_result(&mut world, &format!("at {time} of {end}"));
    }
}

#[test]
fn with_no_file_pushed_the_text_has_no_result() {
    let mut world = World::with(&[usual("lint", "pass")]);
    fs::remove_file(world.run.dir.join("pushed")).unwrap();
    let told = world.asks();
    assert!(!told.contains("good"), "{told}");
    for part in world.parts() {
        assert!(!part.contains("lint"), "{part}");
    }
}

#[test]
fn a_second_start_gives_the_part_one_time_with_the_new_commit() {
    let mut world = World::with(&[usual("lint", "fail")]);
    world.asks();
    let first = world.parts().len();
    // A new cycle of the run pushed a new commit.
    world.pushed(OTHER);
    world.put("head-0", OTHER);
    let time = world.clock();
    world.put(&format!("head-{time}"), OTHER);
    world.checks(time, &[usual("lint", "pending")]);
    world.checks(time + 300, &[usual("lint", "pass")]);
    let told = world.asks();
    assert!(told.contains("0 bad"), "{told}");
    let parts = world.parts();
    assert!(parts.len() > first, "{parts:?}");
    assert!(parts[first].contains(PENDING), "{}", parts[first]);
    for part in &parts[first..] {
        assert!(part.contains(OTHER), "{part}");
        assert!(!part.contains(SHA), "{part}");
        assert!(!outside(part).contains("bad"), "{part}");
    }
    shows(&world.last_part(), "lint", "good");
}

// ---------------------------------------------------------------------
// The safety
// ---------------------------------------------------------------------

/// Each name has the word `evil`. That word must be only between backticks.
/// So GitHub makes no heading and no link from the name.
#[test]
fn a_name_of_a_check_stays_one_text_in_one_line() {
    let names = [
        "evil\n## Heading",
        "evil\r\n\r\n# Heading",
        "evil\u{2028}## Heading\u{85}x",
        "[evil](https://evil.example)",
        "` [evil](https://evil.example) `",
        "``` evil",
        "<!-- evil",
        "@evil #1 https://evil.example",
        "evil $(touch PWNED) `touch PWNED` ; touch PWNED",
        "evil' \"; touch PWNED; \\",
        "%s%n evil \\n \\c",
    ];
    for name in names {
        let link = format!("{RUNS}1");
        let bad = check(name, "fail", &link);
        let mut world = World::with(&[bad, usual("lint", "pass")]);
        let told = world.asks();
        assert!(told.contains("evil"), "{name:?}: {told}");
        assert!(told.contains("1 bad"), "{name:?}: {told}");
        let last = world.last_part();
        let found = line(&last, "evil");
        assert!(found.contains(&link), "{name:?}: {found}");
        assert!(!outside(&found).contains("evil"), "{name:?}: {found}");
        assert_eq!(found.matches('`').count() % 2, 0, "{name:?}: {found}");
        let odd = |c: char| c.is_control() || c == '\u{2028}';
        assert!(!found.contains(odd), "{name:?}: {found:?}");
        let marks = last.lines().filter(|l| l.trim_start().starts_with('#'));
        assert_eq!(marks.count(), 1, "{name:?}: {last}");
        shows(&last, "lint", "good");
        for dir in ["project", "bin", "data"] {
            let path = world.base.join(dir).join("PWNED");
            assert!(!path.exists(), "{name:?} started a command");
        }
        assert!(!root().join("PWNED").exists(), "{name:?}");
    }
}

/// Such a character can show a name in a different sequence. U+2029 starts a
/// new paragraph. Each one becomes a space.
#[test]
fn a_character_that_changes_the_direction_becomes_a_space() {
    let some = "\u{61c}\u{200e}\u{200f}\u{202a}\u{202b}\u{202c}\u{202d}";
    let more = "\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}\u{2029}";
    let signs: Vec<char> = some.chars().chain(more.chars()).collect();
    let mut checks = Vec::new();
    for (i, sign) in signs.iter().enumerate() {
        let name = format!("evil{i}{sign}x");
        checks.push(check(&name, "fail", &format!("{RUNS}{i}")));
    }
    let mut world = World::with(&checks);
    let told = world.asks();
    assert!(told.contains("13 bad"), "{told:?}");
    let last = world.last_part();
    for (i, sign) in signs.iter().enumerate() {
        let clean = format!("evil{i} x");
        assert!(told.contains(&clean), "{sign:?}: {told:?}");
        assert!(last.contains(&format!("`{clean}`")), "{sign:?}: {last:?}");
        assert!(!told.contains(*sign), "{sign:?}: {told:?}");
        assert!(!last.contains(*sign), "{sign:?}: {last:?}");
    }
}

#[test]
fn a_long_name_gets_a_cut_at_100_characters() {
    let mut world = World::with(&[usual("lint", "pass")]);
    let name = "é".repeat(300);
    let long = check(&name, "fail", &format!("{RUNS}1"));
    world.checks(0, &[long, usual("lint", "pass")]);
    let told = world.asks();
    assert_eq!(told.matches('é').count(), 100, "{told}");
    let last = world.last_part();
    assert_eq!(last.matches('é').count(), 100, "{last}");
}

/// Gives each first name to the step as the name of a bad check. The note
/// and the PR text must show the second name.
fn names_become(names: &[(&str, &str)]) {
    let mut checks = Vec::new();
    for (i, (name, _)) in names.iter().enumerate() {
        checks.push(check(name, "fail", &format!("{RUNS}{i}")));
    }
    let mut world = World::with(&checks);
    let told = world.asks();
    let last = world.last_part();
    for (name, want) in names {
        for text in [&told, &last] {
            assert!(text.contains(&format!("`{want}`")), "{want}: {text}");
            assert!(name == want || !text.contains(*name), "{name}: {text}");
        }
    }
}

/// A merge can copy the PR text into its commit message. There, backticks do
/// not stop a word that closes an issue or stops the GitHub checks. The last
/// name has no such word, so it stays as it is.
#[test]
fn a_name_of_a_check_starts_nothing_in_a_commit_message() {
    names_become(&[
        ("closes #5", "closes # 5"),
        ("Fixes o/r#5", "Fixes o/r# 5"),
        ("resolves GH-5", "resolves GH- 5"),
        ("closes gh-6", "closes gh- 6"),
        ("fixes https://x.io/i/5", "fixes https: //x.io/i/5"),
        ("lint [skip ci]", "lint (skip ci)"),
        ("[CI SKIP] lint", "(CI SKIP) lint"),
        ("tell @octocat", "tell @ octocat"),
        ("build (mac-14.1) / a: b_c", "build (mac-14.1) / a: b_c"),
    ]);
}

/// GitHub reads `GH-` as an issue only before a number. A letter or a digit
/// before it makes it a part of a word.
#[test]
fn a_name_gets_a_space_after_gh_only_where_it_is_an_issue() {
    names_become(&[
        ("high-load", "high-load"),
        ("High-5", "High-5"),
        ("deploy gh-pages", "deploy gh-pages"),
        ("GH-5", "GH- 5"),
        ("(gh-6)", "(gh- 6)"),
        ("[Gh-7]", "(Gh- 7)"),
        ("a/GH-8", "a/GH- 8"),
        ("b_GH-9", "b_GH- 9"),
        ("c-GH-10", "c-GH- 10"),
        ("closes:GH-11", "closes:GH- 11"),
        ("#GH-12", "# GH- 12"),
        ("d\u{7}GH-13", "d GH- 13"),
        ("GH-14 high-15 gh-16", "GH- 14 high-15 gh- 16"),
    ]);
}

/// The spaces that the step adds count for the 100 characters.
#[test]
fn a_name_with_added_spaces_has_100_characters_at_the_maximum() {
    let name = "#".repeat(300);
    let long = check(&name, "fail", &format!("{RUNS}1"));
    let mut world = World::with(&[long]);
    let told = world.asks();
    let want = format!("`{}`", "# ".repeat(50));
    assert!(told.contains(&want), "{told}");
    let last = world.last_part();
    assert!(last.contains(&want), "{last}");
}

#[test]
fn a_link_that_is_not_plain_https_does_not_go_into_the_text() {
    let links = [
        "",
        "http://a.example/x",
        "javascript:alert('a.example')",
        " https://a.example/x",
        "x https://a.example/x",
        "https://a.example/a b",
        "https://a.example/a\tb",
        "https://a.example/a\n## Heading",
        "https://a.example/\u{7f}",
        "https://a.example/>[evil](https://a.example)",
        "https://a.example/`x",
    ];
    for link in links {
        let odd = check("odd", "pass", link);
        let mut world = World::with(&[odd, usual("lint", "pass")]);
        let told = world.asks();
        assert!(told.contains("2 good"), "{link:?}: {told}");
        let last = world.last_part();
        assert!(!last.contains("a.example"), "{link:?}: {last}");
        assert!(!last.contains("Heading"), "{link:?}: {last}");
        let found = line(&last, "`odd`");
        assert!(outside(&found).contains("good"), "{link:?}: {found}");
        shows(&last, "lint", "good");
    }
}

#[test]
fn the_step_only_reads_and_changes_the_text() {
    let mut world = World::with(&[usual("lint", "pass")]);
    world.asks();
    let calls = world.data("calls");
    for call in calls.lines() {
        if call.starts_with("pr list --state merged") {
            continue;
        }
        let words: Vec<&str> = call.split(' ').take(3).collect();
        let known = ["view", "checks", "edit"];
        assert_eq!(words[0], "pr", "{call}");
        assert!(known.contains(&words[1]), "{call}");
        assert_eq!(words[2], "codeumbrella/run-1", "{call}");
    }
}

/// The run stops at this step, and `gh` gets no text.
#[test]
fn a_refused_paper_gives_no_text_to_github() {
    for name in ["link", "heading", "comment"] {
        let mut world = World::with(&[usual("lint", "pass")]);
        let body = world.paper("body.md");
        if name == "link" {
            let key = world.base.join("key");
            fs::write(&key, "SECRET\n").unwrap();
            fs::remove_file(&body).unwrap();
            symlink(&key, &body).unwrap();
        } else if name == "heading" {
            fs::write(&body, "Text.\n\n## For the person\n").unwrap();
        } else {
            fs::write(&body, "Text.\n\n<!-- a comment\n").unwrap();
        }
        world.go();
        let state = &world.run.state;
        assert_eq!(state.status, Status::Stopped, "{name}: {}", state.note);
        assert_eq!(state.at.as_deref(), Some(STEP), "{name}: {}", state.note);
        assert_eq!(world.data("text-1"), "", "{name}");
    }
}
