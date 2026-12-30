//! A test of the step `join_master` with the script `scripts/set-version` of
//! this project. The git folders are actual ones. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{World, git};
use serde_json::json;
use std::fs;
use std::path::Path;

const BRANCH: &str = "codeumbrella/run-3";
const PAGE: &str = "docs/decisions.md";
const FILES: &str = "Cargo.toml Cargo.lock .claude-plugin/plugin.json .codex-plugin/plugin.json";

/// The step accepts the moved line of the changelog, but not a new number. So
/// the run goes to `take_master`, and all checkers look at the number.
#[test]
fn join_master_refuses_only_the_new_number_of_a_decision() {
    let world = World::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = world.project.join(".codeumbrella/set-version");
    fs::copy(root.join("scripts/set-version"), script).unwrap();
    let union = "docs/decisions.md merge=union\n";
    world.commit("master", ".gitattributes", union);
    world.commit("master", PAGE, "# Decisions\n");
    let log = "## [Unreleased]\n\n### Fixed\n\n- One.\n";
    world.commit("master", "CHANGELOG.md", log);
    let start = world.change("master", |copy| {
        for name in FILES.split(' ') {
            let path = copy.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::copy(root.join(name), path).unwrap();
        }
    });
    git(&world.base.join("origin.git"), &["branch", BRANCH, &start]);
    world.notebook("run-3", &json!({"task": "A usual task."}));
    let text = |name: &str| format!("# Decisions\n\n## D2. {name}\n\nBy {name}.\n");
    let head = world.commit(BRANCH, PAGE, &text("The run"));
    let run = world.run("run-3");
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.commit("master", PAGE, &text("Master"));
    let error = world.step("join_master", "run-3").unwrap_err();
    let want = format!("that are not version files: {PAGE}\n");
    assert!(error.contains(&want), "{error}");
    assert_eq!(world.tip(BRANCH), head, "the branch moved");
}
