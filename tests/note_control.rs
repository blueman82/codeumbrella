//! Tests of the line `Note:` with control characters in the note of
//! the run. They use the built command and a simulated `claude`.
//! No AI, no network.

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The start of the line `Note:`. The value starts at character 11.
const HEAD: &str = "Note:     ";

/// A new empty folder. The path is the full one, as the computer gives it.
fn folder(name: &str) -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = env::temp_dir().join(format!("cu-note-{name}-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// The built command, with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin").display().to_string();
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{old}"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.output().expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The lines that the command printed on its standard output.
fn lines(o: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&o.stdout);
    text.lines().map(str::to_owned).collect()
}

/// The value of the line `Note:`. The output must have one such line.
fn note(o: &Output) -> String {
    let all = lines(o);
    let values = all.iter().filter_map(|l| l.strip_prefix(HEAD));
    let found: Vec<&str> = values.collect();
    assert_eq!(found.len(), 1, "{}", out(o));
    found[0].to_owned()
}

/// Each character that `status` must print as a space.
fn hidden() -> Vec<char> {
    let mut codes: Vec<u32> = (0..=0x1f).collect();
    codes.extend(0x7f..=0x9f);
    codes.push(0x61c);
    codes.extend(0x200e..=0x200f);
    codes.extend(0x2028..=0x202e);
    codes.extend(0x2066..=0x2069);
    codes.into_iter().filter_map(char::from_u32).collect()
}

/// True for a character that the standard output must not have.
/// The line end of each line is the one permitted control character.
fn bad(c: char) -> bool {
    c != '\n' && hidden().contains(&c)
}

/// Characters next to the hidden ones, and two plain ones. Each one stays.
const KEPT: &str = " ~\u{a0}\u{61b}\u{61d}\u{2010}\u{2027}\u{202f}é\u{1f44d}";

/// The second line that a stopped run prints about `resume`.
const RESUME: &str = "Resume only after the person says yes. An AI must not give this approval.";

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// A notebook of a run with this status, task and note, at the step `at`.
fn notebook(status: &str, task: &str, at: &str, note: &str) -> Value {
    json!({
        "task": task,
        "status": status,
        "at": at,
        "note": note,
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null
    })
}

/// A notebook of a run that stopped at the step `build` with the note `note`.
fn stopped(note: &str) -> Value {
    notebook("Stopped", "a task", "build", note)
}

