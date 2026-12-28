//! Tests of the shell commands that the Codex part reads from a `trace`.
//! No file on this computer shows a Codex `trace`, so the planner wrote
//! these lines. A real `trace` can have a different format. No Codex, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use codeumbrella::codex::read_shells;
use codeumbrella::engine::Shell;
use serde_json::{Value, json};

/// A test command with the mark first.
const CMD: &str = ": test_command; cargo test";

/// The outer shell commands that the Codex part removes.
const OUTER: [&str; 6] = [
    "bash -lc",
    "/bin/bash -lc",
    "zsh -lc",
    "/bin/zsh -c",
    "sh -c",
    "/usr/bin/sh -lc",
];

/// Outer shell commands that the Codex part keeps.
const KEPT: [&str; 3] = [
    "fish -c ': test_command; cargo test'",
    "bash -x ': test_command; cargo test'",
    "bash -lc : test_command; cargo test",
];

/// A test command with the mark first and the two quotation marks.
const QUOTED: &str = r#": test_command; echo 'a' "b""#;

/// Shell words that all have the text `QUOTED`.
const WORDS: [&str; 3] = [
    r#"': test_command; echo '\''a'\'' "b"'"#,
    r#"': test_command; echo '"'"'a'"'"' "b"'"#,
    r#"": test_command; echo 'a' \"b\"""#,
];

/// Texts after `-lc` that are not one shell word with a fixed text.
const NOT_ONE_WORD: [&str; 5] = [
    "'cargo' 'test'",
    "'cargo test",
    r#""cargo test"#,
    r#""cargo $HOME""#,
    r#""cargo `id`""#,
];

/// A Codex line of the type `kind` with a command item.
fn item_line(kind: &str, command: &str, exit: &Value) -> String {
    let item = json!({
        "id": "item_1",
        "type": "command_execution",
        "command": command,
        "aggregated_output": "",
        "exit_code": exit,
        "status": "completed"
    });
    let line = json!({"type": kind, "item": item});
    line.to_string()
}

/// A line of a completed command with the text `command`.
fn done(command: &str, exit: &Value) -> String {
    item_line("item.completed", command, exit)
}

/// The shell commands that `read_shells` reads from `lines`.
fn read(lines: &[String]) -> Vec<Shell> {
    read_shells(&lines.join("\n"))
}

/// A shell command with the text `command` and the exit code `exit`.
fn shell(command: &str, exit: Option<i64>) -> Shell {
    Shell {
        command: command.to_owned(),
        exit,
        hidden: None,
    }
}

#[test]
fn a_command_with_no_outer_shell_stays_as_it_is() {
    let lines = [done(CMD, &json!(1))];
    assert_eq!(read(&lines), [shell(CMD, Some(1))]);
}

#[test]
fn an_outer_shell_command_goes_away() {
    for outer in OUTER {
        let text = format!("{outer} '{CMD}'");
        let lines = [done(&text, &json!(0))];
        assert_eq!(read(&lines), [shell(CMD, Some(0))], "{text}");
    }
}

#[test]
fn an_unknown_outer_shell_command_stays() {
    for text in KEPT {
        let lines = [done(text, &json!(0))];
        assert_eq!(read(&lines), [shell(text, Some(0))], "{text}");
    }
}

#[test]
fn an_inner_text_with_a_quotation_mark_gets_its_actual_text() {
    for outer in OUTER {
        for word in WORDS {
            let text = format!("{outer} {word}");
            let lines = [done(&text, &json!(0))];
            assert_eq!(read(&lines), [shell(QUOTED, Some(0))], "{text}");
        }
    }
}

#[test]
fn a_backslash_goes_away_only_before_a_special_character() {
    let text = r#"bash -lc "a \$b \`c\` \\ \d""#;
    let lines = [done(text, &json!(0))];
    let want = r"a $b `c` \ \d";
    assert_eq!(read(&lines), [shell(want, Some(0))]);
}

#[test]
fn an_inner_text_that_is_not_one_word_stays() {
    for word in NOT_ONE_WORD {
        let text = format!("bash -lc {word}");
        let lines = [done(&text, &json!(0))];
        assert_eq!(read(&lines), [shell(&text, Some(0))], "{text}");
    }
}

#[test]
fn the_exit_codes_minus_1_and_137_are_read() {
    let lines = [done(CMD, &json!(-1)), done("cargo test", &json!(137))];
    let want = [shell(CMD, Some(-1)), shell("cargo test", Some(137))];
    assert_eq!(read(&lines), want);
}

#[test]
fn an_exit_code_that_is_not_a_number_gives_no_exit_code() {
    for exit in [Value::Null, json!("1"), json!(1.5)] {
        let lines = [done(CMD, &exit)];
        assert_eq!(read(&lines), [shell(CMD, None)], "{exit}");
    }
}

#[test]
fn a_started_item_does_not_count() {
    let lines = [item_line("item.started", CMD, &Value::Null)];
    let found = read(&lines);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn an_item_that_is_not_a_command_does_not_count() {
    let item = json!({"id": "item_2", "type": "agent_message", "text": CMD});
    let line = json!({"type": "item.completed", "item": item});
    let found = read(&[line.to_string()]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_line_that_is_not_json_does_not_count() {
    let half = r#"{"type":"item.completed","item":{"#.to_owned();
    let lines = [half, "plain words".to_owned(), done(CMD, &json!(2))];
    assert_eq!(read(&lines), [shell(CMD, Some(2))]);
}

#[test]
fn the_list_keeps_the_sequence_of_the_commands() {
    let lines = [done("one", &json!(5)), done("two", &json!(0))];
    let want = [shell("one", Some(5)), shell("two", Some(0))];
    assert_eq!(read(&lines), want);
}

#[test]
fn an_empty_trace_gives_an_empty_list() {
    let found = read_shells("");
    assert!(found.is_empty(), "{found:?}");
}
