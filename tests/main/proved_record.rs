//! Tests of the lines of `proved.jsonl`, the record of the used messages. Each
//! chat is a simulated file. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;
use std::{env, fs};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// One question.
const SHEET: &str = r#"start: fill
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    next: ask
  ask:
    type: person
"#;

/// The words of the person.
const WORDS: &str = "The mark in src/a.rs is good.";

/// Runs the built command in `dir`, with its home folder and its chats there.
fn cu(dir: &Path, args: &[&str]) -> String {
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env_remove("CLAUDE_CONFIG_DIR");
    let o = common::output(&mut command);
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Each line has the step, the time of the question and the time of the
/// message as the chat has it. It has no words of the message.
#[test]
fn a_line_of_the_record_names_the_question_and_the_message() {
    let dir = common::temp_folder("proved-record");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("make a folder");
    common::simulated_muninn(&bin);
    cu(&dir, &["init"]);
    let sheet = dir.join(".codeumbrella/graph.yaml");
    fs::write(sheet, SHEET).expect("write the sheet");
    let text = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let line = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = line.unwrap_or_else(|| panic!("{text}")).trim();
    let run = dir.join(".codeumbrella/runs").join(id);
    let state = fs::read(run.join("state.json")).expect("read the notebook");
    let state: Value = serde_json::from_slice(&state).expect("a notebook");
    // The chat writes its time in its own way. The record keeps it.
    let now = OffsetDateTime::now_utc().format(&Rfc3339).expect("a time");
    let at = now.replace('Z', "+00:00");
    let message = json!({
        "type": "user",
        "origin": {"kind": "human"},
        "promptSource": "typed",
        "cwd": *dir,
        "timestamp": at,
        "message": {"role": "user", "content": WORDS},
    });
    let chats = dir.join("home/.claude/projects/p");
    fs::create_dir_all(&chats).expect("make a folder");
    fs::write(chats.join("s.jsonl"), format!("{message}\n")).expect("write a chat");
    let words = format!("The person gave this yes. {WORDS}");
    let found = cu(&dir, &["answer", id, "ask", "yes", &words]);
    assert!(found.contains("Status:   Done"), "{found}");
    let record = fs::read_to_string(run.join("proved.jsonl")).expect("read the record");
    let lines: Vec<Value> = record
        .lines()
        .map(|l| serde_json::from_str(l).expect("a line of JSON"))
        .collect();
    let want = json!({"step": "ask", "since": state["since"], "at": at});
    assert_eq!(lines, [want], "{record}");
}
