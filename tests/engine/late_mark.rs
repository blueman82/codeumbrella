//! Tests of the refusal of a test command with text before its mark. The
//! built command does the work of the hook. The workers are simulated.
//! No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::{env, fs};

/// A task with a test command of one part.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// The summary of the simulated worker.
const SAID: &str = "I am done.";

/// A correct test command.
const GOOD: &str = ": test_command; cargo test";

/// A test command with a `cd` before the mark, as workers write it.
const PREFIXED: &str = "cd /tmp/x; : test_command; cargo test";

/// The full text of the refusal. It is one line.
const TEXT: &str = concat!(
    "This test command has text before the mark `: test_command; `, so its ",
    "result does not count. Write it as `: test_command; <command>`. Put no ",
    "`cd` and no other command before the mark. A value such as `A=b` comes ",
    "after the mark.",
);

/// Commands with text before the mark. The hook refuses each one.
const LATE: &[&str] = &[
    PREFIXED,
    r#"cd /tmp/x; : test_command; cargo test > "$TMPDIR/t.log" 2>&1"#,
    "cd /tmp/x && : test_command; cargo test",
    "cd '/tmp/a b' && : test_command; cargo test",
    r#"cd "/tmp/a b"; : test_command; cargo test"#,
    r#"cd "$(git rev-parse --show-toplevel)" && : test_command; cargo test"#,
    "cd /tmp/x\n: test_command; cargo test",
    "cd a;: test_command; cargo test",
    "cd a &&: test_command; cargo test",
    "cd a &: test_command; cargo test",
    "cd a ||: test_command; cargo test",
    "cd a |: test_command; cargo test",
    "(: test_command; cargo test)",
    "cd a\t&&\t: test_command; cargo test",
    "(cd sub && : test_command; cargo test)",
    " : test_command; cargo test",
    "\n: test_command; cargo test",
    "A=b : test_command; cargo test",
    "export A=b; : test_command; cargo test",
    "echo \u{e9}; : test_command; cargo test",
    "echo a#b; : test_command; cargo test",
    r#"echo "it's"; : test_command; cargo test"#,
    "git status # it's good\n: test_command; cargo test",
    "grep ': test_command; ' f; : test_command; cargo test",
];

/// Commands that the hook does not refuse. Each one has a correct mark, no
/// mark, or a mark that is only data.
const ACCEPTED: &[&str] = &[
    GOOD,
    ": test_command; cd sub && cargo test",
    ": test_command; A=b cargo test",
    ": test_command; cargo fmt --check; : test_command; cargo test",
    "",
    "cargo test",
    "cd /tmp/x && cargo build",
    "grep ': test_command; ' f",
    "cd a; grep -oh ': test_command; cargo' ../*.trace.jsonl",
    r#"cd a && grep ": test_command; " f"#,
    r#"echo "see : test_command; here""#,
    r#"echo "$(grep "a : test_command; b" f)""#,
    r#"echo "a \" : test_command; b""#,
    r"echo it\'s; grep ': test_command; ' f",
    "ls # : test_command; cargo test",
    "ls # it's\ngrep ': test_command; ' f",
    "cat << 'END'\n: test_command; cargo test\nEND",
    "cat > f <<END\nit's : test_command; x\nEND",
    "printf a: test_command; ls",
    "python3 -c 'print(\": test_command; \")'",
];

/// A simulated `claude` or `codex`. It keeps its hook settings.
const TOOL: &str = r#"#!/bin/sh
own=$(dirname "$0")
for word; do
  case "$before=$word" in
    --settings=*) printf '%s' "$word" > "$own/settings" ;;
    -c=hooks.*) printf '%s\n' "$word" >> "$own/hooks" ;;
    --output-last-message=*) echo '{"ok":true,"summary":"d"}' > "$word" ;;
  esac
  before=$word
done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"d"}}'
"#;

/// A sheet with one builder step. `TOOL` is its provider.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: [[sh, -c, 'echo x > .codeumbrella/runs/{run}/work/x']]
    next: w
  w:
    role: builder
    provider: TOOL
    model: m
    effort: low
";

