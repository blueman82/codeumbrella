//! Tests of a marked test command that Claude stops at its time limit. Such a
//! stop is no result. The step is good only if good runs together are the
//! full test command, as the script `test-cover` of the project tells. The
//! `trace` lines are samples. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::claude::read_reply;
use codeumbrella::codex::read_shells;
use codeumbrella::engine::{Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::Command;

const ID: &str = "run-1796000000-0002";

/// The task of most tests. Its test command has two parts.
const TASK: &str = "Fix it.\nTest command: cargo fmt --check && cargo test --offline";

/// A checker that needs the full test command.
const FULL: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true, full_tests: true}
";

/// The same checker with only the check of the exit codes.
const CODES_ONLY: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// The summary of the simulated worker.
const SAID: &str = "All tests are good.";

/// The result line of that worker.
const RESULT: &str = concat!(
    r#"{"type":"result","is_error":false,"result":"","#,
    r#""structured_output":{"ok":true,"summary":"All tests are good."}}"#,
);

/// The result text of a command that Claude stopped after 20 minutes.
const TIMED_OUT: &str = "Exit code 143\nCommand timed out after 20m 0s";

const WHOLE: &str = "cargo test --offline";
const ONLY_A: &str = "cargo test --offline --test a";
const ONLY_B: &str = "cargo test --offline --test b";

const FMT: Ran = good("cargo fmt --check");
const A: Ran = good(ONLY_A);
const B: Ran = good(ONLY_B);
const STOP: Ran = stop(WHOLE);
const STOP_B: Ran = stop(ONLY_B);
const BAD_B: Ran = ended(ONLY_B, "Exit code 101\nerror: test failed");

/// One marked command of the worker.
#[derive(Clone, Copy)]
struct Ran {
    /// The command after the mark.
    text: &'static str,
    /// The time value of the command in milliseconds.
    limit: u64,
    /// The text of its result.
    said: &'static str,
    /// The value `hiddenRunFailure` of its result.
    hidden: Option<&'static str>,
}

/// A command with the result text `said`.
const fn ended(text: &'static str, said: &'static str) -> Ran {
    Ran {
        text,
        limit: 1_200_000,
        said,
        hidden: None,
    }
}

/// A command with the exit code 0.
const fn good(text: &'static str) -> Ran {
    ended(text, "test result: ok")
}

/// A command that Claude stopped after 20 minutes.
const fn stop(text: &'static str) -> Ran {
    ended(text, TIMED_OUT)
}

/// The shell commands that the Claude part reads from the `trace` of `all`.
fn claude(all: &[Ran]) -> Vec<Shell> {
    let mut lines = Vec::new();
    for (number, ran) in all.iter().enumerate() {
        let id = number.to_string();
        let command = format!(": test_command; {}", ran.text);
        let input = json!({"command": command, "timeout": ran.limit});
        let call = json!({
            "type": "tool_use",
            "id": id,
            "name": "Bash",
            "input": input
        });
        let result = json!({
            "type": "tool_result",
            "tool_use_id": id,
            "content": ran.said,
            "is_error": ran.said.starts_with("Exit code")
        });
        let tool = match ran.hidden {
            Some(kind) => json!({"hiddenRunFailure": kind}),
            None => json!(ran.said),
        };
        let call = json!({"content": [call]});
        let result = json!({"content": [result]});
        let first = json!({"type": "assistant", "message": call});
        let second = json!({
            "type": "user",
            "message": result,
            "tool_use_result": tool
        });
        lines.push(first.to_string());
        lines.push(second.to_string());
    }
    lines.push(RESULT.to_owned());
    let mut numbers = Numbers::default();
    let read = read_reply(&lines.join("\n"), &mut numbers);
    assert!(read.is_ok(), "{read:?}");
    numbers.shells.expect("no list of shell commands")
}

/// A worker that says good, with these shell commands in its `trace`.
struct Sim(Vec<Shell>);

