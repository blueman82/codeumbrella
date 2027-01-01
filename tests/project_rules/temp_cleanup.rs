//! Tests of the temp folders of the test files. The one source of a temp
//! folder is `temp_folder` in `tests/common/mod.rs`. Its guard removes the
//! folder at the end of a test, also after a bad result. The guard also
//! checks that the folder is gone. `tests/temp_folders` looks for the folders
//! that stay after all tests.
//!
//! They also test `start` of that file. Its guard stops a command and the
//! group of that command at the end of a test.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// The text that reads the temp folder of the computer. Only the shared
/// module can have it. The two parts keep it out of this file.
const DIRECT: &str = concat!("temp_dir", "()");

/// The path of the shared module from the folder `tests`.
const SHARED: &str = "common/mod.rs";

/// The name of this file. Its sample texts are not code of a test.
const OWN: &str = "project_rules/temp_cleanup.rs";

/// The line that turns on the Clippy check in a test file. With it,
/// Clippy refuses `let _ =` before a guard.
const LINT: &str = "#![deny(clippy::let_underscore_must_use)]";

/// The ends of a chain that keep only the path of a guard.
const ENDS: [&str; 3] = [".to_path_buf()", ".to_owned()", ".into()"];

/// The value that gives the child test the folder that stays.
const STAYS: &str = "CU_TEMP_CLEANUP_STAYS";

/// The value that gives the child test the file for its folder name.
const KILLED: &str = "CU_TEMP_CLEANUP_KILLED";

/// The value that gives the child test the project for its bad result.
const FAILS: &str = "CU_TEMP_CLEANUP_FAILS";

/// The value that tells the child test that `kill` does not work.
const REFUSED: &str = "CU_TEMP_CLEANUP_REFUSED";

/// The id of the run in that project.
const RUN: &str = "run-1-0001";

/// A `ps` that makes the file `at-work` and then works for 600 seconds. The
/// command that started it waits for its end.
const SLOW_PS: &str = "#!/bin/sh\n: > at-work\nsleep 600\n";

/// Starts a command with its output in the file `$1`. The command and each
/// command that it starts keep the pipe of the test open as number 9.
const KEEP: &str = r#"out=$1; shift; exec 9>&1 "$@" > "$out" 2>&1"#;

/// The test files of the automatic start.
const STARTERS: [&str; 3] = [
    "main/auto_start.rs",
    "main/auto_start_faults.rs",
    "main/auto_start_holds.rs",
];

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

/// Starts the shell commands `lines` in their own `process` group. The
/// output goes into the file `out`. The value `NOTE` is the path `note`.
fn shell(lines: &str, out: &Path, note: &Path) -> Child {
    let file = fs::File::create(out).expect("make a file");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", lines]).env("NOTE", note);
    command.stdin(Stdio::null()).stdout(file).process_group(0);
    command.spawn().expect("start a shell")
}

