//! Tests of `scripts/set-version` for a tag or a branch with the name
//! `origin/master`. A worker can make one in the work copy, and git reads it
//! before the ref of master. They use the actual git. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const MASTER: &str = "refs/remotes/origin/master";
const HISTORY: &str = "docs/decisions.md";
const NOTE: &str = "docs/note.md";

/// The refs that git reads before `MASTER` for the name `origin/master`.
const NAMES: [&str; 2] = ["refs/tags/origin/master", "refs/heads/origin/master"];

/// The decisions of master. The run adds a second entry D2.
const ENTRIES: &str = "# Decisions\n\n## D1. One\n\nA text.\n\n## D2. Master\n\nA text.\n";

/// The output of the script for the run.
const SAID: &str = "set-version: docs/decisions.md: D2 -> D3
set-version: changed docs/note.md
set-version: 40.7.1 -> 40.7.2: no new line
";

/// The decisions of the run, with its own entry at `number`.
fn decisions(number: u32) -> String {
    format!("{ENTRIES}\n## D{number}. The run\n\nThe text of the run.\n")
}

/// The work copy of a run.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// Master has one commit with the version 40.7.1. The run adds a decision
    /// and a file with the mark of that decision.
    fn new() -> Self {
        let top = common::temp_folder("master-name");
        let work = top.join("work");
        let project = Self { top, work };
        let own = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";
        let plugin = "{\n  \"version\": \"40.7.1\"\n}\n";
        project.put("Cargo.toml", own);
        project.put("Cargo.lock", own);
        project.put(".claude-plugin/plugin.json", plugin);
        project.put(".codex-plugin/plugin.json", plugin);
        project.put("CHANGELOG.md", "## [Unreleased]\n");
        project.put(HISTORY, ENTRIES);
        project.git(&["init", "--quiet", "-b", "codeumbrella/run-1"]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.commit();
        project.git(&["update-ref", MASTER, "HEAD"]);
        project.put(HISTORY, &decisions(2));
        project.put(NOTE, "Rule D2.\n");
        project.commit();
        project
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.work.join(name)).unwrap()
    }

    /// Starts a command with no git settings of the computer.
    fn start(&self, name: &str, args: &[&str]) -> Output {
        let mut command = Command::new(name);
        command.args(args).current_dir(&self.work);
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        common::output(&mut command)
    }

    fn git(&self, args: &[&str]) -> String {
        let out = self.start("git", args);
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    /// Gives the ref `name` a commit with the version 9.9.9 and the file of the
    /// run, but with no decisions. The run stays at its commit.
    fn forge(&self, name: &str) {
        let run = self.git(&["rev-parse", "HEAD"]);
        let toml = self.read("Cargo.toml");
        self.put("Cargo.toml", &toml.replace("40.7.1", "9.9.9"));
        fs::remove_file(self.work.join(HISTORY)).unwrap();
        self.commit();
        self.git(&["update-ref", name, "HEAD"]);
        self.git(&["reset", "--quiet", "--hard", &run]);
        let short = self.git(&["show", "origin/master:Cargo.toml"]);
        assert!(short.contains("9.9.9"), "{name}: {short}");
    }
}

/// The script reads the version, the commits, the files and the changed names
/// of master. One read of the forged commit gives a different result.
#[test]
fn a_ref_with_the_short_name_of_master_changes_nothing() {
    for name in NAMES {
        let project = Project::new();
        project.forge(name);
        let script = Path::new(ROOT).join("scripts/set-version");
        let words = [script.to_str().unwrap(), project.work.to_str().unwrap()];
        let out = project.start("sh", &words);
        assert!(out.status.success(), "{name}: {out:?}");
        assert_eq!(String::from_utf8_lossy(&out.stdout), SAID, "{name}");
        assert_eq!(project.read(HISTORY), decisions(3), "{name}");
        assert_eq!(project.read(NOTE), "Rule D3.\n", "{name}");
        let left = fs::read_dir(project.top.path()).unwrap().count();
        assert_eq!(left, 1, "{name}: a new file next to the work copy");
    }
}
