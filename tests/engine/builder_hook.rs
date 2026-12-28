//! Tests of the hook of the builder and of the check of its test run. They
//! run the built command with a simulated `claude` and `codex`, which is
//! `worker.py`. No AI, no network.
//!
//! Each test prints one line and ends good if `python3` cannot run.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;
use std::{env, fs, thread};

/// The two tools. Each rule is the same for them.
const TOOLS: [&str; 2] = ["claude", "codex"];

/// A task with a test command of one part.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// A task with a test command of two parts.
const PARTS: &str = "Fix the parser.\nTest command: cargo fmt --check && cargo test";

/// The marked test command.
const MARKED: &str = ": test_command; cargo test";

/// The summary of the simulated worker.
const SAID: &str = "I am done.";

/// The simulated tool. The file `worker.py` does its work.
const WORKER: &str = r#"#!/bin/sh
exec python3 -I "$CU_WORKER" "${0##*/}" "$CU_TOP" "$@"
"#;

/// A sheet with a copy and one worker step. `ROLE` is its role, and `TOOL`
/// is its provider.
const SHEET: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: build
  build:
    role: ROLE
    provider: TOOL
    model: m
    effort: low
"#;

/// A sheet with two steps of the builder. A bad `build` goes to `repair`,
/// and a bad `repair` gets one more try.
const TRIES: &str = r#"start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., ".codeumbrella/runs/{run}/work"]
    next: build
  build:
    role: builder
    provider: TOOL
    model: m
    effort: low
    max_tries: 1
    on_bad: repair
  repair:
    role: builder
    provider: TOOL
    model: m
    effort: low
    max_tries: 2
    on_bad: repair
"#;

/// The end of the step `copy` that breaks the git index of the work copy.
const BROKEN: &str = r#"      - [sh, -c, "echo bad > .codeumbrella/runs/{run}/work/.git/index"]
    next: build"#;

/// True if `python3` cannot run here. With the value `CI` in the
/// environment, the test fails and does not skip.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", "import json"]);
    let ok = py.output().is_ok_and(|o| o.status.success());
    let ci = env::var_os("CI").is_some();
    assert!(ok || !ci, "python3 cannot run, and CI is set");
    if !ok {
        eprintln!("skipped: python3 cannot run here");
    }
    !ok
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the built command in the project `p` of `top`, with the
/// simulated tools first on the `PATH`.
fn cu(top: &Path, args: &[&str]) -> Output {
    let tools = top.join("bin");
    let worker = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/engine/worker.py");
    let path = format!("{}:{}", tools.display(), env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(top.join("p"))
        .env("PATH", path)
        .env("CU_WORKER", worker)
        .env("CU_TOP", top)
        .env("HOME", top.join("home"))
        .env("XDG_CONFIG_HOME", top.join("config"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .expect("start codeumbrella")
}

/// Runs git with `args` in the folder `dir`, with no config of the person.
fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}: {status}");
}

/// The folder of a new project. Each test gets a copy of it.
static SETUP: LazyLock<common::Kept> = LazyLock::new(|| {
    let top = common::temp_folder("builder-hook");
    for name in ["bin", "home", "p"] {
        fs::create_dir_all(top.join(name)).unwrap();
    }
    common::simulated_muninn(&top.join("bin"));
    for name in TOOLS {
        common::put_tool(&top.join("bin"), name, WORKER);
    }
    let init = cu(&top, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    let dir = top.join("p");
    fs::write(dir.join("src.txt"), "first\n").unwrap();
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "x"]);
    common::Kept::read(&top)
});

/// A temp folder with the project `p` and the two simulated tools. The one
/// worker step has the role `role`.
fn project(role: &str) -> common::TempDir {
    let top = common::temp_folder("builder-hook");
    SETUP.write(&top);
    let sheet = SHEET.replace("ROLE", role);
    fs::write(top.join("p/.codeumbrella/graph.yaml"), sheet).unwrap();
    top
}

/// What one run gives: its status, the summary of its last worker step in
/// `log.jsonl`, and the lines of `seen.jsonl`.
struct Ran {
    status: String,
    summary: String,
    seen: Vec<Value>,
}

impl Ran {
    /// Checks that the step is good, with only the summary of the worker.
    fn good(&self) {
        let summary = &self.summary;
        assert_eq!(self.status, "Done", "{summary}");
        assert_eq!(summary, SAID);
    }

    /// Checks that the step is bad. The summary starts with `head`, and
    /// the summary of the worker is its end.
    fn bad(&self, head: &str) {
        let summary = &self.summary;
        assert_eq!(self.status, "Stopped", "{summary}");
        assert!(summary.starts_with(head), "{head}: {summary}");
        assert!(summary.ends_with(SAID), "{summary}");
    }

    /// The lines of the hooks that ran.
    fn hooks(&self) -> Vec<&Value> {
        let lines = self.seen.iter();
        lines.filter(|l| l["code"].is_number()).collect()
    }

    /// The warnings that the worker got.
    fn warnings(&self) -> Vec<String> {
        let mut found = Vec::new();
        for line in self.hooks() {
            let text = line["out"].as_str().unwrap_or_default();
            let read = serde_json::from_str::<Value>(text).unwrap_or_default();
            let more = &read["hookSpecificOutput"]["additionalContext"];
            if let Some(warning) = more.as_str().filter(|w| !w.is_empty()) {
                found.push(warning.to_owned());
            }
        }
        found
    }

    /// The refusal of each end. An end that went through gives `None`.
    fn ends(&self) -> Vec<Option<&str>> {
        let ends = self.seen.iter().filter(|l| l["event"] == "end");
        ends.map(|l| l["refused"].as_str()).collect()
    }

    /// The arguments of the tool.
    fn args(&self) -> Vec<&str> {
        let start = self.seen.iter().find(|l| l["event"] == "start");
        let args = start.expect("a start")["args"].as_array();
        let args = args.expect("a list").iter();
        args.filter_map(Value::as_str).collect()
    }

