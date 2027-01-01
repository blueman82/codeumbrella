//! Tests of the proof of words: a dialog that a program answered, and many
//! chats that are not readable. Each chat is a simulated file. No worker.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::{env, fs};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const SHEET: &str = "start: ask\nsteps:\n  ask:\n    type: person\n";

/// The answer of each test. It quotes the one dialog.
const YES: &str = "The person gave this yes. Question: Good? Selected: Yes";

/// Runs the built command in `dir`, with its home folder there.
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
    format!("{stdout}{}", String::from_utf8_lossy(&o.stderr))
}

/// A project with a run that waits at `ask`. It gives the run id.
fn waiting() -> (common::TempDir, String) {
    let dir = common::temp_folder("proven-words-limits");
    fs::create_dir_all(dir.join("bin")).expect("make a folder");
    common::simulated_muninn(&dir.join("bin"));
    cu(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).expect("write the sheet");
    let text = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.expect("a run id").trim().to_owned();
    (dir, id)
}

/// A chat with one dialog that has these other keys.
fn write_dialog(dir: &Path, file: &str, more: &Value) {
    let now = OffsetDateTime::now_utc().format(&Rfc3339).expect("a time");
    let mut line = json!({
        "type": "user",
        "cwd": dir,
        "timestamp": now,
        "toolUseResult": {
            "questions": [{"question": "Good?"}],
            "answers": {"Good?": "Yes"},
        },
    });
    let keys = line.as_object_mut().expect("an object");
    keys.extend(more.as_object().expect("an object").clone());
    let path = dir.join("home/.claude/projects").join(file);
    fs::create_dir_all(path.parent().expect("a folder")).expect("make a folder");
    fs::write(path, format!("{line}\n")).expect("write a chat");
}

#[test]
fn a_dialog_of_a_program_is_no_proof() {
    let (dir, id) = waiting();
    for more in [
        json!({"entrypoint": "sdk-cli"}),
        json!({"entrypoint": "sdk-ts"}),
        json!({"isSidechain": true}),
    ] {
        write_dialog(&dir, "p/s.jsonl", &more);
        let text = cu(&dir, &["answer", &id, "ask", "yes", YES]);
        assert!(text.contains("in no message"), "{more}: {text}");
    }
    let own = json!({"entrypoint": "cli", "isSidechain": false});
    write_dialog(&dir, "p/s.jsonl", &own);
    let text = cu(&dir, &["answer", &id, "ask", "yes", YES]);
    assert!(text.contains("Status:   Done"), "{text}");
}

#[test]
fn with_many_closed_chats_the_error_names_the_first_and_the_count() {
    let (dir, id) = waiting();
    for file in ["a/s.jsonl", "b/s.jsonl", "c/s.jsonl"] {
        write_dialog(&dir, file, &json!({}));
        let path = dir.join("home/.claude/projects").join(file);
        let closed = fs::Permissions::from_mode(0o000);
        fs::set_permissions(path, closed).expect("close a chat");
    }
    let text = cu(&dir, &["answer", &id, "ask", "yes", YES]);
    assert!(text.contains("a/s.jsonl: "), "{text}");
    assert!(text.contains("; and 2 other paths. Next:"), "{text}");
    assert!(!text.contains("b/s.jsonl"), "{text}");
}
