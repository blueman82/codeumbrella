//! Tests of the line `Needs:` of a queue task. `queue` shows a held task
//! with its cause, and `run --next` does not start it. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The queue folder of a project.
const QUEUE: &str = ".codeumbrella/queue";

/// The folder of the runs of a project.
const RUNS: &str = ".codeumbrella/runs";

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

const FIRST: &str = "01-first.txt";
const SECOND: &str = "02-second.txt";
const THIRD: &str = "03-third.txt";

/// A file name with a terminal code and a character for the direction.
const CODES: &str = "01-a\u{1b}[2Jb\u{202e}c.txt";

/// That file name as the command shows it.
const SHOWN: &str = "01-ab c.txt";

/// A run id that comes before the id of each new run.
const EARLY: &str = "run-1000000000-0001";

/// A run id that comes after the id of each new run.
const LATE: &str = "run-9999999999-0000";

/// The cause for a run with no record of a merge.
const NO_RECORD: &str = "no record of a merge";

/// The error of the second check, directly before the move of the file.
const SECOND_CHECK: &str = "the task is held: ";

/// A sheet with a person step first. A run of it waits immediately. A yes
/// makes the run Done, and a no makes it Stopped.
const SHEET: &str = r#"start: look
steps:
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

/// Starts the built command in `dir`, with a simulated `muninn`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.output().expect("start codeumbrella")
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its standard output.
fn good(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs `git` in `dir` with no settings of the computer. Gives the output.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    assert!(out.status.success(), "git {args:?}: {}", all(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Makes a commit with no file. Gives its id.
fn commit(dir: &Path, text: &str) -> String {
    git(dir, &["commit", "--quiet", "--allow-empty", "-m", text]);
    git(dir, &["rev-parse", "HEAD"])
}

/// A project after `init`, with the sheet that waits and one commit.
fn project() -> common::TempDir {
    let dir = common::temp_folder("needs");
    good(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    commit(&dir, "first");
    dir
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Puts a task file into the queue of the project.
fn put(dir: &Path, name: &str, body: &str) {
    fs::write(dir.join(QUEUE).join(name), body).unwrap();
}

/// The text of a task that needs the task `name`.
fn needs(name: &str) -> String {
    format!("A task\nNeeds: {name}\n")
}

/// The file names in the queue, in sequence.
fn queued(dir: &Path) -> Vec<String> {
    let found = fs::read_dir(dir.join(QUEUE)).unwrap();
    let name = |e: fs::DirEntry| e.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = found.map(|e| name(e.unwrap())).collect();
    names.sort();
    names
}

/// The count of the run folders of the project.
fn run_count(dir: &Path) -> usize {
    fs::read_dir(dir.join(RUNS)).map_or(0, Iterator::count)
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// `run --next` starts the task `name`. Gives the run folder.
fn starts(dir: &Path, name: &str) -> PathBuf {
    let body = read(&dir.join(QUEUE).join(name));
    let text = good(dir, &NEXT);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    let run = dir.join(RUNS).join(id.trim());
    assert_eq!(read(&run.join("task.txt")), body, "{text}");
    let gone = !dir.join(QUEUE).join(name).exists();
    assert!(gone, "{name:?} is in the queue");
    run
}

/// Puts the task `name` into the queue, starts it and gives `answer` at
/// its question. Gives the run folder.
fn ended(dir: &Path, name: &str, answer: &str) -> PathBuf {
    put(dir, name, "An earlier task\n");
    let run = starts(dir, name);
    good(dir, &["answer", id(&run), "look", answer]);
    run
}

/// Writes the record of the merge commit `merge` into the run folder.
fn record(run: &Path, merge: &str) {
    common::merge_record(run);
    let text = common::RECORD.replace(&"2".repeat(40), merge);
    fs::write(run.join("merged"), text).unwrap();
}

/// Does the task `name` up to Done, with a record of a merge commit in the
/// project folder. Gives the run folder.
fn merged(dir: &Path, name: &str) -> PathBuf {
    let run = ended(dir, name, "yes");
    record(&run, &commit(dir, "the merge"));
    run
}

/// The cause that `queue` shows for the task `name`. None if `queue` shows
/// the task with no cause.
fn cause(dir: &Path, name: &str) -> Option<String> {
    let text = good(dir, &["queue"]);
    let start = format!("{name}  Files:");
    let mut lines = text.lines().skip_while(|l| !l.starts_with(&start));
    assert!(lines.next().is_some(), "{name} is not there: {text}");
    let mut own = lines.take_while(|l| l.starts_with("  "));
    let held = own.find_map(|l| l.strip_prefix("  Held: "));
    held.map(str::to_owned)
}

/// The task `name` is held, and its cause has each of `words`.
fn has_cause(dir: &Path, name: &str, words: &[&str]) {
    let held = cause(dir, name);
    let held = held.unwrap_or_else(|| panic!("{name} is not held"));
    for word in words {
        assert!(held.contains(*word), "no {word:?}: {held}");
    }
}

/// `run --next` gives an error with `word`. It keeps the queue and makes no
/// run folder. Gives the error text.
fn refused(dir: &Path, word: &str) -> String {
    let (queue, runs) = (queued(dir), run_count(dir));
    let out = cu(dir, &NEXT);
    let text = all(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains(word), "no {word:?}: {text}");
    assert_eq!(queued(dir), queue, "{text}");
    assert_eq!(run_count(dir), runs, "{text}");
    text
}

/// The task `name` is held with each of `words`, and no other task of the
/// queue can start.
fn held(dir: &Path, name: &str, words: &[&str]) {
    has_cause(dir, name, words);
    refused(dir, "codeumbrella queue");
}

/// Puts a simulated `ps` into the project. The command starts it when it
/// makes the file `lock`, so after the first check of the queue. It does
/// `work` and gives no start time.
fn ps_that_does(dir: &Path, work: &str) {
    let file = dir.join("bin/ps");
    fs::write(&file, format!("#!/bin/sh\n{work}\nexit 1\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&file, mode).unwrap();
}

// ---------------------------------------------------------------------
// The status of the earlier task
// ---------------------------------------------------------------------

#[test]
fn a_task_waits_for_a_task_that_is_in_the_queue() {
    let dir = project();
    let body = format!("Do b.\nPurpose: b.\nNeeds: {FIRST}\nFiles: b.rs\n");
    put(&dir, FIRST, "Do a.\n");
    put(&dir, SECOND, &body);
    let first = format!("{FIRST}  Files: not given\n");
    let second = format!("{SECOND}  Files: b.rs\n  Purpose: b.\n");
    let cause = format!("  Held: {FIRST} is in the queue\n");
    let want = format!("{first}{second}{cause}");
    assert_eq!(good(&dir, &["queue"]), want);
    assert_eq!(queued(&dir), [FIRST, SECOND]);
    assert_eq!(read(&dir.join(QUEUE).join(SECOND)), body);
    assert_eq!(run_count(&dir), 0, "a run started");
}

#[test]
fn a_held_task_does_not_stop_a_different_task() {
    let dir = project();
    put(&dir, FIRST, &needs(SECOND));
    put(&dir, SECOND, "Do b.\n");
    starts(&dir, SECOND);
    assert_eq!(queued(&dir), [FIRST]);
}

/// The record is there in each check, so only the status holds the task.
#[test]
fn a_task_waits_for_a_run_that_is_not_done() {
    let dir = project();
    put(&dir, FIRST, "Do a.\n");
    let run = starts(&dir, FIRST);
    record(&run, &commit(&dir, "the merge"));
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, SECOND, &[FIRST, id(&run), "Waiting"]);
    let state = run.join("state.json");
    let waiting = read(&state);
    let running = waiting.replace("\"Waiting\"", "\"Running\"");
    assert_ne!(waiting, running, "no status Waiting in the notebook");
    fs::write(&state, running).unwrap();
    held(&dir, SECOND, &[FIRST, id(&run), "Running"]);
    fs::write(&state, waiting).unwrap();
    good(&dir, &["answer", id(&run), "look", "no"]);
    held(&dir, SECOND, &[FIRST, id(&run), "Stopped"]);
    // The record is there, so the merge is done. Only the steps after it are not.
    let resume = format!("codeumbrella resume {}", id(&run));
    held(&dir, SECOND, &["merge is done", &resume]);
    fs::remove_file(run.join("merged")).unwrap();
    let held = cause(&dir, SECOND).unwrap();
    assert!(!held.contains("resume"), "{held}");
}

/// The person sees why a later task starts before an earlier one.
#[test]
fn run_next_shows_each_file_that_it_skips() {
    let dir = project();
    put(&dir, FIRST, &needs("09-none.txt"));
    put(&dir, SECOND, &needs("08-none.txt"));
    put(&dir, THIRD, "Do c.\n");
    let text = good(&dir, &NEXT);
    for (file, name) in [(FIRST, "09-none.txt"), (SECOND, "08-none.txt")] {
        let line = format!("Held: {file}: no task has the name {name}\n");
        assert!(text.contains(&line), "no {line:?}: {text}");
    }
    assert_eq!(queued(&dir), [FIRST, SECOND]);
}

/// A file name that is used again can name an old run. So the person sees
/// which run freed the task.
#[test]
fn the_run_that_freed_a_task_is_shown() {
    let dir = project();
    let run = merged(&dir, FIRST);
    put(&dir, SECOND, &needs(FIRST));
    let line = format!("Needs: {FIRST} is done in {}\n", id(&run));
    let text = good(&dir, &["queue"]);
    assert!(text.contains(&format!("  {line}")), "{text}");
    let text = good(&dir, &NEXT);
    assert!(text.contains(&line), "{text}");
}

#[test]
fn a_task_waits_for_a_done_run_that_has_no_record_of_a_merge() {
    let dir = project();
    let run = ended(&dir, FIRST, "yes");
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, SECOND, &[FIRST, id(&run), NO_RECORD]);
    let text = "PR: https://github.com/o/r/pull/7\nBranch: master\n";
    fs::write(run.join("merged"), text).unwrap();
    held(&dir, SECOND, &[FIRST, id(&run), NO_RECORD]);
}

#[test]
fn a_done_and_merged_task_frees_the_next_task() {
    let dir = project();
    merged(&dir, FIRST);
    commit(&dir, "a commit after the merge");
    put(&dir, SECOND, &needs(FIRST));
    assert_eq!(cause(&dir, SECOND), None);
    // No command starts a task by itself, only `run --next`.
    assert_eq!(run_count(&dir), 1, "a run started");
    assert_eq!(queued(&dir), [SECOND]);
    starts(&dir, SECOND);
}

/// A commit of a different branch is in the project, but `HEAD` does not
/// have it.
#[test]
fn a_task_waits_until_the_project_folder_has_the_merge_commit() {
    let dir = project();
    let run = ended(&dir, FIRST, "yes");
    git(&dir, &["checkout", "--quiet", "-b", "side"]);
    let merge = commit(&dir, "the merge");
    git(&dir, &["checkout", "--quiet", "master"]);
    record(&run, &merge);
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, SECOND, &[FIRST, merge.as_str(), "git pull"]);
    // The project does not know this commit.
    let unknown = "2".repeat(40);
    record(&run, &unknown);
    held(&dir, SECOND, &[FIRST, unknown.as_str(), "git pull"]);
    record(&run, &merge);
    git(&dir, &["merge", "--quiet", "--ff-only", "side"]);
    assert_eq!(cause(&dir, SECOND), None);
    starts(&dir, SECOND);
}

// ---------------------------------------------------------------------
// The check runs again
// ---------------------------------------------------------------------

#[test]
fn a_change_of_the_branch_or_of_the_result_holds_the_task_again() {
    let dir = project();
    let first = git(&dir, &["rev-parse", "HEAD"]);
    let run = merged(&dir, FIRST);
    let merge = git(&dir, &["rev-parse", "HEAD"]);
    put(&dir, SECOND, &needs(FIRST));
    assert_eq!(cause(&dir, SECOND), None);
    git(&dir, &["reset", "--quiet", "--hard", &first]);
    held(&dir, SECOND, &[merge.as_str(), "git pull"]);
    git(&dir, &["reset", "--quiet", "--hard", &merge]);
    assert_eq!(cause(&dir, SECOND), None);
    fs::remove_file(run.join("merged")).unwrap();
    held(&dir, SECOND, &[id(&run), NO_RECORD]);
    record(&run, &merge);
    starts(&dir, SECOND);
}

#[test]
fn a_change_of_the_result_directly_before_the_move_holds_the_task() {
    let dir = project();
    let run = merged(&dir, CODES);
    put(&dir, SECOND, &needs(CODES));
    assert_eq!(cause(&dir, SECOND), None);
    let file = format!("{RUNS}/{}/merged", id(&run));
    ps_that_does(&dir, &format!("rm {file}"));
    let error = refused(&dir, SECOND_CHECK);
    assert!(!run.join("merged").exists(), "ps did not run: {error}");
    assert!(error.contains(NO_RECORD), "{error}");
    // The error shows no terminal code of the name.
    assert!(error.contains(SHOWN), "{error:?}");
    let odd = |c: char| c == '\u{1b}' || c == '\u{202e}';
    assert!(!error.contains(odd), "{error:?}");
    fs::remove_file(dir.join("bin/ps")).unwrap();
    record(&run, &git(&dir, &["rev-parse", "HEAD"]));
    starts(&dir, SECOND);
}

#[test]
fn a_change_of_the_branch_directly_before_the_move_holds_the_task() {
    let dir = project();
    let first = git(&dir, &["rev-parse", "HEAD"]);
    merged(&dir, FIRST);
    let merge = git(&dir, &["rev-parse", "HEAD"]);
    put(&dir, SECOND, &needs(FIRST));
    assert_eq!(cause(&dir, SECOND), None);
    ps_that_does(&dir, &format!("git reset --quiet --hard {first}"));
    let error = refused(&dir, SECOND_CHECK);
    assert!(error.contains(&merge), "{error}");
    fs::remove_file(dir.join("bin/ps")).unwrap();
    git(&dir, &["reset", "--quiet", "--hard", &merge]);
    starts(&dir, SECOND);
}

// ---------------------------------------------------------------------
// The run that counts
// ---------------------------------------------------------------------

#[test]
fn the_newest_run_of_the_name_counts() {
    let dir = project();
    let runs = dir.join(RUNS);
    let done = merged(&dir, FIRST);
    fs::rename(&done, runs.join(EARLY)).unwrap();
    let stopped = ended(&dir, FIRST, "no");
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, SECOND, &[FIRST, id(&stopped), "Stopped"]);
    // After this rename, the Done run is the newest one.
    let before = runs.join("run-1000000000-0000");
    fs::rename(&stopped, before).unwrap();
    assert_eq!(cause(&dir, SECOND), None);
    starts(&dir, SECOND);
}

/// A run that did not get the file has the event, but no `task.txt`.
#[test]
fn a_run_with_no_task_does_not_count() {
    let dir = project();
    let run = merged(&dir, FIRST);
    let late = dir.join(RUNS).join(LATE);
    fs::create_dir(&late).unwrap();
    let events = "events.jsonl";
    fs::copy(run.join(events), late.join(events)).unwrap();
    put(&dir, SECOND, &needs(FIRST));
    assert_eq!(cause(&dir, SECOND), None);
    starts(&dir, SECOND);
}

#[test]
fn a_task_that_went_back_to_the_queue_holds_the_next_task() {
    let dir = project();
    let run = ended(&dir, FIRST, "no");
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, SECOND, &[id(&run), "Stopped"]);
    good(&dir, &["requeue", id(&run)]);
    has_cause(&dir, SECOND, &[FIRST, "is in the queue"]);
    starts(&dir, FIRST);
}

// ---------------------------------------------------------------------
// The line `Needs:`
// ---------------------------------------------------------------------

#[test]
fn a_name_with_no_task_holds_the_task() {
    let dir = project();
    put(&dir, SECOND, &needs("09-none.txt"));
    held(&dir, SECOND, &["no task has the name 09-none.txt"]);
    put(&dir, SECOND, "A task\nNeeds:\n");
    held(&dir, SECOND, &["no task has the name"]);
}

#[test]
fn a_task_that_needs_itself_is_held() {
    let dir = project();
    put(&dir, FIRST, &needs(FIRST));
    held(&dir, FIRST, &[FIRST, "is in the queue"]);
}

#[test]
fn two_tasks_that_need_each_other_are_held() {
    let dir = project();
    put(&dir, FIRST, &needs(SECOND));
    put(&dir, SECOND, &needs(FIRST));
    held(&dir, FIRST, &[SECOND, "is in the queue"]);
    held(&dir, SECOND, &[FIRST, "is in the queue"]);
}

#[test]
fn each_line_needs_must_have_a_complete_task() {
    for (done, open) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let dir = project();
        merged(&dir, done);
        let body = format!("Needs: {FIRST}\nA task\nNeeds: {SECOND}\n");
        put(&dir, THIRD, &body);
        held(&dir, THIRD, &["no task has the name", open]);
        merged(&dir, open);
        assert_eq!(cause(&dir, THIRD), None, "{done} was first");
        starts(&dir, THIRD);
    }
}

#[test]
fn only_a_line_that_starts_with_needs_holds_a_task() {
    let dir = project();
    let body = "The text Needs: 09-none.txt is here.\n Needs: 09-none.txt\n";
    put(&dir, FIRST, body);
    assert_eq!(cause(&dir, FIRST), None);
    starts(&dir, FIRST);
}

#[test]
fn the_cause_shows_no_terminal_code_of_the_name() {
    let dir = project();
    put(&dir, SECOND, &needs(CODES));
    let text = good(&dir, &["queue"]);
    let odd = |c: char| c == '\u{1b}' || c == '\u{202e}';
    assert!(!text.contains(odd), "{text:?}");
    held(&dir, SECOND, &[SHOWN]);
}

// ---------------------------------------------------------------------
// An error of the check
// ---------------------------------------------------------------------

#[test]
fn an_error_of_the_check_holds_the_task() {
    let dir = project();
    let run = merged(&dir, FIRST);
    put(&dir, SECOND, &needs(FIRST));
    assert_eq!(cause(&dir, SECOND), None);
    let state = run.join("state.json");
    let kept = read(&state);
    fs::write(&state, "x").unwrap();
    held(&dir, SECOND, &["notebook"]);
    fs::write(&state, kept).unwrap();
    // The command cannot read a folder as a file.
    let events = run.join("events.jsonl");
    fs::rename(&events, run.join("kept")).unwrap();
    fs::create_dir(&events).unwrap();
    held(&dir, SECOND, &["cannot read", "events.jsonl"]);
    fs::remove_dir(&events).unwrap();
    fs::rename(run.join("kept"), &events).unwrap();
    starts(&dir, SECOND);
}