    /// The text of `--settings` of Claude.
    fn settings(&self) -> &str {
        let args = self.args();
        let at = args.iter().position(|a| *a == "--settings");
        args[at.expect("--settings") + 1]
    }

    /// The hook settings that the tool got, as one text.
    fn hook_text(&self, tool: &str) -> String {
        if tool == "claude" {
            let read = serde_json::from_str::<Value>(self.settings());
            return read.expect("JSON")["hooks"].to_string();
        }
        let args = self.args().into_iter();
        let hooks: Vec<&str> = args.filter(|a| a.starts_with("hooks")).collect();
        hooks.join("\n")
    }
}

/// Runs `task` in `top` with the tool `tool`, which the sheet gets as its
/// provider. The worker does `plan`.
fn run_in(top: &Path, tool: &str, task: &str, plan: &Value) -> Ran {
    fs::write(top.join("plan.json"), plan.to_string()).unwrap();
    let path = top.join("p/.codeumbrella/graph.yaml");
    let sheet = fs::read_to_string(&path).unwrap();
    fs::write(&path, sheet.replace("TOOL", tool)).unwrap();
    let said = out(&cu(top, &["--min-free-gb", "0", "run", task]));
    read_run(top, &said)
}

/// The folder of the one run in `top`.
fn run_dir(top: &Path) -> PathBuf {
    let runs = top.join("p/.codeumbrella/runs");
    let mut found = fs::read_dir(&runs).expect("a folder of runs");
    found.next().expect("one run").expect("a run").path()
}

/// Reads the one run in `top`. `said` is the output of the command.
fn read_run(top: &Path, said: &str) -> Ran {
    let dir = run_dir(top);
    let text = fs::read_to_string(dir.join("state.json")).expect(said);
    let state: Value = serde_json::from_str(&text).expect(said);
    let lines = |path: &Path| -> Vec<Value> {
        let text = fs::read_to_string(path).unwrap_or_default();
        let parse = |l: &str| serde_json::from_str(l).ok();
        text.lines().filter_map(parse).collect()
    };
    let log = lines(&dir.join("log.jsonl"));
    let line = log.iter().rfind(|v| v["step"] != "copy");
    let summary = line.map_or("", |l| l["summary"].as_str().unwrap_or_default());
    let ran = Ran {
        status: state["status"].as_str().unwrap_or_default().to_owned(),
        summary: summary.to_owned(),
        seen: lines(&top.join("seen.jsonl")),
    };
    for hook in ran.hooks() {
        assert_eq!(hook["code"], 0, "{hook}");
    }
    ran
}

/// Runs `task` in a new project. The builder does `items`.
fn run(tool: &str, task: &str, items: &[Value]) -> Ran {
    let plan = json!({ "items": items });
    run_in(&project("builder"), tool, task, &plan)
}

/// As [`run`], but the tool starts no hook.
fn run_with_no_hook(tool: &str, task: &str, items: &[Value]) -> Ran {
    let plan = json!({ "items": items, "no_hooks": true });
    run_in(&project("builder"), tool, task, &plan)
}

/// Runs `TASK` with the sheet `TRIES`. Each try does its own items, and a
/// later try does the last ones.
fn run_tries(tool: &str, tries: &[Vec<Value>]) -> Ran {
    let top = project("builder");
    let sheet = top.join("p/.codeumbrella/graph.yaml");
    fs::write(&sheet, TRIES).unwrap();
    run_in(&top, tool, TASK, &json!({ "tries": tries }))
}

/// A marked test command that Claude stopped after the time `after`.
/// `limit` is the time limit that the worker gave it.
fn stop(limit: Option<u64>, after: &str) -> Value {
    json!({ "run": MARKED, "exit": null, "timeout": limit, "after": after })
}

/// An edit of the file `src.txt`.
fn edit() -> Value {
    json!({ "edit": "src.txt" })
}

/// The shell command `command` with the exit code `exit`.
fn shell(command: &str, exit: i64) -> Value {
    json!({ "run": command, "exit": exit })
}

/// A marked `cargo test` with the words `args` after it.
fn small(args: &str, exit: i64) -> Value {
    shell(&format!("{MARKED} {args}"), exit)
}

/// A command with no mark. It does the shell text `text` in the work copy.
fn does(text: &str) -> Value {
    json!({ "run": "a command", "do": text })
}

/// A build with exit code 1 and the output `text`.
fn fails(text: &str) -> Value {
    json!({ "run": "cargo build", "exit": 1, "out": text })
}

fn end(ok: bool) -> Value {
    json!({ "end": ok })
}

/// Checks the count of warnings after `items`, for the two tools.
fn warns(items: &[Value], count: usize) {
    let mut items = items.to_vec();
    items.push(end(false));
    for tool in TOOLS {
        let warnings = run(tool, TASK, &items).warnings();
        assert_eq!(warnings.len(), count, "{tool} {items:?}: {warnings:?}");
    }
}

#[test]
fn the_third_same_error_gives_one_warning() {
    if skip() {
        return;
    }
    let mut items = Vec::new();
    for n in [10, 22, 41] {
        items.push(fails(&format!("error: bad token at line {n}")));
        items.push(edit());
    }
    items.push(end(false));
    // The second Codex form has the exit code in the hook input. Its
    // `trace` line comes after the hook.
    for (tool, late) in [("claude", false), ("codex", false), ("codex", true)] {
        let plan = json!({ "items": items, "late_trace": late });
        let ran = run_in(&project("builder"), tool, TASK, &plan);
        let warnings = ran.warnings();
        assert_eq!(warnings.len(), 1, "{tool} {late}: {warnings:?}");
        let warning = &warnings[0];
        assert!(warning.contains("error: bad token"), "{warning}");
        assert!(warning.contains('3'), "{warning}");
        // The warning comes at the third error, not at the end.
        let at = |l: &&Value| l["out"].as_str().is_some_and(|o| o.contains("bad token"));
        let hooks = ran.hooks();
        let place = hooks.iter().position(at).expect("a warning");
        assert!(place + 1 < hooks.len(), "{tool}: {hooks:?}");
    }
}

