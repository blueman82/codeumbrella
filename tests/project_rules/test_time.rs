//! Tests of the shared helpers that keep the tests fast. The default sheet
//! and each simulated command have one source for all tests. A copy in memory
//! gives each test its own folder. A wait of a test stops only after 120
//! seconds with no output. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common::{self, Kept, Quiet};

use codeumbrella::graph::Graph;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, thread};

/// The path of the shared module from the folder `tests`.
const SHARED: &str = "common/mod.rs";

/// The default sheet in the project folder.
const SHEET: &str = "graph.example.yaml";

/// The texts that start `cargo` in a test. Each text has two parts, so
/// this file does not have it.
const CARGO: [&str; 6] = [
    concat!("Command::", "new(\"cargo\")"),
    concat!("Command::", "new(cargo)"),
    concat!("Command::", "new(&cargo)"),
    concat!("var(", "\"CARGO\")"),
    concat!("var_os(", "\"CARGO\")"),
    concat!("env!(", "\"CARGO\")"),
];

/// The text of a time limit that a test calculates itself.
const OWN_LIMIT: &str = concat!("Instant::", "now() +");

/// The text that finds the own test file.
const OWN_FILE: &str = concat!("current_", "exe()");

/// The text of a wait for a command with no limit.
const NO_LIMIT: &str = concat!(".out", "put()");

/// The test files that wrote the same simulated commands again in each test.
const TOOL_FILES: [&str; 21] = [
    "engine/exit_code_run.rs",
    "engine/providers.rs",
    "engine/remove_alive.rs",
    "engine/run_total.rs",
    "engine/small_repairs.rs",
    "engine/step_tools.rs",
    "engine/work_copy.rs",
    "main/kill_repair.rs",
    "main/providers.rs",
    "main/run_id.rs",
    "main/run_tool.rs",
    "main/stop.rs",
    "main/stop_waiting.rs",
    "sheet/learner.rs",
    "sheet/lessons_keep.rs",
    "sheet/merge_head.rs",
    "sheet/outdated_test.rs",
    "sheet/pr_text.rs",
    "sheet/recall.rs",
    "sheet/required_checks.rs",
    "sheet/walls.rs",
];

/// A simulated command. It writes a value of the test next to its link.
const TOOL: &str = r#"#!/bin/sh
echo "$CU_TOOL_DATA" >> "$(dirname "$0")/calls"
"#;

/// The value that gives the child test its file.
const NOTE: &str = "CU_TEST_TIME_NOTE";

/// The threads of one child test that write the record.
const THREADS: usize = 8;

/// The folders that each of these threads keeps.
const EACH: usize = 25;

/// The lines that each thread writes while the check reads the record.
const MANY: usize = 100;

/// Each `.rs` file in `tests` and in its folders. A row has the path from
/// `tests` and the text.
fn test_files() -> Vec<(String, String)> {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut found = Vec::new();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).expect("read a folder") {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                todo.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let rel = path.strip_prefix(&top).expect("in tests");
                let name = rel.to_string_lossy().into_owned();
                let text = fs::read_to_string(&path).expect("read a file");
                found.push((name, text));
            }
        }
    }
    found.sort();
    found
}

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

// ---------------------------------------------------------------------
// The default sheet
// ---------------------------------------------------------------------

#[test]
fn the_default_sheet_is_read_one_time_and_each_test_gets_its_copy() {
    let mut first = common::default_sheet();
    first.start = "changed".to_owned();
    first.steps.clear();
    let second = common::default_sheet();
    let top = Path::new(env!("CARGO_MANIFEST_DIR"));
    let own = Graph::load(&top.join(SHEET), &top.join("roles"));
    let own = own.expect("load the default sheet");
    assert_eq!(format!("{second:?}"), format!("{own:?}"));
    assert_eq!(common::sheet_reads(), 1);
}

/// Tells if a text loads the default sheet itself. The path of the sheet is
/// in the call of `Graph::load`, or in the statement before it.
fn loads_the_default_sheet(text: &str) -> bool {
    let flat: String = text.split_whitespace().collect();
    let name = format!("join(\"{SHEET}\")");
    flat.match_indices(&name).any(|(at, _)| {
        let before = &flat[..at];
        let after = &flat[at + name.len()..];
        let starts = ["Graph::load(&root().", "Graph::load(&root."];
        let direct = starts.iter().any(|s| before.ends_with(s));
        let next = after.strip_prefix(';').unwrap_or_default();
        let next = next.split(';').next().unwrap_or_default();
        direct || next.contains("Graph::load(")
    })
}

