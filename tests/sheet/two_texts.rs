//! Tests of the default sheet for two texts of one entry of `CHANGELOG.md`.
//! The step `take_master` finds them with the version script of this project
//! and sends the run to `fix_merge`. The git folders are actual ones. The
//! simulated builder changes no file, so the tests make its commits.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, TASK, TRIAL, World};
use crate::merge_head::{Flow, commit, git, good, pair};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const CARGO: &str = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";

/// The step between a bad `fix_merge` and `plan`.
const STEP: &str = "look_for_outdated_test";

/// The record of the errors in the run folder.
const RECORD: &str = "two-texts";

/// The entry of the base, of the run and of master, from a merge of this
/// project.
const BASE: &str =
    "A list and the box for the cause of a no are not on top of each other on the phone.";
const ONE: &str = "On the phone, the box for the cause of a no is not on top of a list.";
const TWO: &str = "On the phone, a list and the box for the cause of a no do not overlap.";

/// The text of a builder for the two texts.
const DECIDED: &str = "On the phone, a list and the box for the cause of a no have two positions.";

/// The changelog with these lines between two entries.
fn log(lines: &str) -> String {
    let site = "https://github.com/blueman82/codeumbrella";
    let old = "## [40.7.0] - 2026-12-01\n\n### Fixed\n\n";
    let entries = format!("- First entry.\n{lines}- Last entry.\n\n");
    let next = format!("[Unreleased]: {site}/compare/v40.7.0...master\n\n");
    let end = format!("[40.7.0]: {site}/releases/tag/v40.7.0\n");
    format!("# Changelog\n\n## [Unreleased]\n\n{old}{entries}{next}{end}")
}

/// The changelog with this entry between two others.
fn with(entry: &str) -> String {
    log(&format!("- {entry}\n"))
}

fn script() -> String {
    fs::read_to_string(Path::new(ROOT).join("scripts/set-version")).unwrap()
}

fn work(flow: &Flow) -> PathBuf {
    flow.run.dir.join("work")
}

/// The commit and the open changes of the work copy.
fn state(flow: &Flow) -> [String; 2] {
    let look = [["rev-parse", "HEAD"], ["status", "--porcelain"]];
    look.map(|ask| git(&work(flow), &ask))
}

/// The run corrected the entry. Master has the entry of the base.
fn corrected() -> Flow {
    let mut flow = Flow::at_approval();
    flow.set_version(&script());
    flow.new_master("Cargo.toml", CARGO);
    flow.new_master(LOG, &with(BASE));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    commit(&work(&flow), LOG, &with(ONE));
    flow
}

/// The run and master corrected the entry with two texts.
fn two_texts() -> Flow {
    let flow = corrected();
    flow.new_master(LOG, &with(TWO));
    flow
}

/// Goes on at `take_master` with new tries. Gives the new log lines.
fn go_on(flow: &mut Flow) -> Vec<(String, bool)> {
    let before = flow.after_yes().len();
    flow.run.state.tries.clear();
    flow.run.state.at = Some("take_master".to_owned());
    flow.go();
    flow.after_yes().split_off(before)
}

/// The error of the run has the entry and the two texts.
fn shows_the_texts(error: &str) {
    for text in [BASE, ONE, TWO] {
        assert!(error.contains(text), "no {text}: {error}");
    }
}

/// The path of a run whose builder corrects nothing.
fn two_tries() -> Vec<(String, bool)> {
    vec![
        pair("take_master", false),
        pair("fix_merge", true),
        pair("take_master", false),
        pair("fix_merge", true),
        pair("take_master", false),
    ]
}

// ---------------------------------------------------------------------
// The path to the builder and the limit
// ---------------------------------------------------------------------

