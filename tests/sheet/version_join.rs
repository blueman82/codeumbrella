//! Tests of `join_master` and `take_master` for a run and a master with
//! different version numbers. The git folders are actual ones. The first tests
//! use the version script of this project. The other tests use a small script
//! of a different project. No network, and no actual worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, TASK, TRIAL, World, git};
use crate::merge_head::{AGAIN, Answer, Flow, commit, good, pair, parents};
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const LOCK: &str = "Cargo.lock";
const SCRIPT: &str = ".codeumbrella/set-version";
const RUN: &str = "run-3";
const BRANCH: &str = "codeumbrella/run-3";
const MASTER: &str = "refs/remotes/origin/master";
const TOP: &str = "## [Unreleased]\n\n";

/// The version files of this project.
const FILES: [&str; 5] = [
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
    LOCK,
    "Cargo.toml",
    "fuzz/Cargo.lock",
];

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

const TOML_TEXT: &str = r#"[package]
name = "codeumbrella"
version = "40.7.1"
edition = "2024"
license = "MIT"
publish = false

[dependencies]
serde = "1.0.0"
"#;

const LOCK_TEXT: &str = r#"version = 4

[[package]]
name = "anyhow"
version = "1.0.0"
checksum = "a"

[[package]]
name = "codeumbrella"
version = "40.7.1"
dependencies = [
 "anyhow",
]

[[package]]
name = "serde"
version = "1.0.0"
checksum = "s"
"#;

const PLUGIN_TEXT: &str = r#"{
  "name": "codeumbrella",
  "license": "MIT",
  "version": "40.7.1"
}
"#;

/// The package that the two sides change.
const SERDE: &str = "name = \"serde\"\nversion = \"1.0.0\"";

/// The hooks that a merge, a commit or a change of the index can start.
const HOOKS: [&str; 8] = [
    "pre-merge-commit",
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "post-merge",
    "post-index-change",
    "reference-transaction",
];

/// A hook that makes the file `ran` in its folder.
const HOOK: &str = "#!/bin/sh\ntouch \"${0%/*}/ran\"\n";

/// One change of a side: a file, the text of before and the new text.
type Change<'a> = [&'a str; 3];

/// A new line in `Added` gives 40.8.0, and one in `Fixed` gives 40.7.2.
const ADDED: Change = [LOG, TOP, "## [Unreleased]\n\n### Added\n\n- New.\n\n"];
const FIXED: Change = [LOG, "- Before.", "- Repair.\n- Before."];

// ---------------------------------------------------------------------
// The version script of this project
// ---------------------------------------------------------------------

/// Master and the branch of the run, at the same commit.
fn two_branches() -> World {
    let world = World::new();
    let root = Path::new(ROOT);
    let script = world.project.join(SCRIPT);
    fs::copy(root.join("scripts/set-version"), script).unwrap();
    let start = world.change("master", |copy| {
        let attributes = root.join(".gitattributes");
        fs::copy(attributes, copy.join(".gitattributes")).unwrap();
        for name in FILES {
            let path = copy.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let text = if name == "Cargo.toml" {
                TOML_TEXT
            } else if name.ends_with("json") {
                PLUGIN_TEXT
            } else {
                LOCK_TEXT
            };
            fs::write(path, text).unwrap();
        }
        fs::write(copy.join(LOG), START).unwrap();
    });
    git(&origin(&world), &["branch", BRANCH, &start]);
    world
}

fn origin(world: &World) -> PathBuf {
    world.base.join("origin.git")
}

/// One run makes its changes and sets its version. `name` is its own file.
/// Gives the commit.
fn side(world: &World, branch: &str, name: &str, changes: &[Change]) -> String {
    world.change(branch, |copy| {
        git(copy, &["config", "user.name", "t"]);
        git(copy, &["config", "user.email", "t@t"]);
        git(copy, &["update-ref", MASTER, "HEAD"]);
        for [file, from, to] in changes {
            let path = copy.join(file);
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains(from), "no {from}: {text}");
            fs::write(path, text.replacen(from, to, 1)).unwrap();
        }
        git(copy, &["commit", "--quiet", "-a", "-m", "the work"]);
        let mut command = Command::new("sh");
        command.arg(Path::new(ROOT).join("scripts/set-version"));
        command.arg(copy);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let out = common::output(&mut command);
        assert!(out.status.success(), "{out:?}");
        fs::write(copy.join(name), "work\n").unwrap();
    })
}