/// A simulated builder from a function of its `trace` file. It changes a file
/// before the function, and it gives a good result after it.
struct Does<F>(F);

impl<F: Fn(&Path) + Sync> Worker for Does<F> {
    fn run(&self, job: &Job) -> Result<Outcome> {
        fs::write(job.dir.join("work/file"), "changed")?;
        let trace = job.dir.join(format!("{}.1.trace.jsonl", job.step));
        fs::write(&trace, "")?;
        (self.0)(&trace);
        let summary = SAID.to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

/// Runs one builder step of `task`. The builder does `work`. It gives the
/// status of the run and the summary of the step in the log.
fn in_try(task: &str, work: impl Fn(&Path) + Sync) -> (Status, String) {
    let top = common::temp_folder("late-mark");
    let sheet = "start: w\nsteps:\n  w: {role: builder}\n";
    let graph: Graph = yaml_serde::from_str(sheet).unwrap();
    let dir = top.join(".codeumbrella/runs/run-1796000000-0001");
    let mut run = Run::start(dir.clone(), task, &graph).unwrap();
    let copy = dir.join("work");
    fs::write(copy.join("file"), "x").unwrap();
    let git = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&copy)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status();
    assert!(git.expect("start git").success(), "git init");
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    run.go(&graph, &roles, &Does(work)).unwrap();
    let log = fs::read_to_string(dir.join("log.jsonl")).expect("a log");
    let last = log.lines().next_back().expect("a line in the log");
    let last: Value = serde_json::from_str(last).unwrap();
    let summary = last["summary"].as_str().unwrap_or_default();
    (run.state.status, summary.to_owned())
}

/// Gives a tool use to the hook before the tool starts. It gives the answer of
/// the hook, or `None` with no answer.
fn ask(trace: &Path, tool: &str, given: &Value) -> Option<Value> {
    let input = json!({
        "hook_event_name": "PreToolUse",
        "tool_name": tool,
        "tool_input": given,
    });
    let mut child = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .arg("hook")
        .env("CODEUMBRELLA_TRACE", trace)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("start the hook");
    let mut pipe = child.stdin.take().expect("the input of the hook");
    let input = input.to_string();
    pipe.write_all(input.as_bytes()).expect("write the input");
    drop(pipe);
    let output = common::finish(child);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    let text = text.trim();
    (!text.is_empty()).then(|| serde_json::from_str(text).expect("JSON"))
}

/// Gives a shell command to the hook, as [`ask`] does.
fn shell(trace: &Path, command: &str) -> Option<Value> {
    ask(trace, "Bash", &json!({ "command": command }))
}

/// The full answer of the hook that refuses a command.
fn denial() -> Value {
    json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "deny",
            "permissionDecisionReason": TEXT,
        }
    })
}

/// Adds a shell command and its result `said` to the file `trace`.
fn add(trace: &Path, id: &str, command: &str, said: &str, bad: bool) {
    let call = json!({
        "type": "tool_use",
        "id": id,
        "name": "Bash",
        "input": { "command": command },
    });
    let back = json!({
        "type": "tool_result",
        "tool_use_id": id,
        "content": said,
        "is_error": bad,
    });
    let lines = [
        json!({ "type": "assistant", "message": { "content": [call] } }),
        json!({ "type": "user", "message": { "content": [back] } }),
    ];
    let mut all = fs::read_to_string(trace).unwrap();
    for line in lines {
        all.push_str(&line.to_string());
        all.push('\n');
    }
    fs::write(trace, all).unwrap();
}

#[test]
fn text_before_the_mark_gives_a_refusal_before_the_command_runs() {
    in_try(TASK, |trace| {
        for command in LATE {
            let answer = shell(trace, command);
            assert_eq!(answer, Some(denial()), "{command:?}");
        }
    });
}

#[test]
fn a_correct_mark_no_mark_or_a_mark_that_is_data_gives_no_refusal() {
    in_try(TASK, |trace| {
        for command in ACCEPTED {
            let answer = shell(trace, command);
            assert_eq!(answer, None, "{command:?}");
        }
    });
}

