//! Tests of the short path after a yes at `approval`. Master changed, and git
//! merges it with no `conflict`. The steps are `join_master`, `check_joined`
//! and `wait_for_joined_checks`. The git folders are actual ones. `gh`, the
//! clock and the workers are simulated. The helper `Flow` is in
//! `merge_head.rs`, and `ready` is in `merge_checks.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{World, git as conductor_git};
use crate::merge_checks::{clock, merged, ready};
use crate::merge_head::{
    AGAIN, Answer, Flow, HISTORY, HISTORY_FILE, LINK, NO_RESULT, PARTS, RULES, RUN_ENTRY, commit,
    git, good, pair, parents,
};

use codeumbrella::graph::Kind;
use serde_json::{Value, json};
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

/// The steps of the short path between `same_master` and `merge`.
const SHORT: [&str; 3] = ["join_master", "check_joined", "wait_for_joined_checks"];

/// The steps of a run from a good `merge` to its end.
const END: [&str; 6] = [
    "merge",
    "wait_for_merge",
    "save_lessons",
    "tidy_lessons",
    "queue_follow_ups",
    "clean_up",
];

/// The full name of the run branch.
const BRANCH: &str = "refs/heads/codeumbrella/run-1";

/// The entry that a different run added to the history.
const OTHER_ENTRY: &str = "\n## D2. The other run\n\nA text of the other run.\n";

/// A version script. The version is one more than the version of master.
const VERSION: &str = r#"set -eu
cd "$1"
before=$(git show origin/master:version.txt 2>/dev/null || echo 0)
echo $((before + 1)) > version.txt
git add version.txt
git diff --cached --quiet || git commit --quiet -m version
"#;

/// The same script. It also changes a file that only the run has.
const TOO_MUCH: &str = r#"set -eu
cd "$1"
echo 1 > version.txt
if [ -f built.txt ]; then echo changed > built.txt; fi
git add -A
git diff --cached --quiet || git commit --quiet -m version
"#;

/// The same script, but a change of the run stays with no commit.
const NO_COMMIT: &str = r#"cd "$1" && if [ -f built.txt ]; then echo changed > built.txt; fi
"#;