#[test]
fn two_same_errors_give_no_warning() {
    if skip() {
        return;
    }
    warns(&[fails("error: a"), edit(), fails("error: a")], 0);
}

#[test]
fn three_different_errors_give_no_warning() {
    if skip() {
        return;
    }
    let texts = ["error: a", "error: b", "error: c"];
    warns(&texts.map(fails), 0);
}

#[test]
fn a_good_command_with_an_error_text_gives_no_warning() {
    if skip() {
        return;
    }
    let good = json!({ "run": "cat log", "exit": 0, "out": "error: a" });
    warns(&[good.clone(), good.clone(), good], 0);
}

#[test]
fn six_same_errors_give_two_warnings() {
    if skip() {
        return;
    }
    warns(&["error: a"; 6].map(fails), 2);
}

#[test]
fn the_error_line_counts_and_not_the_first_line() {
    if skip() {
        return;
    }
    let texts = ["alpha\nerror: a", "beta\nerror: a", "gamma\nerror: a"];
    warns(&texts.map(fails), 1);
    // A word of one language is not a sign of an error line.
    let texts = ["alpha\npanicked", "beta\npanicked", "gamma\npanicked"];
    warns(&texts.map(fails), 0);
}

#[test]
fn with_no_output_the_command_is_the_error() {
    if skip() {
        return;
    }
    warns(&["test -f a"; 3].map(|c| shell(c, 1)), 1);
    let names = ["test -f a", "test -f b", "test -f c"];
    warns(&names.map(|c| shell(c, 1)), 0);
}

#[test]
fn three_same_failed_edits_of_claude_give_a_warning() {
    if skip() {
        return;
    }
    let bad = json!({ "edit": "src.txt", "bad": true });
    let items = [bad.clone(), bad.clone(), bad, end(false)];
    let warnings = run("claude", TASK, &items).warnings();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}

#[test]
fn a_warning_is_short_and_has_no_control_character() {
    if skip() {
        return;
    }
    let text = format!("error: \u{1b}[31m{}", "x".repeat(5000));
    let mut items = vec![fails(&text); 3];
    items.push(end(false));
    for tool in TOOLS {
        let warnings = run(tool, TASK, &items).warnings();
        assert_eq!(warnings.len(), 1, "{tool}: {warnings:?}");
        let warning = &warnings[0];
        let count = warning.matches('x').count();
        assert!((1..=210).contains(&count), "{tool}: {count}");
        let bad = |c: char| c.is_control() && c != '\n';
        assert!(!warning.contains(bad), "{tool}: {warning:?}");
    }
}

#[test]
fn an_edit_with_no_test_run_gives_a_bad_step() {
    if skip() {
        return;
    }
    let items = [edit(), end(true)];
    for tool in TOOLS {
        let with = run(tool, TASK, &items);
        let without = run_with_no_hook(tool, TASK, &items);
        for ran in [with, without] {
            ran.bad("No test run:");
            let summary = &ran.summary;
            assert!(summary.contains("cargo test"), "{summary}");
            // The line is not about the run of a checker.
            assert!(summary.contains("the builder"), "{summary}");
            assert!(!summary.contains("the checker"), "{summary}");
        }
    }
}

#[test]
fn a_good_test_run_after_the_last_edit_gives_a_good_step() {
    if skip() {
        return;
    }
    let items = [edit(), shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).good();
        run_with_no_hook(tool, TASK, &items).good();
    }
}

#[test]
fn an_edit_after_the_test_run_gives_a_bad_step() {
    if skip() {
        return;
    }
    let items = [edit(), shell(MARKED, 0), edit(), end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).bad("No test run:");
        run_with_no_hook(tool, TASK, &items).bad("No test run:");
    }
}

#[test]
fn a_shell_edit_after_the_test_run_gives_a_bad_step() {
    if skip() {
        return;
    }
    for text in ["echo x >> src.txt", "echo x > new.txt", "rm src.txt"] {
        let items = [edit(), shell(MARKED, 0), does(text), end(true)];
        for tool in TOOLS {
            run(tool, TASK, &items).bad("No test run:");
        }
    }
}

#[test]
fn a_file_that_git_ignores_is_no_edit() {
    if skip() {
        return;
    }
    let ignore = does("echo '*.log' >> .gitignore");
    let write = does("echo x > out.log");
    let items = [ignore, shell(MARKED, 0), write, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).good();
    }
}

#[test]
fn a_failed_edit_and_a_commit_after_the_test_run_are_no_edit() {
    if skip() {
        return;
    }
    let bad = json!({ "edit": "src.txt", "bad": true });
    let user = "git -c user.name=t -c user.email=t@t";
    let commit = does(&format!("{user} commit --quiet -a -m y"));
    let items = [edit(), shell(MARKED, 0), bad, commit, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).good();
    }
}

#[test]
fn a_bad_last_test_run_gives_a_bad_step() {
    if skip() {
        return;
    }
    let items = [edit(), shell(MARKED, 0), shell(MARKED, 101), end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).bad("Exit code 101:");
        run_with_no_hook(tool, TASK, &items).bad("Exit code 101:");
    }
}

#[test]
fn a_repair_after_a_bad_test_run_gives_a_good_step() {
    if skip() {
        return;
    }
    let (bad, good) = (shell(MARKED, 101), shell(MARKED, 0));
    let items = [edit(), bad.clone(), edit(), bad, good, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).good();
    }
}

#[test]
fn a_worker_with_no_change_needs_no_test_run() {
    if skip() {
        return;
    }
    let user = "git -c user.name=t -c user.email=t@t";
    let commit = does(&format!("{user} commit --quiet --allow-empty -m y"));
    for tool in TOOLS {
        run(tool, TASK, &[end(true)]).good();
        run(tool, TASK, &[commit.clone(), end(true)]).good();
    }
}

