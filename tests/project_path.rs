//! Tests of the project path in the settings of a Claude worker. A path with
//! a bad character stops the step before the worker starts.

use codeumbrella::claude::settings_path;
use serde_json::Value;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs, process};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The start of each error text for a bad project path.
const START: &str = "the project path";

/// The fix that each error text tells.
const FIX: &str = "Rename the folder or move the project.";

/// The bad characters that a test folder name can have.
const WORKER_CHARS: &str = "\"\\*?[]{}()\n";

/// More control characters for the tests of the function.
const CONTROL: &str = "\0\t\r\u{1f}\u{7f}\u{1b}\u{80}\u{85}\u{9f}";

/// A test folder. Its drop removes it.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A new empty folder, with its full real path.
fn scratch() -> Folder {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-path-{}-{n}", process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Folder(dir.canonicalize().unwrap())
}

/// Gives a command no git settings of the person, and a home in `top`.
fn quiet<'a>(cmd: &'a mut Command, top: &Path) -> &'a mut Command {
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("HOME", top.join("home"))
        .env("XDG_CONFIG_HOME", top.join("config"))
}

fn git(top: &Path, dir: &Path, args: &[&str]) {
    let o = quiet(&mut Command::new("git"), top)
        .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {args:?}: {o:?}");
}

/// Starts the command in `dir`, with the simulated tools first on the PATH.
fn cu(top: &Path, dir: &Path, args: &[&str]) -> Output {
    let tools = top.join("tools");
    let path = format!("{}:{}", tools.display(), env::var("PATH").unwrap());
    quiet(&mut Command::new(env!("CARGO_BIN_EXE_codeumbrella")), top)
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    format!("{stdout}{}", String::from_utf8_lossy(&o.stderr))
}

/// The id of the run that an output names.
fn id(o: &Output) -> String {
    let all = out(o);
    let found = all.lines().find_map(|l| l.strip_prefix("Run:      "));
    found.expect("a run").to_owned()
}

/// A git project with the factory files and one commit, in `top/name`.
/// The simulated tools are in `top/tools`, outside the project.
fn project(top: &Path, name: &str) -> PathBuf {
    let dir = top.join(name);
    for d in [top.join("tools"), top.join("home"), dir.clone()] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(dir.join("README.md"), "a project\n").unwrap();
    git(top, &dir, &["init", "--quiet", "--initial-branch=master"]);
    let init = cu(top, &dir, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    git(top, &dir, &["add", "-A"]);
    git(top, &dir, &["commit", "--quiet", "-m", "first"]);
    dir
}

/// Writes a simulated `claude`: a shell script in `top/tools`.
fn tool(top: &Path, script: &str) {
    let path = top.join("tools").join("claude");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
}

/// A simulated `claude`: it keeps the first settings that it gets, and
/// gives a good result. It keeps only settings that name the paper `spec`,
/// so the first such step is `plan`.
fn claude(top: &Path) -> String {
    let t = top.join("tools");
    let t = t.display();
    format!(
        r#"p=""; for a in "$@"; do [ "$p" = "--settings" ] && [ ! -f "{t}/settings.json" ] && case "$a" in *papers/spec*) true;; *) false;; esac && printf '%s' "$a" > "{t}/settings.json"; p="$a"; done
echo '{{"type":"result","is_error":false,"result":"","structured_output":{{"ok":true,"summary":"done"}}}}'"#
    )
}

/// The summary of the first `test_before` line of `log.jsonl` in the run folder.
fn plan_summary(dir: &Path, id: &str) -> String {
    let file = dir.join(".codeumbrella/runs").join(id).join("log.jsonl");
    let text = fs::read_to_string(&file).unwrap();
    let lines = text
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap());
    let mut plan = lines.filter(|v| v["step"] == "test_before");
    let line = plan.next().expect("a test_before line");
    assert_eq!(line["ok"], false, "{line}");
    line["summary"].as_str().unwrap().to_owned()
}

