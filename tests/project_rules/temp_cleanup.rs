//! Tests of the temp folders of the test files. The one source of a temp
//! folder is `temp_folder` in `tests/common/mod.rs`. Its guard removes the
//! folder at the end of a test, also after a bad result.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::symlink;
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// The text that reads the temp folder of the computer. Only the shared
/// module can have it. The two parts keep it out of this file.
const DIRECT: &str = concat!("temp_dir", "()");

/// The path of the shared module from the folder `tests`.
const SHARED: &str = "common/mod.rs";

/// The name of this file. Its sample texts are not code of a test.
const OWN: &str = "project_rules/temp_cleanup.rs";

/// The test files of the small run. They are short and fast. Each row
/// has the area folder and the file.
const SMALL: [(&str, &str); 4] = [
    ("sheet", "attacker"),
    ("main", "queue"),
    ("engine", "remove_alive"),
    ("engine", "reset_tries"),
];

/// The time limit of the child `cargo test` of the small run.
const LIMIT: Duration = Duration::from_secs(1200);

/// The maximum of kept folder names in a message.
const SHOWN: usize = 10;

/// The line that turns on the Clippy check in a test file. With it,
/// Clippy refuses `let _ =` before a guard.
const LINT: &str = "#![deny(clippy::let_underscore_must_use)]";

/// The ends of a chain that keep only the path of a guard.
const ENDS: [&str; 3] = [".to_path_buf()", ".to_owned()", ".into()"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

/// Each `.rs` file in `tests` and in its folders. A row has the path from
/// `tests` and the text.
fn test_files() -> Vec<(String, String)> {
    let top = root().join("tests");
    let mut found = Vec::new();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        let entries = fs::read_dir(&next).expect("read a folder");
        for entry in entries {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path.strip_prefix(&top).expect("in tests");
                let name = rel.to_string_lossy().into_owned();
                found.push((name, read(&path)));
            }
        }
    }
    found.sort();
    found
}

/// The names of the functions of `text` that give back a guard.
fn makers(text: &str) -> Vec<String> {
    let mut names = vec!["temp_folder".to_owned(), "guard".to_owned()];
    for part in text.split("fn ").skip(1) {
        let Some((name, rest)) = part.split_once('(') else {
            continue;
        };
        let head = rest.split('{').next().unwrap_or_default();
        let gives = head.split("->").nth(1).unwrap_or_default();
        if gives.contains("TempDir") {
            names.push(name.trim().to_owned());
        }
    }
    names
}

/// The names of the guard makers that `text` drops at once with `let _ =`.
fn dropped_at_once(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let flat = words.join(" ");
    let mut found = makers(&flat);
    found.retain(|name| {
        let own = format!("let _ = {name}(");
        let shared = format!("let _ = common::{name}(");
        flat.contains(&own) || flat.contains(&shared)
    });
    found
}

/// The text after the `)` that closes a start of a function. `rest`
/// starts after the `(` of that start.
fn after_start(rest: &str) -> &str {
    let mut depth = 1_usize;
    let mut in_text = false;
    let mut before = ' ';
    for (at, c) in rest.char_indices() {
        if c == '"' && before != '\\' {
            in_text = !in_text;
        } else if !in_text && c == '(' {
            depth += 1;
        } else if !in_text && c == ')' {
            depth -= 1;
            if depth == 0 {
                return &rest[at + 1..];
            }
        }
        before = c;
    }
    ""
}

/// `after` is the text after a function that gives a guard. The result
/// tells if that text keeps only the path. Then the guard goes at once.
fn only_path(after: &str) -> bool {
    let after = after.trim_start();
    let after = after.strip_prefix(".path()").unwrap_or(after);
    let after = after.trim_start();
    ENDS.iter().any(|end| after.starts_with(end))
}

/// A character of a name.
fn in_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Tells if `text` starts the function `name` and keeps only the path.
fn keeps_no_guard(text: &str, name: &str) -> bool {
    let start = format!("{name}(");
    for (at, _) in text.match_indices(&start) {
        let longer_name = text[..at].ends_with(in_name);
        let after = after_start(&text[at + start.len()..]);
        if !longer_name && only_path(after) {
            return true;
        }
    }
    false
}

/// The names of the guard makers of `text` that keep only the path.
fn path_only(text: &str) -> Vec<String> {
    let mut found = makers(text);
    found.retain(|name| keeps_no_guard(text, name));
    found
}

