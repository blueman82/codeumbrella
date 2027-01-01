//! Tests of the links in the folder `approved-rules` of a run folder. Actual
//! git folders, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{GOAL, World, git};

use std::fs;

/// A commit has the links `S -> .`, `s -> d` and `e -> s/..`. On a disk with
/// one path for `S` and `s`, the link `e` would go to the run folder. This is
/// a wall: no link of `approved-rules` goes out of that folder.
#[test]
fn a_link_of_the_approved_rules_does_not_go_out_of_the_folder() {
    let world = World::new();
    world.commit("master", "d/f", "a file\n");
    let dir = &world.project;
    git(dir, &["pull", "--quiet", "origin", "master"]);
    // Such names go only into the index, because the disk can refuse them.
    let blob = world.base.join("blob");
    let file = blob.display().to_string();
    for (name, to) in [("S", "."), ("s", "d"), ("e", "s/..")] {
        fs::write(&blob, to).unwrap();
        let id = git(dir, &["hash-object", "-w", "--no-filters", &file]);
        let entry = format!("120000,{id},{name}");
        git(dir, &["update-index", "--add", "--cacheinfo", &entry]);
    }
    git(dir, &["commit", "--quiet", "-m", "links"]);
    world.step("copy_goal", GOAL).unwrap();
    let run = world.run(GOAL);
    let top = run.join("approved-rules");
    let real = fs::canonicalize(&top).unwrap();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                todo.push(path);
            } else if kind.is_symlink() {
                let to = fs::canonicalize(&path).unwrap();
                assert!(to.starts_with(&real), "{}", path.display());
            }
        }
    }
    assert!(
        !top.join("e/state.json").exists(),
        "a file of the run folder"
    );
    assert_eq!(fs::read_to_string(top.join("d/f")).unwrap(), "a file\n");
}
