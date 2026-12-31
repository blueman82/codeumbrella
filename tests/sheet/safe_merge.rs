//! Tests of three small gaps after the safe merge. `size_check` writes the
//! result of the compare of the approved tests for the checker. `merge` looks
//! at the new base before it waits for the checks. The list of the merged PRs
//! starts with the PR that changed last. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::approved_tests::{World, git};
use crate::common;
use crate::merge_checks::{base, merged, ready, stopped, waits};
use crate::merge_head::Flow;

use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The approved file that names each test.
const MAIN: &str = "tests/main.rs";

/// The approved text of that file. Master has the same text at the start.
const BASE: &str = "mod a;\nmod m;\nmod z;\n";

/// That text with the line that a different run added on master.
const WITH_FAR: &str = "mod a;\nmod far;\nmod m;\nmod z;\n";

/// The full name of the default branch on the server.
const MASTER: &str = "refs/heads/master";

// ---------------------------------------------------------------------
// The compare of the approved tests
// ---------------------------------------------------------------------

/// A run after a yes for `tests/main.rs` and `tests/x.rs`.
struct Approved {
    world: World,
    graph: Graph,
}

impl Approved {
    fn new() -> Self {
        let made = Self {
            world: World::new(),
            graph: common::default_sheet(),
        };
        let paper = made.run().join("papers/tests/tests");
        fs::create_dir_all(&paper).unwrap();
        fs::write(paper.join("main.rs"), BASE).unwrap();
        fs::write(paper.join("x.rs"), "one\n").unwrap();
        made.good("mark");
        made.good("copy_tests");
        made
    }

    /// As `new`, and then the run gets a line of master in the approved file.
    fn with_line_of_master() -> Self {
        let made = Self::new();
        let other = made.world.base.join("other");
        let from = made.world.base.join("server.git");
        let from = from.display().to_string();
        let to = other.display().to_string();
        git(&made.project(), &["clone", "--quiet", &from, &to]);
        commit(&other, MAIN, WITH_FAR);
        git(&other, &["push", "--quiet", "origin", "HEAD:master"]);
        made.good("take_master");
        let text = fs::read_to_string(made.work().join(MAIN));
        assert_eq!(text.unwrap(), WITH_FAR);
        made
    }

    fn project(&self) -> PathBuf {
        self.world.base.join("project")
    }

    fn run(&self) -> PathBuf {
        self.project().join(".codeumbrella/runs/run-1")
    }

    fn work(&self) -> PathBuf {
        self.run().join("work")
    }

    /// Runs the commands of a step as the supervisor does. Gives the output,
    /// or the error text.
    fn step(&self, name: &str) -> Result<String, String> {
        let mut said = String::new();
        for words in &self.graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", "run-1"));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(self.project());
            command.env("GIT_CONFIG_GLOBAL", "/dev/null");
            command.env("GIT_CONFIG_SYSTEM", "/dev/null");
            let out = command.output().unwrap();
            said.push_str(&String::from_utf8_lossy(&out.stdout));
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                return Err(format!("{name}: {error}"));
            }
        }
        Ok(said)
    }

    /// Runs a step that must be good. Gives its output.
    fn good(&self, name: &str) -> String {
        self.step(name).unwrap_or_else(|error| panic!("{error}"))
    }

    /// The path of the record that `size_check` writes.
    fn record(&self) -> PathBuf {
        self.run().join("compared-tests")
    }

    /// Runs `size_check`, which must be good. Its record must have the commit
    /// of the run branch and then this line.
    fn compares(&self, line: &str, kind: &str) {
        self.good("size_check");
        let head = git(&self.work(), &["rev-parse", "HEAD"]);
        let text = fs::read_to_string(self.record());
        let text = text.unwrap_or_else(|e| panic!("{kind}: no record: {e}"));
        assert_eq!(text, format!("commit {head}\n{line}\n"), "{kind}");
    }
}

/// Writes a file in a git folder and commits each change there.
fn commit(dir: &Path, rel: &str, text: &str) {
    fs::write(dir.join(rel), text).unwrap();
    commit_all(dir);
}

/// Commits each change of a git folder.
fn commit_all(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "--quiet", "-m", "a change"]);
}

/// The example of the task: a different run merged first, and it added its
/// line to an approved file.
#[test]
fn a_line_of_master_in_an_approved_test_is_good_for_the_checker() {
    let run = Approved::with_line_of_master();
    run.compares("good", "a line of master");
}

