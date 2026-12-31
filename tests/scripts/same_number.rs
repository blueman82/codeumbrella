//! Tests of the word `same-number` of `scripts/set-version`. In an open merge,
//! the version files get the version number of master. Actual git, no worker
//! and no network. The project of these tests has no `CHANGELOG.md`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const RUN: &str = "codeumbrella/run-1";
const MASTER: &str = "refs/remotes/origin/master";

/// The version numbers of the base, of the run and of master.
const BASE: &str = "40.7.1";
const OURS: &str = "40.8.0";
const THEIRS: &str = "40.7.2";

/// A file that is not a version file.
const CODE: &str = "code.txt";

/// The version files, in the sequence of git.
const FILES: [&str; 5] = [
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
    "Cargo.lock",
    "Cargo.toml",
    "fuzz/Cargo.lock",
];

const TOML: &str = r#"[package]
name = "codeumbrella"
version = "NUMBER"
edition = "2024"
license = "MIT"
publish = false

[dependencies]
serde = "1.0.0"
"#;

/// The package `other` always has the version number of the base.
const LOCK: &str = r#"version = 4

[[package]]
name = "anyhow"
version = "1.0.0"
checksum = "a"

[[package]]
name = "codeumbrella"
version = "NUMBER"
dependencies = [
 "anyhow",
]

[[package]]
name = "other"
version = "40.7.1"
checksum = "o"

[[package]]
name = "serde"
version = "1.0.0"
checksum = "s"
"#;

/// The nested object `engine` always has the version number of the base.
const PLUGIN: &str = r#"{
  "name": "codeumbrella",
  "engine": {
    "name": "other",
    "version": "40.7.1"
  },
  "license": "MIT",
  "keywords": [],
  "version": "NUMBER",
  "author": "t"
}
"#;

/// The line of the package `serde` that the two sides change.
const SERDE: &str = "version = \"1.0.0\"\nchecksum = \"s\"";

/// The nested version of a `plugin.json`.
const NESTED: &str = "\"name\": \"other\",\n    \"version\": \"40.7.1\"";

/// The text of a version file with this version number.
fn text_of(name: &str, number: &str) -> String {
    let text = if name == "Cargo.toml" {
        TOML
    } else if name.ends_with("json") {
        PLUGIN
    } else {
        LOCK
    };
    text.replace("NUMBER", number)
}

/// Starts a command in `dir` with no git settings of the computer.
fn start(name: &str, args: &[&str], dir: &Path) -> Output {
    let mut command = Command::new(name);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// The work copy of a run. `MASTER` is the master of GitHub.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// The run and master are at the same commit.
    fn new() -> Self {
        let top = common::temp_folder("same-number");
        let work = top.join("work");
        let project = Self { top, work };
        project.put(CODE, "base\n");
        for name in FILES {
            project.put(name, &text_of(name, BASE));
        }
        project.git(&["init", "--quiet", "-b", RUN]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.commit();
        project.git(&["update-ref", MASTER, "HEAD"]);
        project
    }

    /// The run has `OURS` and master has `THEIRS`. Each side also has its
    /// changes. The merge of master is open.
    fn open(run: &[[&str; 3]], master: &[[&str; 3]]) -> Self {
        let project = Self::new();
        project.side(OURS, run);
        project.to_master();
        project.side(THEIRS, master);
        project.merge();
        project
    }

    fn git(&self, args: &[&str]) -> String {
        let out = start("git", args, &self.work);
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.work.join(name)).unwrap()
    }

    /// Gives a file or a folder these rights.
    fn rights(&self, name: &str, mode: u32) {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(self.work.join(name), mode).unwrap();
    }

    /// The text and the rights of each version file.
    fn files(&self) -> [(String, u32); 5] {
        FILES.map(|name| {
            let data = fs::metadata(self.work.join(name)).unwrap();
            (self.read(name), data.permissions().mode())
        })
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    /// Commits this version number and the changes: a file, the text of
    /// before and the new text.
    fn side(&self, number: &str, changes: &[[&str; 3]]) {
        for name in FILES {
            self.put(name, &text_of(name, number));
        }
        for [name, from, to] in changes {
            let text = self.read(name);
            assert!(text.contains(from), "no {from}: {text}");
            self.put(name, &text.replacen(from, to, 1));
        }
        self.commit();
    }

    /// The next commits are commits of master.
    fn to_master(&self) {
        self.git(&["checkout", "--quiet", "--detach", MASTER]);
    }

    /// Merges master as a run does. The merge must stop with a `conflict`.
    fn merge(&self) {
        self.git(&["update-ref", MASTER, "HEAD"]);
        self.git(&["checkout", "--quiet", RUN]);
        let style = "merge.conflictStyle=diff3";
        let args = ["-c", style, "merge", "--no-edit", MASTER];
        let out = start("git", &args, &self.work);
        assert!(!out.status.success(), "no conflict: {out:?}");
        assert!(self.is_open(), "no open merge: {out:?}");
    }

    fn is_open(&self) -> bool {
        self.work.join(".git/MERGE_HEAD").is_file()
    }

    /// The files with a `conflict`, one on each line.
    fn unmerged(&self) -> String {
        self.git(&["diff", "--name-only", "--diff-filter=U"])
    }

    /// The commit, the open changes and the index of the work copy.
    fn state(&self) -> [String; 3] {
        let head = self.git(&["rev-parse", "HEAD"]);
        let status = self.git(&["status", "--porcelain"]);
        [head, status, self.git(&["ls-files", "--stage"])]
    }

    /// Starts the script with the word.
    fn word(&self) -> Output {
        let script = Path::new(ROOT).join("scripts/set-version");
        let script = script.to_str().unwrap();
        let work = self.work.to_str().unwrap();
        start("sh", &[script, work, "same-number"], &self.top)
    }

    /// The word is good. The merge stays open, and `HEAD` does not move.
    fn good(&self) {
        let head = self.git(&["rev-parse", "HEAD"]);
        let out = self.word();
        assert!(out.status.success(), "{out:?}");
        assert!(self.is_open(), "the merge is not open: {out:?}");
        assert_eq!(self.git(&["rev-parse", "HEAD"]), head);
    }

    /// The word stops with this text in its error and changes nothing.
    fn stops(&self, want: &str) {
        let before = self.state();
        let out = self.word();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(want), "no {want}: {error}");
        assert_eq!(self.state(), before, "the work copy changed");
    }
}