/// Starts `join_master` for the run `id`, after its push.
fn join_run(world: &World, id: &str) -> Result<String, String> {
    let run = world.run(id);
    let head = world.tip(&format!("codeumbrella/{id}"));
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.step("join_master", id)
}

fn join(world: &World) -> Result<String, String> {
    world.notebook(RUN, &json!({"task": "A usual task."}));
    join_run(world, RUN)
}

/// `join_master` is bad and pushes nothing. Gives its error.
fn no_join(world: &World) -> String {
    let head = world.tip(BRANCH);
    let error = join(world).unwrap_err();
    assert_eq!(world.tip(BRANCH), head, "the branch moved: {error}");
    let pushed = fs::read_to_string(world.run(RUN).join("pushed"));
    assert_eq!(pushed.unwrap(), format!("{head}\n"), "{error}");
    error
}

/// `take_master` gives the exit status 1 for the run `id`. Only that status
/// goes to the builder step `fix_merge`. Gives its error.
fn goes_to_the_builder(world: &World, id: &str) -> String {
    let step = world.graph.step("take_master").unwrap();
    for words in &step.run {
        let out = world.start(words, id);
        if !out.status.success() {
            let error = String::from_utf8_lossy(&out.stderr).into_owned();
            assert_eq!(out.status.code(), Some(1), "{error}");
            return error;
        }
    }
    panic!("take_master was good")
}

/// The error of `join_master` names these files, and no other file.
fn names_the_conflict(error: &str, files: &str) {
    let mut lines = error.lines();
    let line = lines.find(|l| l.contains("with no conflict"));
    let line = line.unwrap_or_else(|| panic!("no line: {error}"));
    let want = format!("with no conflict: {files}");
    assert!(line.ends_with(&want), "{line}");
}

/// The work copy of the run at the commit `head`.
fn work_copy(world: &World, head: &str) -> PathBuf {
    world.notebook(RUN, &json!({"task": "A usual task."}));
    world.step("copy", RUN).unwrap();
    let work = world.run(RUN).join("work");
    let from = origin(world).display().to_string();
    git(&work, &["fetch", "--quiet", &from, BRANCH]);
    git(&work, &["checkout", "--quiet", "-B", BRANCH, head]);
    work
}

/// The text of a file in a commit of a git folder.
fn text_in(dir: &Path, sha: &str, name: &str) -> String {
    git(dir, &["show", &format!("{sha}:{name}")])
}

/// Each version file of the commit has this number and no `conflict`.
fn has_number(dir: &Path, sha: &str, number: &str) {
    for name in FILES {
        let text = text_in(dir, sha, name);
        let line = if name.ends_with("json") {
            format!("  \"version\": \"{number}\"\n")
        } else {
            format!("name = \"codeumbrella\"\nversion = \"{number}\"\n")
        };
        assert!(text.contains(&line), "{name} not {number}: {text}");
        assert!(!text.contains("40.7.1"), "{name}: {text}");
        assert!(!text.contains("<<<<<<<"), "{name}: {text}");
    }
}

/// The message of a commit has no list of files with a `conflict`.
fn has_a_clean_message(dir: &Path, sha: &str) {
    let text = git(dir, &["log", "-1", "--format=%B", sha]);
    assert!(!text.contains('#'), "{text}");
}

/// The files with a `conflict` in the work copy, one on each line.
fn unmerged(work: &Path) -> String {
    git(work, &["diff", "--name-only", "--diff-filter=U"])
}

fn is_open(work: &Path) -> bool {
    work.join(".git/MERGE_HEAD").is_file()
}

