//! Tests of the GitHub checks before the merge. A bad check, an old result
//! or a check that did not come stops the step `merge`. The clock, `sleep`
//! and `gh` are simulated, so no test waits. The helper `Flow` is in
//! `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::approved_tests::git;
use crate::merge_head::Flow;

use codeumbrella::engine::Status;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// The time limit for the checks before the merge, in seconds.
const LIMIT: u64 = 600;

/// The time around the limit in which the step must stop.
const SLACK: u64 = 90;

/// The branch of the run on the server.
const HEADS: &str = "refs/heads/codeumbrella/run-1";

/// A simulated `gh` in front of the one of `Flow`, which is `gh-flow`. Its
/// files are in the folder `CU_DATA`:
///
/// - `now-checks` is the answer of `pr checks`: a JSON list, `NONE` or
///   `ERROR`. With no such file, `gh-flow` gives the answer.
/// - `later-checks` is that answer from the time `later-at` on.
/// - `old-prs` is the list of the merged PRs, or `ERROR`.
/// - `last-prs` is the list for `merged:>=`, if it is there.
/// - `master-at-view` and `master-at-checks` move master in the next read of
///   the PR or of the checks. `run-at-checks` moves the run branch.
/// - `cut-net` stops each fetch of git from the next read of the PR on.
/// - `lock-text` gets the text of the lock at the merge.
/// - `unlocked` gets a line for each read with no lock after the merge.
const GH: &str = r#"#!/bin/sh
d=$CU_DATA
l=$CU_PROJECT/.codeumbrella/merge.lock
get() { if [ -f "$d/$1" ]; then cat "$d/$1"; else echo "$2"; fi; }
move() {
  [ -f "$d/$1" ] || return 0
  git --git-dir="$CU_SERVER" update-ref "$2" "$(cat "$d/$1")"
  rm "$d/$1"
}
case "$1 $2" in
  "pr view")
    move master-at-view refs/heads/master
    if [ -f "$d/cut-net" ]; then mv "$d/cut-net" "$d/no-fetch"; fi
    if [ -f "$d/asked" ] && [ ! -f "$l" ]; then echo x >> "$d/unlocked"; fi
    ;;
  "pr checks")
    move master-at-checks refs/heads/master
    move run-at-checks refs/heads/codeumbrella/run-1
    ;;
  "pr merge") if [ -f "$l" ]; then cat "$l" > "$d/lock-text"; fi ;;
esac
file=
case "$*" in
  "pr checks "*)
    file=now-checks
    [ "$(get clock 0)" -lt "$(get later-at 999999)" ] || file=later-checks
    [ -f "$d/$file" ] || file=
    ;;
  "pr list "*"merged:>="*statusCheckRollup*)
    file=last-prs
    [ -f "$d/$file" ] || file=old-prs
    ;;
  "pr list "*statusCheckRollup*) file=old-prs ;;
esac
[ -n "$file" ] || exec "$0-flow" "$@"
printf '%s\n' "$*" >> "$d/calls"
expr=.
limit=30
while [ $# -gt 0 ]; do
  case $1 in
    --jq | -q) expr=$2; shift ;;
    --jq=*) expr=${1#--jq=} ;;
    --limit | -L) limit=$2; shift ;;
    --limit=*) limit=${1#--limit=} ;;
  esac
  shift
done
answer=$(get "$file" "[]")
case $answer in
  ERROR) echo "HTTP 502: Bad Gateway" >&2; exit 1 ;;
  NONE) echo "no checks reported on the 'codeumbrella/run-1' branch" >&2; exit 1 ;;
esac
printf '%s\n' "$answer" | jq -c ".[:$limit]" | jq -rc "$expr" || exit 1
case $answer in
  *'"bucket":"fail"'* | *'"bucket":"cancel"'*) exit 1 ;;
  *'"bucket":"pending"'*) exit 8 ;;
esac
"#;

/// A `git` that gives an error for each fetch while `no-fetch` is there.
const GIT: &str = r#"#!/bin/sh
case " $* " in
  *" fetch "*) if [ -f "$CU_DATA/no-fetch" ]; then echo "no network" >&2; exit 128; fi ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// The folder that has the project, the server and the tools of a `Flow`.
