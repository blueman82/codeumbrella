//! Tests of the next step that `status` prints after a step refused a link in
//! the folder `.git` of its work copy. They run the built command with the step
//! `mark` of the default sheet. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The last sentence of the error of the look for links.
const NEXT: &str = "Start the task again in a new run.";

/// The line of a run that cannot continue after that error.
const CANNOT: &str = "This run cannot continue, because a step refused its work copy.";

/// The next line for a task that did not come from the queue.
const TEXT_AT: &str = "The text of its task is in the field 'task' of state.json.";

/// The name of the queue file.
const NAME: &str = "01-a-task.txt";

/// Makes a work copy with one link to a place that is not there.
const ONE_LINK: &str = "git init --quiet \"$1\" && ln -s /no-such-path \"$1/.git/logs\"";

/// Makes a work copy with many links. Their paths have more characters than
/// the note of `status` can have.
const MANY_LINKS: &str = r#"git init --quiet "$1"
for n in 1 2 3 4 5 6 7 8 9; do
  ln -s /no-such-path "$1/.git/a-link-of-a-worker-with-a-long-name-$n"
done"#;

/// A new project after `init`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("linked-stop");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::simulated_ps(&bin);
    good(&dir, &["init"]);
    dir
}

/// Starts the built command in `dir`, with the simulated tools first.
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

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The output of a command that must be good.
#[track_caller]
fn good(dir: &Path, args: &[&str]) -> String {
    let o = cu(dir, args);
    assert!(o.status.success(), "{args:?}: {}", all(&o));
    all(&o)
}

/// A sheet with the step `mark` of the default sheet, after a step that makes
/// the work copy with the shell text `make`.
fn sheet(make: &str) -> Value {
    let mark = common::default_sheet().step("mark").unwrap().run.clone();
    let path = ".codeumbrella/runs/{run}/work";
    let words = json!([["sh", "-c", make, "sh", path]]);
    json!({
        "start": "make",
        "steps": {
            "make": {"type": "command", "run": words, "next": "mark"},
            "mark": {"type": "command", "run": mark},
        },
    })
}

/// Writes the sheet of the project. YAML can also read JSON.
fn put_sheet(dir: &Path, sheet: &Value) {
    let to = dir.join(".codeumbrella/graph.yaml");
    fs::write(to, sheet.to_string()).unwrap();
}

fn set_sheet(dir: &Path, make: &str) {
    put_sheet(dir, &sheet(make));
}

/// The id of the one run of the project.
fn only_run(dir: &Path) -> String {
    let runs = fs::read_dir(dir.join(".codeumbrella/runs")).unwrap();
    let folder = |p: &PathBuf| p.is_dir();
    let mut runs: Vec<PathBuf> = runs.map(|e| e.unwrap().path()).filter(folder).collect();
    assert_eq!(runs.len(), 1, "{runs:?}");
    let run = runs.remove(0);
    run.file_name().unwrap().to_str().unwrap().to_owned()
}

/// The note in the notebook of the run.
fn note(dir: &Path, id: &str) -> String {
    let path = dir.join(".codeumbrella/runs").join(id).join("state.json");
    let text = fs::read_to_string(path).unwrap();
    let state: Value = serde_json::from_str(&text).unwrap();
    state["note"].as_str().unwrap().to_owned()
}

/// `text` has the line that the run cannot continue, and `next` comes directly
/// after it. It has no offer of `resume`.
#[track_caller]
fn cannot_continue(text: &str, next: &str) {
    let want = format!("\n{CANNOT}\n{next}\n");
    assert!(text.contains(&want), "no {want}: {text}");
    assert!(!text.contains("To continue:"), "{text}");
    assert!(!text.contains("Resume only"), "{text}");
}

#[test]
fn a_refused_link_sends_a_queue_task_back_to_the_queue() {
    for make in [ONE_LINK, MANY_LINKS] {
        let dir = project();
        set_sheet(&dir, make);
        let queue = dir.join(".codeumbrella/queue");
        fs::create_dir_all(&queue).unwrap();
        fs::write(queue.join(NAME), "A task.\nPurpose: a text.\n").unwrap();
        let first = all(&cu(&dir, &["--min-free-gb", "0", "run", "--next"]));
        let id = only_run(&dir);
        let note = note(&dir, &id);
        assert!(note.contains(NEXT), "{note}");
        let next = format!("To start the task again: codeumbrella requeue {id}");
        cannot_continue(&first, &next);
        cannot_continue(&good(&dir, &["status", &id]), &next);

        // The next step of the text works.
        good(&dir, &["requeue", &id]);
        assert!(queue.join(NAME).is_file(), "the task is not in the queue");
    }
}

#[test]
fn a_refused_link_in_a_run_of_a_text_names_the_text_of_the_task() {
    let dir = project();
    set_sheet(&dir, ONE_LINK);
    let first = all(&cu(&dir, &["--min-free-gb", "0", "run", "a task"]));
    cannot_continue(&first, TEXT_AT);
    let id = only_run(&dir);
    cannot_continue(&good(&dir, &["status", &id]), TEXT_AT);
}

