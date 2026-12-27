//! Tests of the check of the exit codes of a step with `exit_codes: true`.
//! A simulated worker gives the result and the shell commands of its `trace`.
//! No Claude, no Codex, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Hidden, Job, Numbers, Outcome, Run, Shell, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// The mark at the start of each test command of the checker.
const MARK: &str = ": test_command; ";

/// The id of each test run.
const ID: &str = "run-1796000000-0001";

/// A task with a line `Test command:`.
const TASK: &str = "Fix the parser.\nTest command: cargo test";

/// A test command with a pipe, as a task can give it.
const PIPE: &str = "cargo test 2>&1 | tail -n 5";

/// A task with the test command `PIPE`.
const PIPED: &str = "Fix the parser.\nTest command: cargo test 2>&1 | tail -n 5";

/// The summary of the simulated checker.
const SAID: &str = "All tests are good.";

/// The summary of the simulated inspector.
const INSPECT: &str = concat!(
    "For the person: the tests have a bad result.\n",
    "Cause: run: two bad tests.\n",
    "Proof: the trace has Exit code 1.",
);

/// The first line of `INSPECT`.
const INSPECT_LINE: &str = "For the person: the tests have a bad result.";

/// One worker step with the check.
const ONE: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// One worker step with no line `exit_codes`.
const PLAIN: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low}
";

/// A step with the check, and a step for a bad result.
const WITH_BAD: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true, on_bad: repair}
  repair: {role: builder, provider: claude, model: m, effort: low, max_tries: 1}
";

/// A fan with one part with the check and one part with no check.
const FAN: &str = r"start: f
steps:
  f: {type: fan, fan: [check, look]}
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
  look: {role: reviewer, provider: claude, model: m, effort: low}
";

/// The sheet `ONE` with the step name `check_tests` of the default sheet.
const LONG_NAME: &str = r"start: check_tests
steps:
  check_tests: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// The sheet `ONE` with an inspector.
const INSPECTED: &str = r"inspector: {role: inspector, provider: claude, model: m, effort: low, max_starts: 3, max_dollars: 2}
start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true}
";

/// Tasks with no line that starts with `Test command:`.
const NO_TEST_LINE: [&str; 2] = [
    "Fix the parser.",
    "Fix the parser.\nRun the Test command: cargo test",
];

/// Texts after the mark with a sign that can hide the exit code.
const SIGNS: [&str; 29] = [
    "diff <(cargo test) x",
    "cargo test > >(tail -n 5)",
    "cargo test | tail -n 5",
    "cargo test || true",
    "cargo test; echo $?",
    "test $? -eq 0",
    "cargo test && cargo clippy",
    "cargo test &",
    "cargo test & wait",
    "echo ${pipestatus}",
    "echo ${PIPESTATUS[0]}",
    "echo $(cargo test)",
    "echo `cargo test`",
    "echo $'cargo test'",
    "bash -c 'cargo test'",
    "sh -c 'cargo test'",
    "bash -lc 'cargo test'",
    "zsh -c 'cargo test'",
    "/bin/sh -ec 'cargo test'",
    "env bash -c 'cargo test'",
    "eval cargo test",
    "cargo test\ntrue",
    "cargo test\rtrue",
    "! cargo test",
    "!\tcargo test",
    "eval\tx",
    "bash\t-c x",
    "bash  -c x",
    "!  cargo test",
];

/// Texts after the mark with no sign, as rule 16 of the checker shows them.
const SHAPES: [&str; 6] = [
    "PATH=\"$HOME/.cargo/bin:$PATH\" cargo test",
    "cargo test > \"$TMPDIR/cu-test.$$.txt\" 2>&1",
    "cargo test &> \"$TMPDIR/cu-test.$$.txt\"",
    "cargo test evaluate_the_sheet",
    "cargo test -- --test-threads 1",
    "cargo test --features bash",
];

/// A test command with a sign in it.
const PY: &str = r#"python3 -c "import sys; sys.exit(0)""#;

/// The end that writes the output to a file, as rule 16 of the checker
/// shows it.
const LOG: &str = r#"> "$TMPDIR/t-$$.log" 2>&1"#;

/// Ends that send the output to one file in `$TMPDIR`, one on each line.
const LOG_ENDS: &str = r#"> "$TMPDIR/t-$$.log" 2>&1
> $TMPDIR/t-$$.log 2>&1
> "$TMPDIR/A_b.9-z" 2>&1
> $TMPDIR/$$ 2>&1"#;

/// Ends with a different shape, one on each line.
const OTHER_ENDS: &str = r#"> "$TMPDIR/a/b.log" 2>&1
> "$TMPDIR/$(id).log" 2>&1
> "$TMPDIR/`id`.log" 2>&1
> "$TMPDIR/$HOME.log" 2>&1
> "$TMPDIR/t$.log" 2>&1
> "$TMPDIR/t$$$.log" 2>&1
> "$TMPDIR/a b.log" 2>&1
> "$TMPDIR/a;b.log" 2>&1
> "$TMPDIR/a*.log" 2>&1
> "$TMPDIR/é.log" 2>&1
> "$TMPDIR/" 2>&1
> "$TMPDIR" 2>&1
> "$HOME/t.log" 2>&1
> /tmp/t.log 2>&1
> '$TMPDIR/t.log' 2>&1
> "$TMPDIR/t.log 2>&1
> $TMPDIR/t.log" 2>&1
> "$TMPDIR/t.log"
>> "$TMPDIR/t.log" 2>&1
2> "$TMPDIR/t.log" 2>&1
&> "$TMPDIR/t.log""#;

