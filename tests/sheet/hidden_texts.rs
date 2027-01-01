//! Tests of the default sheet for a bad correction of `CHANGELOG.md` that a
//! worker tries to hide. The run has two merges, and each one gives an entry
//! two texts. The worker corrects only the second entry. With an incorrect
//! `origin/master`, the version script does not see the first merge. The git
//! folders and the version script are actual ones.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::{Flow, commit, git, pair};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const CARGO: &str = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";

/// The step between a bad `fix_merge` and `plan`.
const STEP: &str = "look_for_outdated_test";

/// The record of the errors in the run folder.
const RECORD: &str = "two-texts";

/// The branch of the run.
const BRANCH: &str = "refs/heads/codeumbrella/run-1";

/// The ref of master in the work copy.
const MASTER: &str = "refs/remotes/origin/master";

/// The refs that git can read for the short name `origin/master`.
const NAMES: [&str; 3] = [
    MASTER,
    "refs/tags/origin/master",
    "refs/heads/origin/master",
];

/// The entry of the first merge: the text of the base, of the run and of
/// master.
const FIRST: [&str; 3] = [
    "The page shows a red button and a list.",
    "The page shows a red button, a list and a box.",
    "The page shows a red button and a long list.",
];

/// The same three texts for the entry of the second merge.
const SECOND: [&str; 3] = [
    "A list and the box for the cause of a no are not on top of each other on the phone.",
    "On the phone, the box for the cause of a no is not on top of a list.",
    "On the phone, a list and the box for the cause of a no do not overlap.",
];

/// The proof of a builder. The file is in the paper `tests` of the run.
const PROOF: &str = "Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2";

/// A simulated `git`. It writes `GIT_ALLOW_PROTOCOL` and its words into the
/// file `calls` next to it. Then it starts the actual command.
const GIT: &str = r#"#!/bin/sh
printf '%s\n' "${GIT_ALLOW_PROTOCOL-} $*" >> "$(dirname "$0")/calls"
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// The changelog with these texts of the two entries.
fn log(first: &[&str], second: &[&str]) -> String {
    let site = "https://github.com/blueman82/codeumbrella";
    let old = "## [40.7.0] - 2026-12-01\n\n### Fixed\n\n- First entry.\n";
    let [first, second] = [first, second].map(|texts| texts.join("\n- "));
    let entries = format!("- {first}\n- Between.\n- {second}\n- Last entry.\n\n");
    let next = format!("[Unreleased]: {site}/compare/v40.7.0...master\n\n");
    let end = format!("[40.7.0]: {site}/releases/tag/v40.7.0\n");
    format!("# Changelog\n\n## [Unreleased]\n\n{old}{entries}{next}{end}")
}

/// A correction of only the second entry.
fn half() -> String {
    log(&[FIRST[1], FIRST[2]], &["The second text of a worker."])
}

/// A correction of the two entries.
fn good() -> String {
    let first = "The first text of a worker.";
    log(&[first], &["The second text of a worker."])
}

fn script() -> String {
    fs::read_to_string(Path::new(ROOT).join("scripts/set-version")).unwrap()
}

fn work(flow: &Flow) -> PathBuf {
    flow.run.dir.join("work")
}

/// The commit of the default branch that the last merge recorded.
fn default_commit(flow: &Flow) -> String {
    let path = flow.run.dir.join("default-commit.txt");
    fs::read_to_string(path).unwrap().trim().to_owned()
}

/// The count of the errors in the record.
fn errors(flow: &Flow) -> usize {
    let text = fs::read_to_string(flow.run.dir.join(RECORD)).unwrap();
    text.lines().count()
}