/// Gives a sign when no command has the other end of `pipe` open.
fn closed(mut pipe: ChildStdout) -> mpsc::Receiver<()> {
    let (send, end) = mpsc::channel();
    thread::spawn(move || {
        pipe.read_to_end(&mut Vec::new()).ok();
        send.send(()).ok();
    });
    end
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

/// The parent folder has no write right, so its inner folder stays. The
/// guard then gives a bad result with the path.
#[test]
fn a_folder_that_stays_is_a_bad_result_of_its_test() {
    let base = common::temp_folder("stays");
    let parent = base.join("locked");
    let inner = parent.join("inner");
    fs::create_dir_all(&inner).expect("make a folder");
    let mode = fs::Permissions::from_mode;
    fs::set_permissions(&parent, mode(0o555)).expect("chmod");
    // A person with full rights (for example root) can write anyway.
    let can_write = fs::create_dir(parent.join("probe")).is_ok();
    let guard = common::guard(inner.clone());
    let done = catch_unwind(AssertUnwindSafe(move || drop(guard)));
    fs::set_permissions(&parent, mode(0o755)).expect("chmod");
    if can_write {
        return;
    }
    let cause = done.expect_err("the guard told nothing");
    let text = cause.downcast_ref::<String>().expect("a text");
    assert!(text.contains(&inner.display().to_string()), "{text}");
}

/// Drops a guard in a panic, only in a child of the next test. A second
/// panic of the guard stops the child with a signal.
#[test]
fn panic_child() {
    let Some(inner) = env::var_os(STAYS) else {
        return;
    };
    let guard = common::guard(PathBuf::from(inner));
    let done = catch_unwind(AssertUnwindSafe(move || {
        let _keep = guard;
        panic!("a bad result of a test");
    }));
    assert!(done.is_err(), "no panic");
}

/// The folder stays after a panic of the test. The guard then only writes
/// the path to the error output.
#[test]
fn a_folder_that_stays_after_a_panic_gives_only_a_line() {
    let base = common::temp_folder("panic-stays");
    let parent = base.join("locked");
    let inner = parent.join("inner");
    fs::create_dir_all(&inner).expect("make a folder");
    let out = base.join("out");
    let file = fs::File::create(&out).expect("make a file");
    let mut command = Command::new(env::current_exe().expect("own path"));
    command.args(["temp_cleanup::panic_child", "--exact", "--nocapture"]);
    command.env(STAYS, &inner).process_group(0);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    command.stderr(file);
    let mode = fs::Permissions::from_mode;
    fs::set_permissions(&parent, mode(0o555)).expect("chmod");
    // A person with full rights (for example root) can write anyway.
    let can_write = fs::create_dir(parent.join("probe")).is_ok();
    let started = command.spawn();
    let good = started.map(|mut child| {
        // The output file shows that the child works.
        common::ended(&mut child, &out, common::SILENCE)
    });
    fs::set_permissions(&parent, mode(0o755)).expect("chmod");
    let good = good.expect("start the child test");
    let text = read(&out);
    assert_eq!(good, Some(true), "{text}");
    if can_write {
        return;
    }
    assert!(text.contains(&inner.display().to_string()), "{text}");
}

/// The test can remove its folder itself. This is no fault.
#[test]
fn a_folder_that_the_test_removed_is_a_good_result() {
    let dir = common::temp_folder("gone");
    let path = dir.path().to_path_buf();
    fs::remove_dir_all(&path).expect("remove the folder");
    drop(dir);
    assert!(!path.exists(), "{}", path.display());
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
    let dir = common::temp_folder("result");
    let out = dir.join("out");
    for (lines, wanted) in [("exit 0", true), ("exit 3", false)] {
        let mut child = shell(lines, &out, &dir.join("note"));
        let good = common::ended(&mut child, &out, common::SILENCE);
        assert_eq!(good, Some(wanted), "{lines}");
    }
}

/// The child starts a second `process` and waits for it. After 2 seconds
/// with no output, the two stop. A sandbox of a worker can refuse `kill`.
/// There, this test prints one line and ends good.
#[test]
fn a_child_with_no_output_stops_with_its_group() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("late");
    let (out, note) = (dir.join("out"), dir.join("pid"));
    let lines = "sleep 600 &\necho $! > \"$NOTE\"\nwait\n";
    let start = Instant::now();
    let mut child = shell(lines, &out, &note);
    let size = || fs::metadata(&note).map_or(0, |data| data.len());
    let what = "the number of the child";
    common::wait_for(common::SILENCE, what, size, || size() > 0);
    let limit = Duration::from_secs(2);
    let good = common::ended(&mut child, &out, limit);
    assert_eq!(good, None, "the child had an end");
    let pid = read(&note);
    let pid = pid.trim();
    let gone = || !signal("-0", pid);
    common::wait_for(common::SILENCE, "the end of sleep", || 0, gone);
    // Without a stop, the two end after 600 seconds.
    let took = start.elapsed();
    assert!(took < Duration::from_secs(500), "{took:?}");
}

/// The child works for a longer time than the limit, but it has output.
#[test]
fn a_child_with_output_does_not_stop_at_the_limit() {
    let dir = common::temp_folder("output");
    let out = dir.join("out");
    let lines = "for i in $(seq 40); do echo $i; sleep .1; done";
    let start = Instant::now();
    let mut child = shell(lines, &out, &dir.join("note"));
    let limit = Duration::from_secs(3);
    let good = common::ended(&mut child, &out, limit);
    assert_eq!(good, Some(true), "{}", read(&out));
    assert_eq!(read(&out).lines().count(), 40);
    assert!(start.elapsed() > limit, "the child was too short");
}

/// The command gives no output, so it stops after the limit of 1 second.
#[test]
fn a_command_with_no_output_gives_no_result_after_the_limit() {
    if skip() {
        return;
    }
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 600"]);
    let start = Instant::now();
    let found = common::output_in(&mut command, Duration::from_secs(1));
    assert!(found.is_none(), "the command had an end: {found:?}");
    // Without a stop, the command ends after 600 seconds.
    let took = start.elapsed();
    assert!(took < Duration::from_secs(500), "{took:?}");
}

/// Makes a folder and then works for 600 seconds, only in a child of the
/// next test.
#[test]
fn killed_child() {
    let Some(note) = env::var_os(KILLED) else {
        return;
    };
    let dir = common::temp_folder("killed-child");
    let path = dir.path().display().to_string();
    fs::write(note, path).expect("write a file");
    thread::sleep(Duration::from_secs(600));
}