#[test]
fn the_check_finds_a_test_that_loads_the_default_sheet() {
    let name = format!("join(\"{SHEET}\")");
    let direct = format!("Graph::load(&root().{name}, &roles).unwrap()");
    assert!(loads_the_default_sheet(&direct), "{direct}");
    let two = format!("let p = root.{name};\n let g =\n Graph::load(&p, &r);");
    assert!(loads_the_default_sheet(&two), "{two}");
    // A test with a changed sheet reads its own.
    let changed = format!("let t = read(root.{name});\nGraph::load(&own, &r);");
    assert!(!loads_the_default_sheet(&changed), "{changed}");
    let text = format!("let p = root.{name};\nlet t = read(&p);");
    assert!(!loads_the_default_sheet(&text), "{text}");
}

/// This test reads the text of the test files.
#[test]
fn only_the_shared_module_loads_the_default_sheet() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name != SHARED && loads_the_default_sheet(&text) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "use common::default_sheet");
}

// ---------------------------------------------------------------------
// The simulated commands
// ---------------------------------------------------------------------

/// Makes the folder `name` in `top`. Gives its path.
fn folder_in(top: &Path, name: &str) -> PathBuf {
    let path = top.join(name);
    fs::create_dir_all(&path).expect("make a folder");
    path
}

/// The full path of a command, with the number and the time of its file.
fn file_of(tool: &Path) -> (PathBuf, u64, i64, i64) {
    let full = fs::canonicalize(tool).expect("the full path");
    let data = fs::metadata(&full).expect("read the file");
    (full, data.ino(), data.mtime(), data.mtime_nsec())
}

/// The two folders have one file. Each start gets the value of its test, and
/// `$0` names the folder of its test.
#[test]
fn a_simulated_command_is_written_one_time_for_all_tests() {
    let dir = common::temp_folder("tools");
    let shared = dir.join("shared");
    let mut found = Vec::new();
    for name in ["first", "second"] {
        let bin = folder_in(&dir, name);
        let tool = common::tool_in(&shared, &bin, "gh", TOOL);
        assert_eq!(tool, bin.join("gh"));
        let mut command = Command::new(&tool);
        let status = command.env("CU_TOOL_DATA", name).status();
        assert!(status.expect("start the command").success(), "{name}");
        assert_eq!(read(&bin.join("calls")), format!("{name}\n"));
        found.push(file_of(&tool));
    }
    assert_eq!(found[0], found[1], "a second file or a second write");
    assert!(found[0].0.starts_with(&shared), "{found:?}");
    let mode = rights(&found[0].0);
    assert_eq!(mode & 0o222, 0, "a test can change the file: {mode:o}");
}

#[test]
fn a_new_text_changes_the_command_of_one_folder_only() {
    let dir = common::temp_folder("tools-new");
    let shared = dir.join("shared");
    let [first, second] = ["first", "second"].map(|n| folder_in(&dir, n));
    let [one, two] = ["#!/bin/sh\necho one\n", "#!/bin/sh\necho two\n"];
    common::tool_in(&shared, &first, "gh", one);
    common::tool_in(&shared, &second, "gh", one);
    common::tool_in(&shared, &first, "gh", two);
    assert_eq!(read(&first.join("gh")), two);
    assert_eq!(read(&second.join("gh")), one);
}

/// Many tests can make the same command at the same moment. Each of them
/// starts a full file.
#[test]
fn a_command_that_many_tests_make_at_the_same_time_is_complete() {
    let dir = common::temp_folder("tools-many");
    let shared = dir.join("shared");
    thread::scope(|scope| {
        for n in 0..THREADS {
            let bin = folder_in(&dir, &format!("bin-{n}"));
            let shared = &shared;
            scope.spawn(move || {
                let tool = common::tool_in(shared, &bin, "gh", TOOL);
                let status = Command::new(&tool).status();
                assert!(status.expect("start the command").success());
                assert_eq!(read(&tool), TOOL);
            });
        }
    });
}

