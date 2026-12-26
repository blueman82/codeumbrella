//! Tests of the heading check of `body.md` with a UTF-8 `BOM` at the start
//! of the file. Some tests give it an HTML comment. They run the commands of
//! the default sheet with a simulated `gh`. No worker, no network.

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

/// The words that the error of an open comment has.
const OPEN: [&str; 4] = ["<!--", "write_pr", "state.json", "resume"];

/// The maximum of characters of an error. So `status` shows all of it.
const LONGEST: usize = 250;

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
        let heading = format!("## {name}");
        self.refuses_with(body, &[heading.as_str()]);
    }

    /// Checks that each step refuses `body` with a short error that has each
    /// of these words. `gh` makes and changes no PR.
    fn refuses_with(&self, body: &str, words: &[&str]) {
        self.body(body);
        for step in STEPS {
            let Err(error) = self.step(step) else {
                panic!("{step} accepts {body:?}");
            };
            for word in words {
                assert!(error.contains(*word), "{step}: {body:?}: {error}");
            }
            let length = error.trim().chars().count();
            assert!(length <= LONGEST, "{step}: {length}: {error}");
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

/// A PR text with `shape` between two usual lines.
fn between(shape: &str) -> String {
    format!("Text.\n\n{shape}\n\nMore text.\n")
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

/// After such a comment, GitHub does not show the part with the results of
/// the GitHub checks.
#[test]
fn each_step_refuses_an_html_comment_with_no_end() {
    let project = Project::new();
    let shapes = [
        "<!--",
        "<!-- a",
        "   <!-- a",
        "<!-- a\r",
        "Text <!-- a",
        "`code` <!-- a",
        "--> <!-- a",
        "<!-- a --> <!-- b",
        "<!-- a -->\n\nText.\n\n<!-- b",
        "```\ncode\n```\n\n<!-- a",
        "<!--\n```\ntext\n```",
        "<!-- a --> `<!--` b",
        // In a list, a line with 4 spaces is not always code.
        "- a\n\n    <!-- b",
        "* a\n\n\t<!-- b",
        "1. a\n    <!-- b",
        "2) a\n\n   b\n\n    <!-- c",
        "- a\nb\n\n    <!-- c",
        "- a\n\n    <!-- b -->\n\n    <!-- c",
    ];
    for shape in shapes {
        project.refuses_with(&between(shape), &OPEN);
    }
    // The comment is the start or the end of the full text.
    project.refuses_with(&format!("{BOM}<!-- a\n\nText.\n"), &OPEN);
    project.refuses_with("Text.\n\n<!-- a", &OPEN);
}

#[test]
fn a_comment_with_an_end_or_in_code_goes_to_github() {
    let project = Project::new();
    let shapes = [
        "<!-- a -->",
        "Text <!-- a --> text.",
        "Text <!-- a\nb --> text.",
        "<!--\na\n\nb\n-->",
        "<!-- a\n    -->",
        "<!-- a --> <!-- b -->",
        "<!-->",
        "<!--->",
        "<!--\n```\n-->",
        "```\n<!-- a\n```",
        "~~~\n<!-- a\n~~~",
        "    <!-- a",
        "\t<!-- a",
        "The text `<!--` is code.",
        "The text ``<!-- a`` is code.",
        "The text <!- a and --> is no comment.",
        "- a\n\n    <!-- b\n    c -->",
        "- a\n\n    `<!--` b",
        "- a\n\n  ```\n  <!-- b\n  ```",
        // Here the list ends, or there is no list. So the line is code.
        "- a\n\nText.\n\n    <!-- b",
        "```\n- a\n```\n\n    <!-- b",
        "<!--\n- a\n-->\n\n    <!-- b",
        "-a\n\n    <!-- b",
    ];
    for shape in shapes {
        project.accepts(&between(shape));
    }
}

/// A line with a fence in a comment starts no code block. So the check finds
/// a heading after that comment.
#[test]
fn a_fence_in_a_comment_does_not_hide_a_heading() {
    let project = Project::new();
    for name in HEADINGS {
        let shape = format!("<!--\n```\n-->\n\n## {name}");
        project.refuses(&between(&shape), name);
    }
}

/// The check of the comments keeps each find of the heading check.
#[test]
fn a_comment_does_not_make_the_heading_check_weaker() {
    let project = Project::new();
    for name in HEADINGS {
        let shapes = [
            format!("<!--\n## {name}\n-->"),
            format!("<!--\n  ## {name}\n-->"),
            format!("<!--\n{name}\n---\n-->"),
            format!("<!-- a -->\n\n## {name}"),
            // GitHub reads a real code block after this first line.
            format!("Text <!-- a\n```\n-->\n```\n\n## {name}"),
            // With an open comment too, the error names the heading.
            format!("## {name}\n\n<!-- a"),
            format!("<!-- a\n\n## {name}"),
            format!("Text <!-- a\n\n{name}\n---"),
            format!("- a\n\n    <!-- b\n\n## {name}"),
        ];
        for shape in &shapes {
            project.refuses(&between(shape), name);
        }
    }
}