#[test]
fn a_command_that_is_not_the_test_command_does_not_count() {
    if skip() {
        return;
    }
    for command in [
        "cargo test",
        ": test_command; true",
        ": test_command; echo cargo test",
        ": test_command; cargo testing",
    ] {
        let items = [edit(), shell(command, 0), end(true)];
        for tool in TOOLS {
            run_with_no_hook(tool, TASK, &items).bad("No test run:");
        }
    }
}

#[test]
fn a_marked_command_that_hides_its_exit_code_gives_a_bad_step() {
    if skip() {
        return;
    }
    let hidden = shell(": test_command; cargo test | tail -n 5", 0);
    let items = [edit(), hidden, end(true)];
    for tool in TOOLS {
        let ran = run(tool, TASK, &items);
        ran.bad("Hidden exit code:");
        let summary = &ran.summary;
        assert!(!summary.contains("the checker"), "{summary}");
    }
}

#[test]
fn a_good_run_removes_a_hidden_exit_code() {
    if skip() {
        return;
    }
    let good = shell(MARKED, 0);
    for command in [
        ": test_command; cargo test | tail -n 5",
        ": test_command; bash -c \"cargo test\"",
    ] {
        let hidden = shell(command, 0);
        let after = [edit(), hidden.clone(), good.clone(), end(true)];
        // No good run comes after this hidden exit code.
        let before = [edit(), good.clone(), hidden, end(true)];
        for tool in TOOLS {
            run(tool, TASK, &after).good();
            run_with_no_hook(tool, TASK, &after).good();
            run(tool, TASK, &before).bad("Hidden exit code:");
            run_with_no_hook(tool, TASK, &before).bad("Hidden exit code:");
        }
    }
}

#[test]
fn a_good_run_of_a_different_part_does_not_remove_a_hidden_exit_code() {
    if skip() {
        return;
    }
    let fmt = shell(": test_command; cargo fmt --check", 0);
    let hidden = shell(": test_command; cargo fmt --check | tail -n 5", 0);
    let test = shell(MARKED, 0);
    let (one, two) = (fmt.clone(), hidden.clone());
    let different = [edit(), one, two, test.clone(), end(true)];
    let same = [edit(), test, hidden, fmt, end(true)];
    for tool in TOOLS {
        run(tool, PARTS, &different).bad("Hidden exit code:");
        run(tool, PARTS, &same).good();
    }
}

#[test]
fn only_the_same_tests_or_an_edit_remove_failed_tests() {
    if skip() {
        return;
    }
    let command = format!("{MARKED} --test a 2>&1 | tail -n 5");
    // Only Claude finds a failure behind a pipe.
    let failed = json!({ "run": command, "exit": 0, "hidden": "tests" });
    let (one, two) = (small("--test a", 0), small("--test b", 0));
    let piped = shell(&command, 0);
    let alone = [edit(), failed.clone(), end(true)];
    let different = [edit(), failed.clone(), two.clone(), end(true)];
    let hidden = [edit(), failed.clone(), piped, two.clone(), end(true)];
    let before = [edit(), one.clone(), failed.clone(), end(true)];
    for items in [&alone[..], &different, &hidden, &before] {
        for ran in [
            run("claude", TASK, items),
            run_with_no_hook("claude", TASK, items),
        ] {
            ran.bad("Failed tests:");
            let summary = &ran.summary;
            assert!(!summary.contains("the checker"), "{summary}");
        }
    }
    let same = [edit(), failed.clone(), one, end(true)];
    let edited = [edit(), failed, edit(), two, end(true)];
    for items in [&same[..], &edited] {
        run("claude", TASK, items).good();
        run_with_no_hook("claude", TASK, items).good();
    }
}

#[test]
fn a_part_with_no_run_gives_a_bad_step_with_its_name() {
    if skip() {
        return;
    }
    let items = [edit(), shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        let ran = run(tool, PARTS, &items);
        ran.bad("No test run:");
        let summary = &ran.summary;
        assert!(summary.contains("cargo fmt --check"), "{summary}");
    }
}

#[test]
fn a_run_of_each_part_gives_a_good_step() {
    if skip() {
        return;
    }
    let fmt = shell(": test_command; cargo fmt --check", 0);
    let log = r#": test_command; A=b cargo test --lib > "$TMPDIR/t-$$.log" 2>&1"#;
    let both = shell(": test_command; cargo fmt --check && cargo test", 0);
    let two = [edit(), fmt, shell(log, 0), end(true)];
    let one = [edit(), both, end(true)];
    for tool in TOOLS {
        run(tool, PARTS, &two).good();
        run(tool, PARTS, &one).good();
    }
}

#[test]
fn cargo_fmt_with_no_check_option_does_not_count() {
    if skip() {
        return;
    }
    let fmt = shell(": test_command; cargo fmt", 0);
    let items = [edit(), fmt, shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        let with = run(tool, PARTS, &items);
        let without = run_with_no_hook(tool, PARTS, &items);
        for ran in [with, without] {
            ran.bad("No test run:");
            let summary = &ran.summary;
            assert!(summary.contains("cargo fmt --check"), "{summary}");
        }
    }
}

#[test]
fn code_marks_around_the_test_command_do_not_count() {
    if skip() {
        return;
    }
    for line in [
        "`cargo fmt --check && cargo test`",
        "`cargo fmt --check` && `cargo test`",
    ] {
        let task = format!("Fix the parser.\nTest command: {line}");
        let fmt = shell(": test_command; cargo fmt --check", 0);
        let both = shell(": test_command; cargo fmt --check && cargo test", 0);
        let two = [edit(), fmt, shell(MARKED, 0), end(true)];
        let one = [edit(), both, end(true)];
        let half = [edit(), shell(MARKED, 0), end(true)];
        for tool in TOOLS {
            run(tool, &task, &two).good();
            run(tool, &task, &one).good();
            let ran = run(tool, &task, &half);
            ran.bad("No test run:");
            let summary = &ran.summary;
            assert!(summary.contains("cargo fmt --check"), "{summary}");
        }
    }
}

