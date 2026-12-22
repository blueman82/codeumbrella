//! Tests of a command that prints to a closed reader. The command ends
//! with no panic, and a run does all its steps. No Claude and no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::{Run, Status};
use codeumbrella::log::print_line;
use serde_json::Value;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{env, fs};

const QUEUE: &str = ".codeumbrella/queue";
const SHEET: &str = ".codeumbrella/graph.yaml";

/// A run with no check of the free disk space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The shell sets a size limit for files and ignores SIGXFSZ. A write
/// past that limit then gives the error `File too large`.
const LIMIT: &str = "ulimit -f 2048; trap '' XFSZ;";

/// A sheet with a person step first. A run of it waits at the start.
const WAITS: &str = r#"start: look
steps:
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

/// A sheet with three command steps before the person step. Each one
/// prints its step line while the run goes on.
const THREE_FIRST: &str = r#"start: one
steps:
  one:
    type: command
    run: [["true"]]
    next: two
  two:
    type: command
    run: [["true"]]
    next: three
  three:
    type: command
    run: [["true"]]
    next: look
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

/// A sheet with a command step before the person step. The command step
/// prints its step line while the run goes on.
const STEP_FIRST: &str = r#"start: first
steps:
  first:
    type: command
    run: [["true"]]
    next: look
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("closed")
}
/// Puts a simulated `muninn` in `dir/bin`, first on the `PATH` of `command`.
/// So the step `recall` reads no store of the person.
fn muninn_first(command: &mut Command, dir: &Path) {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = env::var("PATH").unwrap_or_default();
    command.env("PATH", format!("{}:{path}", tools.display()));
}

/// The built command in `dir`, with a pipe for stdout and for stderr.
fn command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    muninn_first(&mut command, dir);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

/// Starts the built command with open readers.
fn open(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().unwrap()
}

/// Starts the built command and closes the reader of stdout at the start.
/// With `both`, it closes the reader of stderr too. A child that writes
/// before the reader closes sees no `BrokenPipe`. So the `queue` test
/// with more than 64 KB of output is the sure check.
fn closed(dir: &Path, args: &[&str], both: bool) -> Output {
    let mut child = command(dir, args).spawn().unwrap();
    drop(child.stdout.take());
    if both {
        drop(child.stderr.take());
    }
    child.wait_with_output().unwrap()
}

/// Starts the built command with the stream `fd` (1 or 2) on a full
/// file. The file is larger than the size limit of `LIMIT`. So a
/// write to that stream gives an error that is not `BrokenPipe`.
/// On macOS, the first write past the limit can succeed. So the shell
/// writes one character to the stream before the command starts. At the
/// end, the helper removes the file and its folder.
fn full(dir: &Path, args: &[&str], fd: u8) -> Output {
    let spare = folder();
    let file = spare.join("full.txt");
    fs::write(&file, vec![b'x'; 4 << 20]).unwrap();
    let open = format!("exec {fd}>>\"$FULL_FILE\";");
    let first = format!("printf x >&{fd} 2>/dev/null;");
    let start = "exec \"$0\" \"$@\"";
    let script = format!("{LIMIT} {open} {first} {start}");
    let mut call = Command::new("sh");
    call.arg("-c").arg(script);
    call.arg(env!("CARGO_BIN_EXE_codeumbrella")).args(args);
    call.env("FULL_FILE", &file).current_dir(dir);
    muninn_first(&mut call, dir);
    call.stdout(Stdio::piped()).stderr(Stdio::piped());
    let out = call.output().unwrap();
    fs::remove_dir_all(&spare).unwrap();
    out
}

/// The text of a print error for a file past the size limit.
const TOO_LARGE: &str = "Error: cannot print to the output: File too large";