// ---------------------------------------------------------------------
// The version number
// ---------------------------------------------------------------------

/// The second start finds no `conflict` and changes nothing.
#[test]
fn each_version_file_gets_the_number_of_master() {
    let project = Project::open(&[], &[]);
    assert_eq!(project.unmerged(), FILES.join("\n"));
    project.good();
    assert_eq!(project.unmerged(), "");
    for name in FILES {
        assert_eq!(project.read(name), text_of(name, THEIRS), "{name}");
    }
    // The index has the same texts, so a commit has them too.
    assert_eq!(project.git(&["diff", "--name-only"]), "");
    let before = project.state();
    project.good();
    assert_eq!(project.state(), before, "a second start");
}

#[test]
fn the_other_lines_of_a_version_file_get_the_usual_merge() {
    let run = [
        ["Cargo.lock", "\"a\"", "\"a-run\""],
        ["Cargo.toml", "\"1.0.0\"", "\"1.0.9\""],
    ];
    let master = [["Cargo.lock", "\"s\"", "\"s-master\""]];
    let project = Project::open(&run, &master);
    project.good();
    assert_eq!(project.unmerged(), "");
    let lock = text_of("Cargo.lock", THEIRS);
    let lock = lock.replace("\"a\"", "\"a-run\"");
    let lock = lock.replace("\"s\"", "\"s-master\"");
    assert_eq!(project.read("Cargo.lock"), lock);
    let toml = text_of("Cargo.toml", THEIRS);
    let toml = toml.replace("\"1.0.0\"", "\"1.0.9\"");
    assert_eq!(project.read("Cargo.toml"), toml);
}

/// Only the run changes the nested version.
#[test]
fn a_nested_version_of_the_run_stays() {
    for name in [FILES[0], FILES[1]] {
        let ours = NESTED.replace(BASE, "1.0.1");
        let run = [[name, NESTED, ours.as_str()]];
        let project = Project::open(&run, &[]);
        project.good();
        assert_eq!(project.unmerged(), "", "{name}");
        let want = text_of(name, THEIRS).replacen(NESTED, &ours, 1);
        assert_eq!(project.read(name), want);
    }
}

// ---------------------------------------------------------------------
// A different conflict stays
// ---------------------------------------------------------------------