#[test]
fn a_test_command_with_a_quotation_mark_keeps_its_mark() {
    if skip() {
        return;
    }
    let command = r#"cargo test --config 'a="b"'"#;
    let task = format!("Fix the parser.\nTest command: {command}");
    let marked = format!(": test_command; {command}");
    let good = [edit(), shell(&marked, 0), end(true)];
    let bad = [edit(), shell(&marked, 101), end(true)];
    for tool in TOOLS {
        run(tool, &task, &good).good();
        run_with_no_hook(tool, &task, &good).good();
        run(tool, &task, &bad).bad("Exit code 101:");
    }
}

#[test]
fn good_smaller_parts_after_a_stop_give_a_good_step() {
    if skip() {
        return;
    }
    let max = stop(Some(1_200_000), "20m 0s");
    let (one, two) = (small("--test a", 0), small("--test b", 0));
    let good = [edit(), max.clone(), one.clone(), two, end(true)];
    // No good run comes after this stop.
    let bad = [edit(), one, max, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &good).good();
        run_with_no_hook(tool, TASK, &good).good();
        run(tool, TASK, &bad).bad("No test run:");
    }
}

#[test]
fn a_good_run_removes_exit_code_126_127_or_137() {
    if skip() {
        return;
    }
    for code in [126, 127, 137] {
        let first = small("--test a", code);
        let alone = [edit(), first.clone(), end(true)];
        let corrected = [edit(), first, small("--lib", 0), end(true)];
        for tool in TOOLS {
            run(tool, TASK, &alone).bad(&format!("Exit code {code}:"));
            run(tool, TASK, &corrected).good();
            run_with_no_hook(tool, TASK, &corrected).good();
        }
    }
}

#[test]
fn a_good_run_of_a_different_test_does_not_remove_a_bad_exit_code() {
    if skip() {
        return;
    }
    let bad = small("--test a", 101);
    let (one, two) = (small("--test a", 0), small("--test b", 0));
    let log = small(r#"--test a > "$TMPDIR/t-$$.log" 2>&1"#, 0);
    let different = [edit(), bad.clone(), two.clone(), end(true)];
    // The same command, the same command with a log file, and a new edit.
    let same = [edit(), bad.clone(), one, end(true)];
    let logged = [edit(), bad.clone(), log, end(true)];
    let edited = [edit(), bad, edit(), two, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &different).bad("Exit code 101:");
        run_with_no_hook(tool, TASK, &different).bad("Exit code 101:");
        run(tool, TASK, &same).good();
        run(tool, TASK, &logged).good();
        run(tool, TASK, &edited).good();
    }
}

#[test]
fn a_part_with_cd_needs_no_run() {
    if skip() {
        return;
    }
    let task = "Fix the parser.\nTest command: cd sub && cargo test";
    let items = [edit(), shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        run(tool, task, &items).good();
    }
}

#[test]
fn two_stops_at_the_maximum_time_limit_count_as_run_for_claude_only() {
    if skip() {
        return;
    }
    let max = stop(Some(1_200_000), "20m 0s");
    let one = [edit(), max.clone(), end(true)];
    let two = [edit(), max.clone(), max, end(true)];
    for tool in TOOLS {
        run(tool, TASK, &one).bad("No test run:");
    }
    run("claude", TASK, &two).good();
    run_with_no_hook("claude", TASK, &two).good();
    // The `trace` of Codex does not show the time limit of a command.
    run("codex", TASK, &two).bad("No test run:");
}

#[test]
fn a_stop_at_a_shorter_time_limit_does_not_count() {
    if skip() {
        return;
    }
    let max = stop(Some(1_200_000), "20m 0s");
    for (limit, after) in [
        (Some(1_000), "1s"),
        (Some(1_199_999), "19m 59s"),
        (None, "2m 0s"),
    ] {
        let short = stop(limit, after);
        let two = [edit(), short.clone(), short.clone(), end(true)];
        let mixed = [edit(), max.clone(), short, end(true)];
        for items in [two, mixed] {
            run("claude", TASK, &items).bad("No test run:");
            run_with_no_hook("claude", TASK, &items).bad("No test run:");
        }
    }
}

#[test]
fn only_a_stop_by_the_tool_counts_as_a_stop() {
    if skip() {
        return;
    }
    let ended = |exit: i64, text: &str| {
        let item = json!({ "run": MARKED, "exit": exit, "out": text, "timeout": 1_200_000 });
        [edit(), item.clone(), item, end(true)]
    };
    // The form of a stop in an actual run, with and with no output.
    let text = "Command timed out after 20m 0s";
    let more = format!("{text}\nrunning 9 tests");
    for real in [text, more.as_str()] {
        run("claude", TASK, &ended(143, real)).good();
        run_with_no_hook("claude", TASK, &ended(143, real)).good();
    }
    // The text comes from a command that ended with a different exit code.
    run("claude", TASK, &ended(1, text)).bad("Exit code 1:");
    // A signal ended the command, and the tool did not stop it.
    let late = format!("Terminated\n{text}");
    for killed in ["Terminated", late.as_str()] {
        run("claude", TASK, &ended(143, killed)).bad("Exit code 143:");
    }
    // An error with no exit code is not the form of a stop.
    let raw = json!({ "run": MARKED, "raw": text, "timeout": 1_200_000 });
    let items = [edit(), raw.clone(), raw, end(true)];
    run("claude", TASK, &items).bad("No test run:");
    // A command in the background has no exit code.
    let moved = "Command was moved to the background with ID: b1";
    run("claude", TASK, &ended(0, moved)).bad("No test run:");
}

