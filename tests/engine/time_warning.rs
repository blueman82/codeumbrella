//! Tests of the time warning of the builder hook. The built command does the
//! work of the hook. The two tools are simulated. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, io::Write};

/// The value with the end of the total time, in Unix seconds.
const END: &str = "CODEUMBRELLA_END";

/// The value with the seconds of the last part of the total time.
const LAST: &str = "CODEUMBRELLA_LAST";

/// The seconds of the last part in the tests of the hook.
const PART: u64 = 1800;

/// The start of the count of the minutes in the warning.
const HEAD: &str = "Minutes left: ";

/// The full text of the warning after the count of the minutes.
const MORE: &str = concat!(
    " The supervisor stops this step at its time limit. Start no new part ",
    "of the work. Commit your complete work. Then do each necessary marked ",
    "test run, and give your result. If these runs cannot end in time, give ",
    "`ok: false`. The summary then names each run that did not end.",
);

/// The options of a run with the usual time limit.
const USUAL: [&str; 4] = ["--min-free-gb", "0", "run", "t"];

/// The options of a run with a limit of one minute with no output.
const SHORT: [&str; 6] = ["--min-free-gb", "0", "--step-minutes", "1", "run", "t"];

/// The options of a run with a limit that is too large for a sum.
const HUGE: [&str; 6] = [
    "--min-free-gb",
    "0",
    "--step-minutes",
    "300000000000000000",
    "run",
    "t",
];

/// A simulated `claude` or `codex`. It keeps the two time values.
const WORKER: &str = r#"#!/bin/sh
echo "$CODEUMBRELLA_END $CODEUMBRELLA_LAST" > "$(dirname "$0")/times"
for word; do
  if [ "$before" = "--output-last-message" ]; then
    echo '{"ok":true,"summary":"d"}' > "$word"
  fi
  before=$word
done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"d"}}'
"#;

/// A sheet with one worker step. `ROLE` is its role, and `TOOL` is its
/// provider.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: [[sh, -c, 'echo x > .codeumbrella/runs/{run}/work/x']]
    next: w
  w:
    role: ROLE
    provider: TOOL
    model: sonnet
    effort: medium
";

/// The Unix time of this moment, in seconds.
fn now() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.expect("a time after 1970").as_secs()
}

/// The `trace` file of the try `n` in the folder `dir`.
fn trace_of(dir: &Path, n: usize) -> PathBuf {
    dir.join(format!("build.{n}.trace.jsonl"))
}

