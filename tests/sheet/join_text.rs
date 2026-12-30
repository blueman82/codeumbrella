//! Tests of the step `join_master` for a `CHANGELOG.md` that only the version
//! script repaired. The default branch alone has no changelog line to move.
//! The git folders are actual ones. No worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{World, git};
use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const SCRIPT: &str = ".codeumbrella/set-version";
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

/// The two entries of master below the heading of their version.
const PLACED: &str = "## [40.7.1] - 2026-12-02\n\n### Fixed\n\n- Before.";

/// The headings and the entries after a good merge with three new entries.
const WANT: [&str; 13] = [
    "# Changelog",
    "## [Unreleased]",
    "### Fixed",
    "- Run.",
    "- Other 1.",
    "- Other 2.",
    "## [40.7.1]",
    "### Fixed",
    "- Before.",
    "- Kept.",
    "## [40.7.0]",
    "### Added",
    "- One.",
];

/// A version script of a project. It adds a line only to the joined copy.
const ADDS: &str = r#"set -e
cd "$1"
[ -f run.txt ] || exit 0
echo "- A line of the script." >> CHANGELOG.md
git commit --quiet -a -m Version
"#;

/// A version script of a project. It removes the entry of the run.
const REMOVES: &str = r#"set -e
cd "$1"
[ -f run.txt ] || exit 0
grep -v "^- Run[.]" CHANGELOG.md > new.txt
mv new.txt CHANGELOG.md
git commit --quiet -a -m Version
"#;

/// The changelog of master with a heading for version 40.7.1.
fn placed() -> String {
    START.replacen("### Fixed\n\n- Before.", PLACED, 1)
}

/// The two new entries of the default branch, below `Unreleased`.
fn two_entries() -> String {
    format!("{TOP}### Fixed\n\n- Other 1.\n- Other 2.\n\n")
}

/// Replaces a text of the changelog in a copy one time.
fn edit(copy: &Path, [from, to]: [&str; 2]) {
    let path = copy.join(LOG);
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "no {from}: {text}");
    fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// Master and the branch of the run, at the same commit.
fn two_branches(start: &str) -> World {
    let world = World::new();
    let root = Path::new(ROOT);
    let script = world.project.join(SCRIPT);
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
        fs::write(copy.join(LOG), start).unwrap();
    });
    let origin = world.base.join("origin.git");
    git(&origin, &["branch", BRANCH, &start]);
    world
}

/// The run changes the changelog and sets its version.
fn run_changes(world: &World, change: [&str; 2]) {
    world.change(BRANCH, |copy| {
        git(copy, &["config", "user.name", "t"]);
        git(copy, &["config", "user.email", "t@t"]);
        git(copy, &["update-ref", MASTER, "HEAD"]);
        edit(copy, change);
        git(copy, &["commit", "--quiet", "-a", "-m", "a line"]);
        let mut command = Command::new("sh");
        command.arg(Path::new(ROOT).join("scripts/set-version"));
        command.arg(copy);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let out = common::output(&mut command);
        assert!(out.status.success(), "{out:?}");
        fs::write(copy.join("run.txt"), "work\n").unwrap();
    });
}

/// A PR by hand changes only the changelog of the default branch.
fn hand_changes(world: &World, change: [&str; 2]) {
    world.change("master", |copy| edit(copy, change));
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

/// Each side adds the heading `Fixed`, and the script makes one of the two.
#[test]
fn join_master_accepts_a_second_part_heading_that_the_script_removed() {
    let world = two_branches(&placed());
    let own = format!("{TOP}### Fixed\n\n- Run.\n\n");
    run_changes(&world, [TOP, &own]);
    hand_changes(&world, [TOP, &two_entries()]);
    join(&world).unwrap();
    assert_eq!(lines(&world), WANT);
}

/// Each side has the heading of version 40.7.1. The union merge puts the
/// heading of the run above the two new entries of the default branch.
#[test]
fn join_master_accepts_a_second_version_heading_that_the_script_removed() {
    let world = two_branches(START);
    run_changes(&world, ["- Before.", "- Run.\n- Before."]);
    let hand = format!("- Other 1.\n- Other 2.\n\n{PLACED}");
    hand_changes(&world, ["- Before.", &hand]);
    join(&world).unwrap();
    assert_eq!(lines(&world), WANT);
}

/// The union merge brings the earlier text of the two entries back.
#[test]
fn join_master_accepts_the_removal_of_texts_that_came_back() {
    let world = two_branches(&placed());
    run_changes(&world, ["- Before.", "- Before, run."]);
    hand_changes(&world, ["- Kept.", "- Kept, other."]);
    join(&world).unwrap();
    let want = [
        "# Changelog",
        "## [Unreleased]",
        "## [40.7.1]",
        "### Fixed",
        "- Before, run.",
        "- Kept, other.",
        "## [40.7.0]",
        "### Added",
        "- One.",
    ];
    assert_eq!(lines(&world), want);
}

/// This is a wall of today. The joined commit gets no new text, and it loses
/// no entry of a side.
#[test]
fn join_master_refuses_a_new_line_and_a_lost_entry() {
    for script in [ADDS, REMOVES] {
        let world = two_branches(&placed());
        let own = format!("{TOP}### Fixed\n\n- Run.\n\n");
        run_changes(&world, [TOP, &own]);
        hand_changes(&world, [TOP, &two_entries()]);
        fs::write(world.project.join(SCRIPT), script).unwrap();
        let head = world.tip(BRANCH);
        let error = join(&world).unwrap_err();
        let want = "not version files: CHANGELOG.md";
        assert!(error.contains(want), "{script}: {error}");
        assert_eq!(world.tip(BRANCH), head, "the branch moved: {script}");
    }
}

/// A link line that is not the address of a version is not free to go.
#[test]
fn join_master_refuses_the_loss_of_a_link_line() {
    let start = format!("{}[notes]: https://example.invalid/notes\n", placed());
    let world = two_branches(&start);
    let own = format!("{TOP}### Fixed\n\n- Run.\n\n");
    run_changes(&world, [TOP, &own]);
    hand_changes(&world, [TOP, &two_entries()]);
    let script = REMOVES.replace("^- Run[.]", "^.notes]:");
    fs::write(world.project.join(SCRIPT), script).unwrap();
    let error = join(&world).unwrap_err();
    let want = "not version files: CHANGELOG.md";
    assert!(error.contains(want), "{error}");
}