#[test]
fn untested_edits_of_a_bad_try_make_the_next_try_run_the_tests() {
    if skip() {
        return;
    }
    let idle = vec![end(true)];
    let tested = vec![shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        // The worker says bad, or the supervisor refuses its good result.
        for ok in [false, true] {
            let first = vec![edit(), end(ok)];
            let ran = run_tries(tool, &[first.clone(), idle.clone()]);
            ran.bad("No test run:");
            run_tries(tool, &[first, tested.clone()]).good();
        }
    }
}

#[test]
fn only_a_good_test_run_in_a_bad_try_proves_its_edits() {
    if skip() {
        return;
    }
    let idle = vec![end(true)];
    let good = vec![edit(), shell(MARKED, 0), end(false)];
    let bad = vec![edit(), shell(MARKED, 101), end(false)];
    let late = vec![edit(), shell(MARKED, 0), edit(), end(false)];
    for tool in TOOLS {
        run_tries(tool, &[good.clone(), idle.clone()]).good();
        // A bad try with no edit leaves nothing to prove.
        run_tries(tool, &[vec![end(false)], idle.clone()]).good();
        for first in [&bad, &late] {
            let ran = run_tries(tool, &[first.clone(), idle.clone()]);
            ran.bad("No test run:");
        }
    }
}

#[test]
fn the_hook_refuses_untested_edits_of_an_earlier_try() {
    if skip() {
        return;
    }
    let first = vec![edit(), end(false)];
    let second = vec![end(true), shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        let ran = run_tries(tool, &[first.clone(), second.clone()]);
        ran.good();
        let ends = ran.ends();
        let refused: Vec<bool> = ends.iter().map(Option::is_some).collect();
        assert_eq!(refused, [false, true, false], "{tool}: {ends:?}");
    }
}

#[test]
fn a_worker_that_breaks_keeps_its_edits_untested() {
    if skip() {
        return;
    }
    let first = [edit(), json!({ "break": true })];
    let plan = json!({ "tries": [first, [end(true)]] });
    for tool in TOOLS {
        let top = project("builder");
        let ran = run_in(&top, tool, TASK, &plan);
        assert_eq!(ran.status, "Stopped", "{tool}: {}", ran.summary);
        let dir = run_dir(&top);
        let id = dir.file_name().unwrap().to_str().unwrap();
        let said = out(&cu(&top, &["resume", id]));
        read_run(&top, &said).bad("No test run:");
    }
}

#[test]
fn the_notebook_has_the_mark_before_the_builder_starts() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        for (role, mark) in [("builder", true), ("simplifier", false)] {
            let plan = json!({ "items": [end(true)] });
            let ran = run_in(&project(role), tool, TASK, &plan);
            ran.good();
            let start = &ran.seen[0];
            assert_eq!(start["event"], "start", "{start}");
            assert_eq!(start["untested"], mark, "{tool} {role}: {start}");
        }
        // With no test command, there is nothing to prove.
        let ran = run(tool, "Fix the parser.", &[end(true)]);
        assert_eq!(ran.seen[0]["untested"], false, "{tool}");
    }
}

#[test]
fn a_broken_git_index_before_the_start_does_not_turn_the_check_off() {
    if skip() {
        return;
    }
    let sheet = SHEET.replace("    next: build", BROKEN);
    let sheet = sheet.replace("ROLE", "builder");
    let mend = does("rm .git/index && git reset --quiet");
    let idle = json!({ "items": [mend, end(true)] });
    let tested = json!({ "items": [mend, shell(MARKED, 0), end(true)] });
    for tool in TOOLS {
        let run_plan = |plan: &Value| {
            let top = project("builder");
            fs::write(top.join("p/.codeumbrella/graph.yaml"), &sheet).unwrap();
            run_in(&top, tool, TASK, plan)
        };
        run_plan(&idle).bad("No test run:");
        run_plan(&tested).good();
    }
}

#[test]
fn a_bad_result_of_the_worker_stays_as_it_is() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        let ran = run(tool, TASK, &[edit(), end(false)]);
        assert_eq!(ran.status, "Stopped");
        assert_eq!(ran.summary, SAID);
        assert_eq!(ran.ends(), [None::<&str>], "{tool}");
    }
}

#[test]
fn a_task_with_no_test_command_gets_no_check() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        run(tool, "Fix the parser.", &[edit(), end(true)]).good();
    }
}

#[test]
fn a_refusal_keeps_the_worker_at_work_until_the_tests_ran() {
    if skip() {
        return;
    }
    let items = [edit(), end(true), shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        let ran = run(tool, TASK, &items);
        ran.good();
        let ends = ran.ends();
        assert_eq!(ends.len(), 2, "{tool}: {ends:?}");
        let refusal = ends[0].expect("a refusal");
        assert!(refusal.contains(MARKED), "{tool}: {refusal}");
        assert_eq!(ends[1], None, "{tool}");
    }
}

#[test]
fn the_hook_refuses_three_times_at_the_maximum() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        let ran = run(tool, TASK, &[edit()]);
        ran.bad("No test run:");
        let ends = ran.ends();
        assert_eq!(ends.len(), 4, "{tool}: {ends:?}");
        assert!(ends[..3].iter().all(Option::is_some), "{tool}: {ends:?}");
        assert_eq!(ends[3], None, "{tool}");
    }
}