/// A text with the path of a test makes a new shared file for each test.
#[test]
fn a_shared_command_refuses_the_path_of_a_test() {
    let dir = common::temp_folder("tools-path");
    let shared = dir.join("shared");
    let bin = folder_in(&dir, "bin");
    let text = format!("#!/bin/sh\ncat {}/x\n", dir.path().display());
    let make = || common::tool_in(&shared, &bin, "gh", &text);
    let done = catch_unwind(AssertUnwindSafe(make));
    assert!(done.is_err(), "a shared file with the path of a test");
    assert!(!bin.join("gh").exists(), "the command is there");
}

#[test]
fn the_shared_commands_are_in_the_build_folder() {
    let dir = common::temp_folder("tools-build");
    let tool = common::put_tool(&dir, "gh", "#!/bin/sh\nexit 0\n");
    let full = fs::canonicalize(&tool).expect("the full path");
    let build = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let build = fs::canonicalize(build).expect("the build folder");
    assert!(full.starts_with(&build), "{}", full.display());
}

/// The simulated `muninn` and `ps` of two folders are the same two files.
/// `put_tool` gives these files too, and it writes each text one time.
#[test]
fn the_shared_muninn_and_ps_are_written_one_time_for_all_tests() {
    let dir = common::temp_folder("tools-own");
    let mut found = Vec::new();
    for folder in ["first", "second"] {
        let bin = folder_in(&dir, folder);
        common::simulated_muninn(&bin);
        common::simulated_ps(&bin);
        let muninn = file_of(&bin.join("muninn")).0;
        let ps = file_of(&bin.join("ps")).0;
        found.push([("muninn", muninn), ("ps", ps)]);
    }
    assert_eq!(found[0], found[1], "a new file for each test");
    let bin = folder_in(&dir, "third");
    for (name, file) in &found[0] {
        let tool = common::put_tool(&bin, name, &read(file));
        let shared = file_of(&tool).0;
        assert_eq!(&shared, file, "{name}: not the shared file");
    }
}

/// This test reads the text of the test files.
#[test]
fn the_files_with_the_same_commands_use_the_shared_ones() {
    let files = test_files();
    for name in TOOL_FILES {
        let found = files.iter().find(|(file, _)| file == name);
        let (_, text) = found.unwrap_or_else(|| panic!("no file {name}"));
        assert!(text.contains("put_tool("), "{name}: no put_tool");
    }
}

// ---------------------------------------------------------------------
// The record of the folders that stay
// ---------------------------------------------------------------------

/// Keeps temp folders only in a child of the next tests. The thread that
/// makes a folder writes the record at its end, so each thread gets a `join`.
#[test]
fn keeps_child() {
    let Some(note) = env::var_os(NOTE) else {
        return;
    };
    let record = common::record_file();
    fs::write(note, record.display().to_string()).expect("write a file");
    if env::var_os(common::RECORD_FILE).is_none() {
        return;
    }
    // A folder that goes with its guard is not in the record.
    drop(common::temp_folder("goes"));
    let mut threads = Vec::new();
    for _ in 0..THREADS {
        threads.push(thread::spawn(|| {
            for _ in 0..EACH {
                std::mem::forget(common::temp_folder("keeps"));
            }
        }));
    }
    for thread in threads {
        thread.join().expect("a panic of a thread");
    }
}

/// The command of the child test. Each one gets its own shell as its
/// parent, as with one `cargo test` for each test target.
fn child_of_a_shell(note: &Path) -> Command {
    let own = env::current_exe().expect("own path");
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "\"$@\"; exit $?", "sh"]).arg(own);
    command.args(["test_time::keeps_child", "--exact"]);
    command.env(NOTE, note).process_group(0);
    command.stdin(Stdio::null()).stdout(Stdio::null());
    command
}

/// The two commands have different parents. No line of the record can go
/// away when their threads write at the same time.
#[test]
fn two_commands_with_two_parents_write_one_record() {
    let dir = common::temp_folder("record");
    let record = dir.join("record");
    let mut started = Vec::new();
    for name in ["first", "second"] {
        let note = dir.join(name);
        let mut command = child_of_a_shell(&note);
        command.env(common::RECORD_FILE, &record);
        command.env("TMPDIR", dir.path());
        started.push((command.spawn().expect("start a shell"), note));
    }
    for (child, note) in &mut started {
        let good = common::ended(child, note, common::SILENCE);
        assert_eq!(good, Some(true), "{}", note.display());
        assert_eq!(read(note), record.display().to_string());
    }
    let kept = common::take_kept(&record);
    assert_eq!(kept.len(), 2 * THREADS * EACH, "{kept:?}");
    for path in &kept {
        let path = Path::new(path);
        assert!(path.is_dir(), "{}", path.display());
        assert_eq!(path.parent(), Some(dir.path()));
    }
    // The next test command starts with an empty record.
    assert_eq!(common::take_kept(&record), Vec::<String>::new());
}