pub fn base(flow: &Flow) -> PathBuf {
    let home = flow.home();
    home.ancestors().nth(2).unwrap().to_path_buf()
}

/// The lock of the merge.
pub fn lock(flow: &Flow) -> PathBuf {
    flow.home().join("merge.lock")
}

/// The text of the lock, if it is there.
pub fn lock_text(flow: &Flow) -> Option<String> {
    fs::read_to_string(lock(flow)).ok()
}

/// The seconds of the simulated clock.
pub fn clock(flow: &Flow) -> u64 {
    flow.data("clock").trim().parse().unwrap_or(0)
}

/// A run at the PR question, with the tools of this file. The run saw one
/// good check with the name `build` and no workflow.
pub fn ready() -> Flow {
    let flow = Flow::at_approval();
    let path = base(&flow).join("bin/gh");
    let text = fs::read_to_string(path).unwrap();
    flow.tool("gh-flow", &text);
    flow.tool("gh", GH);
    flow.tool("git", GIT);
    flow
}

/// Checks that the run waits at the PR question.
pub fn waits(flow: &Flow) {
    let state = &flow.run.state;
    assert_eq!(state.status, Status::Waiting, "{}", state.note);
    assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
}

/// Checks a run that ended with one merge of the pushed commit.
pub fn merged(flow: &Flow) {
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
    assert_eq!(flow.merge_calls(), 1);
    assert_eq!(lock_text(flow), None);
}

/// Checks a stop at `merge` before a merge. Gives the error text.
pub fn stopped(flow: &Flow) -> String {
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    assert_eq!(flow.merge_calls(), 0, "{error}");
    flow.wrote_nothing();
    error
}

/// As `stopped`, and the step kept no lock.
fn no_merge(flow: &Flow) -> String {
    let error = stopped(flow);
    assert_eq!(lock_text(flow), None, "{error}");
    error
}

/// Checks that the step waited up to its limit.
fn at_the_limit(flow: &Flow) {
    let good = LIMIT - SLACK..=LIMIT + SLACK;
    assert!(good.contains(&clock(flow)), "{}", clock(flow));
}

/// One check as `gh pr checks` gives it.
fn check(name: &str, bucket: &str, workflow: &str) -> Value {
    let link = "https://github.com/o/r/actions/runs/1";
    json!({"name": name, "bucket": bucket, "link": link, "workflow": workflow})
}

/// The check that the run saw before the PR question.
fn build() -> Value {
    check("build", "pass", "")
}

/// A good check of the workflow `ci`.
fn good(name: &str) -> Value {
    check(name, "pass", "ci")
}

/// Writes a list as a file of the simulated `gh`.
fn list(flow: &Flow, name: &str, rows: &[Value]) {
    flow.put(name, &serde_json::to_string(rows).unwrap());
}

/// A good check of the workflow `ci`, as a merged PR gives it.
fn row(name: &str) -> Value {
    json!({"__typename": "CheckRun", "name": name, "workflowName": "ci",
           "status": "COMPLETED", "conclusion": "SUCCESS"})
}

/// A merged PR of this day of December with these checks of `ci`.
fn old(day: u32, names: &[&str]) -> Value {
    let rows: Vec<Value> = names.iter().map(|n| row(n)).collect();
    let time = format!("2026-12-{day:02}T08:00:00Z");
    json!({"mergedAt": time, "statusCheckRollup": rows})
}

// ---------------------------------------------------------------------
// The results of the checks
// ---------------------------------------------------------------------

#[test]
fn a_bad_check_stops_the_merge_immediately() {
    for bucket in ["fail", "cancel"] {
        let mut flow = ready();
        let rows = [build(), check("lint", bucket, "ci")];
        list(&flow, "now-checks", &rows);
        flow.yes();
        let error = no_merge(&flow);
        assert!(error.contains("lint"), "{bucket}: {error}");
        assert!(!error.contains("build"), "{bucket}: {error}");
        assert_eq!(clock(&flow), 0, "{bucket}");
        // GitHub gives a good result for the check, so the next try merges.
        list(&flow, "now-checks", &[build(), good("lint")]);
        flow.go();
        merged(&flow);
    }
}