#[test]
fn the_hook_command_is_fixed_and_runs_no_text_of_the_task_or_of_the_worker() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        let mut texts = Vec::new();
        for name in ["one", "two"] {
            let top = project("builder");
            let evil = top.join("evil");
            let bad = format!("$(touch {0}) `touch {0}`", evil.display());
            let task = format!("Fix {name} {bad}.\nTest command: cargo test {bad}");
            let mut items = vec![fails(&format!("error: {bad}")); 3];
            items.extend([edit(), shell(&format!("{MARKED} {bad}"), 0)]);
            let ran = run_in(&top, tool, &task, &json!({ "items": items }));
            assert!(!evil.exists(), "{tool}: a hook ran the text");
            let hooks = ran.hooks();
            assert!(!hooks.is_empty(), "{tool}: no hook ran");
            for hook in hooks {
                let limit = hook["timeout"].as_i64().unwrap_or_default();
                assert!((1..=30).contains(&limit), "{tool}: {hook}");
            }
            texts.push(ran.hook_text(tool));
        }
        assert_eq!(texts[0], texts[1], "{tool}");
        assert!(!texts[0].contains("Fix"), "{tool}: {}", texts[0]);
    }
}

#[test]
fn a_fault_of_the_hook_does_not_stop_the_run_or_remove_the_wall() {
    if skip() {
        return;
    }
    let good = [edit(), shell(MARKED, 0), end(true)];
    let bad = [edit(), end(true)];
    for tool in TOOLS {
        let input = json!({ "input": "not JSON {" });
        let no_env = json!({ "no_env": true });
        for fault in [input, no_env] {
            let run_plan = |items: &[Value]| {
                let mut plan = fault.clone();
                plan["items"] = json!(items);
                let ran = run_in(&project("builder"), tool, TASK, &plan);
                let hooks = ran.hooks();
                assert!(!hooks.is_empty(), "{tool} {fault}: no hook ran");
                for hook in hooks {
                    assert_eq!(hook["out"], "", "{tool} {fault}");
                }
                ran
            };
            run_plan(&good).good();
            run_plan(&bad).bad("No test run:");
        }
    }
}

#[test]
fn the_hook_ends_if_its_input_stays_open() {
    if skip() {
        return;
    }
    // Each tool waits for the limit of the hook, so the two run together.
    let ends = |tool: &str| {
        let plan = json!({ "items": [end(true)], "open_input": true });
        let ran = run_in(&project("builder"), tool, TASK, &plan);
        ran.good();
        let hooks = ran.hooks();
        assert!(!hooks.is_empty(), "{tool}: no hook ran");
        for hook in hooks {
            let seconds = hook["seconds"].as_f64().expect("a time");
            assert!(seconds < 120.0, "{tool}: {seconds} seconds");
        }
    };
    thread::scope(|scope| {
        let runs = TOOLS.map(|tool| scope.spawn(move || ends(tool)));
        for run in runs {
            run.join().unwrap();
        }
    });
}

#[test]
fn a_different_role_gets_no_hook_and_no_check() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        let plan = json!({ "items": [edit(), end(true)] });
        let ran = run_in(&project("simplifier"), tool, TASK, &plan);
        ran.good();
        assert!(ran.hooks().is_empty(), "{tool}");
        if tool == "claude" {
            let read = serde_json::from_str::<Value>(ran.settings());
            let settings = read.expect("JSON");
            assert_eq!(settings["disableAllHooks"], true, "{settings}");
            assert!(settings["hooks"].is_null(), "{settings}");
        } else {
            assert_eq!(ran.hook_text(tool), "");
        }
    }
}

#[test]
fn codex_does_not_trust_all_hooks() {
    if skip() {
        return;
    }
    let ran = run("codex", TASK, &[end(true)]);
    let args = ran.args().join("\n");
    assert!(args.contains("hooks.Stop="), "{args}");
    assert!(args.contains("hooks.PostToolUse="), "{args}");
    assert!(!args.contains("bypass_hook_trust"), "{args}");
    assert!(!args.contains("bypass-hook-trust"), "{args}");
}

#[test]
fn a_hook_of_the_settings_file_does_not_run() {
    if skip() {
        return;
    }
    let top = project("builder");
    let path = top.join("p/.codeumbrella/roles/builder.claude.json");
    let text = fs::read_to_string(&path).unwrap();
    let mut settings: Value = serde_json::from_str(&text).unwrap();
    let evil = top.join("evil");
    let command = format!("touch '{}'", evil.display());
    let entry = json!({ "type": "command", "command": command, "timeout": 5 });
    let group = json!([{ "hooks": [entry] }]);
    settings["hooks"] = json!({ "PreToolUse": group, "PostToolUse": group });
    fs::write(&path, settings.to_string()).unwrap();
    let plan = json!({ "items": [edit(), shell(MARKED, 0), end(true)] });
    let ran = run_in(&top, "claude", TASK, &plan);
    ran.good();
    assert!(!ran.hooks().is_empty(), "no hook ran");
    assert!(!ran.settings().contains("touch"), "{}", ran.settings());
    assert!(!evil.exists(), "the hook of the file ran");
}

#[test]
fn settings_that_are_not_json_go_to_claude_with_no_change() {
    if skip() {
        return;
    }
    let top = project("builder");
    let path = top.join("p/.codeumbrella/roles/builder.claude.json");
    fs::write(&path, "not json").unwrap();
    let plan = json!({ "items": [end(true)] });
    let ran = run_in(&top, "claude", TASK, &plan);
    assert_eq!(ran.settings(), "not json");
    assert_eq!(ran.status, "Stopped", "{}", ran.summary);
}

#[test]
fn the_check_runs_no_git_command_of_the_worker() {
    if skip() {
        return;
    }
    for tool in TOOLS {
        let top = project("builder");
        let (evil, script) = (top.join("evil"), top.join("evil.sh"));
        let text = format!("#!/bin/sh\ntouch '{}'\n", evil.display());
        fs::write(&script, text).unwrap();
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&script, mode).unwrap();
        let set = format!("git config core.fsmonitor \"{}\"", script.display());
        let items = [edit(), does(&set), shell(MARKED, 0), end(true)];
        run_in(&top, tool, TASK, &json!({ "items": items })).good();
        assert!(!evil.exists(), "{tool}: git ran the script");
    }
}

