//! Tests of the stop message and of the repair of a build. They start
//! the real command with a simulated `claude` and `codex`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

/// A new project with the factory files, and a folder for simulated tools.
/// Each test that starts a run uses its own project: two runs in one project
/// in the same second would get the same run name.
fn project() -> common::TempDir {
    let dir = common::temp_folder("runtool");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    for args in [
        &["init", "--quiet"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "-m",
            "x",
        ],
    ] {
        let status = Command::new("git").args(args).current_dir(&dir).status();
        assert!(status.unwrap().success());
    }
    dir
}

/// Writes a simulated tool: a shell script in the `bin` folder of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let path = dir.join("bin").join(name);
    let script = script.replace("$PWD/bin", &dir.join("bin").display().to_string());
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Starts the real command with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        env::var("PATH").unwrap()
    );
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The id of the run that an output names.
fn id(o: &Output) -> String {
    let all = out(o);
    let line = all
        .lines()
        .find(|l| l.starts_with("Run:      "))
        .expect("a run");
    line["Run:      ".len()..].to_owned()
}

/// A simulated `claude`. Each call writes a file of its own.
const CLAUDE: &str = r#"echo called > "$PWD/bin/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `codex`. Each call writes a file of its own.
const CODEX: &str = r#"echo called > "$PWD/bin/codex.$$"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2""#;

/// A simulated `codex` that ends with an error code until the file `ok` is there.
const CODEX_FAILS: &str = r#"echo called > "$PWD/bin/codex.$$"
[ -f "$PWD/bin/ok" ] || exit 3
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2""#;

/// A sheet with a worker step, a question, a worker step, a question and a
/// last worker step. `EXTRA` gets the extra lines of the last step.
const THREE: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
    next: ask1
  ask1:
    type: person
    next: two
  two:
    role: builder
    provider: claude
    model: m
    effort: low
    next: ask2
  ask2:
    type: person
    next: three
  three:
    role: builder
    provider: claude
    model: m
    effort: low
    EXTRA
"#;

fn sheet(dir: &Path, extra: &str) {
    let text = THREE.replace("EXTRA", extra);
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
}

/// A project with the two simulated tools and the sheet `THREE`.
fn setup(codex: &str) -> common::TempDir {
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "codex", codex);
    sheet(&dir, "");
    dir
}

