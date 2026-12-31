//! Tests of the shared setups of this target. The way to the PR question
//! runs one time for all merge tests. Each test then gets its own copy of
//! that run. The helper `Flow` is in `merge_head.rs`. Other files make their
//! git project one time in the same way.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{TRIAL, World};
use crate::merge_checks::{base, merged, ready, waits};
use crate::merge_head::{Flow, commit, git};
use crate::{approved_tests, copy_repairs, copy_tests, goal_end, outdated_test};

use std::fs;
use std::path::{Path, PathBuf};

/// The start of the folder name of each `Flow`.
const START: &str = "cu-merge-";

/// The start of the folder name of each `World` of `conductor.rs`.
const WORLD_START: &str = "cu-g-";

/// The simulated commands of `ready`.
const TOOLS: [&str; 5] = ["gh", "gh-flow", "git", "sleep", "date"];

/// The work copy in the folder of `approved_tests::World`.
const WORK: &str = "project/.codeumbrella/runs/run-1/work";

/// Checks two copies of one setup. Each has its own clean work copy. A
/// commit in the first one does not show in the second one. `count` tells
/// how many times the setup ran.
fn one_setup(name: &str, works: [&Path; 2], count: u32) {
    assert_eq!(count, 1, "{name}");
    let [first, second] = works;
    assert_ne!(first, second, "{name}");
    for work in works {
        let status = git(work, &["status", "--porcelain"]);
        assert_eq!(status, "", "{name}");
    }
    let before = git(second, &["rev-parse", "HEAD"]);
    let made = commit(first, "only-here.txt", "x\n");
    assert_ne!(made, before, "{name}");
    let after = git(second, &["rev-parse", "HEAD"]);
    assert_eq!(after, before, "{name}");
}

/// Checks two copies of one `World` of `conductor.rs`. Each has its own
/// server. A commit on `branch` of the first one does not show in the second
/// one. `count` tells how many times the setup ran.
fn one_world(name: &str, worlds: [&World; 2], branch: &str, count: u32) {
    assert_eq!(count, 1, "{name}");
    let [first, second] = worlds;
    assert_ne!(first.base.path(), second.base.path(), "{name}");
    for world in worlds {
        let url = git(&world.project, &["remote", "get-url", "origin"]);
        let own = world.base.join("origin.git");
        assert_eq!(url, own.display().to_string(), "{name}");
        let args = ["status", "--porcelain", "--untracked-files=no"];
        assert_eq!(git(&world.project, &args), "", "{name}");
        names_only_itself(&world.base);
    }
    let before = second.tip(branch);
    assert_ne!(before, "", "{name}: no branch {branch}");
    let made = first.commit(branch, "only-here.txt", "x\n");
    assert_eq!(first.tip(branch), made, "{name}");
    assert_eq!(second.tip(branch), before, "{name}");
}

/// Checks that no plain file of a `World` names the folder of a different
/// one.
fn names_only_itself(top: &Path) {
    let own = top.file_name().unwrap().to_str().unwrap();
    assert!(own.starts_with(WORLD_START), "{own}");
    let all = files(top);
    assert!(!all.is_empty(), "no file in {own}");
    for path in all {
        let bytes = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        let bad = names_a_folder(&text, WORLD_START, own);
        assert!(!bad, "{}", path.display());
    }
}

/// Each plain file in a folder and in its folders.
fn files(top: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut todo = vec![top.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let entry = entry.unwrap();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                todo.push(entry.path());
            } else if kind.is_file() {
                found.push(entry.path());
            }
        }
    }
    found
}

/// Tells if a text names the folder of a `Flow` that is not `own`.
fn names_a_different_folder(text: &str, own: &str) -> bool {
    names_a_folder(text, START, own)
}

/// Tells if a text names a folder with this start that is not `own`.
fn names_a_folder(text: &str, start: &str, own: &str) -> bool {
    text.match_indices(start).any(|(at, _)| {
        let rest = text[at..].strip_prefix(own);
        // The name `cu-merge-7-10` also starts with `cu-merge-7-1`.
        rest.is_none_or(|r| r.starts_with(|c: char| c.is_ascii_digit()))
    })
}