/// In the second row, the package on master has the number of the project.
#[test]
fn a_package_with_two_different_changes_keeps_its_conflict() {
    for theirs in ["1.0.2", THEIRS] {
        let ours = SERDE.replace("1.0.0", "1.0.1");
        let other = SERDE.replace("1.0.0", theirs);
        let run = [["Cargo.lock", SERDE, ours.as_str()]];
        let master = [["Cargo.lock", SERDE, other.as_str()]];
        let project = Project::open(&run, &master);
        project.good();
        assert_eq!(project.unmerged(), "Cargo.lock", "{theirs}");
        let text = project.read("Cargo.lock");
        assert_eq!(text.matches("<<<<<<<").count(), 1, "{text}");
        // Before the conflict, all lines are merged lines.
        let (start, rest) = text.split_once("<<<<<<<").unwrap();
        let want = text_of("Cargo.lock", THEIRS);
        assert_eq!(start, want.split_once(SERDE).unwrap().0);
        let (middle, end) = rest.split_once(">>>>>>>").unwrap();
        for number in ["1.0.0", "1.0.1", theirs] {
            let line = format!("\nversion = \"{number}\"\n");
            assert!(middle.contains(&line), "{number}: {text}");
        }
        let (_, end) = end.split_once('\n').unwrap();
        assert_eq!(end, "checksum = \"s\"\n", "{text}");
    }
}

/// The number of the project has no `conflict` after the word.
#[test]
fn a_nested_version_with_two_different_changes_keeps_its_conflict() {
    let name = FILES[0];
    let ours = NESTED.replace(BASE, "1.0.1");
    let other = NESTED.replace(BASE, "1.0.2");
    let run = [[name, NESTED, ours.as_str()]];
    let master = [[name, NESTED, other.as_str()]];
    let project = Project::open(&run, &master);
    project.good();
    assert_eq!(project.unmerged(), name);
    let text = project.read(name);
    assert_eq!(text.matches("<<<<<<<").count(), 1, "{text}");
    let (middle, end) = text.split_once(">>>>>>>").unwrap();
    for number in [BASE, "1.0.1", "1.0.2"] {
        let line = format!("\n    \"version\": \"{number}\"\n");
        assert!(middle.contains(&line), "{number}: {text}");
    }
    let line = format!("\n  \"version\": \"{THEIRS}\",\n");
    assert!(end.contains(&line), "{text}");
}

/// Git sees one `conflict` for two changed lines with no line between them.
#[test]
fn a_changed_line_directly_after_the_number_keeps_the_conflict() {
    let run = [["Cargo.toml", "\"2024\"", "\"2027\""]];
    let project = Project::open(&run, &[]);
    project.good();
    assert_eq!(project.unmerged(), "Cargo.toml");
    let text = project.read("Cargo.toml");
    assert!(text.contains("<<<<<<<"), "{text}");
    assert!(text.contains("\"2027\""), "{text}");
}

/// Master removed one version file, and the run changed its number.
#[test]
fn a_version_file_that_one_side_removed_keeps_its_conflict() {
    let project = Project::new();
    project.side(OURS, &[]);
    project.to_master();
    project.side(THEIRS, &[]);
    let gone = "fuzz/Cargo.lock";
    project.git(&["rm", "--quiet", gone]);
    project.commit();
    project.merge();
    project.good();
    assert_eq!(project.unmerged(), gone);
    assert_eq!(project.read(gone), text_of(gone, OURS));
    let toml = text_of("Cargo.toml", THEIRS);
    assert_eq!(project.read("Cargo.toml"), toml);
}

// ---------------------------------------------------------------------
// No change
// ---------------------------------------------------------------------

#[test]
fn a_conflict_in_a_different_file_stays_as_it_is() {
    let project = Project::new();
    project.side(THEIRS, &[[CODE, "base", "ours"]]);
    project.to_master();
    project.side(THEIRS, &[[CODE, "base", "master"]]);
    project.merge();
    let text = project.read(CODE);
    let before = project.state();
    project.good();
    assert_eq!(project.state(), before);
    assert_eq!(project.unmerged(), CODE);
    assert_eq!(project.read(CODE), text);
}

#[test]
fn with_no_open_merge_the_word_changes_nothing() {
    let project = Project::new();
    project.side(OURS, &[]);
    let before = project.state();
    let out = project.word();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(project.state(), before);
}

