//! Tests of `scripts/compare-claude`. `codeumbrella` is the built command.
//! The Claude of the person is simulated. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Deserializer, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The simulated Claude of the person. The folder `CU_DATA` has its output,
/// and it writes there what it gets.
const CLAUDE: &str = r#"#!/bin/sh
echo start >> "$CU_DATA/calls"
printf '%s\n' "$@" > "$CU_DATA/args"
pwd -P > "$CU_DATA/folder"
cat > "$CU_DATA/prompt"
cat "$CU_DATA/error" >&2
cat "$CU_DATA/trace"
exit "$(cat "$CU_DATA/code")"
"#;

/// Writes the words and the `XDG_CONFIG_HOME` of each start, then starts the
/// built command.
const FACTORY: &str = r#"#!/bin/sh
printf '%s ' "$@" >> "$CU_DATA/factory"
printf '%s\n' "$XDG_CONFIG_HOME" >> "$CU_DATA/config"
exec "$CU_BUILT" "$@"
"#;

/// The two shell commands that Claude must run.
const GOOD: &str = "echo compare-good";
const BAD: &str = "sh -c 'echo compare-bad; exit 3'";

/// The last output line after an equal shape.
const AGREES: &str = "Claude agrees with the simulated worker.";

/// The positions of the lines in [`trace`].
const INIT: usize = 0;
const GOOD_CALL: usize = 1;
const GOOD_RESULT: usize = 3;
const BAD_CALL: usize = 4;
const BAD_RESULT: usize = 5;
const END_CALL: usize = 6;
const LAST: usize = 8;

/// The line of one tool use, with the fields of a recorded `trace`.
fn call(id: &str, name: &str, input: &Value) -> Value {
    let item = json!({
        "type": "tool_use", "id": id, "name": name, "input": input,
        "caller": {"type": "direct"}
    });
    let message = json!({"role": "assistant", "content": [item], "usage": {}});
    json!({"type": "assistant", "message": message, "session_id": "s"})
}

/// The line of the result of the tool use `id`.
fn answer(id: &str, content: &str, error: Option<bool>, tool: &Value) -> Value {
    let mut item = json!({
        "type": "tool_result", "tool_use_id": id, "content": content
    });
    if let Some(error) = error {
        item["is_error"] = json!(error);
    }
    let message = json!({"role": "user", "content": [item]});
    json!({"type": "user", "message": message, "tool_use_result": tool})
}

/// The lines of a Claude that agrees with the simulated worker. As a recorded
/// `trace`, they have more fields and more lines than the simulated ones.
fn trace() -> Vec<Value> {
    let good = json!({"command": GOOD, "description": "Print a word"});
    let bad = json!({"command": BAD, "description": "Print a word"});
    let said = json!({"ok": true, "summary": "Two commands ran."});
    let printed = json!({
        "stdout": "compare-good", "stderr": "", "interrupted": false,
        "isImage": false
    });
    let failed = "Exit code 3\ncompare-bad";
    let error = json!(format!("Error: {failed}"));
    let done = "Structured output provided successfully";
    vec![
        json!({"type": "system", "subtype": "init", "claude_code_version": "9.8.7"}),
        call("t1", "Bash", &good),
        json!({"type": "rate_limit_event", "rate_limit_info": {}}),
        answer("t1", "compare-good", Some(false), &printed),
        call("t2", "Bash", &bad),
        answer("t2", failed, Some(true), &error),
        call("t3", "StructuredOutput", &said),
        answer("t3", done, None, &json!(done)),
        json!({
            "type": "result", "subtype": "success", "is_error": false,
            "result": said.to_string(), "structured_output": said,
            "total_cost_usd": 0.2, "num_turns": 4, "permission_denials": [],
            "modelUsage": {"claude-x": {"inputTokens": 2}},
            "usage": {
                "input_tokens": 2, "cache_creation_input_tokens": 3,
                "cache_read_input_tokens": 4, "output_tokens": 5,
                "service_tier": "standard"
            }
        }),
        json!({"type": "system", "subtype": "late"}),
    ]
}