#[test]
fn two_texts_go_to_the_builder_two_times_and_then_to_the_person() {
    let mut flow = two_texts();
    let learned = flow.count("learn");
    assert_eq!(go_on(&mut flow), two_tries());
    flow.stopped_at("take_master");
    shows_the_texts(&flow.error());
    assert_eq!(flow.count("fix_merge"), 2);
    assert_eq!(flow.count("learn"), learned);
    // With no new commit, the same stop comes again and no builder starts.
    assert_eq!(go_on(&mut flow), [pair("take_master", false)]);
    flow.stopped_at("take_master");
    shows_the_texts(&flow.error());
    assert_eq!(flow.count("fix_merge"), 2);
    // The person can also remove the entry.
    commit(&work(&flow), LOG, &log(""));
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}

#[test]
fn a_correction_of_the_builder_is_good_for_take_master() {
    let mut flow = two_texts();
    assert!(!flow.alone("take_master"), "a good result");
    shows_the_texts(&flow.error());
    commit(&work(&flow), LOG, &with(DECIDED));
    let before = state(&flow);
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    assert_eq!(state(&flow), before);
    assert!(!flow.run.dir.join(RECORD).exists(), "the record stays");
}

/// Master gets one more entry while the builder works. That entry is not a
/// change of the builder.
#[test]
fn a_new_entry_of_master_does_not_make_the_correction_bad() {
    let mut flow = two_texts();
    assert!(!flow.alone("take_master"), "a good result");
    commit(&work(&flow), LOG, &with(DECIDED));
    let top = "## [Unreleased]\n\n";
    let new = format!("{top}### Fixed\n\n- A new entry.\n\n");
    let later = with(TWO).replace(top, &new);
    flow.new_master(LOG, &later);
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    let text = fs::read_to_string(work(&flow).join(LOG)).unwrap();
    for entry in ["- A new entry.\n", DECIDED] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}: {text}");
    }
}

#[test]
fn a_correction_that_removes_an_entry_goes_to_the_builder_again() {
    let bad = [log(""), with(DECIDED).replace("- First entry.\n", "")];
    for text in bad {
        let mut flow = two_texts();
        assert!(!flow.alone("take_master"), "a good result");
        commit(&work(&flow), LOG, &text);
        assert!(!flow.alone("take_master"), "a good result: {text}");
        shows_the_texts(&flow.error());
        commit(&work(&flow), LOG, &with(DECIDED));
        assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    }
}

/// Conflicts used the other tries. The stop also shows the texts.
#[test]
fn the_last_try_of_take_master_shows_the_two_texts() {
    let mut flow = two_texts();
    let sheet = common::default_sheet();
    let max = sheet.step("take_master").unwrap().max_tries.unwrap();
    let file = flow.run.dir.join("history-take_master.jsonl");
    let line = json!({"number": max, "faults": [], "cycle": 1, "log": 0});
    fs::write(file, format!("{line}\n")).unwrap();
    assert_eq!(go_on(&mut flow), [pair("take_master", false)]);
    flow.stopped_at("take_master");
    shows_the_texts(&flow.error());
    assert_eq!(flow.count("fix_merge"), 0);
}

/// Without the record, no step can check the correction.
#[test]
fn a_record_that_the_step_cannot_write_stops_the_run() {
    let mut flow = two_texts();
    fs::create_dir(flow.run.dir.join(RECORD)).unwrap();
    assert_eq!(go_on(&mut flow), [pair("take_master", false)]);
    flow.stopped_at("take_master");
    assert_eq!(flow.count("fix_merge"), 0);
}

/// `join_master` finds the two texts after the yes. The checkers and the
/// question come again.
#[test]
fn two_texts_after_the_yes_bring_the_question_again() {
    let mut flow = corrected();
    flow.run.state.at = Some("take_master".to_owned());
    flow.go();
    flow.waits_at_approval();
    let checks = flow.count("check_tests");
    flow.new_master(LOG, &with(TWO));
    flow.yes();
    let mut path = vec![pair("same_master", false), pair("join_master", false)];
    path.extend(two_tries());
    assert_eq!(flow.after_yes(), path);
    flow.stopped_at("take_master");
    commit(&work(&flow), LOG, &with(DECIDED));
    let path = go_on(&mut flow);
    flow.waits_at_approval();
    assert_eq!(path[..1], good(&["take_master"]));
    assert_eq!(flow.count("check_tests"), checks + 1);
    assert_eq!(flow.merge_calls(), 0);
}