/// In each row, the run and master change a different part of the number.
#[test]
fn join_master_merges_when_only_the_number_is_different() {
    let rows = [
        (ADDED, FIXED, "40.7.2", "40.8.0"),
        (FIXED, ADDED, "40.8.0", "40.8.1"),
    ];
    for (run, master, theirs, next) in rows {
        let world = two_branches();
        let head = side(&world, BRANCH, "run.txt", &[run]);
        let tip = side(&world, "master", "other.txt", &[master]);
        join(&world).unwrap();
        let origin = origin(&world);
        let new = world.tip(BRANCH);
        has_number(&origin, &new, next);
        // The merge commit has the number of master.
        let merge = git(&origin, &["rev-parse", &format!("{new}^")]);
        assert_eq!(parents(&origin, &merge), [head, tip]);
        has_number(&origin, &merge, theirs);
        has_a_clean_message(&origin, &merge);
        // After it, only the version files and the changelog are new.
        let words = ["diff", "--name-only", &merge, &new];
        for name in git(&origin, &words).lines() {
            assert!(FILES.contains(&name) || name == LOG, "{name}");
        }
        for name in ["run.txt", "other.txt"] {
            assert_eq!(text_in(&origin, &new, name), "work");
        }
    }
}

#[test]
fn join_master_keeps_the_other_lines_of_the_two_sides() {
    let world = two_branches();
    let run = [
        ADDED,
        [LOCK, "\"a\"", "\"a-run\""],
        ["Cargo.toml", "\"1.0.0\"", "\"1.0.9\""],
    ];
    side(&world, BRANCH, "run.txt", &run);
    let master = [FIXED, [LOCK, "\"s\"", "\"s-master\""]];
    side(&world, "master", "other.txt", &master);
    join(&world).unwrap();
    let origin = origin(&world);
    let new = world.tip(BRANCH);
    has_number(&origin, &new, "40.8.0");
    let lock = LOCK_TEXT.replace("40.7.1", "40.8.0");
    let lock = lock.replace("\"a\"", "\"a-run\"");
    let lock = lock.replace("\"s\"", "\"s-master\"");
    assert_eq!(text_in(&origin, &new, LOCK), lock.trim());
    let toml = text_in(&origin, &new, "Cargo.toml");
    assert!(toml.contains("serde = \"1.0.9\""), "{toml}");
}

/// In the second row, the package on master has the number of the project.
#[test]
fn join_master_stays_bad_for_a_package_with_two_changes() {
    for theirs in ["1.0.2", "40.7.2"] {
        let world = two_branches();
        let ours = SERDE.replace("1.0.0", "1.0.1");
        let run = [ADDED, [LOCK, SERDE, &ours]];
        side(&world, BRANCH, "run.txt", &run);
        let other = SERDE.replace("1.0.0", theirs);
        let master = [FIXED, [LOCK, SERDE, &other]];
        side(&world, "master", "other.txt", &master);
        names_the_conflict(&no_join(&world), LOCK);
    }
}

/// Git sees one `conflict` for two changed lines with no line between them.
#[test]
fn join_master_stays_bad_for_a_changed_line_directly_after_the_number() {
    let world = two_branches();
    let run = [ADDED, ["Cargo.toml", "\"2024\"", "\"2027\""]];
    side(&world, BRANCH, "run.txt", &run);
    side(&world, "master", "other.txt", &[FIXED]);
    names_the_conflict(&no_join(&world), "Cargo.toml");
}

/// The two sides also add one file with two different texts.
#[test]
fn join_master_stays_bad_for_a_conflict_in_a_different_file() {
    let world = two_branches();
    side(&world, BRANCH, "run.txt", &[ADDED]);
    side(&world, "master", "other.txt", &[FIXED]);
    world.commit(BRANCH, "same.txt", "run\n");
    world.commit("master", "same.txt", "master\n");
    names_the_conflict(&no_join(&world), "same.txt");
}

#[test]
fn take_master_merges_when_only_the_number_is_different() {
    let world = two_branches();
    let head = side(&world, BRANCH, "run.txt", &[ADDED]);
    let tip = side(&world, "master", "other.txt", &[FIXED]);
    let work = work_copy(&world, &head);
    world.step("take_master", RUN).unwrap();
    assert!(!is_open(&work), "the merge is open");
    assert_eq!(git(&work, &["status", "--porcelain"]), "");
    assert_eq!(parents(&work, "HEAD"), [head, tip]);
    has_number(&work, "HEAD", "40.7.2");
    has_a_clean_message(&work, "HEAD");
    // The next step of the run sets the next number.
    world.step("set_version", RUN).unwrap();
    has_number(&work, "HEAD", "40.8.0");
}

