//! Tests of the shell commands that the Claude part reads from a `trace`.
//! The planner wrote the `trace` lines. No Claude, no network.

#![deny(clippy::let_underscore_must_use)]

use codeumbrella::claude::read_reply;
use codeumbrella::engine::{Hidden, Numbers, Shell};
use serde_json::{Value, json};

/// A test command with the mark first.
const CMD: &str = ": test_command; cargo test";

/// A good result line of a worker.
const RESULT: &str = concat!(
    r#"{"type":"result","is_error":false,"result":"","#,
    r#""structured_output":{"ok":true,"summary":"All good."}}"#,
);

/// Error texts with no exit code in their first line.
const NO_NUMBER: [&str; 4] = [
    "Exit code",
    "Exit code x\nboom",
    "Command timed out after 20m 0s",
    "boom\nExit code 1",
];

/// The line of a Bash command with the id `id` and the text `command`.
fn bash(id: &str, command: &str) -> String {
    let input = json!({"command": command, "timeout": 1_200_000});
    let item = json!({"type": "tool_use", "id": id, "name": "Bash", "input": input});
    let line = json!({"type": "assistant", "message": {"content": [item]}});
    line.to_string()
}

/// The line of the result of the command `id`. `content` is the field
/// `content`, and `tool` is the field `tool_use_result` of the line.
fn result(id: &str, content: &Value, error: bool, tool: &Value) -> String {
    let item = json!({
        "type": "tool_result",
        "tool_use_id": id,
        "content": content,
        "is_error": error
    });
    let message = json!({"content": [item]});
    let line = json!({"type": "user", "message": message, "tool_use_result": tool});
    line.to_string()
}

/// The shell commands that `read_reply` reads from `lines` and `RESULT`.
fn shells(lines: &[String]) -> Vec<Shell> {
    let text = format!("{}\n{RESULT}\n", lines.join("\n"));
    let mut numbers = Numbers::default();
    let read = read_reply(&text, &mut numbers);
    assert!(read.is_ok(), "{read:?}");
    numbers.shells.expect("no list of shell commands")
}

/// A shell command with the text `command`, the exit code `exit` and `hidden`.
fn shell(command: &str, exit: Option<i64>, hidden: Option<Hidden>) -> Shell {
    Shell {
        command: command.to_owned(),
        exit,
        hidden,
    }
}

/// The `hidden` of a good command with the field `hiddenRunFailure`.
fn hidden_of(flag: &Value) -> Option<Hidden> {
    let out = json!("test result: ok");
    let tool = json!({"stdout": "ok", "hiddenRunFailure": flag});
    let lines = [bash("t1", CMD), result("t1", &out, false, &tool)];
    let found = shells(&lines);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].exit, Some(0), "{flag}");
    found[0].hidden
}

#[test]
fn a_failed_bash_command_gives_its_exit_code() {
    let out = json!("Exit code 1\nerror: 2 tests failed");
    let tool = json!("Error: Exit code 1\nerror: 2 tests failed");
    let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(1), None)]);
}

#[test]
fn a_good_bash_command_gives_exit_code_0() {
    let out = json!("test result: ok");
    let tool = json!({"stdout": "ok", "stderr": "", "interrupted": false});
    let lines = [bash("t1", CMD), result("t1", &out, false, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(0), None)]);
}

#[test]
fn the_exit_codes_minus_1_and_137_are_read() {
    let tool = json!("Error");
    let minus = result("a", &json!("Exit code -1"), true, &tool);
    let killed = result("b", &json!("Exit code 137\nKilled"), true, &tool);
    let lines = [bash("a", CMD), minus, bash("b", "cargo test"), killed];
    let want = [
        shell(CMD, Some(-1), None),
        shell("cargo test", Some(137), None),
    ];
    assert_eq!(shells(&lines), want);
}

#[test]
fn an_error_with_no_number_in_its_first_line_gives_no_exit_code() {
    let tool = json!("Error");
    for text in NO_NUMBER {
        let out = json!(text);
        let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
        let found = shells(&lines);
        assert_eq!(found, [shell(CMD, None, None)], "{text:?}");
    }
}