/// Removes the field `name` of the object at `at`.
fn remove(line: &mut Value, at: &str, name: &str) {
    let object = line.pointer_mut(at).and_then(Value::as_object_mut);
    let found = object.expect(at).remove(name);
    assert!(found.is_some(), "the test line has no {name}");
}

/// Gives the field at `at` a new value.
fn set(line: &mut Value, at: &str, value: Value) {
    *line.pointer_mut(at).expect(at) = value;
}

/// The output line of one field that is different.
fn field(part: &str, name: &str, simulated: &str, claude: &str) -> String {
    format!("Difference in {part}, {name}: simulated {simulated}, Claude {claude}")
}

/// The output line of a `trace` line that is not there.
fn missing(part: &str) -> String {
    format!("Difference in {part}: simulated line, Claude nothing")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script() -> PathBuf {
    root().join("scripts/compare-claude")
}

/// The text of `worker.py` with `after` at the position of `before`.
fn worker_with(before: &str, after: &str) -> String {
    let path = root().join("tests/engine/worker.py");
    let text = fs::read_to_string(path).unwrap();
    let count = text.matches(before).count();
    assert_eq!(count, 1, "worker.py must have one text {before}");
    text.replace(before, after)
}

fn shown(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// A folder with the simulated Claude and a home folder.
struct Place {
    top: common::TempDir,
}

impl Place {
    /// Makes the folder. The simulated Claude agrees with the worker.
    fn new() -> Self {
        let top = common::temp_folder("compare");
        for name in ["bin", "data", "home", "temp", "config"] {
            fs::create_dir(top.join(name)).unwrap();
        }
        common::put_tool(&top.join("bin"), "claude", CLAUDE);
        common::put_tool(&top.join("bin"), "codeumbrella", FACTORY);
        let place = Self { top };
        place.data("error", "");
        place.data("code", "0");
        place.gives(&trace());
        place
    }

    /// Writes a file for the simulated Claude.
    fn data(&self, name: &str, text: &str) {
        fs::write(self.top.join("data").join(name), text).unwrap();
    }

    /// Reads a file of the simulated commands. A missing file is empty.
    fn seen(&self, name: &str) -> String {
        let path = self.top.join("data").join(name);
        fs::read_to_string(path).unwrap_or_default()
    }

    /// Sets the `trace` of the simulated Claude. Two lines that are not JSON
    /// objects come after the lines.
    fn gives(&self, lines: &[Value]) {
        let mut text = String::new();
        for line in lines {
            text.push_str(&line.to_string());
            text.push('\n');
        }
        self.data("trace", &(text + "plain words\n7\n"));
    }

    /// The command that starts `script`.
    fn command(&self, script: &Path) -> Command {
        let path = env::var("PATH").unwrap();
        let path = format!("{}:{path}", self.top.join("bin").display());
        let mut command = Command::new(script);
        command.current_dir(self.top.path());
        command.env("PATH", path);
        command.env("HOME", self.top.join("home"));
        command.env("TMPDIR", self.top.join("temp"));
        command.env("XDG_CONFIG_HOME", self.top.join("config"));
        command.env("CU_DATA", self.top.join("data"));
        command.env("CU_BUILT", env!("CARGO_BIN_EXE_codeumbrella"));
        command
    }

    /// Starts `script` with no words.
    fn start(&self, script: &Path) -> Output {
        common::output(&mut self.command(script))
    }

    /// The scratch folders that stay.
    fn kept(&self) -> Vec<PathBuf> {
        let list = fs::read_dir(self.top.join("temp")).unwrap();
        let mut found = Vec::new();
        for entry in list {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("compare-claude-") {
                found.push(entry.path());
            }
        }
        found
    }

    /// Starts `script`. The output must have the lines `wanted` and no other
    /// difference. Gives the first output line.
    fn differs(&self, script: &Path, mut wanted: Vec<String>) -> String {
        let out = self.start(script);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{text}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let is_one = |l: &&str| l.starts_with("Difference in ");
        let mut found: Vec<&str> = stdout.lines().filter(is_one).collect();
        found.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(found, wanted, "{text}");
        assert!(!text.contains(AGREES), "{text}");

        let count = wanted.len();
        let head = format!("Differences: {count}. The trace of Claude: ");
        let last = stdout.lines().last().unwrap_or_default();
        let path = last.strip_prefix(&head).expect(&text);
        let kept = fs::read_to_string(path).expect(path);
        assert_eq!(kept, self.seen("trace"), "not the trace of Claude");
        assert_eq!(self.seen("calls"), "start\n", "the starts of Claude");
        stdout.lines().next().unwrap_or_default().to_owned()
    }

    /// Runs `command`. It must give 2 and an error with `words`. Claude must
    /// have `starts` starts.
    fn refuses(&self, command: &mut Command, words: &str, starts: usize) {
        let out = common::output(command);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(2), "{words}: {text}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(words), "no {words} in: {error}");
        for refused in ["Traceback", "Difference", AGREES, "\u{1b}"] {
            assert!(!text.contains(refused), "{refused} in: {text}");
        }
        let calls = self.seen("calls");
        assert_eq!(calls.lines().count(), starts, "{words}: {calls}");
    }

    /// Copies the script into a new folder with the simulated worker
    /// `worker`. Gives the path of the copy.
    fn copy_with(&self, worker: Option<&str>) -> PathBuf {
        let copy = self.top.join("copy");
        fs::create_dir_all(copy.join("scripts")).unwrap();
        fs::create_dir_all(copy.join("tests/engine")).unwrap();
        let to = copy.join("scripts/compare-claude");
        fs::copy(script(), &to).unwrap();
        if let Some(text) = worker {
            fs::write(copy.join("tests/engine/worker.py"), text).unwrap();
        }
        to
    }
}

// ---------------------------------------------------------------------
// An equal shape
// ---------------------------------------------------------------------

#[test]
fn an_equal_shape_is_good_after_one_start_of_claude() {
    let place = Place::new();
    let out = place.start(&script());
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines, ["Claude version: 9.8.7", AGREES], "{text}");
    assert_eq!(place.seen("calls"), "start\n", "the starts of Claude");
    let kept = place.kept();
    assert!(kept.is_empty(), "a scratch folder stays: {kept:?}");
}

/// The supervisor starts Claude, so Claude gets the options of a worker.
#[test]
fn claude_gets_the_options_of_a_worker_and_the_two_commands() {
    let place = Place::new();
    let out = place.start(&script());
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let args = place.seen("args");
    let options = [
        "--json-schema",
        "stream-json",
        "--strict-mcp-config",
        "--settings",
        "sonnet",
        "low",
    ];
    for option in options {
        assert!(args.lines().any(|l| l == option), "no {option}: {args}");
    }
    let prompt = place.seen("prompt");
    for command in [GOOD, BAD] {
        assert!(prompt.contains(command), "no {command} in: {prompt}");
    }
    // Each of the two runs has a time limit and no check of the free space.
    let factory = place.seen("factory");
    let start = "--step-minutes 5 --min-free-gb 0 run ";
    assert_eq!(factory.matches(start).count(), 2, "{factory}");
    // `init` and the two runs do not use the settings folder of the person.
    let scratch = place.top.join("temp/compare-claude-");
    let scratch = scratch.display().to_string();
    let config = place.seen("config");
    assert!(config.lines().count() >= 3, "no `init` or `run`: {config}");
    for line in config.lines() {
        assert!(line.starts_with(&scratch), "{config}");
    }
}

/// Claude gets the sandbox and the permissions that `init` writes for the
/// role `checker`. The script makes no wall weaker.
#[test]
fn claude_gets_the_full_settings_of_the_role() {
    let place = Place::new();
    let out = place.start(&script());
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let args = place.seen("args");
    let (_, rest) = args.split_once("\n--settings\n").expect(&args);
    let mut values = Deserializer::from_str(rest).into_iter::<Value>();
    let found = values.next().expect(&args).expect(&args);

    let role = root().join("roles/checker.claude.json");
    let role = fs::read_to_string(role).unwrap();
    let folder = place.seen("folder");
    let work = "{project}/.codeumbrella/runs/{run}/work";
    let role = role.replace(work, folder.trim_end());
    let wanted: Value = serde_json::from_str(&role).unwrap();
    assert_eq!(found, wanted, "the settings of Claude");
}

/// Claude can write two result lines. The supervisor reads the last one.
#[test]
fn the_last_of_two_result_lines_counts() {
    let place = Place::new();
    let mut lines = trace();
    let first = json!({"type": "result", "is_error": true, "result": "Not this"});
    lines.insert(LAST, first);
    place.gives(&lines);
    let out = place.start(&script());
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(text.contains(AGREES), "{text}");
}

// ---------------------------------------------------------------------
// A different shape
// ---------------------------------------------------------------------

#[test]
fn each_changed_field_of_the_last_line_is_one_difference() {
    let place = Place::new();
    let mut lines = trace();
    let last = &mut lines[LAST];
    remove(last, "", "is_error");
    remove(last, "", "total_cost_usd");
    set(last, "/result", Value::Null);
    set(last, "/num_turns", json!("4"));
    set(last, "/modelUsage", json!({}));
    set(last, "/structured_output/ok", json!("yes"));
    set(last, "/structured_output/summary", json!(["done"]));
    remove(last, "/usage", "input_tokens");
    remove(last, "/usage", "cache_creation_input_tokens");
    remove(last, "/usage", "cache_read_input_tokens");
    set(last, "/usage/output_tokens", json!({}));
    place.gives(&lines);
    let one = |name, simulated, claude| field("last line", name, simulated, claude);
    let wanted = vec![
        one("is_error", "boolean", "nothing"),
        one("total_cost_usd", "number", "nothing"),
        one("result", "text", "null"),
        one("num_turns", "number", "text"),
        one("modelUsage.*", "object", "nothing"),
        one("structured_output.ok", "boolean", "text"),
        one("structured_output.summary", "text", "list"),
        one("usage.input_tokens", "number", "nothing"),
        one("usage.cache_creation_input_tokens", "number", "nothing"),
        one("usage.cache_read_input_tokens", "number", "nothing"),
        one("usage.output_tokens", "number", "object"),
    ];
    let first = place.differs(&script(), wanted);
    assert_eq!(first, "Claude version: 9.8.7");
}

#[test]
fn each_changed_field_of_a_command_is_one_difference() {
    let place = Place::new();
    let mut lines = trace();
    let good = &mut lines[GOOD_RESULT];
    remove(good, "/message/content/0", "is_error");
    remove(good, "/tool_use_result", "stdout");
    remove(good, "/tool_use_result", "stderr");
    set(good, "/tool_use_result/interrupted", json!(true));
    let bad = &mut lines[BAD_RESULT];
    let text = json!("Failed with 3\ncompare-bad");
    set(bad, "/message/content/0/content", text);
    set(bad, "/message/content/0/is_error", json!(false));
    set(bad, "/tool_use_result", json!({"stdout": ""}));
    remove(&mut lines[END_CALL], "/message/content/0/input", "ok");
    place.gives(&lines);
    let item = "message.content[]";
    let (is_error, content) = (format!("{item}.is_error"), format!("{item}.content"));
    let ok = format!("{item}.input.ok");
    let stopped = "tool_use_result.interrupted";
    let (was, is) = ("\"Exit code 3\"", "\"Failed with 3\"");
    let wanted = vec![
        field("good result", &is_error, "boolean", "nothing"),
        field("good result", "tool_use_result.stdout", "text", "nothing"),
        field("good result", "tool_use_result.stderr", "text", "nothing"),
        field("good result", stopped, "false", "true"),
        field("bad result", &content, was, is),
        field("bad result", &is_error, "true", "false"),
        field("bad result", "tool_use_result", "text", "object"),
        field("end call", &ok, "boolean", "nothing"),
    ];
    place.differs(&script(), wanted);
}

/// The first line of the second text has the exit code too.
#[test]
fn a_changed_text_and_a_missing_object_are_differences() {
    let place = Place::new();
    let mut lines = trace();
    let text = json!("Printed:\ncompare-good");
    set(&mut lines[GOOD_RESULT], "/message/content/0/content", text);
    let text = json!("Exit code 3\ncompare-bad");
    set(&mut lines[BAD_RESULT], "/tool_use_result", text);
    remove(&mut lines[LAST], "", "usage");
    remove(&mut lines[LAST], "", "modelUsage");
    remove(&mut lines[LAST], "", "structured_output");
    place.gives(&lines);
    let content = "message.content[].content";
    let (word, printed) = ("\"compare-good\"", "\"Printed:\"");
    let (was, is) = ("\"Error: Exit code 3\"", "\"Exit code 3\"");
    let wanted = vec![
        field("good result", content, word, printed),
        field("bad result", "tool_use_result", was, is),
        field("last line", "usage", "object", "nothing"),
        field("last line", "modelUsage", "object", "nothing"),
        field("last line", "structured_output", "object", "nothing"),
    ];
    place.differs(&script(), wanted);
}

/// The version and the first line of a text come from Claude.
#[test]
fn the_output_has_no_terminal_code_of_claude() {
    let place = Place::new();
    let mut lines = trace();
    let version = json!("\u{1b}[31m9.8\u{202e}7");
    set(&mut lines[INIT], "/claude_code_version", version);
    let text = json!("\u{1b}[31mExit\u{202e}code 3\ncompare-bad");
    set(&mut lines[BAD_RESULT], "/tool_use_result", text);
    place.gives(&lines);
    let (was, is) = ("\"Error: Exit code 3\"", "\"Exit code 3\"");
    let wanted = vec![field("bad result", "tool_use_result", was, is)];
    let first = place.differs(&script(), wanted);
    assert_eq!(first, "Claude version: 9.8 7");
}

/// A new name of a tool or of a line type is a difference, not a fault.
#[test]
fn a_line_with_a_new_name_is_a_difference() {
    let place = Place::new();
    let mut lines = trace();
    remove(&mut lines[INIT], "", "claude_code_version");
    let name = "/message/content/0/name";
    for at in [GOOD_CALL, BAD_CALL, END_CALL] {
        set(&mut lines[at], name, json!("NewName"));
    }
    set(&mut lines[LAST], "/type", json!("end"));
    place.gives(&lines);
    let parts = ["good call", "bad call", "end call", "last line"];
    let wanted = parts.map(missing).to_vec();
    let first = place.differs(&script(), wanted);
    assert_eq!(first, "Claude version: not known");
}

#[test]
fn a_result_with_a_new_id_name_is_a_difference() {
    let place = Place::new();
    let mut lines = trace();
    for at in [GOOD_RESULT, BAD_RESULT] {
        remove(&mut lines[at], "/message/content/0", "tool_use_id");
    }
    place.gives(&lines);
    let wanted = ["good result", "bad result"].map(missing).to_vec();
    place.differs(&script(), wanted);
}

/// A new field of `worker.py` shows that the script reads that file.
#[test]
fn the_script_compares_claude_with_the_worker_of_the_tests() {
    let place = Place::new();
    let before = r#""is_error": False, "result": """#;
    let after = format!("{before}, \"new_field\": 1");
    let copy = place.copy_with(Some(&worker_with(before, &after)));
    let wanted = vec![field("last line", "new_field", "number", "nothing")];
    place.differs(&copy, wanted);
}

// ---------------------------------------------------------------------
// Faults
// ---------------------------------------------------------------------

#[test]
fn an_error_of_claude_is_a_fault_and_no_difference() {
    let said = "\u{1b}[31mNot\u{202e}logged in";
    let line = json!({"type": "result", "is_error": true, "result": said});
    let line = format!("{line}\n");
    let option = "error: unknown option '--json-schema'";
    let colored = "error: \u{1b}[31munknown\u{202e}option '--json-schema'";
    let login = "Claude reported an error: Not logged in";
    let faults = [
        (line.as_str(), "", login),
        ("", option, option),
        ("plain words\n7\n", colored, option),
    ];
    for (trace, error, words) in faults {
        let place = Place::new();
        place.data("trace", trace);
        place.data("error", error);
        place.data("code", "1");
        let mut command = place.command(&script());
        place.refuses(&mut command, words, 1);
        let kept = place.kept();
        assert_eq!(kept.len(), 1, "{words}: {kept:?}");
    }
}

#[test]
fn a_fault_after_the_start_names_the_folder_that_stays() {
    let place = Place::new();
    place.data("trace", "");
    let out = place.start(&script());
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(2), "{text}");
    let kept = place.kept();
    assert_eq!(kept.len(), 1, "{text}");
    let line = format!("The files stay in {}", kept[0].display());
    assert!(text.lines().any(|l| l == line), "no {line} in: {text}");
}