#[test]
fn the_check_finds_the_name_of_a_different_folder() {
    let own = "cu-merge-7-1";
    for good in ["", "no name", "/t/cu-merge-7-1/server.git\n"] {
        assert!(!names_a_different_folder(good, own), "{good}");
    }
    for bad in ["/t/cu-merge-7-2/x", "cu-merge-7-1 cu-merge-7-10"] {
        assert!(names_a_different_folder(bad, own), "{bad}");
    }
}

#[test]
fn the_way_to_the_question_runs_one_time() {
    let first = ready();
    let second = ready();
    assert_ne!(base(&first), base(&second));
    for flow in [&first, &second] {
        waits(flow);
        assert_eq!(flow.tip(), flow.pushed());
        // The steps before the question count in each copy.
        assert_eq!(flow.count("build"), 1);
    }
    assert_eq!(Flow::full_setups(), 1);
}

/// Each `Flow` has links to the same files of the simulated commands. The
/// paths of a test come from values of the environment.
#[test]
fn two_copies_have_the_same_simulated_commands() {
    let bins = [ready(), ready()].map(|flow| {
        let bin = base(&flow).join("bin");
        TOOLS.map(|name| fs::canonicalize(bin.join(name)).expect(name))
    });
    assert_eq!(bins[0], bins[1]);
}

#[test]
fn the_setup_of_outdated_test_runs_one_time() {
    let first = outdated_test::World::new();
    let second = outdated_test::World::new();
    let count = outdated_test::World::full_setups();
    one_setup("outdated_test", [&first.work, &second.work], count);
}

#[test]
fn the_setup_of_copy_tests_runs_one_time() {
    let first = copy_tests::world();
    let second = copy_tests::world();
    let count = copy_tests::full_setups();
    one_setup("copy_tests", [&first.work, &second.work], count);
}

#[test]
fn the_setup_of_copy_repairs_runs_one_time() {
    let first = copy_repairs::world();
    let second = copy_repairs::world();
    let count = copy_repairs::full_setups();
    one_setup("copy_repairs", [&first.work, &second.work], count);
}

#[test]
fn the_setup_of_approved_tests_runs_one_time() {
    let first = approved_tests::World::new();
    let second = approved_tests::World::new();
    let count = approved_tests::World::full_setups();
    let works = [first.base.join(WORK), second.base.join(WORK)];
    one_setup("approved_tests", [&works[0], &works[1]], count);
}

#[test]
fn the_setup_of_conductor_runs_one_time() {
    let first = World::new();
    let second = World::new();
    let count = World::full_setups();
    one_world("conductor", [&first, &second], "master", count);
}

#[test]
fn the_setup_of_a_tested_goal_runs_one_time() {
    let first = World::tested();
    let second = World::tested();
    let count = World::full_tested();
    one_world("tested", [&first, &second], TRIAL, count);
}

#[test]
fn the_setup_of_goal_end_runs_one_time() {
    let first = goal_end::goal();
    let second = goal_end::goal();
    let count = goal_end::full_setups();
    one_world("goal_end", [&first, &second], TRIAL, count);
}

#[test]
fn no_file_of_a_copy_names_the_folder_of_a_different_copy() {
    for _ in 0..2 {
        let flow = ready();
        let top = base(&flow);
        let own = top.file_name().unwrap().to_str().unwrap();
        assert!(own.starts_with(START), "{own}");
        let all = files(&top);
        assert!(all.len() > 20, "only {} files", all.len());
        for path in all {
            let bytes = fs::read(&path).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            let bad = names_a_different_folder(&text, own);
            assert!(!bad, "{}", path.display());
        }
    }
}

#[test]
fn a_merge_in_one_copy_does_not_change_a_different_copy() {
    let mut first = ready();
    let mut second = ready();
    let before = second.pushed();
    first.yes();
    merged(&first);
    waits(&second);
    second.wrote_nothing();
    assert_eq!(second.merges(), Vec::<String>::new());
    assert_eq!(second.merge_calls(), 0);
    assert_eq!(second.record(), None);
    assert_eq!(second.pushed(), before);
    assert_eq!(second.tip(), before);
    second.yes();
    merged(&second);
}