/// The last 30 lines of the output of a command.
fn tail(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let from = lines.len().saturating_sub(30);
    lines[from..].join("\n")
}

/// Sends a signal with `kill` and tells if the result is good. A sandbox
/// of a worker can refuse `kill`. Then the result is not good.
fn signal(kind: &str, target: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args([kind, target]).stderr(Stdio::null());
    kill.status().is_ok_and(|status| status.success())
}

/// True if this computer does not let the test use `kill`. It tries
/// `kill` on a `sleep` of 5 seconds in its own group.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let mut command = Command::new("sleep");
    command.arg("5").stdin(Stdio::null()).process_group(0);
    let mut child = command.spawn().expect("start sleep");
    let pid = child.id().to_string();
    let sees = signal("-0", &pid);
    let stops = signal("-KILL", &format!("-{pid}"));
    child.wait().expect("wait for sleep");
    let skipped = !(sees && stops);
    if skipped {
        eprintln!("skipped: kill cannot run here");
    }
    skipped
}

/// Stops each `process` in the group of `child`. Then it waits for the
/// child. When the sandbox refuses each stop, it does not wait.
fn stop_group(child: &mut Child) {
    let group = format!("-{}", child.id());
    let stopped = signal("-KILL", &group) || child.kill().is_ok();
    if stopped {
        child.wait().expect("wait for the child");
    }
}