/// The file `index.lock` tells that a different git command uses the index.
/// In the second part, `Cargo.lock` also keeps a different `conflict`.
#[test]
fn an_error_of_git_add_changes_no_file() {
    let ours = SERDE.replace("1.0.0", "1.0.1");
    let other = SERDE.replace("1.0.0", "1.0.2");
    let run = [["Cargo.lock", SERDE, ours.as_str()]];
    let master = [["Cargo.lock", SERDE, other.as_str()]];
    for count in [0, 1] {
        let project = Project::open(&run[..count], &master[..count]);
        project.rights("Cargo.toml", 0o700);
        let before = project.files();
        let lock = project.work.join(".git/index.lock");
        fs::write(&lock, "").unwrap();
        project.stops("set-version: git cannot add the version files\n");
        assert_eq!(project.files(), before, "{count}");
        assert!(project.is_open(), "the merge is not open");
        fs::remove_file(&lock).unwrap();
        project.good();
        assert_eq!(project.unmerged(), ["", "Cargo.lock"][count]);
        let toml = text_of("Cargo.toml", THEIRS);
        assert_eq!(project.read("Cargo.toml"), toml);
    }
}

/// The script writes `fuzz/Cargo.lock` after all other version files.
#[test]
fn an_error_of_a_move_changes_no_file() {
    let project = Project::open(&[], &[]);
    let before = (project.state(), project.files());
    project.rights("fuzz", 0o555);
    let out = project.word();
    // Without this, the test cannot remove its temp folder.
    project.rights("fuzz", 0o755);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let error = String::from_utf8_lossy(&out.stderr);
    let want = "set-version: cannot write fuzz/Cargo.lock\n";
    assert!(error.contains(want), "{error}");
    assert_eq!((project.state(), project.files()), before);
    assert!(project.is_open(), "the merge is not open");
    project.good();
    assert_eq!(project.unmerged(), "");
}

// ---------------------------------------------------------------------
// The walls of the script
// ---------------------------------------------------------------------

#[test]
fn a_link_at_a_version_file_stops_the_word() {
    let project = Project::open(&[], &[]);
    let secret = project.top.join("secret");
    fs::write(&secret, "a file of the person\n").unwrap();
    let path = project.work.join("Cargo.lock");
    fs::remove_file(&path).unwrap();
    symlink(&secret, &path).unwrap();
    project.stops("Cargo.lock is a link");
    let text = fs::read_to_string(&secret).unwrap();
    assert_eq!(text, "a file of the person\n");
}

/// The folder of a version file is a link to a folder out of the work copy.
#[test]
fn a_linked_folder_of_a_version_file_stops_the_word() {
    for name in FILES {
        let Some((folder, file)) = name.split_once('/') else {
            continue;
        };
        let project = Project::open(&[], &[]);
        let before = project.read(name);
        let target = project.top.join("target");
        let link = project.work.join(folder);
        fs::rename(&link, &target).unwrap();
        symlink(&target, &link).unwrap();
        project.stops(&format!("{folder} is a link"));
        let after = fs::read_to_string(target.join(file)).unwrap();
        assert_eq!(after, before, "{name}");
    }
}

/// A worker can write the hooks of the work copy, and the script has no
/// sandbox. The second start also has a package with two different changes.
#[test]
fn the_word_starts_no_hook_of_the_work_copy() {
    let ours = SERDE.replace("1.0.0", "1.0.1");
    let other = SERDE.replace("1.0.0", "1.0.2");
    let run = [["Cargo.lock", SERDE, ours.as_str()]];
    let master = [["Cargo.lock", SERDE, other.as_str()]];
    for count in [0, 1] {
        let project = Project::open(&run[..count], &master[..count]);
        let hooks = project.work.join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        for name in ["post-checkout", "post-index-change"] {
            let text = "#!/bin/sh\ntouch \"${0%/*}/ran\"\n";
            common::put_tool(&hooks, name, text);
        }
        let ran = hooks.join("ran");
        let out = project.word();
        assert!(out.status.success(), "{out:?}");
        // This check comes before each git command of the test.
        assert!(!ran.exists(), "{count}: a hook ran: {out:?}");
        project.put(CODE, "new\n");
        project.git(&["add", CODE]);
        assert!(ran.exists(), "no hook works, so this test shows nothing");
    }
}

#[test]
fn a_filter_in_the_config_stops_the_word_and_does_not_start() {
    let project = Project::open(&[], &[]);
    let mark = project.top.join("ran");
    let filter = format!("touch '{}' && cat", mark.display());
    project.git(&["config", "filter.x.clean", &filter]);
    let rules = project.work.join(".git/info/attributes");
    fs::create_dir_all(rules.parent().unwrap()).unwrap();
    fs::write(rules, "* filter=x\n").unwrap();
    let out = project.word();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("filter.x.clean"), "{error}");
    assert!(!mark.exists(), "the filter ran");
}