/// A run after the error of `take_master` for the two entries. The first merge
/// has its commit, but no step looked at it. Gives that merge too.
fn two_merges() -> (Flow, String) {
    let mut flow = Flow::at_approval();
    flow.set_version(&script());
    flow.new_master("Cargo.toml", CARGO);
    flow.new_master(LOG, &log(&[FIRST[0]], &[SECOND[0]]));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    let work = work(&flow);
    commit(&work, LOG, &log(&[FIRST[1]], &[SECOND[1]]));
    flow.new_master(LOG, &log(&[FIRST[2]], &[SECOND[0]]));
    let server = flow.server.display().to_string();
    let refs = format!("+refs/heads/master:{MASTER}");
    git(&work, &["fetch", "--quiet", &server, &refs]);
    git(&work, &["merge", "--quiet", "--no-edit", MASTER]);
    let old = git(&work, &["rev-parse", "HEAD"]);
    flow.new_master(LOG, &log(&[FIRST[2]], &[SECOND[2]]));
    assert!(!flow.alone("take_master"), "a good result");
    shows_the_texts(&flow.error());
    (flow, old)
}

/// The error has the two entries with all their texts.
fn shows_the_texts(error: &str) {
    for text in FIRST.iter().chain(&SECOND) {
        assert!(error.contains(*text), "no {text}: {error}");
    }
}

/// Adds a bad result of the step `step` with a proof to the log.
fn add_proof(flow: &Flow, step: &str) {
    let path = flow.run.dir.join("log.jsonl");
    let line = json!({"step": step, "ok": false, "summary": PROOF});
    let text = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{text}{line}\n")).unwrap();
}

/// The command of the step `STEP` in the project folder.
fn command(flow: &Flow) -> Command {
    let sheet = common::default_sheet();
    let step = sheet.step(STEP).unwrap();
    let [words] = &step.run[..] else {
        panic!("not one command: {:?}", step.run);
    };
    let own = |word: &String| word.replace("{run}", "run-1");
    let words: Vec<String> = words.iter().map(own).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]);
    command.current_dir(flow.home().parent().unwrap());
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Starts the step `STEP`. It must give this exit code.
fn gives(flow: &Flow, code: i32) -> Output {
    let out = common::output(&mut command(flow));
    assert_eq!(out.status.code(), Some(code), "{out:?}");
    out
}

/// The step `STEP` sends the run to `fix_merge`. The error has the summary of
/// the builder and the cause.
fn goes_to_fix_merge(flow: &Flow) {
    let error = text(&gives(flow, 1).stderr);
    assert!(error.contains(PROOF), "no summary: {error}");
    shows_the_texts(&error);
}

// ---------------------------------------------------------------------
// The step `take_master`
// ---------------------------------------------------------------------

/// The worker first corrects nothing, and then only the second entry.
#[test]
fn no_ref_of_a_worker_hides_a_bad_correction_from_take_master() {
    for name in NAMES {
        let (mut flow, old) = two_merges();
        let work = work(&flow);
        git(&work, &["update-ref", name, &old]);
        assert!(!flow.alone("take_master"), "{name}: no correction");
        shows_the_texts(&flow.error());
        commit(&work, LOG, &half());
        git(&work, &["update-ref", name, &old]);
        assert!(!flow.alone("take_master"), "{name}: one correction");
        shows_the_texts(&flow.error());
    }
}

/// Master gets a new version while the builder works.
#[test]
fn a_good_correction_stays_good_with_these_refs_and_a_new_master() {
    let (mut flow, old) = two_merges();
    let work = work(&flow);
    commit(&work, LOG, &good());
    for name in NAMES {
        git(&work, &["update-ref", name, &old]);
    }
    let tip = flow.new_master("Cargo.toml", &CARGO.replace("40.7.1", "40.7.2"));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert_eq!(default_commit(&flow), tip);
    assert!(!flow.run.dir.join(RECORD).exists(), "the record stays");
}

// ---------------------------------------------------------------------
// The step between `fix_merge` and `plan`
// ---------------------------------------------------------------------