/// Checks that the run is at `look` with no lock. Its log has the
/// three step lines of `THREE_FIRST`.
fn three_steps_and_waits(run: &Path) {
    ends_at(run, Status::Waiting, Some("look"));
    let steps = logged(run);
    for step in ["one", "two", "three"] {
        assert!(steps.contains(&step.to_owned()), "{steps:?}");
    }
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// A project after `init`, with the sheet `sheet`.
fn project(sheet: &str) -> common::TempDir {
    let dir = folder();
    let out = open(&dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    fs::write(dir.join(SHEET), sheet).unwrap();
    dir
}

/// The folder of the only run of the project.
fn only_run(dir: &Path) -> PathBuf {
    let runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    let found: Vec<PathBuf> = runs.map(|e| e.unwrap().path()).collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

/// The id of a run: the name of its folder.
fn id_of(run: &Path) -> String {
    let name = run.file_name().unwrap();
    name.to_string_lossy().into_owned()
}

/// The step of each line in `log.jsonl` of a run.
fn logged(run: &Path) -> Vec<String> {
    let text = fs::read_to_string(run.join("log.jsonl")).unwrap();
    let mut steps = Vec::new();
    for line in text.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        steps.push(value["step"].as_str().unwrap().to_owned());
    }
    steps
}

/// Checks that a run is at `step` with `status`, and has no lock.
fn ends_at(run: &Path, status: Status, step: Option<&str>) {
    let state = Run::open(run.to_path_buf()).unwrap().state;
    assert_eq!(state.status, status, "{}", state.note);
    assert_eq!(state.at.as_deref(), step, "{}", state.note);
    assert!(!run.join("lock").exists(), "the lock stays");
}

// ---------------------------------------------------------------------
// The function `print_line`
// ---------------------------------------------------------------------

/// A writer that gives an error of the kind `kind`, on write or on flush.
struct Bad {
    kind: ErrorKind,
    on_flush: bool,
}

impl Write for Bad {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.on_flush {
            return Ok(buf.len());
        }
        Err(io::Error::new(self.kind, "no space for the line"))
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.on_flush {
            return Err(io::Error::new(self.kind, "no space for the line"));
        }
        Ok(())
    }
}

/// A writer that keeps each call of `write` apart.
#[derive(Default)]
struct Calls(Vec<Vec<u8>>);

impl Write for Calls {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.push(buf.to_vec());
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn print_line_writes_the_line_and_one_line_end() {
    let mut buf: Vec<u8> = Vec::new();
    print_line(&mut buf, "Run:      run-1").unwrap();
    assert_eq!(buf, b"Run:      run-1\n");
}

#[test]
fn print_line_writes_the_line_end_in_the_same_write() {
    let mut out = Calls::default();
    print_line(&mut out, "Run:      run-1").unwrap();
    let want = [b"Run:      run-1\n".to_vec()];
    assert_eq!(out.0, want);
}

/// The number of a command that is dead.
fn dead_pid() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn a_broken_pipe_gives_no_error() {
    for on_flush in [false, true] {
        let kind = ErrorKind::BrokenPipe;
        let mut out = Bad { kind, on_flush };
        let got = print_line(&mut out, "a line");
        assert!(got.is_ok(), "on_flush {on_flush}: {got:?}");
    }
}

#[test]
fn each_other_write_error_gives_a_clear_error() {
    let kinds = [ErrorKind::Other, ErrorKind::PermissionDenied];
    for kind in kinds {
        for on_flush in [false, true] {
            let mut out = Bad { kind, on_flush };
            let got = print_line(&mut out, "a line");
            // The plain form shows only the outer text of a `.context`.
            let text = got.unwrap_err().to_string();
            let want = "cannot print to the output: no space for the line";
            assert_eq!(text, want, "on_flush {on_flush}");
        }
    }
}

#[test]
fn no_print_macro_stays_in_the_code() {
    let src = root().join("src");
    for entry in fs::read_dir(&src).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let code = fs::read_to_string(&path).unwrap();
        let words = ["println!", "print!(", "eprintln!", "eprint!("];
        for word in words {
            let name = path.display();
            assert!(!code.contains(word), "{name}: {word}");
        }
    }
}

#[test]
fn cargo_toml_denies_the_print_macros() {
    let text = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let start = text.find("[lints.clippy]").unwrap();
    let rest = &text[start + 1..];
    let end = rest.find("\n[").unwrap_or(rest.len());
    let table: Vec<&str> = rest[..end].lines().map(str::trim).collect();
    for lint in ["print_stdout", "print_stderr"] {
        let line = format!("{lint} = \"deny\"");
        assert!(table.contains(&line.as_str()), "{lint}: {table:?}");
    }
}

// ---------------------------------------------------------------------
// The built command with a closed reader
// ---------------------------------------------------------------------

#[test]
fn queue_with_a_reader_that_closes_after_two_lines_ends_with_no_error() {
    let dir = project(WAITS);
    // More than 64 KB of output, so the command waits for the reader.
    let files = format!("Files: {}", "a".repeat(400));
    for n in 0..400 {
        let path = dir.join(QUEUE).join(format!("{n:03}-task.txt"));
        fs::write(path, format!("Task {n}\n{files}\n")).unwrap();
    }
    let mut child = command(&dir, &["queue"]).spawn().unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let mut second = String::new();
    reader.read_line(&mut second).unwrap();
    drop(reader);
    let out = child.wait_with_output().unwrap();
    assert!(first.starts_with("000-task.txt"), "{first}");
    assert!(second.starts_with("001-task.txt"), "{second}");
    let error = String::from_utf8_lossy(&out.stderr);
    assert_eq!(error, "", "text on stderr");
    assert!(out.status.success(), "{:?}", out.status);
}

#[test]
fn status_with_a_closed_reader_ends_with_no_error() {
    let dir = project(WAITS);
    let first = open(&dir, &RUN);
    assert!(first.status.success(), "{}", all(&first));
    let run = only_run(&dir);
    let id = id_of(&run);
    let with_id = ["status", id.as_str()];
    let calls: [&[&str]; 2] = [&["status"], &with_id];
    for args in calls {
        let out = closed(&dir, args, false);
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(error, "", "{args:?}");
        assert!(out.status.success(), "{args:?}: {:?}", out.status);
    }
    ends_at(&run, Status::Waiting, Some("look"));
}

#[test]
fn run_with_closed_readers_does_its_steps_and_waits() {
    let dir = project(STEP_FIRST);
    let out = closed(&dir, &RUN, true);
    assert!(out.status.success(), "{:?}", out.status);
    let run = only_run(&dir);
    ends_at(&run, Status::Waiting, Some("look"));
    assert!(logged(&run).contains(&"first".to_owned()));
}

#[test]
fn answer_with_closed_readers_does_its_steps_to_the_end() {
    let dir = project(WAITS);
    let first = open(&dir, &RUN);
    assert!(first.status.success(), "{}", all(&first));
    let run = only_run(&dir);
    let id = id_of(&run);
    let args = ["answer", id.as_str(), "look", "yes"];
    let out = closed(&dir, &args, true);
    assert!(out.status.success(), "{:?}", out.status);
    ends_at(&run, Status::Done, None);
    assert!(logged(&run).contains(&"done".to_owned()));
}

#[test]
fn resume_with_closed_readers_does_its_steps() {
    let dir = project(STEP_FIRST);
    // The first step is good only after the file `go` is there.
    let marker = dir.join("go");
    let gate = format!("[[\"test\", \"-f\", \"{}\"]]", marker.display());
    let sheet = STEP_FIRST.replacen("[[\"true\"]]", &gate, 1);
    fs::write(dir.join(SHEET), sheet).unwrap();
    let first = open(&dir, &RUN);
    let run = only_run(&dir);
    let state = Run::open(run.clone()).unwrap().state;
    assert_eq!(state.status, Status::Stopped, "{}", all(&first));
    fs::write(&marker, "").unwrap();
    let id = id_of(&run);
    let out = closed(&dir, &["resume", id.as_str()], true);
    assert!(out.status.success(), "{:?}", out.status);
    ends_at(&run, Status::Waiting, Some("look"));
    let steps = logged(&run);
    let firsts = steps.iter().filter(|s| *s == "first").count();
    assert_eq!(firsts, 2, "{steps:?}");
}

/// Each file under `dir`, with its path from `dir` and its bytes.
fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path);
                continue;
            }
            let name = path.strip_prefix(dir).unwrap().to_path_buf();
            found.push((name, fs::read(&path).unwrap()));
        }
    }
    found.sort();
    found
}