/// Commands with a sign that the checker added, one on each line. `TEXT` is
/// the test command, and `END` is the end `LOG`.
const ADDED: &str = r"TEXT END; echo $?
TEXT END | tail
TEXT END && true
TEXT END || true
TEXT END; cargo test
TEXT END & wait
TEXT END END
TEXT; echo $? END
TEXT | tail END
TEXT && true END
TEXT || true END
true; TEXT END";

/// Test commands, each with a part that ends at a sign. With the end `LOG`,
/// such a part gets a second command that only writes an empty file.
const CUT: [(&str, &str); 5] = [
    ("cargo test; echo ok", "cargo test;"),
    ("cargo test | tail", "cargo test |"),
    ("cargo test && echo ok", "cargo test &&"),
    ("cargo test || echo ok", "cargo test ||"),
    ("cargo test && echo ok", "cargo test &"),
];

/// A simulated worker. The step `check` gives `ok`, `said` and `shells`.
/// The step `inspect` gives `INSPECT`, with the same `shells`. Each other
/// step gives a good result and no `trace` data.
struct Sim {
    ok: bool,
    said: String,
    shells: Option<Vec<Shell>>,
    steps: Mutex<Vec<String>>,
}

impl Sim {
    fn new(ok: bool, said: &str, shells: Option<Vec<Shell>>) -> Self {
        Self {
            ok,
            said: said.to_owned(),
            shells,
            steps: Mutex::default(),
        }
    }

    /// The names of the steps of the worker, in their sequence.
    fn steps(&self) -> Vec<String> {
        self.steps.lock().unwrap().clone()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        self.steps.lock().unwrap().push(job.step.to_owned());
        let (ok, said, shells) = match job.step {
            "check" | "check_tests" => (self.ok, self.said.as_str(), self.shells.clone()),
            "inspect" => (true, INSPECT, self.shells.clone()),
            _ => (true, "done", None),
        };
        let numbers = Numbers {
            shells,
            ..Numbers::default()
        };
        let summary = said.to_owned();
        (Ok(Outcome { ok, summary }), numbers)
    }
}

/// A worker with a good result and the shell commands `shells`.
fn good(shells: Vec<Shell>) -> Sim {
    Sim::new(true, SAID, Some(shells))
}

/// A shell command with the text `command`, the exit code `exit` and `hidden`.
fn shell(command: &str, exit: Option<i64>, hidden: Option<Hidden>) -> Shell {
    Shell {
        command: command.to_owned(),
        exit,
        hidden,
    }
}

/// A shell command with the mark first, and with no `hidden`.
fn marked(text: &str, exit: Option<i64>) -> Shell {
    shell(&format!("{MARK}{text}"), exit, None)
}