/// Starts the hook of the built command with the two time values.
fn begin(trace: &Path, end: Option<&str>, last: Option<&str>) -> Child {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.arg("hook").env("CODEUMBRELLA_TRACE", trace);
    // A builder that runs this test has its own values.
    command.env_remove(END).env_remove(LAST);
    for (name, value) in [(END, end), (LAST, last)] {
        if let Some(value) = value {
            command.env(name, value);
        }
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    command.spawn().expect("start the hook")
}

/// Gives the hook its full input.
fn feed(child: &mut Child, input: &Value) {
    let mut pipe = child.stdin.take().expect("the input of the hook");
    let text = input.to_string();
    pipe.write_all(text.as_bytes()).expect("write the input");
}

/// The full warning with this count of minutes.
fn warning(minutes: u64) -> String {
    format!("{HEAD}{minutes}.{MORE}")
}

/// The text that the hook gives to the worker, if it gives one. The answer
/// must name the event of `input`.
fn answer(child: Child, input: &Value) -> Option<String> {
    let output = common::finish(child);
    assert!(output.status.success(), "{output:?}");
    let read = serde_json::from_slice::<Value>(&output.stdout);
    let read = read.unwrap_or_default();
    let special = &read["hookSpecificOutput"];
    let text = special["additionalContext"].as_str()?;
    let named = &special["hookEventName"];
    assert_eq!(named, &input["hook_event_name"], "{read}");
    Some(text.to_owned())
}

/// Runs the hook one time with the two time values.
fn hook(trace: &Path, end: Option<&str>, last: Option<&str>, input: &Value) -> Option<String> {
    let mut child = begin(trace, end, last);
    feed(&mut child, input);
    answer(child, input)
}

/// Runs the hook one time, `left` seconds before the end of the total time.
fn hook_at(trace: &Path, left: u64, input: &Value) -> Option<String> {
    let end = (now() + left).to_string();
    hook(trace, Some(&end), Some(&PART.to_string()), input)
}

/// The input of the hook after a good use of the tool `tool`.
fn after(tool: &str, given: &Value, said: &Value) -> Value {
    json!({
        "hook_event_name": "PostToolUse",
        "tool_name": tool,
        "tool_input": given,
        "tool_response": said,
    })
}

/// The input of the hook after a good shell command.
fn good() -> Value {
    after("Bash", &json!({"command": "ls"}), &json!("ok"))
}

/// The input of the hook after a failed shell command.
fn fails() -> Value {
    json!({
        "hook_event_name": "PostToolUseFailure",
        "tool_name": "Bash",
        "tool_input": {"command": "cargo build"},
        "error": "Exit code 1\nerror: a",
    })
}

/// One input for each type of tool use of Claude and of Codex.
fn inputs() -> [Value; 6] {
    let command = json!({"command": "ls"});
    let file = json!({"file_path": "/x"});
    let patch = json!({"command": "*** Begin Patch"});
    let full = json!({"stdout": "", "stderr": "", "interrupted": false});
    let said = json!("ok");
    [
        after("Bash", &command, &full),
        after("Bash", &command, &said),
        after("Read", &file, &said),
        after("Edit", &file, &said),
        after("apply_patch", &patch, &said),
        fails(),
    ]
}

#[test]
fn each_tool_use_can_give_the_one_warning_of_a_try() {
    let dir = common::temp_folder("time-warning");
    for (n, input) in inputs().iter().enumerate() {
        let trace = trace_of(&dir, n);
        let first = hook_at(&trace, 450, input);
        assert_eq!(first, Some(warning(7)), "{input}");
        let second = hook_at(&trace, 440, input);
        assert_eq!(second, None, "{input}");
    }
}

#[test]
fn the_warning_comes_only_in_the_last_part_of_the_time() {
    let dir = common::temp_folder("time-part");
    let (trace, input) = (trace_of(&dir, 1), good());
    for left in [3 * PART, PART + 120] {
        assert_eq!(hook_at(&trace, left, &input), None, "{left}");
    }
    // The two starts before did not use the warning.
    let text = hook_at(&trace, PART, &input).expect("a warning");
    // The clock can go on by one second before the hook reads it.
    let minutes = ["Minutes left: 30.", "Minutes left: 29."];
    assert!(minutes.iter().any(|m| text.contains(m)), "{text}");
}

#[test]
fn after_the_end_of_the_time_no_minute_is_left() {
    let dir = common::temp_folder("time-end");
    let end = (now() - 90).to_string();
    let trace = trace_of(&dir, 1);
    let text = hook(&trace, Some(&end), Some("1800"), &good());
    assert_eq!(text, Some(warning(0)));
}

#[test]
fn a_new_try_gets_its_own_warning() {
    let dir = common::temp_folder("time-tries");
    for n in [1, 2] {
        let trace = trace_of(&dir, n);
        let text = hook_at(&trace, 450, &good());
        assert!(text.is_some_and(|t| t.contains(HEAD)), "try {n}");
        assert_eq!(hook_at(&trace, 450, &good()), None, "try {n}");
    }
}

#[test]
fn a_missing_or_bad_value_gives_no_warning() {
    let dir = common::temp_folder("time-values");
    let end = (now() + 450).to_string();
    let end = end.as_str();
    let trace = trace_of(&dir, 1);
    for (end, last) in [
        (None, None),
        (Some(end), None),
        (None, Some("1800")),
        (Some("x"), Some("1800")),
        (Some(""), Some("1800")),
        (Some("-1"), Some("1800")),
        (Some(end), Some("x")),
    ] {
        let found = hook(&trace, end, last, &good());
        assert_eq!(found, None, "{end:?} {last:?}");
    }
    // The bad values did not use the warning.
    let text = hook_at(&trace, 450, &good()).expect("a warning");
    assert!(text.contains(HEAD), "{text}");
}

#[test]
fn the_time_warning_and_the_error_warning_can_come_together() {
    let dir = common::temp_folder("time-errors");
    let trace = trace_of(&dir, 1);
    for n in 1..=6 {
        // The third error is the first one in the last part of the time.
        let left = if n < 3 { 3 * PART } else { 450 };
        let text = hook_at(&trace, left, &fails()).unwrap_or_default();
        let count = format!("The same error came {n} times");
        assert_eq!(text.contains(&count), n % 3 == 0, "{n}: {text}");
        assert_eq!(text.contains(HEAD), n == 3, "{n}: {text}");
        assert_eq!(text.contains(&warning(7)), n == 3, "{n}: {text}");
    }
}

#[test]
fn an_error_counts_also_when_the_time_warning_comes_with_it() {
    let dir = common::temp_folder("time-count");
    let trace = trace_of(&dir, 1);
    for n in 1..=3 {
        let text = hook_at(&trace, 450, &fails()).unwrap_or_default();
        assert_eq!(text.contains(HEAD), n == 1, "{n}: {text}");
        let same = text.contains("The same error came 3 times");
        assert_eq!(same, n == 3, "{n}: {text}");
    }
}

#[test]
fn the_end_of_a_worker_does_not_use_the_warning() {
    let dir = common::temp_folder("time-result");
    let trace = trace_of(&dir, 1);
    for ok in [true, false] {
        let said = json!({"ok": ok, "summary": "d"});
        let claude = json!({
            "hook_event_name": "PreToolUse",
            "tool_name": "StructuredOutput",
            "tool_input": said,
        });
        let codex = json!({
            "hook_event_name": "Stop",
            "last_assistant_message": said.to_string(),
        });
        for input in [claude, codex] {
            assert_eq!(hook_at(&trace, 450, &input), None, "{input}");
        }
    }
    let text = hook_at(&trace, 450, &good()).expect("a warning");
    assert!(text.contains(HEAD), "{text}");
}

/// With no record, a warning could come after each tool use.
#[test]
fn a_hook_that_cannot_keep_its_record_gives_no_warning() {
    let dir = common::temp_folder("time-record");
    let trace = trace_of(&dir.join("not-there"), 1);
    assert_eq!(hook_at(&trace, 450, &good()), None);
}

#[test]
fn hooks_at_the_same_time_give_one_warning() {
    let dir = common::temp_folder("time-many");
    let trace = trace_of(&dir, 1);
    let end = (now() + 450).to_string();
    let mut children = Vec::new();
    for _ in 0..8 {
        children.push(begin(&trace, Some(&end), Some("1800")));
    }
    let input = good();
    for child in &mut children {
        feed(child, &input);
    }
    let mut texts = Vec::new();
    for child in children {
        texts.extend(answer(child, &input));
    }
    assert_eq!(texts.len(), 1, "{texts:?}");
}

/// Starts the built command with the folder `bin` first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> String {
    let bin = dir.join("bin");
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env_remove(END)
        .env_remove(LAST)
        .output()
        .expect("start codeumbrella");
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// Does a run with one worker step in a new project. It gives the two time
/// values of the worker, with a space between them.
fn times(tool: &str, role: &str, args: &[&str]) -> String {
    let dir = common::temp_folder("time-run");
    let bin = dir.join("bin");
    for name in ["bin", "home"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&bin);
    common::put_tool(&bin, tool, WORKER);
    cu(&dir, &["init"]);
    let sheet = SHEET.replace("ROLE", role).replace("TOOL", tool);
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let said = cu(&dir, args);
    assert!(said.contains("Status:   Done"), "{tool}: {said}");
    let text = fs::read_to_string(bin.join("times"));
    text.expect("the values of the worker").trim().to_owned()
}

#[test]
fn a_builder_gets_the_end_of_its_total_time_and_its_last_third() {
    for tool in ["claude", "codex"] {
        for (args, limit) in [(&USUAL[..], 1800_u64), (&SHORT[..], 60)] {
            let start = now();
            let found = times(tool, "builder", args);
            let stop = now();
            let values = found.split_once(' ').expect("two values");
            assert_eq!(values.1, limit.to_string(), "{tool}: {found}");
            let end: u64 = values.0.parse().expect("a number");
            let (least, most) = (start + 3 * limit, stop + 3 * limit);
            assert!((least..=most).contains(&end), "{tool}: {found}");
        }
    }
}

#[test]
fn a_very_large_time_limit_stops_no_builder() {
    for tool in ["claude", "codex"] {
        let found = times(tool, "builder", &HUGE);
        let values = found.split_once(' ').expect("two values");
        assert_eq!(values.0, u64::MAX.to_string(), "{tool}: {found}");
    }
}

#[test]
fn a_different_role_gets_no_time_value() {
    for tool in ["claude", "codex"] {
        assert_eq!(times(tool, "simplifier", &USUAL), "", "{tool}");
    }
}