#[test]
fn a_bad_check_counts_also_while_a_different_one_has_no_result() {
    let mut flow = ready();
    let slow = check("slow", "pending", "ci");
    let bad = check("lint", "fail", "ci");
    list(&flow, "now-checks", &[slow, bad, build()]);
    flow.yes();
    assert!(no_merge(&flow).contains("lint"), "{}", flow.error());
    assert_eq!(clock(&flow), 0);
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_skipped_check_is_no_bad_check() {
    let mut flow = ready();
    let skipped = check("deploy", "skipping", "ci");
    list(&flow, "now-checks", &[build(), skipped]);
    flow.yes();
    merged(&flow);
    assert_eq!(clock(&flow), 0);
}

#[test]
fn the_merge_waits_for_a_check_with_no_result() {
    let mut flow = ready();
    let slow = check("lint", "pending", "ci");
    list(&flow, "now-checks", &[build(), slow]);
    list(&flow, "later-checks", &[build(), good("lint")]);
    flow.put("later-at", "300");
    flow.yes();
    merged(&flow);
    assert!(clock(&flow) >= 300, "{}", clock(&flow));
}

#[test]
fn a_check_with_no_result_at_the_limit_stops_the_merge() {
    for bucket in ["pending", "unknown"] {
        let mut flow = ready();
        let slow = check("lint", bucket, "ci");
        list(&flow, "now-checks", &[build(), slow]);
        flow.yes();
        let error = no_merge(&flow);
        assert!(error.contains("lint"), "{bucket}: {error}");
        at_the_limit(&flow);
    }
}

// ---------------------------------------------------------------------
// A check that did not come
// ---------------------------------------------------------------------

/// The first commit had the check `build`. A different person then made a
/// commit, and GitHub gives no check for the new commit. The PR question did
/// not show this, because `gh` gave an error at that time.
#[test]
fn a_result_for_an_earlier_commit_does_not_count() {
    let mut flow = ready();
    let first = flow.pushed();
    let other = flow.stranger("stranger.txt", "x\n");
    let server = base(&flow).join("server.git");
    git(&server, &["update-ref", HEADS, &other]);
    flow.put("now-checks", "ERROR");
    flow.yes();
    waits(&flow);
    assert_ne!(flow.pushed(), first);
    flow.remove("clock");
    flow.put("now-checks", "NONE");
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("build"), "{error}");
    assert!(error.contains(&first), "{error}");
    at_the_limit(&flow);
    list(&flow, "now-checks", &[build()]);
    flow.go();
    merged(&flow);
}

#[test]
fn a_check_of_the_project_that_did_not_come_stops_the_merge() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("lint"), "{error}");
    at_the_limit(&flow);
    list(&flow, "now-checks", &[build(), good("lint")]);
    flow.go();
    merged(&flow);
}

#[test]
fn the_merge_waits_for_a_check_that_comes_late() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    list(&flow, "later-checks", &[build(), good("lint")]);
    flow.put("later-at", "300");
    flow.yes();
    merged(&flow);
    assert!(clock(&flow) >= 300, "{}", clock(&flow));
}

/// Two workflows can have a check with the same name.
#[test]
fn a_check_with_the_same_name_of_a_different_workflow_does_not_count() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    let other = check("lint", "pass", "night");
    list(&flow, "now-checks", &[build(), other]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("lint"), "{error}");
}

/// A result from a different service has a context and no workflow.
#[test]
fn a_status_of_a_different_service_is_a_check_too() {
    let mut flow = ready();
    let kind = "StatusContext";
    let status = json!({"__typename": kind, "context": "ext/ci"});
    let time = "2026-12-01T08:00:00Z";
    let pr = json!({"mergedAt": time, "statusCheckRollup": [status]});
    list(&flow, "old-prs", &[pr]);
    list(&flow, "now-checks", &[build()]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("ext/ci"), "{error}");
    let there = check("ext/ci", "pass", "");
    list(&flow, "now-checks", &[build(), there]);
    flow.go();
    merged(&flow);
}

/// The first list has a merged PR, so the list for its merge time or later
/// cannot be empty.
#[test]
fn an_empty_last_list_is_an_error_of_gh() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "last-prs", &[]);
    list(&flow, "now-checks", &[build(), good("lint")]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("error of gh"), "{error}");
    flow.remove("last-prs");
    flow.go();
    merged(&flow);
}