// ---------------------------------------------------------------------
// The branches and the config of the work copy
// ---------------------------------------------------------------------

/// The first record comes from the merges, which are at `HEAD`. Each next one
/// comes from the run branch. The error tells the next step.
#[test]
fn the_first_line_of_the_record_is_the_commit_of_head() {
    let mut flow = two_texts();
    let work = work(&flow);
    git(&work, &["checkout", "--quiet", "-b", "side"]);
    assert!(!flow.alone("take_master"), "a good result");
    let head = git(&work, &["rev-parse", "HEAD"]);
    let own = git(&work, &["rev-parse", "codeumbrella/run-1"]);
    assert_ne!(head, own);
    let read = || fs::read_to_string(flow.run.dir.join(RECORD)).unwrap();
    assert_eq!(read(), format!("{head}\n"));
    assert!(!flow.alone("take_master"), "a good result on a side branch");
    let error = flow.error();
    let next = "a checkout of codeumbrella/run-1";
    assert!(error.contains(next), "{error}");
    let lines = fs::read_to_string(flow.run.dir.join(RECORD)).unwrap();
    assert_eq!(lines, format!("{head}\n{own}\n"));
}

/// The fetch writes the two names. The step refuses a symbolic ref there and
/// does not remove it. After the next step of the error, the run goes on.
#[test]
fn a_symbolic_ref_at_a_name_of_the_fetch_moves_no_branch() {
    let names = [
        "refs/remotes/origin/master",
        "refs/remotes/origin/codeumbrella/run-1",
    ];
    for name in names {
        let mut flow = corrected();
        let work = work(&flow);
        let first = git(&work, &["rev-list", "--max-parents=0", "HEAD"]);
        git(&work, &["branch", "keep", &first]);
        git(&work, &["symbolic-ref", name, "refs/heads/keep"]);
        flow.new_master("later.txt", "later\n");
        assert!(!flow.alone("take_master"), "{name}: a good result");
        let error = flow.error();
        let next = format!("symbolic-ref --delete {name}");
        for part in [next.as_str(), "codeumbrella resume run-1"] {
            assert!(error.contains(part), "no {part}: {error}");
        }
        assert_eq!(git(&work, &["symbolic-ref", name]), "refs/heads/keep");
        assert_eq!(git(&work, &["rev-parse", "keep"]), first, "{name}");

        // The person copies the full command from the error.
        let from = error.find("git -c").expect("no full command");
        let to = error.find(&next).unwrap() + next.len();
        let mut command = Command::new("sh");
        command.args(["-c", &error[from..to]]);
        command.current_dir(flow.home().parent().unwrap());
        let out = common::output(&mut command);
        assert!(out.status.success(), "{error}: {out:?}");
        assert!(flow.alone("take_master"), "{name}: {}", flow.run.state.note);
        assert_eq!(git(&work, &["rev-parse", "keep"]), first, "{name}");
    }
}

/// The step before the plan starts the script with no sandbox too.
#[test]
fn a_refused_config_starts_no_script_before_the_plan() {
    let mut flow = two_texts();
    assert!(!flow.alone("take_master"), "a good result");
    flow.set_version("# two-texts\n: > \"${0%/*}/script-ran\"\n");
    let ran = flow.home().join("script-ran");
    git(&work(&flow), &["config", "filter.x.clean", "cat"]);
    flow.fail_fix_merge("Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2");
    flow.run.state.tries.clear();
    flow.run.state.at = Some("fix_merge".to_owned());
    flow.go();
    flow.stopped_at(STEP);
    let error = flow.error();
    assert!(error.contains("filter.x.clean"), "{error}");
    assert!(!ran.exists(), "the script of the project ran");

    git(&work(&flow), &["config", "--unset", "filter.x.clean"]);
    assert!(flow.alone(STEP), "{}", flow.run.state.note);
    assert!(ran.exists(), "the script did not start");
}