/// Waits for the end of `child` and tells if its result is good. After
/// `limit`, it stops the group of the child and gives `None`.
fn finish(child: &mut Child, limit: Duration) -> Option<bool> {
    let end = Instant::now() + limit;
    loop {
        let found = child.try_wait().expect("read the child");
        if let Some(status) = found {
            return Some(status.success());
        }
        if Instant::now() >= end {
            stop_group(child);
            return None;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until no `process` has the number `pid`, 10 seconds at the
/// maximum. It tells if the `process` is gone.
fn gone(pid: &str) -> bool {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        if !signal("-0", pid) {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// The message for a child with a bad result, or `None` for a good one.
/// `good` is `None` after the time limit. `line` is the command.
fn child_problem(line: &str, good: Option<bool>, output: &str) -> Option<String> {
    let limit = LIMIT.as_secs();
    match good {
        Some(true) => None,
        Some(false) => Some(format!("a bad result of: {line}\n{output}")),
        None => Some(format!("no end after {limit} seconds of: {line}\n{output}")),
    }
}

/// The message for kept folders, or `None` with no kept folder. It shows
/// `SHOWN` names at the maximum. `line` is the command.
fn kept_problem(line: &str, kept: &[String]) -> Option<String> {
    if kept.is_empty() {
        return None;
    }
    let count = kept.len();
    let shown: Vec<&str> = kept.iter().take(SHOWN).map(String::as_str).collect();
    let names = shown.join(", ");
    let head = format!("{count} folders stay after: {line}");
    Some(format!("{head}\nthe first: {names}"))
}

/// The sorted names in `dir` that a test or `install.sh` made.
fn kept_names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).expect("read the temp folder");
    let mut kept = Vec::new();
    for entry in entries {
        let name = entry.expect("read an entry").file_name();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("cu-") || name.starts_with("codeumbrella") {
            kept.push(name);
        }
    }
    kept.sort();
    kept
}

#[test]
fn the_shared_function_gives_a_new_empty_folder() {
    let dir = common::temp_folder("empty");
    assert!(dir.path().is_dir(), "{}", dir.path().display());
    let entries = fs::read_dir(dir.path()).expect("read the folder");
    assert_eq!(entries.count(), 0, "{}", dir.path().display());
}

/// The temp folder of the computer is the one that the standard library
/// gives. On a Mac with no `TMPDIR`, it is not `/tmp`. The function value
/// keeps the text of `DIRECT` out of this file.
#[test]
fn the_folder_is_in_the_temp_folder_with_its_name() {
    let dir = common::temp_folder("named");
    let computer: fn() -> PathBuf = std::env::temp_dir;
    let base = fs::canonicalize(computer()).expect("the temp folder");
    assert_eq!(dir.path().parent(), Some(base.as_path()));
    let name = dir.path().file_name().expect("a name");
    let name = name.to_string_lossy();
    assert!(name.starts_with("cu-"), "{name}");
    assert!(name.contains("named"), "{name}");
}

/// The name is `cu-`, the name of the test, the `process` number and a
/// count, with `-` between them.
#[test]
fn the_folder_name_holds_the_process_number() {
    let dir = common::temp_folder("pid");
    let name = dir.path().file_name().expect("a name");
    let name = name.to_string_lossy();
    let start = format!("cu-pid-{}-", std::process::id());
    let Some(count) = name.strip_prefix(start.as_str()) else {
        panic!("{name} does not start with {start}");
    };
    assert!(count.parse::<u64>().is_ok(), "{name}");
}

#[test]
fn the_folder_has_the_full_path_of_the_computer() {
    let dir = common::temp_folder("full");
    let full = fs::canonicalize(dir.path()).expect("the full path");
    assert_eq!(dir.path(), full);
}

#[test]
fn two_folders_with_one_name_are_different() {
    let first = common::temp_folder("same");
    let second = common::temp_folder("same");
    assert_ne!(first.path(), second.path());
    fs::write(first.join("file"), "x").expect("write a file");
    let entries = fs::read_dir(second.path()).expect("read the folder");
    assert_eq!(entries.count(), 0, "{}", second.path().display());
}

/// A folder from an earlier test command can have the name of a new
/// folder. This test makes such folders for the next 200 counts.
#[test]
fn the_shared_function_first_removes_a_folder_from_before() {
    let first = common::temp_folder("before");
    let path = first.path().to_path_buf();
    drop(first);
    let base = path.parent().expect("a parent");
    let name = path.file_name().expect("a name").to_string_lossy();
    let (start, count) = name.rsplit_once('-').expect("a count");
    let count: u64 = count.parse().expect("a number");
    let mut old = Vec::new();
    for add in 1..=200 {
        let made = base.join(format!("{start}-{}", count + add));
        fs::create_dir_all(made.join("inner")).expect("make a folder");
        fs::write(made.join("inner/file"), "x").expect("write a file");
        old.push(common::guard(made));
    }
    let dir = common::temp_folder("before");
    let same = old.iter().any(|guard| guard.path() == dir.path());
    assert!(same, "{} is not from before", dir.path().display());
    let entries = fs::read_dir(dir.path()).expect("read the folder");
    assert_eq!(entries.count(), 0, "{}", dir.path().display());
}

#[test]
fn the_guard_removes_its_folder_at_the_end() {
    let dir = common::temp_folder("end");
    let path = dir.path().to_path_buf();
    fs::create_dir_all(path.join("inner")).expect("make a folder");
    fs::write(path.join("inner/file"), "x").expect("write a file");
    drop(dir);
    assert!(!path.exists(), "the guard kept {}", path.display());
}

#[test]
fn the_guard_removes_its_folder_after_a_panic() {
    let dir = common::temp_folder("panic");
    let path = dir.path().to_path_buf();
    fs::write(path.join("file"), "x").expect("write a file");
    let done = catch_unwind(AssertUnwindSafe(move || {
        let _keep = dir;
        panic!("a bad result of a test");
    }));
    assert!(done.is_err(), "no panic");
    assert!(!path.exists(), "the guard kept {}", path.display());
}

#[test]
fn the_guard_follows_no_link_out_of_its_folder() {
    let other = common::temp_folder("other");
    fs::write(other.join("file"), "x").expect("write a file");
    let dir = common::temp_folder("link");
    let link = dir.join("link");
    symlink(other.path(), &link).expect("make a link");
    drop(dir);
    assert!(!link.exists(), "the guard kept {}", link.display());
    let kept = other.join("file");
    assert!(kept.is_file(), "the guard removed {}", kept.display());
}

#[test]
fn the_guard_of_a_named_folder_removes_it() {
    let base = common::temp_folder("base");
    let path = base.join("made by a test");
    fs::create_dir_all(path.join("inner")).expect("make a folder");
    let guard = common::guard(path.clone());
    assert_eq!(guard.path(), path);
    drop(guard);
    assert!(!path.exists(), "the guard kept {}", path.display());
    assert!(base.path().is_dir(), "the guard removed too much");
}

/// The path of the test goes through a link. The full path of the
/// computer is a different text.
#[test]
fn the_guard_of_a_named_folder_keeps_the_path_of_the_test() {
    let top = common::temp_folder("as-given");
    let target = top.join("target");
    fs::create_dir_all(target.join("made")).expect("make a folder");
    let link = top.join("link");
    symlink(&target, &link).expect("make a link");
    let given = link.join("made");
    let guard = common::guard(given.clone());
    assert_eq!(guard.path(), given);
    drop(guard);
    let made = target.join("made");
    assert!(!made.exists(), "the guard kept {}", made.display());
    assert!(target.is_dir(), "the guard removed too much");
}

/// This test reads the text of the test files.
#[test]
fn only_the_shared_module_reads_the_temp_folder_of_the_computer() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name != SHARED && text.contains(DIRECT) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "files with {DIRECT}");
}

#[test]
fn the_check_finds_a_guard_with_no_name() {
    let helper = "fn folder() -> common::TempDir {\n    todo()\n}\n";
    let bad = format!("{helper}fn t() {{\n    let _ = folder();\n}}\n");
    assert_eq!(dropped_at_once(&bad), ["folder"]);
    let direct = "let _ = common::temp_folder(\"a\");";
    assert_eq!(dropped_at_once(direct), ["temp_folder"]);
    let pair = "fn two() -> (TempDir, PathBuf) {}\nlet _ =\n    two();";
    assert_eq!(dropped_at_once(pair), ["two"]);
}

#[test]
fn the_check_accepts_a_guard_with_a_name() {
    let helper = "fn folder() -> common::TempDir {\n    todo()\n}\n";
    let good = format!("{helper}let _dir = folder();\nlet _ = other();");
    assert_eq!(dropped_at_once(&good), Vec::<String>::new());
    let plain = "fn folder() -> PathBuf {}\nlet _ = folder();";
    assert_eq!(dropped_at_once(plain), Vec::<String>::new());
}

/// This test reads the text of the test files. `let _ =` drops a guard
/// at once, so the folder goes before the test uses it.
#[test]
fn no_test_file_drops_a_guard_at_once() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name == OWN {
            continue;
        }
        for maker in dropped_at_once(&text) {
            bad.push(format!("{name}: let _ = {maker}("));
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "a guard with no name");
}