/// The simulated worker runs first, so its fault costs no money.
#[test]
fn a_fault_of_the_simulated_worker_starts_no_claude() {
    for worker in [None, Some("raise SystemExit(1)\n")] {
        let place = Place::new();
        let copy = place.copy_with(worker);
        let mut command = place.command(&copy);
        place.refuses(&mut command, "worker.py", 0);
    }
}

/// Each worker here has five of the six parts. A compare with it can miss a
/// difference, so the script must not start Claude.
#[test]
fn a_worker_without_one_part_starts_no_claude() {
    let call = r#""name": name, "input": given"#;
    let result = r#""tool_use_id": use, "content": text"#;
    let end = r#""name": "StructuredOutput""#;
    let last = r#"emit({**result, "structured_output": said, **NUMBERS})"#;
    // Only the second command has the word `exit`.
    let is_bad = r#""exit" in given["command"]"#;
    let no_good = format!(r#""name": name if {is_bad} else "", "input": given"#);
    let no_bad = format!(r#""name": "" if {is_bad} else name, "input": given"#);
    let workers = [
        (call, no_good.as_str()),
        (call, no_bad.as_str()),
        (
            result,
            r#""tool_use_id": use if code else "", "content": text"#,
        ),
        (
            result,
            r#""tool_use_id": "" if code else use, "content": text"#,
        ),
        (end, r#""name": """#),
        (last, "pass"),
    ];
    for (before, after) in workers {
        let place = Place::new();
        let copy = place.copy_with(Some(&worker_with(before, after)));
        let mut command = place.command(&copy);
        place.refuses(&mut command, "worker.py", 0);
    }
}

#[test]
fn a_missing_command_starts_no_claude() {
    for name in ["codeumbrella", "claude"] {
        let place = Place::new();
        // This `PATH` has only the folder of this test.
        let bin = place.top.join("bin");
        let python = "#!/bin/sh\nexec /usr/bin/python3 \"$@\"\n";
        common::put_tool(&bin, "python3", python);
        fs::remove_file(bin.join(name)).unwrap();
        let mut command = place.command(&script());
        command.env("PATH", &bin);
        let words = format!("`{name}` is not on the PATH");
        place.refuses(&mut command, &words, 0);
        let kept = place.kept();
        assert!(kept.is_empty(), "{name}: {kept:?}");
    }
}

#[test]
fn a_word_after_the_command_starts_no_claude() {
    let place = Place::new();
    for word in ["codex", "", "--help"] {
        let mut command = place.command(&script());
        command.arg(word);
        place.refuses(&mut command, "Usage: compare-claude", 0);
    }
}
