//! Tests of the values that the supervisor gives to the commands of the sheet.
//! The script `test-kept` uses them. The tests run the built command with a
//! simulated `claude`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The task of each run.
const TASK: &str = "A.\nTest command: true";

/// A sheet with the kept result of `test_before`, as the default sheet. Each
/// type of command also starts the script `show`.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
      - [sh, .codeumbrella/show, step]
    next: test_before
  test_before:
    role: planner
    provider: claude
    model: m
    effort: low
    max_tries: 1
    history:
      - [sh, .codeumbrella/show, history]
    skip_if:
      - [sh, .codeumbrella/show, skip_if]
      - [sh, -c, '.codeumbrella/test-kept {run}']
";

/// A simulated `claude`. It adds a line to the file `started` next to the
/// project.
const CLAUDE: &str = r#"#!/bin/sh
echo x >> ../../../../../started
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

/// The script `show <line>`. It writes its values to the file `seen-<line>`
/// next to the project. Its output is the number of a try, for `history`.
const SHOW: &str = r#"#!/bin/sh
{
  echo "$CODEUMBRELLA_VERSION"
  echo "$CODEUMBRELLA_SHEET"
  echo "$CODEUMBRELLA_ROLES"
} > "../seen-$1"
echo 1
"#;

/// The built command in `dir/project`.
fn cu(dir: &Path) -> Command {
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.current_dir(dir.join("project"));
    command.env("PATH", format!("{}:{old}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command
}

fn done(o: &Output) -> String {
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{error}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let status = command.args(args).current_dir(dir).status().unwrap();
    assert!(status.success(), "git {args:?}");
}

/// A temp folder with a project. The folder next to the project has a second
/// sheet and a second role folder, each with a different text.
fn project() -> common::TempDir {
    let dir = common::temp_folder("kept-values");
    for name in ["bin", "home", "project", "roles"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::simulated_ps(&dir.join("bin"));
    common::put_tool(&dir.join("bin"), "claude", CLAUDE);
    done(&cu(&dir).arg("init").output().unwrap());
    let project = dir.join("project");
    fs::write(project.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    fs::write(project.join(".codeumbrella/show"), SHOW).unwrap();
    fs::write(dir.join("graph.yaml"), format!("{SHEET}# x\n")).unwrap();
    for entry in fs::read_dir(project.join(".codeumbrella/roles")).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let to = dir.join("roles").join(path.file_name().unwrap());
            fs::copy(&path, to).unwrap();
        }
    }
    add_line(&dir.join("roles/planner.claude.json"));
    git(&project, &["init", "--quiet"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "--quiet", "-m", "x"]);
    dir
}

/// Adds an empty line to a file. A JSON file stays good.
fn add_line(path: &Path) {
    let text = fs::read_to_string(path).unwrap();
    fs::write(path, format!("{text}\n")).unwrap();
}

/// Does one run with these options. It gives the count of the workers that
/// started in the project until now.
fn run(dir: &Path, options: &[&str]) -> usize {
    let mut command = cu(dir);
    command.args(options);
    command.args(["--min-free-gb", "0", "run", TASK]);
    let said = done(&common::output(&mut command));
    assert!(said.contains("Done"), "{said}");
    let text = fs::read_to_string(dir.join("started"));
    text.unwrap_or_default().lines().count()
}

/// The path of a file next to the project, as text.
fn next_to(dir: &Path, name: &str) -> String {
    dir.join(name).display().to_string()
}

/// The full path of a path that a command of the sheet got.
fn full(dir: &Path, path: &str) -> PathBuf {
    assert!(!path.is_empty(), "the command got no path");
    fs::canonicalize(dir.join("project").join(path)).expect(path)
}

/// With no script `test-kept`, `skip_if` is bad. Then `history` also runs.
#[test]
fn each_sheet_command_gets_the_version_and_the_paths() {
    let dir = project();
    let own = dir.join("project/.codeumbrella");
    let (sheet, roles) = (next_to(&dir, "graph.yaml"), next_to(&dir, "roles"));
    let none: [&str; 0] = [];
    let other = ["--sheet", sheet.as_str(), "--roles", roles.as_str()];
    let cases = [(&none[..], own.as_path()), (&other[..], dir.path())];
    for (options, from) in cases {
        run(&dir, options);
        for line in ["step", "skip_if", "history"] {
            let file = dir.join(format!("seen-{line}"));
            let seen = fs::read_to_string(file).expect(line);
            let lines: Vec<&str> = seen.lines().collect();
            assert_eq!(lines.len(), 3, "{line}: {seen}");
            assert_eq!(lines[0], env!("CARGO_PKG_VERSION"), "{line}");
            assert_eq!(full(&dir, lines[1]), from.join("graph.yaml"), "{line}");
            assert_eq!(full(&dir, lines[2]), from.join("roles"), "{line}");
        }
    }
}

#[test]
fn a_run_uses_a_kept_result_only_with_the_same_sheet_and_settings() {
    let dir = project();
    let own = dir.join("project/.codeumbrella");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-kept");
    fs::copy(script, own.join("test-kept")).unwrap();
    assert_eq!(run(&dir, &[]), 1, "the first run");
    assert_eq!(run(&dir, &[]), 1, "the same files");
    let roles = next_to(&dir, "roles");
    assert_eq!(run(&dir, &["--roles", &roles]), 2, "other roles");
    let sheet = next_to(&dir, "graph.yaml");
    assert_eq!(run(&dir, &["--sheet", &sheet]), 3, "a different sheet");
    // With one new line, the file has the text of the other role folder. That
    // folder has a good result, so this file gets two new lines.
    let settings = own.join("roles/planner.claude.json");
    add_line(&settings);
    add_line(&settings);
    assert_eq!(run(&dir, &[]), 4, "a changed settings file");
    assert_eq!(run(&dir, &[]), 4, "the same files again");
}