/// The project added `fresh` with its newest merge, and removed `gone`
/// before that. The list of `gh` is not in the sequence of the merges.
#[test]
fn a_new_check_of_the_project_counts_and_a_removed_check_does_not() {
    let prs = [
        old(4, &["lint"]),
        old(3, &["lint", "gone"]),
        old(5, &["lint", "fresh"]),
    ];
    let mut flow = ready();
    list(&flow, "old-prs", &prs);
    let rows = [build(), good("lint"), good("fresh")];
    list(&flow, "now-checks", &rows);
    flow.yes();
    merged(&flow);
    assert_eq!(clock(&flow), 0);
    let mut flow = ready();
    list(&flow, "old-prs", &prs);
    list(&flow, "now-checks", &rows[..2]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("fresh"), "{error}");
    assert!(!error.contains("gone"), "{error}");
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_project_with_no_github_check_merges_with_no_wait() {
    let mut flow = ready();
    // The run saw no check before the question.
    fs::remove_file(flow.run.dir.join("github-checks")).ok();
    flow.put("now-checks", "NONE");
    list(&flow, "old-prs", &[old(1, &[])]);
    flow.yes();
    merged(&flow);
    assert_eq!(clock(&flow), 0);
}

// ---------------------------------------------------------------------
// A missing check that the PR question shows
// ---------------------------------------------------------------------

/// Does `show_github_checks` again, up to the PR question. Gives the line of
/// the note about the checks.
fn asks_again(flow: &mut Flow) -> String {
    flow.run.state.at = Some("show_github_checks".to_owned());
    flow.go();
    waits(flow);
    flow.remove("clock");
    let last = flow.run.state.last.clone().unwrap().summary;
    last.lines().next().unwrap().to_owned()
}

/// The PR gives the check `lint` the new name `style`.
#[test]
fn a_yes_is_for_a_missing_check_that_the_question_shows() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build(), good("style")]);
    let told = asks_again(&mut flow);
    assert!(told.contains("Missing: `lint`"), "{told}");
    assert!(told.contains("2 good"), "{told}");
    let text = fs::read_to_string(flow.run.dir.join("pr-text.md")).unwrap();
    assert!(text.contains("- `lint`: missing"), "{text}");
    flow.yes();
    merged(&flow);
    assert_eq!(clock(&flow), 0);
}

/// The PR removes the only check, which the run saw at an earlier commit.
#[test]
fn a_yes_is_for_a_pr_with_no_check_too() {
    let mut flow = ready();
    let other = flow.stranger("stranger.txt", "x\n");
    let server = base(&flow).join("server.git");
    git(&server, &["update-ref", HEADS, &other]);
    flow.put("now-checks", "NONE");
    flow.yes();
    waits(&flow);
    let last = flow.run.state.last.clone().unwrap().summary;
    assert!(last.contains("none on GitHub"), "{last}");
    assert!(last.contains("Missing: `build`"), "{last}");
    flow.remove("clock");
    flow.yes();
    merged(&flow);
}

/// The person starts the question again after the stop. No merge by hand.
#[test]
fn after_a_stop_for_a_missing_check_a_new_question_shows_it() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    flow.yes();
    let error = no_merge(&flow);
    for word in ["lint", "show_github_checks", "resume"] {
        assert!(error.contains(word), "{word}: {error}");
    }
    let told = asks_again(&mut flow);
    assert!(told.contains("Missing: `lint`"), "{told}");
    flow.yes();
    merged(&flow);
}

#[test]
fn a_yes_is_not_for_a_missing_check_that_the_question_does_not_show() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    let told = asks_again(&mut flow);
    assert!(told.contains("Missing: `lint`"), "{told}");
    list(&flow, "old-prs", &[old(1, &["lint", "fresh"])]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("fresh"), "{error}");
    assert!(!error.contains("lint"), "{error}");
}

/// The check came after the question, with a bad result.
#[test]
fn a_yes_for_a_missing_check_is_not_for_its_bad_result() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    let told = asks_again(&mut flow);
    assert!(told.contains("Missing: `lint`"), "{told}");
    let bad = check("lint", "fail", "ci");
    list(&flow, "now-checks", &[build(), bad]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("lint"), "{error}");
    assert_eq!(clock(&flow), 0);
}