/// Starts the actual `git` with the settings of a person.
const GIT: &str = r#"#!/bin/sh
PATH=${PATH#*:}
GIT_CONFIG_GLOBAL="${0%/*}/settings"
export PATH GIT_CONFIG_GLOBAL
exec git "$@"
"#;

/// The settings of a person. The folder `BIN` has the hooks. The tool for
/// signatures always gives an error.
const SETTINGS: &str = r#"[core]
hooksPath = "BIN"
fsmonitor = "BIN/watch"
[commit]
gpgSign = true
[gpg]
program = false
"#;

/// A hook of a person. It writes its name only in the folder `clean/joined`.
const HOOK: &str = r#"#!/bin/sh
case "$PWD/ ${GIT_DIR:-}/" in
  */clean/joined/*) echo "$0" >> "${0%/*}/ran" ;;
esac
"#;

/// The hooks that a merge, a commit or a checkout can start.
const HOOKS: [&str; 6] = [
    "pre-merge-commit",
    "commit-msg",
    "post-merge",
    "post-commit",
    "post-checkout",
    "reference-transaction",
];

/// The log lines of one time through the short path, all good.
fn short() -> Vec<(String, bool)> {
    let mut path = vec![pair("same_master", false)];
    path.extend(good(&SHORT));
    path
}

/// The text of a file in a commit on the server.
fn text_in(flow: &Flow, sha: &str, name: &str) -> String {
    git(&flow.server, &["show", &format!("{sha}:{name}")])
}

/// The names of all files in a commit on the server.
fn files_in(flow: &Flow, sha: &str) -> Vec<String> {
    let names = git(&flow.server, &["ls-tree", "-r", "--name-only", sha]);
    names.lines().map(str::to_owned).collect()
}

/// Checks how many times `check_tests` and each part of `check` ran.
fn checkers_ran(flow: &Flow, times: usize) {
    for part in PARTS {
        assert_eq!(flow.count(part), times, "{part}");
    }
}

/// The last summary of the run, in lines.
fn last_lines(flow: &Flow) -> Vec<String> {
    let last = flow.run.state.last.clone().unwrap().summary;
    last.lines().map(str::to_owned).collect()
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn join_master_the_checker_of_the_merged_code_only_reads() {
    let graph = common::default_sheet();
    let step = graph.step("check_joined").unwrap();
    assert_eq!(step.kind, Kind::Worker);
    assert_eq!(step.role.as_deref(), Some("reviewer"));
    assert_eq!(step.reads, ["spec"]);
    assert!(step.writes.is_empty(), "{:?}", step.writes);
    // The checker starts after the push, so the GitHub checks run then.
    let before = graph.step("join_master").unwrap();
    assert_eq!(before.next.as_deref(), Some("check_joined"));
    assert_eq!(step.next.as_deref(), Some("wait_for_joined_checks"));
    assert_eq!(step.on_bad.as_deref(), Some("take_master"));
    let after = graph.step("wait_for_joined_checks").unwrap();
    assert_eq!(after.next.as_deref(), Some("merge"));
    assert_eq!(after.on_bad.as_deref(), Some("take_master"));
}

#[test]
fn join_master_has_no_forced_push_and_no_rebase() {
    let graph = common::default_sheet();
    let step = graph.step("join_master").unwrap();
    let text: Vec<String> = step.run.iter().map(|c| c.join(" ")).collect();
    let text = text.join("\n");
    for word in ["--force", "rebase", "push -f"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
}

// ---------------------------------------------------------------------
// A clean merge
// ---------------------------------------------------------------------

#[test]
fn a_new_master_with_no_clash_merges_with_no_second_question() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let tip = flow.new_master("other.txt", "other\n");
    flow.yes();
    flow.done_with_lessons();
    let mut path = short();
    path.extend(good(&END));
    assert_eq!(flow.after_yes(), path);
    // Each checker ran one time only: before the yes.
    checkers_ran(&flow, 1);
    assert_eq!(flow.count("check_joined"), 1);
    // GitHub merged the new commit. It has the approved commit first.
    let new = flow.pushed();
    assert_eq!(flow.merges(), [new.as_str()]);
    assert_eq!(parents(&flow.server, &new), [first, tip]);
    let names = files_in(&flow, &new);
    for name in ["built.txt", "other.txt"] {
        assert!(names.contains(&name.to_owned()), "{name}: {names:?}");
    }
}

#[test]
fn the_checker_gets_the_three_commits_after_the_push() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let tip = flow.new_master("other.txt", "other\n");
    flow.yes();
    flow.done_with_lessons();
    let new = flow.pushed();
    let seen = flow.joined();
    assert_eq!(seen.len(), 1);
    // GitHub has the commit, so its checks can run at the same time.
    assert_eq!(seen[0].on_server, new);
    let before = &seen[0].before;
    for part in [first.as_str(), &tip, &new, "clean/joined"] {
        assert!(before.contains(part), "{part}: {before}");
    }
}

#[test]
fn the_merged_code_is_in_the_run_folder_for_the_checker() {
    let mut flow = Flow::at_approval();
    flow.new_master("other.txt", "other\n");
    assert!(flow.alone("join_master"), "{}", flow.run.state.note);
    let joined = flow.run.dir.join("clean/joined");
    assert_eq!(git(&joined, &["rev-parse", "HEAD"]), flow.pushed());
    for name in ["built.txt", "other.txt"] {
        assert!(joined.join(name).is_file(), "no {name}");
    }
    assert_eq!(git(&joined, &["status", "--porcelain"]), "");
}

#[test]
fn the_new_commit_has_the_next_version_after_master() {
    let mut flow = Flow::at_approval();
    flow.set_version(VERSION);
    let first = flow.pushed();
    let tip = flow.new_master("version.txt", "5\n");
    flow.yes();
    flow.done_with_lessons();
    checkers_ran(&flow, 1);
    let new = flow.pushed();
    assert_eq!(flow.merges(), [new.as_str()]);
    assert_eq!(text_in(&flow, &new, "version.txt"), "6");
    // Only the version is new after the merge commit.
    let merge = git(&flow.server, &["rev-parse", &format!("{new}^")]);
    assert_eq!(parents(&flow.server, &merge), [first, tip]);
    let words = ["diff", "--name-only", &merge, &new];
    assert_eq!(git(&flow.server, &words), "version.txt");
}

#[test]
fn a_commit_that_is_only_in_the_work_copy_does_not_get_in() {
    let mut flow = Flow::at_approval();
    let work = flow.run.dir.join("work");
    commit(&work, "later.txt", "no checker saw this\n");
    flow.new_master("other.txt", "other\n");
    flow.yes();
    flow.done_with_lessons();
    let names = files_in(&flow, &flow.pushed());
    assert!(names.contains(&"other.txt".to_owned()), "{names:?}");
    assert!(!names.contains(&"later.txt".to_owned()), "{names:?}");
}

/// Each `git` of the steps gets the settings of a person from this time on.
/// Gives the file that has the name of each hook that ran.
fn settings_of_a_person(flow: &Flow) -> PathBuf {
    for name in HOOKS {
        flow.tool(name, HOOK);
    }
    // With an error of this command, git looks at each file itself.
    let watch = flow.tool("watch", &format!("{HOOK}exit 1\n"));
    let bin = watch.parent().unwrap();
    let text = SETTINGS.replace("BIN", &bin.display().to_string());
    fs::write(bin.join("settings"), text).unwrap();
    flow.tool("git", GIT);
    bin.join("ran")
}

#[test]
fn the_new_copy_uses_no_hook_and_no_signature_of_the_person() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let tip = flow.new_master("other.txt", "other\n");
    let mark = settings_of_a_person(&flow);
    assert!(flow.alone("join_master"), "{}", flow.run.state.note);
    let ran = fs::read_to_string(&mark).unwrap_or_default();
    assert_eq!(ran, "", "a command of the person ran");
    assert_eq!(parents(&flow.server, &flow.pushed()), [first, tip]);
    // A commit with no such options starts a hook in the same folder.
    let bin = mark.parent().unwrap();
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let mut command = Command::new(bin.join("git"));
    command.current_dir(flow.run.dir.join("clean/joined"));
    command.env("PATH", path);
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgSign=false", "commit"]);
    command.args(["--allow-empty", "--quiet", "-m", "x"]);
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(mark.is_file(), "no hook ran, so this test shows nothing");
}

/// Master changes while the checker works. The step `merge` then has the
/// exit code 3, and the run goes to `same_master`.
#[test]
fn a_master_that_changes_again_gets_one_more_merge() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let tip = flow.new_master("other.txt", "other\n");
    let later = flow.later_masters(&["later-1.txt"]);
    flow.yes();
    flow.done_with_lessons();
    let mut path = short();
    path.push(pair("merge", false));
    path.extend(short());
    path.extend(good(&END));
    assert_eq!(flow.after_yes(), path);
    checkers_ran(&flow, 1);
    let new = flow.pushed();
    assert_eq!(flow.merges(), [new.as_str()]);
    let two = parents(&flow.server, &new);
    assert_eq!(two[1], later[0]);
    assert_eq!(parents(&flow.server, &two[0]), [first, tip]);
}

#[test]
fn a_master_that_always_changes_stops_the_run_with_no_merge() {
    let mut flow = Flow::at_approval();
    flow.new_master("other.txt", "other\n");
    flow.later_masters(&["later-1.txt", "later-2.txt", "later-3.txt"]);
    flow.yes();
    flow.stopped_at("same_master");
    let note = &flow.run.state.note;
    assert!(note.contains("maximum of 3 tries"), "{note}");
    let mut path = Vec::new();
    for _ in 0..3 {
        path.extend(short());
        path.push(pair("merge", false));
    }
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
}

// ---------------------------------------------------------------------
// The record of the tested commit
// ---------------------------------------------------------------------

#[test]
fn the_new_commit_is_tested_only_after_the_checker_and_the_checks() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    assert_eq!(flow.tested(), first);
    flow.new_master("other.txt", "other\n");
    flow.yes();
    flow.done_with_lessons();
    let new = flow.pushed();
    assert_ne!(new, first);
    // While the checker worked, the record had the earlier commit.
    let seen = flow.joined();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].tested, first);
    assert_eq!(flow.tested(), new);
    assert_eq!(flow.merges(), [new]);
}

/// A person or a stop can start `merge` before the last step of the path.
#[test]
fn a_new_commit_with_no_good_checks_does_not_merge() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    flow.new_master("other.txt", "other\n");
    for step in ["join_master", "check_joined"] {
        assert!(flow.alone(step), "{step}: {}", flow.run.state.note);
        assert_eq!(flow.tested(), first, "{step}");
        assert_ne!(flow.pushed(), first, "{step}");
    }
    flow.run.state.at = Some("merge".to_owned());
    flow.go();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.contains("tested"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    // The last step of the path writes the record.
    let last = flow.alone("wait_for_joined_checks");
    assert!(last, "{}", flow.run.state.note);
    assert_eq!(flow.tested(), flow.pushed());
}

// ---------------------------------------------------------------------
// The approved tests and the limits of the new commit
// ---------------------------------------------------------------------

/// A bad `join_master` with the name `part` in its error. Nothing on GitHub
/// and no record of the run changes.
fn refuses_the_new_commit(flow: &mut Flow, part: &str) {
    let first = flow.pushed();
    assert!(!flow.alone("join_master"), "a good result");
    let error = flow.error();
    assert!(error.contains(part), "{part}: {error}");
    assert_eq!(flow.tip(), first);
    assert_eq!(flow.pushed(), first);
    assert_eq!(flow.tested(), first);
}

/// Makes `file` of the first master one more approved test of the run.
fn approve_file(flow: &Flow) {
    let object = git(&flow.server, &["rev-parse", "master:file"]);
    let run = &flow.run.dir;
    let list = run.join("approved-tests");
    let before = fs::read_to_string(&list).unwrap();
    let line = format!("100644 {object}\tfile\n");
    fs::write(&list, before + &line).unwrap();
    let text = run.join("approved-text").join(object);
    fs::write(text, "one\n").unwrap();
    let first = git(&flow.server, &["rev-parse", "master"]);
    fs::write(run.join("first-yes.txt"), format!("{first}\n")).unwrap();
}

#[test]
fn a_master_that_changes_an_approved_test_gives_a_bad_result() {
    let mut flow = Flow::at_approval();
    approve_file(&flow);
    flow.new_master("file", "two\n");
    refuses_the_new_commit(&mut flow, "approved tests: file");
}

#[test]
fn a_master_that_empties_an_approved_test_gives_a_bad_result() {
    let mut flow = Flow::at_approval();
    approve_file(&flow);
    flow.new_master("file", "");
    refuses_the_new_commit(&mut flow, "approved tests: file");
}

/// The new line came with the default branch, so it is permitted.
#[test]
fn a_new_line_of_master_in_an_approved_test_is_good() {
    let mut flow = Flow::at_approval();
    approve_file(&flow);
    flow.new_master("file", "one\nmod new_test;\n");
    flow.yes();
    flow.done_with_lessons();
    checkers_ran(&flow, 1);
    let new = flow.pushed();
    assert_eq!(flow.merges(), [new.as_str()]);
    assert_eq!(text_in(&flow, &new, "file"), "one\nmod new_test;");
}

/// The run adds `ours` lines to a page of 100 lines, and master adds
/// `theirs` different ones. The page of the run is good and on GitHub.
fn with_two_sides(name: &str, ours: usize, theirs: usize) -> Flow {
    let mut flow = Flow::at_approval();
    let page = RULES.repeat(100);
    let top = "A rule of the run.\n".repeat(ours);
    let work = flow.run.dir.join("work");
    commit(&work, name, &format!("{top}{page}"));
    for step in ["size_check", "no_locked_files", "push"] {
        assert!(flow.alone(step), "{step}: {}", flow.run.state.note);
    }
    let end = "A rule of master.\n".repeat(theirs);
    flow.new_master(name, &format!("{page}{end}"));
    flow
}

/// Each of the two files is good, but the merged file is above its limit.
fn refuses_the_merged_page(name: &str, ours: usize, theirs: usize, want: &str) {
    let mut flow = with_two_sides(name, ours, theirs);
    refuses_the_new_commit(&mut flow, want);
}

/// The limit of `AGENTS.md` is 230 lines.
#[test]
fn a_page_above_its_limit_only_after_the_merge_gives_a_bad_result() {
    let want = "AGENTS.md: 240 lines, 4890 bytes. Limit: 230 lines, 22528 bytes.";
    refuses_the_merged_page("AGENTS.md", 70, 70, want);
}

/// The limit is 61440 bytes. The page of the run has 32605 bytes, the page
/// of master has 31136, and the merged page has 61441.
#[test]
fn a_file_of_docs_rules_above_its_limit_after_the_merge_gives_a_bad_result() {
    let want = "docs/rules/page.md: 3297 lines, 61441 bytes. Limit: 61440 bytes.";
    refuses_the_merged_page("docs/rules/page.md", 1595, 1602, want);
}

/// The merged page has 61440 bytes, one byte less than in the test above.
#[test]
fn a_merged_page_at_its_limit_is_good() {
    let name = "docs/rules/page.md";
    let mut flow = with_two_sides(name, 1594, 1603);
    let first = flow.pushed();
    assert!(flow.alone("join_master"), "{}", flow.run.state.note);
    let new = flow.pushed();
    assert_ne!(new, first);
    assert_eq!(flow.tip(), new);
    let page = format!("{new}:{name}");
    let size = git(&flow.server, &["cat-file", "-s", &page]);
    assert_eq!(size, "61440");
}

// ---------------------------------------------------------------------
// Two new entries in the history
// ---------------------------------------------------------------------

#[test]
fn two_entries_at_the_end_of_the_history_merge_and_stay_full() {
    let mut flow = Flow::at_approval();
    flow.new_master(HISTORY_FILE, &format!("{HISTORY}{OTHER_ENTRY}"));
    flow.yes();
    flow.done_with_lessons();
    checkers_ran(&flow, 1);
    let want = format!("{HISTORY}{RUN_ENTRY}{OTHER_ENTRY}");
    let got = text_in(&flow, &flow.pushed(), HISTORY_FILE);
    assert_eq!(got, want.trim_end());
}

#[test]
fn take_master_also_keeps_the_two_entries_full() {
    let mut flow = Flow::at_approval();
    flow.new_master(HISTORY_FILE, &format!("{HISTORY}{OTHER_ENTRY}"));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    let work = flow.run.dir.join("work");
    let got = fs::read_to_string(work.join(HISTORY_FILE)).unwrap();
    assert_eq!(got, format!("{HISTORY}{RUN_ENTRY}{OTHER_ENTRY}"));
    assert_eq!(git(&work, &["status", "--porcelain"]), "");
}

// ---------------------------------------------------------------------
// Today's path
// ---------------------------------------------------------------------

#[test]
fn a_clash_goes_to_take_master_and_changes_nothing_on_github() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    flow.new_master("built.txt", "theirs\n");
    flow.yes();
    let path = [
        pair("same_master", false),
        pair("join_master", false),
        pair("take_master", false),
        pair("fix_merge", true),
    ];
    let ran = flow.after_yes();
    assert!(ran.starts_with(&path), "{ran:?}");
    assert_eq!(flow.count("check_joined"), 0);
    assert_eq!(flow.tip(), first);
    assert_eq!(flow.pushed(), first);
    assert_eq!(flow.merge_calls(), 0);
}

/// A bad `join_master` with this version script. The branch on GitHub, the
/// branch in the clean copy and the file `pushed` must stay.
fn refuses_the_script(text: &str) {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    flow.set_version(text);
    flow.new_master("other.txt", "other\n");
    assert!(!flow.alone("join_master"), "a good result");
    let error = flow.error();
    assert!(error.contains("built.txt"), "{error}");
    assert_eq!(flow.tip(), first);
    assert_eq!(flow.pushed(), first);
    let clean = flow.run.dir.join("clean");
    assert_eq!(git(&clean, &["rev-parse", BRANCH]), first);
}

#[test]
fn a_script_that_changes_a_file_of_the_run_gives_a_bad_result() {
    refuses_the_script(TOO_MUCH);
}

#[test]
fn a_change_with_no_commit_gives_a_bad_result() {
    refuses_the_script(NO_COMMIT);
}

#[test]
fn an_error_of_the_version_script_gives_a_bad_result() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    flow.set_version("exit 1\n");
    flow.new_master("other.txt", "other\n");
    assert!(!flow.alone("join_master"), "a good result");
    assert_eq!(flow.tip(), first);
    assert_eq!(flow.pushed(), first);
}

/// A different person moves the run branch on the server after the fetch of
/// the step and before its push. The version script does that here. A forced
/// push removes the commit of that person, and a plain push gives an error.
#[test]
fn a_commit_that_comes_before_the_push_stays_on_the_server() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.new_master("other.txt", "other\n");
    let server = flow.server.display();
    let script = format!("git --git-dir='{server}' update-ref {BRANCH} {other}\n");
    flow.set_version(&script);
    assert!(!flow.alone("join_master"), "a good result");
    assert_eq!(flow.tip(), other);
    assert_eq!(flow.pushed(), first);
    assert_eq!(flow.tested(), first);
    // The path of today then gets that commit and asks the question.
    flow.run.state.at = Some("take_master".to_owned());
    flow.go();
    flow.waits_at_approval();
    checkers_ran(&flow, 2);
    let new = flow.pushed();
    assert_eq!(flow.tip(), new);
    let words = ["merge-base", "--is-ancestor", &other, &new];
    git(&flow.server, &words);
    assert_eq!(flow.merge_calls(), 0);
}

/// The run stopped after the push and before the write of `pushed`.
#[test]
fn a_stop_after_the_push_goes_to_all_checkers_and_the_question() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    flow.new_master("other.txt", "other\n");
    assert!(flow.alone("join_master"), "{}", flow.run.state.note);
    let file = flow.run.dir.join("pushed");
    fs::write(file, format!("{first}\n")).unwrap();
    flow.run.state.at = Some("join_master".to_owned());
    flow.go();
    flow.waits_at_approval();
    checkers_ran(&flow, 2);
    assert_eq!(flow.count("check_joined"), 0);
    assert_eq!(flow.merge_calls(), 0);
    assert_eq!(flow.tip(), flow.pushed());
}

/// With this answer of `gh pr checks`, the run does all checkers and asks
/// the question again.
fn goes_to_all_checkers(checks: &str) {
    let mut flow = Flow::at_approval();
    flow.put("gh-checks", checks);
    let tip = flow.new_master("other.txt", "other\n");
    flow.yes();
    let mut path = vec![
        pair("same_master", false),
        pair("join_master", true),
        pair("check_joined", true),
        pair("wait_for_joined_checks", false),
    ];
    path.extend(good(&AGAIN));
    assert_eq!(flow.after_yes(), path, "{checks}");
    flow.waits_at_approval();
    checkers_ran(&flow, 2);
    assert_eq!(flow.merge_calls(), 0, "{checks}");
    let new = flow.pushed();
    assert_eq!(flow.tip(), new);
    flow.note_shows(&new);
    let words = ["merge-base", "--is-ancestor", &tip, &new];
    git(&flow.server, &words);
    flow.wrote_nothing();
}

#[test]
fn with_no_github_check_the_new_commit_does_not_merge() {
    goes_to_all_checkers("NONE");
}

#[test]
fn with_a_bad_github_check_the_new_commit_does_not_merge() {
    goes_to_all_checkers(&checks(&["pass", "fail"]));
}

// ---------------------------------------------------------------------
// The GitHub checks of the new commit
// ---------------------------------------------------------------------

/// An answer of `gh pr checks` with one check for each result.
fn checks(results: &[&str]) -> String {
    let link = "https://github.com/o/r/actions/runs/1";
    let one = |(n, result): (usize, &&str)| {
        format!(r#"{{"name": "check-{n}", "bucket": "{result}", "link": "{link}"}}"#)
    };
    let all: Vec<String> = results.iter().enumerate().map(one).collect();
    format!("[{}]", all.join(", "))
}

#[test]
fn only_good_checks_with_a_result_are_good() {
    let mut flow = Flow::at_approval();
    let rows: [(&[&str], bool); 7] = [
        (&["pass"], true),
        (&["pass", "skipping"], true),
        (&["pass", "fail"], false),
        (&["pass", "cancel"], false),
        (&["pass", "pending"], false),
        (&["skipping"], false),
        (&[], false),
    ];
    let record = flow.run.dir.join("tested");
    for (results, want) in rows {
        fs::remove_file(&record).ok();
        flow.put("gh-checks", &checks(results));
        let got = flow.alone("wait_for_joined_checks");
        assert_eq!(got, want, "{results:?}: {}", flow.run.state.note);
        // Only a good result writes the record of the tested commit.
        let sha = if want { flow.pushed() } else { String::new() };
        assert_eq!(flow.tested(), sha, "{results:?}");
    }
    for answer in ["NONE", "ERROR"] {
        flow.put("gh-checks", answer);
        let got = flow.alone("wait_for_joined_checks");
        assert!(!got, "{answer}: a good result");
        assert_eq!(flow.tested(), "", "{answer}");
    }
}

#[test]
fn good_checks_of_a_different_commit_do_not_count() {
    let mut flow = Flow::at_approval();
    fs::remove_file(flow.run.dir.join("tested")).unwrap();
    flow.put("head", &"0".repeat(40));
    let got = flow.alone("wait_for_joined_checks");
    assert!(!got, "a good result");
    assert_eq!(flow.tested(), "");
}

// ---------------------------------------------------------------------
// A missing check on the new commit
// ---------------------------------------------------------------------

/// Writes the check `lint` into the newest merged PR of the project.
fn project_has_lint(flow: &Flow) {
    let row = json!({"__typename": "CheckRun", "name": "lint",
                     "workflowName": "ci", "status": "COMPLETED",
                     "conclusion": "SUCCESS"});
    let time = "2026-12-01T08:00:00Z";
    let prs = json!([{"mergedAt": time, "statusCheckRollup": [row]}]);
    flow.put("old-prs", &prs.to_string());
}

/// The answer of `gh pr checks`: the good check `build`, and `lint` too.
fn build_and(lint: bool) -> String {
    let address = "https://github.com/o/r/actions/runs/1";
    let one = |name: &str, workflow: &str| {
        json!({"name": name, "bucket": "pass", "link": address,
               "workflow": workflow})
    };
    let mut rows = vec![one("build", "")];
    if lint {
        rows.push(one("lint", "ci"));
    }
    Value::from(rows).to_string()
}

/// Checks that the run did all checkers after `wait_for_joined_checks`, and
/// that it waits at the question.
fn went_to_all_checkers(flow: &Flow) {
    let mut path = vec![pair("same_master", false)];
    path.extend(good(&SHORT[..2]));
    path.push(pair(SHORT[2], false));
    path.extend(good(&AGAIN));
    assert_eq!(flow.after_yes(), path);
    flow.waits_at_approval();
    checkers_ran(flow, 2);
    assert_eq!(flow.merge_calls(), 0);
}

/// The question shows the missing check, and a yes is also for that check.
#[test]
fn a_missing_check_on_the_new_commit_goes_to_the_question() {
    let mut flow = ready();
    project_has_lint(&flow);
    flow.put("now-checks", &build_and(false));
    flow.new_master("other.txt", "other\n");
    flow.yes();
    went_to_all_checkers(&flow);
    let told = last_lines(&flow)[0].clone();
    assert!(told.contains("Missing: `lint`"), "{told}");
    flow.yes();
    merged(&flow);
}

/// The first yes was also for the missing check `lint`. That yes is only for
/// the commit of that question.
#[test]
fn a_yes_for_a_missing_check_is_not_for_the_new_commit() {
    let mut flow = ready();
    project_has_lint(&flow);
    flow.put("now-checks", &build_and(false));
    flow.run.state.at = Some("show_github_checks".to_owned());
    flow.go();
    flow.waits_at_approval();
    let told = last_lines(&flow)[0].clone();
    assert!(told.contains("Missing: `lint`"), "{told}");
    flow.new_master("other.txt", "other\n");
    flow.yes();
    went_to_all_checkers(&flow);
}

/// An earlier commit of the run had the check `build`.
#[test]
fn a_check_that_only_the_approved_commit_had_is_missing() {
    let mut flow = ready();
    let other = json!([{"name": "style", "bucket": "pass", "link": "",
                        "workflow": "ci"}]);
    flow.put("now-checks", &other.to_string());
    flow.new_master("other.txt", "other\n");
    flow.yes();
    went_to_all_checkers(&flow);
    let told = last_lines(&flow)[0].clone();
    assert!(told.contains("Missing: `build`"), "{told}");
}

/// With no list of the merged PRs, no step knows if a check is missing.
#[test]
fn an_error_in_the_list_of_the_merged_prs_is_not_good() {
    let mut flow = ready();
    flow.put("old-prs", "ERROR");
    flow.put("now-checks", &build_and(false));
    flow.new_master("other.txt", "other\n");
    flow.yes();
    went_to_all_checkers(&flow);
}

#[test]
fn a_late_check_on_the_new_commit_is_not_missing() {
    let mut flow = ready();
    project_has_lint(&flow);
    flow.put("now-checks", &build_and(false));
    flow.put("later-checks", &build_and(true));
    flow.put("later-at", "240");
    flow.new_master("other.txt", "other\n");
    flow.yes();
    merged(&flow);
    checkers_ran(&flow, 1);
    assert!(clock(&flow) >= 240, "{}", clock(&flow));
}

#[test]
fn with_no_file_pushed_the_checks_do_not_count() {
    let mut flow = Flow::at_approval();
    fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    let got = flow.alone("wait_for_joined_checks");
    assert!(!got, "a good result");
}

#[test]
fn the_pr_text_has_the_checks_of_the_new_commit() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    let before = flow.data("body");
    assert!(before.contains(&first), "{before}");
    flow.new_master("other.txt", "other\n");
    flow.yes();
    flow.done_with_lessons();
    let body = flow.data("body");
    assert!(body.starts_with("A text\n"), "{body}");
    assert_eq!(body.matches("## GitHub checks").count(), 1, "{body}");
    assert!(body.contains(&flow.pushed()), "{body}");
    assert!(!body.contains(&first), "{body}");
    assert!(body.contains("- `build`: good, "), "{body}");
}

#[test]
fn the_pr_text_also_has_a_bad_check() {
    let mut flow = Flow::at_approval();
    flow.put("gh-checks", &checks(&["pass", "fail"]));
    let got = flow.alone("wait_for_joined_checks");
    assert!(!got, "a good result");
    let body = flow.data("body");
    assert!(body.contains("- `check-0`: good, "), "{body}");
    assert!(body.contains("- `check-1`: bad, "), "{body}");
}

/// The checks on GitHub are good, but the paper `pr` is not. Then the step
/// is bad, and no part of that paper goes to GitHub.
#[test]
fn a_refused_paper_gives_no_text_to_github_and_no_merge() {
    let rows = [
        ("link", "SECRET\n"),
        ("heading", "SECRET\n\n## For the person\n"),
        ("comment", "SECRET\n\n<!-- a comment\n"),
    ];
    for (name, text) in rows {
        let mut flow = Flow::at_approval();
        let body = flow.run.dir.join("papers/pr/body.md");
        fs::write(&body, text).unwrap();
        if name == "link" {
            let key = flow.run.dir.join("key");
            fs::rename(&body, &key).unwrap();
            symlink(&key, &body).unwrap();
        }
        flow.new_master("other.txt", "other\n");
        flow.yes();
        let path = [
            pair("same_master", false),
            pair("join_master", true),
            pair("check_joined", true),
            pair("wait_for_joined_checks", false),
            pair("take_master", true),
        ];
        let ran = flow.after_yes();
        assert!(ran.starts_with(&path), "{name}: {ran:?}");
        let texts = flow.data("bodies");
        assert!(texts.contains("A text"), "{name}: {texts}");
        assert!(!texts.contains("SECRET"), "{name}: {texts}");
        assert_eq!(flow.merge_calls(), 0, "{name}");
    }
}

// ---------------------------------------------------------------------
// A problem in the merged code
// ---------------------------------------------------------------------

/// A run with this answer of `check_joined`. It must do all checkers and
/// then wait at the question. Gives the line about the merged code.
fn asks_after(flow: &mut Flow, answer: Answer) -> String {
    let first = flow.pushed();
    flow.new_master("other.txt", "other\n");
    flow.answer_joined(answer);
    flow.yes();
    flow.waits_at_approval();
    let mut path = vec![
        pair("same_master", false),
        pair("join_master", true),
        pair("check_joined", false),
    ];
    path.extend(good(&AGAIN));
    assert_eq!(flow.after_yes(), path);
    checkers_ran(flow, 2);
    assert_eq!(flow.merge_calls(), 0);
    let new = flow.pushed();
    assert_ne!(new, first);
    assert_eq!(flow.tested(), new);
    flow.note_shows(&new);
    let lines = last_lines(flow);
    assert_eq!(lines.len(), 4, "{lines:?}");
    assert!(lines[0].starts_with("Joined code: "), "{lines:?}");
    assert!(lines[1].starts_with("Checks: "), "{lines:?}");
    assert_eq!(lines[3], LINK, "{lines:?}");
    lines[0].clone()
}

#[test]
fn a_problem_in_the_merged_code_goes_to_the_question() {
    let mut flow = Flow::at_approval();
    let problem = "other.txt: the function of the run is gone.";
    let answer = Answer::Problem(problem.to_owned());
    let line = asks_after(&mut flow, answer);
    assert!(line.contains(problem), "{line}");
    // The person saw the problem. A yes merges this commit.
    let new = flow.pushed();
    flow.yes();
    flow.done_with_lessons();
    let mut path = vec![pair("same_master", true)];
    path.extend(good(&END));
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merges(), [new]);
}

#[test]
fn a_checker_with_no_result_goes_to_the_question() {
    let mut flow = Flow::at_approval();
    let line = asks_after(&mut flow, Answer::NoResult);
    assert!(line.contains("No result: "), "{line}");
    assert!(line.contains(NO_RESULT), "{line}");
    assert_eq!(flow.count("inspect"), 0, "the inspector started");
}

#[test]
fn a_long_problem_becomes_one_short_line() {
    let mut flow = Flow::at_approval();
    let problem = format!("One\u{1b}[31m\nTwo {}", "a long text ".repeat(100));
    let line = asks_after(&mut flow, Answer::Problem(problem));
    assert!(line.chars().count() <= 160, "{line}");
    assert!(!line.chars().any(char::is_control), "{line:?}");
    assert!(line.contains("One"), "{line}");
}

#[test]
fn the_next_question_does_not_show_an_earlier_problem() {
    let mut flow = Flow::at_approval();
    let answer = Answer::Problem("a problem".to_owned());
    asks_after(&mut flow, answer);
    let other = flow.stranger("stranger.txt", "x\n");
    flow.move_branch(&other);
    flow.yes();
    flow.waits_at_approval();
    checkers_ran(&flow, 3);
    let lines = last_lines(&flow);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("Checks: "), "{lines:?}");
}

// ---------------------------------------------------------------------
// The lines of a `CHANGELOG.md` that only the version script changed
// ---------------------------------------------------------------------

/// The changelog of master before the two sides.
const LINES: &str = "# Changelog

## [Unreleased]

## [40.7.0] - 2026-12-01

### Added

- One.

[notes]: https://example.invalid/notes
";

/// A bad `join_master` with a version script that does `change` to the
/// changelog of the joined copy. Each side has a new entry.
fn refuses_the_lines(change: &str) {
    refuses_the_file(change, "CHANGELOG.md");
}

/// The same bad step, with the error for the file `name`.
fn refuses_the_file(change: &str, name: &str) {
    let world = World::new();
    let start = world.change("master", |copy| {
        fs::write(copy.join("CHANGELOG.md"), LINES).unwrap();
    });
    let origin = world.base.join("origin.git");
    conductor_git(&origin, &["branch", "codeumbrella/run-3", &start]);
    let add = |branch: &str, after: &str| {
        world.change(branch, |copy| {
            let text = LINES.replacen(after, &format!("{after}- {branch}.\n"), 1);
            fs::write(copy.join("CHANGELOG.md"), text).unwrap();
            fs::write(copy.join(branch.replace('/', "-")), "work\n").unwrap();
        })
    };
    let head = add("codeumbrella/run-3", "## [Unreleased]\n\n");
    add("master", "### Added\n\n");
    let script = format!(
        "set -e\ncd \"$1\"\n[ -f codeumbrella-run-3 ] || exit 0\n{change}\n\
         git commit --quiet -a -m Version\n"
    );
    fs::write(world.project.join(".codeumbrella/set-version"), script).unwrap();
    world.notebook("run-3", &json!({"task": "A usual task."}));
    let run = world.run("run-3");
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    let error = world.step("join_master", "run-3").unwrap_err();
    let want = format!("not version files: {name}");
    assert!(error.contains(&want), "{change}: {error}");
    assert_eq!(world.tip("codeumbrella/run-3"), head, "{change}");
}

/// A link line that is not the address of a version is not free to go.
#[test]
fn join_master_refuses_the_loss_of_a_link_line() {
    refuses_the_lines("grep -v '^.notes]:' CHANGELOG.md > new.txt\nmv new.txt CHANGELOG.md");
}

/// A dot of the name `CHANGELOG.md` is not any character.
#[test]
fn join_master_refuses_a_file_with_a_name_like_the_changelog() {
    refuses_the_file(
        "echo x > CHANGELOG_md\ngit add CHANGELOG_md",
        "CHANGELOG_md",
    );
}

#[test]
fn join_master_refuses_a_line_that_is_there_more_times() {
    refuses_the_lines("echo '- One.' >> CHANGELOG.md");
}

#[test]
fn join_master_refuses_the_loss_of_a_version_heading_or_a_part_heading() {
    for heading in ["^## \\[40.7.0\\]", "^### Added"] {
        refuses_the_lines(&format!(
            "grep -v '{heading}' CHANGELOG.md > new.txt\nmv new.txt CHANGELOG.md"
        ));
    }
}

// ---------------------------------------------------------------------
// The proof of a new decision number
// ---------------------------------------------------------------------

/// A world with the run branch `codeumbrella/run-7` and the script of this
/// project. `start` makes the first files. Then `run` changes the run branch,
/// and `master` changes master.
fn decisions_world(start: &str, run: &[(&str, &str)], master: &str) -> World {
    let world = World::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = world.project.join(".codeumbrella/set-version");
    fs::copy(root.join("scripts/set-version"), script).unwrap();
    let first = world.change("master", |copy| {
        fs::copy(root.join(".gitattributes"), copy.join(".gitattributes")).unwrap();
        let toml = "name = \"codeumbrella\"\nversion = \"1.0.0\"\n";
        fs::write(copy.join("Cargo.toml"), toml).unwrap();
        fs::write(copy.join("Cargo.lock"), toml).unwrap();
        for folder in [".claude-plugin", ".codex-plugin", "docs"] {
            fs::create_dir(copy.join(folder)).unwrap();
        }
        for name in [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"] {
            fs::write(copy.join(name), "{\n  \"version\": \"1.0.0\"\n}\n").unwrap();
        }
        let log = "# Changelog\n\n## [Unreleased]\n";
        fs::write(copy.join("CHANGELOG.md"), log).unwrap();
        fs::write(copy.join("docs/decisions.md"), start).unwrap();
    });
    let origin = world.base.join("origin.git");
    conductor_git(&origin, &["branch", "codeumbrella/run-7", &first]);
    for (name, text) in run {
        world.commit("codeumbrella/run-7", name, text);
    }
    world.commit("master", "docs/decisions.md", master);
    let head = world.tip("codeumbrella/run-7");
    world.notebook("run-7", &json!({"task": "A usual task."}));
    let folder = world.run("run-7");
    fs::write(folder.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(folder.join("approved-tests"), "").unwrap();
    world
}

/// The heading `Old` is not on master now, but the merge base has it. So it is
/// not a decision of the run, and its number cannot change.
#[test]
fn join_master_refuses_a_new_number_for_a_heading_of_the_merge_base() {
    let start = "# Decisions\n\n## D1. Old\n- Text.\n";
    let run = "# Decisions\n\n## D1. Old\n- Changed text.\n";
    let master = "# Decisions\n\n## D1. Renamed\n- Text.\n";
    let world = decisions_world(start, &[("docs/decisions.md", run)], master);
    let head = world.tip("codeumbrella/run-7");
    let error = world.step("join_master", "run-7").unwrap_err();
    let want = "set-version changed files that are not version files: ";
    assert!(error.contains(want), "{error}");
    assert!(error.contains("docs/decisions.md"), "{error}");
    assert_eq!(world.tip("codeumbrella/run-7"), head, "the branch moved");
}

/// A page with no last line end gets none. A script that adds one is bad.
#[test]
fn join_master_keeps_the_end_of_a_page() {
    let start = "# Decisions\n";
    let own = "# Decisions\n\n## D1. The run\n";
    let other = "# Decisions\n\n## D1. Master\n";
    let run = [("docs/decisions.md", own), ("page.txt", "See D1.")];
    let world = decisions_world(start, &run, other);
    let head = world.tip("codeumbrella/run-7");
    let script = world.project.join(".codeumbrella/set-version");
    let usual = fs::read_to_string(&script).unwrap();
    let real = world.base.join("usual-script");
    fs::write(&real, &usual).unwrap();
    let more = format!(
        "set -e\nsh '{}' \"$@\"\ncd \"$1\"\n[ -f page.txt ] || exit 0\n\
         echo >> page.txt\ngit commit --quiet --no-verify -am More\n",
        real.display()
    );
    fs::write(&script, more).unwrap();
    let error = world.step("join_master", "run-7").unwrap_err();
    assert!(error.contains("version files: page.txt"), "{error}");
    assert_eq!(world.tip("codeumbrella/run-7"), head, "the branch moved");

    fs::write(&script, usual).unwrap();
    world.step("join_master", "run-7").unwrap();
    let origin = world.base.join("origin.git");
    let size = ["cat-file", "-s", "codeumbrella/run-7:page.txt"];
    assert_eq!(conductor_git(&origin, &size), "7");
}