#[test]
fn the_line_of_a_lesson_test_is_good_for_the_checker() {
    let run = Approved::new();
    let paper = run.run().join("papers/lessons");
    fs::create_dir_all(&paper).unwrap();
    fs::write(paper.join("tests.txt"), "tests/lesson_b.rs\n").unwrap();
    let lesson = run.work().join("tests/lesson_b.rs");
    fs::write(lesson, "fn b() {}\n").unwrap();
    let text = BASE.replace("mod m;", "mod lesson_b;\nmod m;");
    commit(&run.work(), MAIN, &text);
    run.compares("good", "the line of a lesson test");
}

/// Each change also keeps the good line of master. The step stays good,
/// because the checker reports the fault together with its other faults.
#[test]
fn each_other_change_of_an_approved_test_is_a_fault_for_the_checker() {
    let run = Approved::with_line_of_master();
    let work = run.work();
    let one = "changed approved tests: tests/main.rs";
    let changes = [
        ("a changed line", WITH_FAR.replace("mod z;", "mod y;")),
        ("a removed line", WITH_FAR.replace("mod m;\n", "")),
        ("a builder line", format!("{WITH_FAR}mod builder;\n")),
        ("one line twice", format!("{WITH_FAR}mod far;\n")),
    ];
    for (kind, text) in changes {
        commit(&work, MAIN, &text);
        run.compares(one, kind);
    }
    fs::remove_file(work.join(MAIN)).unwrap();
    commit_all(&work);
    run.compares(one, "no file");
    commit(&work, "tests/x.rs", "two\n");
    run.compares(&format!("{one}, tests/x.rs"), "two files");
    // The builder puts the approved lines back and keeps the line of master.
    commit(&work, "tests/x.rs", "one\n");
    commit(&work, MAIN, WITH_FAR);
    run.compares("good", "after the repair");
}

/// A run from an earlier version can have no list. Then the checker compares
/// the tests, and it must not see a record of before.
#[test]
fn with_no_list_of_the_approved_tests_there_is_no_record() {
    let run = Approved::new();
    fs::write(run.record(), "commit 1\ngood\n").unwrap();
    fs::remove_file(run.run().join("approved-tests")).unwrap();
    let said = run.good("size_check");
    assert!(!run.record().exists(), "a record of before");
    assert!(!said.contains("compared-tests"), "{said}");
}

/// The step cannot make its temporary folder.
#[test]
fn an_error_of_the_compare_gives_no_record_and_one_line() {
    let run = Approved::new();
    fs::write(run.record(), "commit 1\ngood\n").unwrap();
    let folder = run.run().join("approved-text");
    fs::remove_dir_all(&folder).unwrap();
    fs::write(&folder, "").unwrap();
    let said = run.good("size_check");
    assert!(!run.record().exists(), "a record after an error");
    let want = "compared-tests: no result, so the checker compares the tests.";
    assert!(said.lines().any(|l| l == want), "{said}");
}

#[test]
fn a_record_that_the_step_cannot_write_gives_a_bad_result() {
    let run = Approved::new();
    fs::create_dir(run.record()).unwrap();
    let error = run.step("size_check").expect_err("a good step");
    assert!(error.contains("compared-tests"), "{error}");
}

/// A command of a worker. Each start of it makes a file next to it.
const SPY: &str = r#"#!/bin/sh
: > "$0-ran"
"#;

/// The step runs with no sandbox, and a worker can write `.git` of the work
/// copy.
#[test]
fn the_git_settings_of_a_worker_do_not_change_the_compare() {
    let run = Approved::with_line_of_master();
    let work = run.work();
    let tools = run.world.base.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let ran = tools.join("spy-ran");
    let spy = common::put_tool(&tools, "spy", SPY);
    let spy = spy.display().to_string();
    fs::create_dir_all(work.join(".git/info")).unwrap();
    let rules = work.join(".git/info/attributes");
    fs::write(rules, "*.rs diff=x\n").unwrap();
    let good = git(&work, &["rev-parse", "HEAD:tests/main.rs"]);
    commit(&work, MAIN, &format!("{WITH_FAR}mod builder;\n"));
    let bad = git(&work, &["rev-parse", "HEAD:tests/main.rs"]);
    // Git then reads the good text for the object of the bad text.
    git(&work, &["replace", &bad, &good]);
    for key in ["core.fsmonitor", "diff.external", "diff.x.textconv"] {
        git(&work, &["config", key, &spy]);
    }
    run.good("size_check");
    assert!(!ran.exists(), "the step ran a command of the worker");
    let text = fs::read_to_string(run.record()).unwrap();
    let last = text.lines().last();
    assert_eq!(last, Some("changed approved tests: tests/main.rs"));
}

// ---------------------------------------------------------------------
// The new base before the wait
// ---------------------------------------------------------------------