#[test]
fn an_answer_and_a_resume_print_the_same_lines() {
    let dir = project();
    let mut sheet = sheet(ONE_LINK);
    sheet["steps"]["make"]["next"] = json!("look");
    sheet["steps"]["look"] = json!({"type": "person", "next": "mark"});
    put_sheet(&dir, &sheet);
    let first = all(&cu(&dir, &["--min-free-gb", "0", "run", "a task"]));
    assert!(!first.contains(CANNOT), "{first}");
    let id = only_run(&dir);
    let answered = all(&cu(&dir, &["answer", &id, "look", "yes"]));
    cannot_continue(&answered, TEXT_AT);
    let resumed = all(&cu(&dir, &["resume", &id]));
    cannot_continue(&resumed, TEXT_AT);
}

/// Writes the folder of a stopped run with this note. Gives its path.
fn put_run(dir: &Path, id: &str, note: &str) -> PathBuf {
    let run = dir.join(".codeumbrella/runs").join(id);
    fs::create_dir_all(&run).unwrap();
    let book = json!({
        "task": "a task", "status": "Stopped", "at": "mark", "note": note,
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), book.to_string()).unwrap();
    run
}

/// Writes a run with a usual fault, which also holds the automatic start.
fn put_fault(dir: &Path, id: &str) {
    let run = put_run(dir, id, "Step mark: Error: the disk is full");
    let event = json!({
        "seq": 1, "time": "2026-12-31T08:00:00Z",
        "event": "stopped", "why": "problem",
    });
    fs::write(run.join("events.jsonl"), format!("{event}\n")).unwrap();
}

/// The held text for the refused run `id`. It offers no `resume`.
fn held(id: &str, others: &str) -> String {
    let all = [
        format!("held, {id} has a fault, and {others}."),
        format!("Run `codeumbrella requeue {id}`,"),
        format!("`codeumbrella stop {id}`"),
        format!("or `codeumbrella clean {id}`."),
        "`stop` and `clean` can remove the folder `work` of the run.".to_owned(),
    ];
    all.join(" ")
}

/// `status` and `queue` print the held text with the line `auto_start`. That
/// text is about the first run with a fault, not about the run of `status`.
#[test]
fn the_held_text_offers_no_resume_for_a_refused_work_copy() {
    let dir = project();
    let mut sheet = sheet(MANY_LINKS);
    put_sheet(&dir, &sheet);
    let first = all(&cu(&dir, &["--min-free-gb", "0", "run", "a task"]));
    cannot_continue(&first, TEXT_AT);
    let id = only_run(&dir);
    sheet["auto_start"] = json!({"max_runs": 2});
    put_sheet(&dir, &sheet);

    let status = good(&dir, &["status", &id]);
    cannot_continue(&status, TEXT_AT);
    let want = format!("\nStarts:   {}\n", held(&id, "0 other runs"));
    assert!(status.contains(&want), "no {want}: {status}");
    assert!(!status.contains("codeumbrella resume"), "{status}");
    let queue = good(&dir, &["queue"]);
    let want = format!("Automatic start: {}\n", held(&id, "0 other runs"));
    assert!(queue.contains(&want), "no {want}: {queue}");

    // `run-2` comes after the refused run, so the held text does not change.
    put_fault(&dir, "run-2");
    let status = good(&dir, &["status", "run-2"]);
    let want = format!("\nStarts:   {}\n", held(&id, "1 other run"));
    assert!(status.contains(&want), "no {want}: {status}");
    let want = "\nTo continue: codeumbrella resume run-2\n";
    assert!(status.contains(want), "no {want}: {status}");

    // `run-1` comes before it, and its fault is a usual one.
    put_fault(&dir, "run-1");
    let status = good(&dir, &["status", &id]);
    cannot_continue(&status, TEXT_AT);
    let want = "held, run-1 has a fault, and 2 other runs. Run `codeumbrella resume run-1`, ";
    assert!(status.contains(want), "no {want}: {status}");
}

/// Writes a stopped run with this note. `status` must offer `resume`.
#[track_caller]
fn offers_resume(dir: &Path, note: &str) {
    put_run(dir, "run-1", note);
    let text = good(dir, &["status", "run-1"]);
    let want = "\nTo continue: codeumbrella resume run-1\n";
    assert!(text.contains(want), "{note}: {text}");
    assert!(!text.contains("cannot continue"), "{note}: {text}");
}

/// The shell text of each step has the sentence too, and a note has the words
/// of its command. This test is good before the code.
#[test]
fn a_different_error_still_offers_resume() {
    let dir = project();
    let mark = common::default_sheet().step("mark").unwrap().run.clone();
    let words = mark[0].join(" ");
    let end = format!("\nThe command `{words} {NEXT}` gave it.");
    offers_resume(&dir, &format!("Step mark: Error: the disk is full{end}"));
    let worker = format!("Step build gave a bad result: I saw this text. {NEXT}");
    offers_resume(&dir, &worker);
    offers_resume(&dir, &format!("{worker} Then I went on."));
}