#[test]
fn an_error_text_with_error_first_gives_its_exit_code() {
    let out = json!("Error: Exit code 4\nboom");
    let tool = json!("Error: Exit code 4\nboom");
    let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(4), None)]);
}

#[test]
fn hidden_run_failure_tests_gives_hidden_tests() {
    assert_eq!(hidden_of(&json!("tests")), Some(Hidden::Tests));
}

#[test]
fn hidden_run_failure_other_gives_hidden_other() {
    assert_eq!(hidden_of(&json!("other")), Some(Hidden::Other));
}

#[test]
fn an_unknown_value_of_hidden_run_failure_gives_hidden_other() {
    for flag in [json!(true), json!("x"), json!({"exitCode": 1})] {
        assert_eq!(hidden_of(&flag), Some(Hidden::Other), "{flag}");
    }
}

#[test]
fn hidden_run_failure_with_false_or_null_sets_no_hidden() {
    for flag in [json!(false), Value::Null] {
        assert_eq!(hidden_of(&flag), None, "{flag}");
    }
}

#[test]
fn a_command_in_the_background_has_no_exit_code() {
    let input = json!({"command": CMD, "run_in_background": true});
    let item = json!({"type": "tool_use", "id": "t1", "name": "Bash", "input": input});
    let call = json!({"type": "assistant", "message": {"content": [item]}});
    let out = json!("Command running in background with ID: b1");
    let tool = json!({"stdout": "", "backgroundTaskId": "b1"});
    let lines = [call.to_string(), result("t1", &out, false, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, None, None)]);
}

#[test]
fn a_command_at_its_time_limit_with_no_flag_has_no_exit_code() {
    let out = json!("Command running in background with ID: b2");
    let tool = json!({
        "stdout": "",
        "backgroundTaskId": "b2",
        "timedOutAfterMs": 1_200_000,
        "hiddenRunFailure": "tests"
    });
    let lines = [bash("t1", CMD), result("t1", &out, false, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, None, None)]);
}

#[test]
fn an_interrupted_command_has_no_exit_code_and_keeps_hidden_tests() {
    let tool = json!({
        "stdout": "",
        "interrupted": true,
        "hiddenRunFailure": "tests"
    });
    let texts = [
        (json!("test result: ok"), false),
        (json!("Exit code 1"), true),
    ];
    for (out, error) in &texts {
        let lines = [bash("t1", CMD), result("t1", out, *error, &tool)];
        let want = [shell(CMD, None, Some(Hidden::Tests))];
        assert_eq!(shells(&lines), want, "{out} {error}");
    }
}

/// The text of a Bash result at the time limit of the command.
const MOVED: &str = concat!(
    "Command did not complete within its 600s timeout ",
    "and was moved to the background",
);

#[test]
fn the_text_of_a_command_at_its_time_limit_gives_no_exit_code() {
    let texts = [MOVED.to_owned(), format!("running 9 tests\n{MOVED}")];
    let tools = [json!(MOVED), json!({"stdout": ""})];
    for text in &texts {
        for tool in &tools {
            let out = json!(text);
            let lines = [bash("t1", CMD), result("t1", &out, false, tool)];
            let found = shells(&lines);
            let want = [shell(CMD, None, None)];
            assert_eq!(found, want, "{text:?} {tool}");
        }
    }
}

#[test]
fn the_time_limit_text_with_is_error_true_keeps_exit_code_1() {
    let text = format!("Exit code 1\n{MOVED}");
    let tools = [json!(text), json!({"stdout": ""})];
    for tool in &tools {
        let out = json!(text);
        let lines = [bash("t1", CMD), result("t1", &out, true, tool)];
        let want = [shell(CMD, Some(1), None)];
        assert_eq!(shells(&lines), want, "{tool}");
    }
}

#[test]
fn the_time_limit_text_in_a_list_gives_no_exit_code() {
    let out = json!([{"type": "text", "text": MOVED}]);
    let lines = [bash("t1", CMD), result("t1", &out, false, &json!({}))];
    assert_eq!(shells(&lines), [shell(CMD, None, None)]);
}

