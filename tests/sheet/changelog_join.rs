//! Tests of the step `join_master` for two runs that each add a line to
//! `CHANGELOG.md`. The version script and the file `.gitattributes` are the
//! ones of this project. The git folders are actual ones. No worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{World, git};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const BRANCH: &str = "codeumbrella/run-3";
const MASTER: &str = "refs/remotes/origin/master";
const TOP: &str = "## [Unreleased]\n\n";

/// The changelog of master before the two runs. Its version is 40.7.1.
const START: &str = "# Changelog

## [Unreleased]

### Fixed

- Before.
- Kept.

## [40.7.0] - 2026-12-01

### Added

- One.

[Unreleased]: https://github.com/blueman82/codeumbrella/compare/v40.7.0...master

[40.7.0]: https://github.com/blueman82/codeumbrella/releases/tag/v40.7.0
";

/// Master and the branch of the run, at the same commit.
fn two_branches() -> World {
    let world = World::new();
    let root = Path::new(ROOT);
    let script = world.project.join(".codeumbrella/set-version");
    fs::copy(root.join("scripts/set-version"), script).unwrap();
    let start = world.change("master", |copy| {
        let attributes = root.join(".gitattributes");
        fs::copy(attributes, copy.join(".gitattributes")).unwrap();
        let own = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";
        fs::write(copy.join("Cargo.toml"), own).unwrap();
        fs::write(copy.join("Cargo.lock"), own).unwrap();
        for name in [".claude-plugin", ".codex-plugin"] {
            let folder = copy.join(name);
            fs::create_dir_all(&folder).unwrap();
            let text = "{\n  \"version\": \"40.7.1\"\n}\n";
            fs::write(folder.join("plugin.json"), text).unwrap();
        }
        fs::write(copy.join(LOG), START).unwrap();
    });
    let origin = world.base.join("origin.git");
    git(&origin, &["branch", BRANCH, &start]);
    world
}

/// One run changes the changelog and sets its version. `name` is its work.
fn work(world: &World, branch: &str, name: &str, [from, to]: [&str; 2]) {
    world.change(branch, |copy| {
        git(copy, &["config", "user.name", "t"]);
        git(copy, &["config", "user.email", "t@t"]);
        git(copy, &["update-ref", MASTER, "HEAD"]);
        let path = copy.join(LOG);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "no {from}: {text}");
        fs::write(path, text.replacen(from, to, 1)).unwrap();
        git(copy, &["commit", "--quiet", "-a", "-m", "a line"]);
        let mut command = Command::new("sh");
        command.arg(Path::new(ROOT).join("scripts/set-version"));
        command.arg(copy);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let out = common::output(&mut command);
        assert!(out.status.success(), "{out:?}");
        fs::write(copy.join(name), "work\n").unwrap();
    });
}

/// Starts `join_master` for the run, after its push.
fn join(world: &World) -> Result<String, String> {
    world.notebook("run-3", &json!({"task": "A usual task."}));
    let run = world.run("run-3");
    let head = world.tip(BRANCH);
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.step("join_master", "run-3")
}

/// The headings and the entries of the run branch, with no dates.
fn lines(world: &World) -> Vec<String> {
    let name = format!("{BRANCH}:{LOG}");
    let text = git(&world.base.join("origin.git"), &["show", &name]);
    let all = text.lines().filter(|line| line.starts_with(['#', '-']));
    all.map(|line| line.split(" - ").next().unwrap().to_owned())
        .collect()
}

/// The two runs have the same version number and the same new heading.
#[test]
fn join_master_merges_two_runs_that_each_add_a_changelog_line() {
    let world = two_branches();
    let run = ["- Before.", "- Run.\n- Before."];
    work(&world, BRANCH, "run.txt", run);
    let other = ["- Before.", "- Other.\n- Before."];
    work(&world, "master", "other.txt", other);
    join(&world).unwrap();
    let want = [
        "# Changelog",
        "## [Unreleased]",
        "### Fixed",
        "- Run.",
        "## [40.7.2]",
        "### Fixed",
        "- Other.",
        "## [40.7.1]",
        "### Fixed",
        "- Before.",
        "- Kept.",
        "## [40.7.0]",
        "### Added",
        "- One.",
    ];
    assert_eq!(lines(&world), want);
}

#[test]
fn join_master_does_not_bring_a_removed_entry_back() {
    let world = two_branches();
    let run = ["- Before.\n", "- Run.\n"];
    work(&world, BRANCH, "run.txt", run);
    let other = ["- Before.", "- Other.\n- Before."];
    work(&world, "master", "other.txt", other);
    join(&world).unwrap();
    let want = [
        "# Changelog",
        "## [Unreleased]",
        "### Fixed",
        "- Run.",
        "## [40.7.2]",
        "### Fixed",
        "- Other.",
        "## [40.7.1]",
        "### Fixed",
        "- Kept.",
        "## [40.7.0]",
        "### Added",
        "- One.",
    ];
    assert_eq!(lines(&world), want);
}

/// The merge has no `conflict` here. The version script makes the step bad.
#[test]
fn join_master_stays_bad_for_two_different_corrections_of_one_entry() {
    let world = two_branches();
    let run = ["- Before.", "- Before, run."];
    work(&world, BRANCH, "run.txt", run);
    let other = ["- Before.", "- Before, other."];
    work(&world, "master", "other.txt", other);
    let head = world.tip(BRANCH);
    let error = join(&world).unwrap_err();
    assert!(error.contains("set-version gave an error"), "{error}");
    assert!(error.contains("two different changes"), "{error}");
    assert_eq!(world.tip(BRANCH), head, "the branch moved");
}

/// The run has 40.8.0 and master has 40.7.2. The changelog is correct after
/// that merge too. `version_join.rs` tests the version files.
#[test]
fn join_master_merges_two_runs_with_different_version_numbers() {
    let world = two_branches();
    let run = [TOP, "## [Unreleased]\n\n### Added\n\n- Run.\n\n"];
    work(&world, BRANCH, "run.txt", run);
    let other = ["- Before.", "- Other.\n- Before."];
    work(&world, "master", "other.txt", other);
    join(&world).unwrap();
    let want = [
        "# Changelog",
        "## [Unreleased]",
        "### Added",
        "- Run.",
        "## [40.7.2]",
        "### Fixed",
        "- Other.",
        "## [40.7.1]",
        "### Fixed",
        "- Before.",
        "- Kept.",
        "## [40.7.0]",
        "### Added",
        "- One.",
    ];
    assert_eq!(lines(&world), want);
}