/// The builder gets only the `conflict` of the package.
#[test]
fn take_master_gives_the_builder_only_the_other_conflict() {
    let world = two_branches();
    let ours = SERDE.replace("1.0.0", "1.0.1");
    let run = [ADDED, [LOCK, SERDE, &ours]];
    let head = side(&world, BRANCH, "run.txt", &run);
    let other = SERDE.replace("1.0.0", "1.0.2");
    let master = [FIXED, [LOCK, SERDE, &other]];
    let tip = side(&world, "master", "other.txt", &master);
    let work = work_copy(&world, &head);
    let error = goes_to_the_builder(&world, RUN);
    let start = "Files with a conflict: ";
    let (_, files) = error.split_once(start).expect("the list of files");
    assert_eq!(files.trim(), LOCK, "{error}");
    // The merge stays open for `fix_merge`.
    assert_eq!(git(&work, &["rev-parse", "MERGE_HEAD"]), tip);
    assert_eq!(git(&work, &["rev-parse", "HEAD"]), head);
    assert_eq!(unmerged(&work), LOCK);
    let text = fs::read_to_string(work.join(LOCK)).unwrap();
    assert_eq!(text.matches("<<<<<<<").count(), 1, "{text}");
    for number in ["40.7.1", "40.8.0"] {
        assert!(!text.contains(number), "{number}: {text}");
    }
    let line = "name = \"codeumbrella\"\nversion = \"40.7.2\"\n";
    assert!(text.contains(line), "{text}");
}

/// The run branch on GitHub is at the commit of `join_master`. A checker found
/// a problem there, so the run goes to `take_master`. That step merges master
/// and then the run branch, and each merge has a different number.
#[test]
fn take_master_merges_the_branch_of_a_good_join_master() {
    let world = two_branches();
    let head = side(&world, BRANCH, "run.txt", &[ADDED]);
    side(&world, "master", "other.txt", &[FIXED]);
    join(&world).unwrap();
    let joined = world.tip(BRANCH);
    let work = work_copy(&world, &head);
    world.step("take_master", RUN).unwrap();
    assert!(!is_open(&work), "the merge is open");
    let words = ["merge-base", "--is-ancestor", &joined, "HEAD"];
    git(&work, &words);
    assert_eq!(git(&work, &["status", "--porcelain"]), "");
    world.step("set_version", RUN).unwrap();
    has_number(&work, "HEAD", "40.8.0");
}