#[test]
fn the_check_finds_a_guard_that_keeps_only_its_path() {
    let helper = "fn folder() -> TempDir {\n    todo()\n}\n";
    for end in ENDS {
        let direct = format!("let p = common::temp_folder(\"a\").path(){end};");
        assert_eq!(path_only(&direct), ["temp_folder"], "{direct}");
        let made = format!("let p = guard(d.join(\"a (b\"))\n    .path()\n    {end};");
        assert_eq!(path_only(&made), ["guard"], "{made}");
        let own = format!("{helper}let p = folder(){end};");
        assert_eq!(path_only(&own), ["folder"], "{own}");
    }
}

#[test]
fn the_check_accepts_a_path_of_a_guard_that_stays() {
    let kept = "let dir = common::temp_folder(\"a\");\nlet p = dir.path().to_owned();";
    assert_eq!(path_only(kept), Vec::<String>::new(), "{kept}");
    let other = "let dir = guard(base.join(\"a\"));\nlet q: PathBuf = two().into();";
    assert_eq!(path_only(other), Vec::<String>::new(), "{other}");
    let longer = "fn folder() -> TempDir {}\nlet p = my_folder().to_path_buf();";
    assert_eq!(path_only(longer), Vec::<String>::new(), "{longer}");
}

/// This test reads the text of the test files. A chain that keeps only
/// the path drops the guard, so the folder goes before the test uses it.
#[test]
fn no_test_file_keeps_only_the_path_of_a_guard() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name == OWN {
            continue;
        }
        for maker in path_only(&text) {
            bad.push(format!("{name}: {maker}( with only the path"));
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "a guard that goes at once");
}

/// This test reads the text of the shared module.
#[test]
fn the_guard_type_has_must_use() {
    let text = read(&root().join("tests").join(SHARED));
    let parts = text.split_once("pub struct TempDir");
    let (head, _) = parts.expect("no type TempDir in the shared module");
    let attributes = head.rsplit("\n\n").next().unwrap_or_default();
    assert!(attributes.contains("#[must_use"), "{attributes}");
}

/// This test reads the text of the test files in the folder `tests`.
#[test]
fn each_test_file_turns_on_the_clippy_check_of_let_underscore() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        let shared = name.starts_with("common/");
        if !shared && !text.lines().any(|line| line == LINT) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "files with no {LINT}");
}