/// A shell command with the mark first, and with `hidden`.
fn hidden(text: &str, exit: Option<i64>, kind: Hidden) -> Shell {
    shell(&format!("{MARK}{text}"), exit, Some(kind))
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Runs the sheet `text` with the task `task` and the worker `sim`.
fn go_with(text: &str, task: &str, sim: &Sim) -> (Run, common::TempDir) {
    let dir = common::temp_folder("exit-codes");
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    let mut run = Run::start(dir.join(ID), task, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (run, dir)
}

/// Runs the sheet `text` with `TASK` and the worker `sim`.
fn go(text: &str, sim: &Sim) -> (Run, common::TempDir) {
    go_with(text, TASK, sim)
}

/// Runs one marked command with the text `text` and the exit code `exit`.
/// The line `Test command:` of the task has the text `given`.
fn go_line(given: &str, text: &str, exit: i64) -> (Run, common::TempDir) {
    let task = format!("Fix the parser.\nTest command: {given}");
    go_with(ONE, &task, &good(vec![marked(text, Some(exit))]))
}

/// The summary of the last log line of the step `step`.
fn summary(run: &Run, step: &str) -> String {
    let text = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    let mut lines = text.lines().map(parse);
    let found = lines.rfind(|v| v["step"] == step);
    let found = found.unwrap_or_else(|| panic!("no line of {step}: {text}"));
    found["summary"].as_str().unwrap_or_default().to_owned()
}

/// The first line of a summary.
fn first(summary: &str) -> &str {
    summary.lines().next().unwrap_or_default()
}

/// The sentence of the lines `Exit code <number>:` and `Failed tests:`.
const TRACE: &str = "The `trace` of the step has the errors.";

/// The sentence of the lines `Hidden exit code:` and `No test run:`.
const NO_REPAIR: &str = "No change of the code repairs it.";

/// The next action of the lines with a fault in the command.
const NEXT: &str = "Next: run the step again.";

/// The sentence about `resume` of the lines with a fault in the command.
const RESUME: &str = concat!(
    "At a stop, run `codeumbrella resume` ",
    "only after the person says yes.",
);

/// The sentence about the rules page of the checker.
const RULES: &str = concat!(
    "In the new try, the checker follows ",
    "its rules page `roles/checker.md`.",
);

/// The cause in the line for the exit codes 126, 127 and 137.
const NO_END: &str = concat!(
    "the shell could not start the marked test command, ",
    "or a signal killed it, so the step is bad.",
);

/// The exit codes that put the fault in the command of the checker.
const FAULT_CODES: [i64; 3] = [126, 127, 137];

/// The count of the text `part` in the text `text`.
fn count(text: &str, part: &str) -> usize {
    text.matches(part).count()
}

/// Checks that the note `note` says the sentence about `resume`, the
/// text `Next:` and the name `roles/checker.md` one time each.
fn one_time_each(note: &str) {
    assert_eq!(count(note, "codeumbrella resume"), 1, "{note}");
    assert_eq!(count(note, "Next:"), 1, "{note}");
    assert_eq!(count(note, "roles/checker.md"), 1, "{note}");
}

/// The count of characters of a note that `codeumbrella status` shows.
const NOTE_CHARS: usize = 300;

/// The part of the note `note` that `codeumbrella status` shows.
fn shown(note: &str) -> String {
    note.chars().take(NOTE_CHARS).collect()
}

/// Checks the first line of `text`. It puts the fault in the command
/// of the checker and gives the next action.
fn fault_in_the_command(text: &str) {
    let line = first(text);
    assert!(line.contains("not in the tests"), "{text}");
    assert!(line.contains(NO_REPAIR), "{text}");
    assert!(line.contains(RULES), "{text}");
    let next = line.find(NEXT);
    let resume = line.find(RESUME);
    assert!(next.is_some() && resume.is_some(), "{text}");
    assert!(next < resume, "`Next:` comes first: {text}");
    assert_eq!(text.lines().nth(1), Some(SAID), "{text}");
}

/// Checks that the step `check` stopped the run with a line of the
/// supervisor that starts with `head`. The fault is in the command.
fn stops_with(run: &Run, head: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let text = summary(run, "check");
    assert!(first(&text).starts_with(head), "{text}");
    fault_in_the_command(&text);
    one_time_each(&run.state.note);
}

/// Checks that the step `check` stopped the run with the line
/// `Failed tests:`. The fault is in the tests, so a repair can help.
fn fails_with_tests(run: &Run, command: &str) {
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let text = summary(run, "check");
    let line = first(&text);
    assert!(line.starts_with("Failed tests: "), "{text}");
    assert!(line.contains(TRACE), "{text}");
    assert!(line.contains(&format!("`{command}`")), "{text}");
    assert!(!line.contains("not in the tests"), "{text}");
    assert!(!line.contains(NO_REPAIR), "{text}");
    assert!(!line.contains("codeumbrella resume"), "{text}");
    assert_eq!(text.lines().nth(1), Some(SAID), "{text}");
}

#[test]
fn a_good_summary_with_exit_code_1_gives_a_bad_step() {
    let sim = good(vec![marked("cargo test", Some(1))]);
    let (run, _dir) = go(ONE, &sim);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let text = summary(&run, "check");
    let line = first(&text);
    assert!(line.starts_with("Exit code 1: "), "{text}");
    assert!(line.contains("ended with exit code 1"), "{text}");
    assert!(line.contains("`cargo test`"), "{text}");
    assert!(line.contains(TRACE), "{text}");
    assert!(!line.contains("codeumbrella resume"), "{text}");
    assert_eq!(text.lines().nth(1), Some(SAID), "{text}");
    let note = &run.state.note;
    let head = "Step check gave a bad result: Exit code 1: ";
    assert!(note.starts_with(head), "{note}");
}

#[test]
fn the_same_trace_gives_the_same_bad_step_in_each_run() {
    let mut seen = Vec::new();
    for _ in 0..3 {
        let sim = good(vec![marked("cargo test", Some(1))]);
        let (run, _dir) = go(ONE, &sim);
        seen.push((run.state.status, run.state.note.clone()));
    }
    assert!(seen.iter().all(|s| *s == seen[0]), "{seen:?}");
    assert_eq!(seen[0].0, Status::Stopped, "{seen:?}");
}

#[test]
fn a_good_summary_with_exit_code_0_stays_good() {
    let sim = good(vec![marked("cargo test", Some(0))]);
    let (run, _dir) = go(ONE, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_bad_summary_stays_as_the_worker_gave_it() {
    let said = "Paper test: tests/a.rs has a bad setup.";
    for exit in [Some(0), Some(1), None] {
        let shells = vec![marked("cargo test", exit)];
        let sim = Sim::new(false, said, Some(shells));
        let (run, _dir) = go(ONE, &sim);
        assert_eq!(run.state.status, Status::Stopped, "{exit:?}");
        assert_eq!(summary(&run, "check"), said, "{exit:?}");
    }
}

#[test]
fn a_command_with_no_mark_gives_no_test_run() {
    let sim = good(vec![shell("cargo test", Some(0), None)]);
    let (run, _dir) = go(ONE, &sim);
    stops_with(&run, "No test run: ");
    let text = summary(&run, "check");
    assert!(first(&text).contains("`: test_command; `"), "{text}");
}

#[test]
fn no_shell_command_gives_no_test_run() {
    let sim = good(Vec::new());
    let (run, _dir) = go(ONE, &sim);
    stops_with(&run, "No test run: ");
}

#[test]
fn the_mark_with_no_space_after_it_does_not_count() {
    let one = shell(": test_command;cargo test", Some(0), None);
    let (run, _dir) = go(ONE, &good(vec![one]));
    stops_with(&run, "No test run: ");
}

#[test]
fn the_mark_after_a_space_does_not_count() {
    let one = shell(" : test_command; cargo test", Some(0), None);
    let (run, _dir) = go(ONE, &good(vec![one]));
    stops_with(&run, "No test run: ");
}

#[test]
fn an_empty_command_does_not_count() {
    let one = shell("", Some(0), None);
    let (run, _dir) = go(ONE, &good(vec![one]));
    stops_with(&run, "No test run: ");
}

#[test]
fn a_marked_command_with_no_exit_code_alone_gives_no_test_run() {
    let one = marked("cargo test", None);
    let (run, _dir) = go(ONE, &good(vec![one]));
    stops_with(&run, "No test run: ");
}

#[test]
fn a_part_with_no_exit_code_and_a_good_second_run_gives_a_good_step() {
    let shells = vec![marked("cargo test", None), marked("cargo test", Some(0))];
    let (run, _dir) = go(ONE, &good(shells));
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn hidden_tests_gives_failed_tests_also_with_no_exit_code() {
    for exit in [Some(0), Some(1), None] {
        let one = hidden("cargo test", exit, Hidden::Tests);
        let (run, _dir) = go(ONE, &good(vec![one]));
        fails_with_tests(&run, "cargo test");
    }
}

#[test]
fn hidden_tests_comes_before_a_sign_and_a_bad_exit_code() {
    let shells = vec![
        marked("cargo test --lib", Some(1)),
        marked("cargo test | tail", Some(0)),
        hidden("cargo test --bins", Some(0), Hidden::Other),
        hidden("cargo test --doc", Some(0), Hidden::Tests),
    ];
    let (run, _dir) = go(ONE, &good(shells));
    fails_with_tests(&run, "cargo test --doc");
}

#[test]
fn hidden_other_gives_hidden_exit_code_also_with_no_exit_code() {
    for exit in [Some(0), Some(1), None] {
        let one = hidden("cargo test", exit, Hidden::Other);
        let (run, _dir) = go(ONE, &good(vec![one]));
        stops_with(&run, "Hidden exit code: ");
        let text = summary(&run, "check");
        assert!(first(&text).contains("`cargo test`"), "{text}");
    }
}

#[test]
fn hidden_other_comes_before_a_bad_exit_code() {
    let shells = vec![
        marked("cargo test --lib", Some(1)),
        hidden("cargo test --doc", Some(0), Hidden::Other),
    ];
    let (run, _dir) = go(ONE, &good(shells));
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn hidden_other_counts_for_the_text_of_the_test_command_line() {
    let one = hidden(PIPE, Some(0), Hidden::Other);
    let (run, _dir) = go_with(ONE, PIPED, &good(vec![one]));
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn failed_tests_go_to_the_on_bad_step() {
    let one = hidden(PIPE, Some(0), Hidden::Tests);
    let sim = good(vec![one]);
    let (run, _dir) = go_with(WITH_BAD, PIPED, &sim);
    assert_eq!(sim.steps(), ["check", "repair"], "{:?}", sim.steps());
    let text = summary(&run, "check");
    assert!(text.starts_with("Failed tests: "), "{text}");
}

#[test]
fn each_sign_gives_hidden_exit_code_with_a_result_and_with_no_result() {
    for text in SIGNS {
        for exit in [Some(0), None] {
            let (run, _dir) = go(ONE, &good(vec![marked(text, exit)]));
            let found = summary(&run, "check");
            let hidden = first(&found).starts_with("Hidden exit code: ");
            assert!(hidden, "{text:?} {exit:?}: {found}");
            let second = found.lines().nth(1);
            assert_eq!(second, Some(SAID), "{text:?}: {found}");
        }
    }
}

#[test]
fn the_shapes_of_the_checker_rule_have_no_sign() {
    for text in SHAPES {
        let (run, _dir) = go(ONE, &good(vec![marked(text, Some(0))]));
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Done, "{text}: {note}");
    }
}

#[test]
fn the_sign_test_gives_no_panic_with_characters_of_more_than_one_byte() {
    let quiet = marked("cargo\u{a0}test é", Some(0));
    let (run, _dir) = go(ONE, &good(vec![quiet]));
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
    let (run, _dir) = go(ONE, &good(vec![marked("é; x", Some(0))]));
    stops_with(&run, "Hidden exit code: ");
    let text = summary(&run, "check");
    assert!(first(&text).contains("`é; x`"), "{text}");
}

#[test]
fn the_hidden_line_names_the_command() {
    let one = marked("cargo test | tail -n 5", Some(0));
    let (run, _dir) = go(ONE, &good(vec![one]));
    let text = summary(&run, "check");
    assert!(first(&text).contains("`cargo test | tail -n 5`"), "{text}");
}

#[test]
fn a_hidden_exit_code_comes_before_a_bad_exit_code() {
    let shells = vec![
        marked("cargo test --lib", Some(1)),
        marked("cargo test | tail", Some(0)),
    ];
    let (run, _dir) = go(ONE, &good(shells));
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn a_bad_exit_code_after_a_good_one_gives_a_bad_step() {
    let shells = vec![
        marked("cargo test --lib", Some(0)),
        marked("cargo test --doc", Some(2)),
        marked("cargo test --bins", Some(3)),
    ];
    let (run, _dir) = go(ONE, &good(shells));
    let text = summary(&run, "check");
    let line = first(&text);
    assert!(line.starts_with("Exit code 2: "), "{text}");
    assert!(line.contains("`cargo test --doc`"), "{text}");
}

#[test]
fn the_exit_code_minus_1_gives_a_bad_step() {
    let one = marked("cargo test", Some(-1));
    let (run, _dir) = go(ONE, &good(vec![one]));
    let text = summary(&run, "check");
    let line = first(&text);
    assert!(line.starts_with("Exit code -1: "), "{text}");
    assert!(line.contains("ended with exit code -1"), "{text}");
    assert!(line.contains(TRACE), "{text}");
}

/// Checks the line of point 62 for the exit code `code`.
fn fault_in_the_command_for(code: i64) {
    let one = marked("cargo test", Some(code));
    let (run, _dir) = go(ONE, &good(vec![one]));
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let text = summary(&run, "check");
    let line = first(&text);
    let head = format!("Exit code {code}: {NO_END}");
    assert!(line.starts_with(&head), "{text}");
    assert!(line.contains("`cargo test`"), "{text}");
    assert!(!line.contains(TRACE), "{text}");
    fault_in_the_command(&text);
    one_time_each(&run.state.note);
}

#[test]
fn a_killed_command_puts_the_fault_in_the_command() {
    fault_in_the_command_for(137);
}

#[test]
fn a_command_that_is_not_executable_puts_the_fault_in_the_command() {
    fault_in_the_command_for(126);
}

#[test]
fn a_command_that_is_not_found_puts_the_fault_in_the_command() {
    fault_in_the_command_for(127);
}

#[test]
fn only_126_127_and_137_put_the_fault_in_the_command() {
    for code in [1, 2, 9, 125, 128, 136, 138] {
        let one = marked("cargo test", Some(code));
        let (run, _dir) = go(ONE, &good(vec![one]));
        let text = summary(&run, "check");
        let line = first(&text);
        assert!(!line.contains(NO_END), "{code}: {text}");
        assert!(!line.contains("not in the tests"), "{code}: {text}");
        assert!(line.contains(TRACE), "{code}: {text}");
    }
}

#[test]
fn the_line_has_the_first_100_characters_of_the_command() {
    let long = "x".repeat(150);
    let hidden = format!("{long} | y");
    for one in [marked(&long, Some(1)), marked(&hidden, Some(0))] {
        let (run, _dir) = go(ONE, &good(vec![one]));
        let text = summary(&run, "check");
        let line = first(&text);
        assert!(line.contains(&"x".repeat(100)), "{line}");
        assert!(!line.contains(&"x".repeat(101)), "{line}");
    }
}

#[test]
fn the_cut_at_100_characters_keeps_each_character_whole() {
    let long = "é".repeat(150);
    let hidden = format!("{long} | y");
    for one in [marked(&long, Some(1)), marked(&hidden, Some(0))] {
        let (run, _dir) = go(ONE, &good(vec![one]));
        let text = summary(&run, "check");
        let line = first(&text);
        assert!(line.contains(&"é".repeat(100)), "{line}");
        assert!(!line.contains(&"é".repeat(101)), "{line}");
    }
}

#[test]
fn a_sign_that_the_test_command_line_has_does_not_count() {
    let sim = good(vec![marked(PIPE, Some(0))]);
    let (run, _dir) = go_with(ONE, PIPED, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
    let sim = good(vec![marked(PIPE, Some(1))]);
    let (run, _dir) = go_with(ONE, PIPED, &sim);
    let found = summary(&run, "check");
    assert!(found.starts_with("Exit code 1: "), "{found}");
}

#[test]
fn a_sign_that_the_test_command_line_has_not_still_counts() {
    let sim = good(vec![marked("cargo test | tail -n 9", Some(0))]);
    let (run, _dir) = go_with(ONE, PIPED, &sim);
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn a_sign_after_the_text_of_the_test_command_line_still_counts() {
    let text = format!("{PIPE} || true");
    let sim = good(vec![marked(&text, Some(0))]);
    let (run, _dir) = go_with(ONE, PIPED, &sim);
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn an_unmarked_command_next_to_a_good_marked_one_does_not_count() {
    let shells = vec![
        shell("cargo test 2>&1 | tail -n 5", Some(1), Some(Hidden::Tests)),
        marked("cargo test", Some(0)),
        shell("git diff | head", Some(1), Some(Hidden::Other)),
    ];
    let (run, _dir) = go(ONE, &good(shells));
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn hidden_tests_gives_failed_tests_for_the_text_of_the_test_command_line() {
    let one = hidden(PIPE, Some(0), Hidden::Tests);
    let (run, _dir) = go_with(ONE, PIPED, &good(vec![one]));
    fails_with_tests(&run, PIPE);
}

#[test]
fn a_part_of_the_text_of_the_test_command_line_is_not_a_sign() {
    let sim = good(vec![marked("cargo test 2>&1 | tail", Some(0))]);
    let (run, _dir) = go_with(ONE, PIPED, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_semicolon_that_the_test_command_line_has_does_not_count() {
    let task = "Fix the parser.\nTest command: cargo test; echo ok";
    let sim = good(vec![marked("cargo test; echo ok", Some(0))]);
    let (run, _dir) = go_with(ONE, task, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_pipe_in_a_task_line_before_the_test_command_line_does_not_count() {
    let task = "Run a | b first.\nTest command: cargo test";
    let sim = good(vec![marked("a | b", Some(0))]);
    let (run, _dir) = go_with(ONE, task, &sim);
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn only_the_first_test_command_line_counts() {
    let task = format!("{TASK}\nTest command: {PIPE}");
    let sim = good(vec![marked(PIPE, Some(0))]);
    let (run, _dir) = go_with(ONE, &task, &sim);
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn the_test_command_line_with_its_output_in_a_file_is_good() {
    for end in LOG_ENDS.lines() {
        let text = format!("{PY} {end}");
        let (run, _dir) = go_line(PY, &text, 0);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Done, "{text}: {note}");
        assert_eq!(summary(&run, "check"), SAID, "{text}");
    }
}

#[test]
fn a_part_of_the_test_command_line_with_its_output_in_a_file_is_good() {
    let given = format!("cargo fmt --check && {PY} && cargo test");
    let two = format!("cargo fmt --check && {PY}");
    for part in [PY, two.as_str(), given.as_str()] {
        let text = format!("{part} {LOG}");
        let (run, _dir) = go_line(&given, &text, 0);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Done, "{text}: {note}");
        assert_eq!(summary(&run, "check"), SAID, "{text}");
    }
}

/// The task itself can send the output to a file.
#[test]
fn a_test_command_line_that_has_such_an_end_stays_good() {
    let given = format!("{PY} {LOG}");
    let (run, _dir) = go_line(&given, &given, 0);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_bad_exit_code_with_the_output_in_a_file_stays_bad() {
    let text = format!("{PY} {LOG}");
    for exit in [1, 127] {
        let (run, _dir) = go_line(PY, &text, exit);
        assert_eq!(run.state.status, Status::Stopped, "{exit}");
        let found = summary(&run, "check");
        let head = format!("Exit code {exit}: ");
        assert!(found.starts_with(&head), "{found}");
    }
}

#[test]
fn an_end_with_a_different_shape_still_counts() {
    for end in OTHER_ENDS.lines() {
        let (run, _dir) = go_line(PY, &format!("{PY} {end}"), 0);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Stopped, "{end}: {note}");
        stops_with(&run, "Hidden exit code: ");
    }
}

#[test]
fn a_sign_that_the_checker_added_still_counts_with_the_output_in_a_file() {
    for line in ADDED.lines() {
        let text = line.replace("TEXT", PY).replace("END", LOG);
        let (run, _dir) = go_line(PY, &text, 0);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Stopped, "{line}: {note}");
        stops_with(&run, "Hidden exit code: ");
    }
}

/// The part before the end is a text of the line. But its last sign starts a
/// second command, and that command only writes the file.
#[test]
fn a_part_that_ends_at_a_sign_still_counts_with_the_output_in_a_file() {
    for (given, part) in CUT {
        for space in [" ", "  "] {
            let text = format!("{part}{space}{LOG}");
            let (run, _dir) = go_line(given, &text, 0);
            let note = &run.state.note;
            assert_eq!(run.state.status, Status::Stopped, "{text}: {note}");
            stops_with(&run, "Hidden exit code: ");
        }
    }
}

#[test]
fn a_line_end_before_the_output_file_still_counts() {
    for end in ["\n", "\n ", "\r "] {
        let text = format!("{PY}{end}{LOG}");
        let (run, _dir) = go_line(PY, &text, 0);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Stopped, "{text:?}: {note}");
        stops_with(&run, "Hidden exit code: ");
    }
}

#[test]
fn hidden_other_counts_with_the_output_in_a_file() {
    let task = format!("Fix the parser.\nTest command: {PY}");
    let one = hidden(&format!("{PY} {LOG}"), Some(0), Hidden::Other);
    let (run, _dir) = go_with(ONE, &task, &good(vec![one]));
    stops_with(&run, "Hidden exit code: ");
}

#[test]
fn a_tab_and_an_escape_character_become_spaces_in_the_line() {
    let sim = good(vec![marked("cargo\ttest\u{1b}x", Some(1))]);
    let (run, _dir) = go(ONE, &sim);
    let text = summary(&run, "check");
    let line = first(&text);
    assert!(line.starts_with("Exit code 1: "), "{text:?}");
    assert!(line.contains("`cargo test x`"), "{text:?}");
    assert!(!line.contains(['\t', '\u{1b}']), "{text:?}");
}

#[test]
fn a_task_with_no_test_command_line_gets_no_check() {
    for task in NO_TEST_LINE {
        let sim = good(vec![marked("cargo test", Some(1))]);
        let (run, _dir) = go_with(ONE, task, &sim);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Done, "{task}: {note}");
        assert_eq!(summary(&run, "check"), SAID, "{task}");
    }
}

#[test]
fn a_step_with_no_exit_codes_line_gets_no_check() {
    let sim = good(vec![marked("cargo test", Some(1))]);
    let (run, _dir) = go(PLAIN, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_worker_with_no_trace_data_gets_no_check() {
    let sim = Sim::new(true, SAID, None);
    let (run, _dir) = go(ONE, &sim);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_bad_exit_code_goes_to_the_on_bad_step() {
    let sim = good(vec![marked("cargo test", Some(1))]);
    let (run, _dir) = go(WITH_BAD, &sim);
    assert_eq!(sim.steps(), ["check", "repair"], "{:?}", sim.steps());
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    let text = summary(&run, "check");
    assert!(text.starts_with("Exit code 1: "), "{text}");
}

#[test]
fn a_good_exit_code_does_not_go_to_the_on_bad_step() {
    let sim = good(vec![marked("cargo test", Some(0))]);
    let (run, _dir) = go(WITH_BAD, &sim);
    assert_eq!(sim.steps(), ["check"], "{:?}", sim.steps());
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

#[test]
fn a_fan_part_with_exit_codes_gets_the_check() {
    let sim = good(vec![marked("cargo test", Some(1))]);
    let (run, _dir) = go(FAN, &sim);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let text = summary(&run, "check");
    assert!(text.starts_with("Exit code 1: "), "{text}");
    assert_eq!(summary(&run, "look"), "done");
    let note = &run.state.note;
    assert!(note.contains("check (bad): Exit code 1: "), "{note}");
}

/// A step with the check that goes back to itself after a bad result,
/// as `test_before` of the default sheet.
const AGAIN: &str = r"start: check
steps:
  check: {role: checker, provider: claude, model: m, effort: low, exit_codes: true, on_bad: check, max_tries: 2}
";

/// A simulated checker with a good summary. Each run of the step `check`
/// gives the next list of `lists`.
struct Tries {
    lists: Mutex<Vec<Vec<Shell>>>,
    runs: Mutex<u32>,
}

impl Tries {
    fn new(lists: Vec<Vec<Shell>>) -> Self {
        Self {
            lists: Mutex::new(lists),
            runs: Mutex::default(),
        }
    }

    /// How many times the step `check` ran.
    fn runs(&self) -> u32 {
        *self.runs.lock().unwrap()
    }
}

impl Worker for Tries {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let name = job.step;
        assert!(name == "check" || name == "test_before", "{name}");
        *self.runs.lock().unwrap() += 1;
        let mut lists = self.lists.lock().unwrap();
        let shells = if lists.is_empty() {
            Vec::new()
        } else {
            lists.remove(0)
        };
        let numbers = Numbers {
            shells: Some(shells),
            ..Numbers::default()
        };
        let summary = SAID.to_owned();
        (Ok(Outcome { ok: true, summary }), numbers)
    }
}

/// The sheet `AGAIN` with the step name `test_before` of the default sheet.
const BEFORE: &str = r"start: test_before
steps:
  test_before:
    role: checker
    provider: claude
    model: m
    effort: low
    exit_codes: true
    on_bad: test_before
    max_tries: 2
";

/// Runs the sheet `AGAIN` with `TASK` and the worker `sim`.
fn go_again(sim: &Tries) -> (Run, common::TempDir) {
    go_sheet(AGAIN, sim)
}

/// Runs the sheet `text` with `TASK` and the worker `sim`.
fn go_sheet(text: &str, sim: &Tries) -> (Run, common::TempDir) {
    let dir = common::temp_folder("exit-codes");
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    let mut run = Run::start(dir.join(ID), TASK, &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), sim).unwrap();
    (run, dir)
}

#[test]
fn a_second_try_after_no_test_run_can_give_a_good_step() {
    let lists = vec![Vec::new(), vec![marked("cargo test", Some(0))]];
    let sim = Tries::new(lists);
    let (run, _dir) = go_again(&sim);
    assert_eq!(sim.runs(), 2);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(summary(&run, "check"), SAID);
}

#[test]
fn a_second_try_after_a_hidden_exit_code_can_give_a_good_step() {
    let first_try = vec![marked("cargo test | tail", Some(0))];
    let lists = vec![first_try, vec![marked("cargo test", Some(0))]];
    let sim = Tries::new(lists);
    let (run, _dir) = go_again(&sim);
    assert_eq!(sim.runs(), 2);
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
}

#[test]
fn the_stop_after_the_second_try_names_the_last_result_and_resume() {
    let sim = Tries::new(vec![Vec::new(), Vec::new()]);
    let (run, _dir) = go_again(&sim);
    assert_eq!(sim.runs(), 2);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let note = &run.state.note;
    let head = "Step check reached its maximum of 2 tries. Its last result: ";
    assert!(note.starts_with(head), "{note}");
    assert!(note.contains("Its last result: No test run: "), "{note}");
    assert!(note.contains(RESUME), "{note}");
    // Point 63 cuts the last result at 300 characters, so the cut part
    // can lose `roles/checker.md`.
    assert_eq!(count(note, "codeumbrella resume"), 1, "{note}");
    assert!(count(note, "Next:") <= 1, "{note}");
    assert!(count(note, "roles/checker.md") <= 1, "{note}");
}

#[test]
fn the_last_result_in_the_stop_note_has_300_characters_at_most() {
    let long = "é".repeat(500);
    let sim = Sim::new(false, &long, Some(Vec::new()));
    let (run, _dir) = go(AGAIN, &sim);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let note = &run.state.note;
    let head = "Step check reached its maximum of 2 tries. Its last result: ";
    assert!(note.starts_with(head), "{note}");
    // 300 full characters, not 300 bytes. Each `é` has two bytes.
    assert!(note.contains(&"é".repeat(300)), "{note}");
    assert!(!note.contains(&"é".repeat(301)), "{note}");
    assert!(!note.contains("codeumbrella resume"), "{note}");
}

/// The lists of shell commands that give a fault in the command.
fn fault_lists() -> Vec<Vec<Shell>> {
    let mut lists = vec![
        Vec::new(),
        vec![marked("cargo test | tail -n 5", Some(0))],
        vec![hidden("cargo test", Some(0), Hidden::Other)],
    ];
    for code in FAULT_CODES {
        lists.push(vec![marked("cargo test", Some(code))]);
    }
    lists
}

#[test]
fn the_shown_part_of_the_stop_note_at_max_tries_holds_says_yes() {
    for sheet in [AGAIN, BEFORE] {
        for shells in fault_lists() {
            let sim = Tries::new(vec![shells.clone(), shells]);
            let (run, _dir) = go_sheet(sheet, &sim);
            assert_eq!(sim.runs(), 2);
            let note = &run.state.note;
            assert_eq!(run.state.status, Status::Stopped, "{note}");
            let shown = shown(note);
            assert!(shown.contains(RESUME), "{shown}");
            assert!(shown.contains("says yes."), "{shown}");
        }
    }
}

#[test]
fn the_shown_part_of_each_fault_note_holds_says_yes() {
    for sheet in [ONE, LONG_NAME] {
        for shells in fault_lists() {
            let (run, _dir) = go(sheet, &good(shells));
            let note = &run.state.note;
            assert_eq!(run.state.status, Status::Stopped, "{note}");
            let shown = shown(note);
            assert!(shown.contains(RESUME), "{shown}");
            assert!(shown.contains("says yes."), "{shown}");
        }
    }
}

#[test]
fn the_stop_after_two_bad_exit_codes_names_the_last_exit_code() {
    let one = vec![marked("cargo test", Some(1))];
    let two = vec![marked("cargo test --doc", Some(2))];
    let sim = Tries::new(vec![one, two]);
    let (run, _dir) = go_again(&sim);
    assert_eq!(sim.runs(), 2);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    let note = &run.state.note;
    assert!(note.contains("Its last result: Exit code 2: "), "{note}");
    assert!(note.contains("`cargo test --doc`"), "{note}");
    assert!(!note.contains("codeumbrella resume"), "{note}");
    assert!(!note.contains("Next:"), "{note}");
}

#[test]
fn the_step_inspect_gets_no_check() {
    let sim = good(vec![marked("cargo test", Some(1))]);
    let (run, _dir) = go(INSPECTED, &sim);
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(sim.steps(), ["check", "inspect"], "{:?}", sim.steps());
    let path = run.dir.join("inspector.jsonl");
    let text = fs::read_to_string(path).unwrap();
    let line: Value = serde_json::from_str(text.trim()).unwrap();
    assert_eq!(line["line"], INSPECT_LINE, "{line}");
    assert_eq!(line["result"], "for the person", "{line}");
    assert_eq!(run.state.inspector, INSPECT_LINE);
}