#[test]
fn a_background_task_id_of_null_keeps_the_exit_code() {
    let out = json!("test result: ok");
    let tool = json!({"stdout": "ok", "backgroundTaskId": null});
    let lines = [bash("t1", CMD), result("t1", &out, false, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(0), None)]);
}

#[test]
fn run_in_background_with_false_keeps_the_exit_code() {
    let input = json!({"command": CMD, "run_in_background": false});
    let item = json!({"type": "tool_use", "id": "t1", "name": "Bash", "input": input});
    let call = json!({"type": "assistant", "message": {"content": [item]}});
    let out = json!("test result: ok");
    let lines = [call.to_string(), result("t1", &out, false, &json!({}))];
    assert_eq!(shells(&lines), [shell(CMD, Some(0), None)]);
}

#[test]
fn a_tool_use_result_that_is_a_text_is_read() {
    let out = json!("Exit code 2\nboom");
    let tool = json!("Error: Exit code 2\nboom");
    let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(2), None)]);
}

#[test]
fn a_text_tool_use_result_with_the_field_name_sets_no_hidden() {
    let out = json!("test result: ok");
    let tool = json!("hiddenRunFailure: tests");
    let lines = [bash("t1", CMD), result("t1", &out, false, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(0), None)]);
}

#[test]
fn a_bash_command_with_no_result_line_has_no_exit_code() {
    let out = json!("Exit code 1");
    let tool = json!("Error");
    let lines = [bash("t1", CMD), result("t9", &out, true, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, None, None)]);
}

#[test]
fn a_result_with_a_list_of_texts_is_read() {
    let out = json!([{"type": "text", "text": "Exit code 3\nboom"}]);
    let tool = json!("Error");
    let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
    assert_eq!(shells(&lines), [shell(CMD, Some(3), None)]);
}

#[test]
fn only_bash_commands_count() {
    let input = json!({"command": CMD});
    let item = json!({"type": "tool_use", "id": "t2", "name": "Read", "input": input});
    let read = json!({"type": "assistant", "message": {"content": [item]}});
    let out = json!("text");
    let tool = json!({});
    let lines = [read.to_string(), result("t2", &out, false, &tool)];
    let found = shells(&lines);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_bash_command_with_no_text_gives_an_empty_command() {
    let item = json!({"type": "tool_use", "id": "t1", "name": "Bash", "input": {}});
    let line = json!({"type": "assistant", "message": {"content": [item]}});
    let lines = [line.to_string(), bash("t2", "")];
    let want = [shell("", None, None), shell("", None, None)];
    assert_eq!(shells(&lines), want);
}

#[test]
fn the_list_keeps_the_sequence_of_the_commands() {
    let tool = json!({});
    let one = result("a", &json!("Exit code 5"), true, &tool);
    let two = result("b", &json!("ok"), false, &tool);
    let lines = [bash("a", "one"), bash("b", "two"), two, one];
    let want = [shell("one", Some(5), None), shell("two", Some(0), None)];
    assert_eq!(shells(&lines), want);
}

#[test]
fn a_line_that_is_not_json_does_not_count() {
    let half = r#"{"type":"assistant","message":{"con"#.to_owned();
    let lines = [half, "plain words".to_owned(), bash("t1", CMD)];
    assert_eq!(shells(&lines), [shell(CMD, None, None)]);
}

#[test]
fn a_trace_with_no_bash_command_gives_an_empty_list() {
    let mut numbers = Numbers::default();
    let read = read_reply(RESULT, &mut numbers);
    assert!(read.is_ok(), "{read:?}");
    assert_eq!(numbers.shells, Some(Vec::new()));
}

#[test]
fn a_trace_with_no_result_line_keeps_the_exit_codes() {
    let out = json!("Exit code 1\nerror: 2 tests failed");
    let tool = json!("Error: Exit code 1");
    let lines = [bash("t1", CMD), result("t1", &out, true, &tool)];
    let mut numbers = Numbers::default();
    let read = read_reply(&lines.join("\n"), &mut numbers);
    assert!(read.is_err(), "{read:?}");
    let want = vec![shell(CMD, Some(1), None)];
    assert_eq!(numbers.shells, Some(want));
}
