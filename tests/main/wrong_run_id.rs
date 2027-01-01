//! Tests of `answer`, `resume` and `status` with an id that is not the id of a
//! run.
//! Tests of the proof of words too: a dialog that a program answered, and many
//! chats that are not readable. Each chat is a simulated file.
//! They start the built command. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// The text of a file `command.lock` that no command made.
const TEXT: &str = "a file of the person\n";

/// The folder of the runs, from the project folder.
const RUNS: &str = ".codeumbrella/runs";

/// A `ps` that finds no command. Its list of all commands is empty.
const NO_PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" = -A ]
"#;

/// The built command in the project folder `dir`. The folder `bin` of the
/// project comes first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let path = env::var("PATH").expect("PATH");
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    common::output(&mut command)
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The commands with the run id `id`.
fn commands(id: &str) -> [Vec<&str>; 4] {
    [
        vec!["answer", id, "ask", "yes"],
        vec!["resume", id],
        vec!["status", id],
        vec!["status", "--wait", id],
    ]
}

/// The names in a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).expect("read a folder") {
        let name = entry.expect("read an entry").file_name();
        found.push(name.to_string_lossy().into_owned());
    }
    found.sort();
    found
}

/// Gives `id` to each command. Each one gives the error, and the file
/// `command.lock` in `folder` stays as it is.
#[track_caller]
fn refuses(project: &Path, id: &str, folder: &Path) {
    let file = folder.join("command.lock");
    fs::write(&file, TEXT).expect("write command.lock");
    let before = names(folder);
    for args in commands(id) {
        let o = cu(project, &args);
        let text = all(&o);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {text}");
        let want = format!("Error: {id} is not a run id");
        assert!(text.contains(&want), "{args:?}: {text}");
        let found = fs::read_to_string(&file);
        let found = found.unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"));
        assert_eq!(found, TEXT, "{args:?}: {text}");
        assert_eq!(names(folder), before, "{args:?}: {text}");
    }
}

/// A temp folder with the folder `project` and a different folder `other`.
fn folders() -> common::TempDir {
    let top = common::temp_folder("wrong-run-id");
    let runs = top.join("project").join(RUNS);
    fs::create_dir_all(runs).expect("make the runs folder");
    fs::create_dir(top.join("other")).expect("make a folder");
    top
}

#[test]
fn a_path_to_a_different_folder_is_no_run_id_and_its_file_stays() {
    let top = folders();
    let (project, other) = (top.join("project"), top.join("other"));
    let full = other.display().to_string();
    refuses(&project, &full, &other);
    refuses(&project, "../../../other", &other);
}