// ---------------------------------------------------------------------
// The behaviour of today. These tests are good before the code.
// ---------------------------------------------------------------------

/// The look has an error here. The step `set_version` shows it later.
#[test]
fn a_different_error_of_the_script_starts_no_builder() {
    let mut flow = two_texts();
    flow.new_master("Cargo.toml", "no version\n");
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}

#[test]
fn an_own_version_script_does_not_start_in_take_master() {
    let mut flow = two_texts();
    flow.set_version("touch \"${0%/*}/script-ran\"\nexit 3\n");
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    let ran = flow.home().join("script-ran");
    assert!(!ran.exists(), "the script of the project ran");
}

#[test]
fn a_project_with_no_version_script_has_a_good_take_master() {
    let mut flow = two_texts();
    fs::remove_file(flow.home().join("set-version")).unwrap();
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}

// ---------------------------------------------------------------------
// A run of a goal
// ---------------------------------------------------------------------

/// A goal with a trial branch and the version script of this project.
fn goal() -> World {
    let world = World::new();
    let path = world.project.join(".codeumbrella/set-version");
    fs::write(path, script()).unwrap();
    world.change("master", |copy| {
        let rules = Path::new(ROOT).join(".gitattributes");
        fs::copy(rules, copy.join(".gitattributes")).unwrap();
        for name in ["Cargo.toml", "Cargo.lock"] {
            fs::write(copy.join(name), CARGO).unwrap();
        }
        for name in [".claude-plugin", ".codex-plugin"] {
            let folder = copy.join(name);
            fs::create_dir_all(&folder).unwrap();
            let text = "{\n  \"version\": \"40.7.1\"\n}\n";
            fs::write(folder.join("plugin.json"), text).unwrap();
        }
        fs::write(copy.join(LOG), with(BASE)).unwrap();
    });
    world.step("open_trial", GOAL).unwrap();
    world
}

/// Puts the changelog with this entry on a branch of the server.
fn changes(world: &World, branch: &str, entry: &str) {
    world.change(branch, |copy| {
        fs::write(copy.join(LOG), with(entry)).unwrap();
    });
}

/// A known limit: no step of a task run of a goal starts the version script.
#[test]
fn a_task_run_of_a_goal_keeps_the_two_texts() {
    let world = goal();
    world.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
    world.step("copy", TASK).unwrap();
    let work = world.run(TASK).join("work");
    let own = format!("codeumbrella/{TASK}");
    git(&work, &["checkout", "--quiet", "-B", &own]);
    commit(&work, LOG, &with(ONE));
    changes(&world, TRIAL, TWO);
    world.step("take_master", TASK).unwrap();
    let text = fs::read_to_string(work.join(LOG)).unwrap();
    assert!(text.contains(ONE) && text.contains(TWO), "{text}");
}

/// A known limit: the merge of a task puts the two texts into the trial branch
/// as one usual commit. The version script finds no merge with two texts.
#[test]
fn copy_trial_keeps_the_two_texts_of_a_task() {
    let world = goal();
    world.commit(TRIAL, LOG, &log(&format!("- {ONE}\n- {TWO}\n")));
    world.step("copy_trial", GOAL).unwrap();
    let work = world.run(GOAL).join("work");
    let text = fs::read_to_string(work.join(LOG)).unwrap();
    assert!(text.contains(ONE) && text.contains(TWO), "{text}");
}

/// The trial branch and the default branch give the entry two texts.
#[test]
fn copy_trial_stops_the_goal_and_shows_the_two_texts() {
    let world = goal();
    changes(&world, TRIAL, ONE);
    changes(&world, "master", TWO);
    let tip = world.tip(TRIAL);
    let error = world.step("copy_trial", GOAL).unwrap_err();
    shows_the_texts(&error);
    assert_eq!(world.tip(TRIAL), tip, "the trial branch moved");
}