/// Writes `value` as the notebook of the run `id` in the project `dir`.
fn write_run(dir: &Path, id: &str, value: &Value) -> PathBuf {
    let run = run_dir(dir, id);
    fs::create_dir_all(&run).unwrap();
    let text = serde_json::to_string_pretty(value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

// ---------------------------------------------------------------------
// `status` on run folders that the test writes. There is no `lock` file,
// so the repair does nothing and makes no call of `ps`.
// ---------------------------------------------------------------------

#[test]
fn status_prints_a_space_for_each_control_character_of_the_note() {
    let raw = "Step build: a\u{1b}[2Kb\nStatus:   Done\rc\td\u{7f}e\u{9b}f\u{0}g";
    let dir = folder("status");
    let run = write_run(&dir, "run-1", &stopped(raw));
    let before = fs::read(run.join("state.json")).unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "Note:     Step build: a [2Kb Status:   Done c d e f g".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    // The command does not change the notebook.
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

#[test]
fn each_hidden_character_of_the_note_becomes_one_space() {
    let dir = folder("each");
    for c in hidden() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        write_run(&dir, "run-1", &stopped(&raw));
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{code:#x}: {}", out(&o));
        assert_eq!(note(&o), "a b", "{code:#x}: {}", out(&o));
    }
}

#[test]
fn status_keeps_each_other_character_of_the_note() {
    let dir = folder("kept");
    for c in KEPT.chars() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        write_run(&dir, "run-1", &stopped(&raw));
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{code:#x}: {}", out(&o));
        assert_eq!(note(&o), raw, "{code:#x}: {}", out(&o));
    }
}

#[test]
fn the_limit_of_the_note_counts_each_space() {
    let raw = format!("{}{}", "\u{1b}".repeat(150), "é".repeat(250));
    let dir = folder("limit");
    write_run(&dir, "run-1", &stopped(&raw));
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = format!("{}{}", " ".repeat(150), "é".repeat(150));
    assert_eq!(note(&o), want, "{}", out(&o));
}

#[test]
fn a_question_note_gets_the_filter_also_in_its_start() {
    let dir = folder("question");
    let task = "Fix\u{1b}[31m it\nmore text";
    let start = "Fix\u{1b}[31m it (run-1): ";
    let rest = format!("Step approval: x\u{1b}]8;;y\u{7}z{}", "w".repeat(400));
    let raw = format!("{start}{rest}");
    let value = notebook("Waiting", task, "approval", &raw);
    let run = write_run(&dir, "run-1", &value);
    let before = fs::read(run.join("state.json")).unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let space = |c: char| if hidden().contains(&c) { ' ' } else { c };
    let shown: String = rest.chars().map(space).take(300).collect();
    let want = format!("Fix [31m it (run-1): {shown}");
    assert_eq!(note(&o), want, "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

#[test]
fn a_changed_paper_note_still_asks_for_the_paper() {
    let dir = folder("changed");
    let raw = "Step build: the paper spec is not as its writer left it.\u{1b}[2K";
    write_run(&dir, "run-1", &stopped(raw));
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = "Step build: the paper spec is not as its writer left it. [2K";
    assert_eq!(note(&o), want, "{}", out(&o));
    let all = lines(&o);
    let back = "A person must put the paper back first.";
    assert!(all.iter().any(|l| l == back), "{}", out(&o));
}

#[test]
fn status_wait_prints_the_note_with_spaces() {
    let dir = folder("wait");
    let raw = "Step build: a\u{1b}[2Kb\u{202e}c";
    write_run(&dir, "run-1", &stopped(raw));
    let o = cu(&dir, &["status", "--wait", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(note(&o), "Step build: a [2Kb c", "{}", out(&o));
}

// ---------------------------------------------------------------------
// A run with a simulated `claude`
// ---------------------------------------------------------------------

/// A sheet with no inspector: copy, then one worker.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: builder
";

/// The summary of the worker, with control characters.
const SUMMARY: &str = "a\u{1b}[2Jb\nStatus:   Done\u{7}c";

/// A result line of `claude` with a bad result and the summary `SUMMARY`.
fn reply() -> String {
    let out = json!({"ok": false, "summary": SUMMARY});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": out,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

/// A new project with the factory files, the sheet and the simulated tool.
fn project() -> PathBuf {
    let dir = folder("cli");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let reply_file = dir.join("bin/reply");
    fs::write(&reply_file, reply()).unwrap();
    let script = format!("#!/bin/sh\ncat '{}'\n", reply_file.display());
    let path = dir.join("bin/claude");
    fs::write(&path, script).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
    dir
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let all = lines(o);
    let line = all.iter().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", out(o)));
    line["Run:".len()..].trim().to_owned()
}

#[test]
fn a_bad_worker_summary_prints_with_spaces() {
    let dir = project();
    let args = ["--min-free-gb", "0", "run", "a task"];
    let o = cu(&dir, &args);
    let shown = "a [2Jb Status:   Done c";
    let value = note(&o);
    assert!(value.contains(shown), "{}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{}", out(&o));
    let errors = String::from_utf8_lossy(&o.stderr);
    assert!(!errors.contains(bad), "{}", out(&o));
    let status: Vec<String> = lines(&o)
        .into_iter()
        .filter(|l| l.starts_with("Status:"))
        .collect();
    // The run stopped at the bad result, not at the setup.
    assert_eq!(status, ["Status:   Stopped"], "{}", out(&o));
    let id = id(&o);
    let o = cu(&dir, &["status", id.as_str()]);
    assert!(note(&o).contains(shown), "{}", out(&o));
    // The notebook keeps the summary as the worker gave it.
    let path = run_dir(&dir, &id).join("state.json");
    let state: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let kept = state["note"].as_str().unwrap_or_default();
    assert!(kept.contains(SUMMARY), "{state}");
}