/// The folder `other` has the notebook of a dead run. A repair of that run
/// removes `command.lock`, moves `lock` and changes the notebook.
#[test]
fn status_repairs_no_run_in_a_different_folder() {
    let top = folders();
    let (project, other) = (top.join("project"), top.join("other"));
    let bin = project.join("bin");
    fs::create_dir(&bin).expect("make a folder");
    common::put_tool(&bin, "ps", NO_PS);
    let mut gone = Command::new("true").spawn().expect("start true");
    gone.wait().expect("the end of true");
    let notebook = json!({
        "task": "a task", "status": "Running", "at": "one", "note": "",
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    let files = [
        ("command.lock", TEXT.to_owned()),
        ("lock", gone.id().to_string()),
        ("state.json", notebook.to_string()),
    ];
    let full = other.display().to_string();
    for id in [full.as_str(), "../../../other"] {
        for args in [&["status", id][..], &["status", "--wait", id]] {
            for (name, text) in &files {
                fs::write(other.join(name), text).expect("write a file");
            }
            let said = all(&cu(&project, args));
            for (name, text) in &files {
                let found = fs::read_to_string(other.join(name)).ok();
                assert_eq!(found.as_ref(), Some(text), "{args:?}, {name}: {said}");
            }
            let left = files.each_ref().map(|(name, _)| *name);
            assert_eq!(names(&other), left, "{args:?}: {said}");
        }
    }
}

#[test]
fn a_name_of_the_folder_itself_or_its_parent_is_no_run_id() {
    let top = folders();
    let project = top.join("project");
    refuses(&project, "..", &project.join(".codeumbrella"));
    refuses(&project, ".", &project.join(RUNS));
    refuses(&project, "", &project.join(RUNS));
}

#[test]
fn an_id_with_no_run_gives_an_error_that_tells_it() {
    let top = folders();
    let project = top.join("project");
    for args in commands("run-1") {
        let o = cu(&project, &args);
        let text = all(&o);
        assert_eq!(o.status.code(), Some(1), "{args:?}: {text}");
        let want = "Error: there is no run run-1";
        assert!(text.contains(want), "{args:?}: {text}");
        assert!(!text.contains("cannot lock"), "{args:?}: {text}");
        let left = names(&project.join(RUNS));
        assert_eq!(left, Vec::<String>::new(), "{args:?}: {text}");
    }
}

const SHEET: &str = "start: ask\nsteps:\n  ask:\n    type: person\n";

/// The answer of each test. It quotes the one dialog.
const YES: &str = "The person gave this yes. Question: Good? Selected: Yes";

/// The input of a dialog call in which the AI put no answer.
const CLEAN: &str = r#"{"questions":[]}"#;

/// Runs the built command in `dir`, with its home folder and its chats there.
fn chat_cu(dir: &Path, args: &[&str]) -> String {
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env_remove("CLAUDE_CONFIG_DIR");
    all(&common::output(&mut command))
}

/// A project with a run that waits at `ask`. It gives the run id.
fn waiting() -> (common::TempDir, String) {
    let dir = common::temp_folder("proven-words-limits");
    fs::create_dir_all(dir.join("bin")).expect("make a folder");
    common::simulated_muninn(&dir.join("bin"));
    chat_cu(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).expect("write the sheet");
    let text = chat_cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.expect("a run id").trim().to_owned();
    (dir, id)
}

/// A chat with one dialog. Its call has the text `input`, and its result has
/// these other keys.
fn write_dialog(dir: &Path, file: &str, input: &str, more: &Value) {
    let call = format!(
        r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"t","name":"AskUserQuestion","input":{input}}}]}}}}"#
    );
    let now = OffsetDateTime::now_utc().format(&Rfc3339).expect("a time");
    let mut line = json!({
        "type": "user",
        "cwd": dir,
        "timestamp": now,
        "message": {"content": [{"type": "tool_result", "tool_use_id": "t"}]},
        "toolUseResult": {
            "questions": [{"question": "Good?"}],
            "answers": {"Good?": "Yes"},
        },
    });
    let keys = line.as_object_mut().expect("an object");
    keys.extend(more.as_object().expect("an object").clone());
    let path = dir.join("home/.claude/projects").join(file);
    fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
    fs::write(path, format!("{call}\n{line}\n")).expect("write a chat");
}

#[test]
fn a_dialog_of_a_program_is_no_proof() {
    let (dir, id) = waiting();
    for more in [
        json!({"entrypoint": "sdk-cli"}),
        json!({"entrypoint": "sdk-ts"}),
        json!({"isSidechain": true}),
    ] {
        write_dialog(&dir, "p/s.jsonl", CLEAN, &more);
        let text = chat_cu(&dir, &["answer", &id, "ask", "yes", YES]);
        assert!(text.contains("in no message"), "{more}: {text}");
    }
    let own = json!({"entrypoint": "cli", "isSidechain": false});
    write_dialog(&dir, "p/s.jsonl", CLEAN, &own);
    let text = chat_cu(&dir, &["answer", &id, "ask", "yes", YES]);
    assert!(text.contains("Status:   Done"), "{text}");
}

#[test]
fn with_many_closed_chats_the_error_names_the_first_and_the_count() {
    let (dir, id) = waiting();
    for file in ["a/s.jsonl", "b/s.jsonl", "c/s.jsonl"] {
        write_dialog(&dir, file, CLEAN, &json!({}));
        let path = dir.join("home/.claude/projects").join(file);
        let closed = fs::Permissions::from_mode(0o000);
        fs::set_permissions(path, closed).expect("close a chat");
    }
    let text = chat_cu(&dir, &["answer", &id, "ask", "yes", YES]);
    assert!(text.contains("a/s.jsonl: "), "{text}");
    assert!(text.contains("; and 2 other paths. Next:"), "{text}");
    assert!(!text.contains("b/s.jsonl"), "{text}");
}

/// An AI can put an answer or a note into its dialog call, and the result can
/// show it as words of the person. So such a dialog is no proof.
#[test]
fn a_dialog_that_the_ai_filled_is_no_proof() {
    let (dir, id) = waiting();
    let write = |input: &str| write_dialog(&dir, "p/s.jsonl", input, &json!({}));
    for input in [
        r#"{"annotations":{"Good?":{"notes":"All."}}}"#,
        r#"{"answers":{"Good?":"Yes"}}"#,
        // No reader of JSON accepts half of a character.
        r#"{"metadata":{"source":"\ud800"}}"#,
    ] {
        write(input);
        let text = chat_cu(&dir, &["answer", &id, "ask", "yes", YES]);
        assert!(text.contains("in no message"), "{input}: {text}");
    }
    write(CLEAN);
    let text = chat_cu(&dir, &["answer", &id, "ask", "yes", YES]);
    assert!(text.contains("Status:   Done"), "{text}");
}