/// The step waits longer for a check that the project has.
#[test]
fn a_late_check_is_not_missing_at_the_question() {
    let mut flow = ready();
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    list(&flow, "now-checks", &[build()]);
    list(&flow, "later-checks", &[build(), good("lint")]);
    // The clock of the step before the question starts at 0.
    flow.put("later-at", "240");
    let told = asks_again(&mut flow);
    assert!(told.contains("2 good"), "{told}");
    assert!(!told.contains("Missing"), "{told}");
}

/// With no list of the merged PRs, the question cannot show a missing check.
#[test]
fn an_error_in_the_list_of_the_project_gives_no_yes_for_a_missing_check() {
    let mut flow = ready();
    flow.put("old-prs", "ERROR");
    list(&flow, "now-checks", &[build()]);
    let told = asks_again(&mut flow);
    assert!(told.contains("1 good"), "{told}");
    assert!(told.contains("error of gh"), "{told}");
    assert!(!told.contains("Missing"), "{told}");
    list(&flow, "old-prs", &[old(1, &["lint"])]);
    flow.yes();
    assert!(no_merge(&flow).contains("lint"), "{}", flow.error());
}

// ---------------------------------------------------------------------
// Errors, names and a changed PR
// ---------------------------------------------------------------------

#[test]
fn an_error_of_gh_is_not_a_good_check() {
    for name in ["now-checks", "old-prs"] {
        let mut flow = ready();
        flow.put(name, "ERROR");
        flow.yes();
        let error = no_merge(&flow);
        assert!(error.contains("HTTP 502"), "{name}: {error}");
        at_the_limit(&flow);
        flow.remove(name);
        flow.go();
        merged(&flow);
    }
}

#[test]
fn a_short_error_of_gh_does_not_stop_the_merge() {
    let mut flow = ready();
    flow.put("now-checks", "ERROR");
    list(&flow, "later-checks", &[build()]);
    flow.put("later-at", "60");
    flow.yes();
    merged(&flow);
    // The step read the checks again after the error.
    assert!(clock(&flow) >= 60, "{}", clock(&flow));
}

/// The name of a check is data from GitHub. The step runs no part of it.
#[test]
fn the_name_of_a_check_is_data() {
    let mut flow = ready();
    let name = "x $(touch ran) `touch ran`\n\u{1b}[31m; touch ran";
    let bad = check(name, "fail", "ci");
    list(&flow, "now-checks", &[build(), bad]);
    flow.yes();
    let error = no_merge(&flow);
    assert!(error.contains("x $(touch ran)"), "{error:?}");
    assert!(!error.contains('\u{1b}'), "{error:?}");
    let ran = flow.home().with_file_name("ran");
    assert!(!ran.exists(), "the step ran a part of the name");
}

/// This test is good before the work too. It is a guard of today. The step
/// starts no merge, so a check cannot stop one.
#[test]
fn a_bad_check_does_not_stop_a_run_that_starts_no_merge() {
    for name in ["state", "queue"] {
        let mut flow = ready();
        let bad = check("lint", "fail", "ci");
        list(&flow, "now-checks", &[bad]);
        flow.put("asked", &flow.pushed());
        if name == "state" {
            flow.put("state", "MERGED");
        } else {
            flow.put("queue", "on");
            flow.put("in-queue", "0");
        }
        flow.yes();
        flow.done_with_lessons();
        assert_eq!(flow.merge_calls(), 0, "{name}");
        assert_eq!(lock_text(&flow), None, "{name}");
    }
}

/// The checks that the step read can be of the new commit.
#[test]
fn a_new_commit_while_the_step_reads_the_checks_goes_to_same_master() {
    let mut flow = ready();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.put("run-at-checks", &other);
    flow.yes();
    waits(&flow);
    assert_eq!(flow.merge_calls(), 0);
    let steps = flow.after_yes();
    let want = [("same_master", true), ("merge", false)];
    let want = want.map(|(name, ok)| (name.to_owned(), ok));
    assert_eq!(steps[..2], want);
    assert_eq!(steps[2], ("same_master".to_owned(), false));
    assert_eq!(lock_text(&flow), None);
}