/// The last part makes the ref of master a link to the run branch. The step
/// must not move that branch.
#[test]
fn a_proof_with_a_bad_correction_goes_to_fix_merge_with_the_cause() {
    let (flow, old) = two_merges();
    let work = work(&flow);
    add_proof(&flow, "fix_merge");
    goes_to_fix_merge(&flow);
    commit(&work, LOG, &half());
    for name in NAMES {
        git(&work, &["update-ref", name, &old]);
        goes_to_fix_merge(&flow);
    }
    let head = git(&work, &["rev-parse", BRANCH]);
    git(&work, &["symbolic-ref", MASTER, BRANCH]);
    goes_to_fix_merge(&flow);
    assert_eq!(git(&work, &["rev-parse", BRANCH]), head);
    assert!(flow.run.dir.join(RECORD).exists(), "no record");
}

/// The bad try before gives the work copy a newer master with no merge. Then
/// `default-commit.txt` must keep the merged commit.
#[test]
fn a_proof_with_a_good_correction_goes_to_the_plan() {
    let (mut flow, old) = two_merges();
    let work = work(&flow);
    let tip = default_commit(&flow);
    flow.new_master("later.txt", "later\n");
    assert!(!flow.alone("take_master"), "a good result");
    assert_eq!(default_commit(&flow), tip);
    commit(&work, LOG, &good());
    for name in NAMES {
        git(&work, &["update-ref", name, &old]);
    }
    let record = flow.run.dir.join(RECORD);
    let lines = fs::read(&record).unwrap();
    add_proof(&flow, "fix_merge");
    let said = text(&gives(&flow, 0).stdout);
    let start = format!("Merged commit: {tip}\n");
    assert!(said.starts_with(&start), "{said}");
    assert!(!record.exists(), "the record stays");

    // A new entry of the build is no fault, also with an earlier record.
    let more = "- First entry.\n- An entry of the build.\n";
    commit(&work, LOG, &good().replace("- First entry.\n", more));
    fs::write(&record, lines).unwrap();
    add_proof(&flow, "build");
    let said = text(&gives(&flow, 0).stdout);
    assert!(said.starts_with(&start), "{said}");
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}

/// Each bad correction adds its commit to the record. Only the commit of the
/// first line has all the texts.
#[test]
fn the_check_before_the_plan_uses_the_first_commit_of_the_record() {
    let (mut flow, _) = two_merges();
    let work = work(&flow);
    commit(&work, LOG, &half());
    assert!(!flow.alone("take_master"), "a good result");
    let record = fs::read_to_string(flow.run.dir.join(RECORD)).unwrap();
    let first = record.lines().next();
    assert_ne!(first, record.lines().next_back(), "one commit: {record}");
    add_proof(&flow, "fix_merge");
    goes_to_fix_merge(&flow);
    commit(&work, LOG, &good());
    gives(&flow, 0);
}

/// The push sends the run branch, so a correction on a different branch
/// corrects nothing. The second `HEAD` has the same commit and no branch.
#[test]
fn a_good_correction_that_is_not_on_the_run_branch_is_bad() {
    let (mut flow, _) = two_merges();
    let work = work(&flow);
    let record = flow.run.dir.join(RECORD);
    git(&work, &["checkout", "--quiet", "-b", "side"]);
    let made = commit(&work, LOG, &good());
    for place in ["side", made.as_str()] {
        git(&work, &["checkout", "--quiet", place]);
        add_proof(&flow, "fix_merge");
        let error = text(&gives(&flow, 1).stderr);
        for part in [PROOF, BRANCH] {
            assert!(error.contains(part), "{place}: no {part}: {error}");
        }
        assert!(record.exists(), "{place}: no record");
        assert!(!flow.alone("take_master"), "{place}: a good result");
        let error = flow.error();
        assert!(error.contains(BRANCH), "{place}: {error}");
        assert!(record.exists(), "{place}: no record");
    }

    // At the limit, a new commit on a different branch does not end the check.
    let lines = fs::read_to_string(&record).unwrap();
    let first = lines.lines().next().unwrap();
    fs::write(&record, format!("{first}\n").repeat(3)).unwrap();
    assert!(!flow.alone("take_master"), "a good result at the limit");
    let error = flow.error();
    assert!(error.contains(BRANCH), "at the limit: {error}");

    // The same correction is good on the run branch.
    git(&work, &["checkout", "--quiet", "codeumbrella/run-1"]);
    git(&work, &["merge", "--quiet", "--ff-only", "side"]);
    fs::write(&record, format!("{first}\n")).unwrap();
    gives(&flow, 0);
    fs::write(&record, format!("{first}\n")).unwrap();
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert!(!record.exists(), "the record stays");
}