#[test]
fn only_a_shell_command_gets_the_refusal() {
    let patch = json!({ "command": PREFIXED });
    let file = json!({ "file_path": "/x", "content": PREFIXED });
    in_try(TASK, |trace| {
        assert_eq!(ask(trace, "apply_patch", &patch), None);
        assert_eq!(ask(trace, "Write", &file), None);
    });
}

#[test]
fn a_task_with_no_test_command_gets_no_refusal() {
    in_try("Fix the parser.", |trace| {
        assert_eq!(shell(trace, PREFIXED), None);
    });
}

#[test]
fn the_refusals_of_commands_do_not_use_the_refusals_of_results() {
    let said = json!({ "ok": true, "summary": SAID });
    in_try(TASK, |trace| {
        for n in 0..5 {
            assert_eq!(shell(trace, PREFIXED), Some(denial()), "{n}");
        }
        let mut refused = Vec::new();
        for _ in 0..4 {
            let answer = ask(trace, "StructuredOutput", &said);
            refused.push(answer.is_some());
        }
        assert_eq!(refused, [true, true, true, false]);
    });
}

#[test]
fn a_command_with_text_before_the_mark_does_not_count() {
    // The hook refused the first command. The second one ran with no hook.
    for (said, bad) in [(TEXT, true), ("Exit code 0", false)] {
        let (status, summary) = in_try(TASK, |trace| {
            add(trace, "toolu_1", PREFIXED, said, bad);
        });
        assert_eq!(status, Status::Stopped, "{summary}");
        assert!(summary.starts_with("No test run:"), "{summary}");
    }
}

#[test]
fn a_correct_command_after_a_refusal_counts() {
    let (status, summary) = in_try(TASK, |trace| {
        add(trace, "toolu_1", PREFIXED, TEXT, true);
        add(trace, "toolu_2", GOOD, "Exit code 0", false);
    });
    assert_eq!(status, Status::Done, "{summary}");
    assert_eq!(summary, SAID);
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
        .output()
        .expect("start codeumbrella");
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// Does a run with one builder step in a new project. It gives the text of
/// the file `name`, which the simulated tool wrote.
fn kept_by_tool(tool: &str, name: &str) -> String {
    let dir = common::temp_folder("late-mark-tool");
    let bin = dir.join("bin");
    for name in ["bin", "home"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&bin);
    common::simulated_ps(&bin);
    common::put_tool(&bin, tool, TOOL);
    cu(&dir, &["init"]);
    let sheet = SHEET.replace("TOOL", tool);
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let said = cu(&dir, &["--min-free-gb", "0", "run", "t"]);
    assert!(said.contains("Status:   Done"), "{tool}: {said}");
    fs::read_to_string(bin.join(name)).expect("the hook settings")
}

/// True if a hook group of Claude runs the hook command for the tool `tool`.
fn covers(group: &Value, tool: &str) -> bool {
    let matcher = group["matcher"].as_str().unwrap_or_default();
    let all = ["", "*"].contains(&matcher);
    let command = group["hooks"][0]["command"].as_str();
    let ours = command.is_some_and(|c| c.contains("CODEUMBRELLA_BIN"));
    ours && (all || matcher.split('|').any(|name| name == tool))
}

#[test]
fn claude_starts_the_hook_before_a_shell_command_and_before_a_result() {
    let text = kept_by_tool("claude", "settings");
    let settings: Value = serde_json::from_str(&text).expect("JSON");
    let groups = settings["hooks"]["PreToolUse"].as_array();
    let groups = groups.expect("a list of groups");
    for tool in ["Bash", "StructuredOutput"] {
        let count = groups.iter().filter(|g| covers(g, tool)).count();
        assert_eq!(count, 1, "{tool}: {groups:?}");
    }
}

#[test]
fn codex_starts_the_hook_before_a_tool() {
    let text = kept_by_tool("codex", "hooks");
    for event in ["PreToolUse", "PostToolUse", "Stop"] {
        let start = format!("hooks.{event}=");
        let count = text.lines().filter(|l| l.starts_with(&start)).count();
        assert_eq!(count, 1, "{event}: {text}");
    }
}