/// This is a wall. A worker can write the hooks of the work copy, and the
/// step and the script have no sandbox. The step makes two merges here, and
/// each one has a `conflict` of the number.
#[test]
fn take_master_starts_no_hook_of_the_work_copy() {
    let world = two_branches();
    let head = side(&world, BRANCH, "run.txt", &[ADDED]);
    side(&world, "master", "other.txt", &[FIXED]);
    join(&world).unwrap();
    let work = work_copy(&world, &head);
    let folder = work.join(".git/hooks");
    fs::create_dir_all(&folder).unwrap();
    // Plain files, because the step refuses a link in the folder `.git`.
    for name in HOOKS {
        let hook = folder.join(name);
        fs::write(&hook, HOOK).unwrap();
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ran = folder.join("ran");
    world.step("take_master", RUN).unwrap();
    // This check comes before each git command of the test.
    assert!(!ran.exists(), "a hook ran");
    assert!(!is_open(&work), "the merge is open");
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    assert!(ran.exists(), "no hook works, so this test shows nothing");
}

// ---------------------------------------------------------------------
// The script of a different project
// ---------------------------------------------------------------------

/// A version script with the word. Its one version file is `version.txt`.
/// The text `MORE` is for one more command of a test.
const OWN: &str = r#"set -e
cd "$1"
old=$(git show origin/master:version.txt)
if [ "${2-}" = same-number ]; then
  if git diff --name-only --diff-filter=U | grep -qx version.txt; then
    echo "$old" > version.txt
    git add version.txt
  fi
  MORE
  exit 0
fi
[ -z "${2-}" ] || exit 1
echo $((old + 1)) > version.txt
git diff --quiet HEAD -- version.txt || git commit --quiet -m Version version.txt
"#;

/// More commands for `OWN`. They make the hooks that a commit can start. Each
/// hook makes the file `ran` in its folder.
const PLANT: &str = r#"mkdir -p .git/hooks
  for name in pre-commit prepare-commit-msg commit-msg post-commit; do
    printf '#!/bin/sh\ntouch "${0%%/*}/ran"\n' > ".git/hooks/$name"
    chmod +x ".git/hooks/$name"
  done"#;

/// A version script without the word. It makes a file if it gets a word.
const NO_WORD: &str = r#"[ -z "${2-}" ] || touch "${0%/*}/ran"
exit 0
"#;

fn own(more: &str) -> String {
    OWN.replace("MORE", more)
}

/// The base has version 5, the run has 8 and master has 6. The run also has
/// the file `run.txt`.
fn own_world(script: &str) -> World {
    let world = World::new();
    fs::write(world.project.join(SCRIPT), script).unwrap();
    world.commit("master", "code.txt", "base\n");
    let start = world.commit("master", "version.txt", "5\n");
    git(&origin(&world), &["branch", BRANCH, &start]);
    world.commit(BRANCH, "run.txt", "work\n");
    world.commit(BRANCH, "version.txt", "8\n");
    world.commit("master", "version.txt", "6\n");
    world
}

#[test]
fn a_script_of_a_different_project_can_have_the_word() {
    let world = own_world(&own(":"));
    join(&world).unwrap();
    let origin = origin(&world);
    let new = world.tip(BRANCH);
    assert_eq!(text_in(&origin, &new, "version.txt"), "7");
    let merge = format!("{new}^");
    assert_eq!(text_in(&origin, &merge, "version.txt"), "6");
    assert_eq!(text_in(&origin, &new, "run.txt"), "work");
}

/// The wall: the script changes more than the version number. Each row has
/// its command and the file that the error names.
#[test]
fn join_master_refuses_each_other_change_of_the_word() {
    let rows = [
        ("echo x > run.txt; git add run.txt", "run.txt"),
        ("echo x > run.txt", "run.txt"),
        ("echo x > new.txt; git add new.txt", "new.txt"),
        ("git rm --quiet -f run.txt", "run.txt"),
        ("echo 9 > version.txt; git add .", "version.txt"),
        ("echo x >> version.txt; git add .", "version.txt"),
        ("chmod +x version.txt; git add .", "version.txt"),
    ];
    for (more, file) in rows {
        let error = no_join(&own_world(&own(more)));
        let is_wall = |l: &str| l.starts_with("set-version ") && l.contains(file);
        assert!(error.lines().any(is_wall), "{more}: {error}");
    }
}

/// The script gives `code.txt` the text of master. That file is not a version
/// file, so the text of the run must not go away.
#[test]
fn join_master_refuses_a_conflict_that_the_word_removes_in_a_code_file() {
    let more = "git checkout --quiet --theirs code.txt; git add code.txt";
    let world = own_world(&own(more));
    world.commit(BRANCH, "code.txt", "run\n");
    world.commit("master", "code.txt", "master\n");
    let error = no_join(&world);
    let is_wall = |l: &str| l.starts_with("set-version ") && l.contains("code.txt");
    assert!(error.lines().any(is_wall), "{error}");
}

/// The script changes the open merge, ends it or has an error. The first row
/// changes only `MERGE_HEAD`. The second row changes only `HEAD`, to a new
/// commit after the pushed one, so a plain push can send it.
#[test]
fn join_master_is_bad_when_the_word_does_not_keep_the_merge_open() {
    let rows = [
        "git rev-parse 'origin/master^' > .git/MERGE_HEAD",
        "git update-ref HEAD $(git commit-tree -p HEAD -m x HEAD:)",
        "git commit --quiet --no-edit",
        "git merge --abort",
        "echo 'the cause of the script' >&2; exit 1",
    ];
    for more in rows {
        let error = no_join(&own_world(&own(more)));
        if more.contains("cause") {
            assert!(error.contains("the cause of the script"), "{error}");
        }
    }
}

/// The word puts hooks into the copy `clean/joined`. The commit of the step
/// starts none of them. The own commit of the script has its hooks off.
#[test]
fn the_commit_of_join_master_starts_no_hook() {
    let off = "git -c core.hooksPath=/dev/null commit";
    let script = own(PLANT).replace("git commit", off);
    let world = own_world(&script);
    join(&world).unwrap();
    let joined = world.run(RUN).join("clean/joined");
    let ran = joined.join(".git/hooks/ran");
    assert!(!ran.exists(), "a hook ran");
    git(&joined, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    assert!(ran.exists(), "no hook works, so this test shows nothing");
}

/// The first start stops with an open merge in `clean/joined`. The second
/// start makes that copy again.
#[test]
fn join_master_is_good_at_a_second_start_after_a_stop() {
    let world = own_world(&own("exit 1"));
    no_join(&world);
    fs::write(world.project.join(SCRIPT), own(":")).unwrap();
    join(&world).unwrap();
    let text = text_in(&origin(&world), BRANCH, "version.txt");
    assert_eq!(text, "7");
}

/// `take_master` stops after its merge, before the script changed a file.
/// Gives the work copy with the open merge.
fn stopped_after_the_merge() -> (World, PathBuf) {
    let script = OWN.replace("  if git", "  exit 1\n  if git");
    let world = own_world(&script);
    let work = work_copy(&world, &world.tip(BRANCH));
    let error = goes_to_the_builder(&world, RUN);
    assert!(error.contains("version.txt"), "{error}");
    (world, work)
}

/// The merge is open, and `version.txt` has the `conflict` that git made.
fn is_as_git_made_it(work: &Path) {
    assert!(is_open(work), "no open merge");
    assert_eq!(unmerged(work), "version.txt");
    let text = fs::read_to_string(work.join("version.txt")).unwrap();
    assert!(text.contains("<<<<<<<"), "{text}");
}

/// After an error of the script, the builder gets the merge as git made it.
#[test]
fn an_error_of_the_word_keeps_the_merge_open_for_the_builder() {
    let (_world, work) = stopped_after_the_merge();
    is_as_git_made_it(&work);
}

/// The merge is open at the second start. The builder can have open work in
/// it, so the step changes no file, also with a good script.
#[test]
fn take_master_does_not_start_the_word_in_a_merge_from_before() {
    let (world, work) = stopped_after_the_merge();
    fs::write(world.project.join(SCRIPT), own(":")).unwrap();
    let error = goes_to_the_builder(&world, RUN);
    assert!(error.contains("version.txt"), "{error}");
    is_as_git_made_it(&work);
}

// ---------------------------------------------------------------------
// The behaviour of today. These tests are good before the code.
// ---------------------------------------------------------------------

/// The two steps have a bad result for a `conflict` of the number.
fn stays_as_today(world: &World, kind: &str) {
    let error = no_join(world);
    assert!(error.contains("with no conflict"), "{kind}: {error}");
    let work = work_copy(world, &world.tip(BRANCH));
    goes_to_the_builder(world, RUN);
    assert!(is_open(&work), "{kind}: no open merge");
    assert_eq!(unmerged(&work), "version.txt", "{kind}");
}

#[test]
fn a_project_with_no_version_script_sees_no_change() {
    let world = own_world("");
    fs::remove_file(world.project.join(SCRIPT)).unwrap();
    stays_as_today(&world, "no file");
    let path = Path::new(ROOT).join("default.set-version");
    let world = own_world(&fs::read_to_string(path).unwrap());
    stays_as_today(&world, "the default script");
}

#[test]
fn a_script_without_the_word_does_not_start_with_it() {
    let world = own_world(NO_WORD);
    stays_as_today(&world, "a script without the word");
    let ran = world.project.join(".codeumbrella/ran");
    assert!(!ran.exists(), "the script got a word");
}

/// A run of a goal sets no version, so the two steps do not start the script.
#[test]
fn a_run_of_a_goal_sees_no_change() {
    let world = World::new();
    let script = format!("touch \"${{0%/*}}/ran\"\n{}", own(":"));
    fs::write(world.project.join(SCRIPT), script).unwrap();
    world.commit("master", "version.txt", "5\n");
    world.step("open_trial", GOAL).unwrap();
    let branch = format!("codeumbrella/{TASK}");
    let start = world.tip(TRIAL);
    git(&origin(&world), &["branch", &branch, &start]);
    let head = world.commit(&branch, "version.txt", "8\n");
    world.commit(TRIAL, "version.txt", "6\n");
    world.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
    let error = join_run(&world, TASK).unwrap_err();
    assert!(error.contains("with no conflict"), "{error}");
    assert_eq!(world.tip(&branch), head, "the branch moved");
    world.step("copy", TASK).unwrap();
    let work = world.run(TASK).join("work");
    let from = origin(&world).display().to_string();
    git(&work, &["fetch", "--quiet", &from, &branch]);
    git(&work, &["checkout", "--quiet", "-B", &branch, &head]);
    goes_to_the_builder(&world, TASK);
    assert_eq!(unmerged(&work), "version.txt");
    let ran = world.project.join(".codeumbrella/ran");
    assert!(!ran.exists(), "the script started");
}

// ---------------------------------------------------------------------
// The full path after the yes
// ---------------------------------------------------------------------

/// A run after its push. It has version 8, and its base has version 5.
fn pushed_with_a_number() -> Flow {
    let mut flow = Flow::at_approval();
    flow.new_master("version.txt", "5\n");
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
    commit(&flow.run.dir.join("work"), "version.txt", "8\n");
    for step in ["size_check", "no_locked_files", "push"] {
        assert!(flow.alone(step), "{step}: {}", flow.run.state.note);
    }
    flow.set_version(&own(":"));
    flow
}

/// Goes on at `same_master`, as after a yes. Gives the new log lines.
fn go_on(flow: &mut Flow) -> Vec<(String, bool)> {
    let before = flow.after_yes().len();
    flow.run.state.tries.clear();
    flow.run.state.at = Some("same_master".to_owned());
    flow.go();
    flow.after_yes().split_off(before)
}

/// The reader of the merged code and the GitHub checks stay in the path.
#[test]
fn a_run_with_a_different_number_merges_with_no_second_question() {
    let mut flow = pushed_with_a_number();
    let checks = flow.count("check_tests");
    let first = flow.pushed();
    flow.new_master("version.txt", "6\n");
    let mut want = vec![pair("same_master", false)];
    want.extend(good(&[
        "join_master",
        "check_joined",
        "wait_for_joined_checks",
        "merge",
        "wait_for_merge",
        "save_lessons",
        "tidy_lessons",
        "queue_follow_ups",
        "clean_up",
    ]));
    assert_eq!(go_on(&mut flow), want, "{}", flow.run.state.note);
    flow.done_with_lessons();
    assert_eq!(flow.count("check_tests"), checks);
    let new = flow.pushed();
    assert_ne!(new, first);
    assert_eq!(flow.merges(), [new.as_str()]);
    // The reader looked at that commit before the merge.
    let seen = flow.joined();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].on_server, new);
    assert_eq!(text_in(&flow.server, &new, "version.txt"), "7");
}

/// The reader finds a problem in the merged code. The checkers and the
/// question come again, but no builder repairs a version number.
#[test]
fn a_problem_after_such_a_merge_starts_no_builder() {
    let mut flow = pushed_with_a_number();
    flow.new_master("version.txt", "6\n");
    flow.answer_joined(Answer::Problem("a problem".to_owned()));
    let mut want = vec![
        pair("same_master", false),
        pair("join_master", true),
        pair("check_joined", false),
    ];
    want.extend(good(&AGAIN));
    assert_eq!(go_on(&mut flow), want, "{}", flow.run.state.note);
    flow.waits_at_approval();
    assert_eq!(flow.count("fix_merge"), 0);
    assert_eq!(flow.merge_calls(), 0);
}