/// The count of the folders in `top` that the child test keeps.
fn kept_in(top: &Path) -> usize {
    let mut count = 0;
    for entry in fs::read_dir(top).expect("read a folder") {
        let name = entry.expect("read an entry").file_name();
        if name.to_string_lossy().contains("-keeps-") {
            count += 1;
        }
    }
    count
}

/// The test holds the lock of the record, as `take_kept` does. Each thread
/// of the child then waits with its lines, so no line can go away.
#[test]
fn a_command_waits_for_the_lock_of_the_record() {
    let dir = common::temp_folder("record-lock");
    let (record, note) = (dir.join("record"), dir.join("note"));
    let held = fs::File::create(&record).expect("make the record");
    held.lock().expect("lock the record");
    let mut command = child_of_a_shell(&note);
    command.env(common::RECORD_FILE, &record);
    command.env("TMPDIR", dir.path());
    let mut child = command.spawn().expect("start a shell");
    let sign = || u64::try_from(kept_in(&dir)).expect("a small number");
    let ready = || kept_in(&dir) == THREADS * EACH;
    let what = "the folders of the child";
    common::wait_for(common::SILENCE, what, sign, ready);
    // With no lock, the lines of the child come in this time.
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(50));
        assert_eq!(read(&record), "", "a write with no lock");
    }
    held.unlock().expect("unlock the record");
    let good = common::ended(&mut child, &note, common::SILENCE);
    assert_eq!(good, Some(true), "the child had a bad result");
    let kept = common::take_kept(&record);
    assert_eq!(kept.len(), THREADS * EACH, "{kept:?}");
}

/// Writes one line into the record, as a thread of a test does.
fn add_line(record: &Path, line: &str) {
    let mut options = fs::OpenOptions::new();
    let file = options.create(true).append(true).open(record);
    let mut file = file.expect("open the record");
    file.lock().expect("lock the record");
    let text = format!("{line}\n");
    file.write_all(text.as_bytes()).expect("write the record");
}

/// The check reads the record again and again while the threads write it.
/// Each line comes out one time. The check must hold the lock for the read and
/// for the empty file. If not, a line that comes between the two goes away.
#[test]
fn no_line_goes_away_while_the_check_reads_the_record() {
    let dir = common::temp_folder("record-busy");
    let record = dir.join("record");
    let mut want = Vec::new();
    for n in 0..THREADS * MANY {
        let path = folder_in(&dir, &format!("cu-busy-{n:04}"));
        want.push(path.display().to_string());
    }
    let mut found = Vec::new();
    thread::scope(|scope| {
        let mut writers = Vec::new();
        for lines in want.chunks(MANY) {
            let record = &record;
            writers.push(scope.spawn(move || {
                for line in lines {
                    add_line(record, line);
                }
            }));
        }
        while writers.iter().any(|writer| !writer.is_finished()) {
            found.extend(common::take_kept(&record));
        }
    });
    found.extend(common::take_kept(&record));
    found.sort();
    assert_eq!(found.len(), want.len(), "a line went away");
    assert_eq!(found, want);
}

#[test]
fn each_command_of_a_work_copy_has_the_same_record() {
    let want = common::record_file();
    assert_eq!(want.file_name(), Some("cu-record".as_ref()));
    let build = Path::new(env!("CARGO_TARGET_TMPDIR"));
    assert_eq!(want.parent(), Some(build));
    let dir = common::temp_folder("record-path");
    for name in ["first", "second"] {
        let note = dir.join(name);
        let mut command = child_of_a_shell(&note);
        command.env_remove(common::RECORD_FILE);
        let mut child = command.spawn().expect("start a shell");
        let good = common::ended(&mut child, &note, common::SILENCE);
        assert_eq!(good, Some(true), "{name}");
        assert_eq!(read(&note), want.display().to_string(), "{name}");
    }
}