/// The paths of a list from `tree`.
fn names(tree: &[(PathBuf, Vec<u8>)]) -> Vec<PathBuf> {
    tree.iter().map(|(name, _)| name.clone()).collect()
}

#[test]
fn init_update_with_a_closed_stdout_writes_each_copy() {
    let copies = ".codeumbrella/defaults";
    let planner = ".codeumbrella/roles/planner.md";
    let good = folder();
    let first = open(&good, &["init"]);
    assert!(first.status.success(), "{}", all(&first));
    let want = tree(&good.join(copies));
    assert!(!want.is_empty(), "no copy after init");
    let dir = folder();
    let first = open(&dir, &["init"]);
    assert!(first.status.success(), "{}", all(&first));
    // With no copies, `--update` prints a line before each write.
    fs::remove_dir_all(dir.join(copies)).unwrap();
    fs::remove_file(dir.join(planner)).unwrap();
    // The reader closes before the start, so the first print fails.
    let (reader, writer) = io::pipe().unwrap();
    drop(reader);
    let mut call = command(&dir, &["init", "--update"]);
    call.stdout(writer);
    let out = call.output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert_eq!(error, "", "text on stderr");
    assert!(out.status.success(), "{:?}", out.status);
    assert!(dir.join(planner).is_file(), "no {planner}");
    let got = tree(&dir.join(copies));
    assert_eq!(names(&got), names(&want));
    assert!(got == want, "a copy differs from the default");
}