/// A kill keeps the folders of a test command. That is no fault of a test,
/// so the next full check does not count them.
#[test]
fn a_folder_of_a_killed_test_is_not_in_the_record() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("killed");
    let (record, note) = (dir.join("record"), dir.join("note"));
    let mut command = Command::new(env::current_exe().expect("own path"));
    command.args(["temp_cleanup::killed_child", "--exact"]);
    command.env(KILLED, &note).env(common::RECORD_FILE, &record);
    command.env("TMPDIR", dir.path()).process_group(0);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    let mut child = command.spawn().expect("start the child test");
    let size = || fs::metadata(&note).map_or(0, |data| data.len());
    let what = "the folder of the child";
    common::wait_for(common::SILENCE, what, size, || size() > 0);
    let stopped = signal("-KILL", &format!("-{}", child.id()));
    assert!(stopped, "no kill of the child");
    let status = child.wait().expect("wait for the child");
    assert!(!status.success(), "the child had a good end");
    let path = PathBuf::from(read(&note));
    assert!(path.is_dir(), "no folder {}", path.display());
    assert_eq!(common::take_kept(&record), Vec::<String>::new());
}

/// Gives a bad result while the built command is at work, only in a child of
/// the next test. The file `group` gets the number of the command.
#[test]
fn failed_child() {
    let Some(dir) = env::var_os(FAILS) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["status", "--wait", RUN]).current_dir(&dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.stdin(Stdio::null()).stdout(Stdio::null());
    command.stderr(Stdio::null());
    let live = common::start(&mut command);
    fs::write(dir.join("group"), live.id().to_string()).expect("write a file");
    let at_work = || dir.join("at-work").exists();
    common::wait_for(common::SILENCE, "a command at work", || 0, at_work);
    panic!("a bad result of a test");
}

/// The command waits for a simulated `ps`, and that `ps` waits for a `sleep`.
/// Each of them keeps the pipe of this test open. So the pipe closes only when
/// no command of the failed test stays.
#[test]
fn a_failed_test_leaves_no_command() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("failed");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("make a folder");
    common::put_tool(&bin, "ps", SLOW_PS);
    let run = dir.join(".codeumbrella/runs").join(RUN);
    fs::create_dir_all(&run).expect("make a folder");
    // With a number in this file, the command starts `ps`.
    fs::write(run.join("lock"), "1").expect("write a file");
    let out = dir.join("out");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", KEEP, "sh"]).arg(&out);
    command.arg(env::current_exe().expect("own path"));
    command.args(["temp_cleanup::failed_child", "--exact"]);
    command.env(FAILS, dir.path());
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut child = common::start(&mut command);
    let end = closed(child.stdout.take().expect("the pipe"));
    let good = common::ended(&mut child, &out, common::SILENCE);
    let gone = end.recv_timeout(common::SILENCE).is_ok();
    if !gone {
        // This test also keeps no command after its own bad result.
        signal("-KILL", &format!("-{}", read(&dir.join("group"))));
    }
    let text = read(&out);
    assert_eq!(good, Some(false), "{text}");
    assert!(text.contains("a bad result of a test"), "{text}");
    assert!(gone, "a command of the failed test stays: {text}");
}

/// The test has no bad result here. The guard also stops the shell and its
/// `sleep`, and it waits for the shell. `kill -0` still finds an ended child
/// if no command waited for it.
#[test]
fn the_end_of_a_good_test_stops_the_group_and_waits() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("good-end");
    let sign = dir.join("at-work");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 600 &\n: > \"$NOTE\"\nwait\n"]);
    command.env("NOTE", &sign).stderr(Stdio::null());
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut live = common::start(&mut command);
    let end = closed(live.stdout.take().expect("the pipe"));
    let pid = live.id().to_string();
    let at_work = || sign.exists();
    common::wait_for(common::SILENCE, "a command at work", || 0, at_work);
    drop(live);
    let stays = signal("-0", &pid);
    let gone = end.recv_timeout(common::SILENCE).is_ok();
    if !gone {
        // This test also keeps no command after its own bad result.
        signal("-KILL", &format!("-{pid}"));
    }
    assert!(gone, "a command of the group stays");
    assert!(!stays, "the guard did not wait for its command");
}