/// `install.sh` and `init --update` can make a folder at the same time. The
/// record does not name it, so it does not count.
#[test]
fn only_a_folder_that_the_record_names_and_that_stays_counts() {
    let dir = common::temp_folder("record-rows");
    let record = dir.join("record");
    let path = |name: &str| dir.join(name).display().to_string();
    let names = ["cu-b-41-0", "cu-a-41-1", "cu-c-42-0", "codeumbrella.AbC"];
    for name in names {
        folder_in(&dir, name);
    }
    let gone = path("cu-gone-41-2");
    let [one, two] = ["cu-b-41-0", "cu-a-41-1"].map(path);
    let text = format!("{one}\n{gone}\n{two}\n{one}\n");
    fs::write(&record, text).expect("write a file");
    assert_eq!(common::take_kept(&record), [two, one.clone()]);
    assert!(Path::new(&one).is_dir(), "the check removed a folder");
}

#[test]
fn with_no_record_no_folder_stays() {
    let dir = common::temp_folder("record-none");
    let kept = common::take_kept(&dir.join("record"));
    assert_eq!(kept, Vec::<String>::new());
}

// ---------------------------------------------------------------------
// A wait stops only after 120 seconds with no output
// ---------------------------------------------------------------------

#[test]
fn the_limit_starts_again_at_each_output() {
    assert_eq!(common::SILENCE, Duration::from_mins(2));
    let start = Instant::now();
    let at = |secs: u64| start + Duration::from_secs(secs);
    let mut quiet = Quiet::new(common::SILENCE, 0, start);
    assert!(!quiet.is_over(0, at(119)), "too early");
    // New output comes, so the time starts again.
    assert!(!quiet.is_over(7, at(119)), "output is no silence");
    assert!(!quiet.is_over(7, at(238)), "the time did not start again");
    // An output that becomes shorter is also a change.
    assert!(!quiet.is_over(3, at(238)), "a change is no silence");
    assert!(!quiet.is_over(3, at(357)), "the time did not start again");
    assert!(quiet.is_over(3, at(358)), "120 seconds with no output");
}

#[test]
fn the_silence_starts_at_the_start_of_the_wait() {
    let start = Instant::now();
    let mut quiet = Quiet::new(common::SILENCE, 5, start);
    let end = start + common::SILENCE;
    assert!(quiet.is_over(5, end), "120 seconds with no output");
}

#[test]
fn a_wait_ends_when_its_sign_comes() {
    let mut looks = 0;
    let ready = || {
        looks += 1;
        looks == 3
    };
    common::wait_for(common::SILENCE, "the third look", || 0, ready);
    assert_eq!(looks, 3);
}

/// The end comes after 2.5 seconds, and the limit is 1 second. The sign
/// changes each 0.1 seconds, so only a fixed time limit stops this wait.
#[test]
fn a_wait_goes_on_for_longer_than_its_limit_while_its_sign_changes() {
    let limit = Duration::from_secs(1);
    let end = Duration::from_millis(2500);
    let start = Instant::now();
    let sign = || {
        let millis = start.elapsed().as_millis();
        u64::try_from(millis / 100).expect("a small number")
    };
    let ready = || start.elapsed() >= end;
    common::wait_for(limit, "the late end", sign, ready);
    assert!(start.elapsed() >= end, "the wait was too short");
}

#[test]
fn a_wait_with_no_change_names_what_did_not_come() {
    let limit = Duration::from_millis(50);
    let wait = || common::wait_for(limit, "the lost file", || 0, || false);
    let done = catch_unwind(AssertUnwindSafe(wait));
    let cause = done.expect_err("the wait had a good end");
    let text = cause.downcast_ref::<String>().expect("a text");
    assert!(text.contains("the lost file"), "{text}");
}

#[test]
fn the_output_of_a_command_has_its_two_texts_and_its_exit_code() {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", "echo out; echo err >&2; exit 3"]);
    let found = common::output_in(&mut command, common::SILENCE);
    let found = found.expect("the command did not end");
    assert_eq!(found.stdout, b"out\n");
    assert_eq!(found.stderr, b"err\n");
    assert_eq!(found.status.code(), Some(3));
}

/// The command works for 4 seconds, and the limit is 3 seconds. Its output
/// goes only to the error output.
#[test]
fn a_command_with_error_output_does_not_stop_at_the_limit() {
    let mut command = Command::new("/bin/sh");
    let lines = "for i in $(seq 40); do echo $i >&2; sleep .1; done";
    command.args(["-c", lines]);
    let limit = Duration::from_secs(3);
    let found = common::output_in(&mut command, limit);
    let found = found.expect("the command got a stop");
    assert!(found.status.success(), "{found:?}");
    let text = String::from_utf8_lossy(&found.stderr);
    assert_eq!(text.lines().count(), 40, "{text}");
}