impl Worker for Sim {
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let numbers = Numbers {
            shells: Some(self.0.clone()),
            ..Numbers::default()
        };
        (self.run(job), numbers)
    }

    fn run(&self, _job: &Job) -> Result<Outcome> {
        let summary = SAID.to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

/// The project and the task of one run.
struct Place {
    task: &'static str,
    sheet: &'static str,
    /// The text of `Cargo.toml` in the work copy.
    manifest: &'static str,
    /// The text of `.codeumbrella/test-cover`. `None`: there is no script.
    script: Option<String>,
}

/// A project with the test targets `a` and `b` and the script of this project.
fn place() -> Place {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-cover");
    Place {
        task: TASK,
        sheet: FULL,
        manifest: "",
        script: Some(fs::read_to_string(path).expect("read the script")),
    }
}

/// What one run gives.
struct End {
    status: Status,
    /// The summary of the step `check` in `log.jsonl`.
    summary: String,
    /// The good commands that a simulated script wrote.
    asked: String,
    /// The shell commands, for the message of a bad test.
    what: String,
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("start git");
    assert!(done.success(), "git {args:?}: {done}");
}

impl Place {
    /// Runs the one step with a worker that ran `shells`.
    fn run(&self, shells: Vec<Shell>) -> End {
        let what = format!("{shells:?}");
        let top = common::temp_folder("stopped-parts");
        let project = top.join(".codeumbrella");
        fs::create_dir_all(project.join("runs")).unwrap();
        if let Some(text) = &self.script {
            common::put_tool(&project, "test-cover", text);
        }
        let roles = Path::new(env!("CARGO_MANIFEST_DIR")).join("roles");
        let graph: Graph = yaml_serde::from_str(self.sheet).unwrap();
        graph.check(&roles).unwrap();
        let dir = project.join("runs").join(ID);
        let mut run = Run::start(dir, self.task, &graph).unwrap();
        let work = run.dir.join("work");
        fs::create_dir_all(work.join("tests/b")).unwrap();
        fs::write(work.join("Cargo.toml"), self.manifest).unwrap();
        for name in ["tests/a.rs", "tests/b/main.rs"] {
            fs::write(work.join(name), "").unwrap();
        }
        git(&work, &["init", "--quiet"]);
        git(&work, &["add", "-A"]);
        git(&work, &["commit", "--quiet", "-m", "x"]);
        run.go(&graph, &roles, &Sim(shells)).unwrap();
        let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
        let parse = |l: &str| serde_json::from_str::<Value>(l).ok();
        let mut lines = log.lines().filter_map(parse);
        let line = lines.rfind(|v| v["step"] == "check");
        let line = line.unwrap_or_else(|| panic!("no check: {log}"));
        let summary = line["summary"].as_str().unwrap_or_default();
        let asked = fs::read_to_string(run.dir.join("asked"));
        End {
            summary: summary.to_owned(),
            asked: asked.unwrap_or_default(),
            what,
            status: run.state.status,
        }
    }
}

impl End {
    /// Checks that the step is good, with only the summary of the worker.
    fn good(&self) {
        let (said, what) = (&self.summary, &self.what);
        assert_eq!(self.status, Status::Done, "{said}\n{what}");
        assert_eq!(said, SAID, "{what}");
    }

    /// Checks that the step is bad. Its first line starts with `head` and has
    /// each text of `parts`.
    fn bad(&self, head: &str, parts: &[&str]) {
        let (said, what) = (&self.summary, &self.what);
        assert_eq!(self.status, Status::Stopped, "{said}\n{what}");
        let first = said.lines().next().unwrap_or_default();
        assert!(first.starts_with(head), "{said}\n{what}");
        for part in parts {
            assert!(first.contains(part), "no {part}: {said}\n{what}");
        }
        assert_eq!(said.lines().nth(1), Some(SAID), "{what}");
    }
}

/// Runs the usual project with a Claude worker that ran `all`.
fn check(all: &[Ran]) -> End {
    place().run(claude(all))
}

/// The good runs can come before the stop or after it.
#[test]
fn a_stopped_full_run_is_good_if_the_good_parts_are_the_full_command() {
    let lists: [&[Ran]; 6] = [
        &[FMT, STOP, A, B],
        &[FMT, A, STOP, B],
        &[FMT, A, B, STOP],
        &[STOP, FMT, B, A],
        &[FMT, STOP, STOP, A, B],
        &[FMT, STOP, good(WHOLE)],
    ];
    for all in lists {
        check(all).good();
    }
}

/// The checker gives a value before the command and sends the output to a file.
#[test]
fn a_stopped_run_with_a_value_and_a_log_file_is_no_result() {
    let full = r#"PATH="$HOME/.cargo/bin:$PATH" cargo test --offline > "$TMPDIR/t-$$.log" 2>&1"#;
    check(&[FMT, stop(full), A, B]).good();
    check(&[FMT, stop(full), A]).bad("No test run:", &["--test b"]);
}

#[test]
fn a_stop_at_a_short_limit_or_with_output_is_no_result_too() {
    let short = Ran {
        limit: 120_000,
        ..ended(WHOLE, "Exit code 143\nCommand timed out after 2m 0s")
    };
    let output = "Exit code 143\nCommand timed out after 20m 0s\nrunning 2 tests";
    for one in [short, ended(WHOLE, output)] {
        check(&[FMT, one, A, B]).good();
        check(&[FMT, one, A]).bad("No test run:", &["--test b"]);
    }
}

#[test]
fn a_stopped_part_is_good_only_after_its_own_good_run() {
    check(&[FMT, A, STOP_B, B]).good();
    check(&[FMT, STOP_B, A, STOP_B, B]).good();
    check(&[FMT, A, STOP_B]).bad("No test run:", &["--test b"]);
}

/// The stopped command is the full line of the task.
#[test]
fn a_stop_of_the_full_line_needs_each_part_of_that_line() {
    let line = stop("cargo fmt --check && cargo test --offline");
    check(&[line, FMT, A, B]).good();
    check(&[line, A, B]).bad("No test run:", &["cargo fmt --check"]);
}

#[test]
fn a_stop_of_a_test_command_with_cd_is_no_result() {
    let task = "Fix it.\nTest command: cd sub && cargo test --offline";
    let text = "cd sub && cargo test --offline";
    let place = Place { task, ..place() };
    place.run(claude(&[stop(text), good(text)])).good();
    let only = place.run(claude(&[stop(text)]));
    only.bad("No test run:", &[WHOLE]);
}

/// A command that writes the text of a stop itself gives the same `trace`. So
/// these lists also show that such a text gives no good run.
#[test]
fn a_stop_with_a_missing_part_names_that_part_and_the_stop() {
    let one_test = good("cargo test --offline --test b one_name");
    let lists: [&[Ran]; 4] = [
        &[FMT, STOP, A],
        &[FMT, A, STOP],
        &[FMT, STOP, A, one_test],
        &[FMT, STOP, A, STOP_B],
    ];
    for all in lists {
        check(all).bad("No test run:", &["--test b", "time limit"]);
    }
}

#[test]
fn only_stopped_runs_do_not_say_that_no_command_ran() {
    let lists: [&[Ran]; 3] = [&[STOP], &[stop(ONLY_A), STOP_B], &[STOP, STOP]];
    for all in lists {
        let end = check(all);
        end.bad("No test run:", &["time limit"]);
        let said = &end.summary;
        assert!(!said.contains("ran no command"), "{said}");
    }
}

/// With no script or with no `full_tests`, the project has no list.
#[test]
fn a_stop_with_no_list_of_the_project_is_bad_as_before() {
    let no_script = Place {
        script: None,
        ..place()
    };
    let codes_only = Place {
        sheet: CODES_ONLY,
        ..place()
    };
    let lists: [&[Ran]; 3] = [&[STOP], &[FMT, STOP, A, B], &[FMT, STOP, good(WHOLE)]];
    for place in [no_script, codes_only] {
        for all in lists {
            place.run(claude(all)).bad("Exit code 143:", &[WHOLE]);
        }
    }
}

/// The script finds no list in a workspace, so only a full run counts.
#[test]
fn a_stop_in_a_project_with_no_known_targets_needs_a_full_run() {
    let manifest = "[workspace]\n";
    let place = Place {
        manifest,
        ..place()
    };
    let parts = place.run(claude(&[FMT, STOP, A, B]));
    parts.bad("No test run:", &["[workspace]"]);
    place.run(claude(&[FMT, STOP, good(WHOLE)])).good();
}

#[test]
fn a_bad_test_next_to_a_stop_stays_bad() {
    let lists: [&[Ran]; 5] = [
        &[FMT, STOP, A, BAD_B],
        &[FMT, STOP, A, BAD_B, B],
        &[FMT, BAD_B, STOP, good(WHOLE)],
        &[FMT, A, STOP_B, BAD_B, B],
        &[FMT, A, BAD_B, STOP_B, B],
    ];
    for all in lists {
        check(all).bad("Exit code 101:", &[ONLY_B]);
    }
}

#[test]
fn a_shell_error_or_a_kill_next_to_a_stop_stays_bad() {
    for (said, head) in [
        ("Exit code 126\nno right", "Exit code 126:"),
        ("Exit code 127\nnot found", "Exit code 127:"),
        ("Exit code 137\nKilled", "Exit code 137:"),
    ] {
        check(&[FMT, STOP, A, ended(ONLY_B, said), B]).bad(head, &[ONLY_B]);
    }
}

/// Only the exit code 143 and the second line together show a stop.
#[test]
fn the_text_of_a_stop_in_a_different_form_changes_nothing() {
    let other_code = "Exit code 1\nCommand timed out after 20m 0s";
    let third_line = "Exit code 143\nTerminated\nCommand timed out after 20m 0s";
    for (said, head) in [
        (other_code, "Exit code 1:"),
        ("Exit code 143", "Exit code 143:"),
        ("Exit code 143\nTerminated", "Exit code 143:"),
        (third_line, "Exit code 143:"),
    ] {
        check(&[FMT, ended(WHOLE, said), A, B]).bad(head, &[WHOLE]);
    }
}

/// The good runs do not show that such a command is good. An example is the
/// command of the line `Limit check:`.
#[test]
fn a_stop_of_a_command_that_is_no_part_of_the_test_command_stays_bad() {
    for text in [
        r#"sh "$TMPDIR/limit-1.sh""#,
        "make lint",
        "cargo build --offline",
        // It has no `--offline`, so it is a different command.
        "cargo test --test a",
    ] {
        check(&[FMT, A, B, stop(text)]).bad("Exit code 143:", &[text]);
    }
}

#[test]
fn a_stop_with_a_sign_or_with_hidden_bad_tests_stays_bad() {
    let pipe = stop("cargo test --offline | tail");
    check(&[FMT, pipe, A, B]).bad("Hidden exit code:", &["| tail"]);
    for (kind, head) in [("tests", "Failed tests:"), ("other", "Hidden exit code:")] {
        let hidden = Some(kind);
        let one = Ran { hidden, ..STOP };
        check(&[FMT, one, A, B]).bad(head, &[WHOLE]);
    }
}

#[test]
fn a_broken_script_makes_no_stop_good() {
    let text = "#!/bin/sh\necho boom-cause >&2\nexit 1\n";
    let place = Place {
        script: Some(text.to_owned()),
        ..place()
    };
    let end = place.run(claude(&[FMT, STOP, A, B]));
    end.bad("No test run:", &["did not work", "boom-cause"]);
}

/// The supervisor knows no language. The script of the project gets only the
/// good commands, and only its answer counts.
#[test]
fn the_script_of_the_project_tells_the_answer_for_each_test_tool() {
    let task = "Fix it.\nTest command: npm test";
    let runs = [stop("npm test"), good("npm run one"), good("npm run two")];
    let place = |answer: &str| Place {
        task,
        script: Some(format!("#!/bin/sh\ncat > ../asked\n{answer}\n")),
        ..place()
    };
    let yes = place("exit 0").run(claude(&runs));
    yes.good();
    assert_eq!(yes.asked, "npm run one\nnpm run two");
    let no = place("echo no-run-of-three >&2\nexit 3").run(claude(&runs));
    no.bad("No test run:", &["no-run-of-three", "time limit"]);
}

/// Codex shows no time limit in its `trace`, so its exit code 143 stays bad.
#[test]
fn a_codex_command_with_exit_code_143_stays_bad() {
    let line = |command: &str, code: i64| {
        let item = json!({
            "type": "command_execution",
            "command": format!(": test_command; {command}"),
            "aggregated_output": "Command timed out after 20m 0s",
            "exit_code": code
        });
        json!({"type": "item.completed", "item": item}).to_string()
    };
    let lines = [
        line(FMT.text, 0),
        line(WHOLE, 143),
        line(ONLY_A, 0),
        line(ONLY_B, 0),
    ];
    let end = place().run(read_shells(&lines.join("\n")));
    end.bad("Exit code 143:", &[WHOLE]);
}
