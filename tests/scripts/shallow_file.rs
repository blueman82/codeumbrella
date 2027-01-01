//! Tests of `scripts/set-version` with a file of a worker that hides a merge
//! from git. Git reads a commit in `.git/shallow` as a commit with no parent,
//! so a merge looks like a usual commit. A commit graph is a file of git with
//! the parents of each commit, and an incorrect one can leave out a parent.
//! They use the actual git. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const RUN: &str = "codeumbrella/run-1";
const MASTER: &str = "refs/remotes/origin/master";

/// The word that starts only the look for two texts.
const LOOK: &str = "two-texts";

/// The first line of the error, without the commit of the merge.
const ERROR: &str = "set-version: two different changes of one entry in CHANGELOG.md, merge ";

/// The look and a usual start, each with its exit code for two texts.
const STARTS: [(i32, &[&str]); 2] = [(3, &[LOOK]), (1, &[])];

/// One entry: the text of the base, of the run and of master.
const BASE: &str = "A list and its box are not on top of each other.";
const ONE: &str = "A list and its box are not on top of a button.";
const TWO: &str = "A list and its box do not overlap each other.";

/// The one text of a good correction.
const DECIDED: &str = "A list, its box and a button do not overlap.";

/// The position in a commit graph that means: this commit has no such parent.
const NO_PARENT: [u8; 4] = [0x70, 0, 0, 0];

/// A changelog with this entry between two others.
fn log(entry: &str) -> String {
    let new = "## [Unreleased]\n\n### Fixed\n\n- Kept.\n\n";
    let old = "## [40.7.0] - 2026-12-01\n\n### Fixed\n\n";
    let entries = format!("- First entry.\n- {entry}\n- Last entry.\n");
    format!("# Changelog\n\n{new}{old}{entries}")
}

/// Starts a command in `dir` with no git settings of the computer.
fn start(name: &str, args: &[&str], dir: &Path) -> Output {
    let mut command = Command::new(name);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// The work copy of a run that merged master. The merge has the two texts.
struct Project {
    top: common::TempDir,
    work: PathBuf,
    /// The commit of the merge, of the run before it and of master.
    merge: [String; 3],
}

impl Project {
    fn new() -> Self {
        let top = common::temp_folder("shallow-file");
        let work = top.join("work");
        fs::create_dir(&work).unwrap();
        let merge = [String::new(), String::new(), String::new()];
        let mut project = Self { top, work, merge };
        let toml = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";
        project.put("Cargo.toml", toml);
        let rules = Path::new(ROOT).join(".gitattributes");
        let rules = fs::read_to_string(rules).unwrap();
        project.put(".gitattributes", &rules);
        project.git(&["init", "--quiet", "-b", RUN]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.commit(&log(BASE));
        project.git(&["update-ref", MASTER, "HEAD"]);
        let one = project.commit(&log(ONE));
        project.git(&["checkout", "--quiet", "--detach", MASTER]);
        let two = project.commit(&log(TWO));
        project.git(&["update-ref", MASTER, "HEAD"]);
        project.git(&["checkout", "--quiet", RUN]);
        project.git(&["merge", "--quiet", "--no-edit", MASTER]);
        let all = project.git(&["rev-parse", "HEAD"]);
        project.merge = [all, one, two];
        project
    }

    fn git(&self, args: &[&str]) -> String {
        let out = start("git", args, &self.work);
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.work.join(name), text).unwrap();
    }

    /// Commits this changelog. Gives the commit.
    fn commit(&self, text: &str) -> String {
        self.put(LOG, text);
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// The merge commits of the run that git finds with no protection.
    fn merges(&self) -> String {
        let range = format!("{MASTER}..HEAD");
        self.git(&["log", "--merges", "--format=%H", &range])
    }

    /// Writes these commits into the file `.git/shallow`, as a worker can do.
    fn hide(&self, commits: &[String]) {
        let text = commits.join("\n") + "\n";
        self.put(".git/shallow", &text);
        let seen = self.merges();
        assert_eq!(seen, "", "the file does not hide the merge from git");
    }

    /// Writes a commit graph that gives the merge only its first parent, as a
    /// worker can do. The entry of a commit has its tree, and then the
    /// positions of its two parents with 4 bytes each.
    fn hide_with_graph(&self) {
        self.git(&["commit-graph", "write", "--reachable"]);
        let name = format!("{}^{{tree}}", self.merge[0]);
        let hex = self.git(&["rev-parse", &name]);
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16);
        let bytes = (0..hex.len()).step_by(2).map(byte);
        let tree: Vec<u8> = bytes.map(Result::unwrap).collect();
        let path = self.work.join(".git/objects/info/commit-graph");
        let mut graph = fs::read(&path).unwrap();
        let found = graph.windows(tree.len()).position(|w| w == tree);
        let second = found.expect("no entry of the merge") + tree.len() + 4;
        graph[second..second + 4].copy_from_slice(&NO_PARENT);
        // Nobody can write into the file that git makes.
        fs::remove_file(&path).unwrap();
        fs::write(&path, graph).unwrap();
        let seen = self.merges();
        assert_eq!(seen, "", "the graph does not hide the merge from git");
    }

    /// Starts the script with these words. It must give this exit code.
    /// Gives its error.
    fn gives(&self, code: i32, more: &[&str]) -> String {
        let script = Path::new(ROOT).join("scripts/set-version");
        let mut words = vec![script.to_str().unwrap(), self.work.to_str().unwrap()];
        words.extend_from_slice(more);
        let out = start("sh", &words, &self.top);
        assert_eq!(out.status.code(), Some(code), "{more:?}: {out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    }
}

/// The first two looks are good before the code. They show that the setup has
/// two texts.
#[test]
fn a_shallow_file_hides_no_merge_from_the_script() {
    let project = Project::new();
    let want = format!("{ERROR}{}", project.merge[0]);
    for (code, more) in STARTS {
        let error = project.gives(code, more);
        assert!(error.contains(&want), "no shallow file: {error}");
    }
    // Only the merge, and then the merge with its two parents.
    for count in [1, 3] {
        project.hide(&project.merge[..count]);
        for (code, more) in STARTS {
            let error = project.gives(code, more);
            assert!(error.contains(&want), "{count}: {error}");
        }
    }
}

/// With the file, the script must also see the merge of a good correction.
#[test]
fn a_shallow_file_does_not_make_a_good_correction_bad() {
    let project = Project::new();
    project.commit(&log(DECIDED));
    let merge = project.merge[0].as_str();
    project.gives(0, &[LOOK, merge]);
    project.hide(&project.merge[..1]);
    project.gives(0, &[LOOK, merge]);
}

/// Git reads the last commit of a range from its object, not from the graph.
/// So one more commit comes after the merge. It does not change the changelog.
#[test]
fn an_incorrect_commit_graph_hides_no_merge_from_the_script() {
    let project = Project::new();
    let text = fs::read_to_string(project.work.join(LOG)).unwrap();
    project.put("later.txt", "one\n");
    project.commit(&text);
    assert_eq!(project.merges(), project.merge[0], "the setup");
    let want = format!("{ERROR}{}", project.merge[0]);
    for with_graph in [false, true] {
        if with_graph {
            project.hide_with_graph();
        }
        for (code, more) in STARTS {
            let error = project.gives(code, more);
            assert!(error.contains(&want), "graph {with_graph}: {error}");
        }
    }
}