// ---------------------------------------------------------------------
// The built command with a write error that is not BrokenPipe
// ---------------------------------------------------------------------

#[test]
fn queue_with_a_full_output_ends_with_a_clear_error() {
    let dir = project(WAITS);
    // 12 tasks give 12 lines or more, so the command writes many times.
    for n in 0..12 {
        let path = dir.join(QUEUE).join(format!("{n:03}-task.txt"));
        fs::write(path, format!("Task {n}\nFiles: src/a.rs\n")).unwrap();
    }
    let out = full(&dir, &["queue"], 1);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{error}");
    assert!(error.contains(TOO_LARGE), "{error}");
    assert!(!error.contains("panicked"), "{error}");
}

#[test]
fn run_with_a_full_stdout_does_its_steps_and_gives_the_error() {
    let dir = project(THREE_FIRST);
    let out = full(&dir, &RUN, 1);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{error}");
    assert!(error.contains(TOO_LARGE), "{error}");
    assert!(!error.contains("panicked"), "{error}");
    three_steps_and_waits(&only_run(&dir));
}

#[test]
fn run_with_a_full_stderr_does_its_steps() {
    let dir = project(THREE_FIRST);
    let out = full(&dir, &RUN, 2);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{:?}: {text}", out.status);
    three_steps_and_waits(&only_run(&dir));
}

#[test]
fn answer_with_a_full_stdout_repairs_and_does_its_steps() {
    if common::ps_refused() {
        return;
    }
    let dir = project(WAITS);
    let first = open(&dir, &RUN);
    assert!(first.status.success(), "{}", all(&first));
    let run = only_run(&dir);
    // A lock of a dead command: `repair` removes it and prints a line.
    let pid = dead_pid().to_string();
    fs::write(run.join("lock"), pid).unwrap();
    let id = id_of(&run);
    let args = ["answer", id.as_str(), "look", "yes"];
    let out = full(&dir, &args, 1);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{error}");
    assert!(error.contains(TOO_LARGE), "{error}");
    assert!(!error.contains("panicked"), "{error}");
    ends_at(&run, Status::Done, None);
    assert!(logged(&run).contains(&"done".to_owned()));
}