/// A list with one check, as `gh pr checks` gives it.
fn one_check(name: &str, bucket: &str, workflow: &str) -> Value {
    let link = "https://github.com/o/r/actions/runs/1";
    json!({"name": name, "bucket": bucket, "link": link, "workflow": workflow})
}

/// Writes a JSON list as a file of the simulated `gh`.
fn put(flow: &Flow, name: &str, rows: &[Value]) {
    flow.put(name, &serde_json::to_string(rows).unwrap());
}

/// A different run merges after a good `same_master`. The check gets its good
/// result after 900 seconds, and `merge` waits only 600 seconds for it.
#[test]
fn a_new_base_comes_before_the_wait_for_the_checks() {
    for bucket in ["pending", "fail"] {
        let mut flow = ready();
        let old = git(&flow.server, &["rev-parse", MASTER]);
        let new = flow.new_master("newer.txt", "x\n");
        git(&flow.server, &["update-ref", MASTER, &old]);
        flow.put("master-at-view", &new);
        put(&flow, "now-checks", &[one_check("build", bucket, "")]);
        put(&flow, "later-checks", &[one_check("build", "pass", "")]);
        flow.put("later-at", "900");
        flow.yes();
        let steps = flow.after_yes();
        let want = [
            ("same_master", true),
            ("merge", false),
            ("same_master", false),
            ("join_master", true),
        ];
        let want = want.map(|(name, ok)| (name.to_owned(), ok));
        assert!(steps.starts_with(&want), "{bucket}: {steps:?}");
        if bucket == "pending" {
            merged(&flow);
        } else {
            // The bad check gives a new question, and nothing merges.
            waits(&flow);
            assert_eq!(flow.merge_calls(), 0);
        }
    }
}

// ---------------------------------------------------------------------
// The list of the merged PRs
// ---------------------------------------------------------------------

/// A simulated `gh` in front of the one of `ready`, which is `gh-before`. It
/// gives the merged PRs of the file `prs`. As GitHub does, it starts with the
/// newest PR. With `sort:updated-desc`, it starts with the last change.
const GH: &str = r#"#!/bin/sh
case "$*" in
  "pr list "*statusCheckRollup*) ;;
  *) exec "$0-before" "$@" ;;
esac
case "$*" in
  *"--state merged"*"--base master"*) ;;
  *) echo "unknown list: $*" >&2; exit 1 ;;
esac
order=.createdAt
limit=30
while [ $# -gt 0 ]; do
  case $1 in
    --search | -S)
      case $2 in *sort:updated-desc*) order=.updatedAt ;; esac
      shift
      ;;
    --limit | -L) limit=$2; shift ;;
  esac
  shift
done
jq -c "sort_by($order) | reverse | .[:$limit]" "$CU_DATA/prs"
"#;

/// A merged PR with these days of December and these checks of `ci`.
fn pr(opened: u32, joined: u32, last: u32, names: &[&str]) -> Value {
    let day = |n: u32| format!("2026-12-{n:02}T08:00:00Z");
    let row = |name: &&str| json!({"name": name, "workflowName": "ci"});
    let rows: Vec<Value> = names.iter().map(row).collect();
    json!({"createdAt": day(opened), "mergedAt": day(joined),
           "updatedAt": day(last), "statusCheckRollup": rows})
}

/// The PR from day 1 merged last, and it added the check `fresh`. Five newer
/// PRs merged before it. One of them got a comment after all merges.
#[test]
fn an_early_pr_that_merged_last_gives_the_checks_of_the_project() {
    let mut flow = ready();
    let bin = base(&flow).join("bin");
    for (from, to) in [("gh", "gh-before"), ("gh-flow", "gh-before-flow")] {
        let text = fs::read_to_string(bin.join(from)).unwrap();
        flow.tool(to, &text);
    }
    flow.tool("gh", GH);
    let prs = [
        pr(1, 20, 20, &["lint", "fresh"]),
        pr(2, 10, 21, &["lint"]),
        pr(3, 11, 11, &["lint"]),
        pr(4, 12, 12, &["lint"]),
        pr(5, 13, 13, &["lint"]),
        pr(6, 14, 14, &["lint"]),
    ];
    put(&flow, "prs", &prs);
    let good = |name| one_check(name, "pass", "ci");
    let build = one_check("build", "pass", "");
    let mut rows = vec![build, good("lint")];
    put(&flow, "now-checks", &rows);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("fresh"), "{error}");
    assert!(!error.contains("lint"), "{error}");
    rows.push(good("fresh"));
    put(&flow, "now-checks", &rows);
    flow.go();
    merged(&flow);
}
