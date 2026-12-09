//! Tests of the line `Cause:` with control characters and terminal codes
//! in the line of the inspector. They use the built command and a
//! simulated `claude`. No AI, no network.

use serde_json::{Value, json};
use std::ops::Deref;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The start of the line `Cause:`. The value starts at character 11.
const HEAD: &str = "Cause:    ";

/// A test folder. A drop removes it.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Deref for Temp {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

/// A new empty folder. The path is the full one, as the computer gives it.
fn folder(name: &str) -> Temp {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = env::temp_dir().join(format!("cu-cause-{name}-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Temp(fs::canonicalize(&dir).unwrap())
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.env("GIT_AUTHOR_NAME", "t");
    command.env("GIT_AUTHOR_EMAIL", "t@t");
    command.env("GIT_COMMITTER_NAME", "t");
    command.env("GIT_COMMITTER_EMAIL", "t@t");
    assert!(command.status().unwrap().success());
}

/// The built command, with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin").display().to_string();
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{bin}:{path}"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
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

/// The value of the line `Cause:`. The output must have one such line.
fn cause(o: &Output) -> String {
    let all = lines(o);
    let values = all.iter().filter_map(|l| l.strip_prefix(HEAD));
    let found: Vec<&str> = values.collect();
    assert_eq!(found.len(), 1, "{}", out(o));
    found[0].to_owned()
}

/// The run id in the line `Run:`.
fn id(o: &Output) -> String {
    let all = lines(o);
    let line = all.iter().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", out(o)));
    line["Run:".len()..].trim().to_owned()
}

fn run_dir(dir: &Path, id: &str) -> PathBuf {
    dir.join(".codeumbrella/runs").join(id)
}

/// The notebook of the run in `run`.
fn notebook(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// A notebook of a run that stopped at the step `build`. `line` is the
/// line of the inspector.
fn stopped(line: &str) -> Value {
    json!({
        "task": "a task",
        "status": "Stopped",
        "at": "build",
        "note": "Step build: it broke",
        "answer": null,
        "tries": {},
        "results": {},
        "prints": {},
        "last": null,
        "starts": 1,
        "inspector": line
    })
}

/// Writes `value` as the notebook of the run `id` in the project `dir`.
fn write_run(dir: &Path, id: &str, value: &Value) -> PathBuf {
    let run = run_dir(dir, id);
    fs::create_dir_all(&run).unwrap();
    let text = serde_json::to_string_pretty(value).unwrap();
    fs::write(run.join("state.json"), text).unwrap();
    run
}

/// Each character of the set of D1 of the spec.
fn hidden() -> Vec<char> {
    let mut codes: Vec<u32> = (0..=0x1f).collect();
    codes.extend(0x7f..=0x9f);
    codes.push(0x61c);
    codes.extend(0x200e..=0x200f);
    codes.extend(0x2028..=0x202e);
    codes.extend(0x2066..=0x2069);
    codes.into_iter().filter_map(char::from_u32).collect()
}

/// The characters of the set that start a terminal code.
const STARTS: [char; 7] = [
    '\u{1b}', '\u{90}', '\u{98}', '\u{9b}', '\u{9d}', '\u{9e}', '\u{9f}',
];

/// Each character of the set that `status` prints as one space.
fn spaced() -> Vec<char> {
    let all = hidden().into_iter();
    all.filter(|c| !STARTS.contains(c)).collect()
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

/// Runs `status` on a stopped run with the inspector line `raw`. Checks
/// that the output has no hidden character. Gives back the cause.
fn shown(dir: &Path, raw: &str) -> String {
    write_run(dir, "run-1", &stopped(raw));
    let o = cu(dir, &["status", "run-1"]);
    assert!(o.status.success(), "{raw:?}: {}", out(&o));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(!text.contains(bad), "{raw:?}: {}", out(&o));
    cause(&o)
}

// ---------------------------------------------------------------------
// `status` on run folders that the test writes. There is no `lock` file,
// so the repair does nothing and makes no call of `ps`.
// ---------------------------------------------------------------------

#[test]
fn status_removes_the_codes_and_prints_a_space_for_each_other_character() {
    let raw = "a\u{1b}[2Kb\nStatus:   Done\rc\td\u{7f}e\u{9b}f\u{0}g";
    let dir = folder("status");
    let run = write_run(&dir, "run-1", &stopped(raw));
    let before = fs::read(run.join("state.json")).unwrap();
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "Note:     Step build: it broke".to_owned(),
        "Cause:    ab Status:   Done c d e g".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
    // The command does not change the notebook.
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
}

#[test]
fn each_other_hidden_character_becomes_one_space() {
    let dir = folder("each");
    for c in spaced() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        assert_eq!(shown(&dir, &raw), "a b", "{code:#x}");
    }
}

#[test]
fn status_keeps_each_other_character() {
    let dir = folder("kept");
    for c in KEPT.chars() {
        let code = u32::from(c);
        let raw = format!("a{c}b");
        write_run(&dir, "run-1", &stopped(&raw));
        let o = cu(&dir, &["status", "run-1"]);
        assert!(o.status.success(), "{code:#x}: {}", out(&o));
        assert_eq!(cause(&o), raw, "{code:#x}: {}", out(&o));
    }
}

#[test]
fn a_cause_of_only_codes_prints_no_line_cause() {
    let dir = folder("empty");
    let run = write_run(&dir, "run-1", &stopped("\u{1b}["));
    let o = cu(&dir, &["status", "run-1"]);
    assert!(o.status.success(), "{}", out(&o));
    let want = [
        "Run:      run-1".to_owned(),
        "Status:   Stopped".to_owned(),
        "Note:     Step build: it broke".to_owned(),
        "To continue: codeumbrella resume run-1".to_owned(),
        RESUME.to_owned(),
        format!("More:     {}", run.join("log.jsonl").display()),
    ];
    assert_eq!(lines(&o), want, "{}", out(&o));
}

#[test]
fn the_limit_of_the_cause_comes_after_hide() {
    let dir = folder("limit");
    let codes = format!("{}{}", "\u{1b}[31m".repeat(100), "é".repeat(350));
    assert_eq!(shown(&dir, &codes), "é".repeat(300));
    let tabs = format!("{}{}", "\t".repeat(150), "é".repeat(250));
    let want = format!("{}{}", " ".repeat(150), "é".repeat(150));
    assert_eq!(shown(&dir, &tabs), want);
    // A code at the limit does not use one of the 300 characters.
    let edge = format!("{}\u{1b}[31mxyz", "é".repeat(299));
    assert_eq!(shown(&dir, &edge), format!("{}x", "é".repeat(299)));
}

// ---------------------------------------------------------------------
// A run with a simulated `claude`
// ---------------------------------------------------------------------

/// The simulated `claude`. `BIN` is its folder. It counts the calls of the
/// inspector and the calls of each other step. The call with the number
/// `c` prints the file `<name>.<c>`, or the file `<name>.last`.
const CLAUDE: &str = r#"case "$*" in
*'the step "inspect"'*) n=inspect ;;
*) n=step ;;
esac
c=0
[ ! -f "BIN/$n.count" ] || c=$(cat "BIN/$n.count")
c=$((c + 1))
echo "$c" > "BIN/$n.count"
f="BIN/$n.$c"
[ -f "$f" ] || f="BIN/$n.last"
cat "$f""#;

/// A sheet with the `inspector` line: copy, then one worker.
const SHEET: &str = r"start: copy
inspector: {role: inspector, max_starts: 3, max_dollars: 200}
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: builder
";

/// A new project with the factory files, the sheet and the simulated tool.
fn project() -> Temp {
    let dir = folder("cli");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let bin = dir.join("bin").display().to_string();
    let script = CLAUDE.replace("BIN", &bin);
    let path = dir.join("bin/claude");
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
    dir
}

/// Writes a file into the folder `bin` of the project.
fn put(dir: &Path, name: &str, content: &str) {
    fs::write(dir.join("bin").join(name), content).unwrap();
}

/// A result line of `claude` with this summary and a cost of 0.25 dollars.
fn reply(summary: &str) -> String {
    let out = json!({"ok": true, "summary": summary});
    let line = json!({
        "type": "result",
        "is_error": false,
        "result": "",
        "structured_output": out,
        "total_cost_usd": 0.25
    });
    format!("{line}\n")
}

/// A result line of `claude` with an error and a cost of 0.25 dollars.
const ERROR: &str = concat!(
    r#"{"type":"result","is_error":true,"#,
    r#""result":"ENOTFOUND api","total_cost_usd":0.25}"#,
    "\n",
);

/// The first line of the inspector, with a code and a tab.
const RAW: &str = "For the person: the disk\u{1b}[31m is\tfull.";

/// What `status` prints for `RAW`.
const SHOWN: &str = "For the person: the disk is full.";

/// The words of `run` with no check of the free disk space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

#[test]
fn a_stopped_run_prints_the_cause_with_no_codes() {
    let dir = project();
    let tail = "Cause: computer: no free space.\nProof: the err file.";
    let summary = format!("{RAW}\n{tail}");
    put(&dir, "step.last", ERROR);
    put(&dir, "inspect.last", &reply(&summary));
    let o = cu(&dir, &RUN);
    assert!(o.status.success(), "{}", out(&o));
    assert_eq!(cause(&o), SHOWN, "{}", out(&o));
    let id = id(&o);
    let o = cu(&dir, &["status", id.as_str()]);
    assert_eq!(cause(&o), SHOWN, "{}", out(&o));
    let o = cu(&dir, &["status", "--wait", id.as_str()]);
    assert_eq!(cause(&o), SHOWN, "{}", out(&o));
    // The notebook keeps the line as the inspector gave it.
    let state = notebook(&run_dir(&dir, &id));
    assert_eq!(state["inspector"], RAW, "{state}");
}