#[test]
fn each_repair_worker_gets_the_full_error_from_the_supervisor_check() {
    let graph = r"start: copy
steps:
  copy:
    type: command
    run: [[git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']]
    next: supervisor_check
  supervisor_check:
    type: command
    run: [[bin/supervisor-check]]
    on_bad_exit: 1
    on_bad: repair
    next: ask
  repair:
    role: builder
    provider: claude
    model: m
    effort: low
    max_tries: 3
    next: ask
  ask:
    type: person
";
    let error = "build error\n".repeat(200_000);
    for provider in ["claude", "codex"] {
        let dir = project();
        let graph = graph.replace("provider: claude", &format!("provider: {provider}"));
        fs::write(dir.join(".codeumbrella/graph.yaml"), graph).unwrap();
        fs::write(dir.join("bin/check.log"), &error).unwrap();
        tool(&dir, "supervisor-check", "cat bin/check.log >&2\nexit 1");
        let reply = if provider == "claude" { CLAUDE } else { CODEX };
        let script = format!("cat > \"$PWD/bin/repair-prompt\"\n{reply}");
        tool(&dir, provider, &script);
        let run = cu(&dir, &["--min-free-gb", "0", "run", "repair a build"]);
        assert!(run.status.success(), "{}", out(&run));
        says(&run, "Status:   Waiting");
        let prompt = fs::read_to_string(dir.join("bin/repair-prompt")).unwrap();
        assert!(
            prompt.contains(error.trim_end()),
            "{provider} lost part of the error"
        );
    }
}

/// The output of the command must say that `needle` is in it.
fn says(o: &Output, needle: &str) {
    assert!(out(o).contains(needle), "{}", out(o));
}

/// The line after the line that says how to continue.
const NOTE: &str = "Resume only after the person says yes. An AI must not give this approval.";

/// The number of the first line that is exactly `line`.
fn at(lines: &[&str], line: &str) -> usize {
    lines.iter().position(|l| *l == line).expect(line)
}

/// A sheet with one command step that has a long name and a long bad command.
fn long_stop_sheet() -> String {
    let word = format!("no-such-command-{}", "x".repeat(400));
    let text = "start: s\nsteps:\n  s:\n    type: command\n    run:\n      - [WORD]\n";
    text.replace("WORD", &word)
}

#[test]
fn a_stopped_run_prints_the_two_lines_in_full_also_after_a_long_note() {
    let dir = project();
    fs::write(dir.join(".codeumbrella/graph.yaml"), long_stop_sheet()).unwrap();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let text = out(&run);
    assert!(text.contains("Status:   Stopped"), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    let first = format!("To continue: codeumbrella resume {}", id(&run));
    let from = at(&lines, &first);
    assert_eq!(lines[from + 1], NOTE);
    let status = at(&lines, "Status:   Stopped");
    assert!(status < from, "{text}");
}

#[test]
fn a_stopped_run_with_a_short_note_prints_the_two_lines() {
    let dir = project();
    let text = "start: a\nsteps:\n  a:\n    type: command\n    run: [[false]]\n";
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let text = out(&run);
    assert!(text.contains("Status:   Stopped"), "{text}");
    let first = format!("To continue: codeumbrella resume {}\n", id(&run));
    assert!(text.contains(&first), "{text}");
    assert!(text.contains(NOTE), "{text}");
}

/// The output must have the two stop lines, in full, with the id of the run.
fn has_stop_lines(o: &Output, id: &str) {
    let text = out(o);
    let lines: Vec<&str> = text.lines().collect();
    let from = at(&lines, &format!("To continue: codeumbrella resume {id}"));
    assert_eq!(lines[from + 1], NOTE, "{text}");
}

#[test]
fn a_stopped_run_prints_the_two_lines_also_in_status_and_after_resume() {
    let dir = setup(CODEX_FAILS);
    let text = THREE.replace("EXTRA", "");
    let text = text.replace("provider: claude", "provider: codex");
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    says(&run, "Status:   Stopped");
    let id = id(&run);
    has_stop_lines(&run, &id);
    // The status command shows them too.
    let status = cu(&dir, &["status", &id]);
    says(&status, "Status:   Stopped");
    has_stop_lines(&status, &id);
    // A resume that stops again shows them again.
    let resume = cu(&dir, &["resume", &id]);
    says(&resume, "Status:   Stopped");
    has_stop_lines(&resume, &id);
    // A resume that goes on does not.
    fs::write(dir.join("bin/ok"), "").unwrap();
    let resume = cu(&dir, &["resume", &id]);
    says(&resume, "Status:   Waiting");
    assert!(!out(&resume).contains("To continue:"), "{}", out(&resume));
    assert!(!out(&resume).contains("Resume only after"));
}

#[test]
fn a_run_that_is_not_stopped_prints_neither_line() {
    // Waiting.
    let dir = setup(CODEX);
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let waiting = out(&run);
    assert!(waiting.contains("Status:   Waiting"), "{waiting}");
    // The status command shows the same, with no stop lines.
    let status = out(&cu(&dir, &["status", &id(&run)]));
    // Done.
    let dir = project();
    tool(&dir, "claude", CLAUDE);
    let text = "start: a\nsteps:\n  a:\n    type: command\n    run: [[true]]\n";
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
    let done = out(&cu(&dir, &["--min-free-gb", "0", "run", "a task"]));
    assert!(done.contains("Status:   Done"), "{done}");
    for text in [waiting, status, done] {
        assert!(!text.contains("To continue:"), "{text}");
        assert!(!text.contains("Resume only after"), "{text}");
    }
}