/// Drops the guard of a command while `kill` does not work, only in a child
/// of the next test. It does this after a bad result and after a good one. A
/// second panic of the guard stops the child with a signal.
#[test]
fn refused_child() {
    if env::var_os(REFUSED).is_none() {
        return;
    }
    for bad in [true, false] {
        let mut command = Command::new("/bin/sleep");
        command.arg("600").stdin(Stdio::null());
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut live = common::start(&mut command);
        let end = closed(live.stdout.take().expect("the pipe"));
        let done = catch_unwind(AssertUnwindSafe(move || {
            let _keep = live;
            assert!(!bad, "a bad result of a test");
        }));
        assert_eq!(done.is_err(), bad, "the guard gave a panic");
        let gone = end.recv_timeout(common::SILENCE).is_ok();
        assert!(gone, "the command stays, bad: {bad}");
    }
}

/// The first `kill` gives exit 1. The second folder has no `kill`, so the
/// guard cannot start it. In the two conditions, the guard gives no panic and
/// stops its own command.
#[test]
fn a_kill_that_does_not_work_gives_no_panic() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("refused");
    let [refuses, missing] = ["refuses", "missing"].map(|name| dir.join(name));
    for bin in [&refuses, &missing] {
        fs::create_dir_all(bin).expect("make a folder");
    }
    common::put_tool(&refuses, "kill", "#!/bin/sh\nexit 1\n");
    for bin in [&refuses, &missing] {
        let out = bin.join("out");
        let file = fs::File::create(&out).expect("make a file");
        let mut command = Command::new(env::current_exe().expect("own path"));
        command.args(["temp_cleanup::refused_child", "--exact", "--nocapture"]);
        command.env(REFUSED, "1").env("PATH", bin);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        command.stderr(file);
        let mut child = common::start(&mut command);
        let good = common::ended(&mut child, &out, common::SILENCE);
        let text = read(&out);
        assert_eq!(good, Some(true), "{}: {text}", bin.display());
        // The text shows that the child did its work.
        assert!(text.contains("a bad result of a test"), "{text}");
    }
}

/// The computer can give the number of an ended command to a new command. So
/// the guard sends no signal after the end. Here, a `sleep` stays in the group
/// of the ended shell, and it shows a signal.
#[test]
fn the_group_of_an_ended_command_gets_no_signal() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("ended");
    let note = dir.join("pid");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "sleep 600 &\necho $! > \"$NOTE\"\n"]);
    command.env("NOTE", &note).stderr(Stdio::null());
    command.stdin(Stdio::null()).stdout(Stdio::null());
    let mut shell = common::start(&mut command);
    let good = common::ended(&mut shell, &note, common::SILENCE);
    drop(shell);
    let pid = read(&note);
    // This signal has a good result only if the `sleep` is at work.
    let at_work = signal("-KILL", pid.trim());
    assert_eq!(good, Some(true), "the shell had a bad result");
    assert!(at_work, "the group of the ended command got a signal");
}

/// This test reads the text of three test files. Only the shared function
/// gives a command its guard, so these files have no other start.
#[test]
fn the_tests_of_the_automatic_start_use_the_shared_start() {
    let files = test_files();
    for name in STARTERS {
        let found = files.iter().find(|(file, _)| file == name);
        let (_, text) = found.unwrap_or_else(|| panic!("no file {name}"));
        assert!(text.contains("common::start("), "{name}: no guard");
        let own = text.lines().filter(|l| l.contains(".spawn("));
        let own: Vec<&str> = own.collect();
        assert_eq!(own, Vec::<&str>::new(), "{name}: no guard");
    }
}

#[test]
fn the_message_of_a_bad_child_shows_the_command() {
    let line = "TMPDIR=/t a-command --offline --test queue";
    let good = common::child_problem(line, Some(true), "the output");
    assert_eq!(good, None);
    let bad = common::child_problem(line, Some(false), "the output");
    let bad = bad.expect("no message for a bad result");
    assert!(bad.contains(line), "{bad}");
    assert!(bad.contains("the output"), "{bad}");
    let late = common::child_problem(line, None, "the output");
    let late = late.expect("no message after the limit");
    assert!(late.contains(line), "{late}");
    assert!(late.contains("the output"), "{late}");
    assert!(late.contains("120 seconds"), "{late}");
}

#[test]
fn the_message_shows_10_kept_folders_at_the_maximum() {
    let line = "TMPDIR=/t a-command --offline --test queue";
    assert_eq!(common::kept_problem(line, &[]), None);
    let kept: Vec<String> = (10..22).map(|n| format!("cu-kept-{n}")).collect();
    let text = common::kept_problem(line, &kept).expect("no message");
    assert!(text.contains(line), "{text}");
    assert!(text.contains("12 folders"), "{text}");
    for name in &kept[..10] {
        assert!(text.contains(name.as_str()), "no {name} in: {text}");
    }
    for name in &kept[10..] {
        assert!(!text.contains(name.as_str()), "{name} in: {text}");
    }
}