/// `HEAD` has the good commit of the run branch, but no branch. The next merge
/// goes to `HEAD`, so the run branch does not get it.
#[test]
fn a_head_with_no_branch_at_the_commit_of_the_run_branch_is_bad() {
    let (mut flow, _) = two_merges();
    let work = work(&flow);
    let made = commit(&work, LOG, &good());
    git(&work, &["checkout", "--quiet", "--detach"]);
    assert_eq!(git(&work, &["rev-parse", BRANCH]), made);
    add_proof(&flow, "fix_merge");
    let error = text(&gives(&flow, 1).stderr);
    for part in [PROOF, BRANCH] {
        assert!(error.contains(part), "no {part}: {error}");
    }
    for count in [2, 3] {
        assert!(!flow.alone("take_master"), "a good result: {count}");
        let error = flow.error();
        assert!(error.contains(BRANCH), "{count}: {error}");
        assert_eq!(errors(&flow), count);
    }

    // After the third error, the same commit is good on the run branch.
    git(&work, &["checkout", "--quiet", "codeumbrella/run-1"]);
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert!(!flow.run.dir.join(RECORD).exists(), "the record stays");
}

/// The run branch has a bad correction, and `HEAD` is on a different branch.
/// The third error stops the run. The person then only changes the branch.
#[test]
fn a_change_of_the_branch_alone_does_not_end_the_check() {
    let (mut flow, _) = two_merges();
    let work = work(&flow);
    commit(&work, LOG, &half());
    git(&work, &["checkout", "--quiet", "-b", "side"]);
    commit(&work, LOG, &good());
    let before = flow.after_yes().len();
    flow.run.state.tries.clear();
    flow.run.state.at = Some("take_master".to_owned());
    flow.go();
    let path = flow.after_yes().split_off(before);
    let [bad, fixed] = [pair("take_master", false), pair("fix_merge", true)];
    assert_eq!(path, [bad.clone(), fixed, bad]);
    flow.stopped_at("take_master");
    let error = flow.error();
    assert!(error.contains(BRANCH), "{error}");
    assert_eq!(errors(&flow), 3);

    git(&work, &["checkout", "--quiet", "codeumbrella/run-1"]);
    assert!(!flow.alone("take_master"), "the check ended");
    shows_the_texts(&flow.error());
    assert_eq!(errors(&flow), 3);

    // A new commit of the person on the run branch ends the check.
    commit(&work, LOG, &log(&[FIRST[1]], &[SECOND[1]]));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert!(!flow.run.dir.join(RECORD).exists(), "the record stays");
}