/// Checks the error text for the bad character `c` in the path `path`.
fn check_error(path: &str, c: char) {
    let error = settings_path(Path::new(path)).unwrap_err();
    let text = format!("{error:#}");
    assert!(text.starts_with(START), "{c:?}: {text}");
    assert!(text.contains(&format!("{c:?}")), "{c:?}: {text}");
    assert!(text.ends_with(FIX), "{c:?}: {text}");
    assert!(!text.contains(path), "{c:?}: {text}");
    assert!(!text.contains('\n'), "{c:?}: {text}");
}

#[test]
fn a_path_with_a_bad_character_gives_an_error() {
    for c in WORKER_CHARS.chars().chain(CONTROL.chars()) {
        check_error(&format!("/tmp/a{c}b"), c);
    }
}

#[test]
fn a_path_with_the_text_run_gives_an_error() {
    check_error("/tmp/{run}", '{');
}

#[test]
fn a_path_that_is_not_utf8_gives_an_error() {
    // macOS refuses such a folder name, so only a function test is possible.
    let path = Path::new(OsStr::from_bytes(b"/tmp/a\xffb"));
    let error = settings_path(path).unwrap_err();
    let text = format!("{error:#}");
    assert!(text.starts_with(START), "{text}");
    assert!(text.contains("UTF-8"), "{text}");
    assert!(text.ends_with(FIX), "{text}");
    assert!(!text.contains("/tmp/"), "{text}");
}

#[test]
fn a_usual_path_comes_back_as_the_same_text() {
    let paths = [
        "/Users/a/my project",
        "/tmp/a-b_c.d",
        "/x/it's",
        "/x/\u{fc}ber",
        "/x/a+b@c!d#e,f;g=h&i~j$k%l",
        "/x/a\u{a0}b c<d>e|f^g:h`i",
    ];
    for text in paths {
        let found = settings_path(Path::new(text)).unwrap();
        assert_eq!(found, text);
    }
}

#[test]
fn a_claude_worker_does_not_start_in_a_project_path_with_a_bad_character() {
    for c in WORKER_CHARS.chars() {
        let top = scratch();
        let dir = project(&top.0, &format!("a{c}b"));
        let started = top.0.join("tools/started");
        tool(&top.0, &format!("touch \"{}\"", started.display()));
        let args = ["--min-free-gb", "0", "run", "a task"];
        let run = cu(&top.0, &dir, &args);
        let all = out(&run);
        assert!(all.contains("Status:   Stopped"), "{c:?}: {all}");
        assert!(!started.exists(), "{c:?}: a claude command started");
        let summary = plan_summary(&dir, &id(&run));
        let want = format!("Step test_before: {START}");
        assert!(summary.starts_with(&want), "{c:?}: {summary}");
        assert!(summary.contains(&format!("{c:?}")), "{c:?}: {summary}");
    }
}

#[test]
fn a_usual_project_path_gives_settings_that_are_correct_json() {
    let top = scratch();
    let dir = project(&top.0, "my project's");
    tool(&top.0, &claude(&top.0));
    let args = ["--min-free-gb", "0", "run", "a task"];
    let run = cu(&top.0, &dir, &args);
    assert!(out(&run).contains("Status:   Waiting"), "{}", out(&run));
    let id = id(&run);
    // The file holds the settings of the first worker step, `plan`.
    let file = top.0.join("tools/settings.json");
    let text = fs::read_to_string(&file).unwrap();
    let settings: Value = serde_json::from_str(&text).unwrap();
    let allow = settings["permissions"]["allow"].as_array().unwrap();
    let folder = format!("{}/.codeumbrella/runs/{id}", dir.display());
    let rule = format!("Edit(/{folder}/papers/spec/**)");
    let found = allow.iter().any(|r| r.as_str() == Some(rule.as_str()));
    assert!(found, "{rule}: {text}");
}