#[test]
fn a_child_with_an_end_gives_its_result() {
    for (lines, wanted) in [("exit 0", true), ("exit 3", false)] {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", lines]).stdin(Stdio::null());
        command.process_group(0);
        let mut child = command.spawn().expect("start a shell");
        assert_eq!(finish(&mut child, LIMIT), Some(wanted), "{lines}");
    }
}

/// The child starts a second `process` and waits for it. The time limit
/// stops the two. A sandbox of a worker can refuse `kill`. There, this
/// test prints one line and ends good.
#[test]
fn a_child_with_no_end_stops_at_the_time_limit() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("late");
    let note = dir.join("pid");
    let lines = "sleep 60 &\necho $! > \"$NOTE\"\nwait\n";
    let mut command = Command::new("/bin/sh");
    command.args(["-c", lines]).env("NOTE", &note);
    command.stdin(Stdio::null()).process_group(0);
    let mut child = command.spawn().expect("start a shell");
    let start = Instant::now();
    let good = finish(&mut child, Duration::from_secs(2));
    assert_eq!(good, None, "the child had an end");
    let took = start.elapsed();
    assert!(took < Duration::from_secs(30), "{took:?}");
    let pid = read(&note);
    assert!(gone(pid.trim()), "the process {pid} is alive");
}

#[test]
fn the_message_of_a_bad_child_shows_the_command() {
    let line = "TMPDIR=/t cargo test --offline --test queue";
    assert_eq!(child_problem(line, Some(true), "the output"), None);
    let bad = child_problem(line, Some(false), "the output");
    let bad = bad.expect("no message for a bad result");
    assert!(bad.contains(line), "{bad}");
    assert!(bad.contains("the output"), "{bad}");
    let late = child_problem(line, None, "the output");
    let late = late.expect("no message after the time limit");
    assert!(late.contains(line), "{late}");
    assert!(late.contains("1200 seconds"), "{late}");
}

#[test]
fn the_message_shows_10_kept_folders_at_the_maximum() {
    let line = "TMPDIR=/t cargo test --offline --test queue";
    assert_eq!(kept_problem(line, &[]), None);
    let kept: Vec<String> = (10..22).map(|n| format!("cu-kept-{n}")).collect();
    let text = kept_problem(line, &kept).expect("no message");
    assert!(text.contains(line), "{text}");
    assert!(text.contains("12 folders"), "{text}");
    for name in &kept[..10] {
        assert!(text.contains(name.as_str()), "no {name} in: {text}");
    }
    for name in &kept[10..] {
        assert!(!text.contains(name.as_str()), "{name} in: {text}");
    }
}

/// Runs the test files of `SMALL` with a new temp folder. Their result
/// must be good. No folder of a test stays in that temp folder.
#[test]
fn a_run_of_the_small_test_files_keeps_no_folder() {
    let tmp = common::temp_folder("small");
    let logs = common::temp_folder("small-out");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut words = vec!["test".to_owned(), "--offline".to_owned()];
    for (area, _) in SMALL {
        let target = area.to_owned();
        if !words.contains(&target) {
            words.extend(["--test".to_owned(), target]);
        }
    }
    // Only the tests of the files of `SMALL` run.
    words.push("--".to_owned());
    for (_, name) in SMALL {
        words.push(format!("{name}::"));
    }
    // A filter matches a part of a name, so `queue::` also matches `requeue::`.
    words.extend(["--skip".to_owned(), "requeue::".to_owned()]);
    let line = format!("TMPDIR={} {cargo} {}", tmp.display(), words.join(" "));
    let out = fs::File::create(logs.join("out")).expect("make a file");
    let err = out.try_clone().expect("copy a file handle");
    let mut command = Command::new(&cargo);
    command.args(&words).current_dir(root());
    command.env("TMPDIR", tmp.path()).stdin(Stdio::null());
    command.stdout(out).stderr(err).process_group(0);
    let mut child = command.spawn().expect("start cargo");
    let good = finish(&mut child, LIMIT);
    let bytes = fs::read(logs.join("out")).expect("read the output");
    if let Some(text) = child_problem(&line, good, &tail(&bytes)) {
        panic!("{text}");
    }
    if let Some(text) = kept_problem(&line, &kept_names(tmp.path())) {
        panic!("{text}");
    }
}