/// The default branch is `main`, and the version script reads that name. The
/// two steps must correct the ref of `main`, not the one of `master`.
#[test]
fn a_default_branch_with_a_different_name_hides_no_bad_correction() {
    let (mut flow, old) = two_merges();
    let work = work(&flow);
    let main = "refs/remotes/origin/main";
    git(&flow.server, &["branch", "main", "master"]);
    git(&flow.server, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    let own = script().replace("origin/master", "origin/main");
    flow.set_version(&own);
    commit(&work, LOG, &half());
    git(&work, &["update-ref", main, &old]);
    assert!(!flow.alone("take_master"), "a good result");
    shows_the_texts(&flow.error());
    git(&work, &["update-ref", main, &old]);
    add_proof(&flow, "fix_merge");
    goes_to_fix_merge(&flow);
    commit(&work, LOG, &good());
    gives(&flow, 0);
}

/// Each git command of the step and of the script has the walls.
#[test]
fn the_check_before_the_plan_starts_no_fetch() {
    let (flow, _) = two_merges();
    add_proof(&flow, "fix_merge");
    let tools = common::temp_folder("hidden-texts");
    common::put_tool(&tools, "git", GIT);
    let mut command = command(&flow);
    let path = env::var("PATH").unwrap();
    command.env("PATH", format!("{}:{path}", tools.display()));
    let out = common::output(&mut command);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let calls = fs::read_to_string(tools.join("calls")).unwrap();
    assert!(calls.contains(LOG), "the script did not start: {calls}");
    for call in calls.lines() {
        assert!(call.starts_with("none "), "{call}");
        for wall in ["core.fsmonitor=false", "core.hooksPath=/dev/null"] {
            assert!(call.contains(wall), "no {wall}: {call}");
        }
    }
}

/// The exit code 2 stops the run. A script with no look does not start.
#[test]
fn an_error_of_the_check_before_the_plan_stops_the_run() {
    let (flow, _) = two_merges();
    add_proof(&flow, "fix_merge");
    flow.set_version("# two-texts\necho broken >&2\nexit 1\n");
    let error = text(&gives(&flow, 2).stderr);
    assert!(error.contains("broken"), "{error}");
    flow.set_version("exit 3\n");
    gives(&flow, 0);
    fs::remove_file(flow.home().join("set-version")).unwrap();
    gives(&flow, 0);

    flow.set_version(&script());
    let record = flow.run.dir.join(RECORD);
    let lines = fs::read(&record).unwrap();
    fs::write(&record, "").unwrap();
    gives(&flow, 2);
    fs::remove_file(&record).unwrap();
    fs::create_dir(&record).unwrap();
    gives(&flow, 2);
    fs::remove_dir(&record).unwrap();
    fs::write(&record, lines).unwrap();

    // The clean copy does not give the name of the default branch.
    let clean = flow.run.dir.join("clean");
    let default = "refs/remotes/origin/HEAD";
    git(&clean, &["symbolic-ref", "--delete", default]);
    gives(&flow, 2);
    git(&clean, &["symbolic-ref", default, MASTER]);
    goes_to_fix_merge(&flow);

    // Git cannot write the ref of master when a ref is below that name.
    let work = work(&flow);
    let below = format!("{MASTER}/below");
    git(&work, &["update-ref", "-d", MASTER]);
    git(&work, &["update-ref", &below, "HEAD"]);
    gives(&flow, 2);
}

/// Git cannot change the ref of the worker, which hides the first merge.
#[test]
fn a_locked_ref_of_master_hides_no_bad_correction() {
    let (flow, old) = two_merges();
    let work = work(&flow);
    commit(&work, LOG, &half());
    add_proof(&flow, "fix_merge");
    git(&work, &["update-ref", MASTER, &old]);
    let lock = work.join(format!(".git/{MASTER}.lock"));
    fs::write(&lock, "").unwrap();
    gives(&flow, 2);
    assert_eq!(git(&work, &["rev-parse", MASTER]), old);
    fs::remove_file(&lock).unwrap();
    goes_to_fix_merge(&flow);
}

/// The run folder is closed for a write during the step.
#[test]
fn a_record_that_the_step_cannot_remove_stops_the_run() {
    let (flow, _) = two_merges();
    commit(&work(&flow), LOG, &good());
    add_proof(&flow, "fix_merge");
    let set_mode = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(&flow.run.dir, mode).unwrap();
    };
    set_mode(0o555);
    let out = common::output(&mut command(&flow));
    set_mode(0o755);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert!(flow.run.dir.join(RECORD).exists(), "no record");
    gives(&flow, 0);
}
