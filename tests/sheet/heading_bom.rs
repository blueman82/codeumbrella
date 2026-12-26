//! Tests of the heading check of `body.md` with a UTF-8 `BOM` at the start
//! of the file. They run the commands of the default sheet with a simulated
//! `gh`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::Graph;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// The character that a `BOM` is. In UTF-8, it has three bytes.
const BOM: &str = "\u{feff}";

/// The words of the two headings that do not go to GitHub.
const HEADINGS: [&str; 2] = ["For the person", "PR text checklist"];

/// The three steps with the heading check.
const STEPS: [&str; 3] = ["size_check", "find_pr", "open_pr"];

/// The id of the run.
const ID: &str = "run-1";

/// A simulated `gh`. It writes its first two words into `LOG`, and the
/// text of each file that a word names.
const GH: &str = r#"#!/bin/sh
echo "CALL $1 $2" >> "LOG"
for a in "$@"; do
  if [ -f "$a" ]; then cat "$a" >> "LOG"; fi
done
echo https://github.com/o/r/pull/7
"#;

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
}

/// A project folder with the paper `pr`, a work copy with the run branch,
/// and the simulated `gh` in the folder `bin`.
struct Project {
    dir: common::TempDir,
    graph: Graph,
}

impl Project {
    fn new() -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sheet = root.join("graph.example.yaml");
        let graph = Graph::load(&sheet, &root.join("roles")).unwrap();
        let dir = common::temp_folder("bom");
        let run = dir.join(".codeumbrella/runs").join(ID);
        fs::create_dir_all(run.join("papers/pr")).unwrap();
        fs::write(run.join("papers/pr/title.txt"), "A title\n").unwrap();
        let work = run.join("work");
        fs::create_dir_all(&work).unwrap();
        let branch = format!("codeumbrella/{ID}");
        git(&work, &["init", "--quiet"]);
        git(&work, &["checkout", "--quiet", "-b", &branch]);
        git(&work, &["commit", "--quiet", "--allow-empty", "-m", "a"]);
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let log = dir.join("gh.log").display().to_string();
        let gh = bin.join("gh");
        fs::write(&gh, GH.replace("LOG", &log)).unwrap();
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&gh, mode).unwrap();
        Self { dir, graph }
    }

    /// Puts a new text into the paper, and removes the log of `gh`.
    fn body(&self, body: &str) {
        let run = self.dir.join(".codeumbrella/runs").join(ID);
        fs::write(run.join("papers/pr/body.md"), body).unwrap();
        fs::remove_file(self.dir.join("gh.log")).ok();
    }

    /// The text that the simulated `gh` wrote. Empty if it had no call.
    fn log(&self) -> String {
        let log = self.dir.join("gh.log");
        fs::read_to_string(log).unwrap_or_default()
    }

    /// Runs the commands of a step, in sequence. The first bad command
    /// ends the step and gives its error text.
    fn step(&self, name: &str) -> Result<(), String> {
        let path = env::var("PATH").unwrap_or_default();
        let path = format!("{}:{path}", self.dir.join("bin").display());
        for words in &self.graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", ID));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(&self.dir);
            let out = command.env("PATH", &path).output().unwrap();
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                return Err(error.into_owned());
            }
        }
        Ok(())
    }

    /// Checks that each step refuses `body` and names the heading with the
    /// words `name`. `gh` makes and changes no PR.
    fn refuses(&self, body: &str, name: &str) {
        self.body(body);
        let heading = format!("## {name}");
        for step in STEPS {
            let Err(error) = self.step(step) else {
                panic!("{step} accepts {body:?}");
            };
            assert!(error.contains(&heading), "{step}: {body:?}: {error}");
        }
        let log = self.log();
        for word in ["CALL pr edit", "CALL pr create"] {
            assert!(!log.contains(word), "{body:?}: {log}");
        }
    }

    /// Checks that each step accepts `body`. `gh` gets the text with no
    /// change, for `edit` and for `create`.
    fn accepts(&self, body: &str) {
        self.body(body);
        for step in STEPS {
            assert_eq!(self.step(step), Ok(()), "{step}: {body:?}");
        }
        let log = self.log();
        for word in ["CALL pr edit", "CALL pr create"] {
            assert!(log.contains(word), "{word}: {body:?}: {log}");
        }
        assert_eq!(log.matches(body).count(), 2, "{body:?}: {log}");
    }
}

#[test]
fn each_step_refuses_a_heading_after_a_bom() {
    let project = Project::new();
    for name in HEADINGS {
        let shapes = [
            format!("## {name}"),
            format!("# {name}"),
            format!("  ### {name} ##"),
            format!("## {name}\r"),
            format!("{name}\n---"),
            format!("{name}\n==="),
        ];
        for shape in &shapes {
            let body = format!("{BOM}{shape}\n\n- A line.\n");
            project.refuses(&body, name);
        }
        // The heading is the full text, with no line end.
        project.refuses(&format!("{BOM}## {name}"), name);
    }
}

/// With a `BOM` before the first fence, the lines after it are code. A
/// `BOM` in a different line is text, so that line is no heading.
#[test]
fn a_bom_makes_no_heading_from_a_different_text() {
    let project = Project::new();
    for name in HEADINGS {
        let bodies = [
            format!("{BOM}```\n## {name}\n```\n\nText.\n"),
            format!("{BOM}~~~\n{name}\n---\n~~~\n\nText.\n"),
            format!("{BOM}    ## {name}\n\nText.\n"),
            format!("{BOM}## Purpose\n\nText.\n"),
            format!("Text.\n\n{BOM}## {name}\n\nText.\n"),
        ];
        for body in &bodies {
            project.accepts(body);
        }
    }
}