/// This test reads the text of the test files. A child test can wait with no
/// end, so its parent waits for it with a limit.
#[test]
fn no_test_waits_for_its_own_file_with_no_limit() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        // Each part from one top-level `fn` to the next is one function.
        for body in text.split("\nfn ") {
            if body.contains(OWN_FILE) && body.contains(NO_LIMIT) {
                let head = body.lines().next().unwrap_or_default();
                bad.push(format!("{name}: {head}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "use common::output");
}

/// This test reads the text of the test files. A time limit of the clock
/// gives a bad result on a busy computer.
#[test]
fn only_the_shared_module_calculates_the_end_of_a_wait() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        if name != SHARED && text.contains(OWN_LIMIT) {
            bad.push(name);
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "files with {OWN_LIMIT}");
}

/// This test reads the text of the test files.
#[test]
fn no_test_starts_cargo() {
    let mut bad = Vec::new();
    for (name, text) in test_files() {
        for start in CARGO {
            if text.contains(start) {
                bad.push(format!("{name}: {start}"));
            }
        }
    }
    assert_eq!(bad, Vec::<String>::new(), "a test starts cargo");
}

// ---------------------------------------------------------------------
// A copy of a folder from memory
// ---------------------------------------------------------------------

/// Makes a folder with each type of entry. Gives its path.
fn sample(top: &Path) -> PathBuf {
    let base = top.join("first");
    fs::create_dir_all(base.join("empty/inner")).expect("make a folder");
    let own = base.display().to_string();
    fs::write(base.join("plain"), "é\n").expect("write a file");
    let text = format!("url = {own}/server\nagain {own}\n");
    fs::write(base.join("config"), text).expect("write a file");
    let mut bytes = own.into_bytes();
    bytes.extend([0xff, 0, 0xfe]);
    fs::write(base.join("binary"), bytes).expect("write a file");
    let tool = base.join("tool");
    fs::write(&tool, "#!/bin/sh\n").expect("write a file");
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&tool, mode).expect("chmod");
    symlink("plain", base.join("link")).expect("make a link");
    symlink("no-file", base.join("broken")).expect("make a link");
    base
}

/// The mode of a file, with only the rights.
fn rights(path: &Path) -> u32 {
    let data = fs::metadata(path).expect("read the mode");
    data.permissions().mode() & 0o777
}

#[test]
fn a_copy_from_memory_has_each_entry_with_its_own_path() {
    let top = common::temp_folder("kept");
    let base = sample(&top);
    let kept = Kept::read(&base);
    let binary = fs::read(base.join("binary")).expect("read a file");
    // The copies come from memory, so the first folder can go.
    fs::remove_dir_all(&base).expect("remove the first folder");
    for name in ["second", "third one"] {
        let copy = top.join(name);
        kept.write(&copy);
        let own = copy.display();
        let text = |file: &str| fs::read_to_string(copy.join(file)).expect(file);
        assert_eq!(text("plain"), "é\n");
        let want = format!("url = {own}/server\nagain {own}\n");
        assert_eq!(text("config"), want);
        let bytes = fs::read(copy.join("binary")).expect("read a file");
        assert_eq!(bytes, binary, "a file that is not text changed");
        assert_eq!(rights(&copy.join("tool")), 0o755);
        assert_eq!(rights(&copy.join("plain")) & 0o111, 0);
        assert!(copy.join("empty/inner").is_dir(), "no empty folder");
        for (link, target) in [("link", "plain"), ("broken", "no-file")] {
            let found = fs::read_link(copy.join(link)).expect(link);
            assert_eq!(found, Path::new(target));
        }
    }
    assert!(!base.exists(), "the first folder came back");
}

#[test]
fn a_change_in_one_copy_does_not_show_in_the_next_copy() {
    let top = common::temp_folder("kept-own");
    let kept = Kept::read(&sample(&top));
    let second = top.join("second");
    kept.write(&second);
    fs::write(second.join("plain"), "new\n").expect("write a file");
    fs::write(second.join("more"), "new\n").expect("write a file");
    let third = top.join("third");
    kept.write(&third);
    let text = fs::read_to_string(third.join("plain")).expect("plain");
    assert_eq!(text, "é\n");
    assert!(!third.join("more").exists(), "a file of a different copy");
}
