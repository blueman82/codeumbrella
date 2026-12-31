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

/// The step accepts the moved line of the changelog and the new number of the
/// decision. So the run does not go to `take_master`.
#[test]
fn join_master_accepts_the_new_number_of_a_decision() {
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
    let origin = world.base.join("origin.git");
    git(&origin, &["branch", BRANCH, &start]);
    world.notebook("run-3", &json!({"task": "A usual task."}));
    let text = |name: &str| format!("# Decisions\n\n## D2. {name}\n\nBy {name}.\n");
    let head = world.commit(BRANCH, PAGE, &text("The run"));
    let run = world.run("run-3");
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.commit("master", PAGE, &text("Master"));
    world.step("join_master", "run-3").unwrap();
    let have = git(&origin, &["show", &format!("{BRANCH}:{PAGE}")]);
    let want = text("Master") + "\n## D3. The run\n\nBy The run.";
    assert_eq!(have, want);
}