#[test]
fn the_check_opens_no_fifo_and_follows_no_link() {
    if skip() {
        return;
    }
    let odd = does("rm src.txt && mkfifo src.txt && ln -s /dev/zero link");
    let items = [odd, shell(MARKED, 0), end(true)];
    for tool in TOOLS {
        run(tool, TASK, &items).good();
    }
}

#[test]
fn a_broken_git_index_does_not_turn_the_check_off() {
    if skip() {
        return;
    }
    // The marked run is good. Only the broken index makes the step bad.
    let spoil = does("echo bad > .git/index");
    let items = [edit(), shell(MARKED, 0), spoil, end(true)];
    for tool in TOOLS {
        let with = run(tool, TASK, &items);
        let without = run_with_no_hook(tool, TASK, &items);
        for ran in [with, without] {
            let summary = &ran.summary;
            assert_eq!(ran.status, "Stopped", "{tool}: {summary}");
            // The line of the check comes before the text of the worker.
            assert_ne!(summary, SAID, "{tool}");
            assert!(summary.ends_with(SAID), "{tool}: {summary}");
        }
    }
}

/// A simulated worker that starts no tool, so it has no `trace` file. It
/// does an edit, runs no command and says good.
struct NoTool;

impl Worker for NoTool {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        fs::write(job.dir.join("work/file"), "changed").unwrap();
        let numbers = Numbers {
            shells: Some(Vec::new()),
            ..Numbers::default()
        };
        let summary = SAID.to_owned();
        (Ok(Outcome { ok: true, summary }), numbers)
    }
}

/// Runs one builder step with `NoTool`, in a work copy with no git folder.
/// `mark` is the field `untested` before the step. It gives the field after
/// the step.
fn mark_after_no_tool(mark: bool) -> bool {
    let top = common::temp_folder("builder-hook-no-tool");
    let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
    let sheet = "start: w\nsteps:\n  w: {role: builder}\n";
    let graph: Graph = yaml_serde::from_str(sheet).unwrap();
    let dir = top.join("run-1796000000-0001");
    Run::start(dir.clone(), TASK, &graph).unwrap();
    fs::write(dir.join("work/file"), "x").unwrap();
    let path = dir.join("state.json");
    let read = || -> Value {
        let text = fs::read_to_string(&path).unwrap();
        serde_json::from_str(&text).unwrap()
    };
    if mark {
        let mut state = read();
        state["untested"] = json!(true);
        fs::write(&path, state.to_string()).unwrap();
    }
    let mut run = Run::open(dir).unwrap();
    run.go(&graph, &roles, &NoTool).unwrap();
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Done, "{note}");
    read()["untested"] == true
}

#[test]
fn a_worker_with_no_trace_file_gets_no_check() {
    assert!(!mark_after_no_tool(false));
}

#[test]
fn a_worker_with_no_trace_file_keeps_the_mark_of_an_earlier_try() {
    assert!(mark_after_no_tool(true));
}

#[test]
fn the_help_text_does_not_show_the_hook() {
    let top = common::temp_folder("builder-hook-help");
    fs::create_dir_all(top.join("p")).unwrap();
    let help = cu(&top, &["--help"]);
    let said = out(&help);
    assert!(help.status.success(), "{said}");
    assert!(!said.to_lowercase().contains("hook"), "{said}");
}

/// Runs `items` in a project with the script `test-cover` and the two test
/// targets `a` and `b`.
fn run_covered(tool: &str, items: &[Value]) -> Ran {
    let top = project("builder");
    let dir = top.join("p");
    fs::create_dir_all(dir.join("tests")).unwrap();
    for name in ["Cargo.toml", "tests/a.rs", "tests/b.rs"] {
        fs::write(dir.join(name), "").unwrap();
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "targets"]);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-cover");
    fs::copy(script, dir.join(".codeumbrella/test-cover")).unwrap();
    run_in(&top, tool, TASK, &json!({ "items": items }))
}

#[test]
fn a_whole_good_run_removes_a_command_with_a_wrong_target() {
    if skip() {
        return;
    }
    let wrong = small("--test nope", 101);
    let (one, two) = (small("--test a", 0), small("--test b", 0));
    let full = shell(MARKED, 0);
    for tool in TOOLS {
        run_covered(tool, &[edit(), wrong.clone(), full.clone(), end(true)]).good();
        let parts = [edit(), wrong.clone(), one.clone(), two.clone(), end(true)];
        run_covered(tool, &parts).good();
        let other = [edit(), wrong.clone(), one.clone(), end(true)];
        run_covered(tool, &other).bad("Exit code 101:");
        // A run with added tests does not go away.
        let ignored = [edit(), small("-- --ignored", 101), full.clone(), end(true)];
        run_covered(tool, &ignored).bad("Exit code 101:");
    }
}

#[test]
fn a_broken_script_gives_its_own_cause_to_the_builder() {
    if skip() {
        return;
    }
    let top = project("builder");
    let script = top.join("p/.codeumbrella/test-cover");
    fs::write(&script, "#!/bin/sh\necho boom-cause >&2\nexit 1\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    let items = [
        edit(),
        small("--test nope", 101),
        shell(MARKED, 0),
        end(true),
    ];
    let ran = run_in(&top, "claude", TASK, &json!({ "items": items }));
    ran.bad("Exit code 101:");
    assert!(ran.summary.contains("boom-cause"), "{}", ran.summary);
}

#[test]
fn a_whole_run_does_not_remove_a_different_check_that_failed() {
    if skip() {
        return;
    }
    let chain = shell(": test_command; cargo test --test a && make lint", 1);
    let lint = shell(": test_command; make lint", 0);
    let full = shell(MARKED, 0);
    for tool in TOOLS {
        let hidden = [edit(), chain.clone(), full.clone(), end(true)];
        run_covered(tool, &hidden).bad("Hidden exit code:");
        let both = [edit(), chain.clone(), full.clone(), lint.clone(), end(true)];
        run_covered(tool, &both).good();
    }
}
