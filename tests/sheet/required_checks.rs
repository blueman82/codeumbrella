//! Tests of the step `required_checks`. It runs each proposed test with a
//! good input and a bad input. The runner is simulated. The tests run the
//! commands of the default sheet. No network and no AI.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::time::Duration;
use std::{fs, thread};

/// The new step.
const STEP: &str = "required_checks";

/// The run folder from the project folder.
const RUN: &str = ".codeumbrella/runs/run-1";

/// The folder of the results of the step.
const RESULTS: &str = ".codeumbrella/runs/run-1/required-checks";

/// The paper `tests` of the run.
const PAPER: &str = ".codeumbrella/runs/run-1/papers/tests";

/// The list of the person.
const LIST: &str = ".codeumbrella/required-checks";

/// A simulated `sleep` for the step. In one start of the runner, its first
/// sleeps are short, and the file `short.txt` has their count. The next sleeps
/// are the usual ones. While the file `hold-clock` is there, the time stands
/// still, but not after the end of the runner.
const SLEEP: &str = r#"#!/bin/sh
s=$(echo .codeumbrella/runs/run-1/required-checks/starts/*.*)
[ "$1" = 1 ] && [ -d "$s" ] || exec /bin/sleep "$@"
i=0
while [ -e hold-clock ] && [ ! -s "$s/code" ] && [ "$i" -lt 12000 ]; do
  /bin/sleep .01
  i=$((i + 1))
done
echo >> "$s/slept"
[ "$(wc -l < "$s/slept")" -gt "$(cat short.txt)" ] || exec /bin/sleep .05
exec /bin/sleep 1
"#;

/// The usual limit for the time of one start.
const LONG: &str = "200";

/// The runner of the person.
const RUNNER: &str = ".codeumbrella/required-check-runner";

/// The sheet of the project.
const SHEET: &str = ".codeumbrella/graph.yaml";

/// The proposed test in the paper.
const TEST: &str = "tests/version.sh";

/// A runner that starts the test with the input and counts its starts.
const PLAIN: &str = r#"#!/bin/sh
echo start >> starts.txt
exec sh "$2/$3" "$4"
"#;

/// A correct test. It refuses a version that starts with 9.
const CORRECT: &str = r#"case $(cat "$1") in
  9*) echo "the version is above the maximum"; exit 1 ;;
esac
"#;

/// A test that refuses the bad input with the text `PRINTED`.
const PRINTS: &str = r#"case $(cat "$1") in
  9*) echo 'PRINTED' >&2; exit 1 ;;
esac
"#;

/// A test that accepts each input.
const ACCEPTS: &str = "exit 0\n";

/// A test that refuses each input.
const REFUSES: &str = "echo above the maximum\nexit 1\n";

/// The line of a good check.
const GOOD_LINE: &str = "Required check version: accepts the good input, \
     refuses the bad input with the expected error.";

/// The report for a test that accepts the bad input.
const ACCEPTED: &str = "Required check version, bad input: the test accepted it.";

/// Outputs of the step. `LINE` is the line of the check. With no `LINE`, each
/// text is the result of the step before.
const OUTPUTS: [&str; 7] = [
    "LINE\nlooked\nNot complete: a\nMerged commit: 12",
    "Not complete: a",
    "Not complete: a\nLINE\n\nBase commit: 1\nNot complete: b",
    "Not complete: a\nLINE\nOutdated test: b",
    "Merged commit: 12\nLINE\nNot complete: a\n\nBase commit: 1",
    "Merged commit: 12\nOutdated test: a | b\nOutdated test: c\nLINE",
    "Merged commit: 12\nOutdated test: a\nLINE\n5%s \\n\nOutdated test: b",
];

/// The status shows this count of characters of a question note. The start
/// with the task and the run id is not in the count.
const NOTE_CHARS: usize = 300;

/// Faults of the setup. Each line has a word of the message and a command.
/// The command makes the fault in the folder `.codeumbrella`.
const FAULTS: &str = r#"required-checks | rm -r required-checks
required-checks | rm -r required-checks/version
required-checks | mv required-checks list; ln -s list required-checks
version/test | rm required-checks/version/test
version/good | rm required-checks/version/good
version/bad | rm required-checks/version/bad
version/error | rm required-checks/version/error
version/test | : > required-checks/version/test
version/error | : > required-checks/version/error
version/error | echo > required-checks/version/error
version/error | printf 'one\ntwo\n' > required-checks/version/error
version/test | printf 'tests/version.sh\nb\n' > required-checks/version/test
version/more | : > required-checks/version/more
more | : > required-checks/more
version/good | cd required-checks/version; rm good; mkdir good
version/good | cd required-checks/version; mv good ../../g; ln -s ../../g good
version/bad | ln required-checks/version/bad second
other | mv required-checks/version other; ln -s ../other required-checks/other
version/test | echo tests/none.sh > required-checks/version/test
version/test | echo ../tests/tests/version.sh > required-checks/version/test
version/test | echo "$PWD/graph.yaml" > required-checks/version/test
version/test | echo tests > required-checks/version/test
tests/link | ln -s version.sh runs/run-1/papers/tests/tests/link
tests/ | cd runs/run-1/papers/tests/tests; ln version.sh hard
tests | cd runs/run-1/papers/tests; : > "$(printf 'a\nb')"
tests | cd runs/run-1/papers/tests; n=$(printf 'a\nb'); mkdir "$n"; : > "$n/c"
required-check-runner | rm required-check-runner
required-check-runner | chmod 644 required-check-runner
required-check-runner | mv required-check-runner r; ln -s r required-check-runner
required-check-runner | ln required-check-runner second
log.jsonl | rm runs/run-1/log.jsonl"#;

/// Changes after the first start, in the layout of `FAULTS`.
const CHANGES: &str = r"version/bad | echo 9.1 > required-checks/version/bad
version/good | printf 2.5 > required-checks/version/good
version/error | echo above the > required-checks/version/error
version/test | echo tests/second.sh > required-checks/version/test
required-check-runner | echo '# more' >> required-check-runner
graph.yaml | echo '# more' >> graph.yaml
other | cp -R required-checks/version required-checks/other
other | rm -r required-checks/other";

/// Changes of a sheet that is a link to `sheet.yaml` in the project folder.
/// First the text changes. Then the link goes to a file with the same text.
/// Then a plain file with that text comes in the position of the link.
const LINK_CHANGES: [&str; 3] = [
    "echo '# more' >> ../sheet.yaml",
    "cp ../sheet.yaml ../copy.yaml; ln -sf ../copy.yaml graph.yaml",
    "rm graph.yaml; cp ../copy.yaml graph.yaml",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Writes a file and makes its folder.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes the runner of the person.
fn put_runner(dir: &Path, text: &str) {
    let path = dir.join(RUNNER);
    put(&path, text);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, mode).unwrap();
}

/// Writes the proposed test into the paper.
fn put_test(dir: &Path, text: &str) {
    put(&dir.join(PAPER).join(TEST), text);
}

/// Adds one required check to the list.
fn add_check(dir: &Path, name: &str) {
    let check = dir.join(LIST).join(name);
    put(&check.join("test"), &format!("{TEST}\n"));
    put(&check.join("good"), "2.5\n");
    put(&check.join("bad"), "9.0\n");
    put(&check.join("error"), "above the maximum\n");
}

/// Writes the sheet, the list and the runner of the person.
fn put_person_files(dir: &Path) {
    let sheet = fs::read_to_string(root().join("graph.example.yaml"));
    put(&dir.join(SHEET), &sheet.unwrap());
    add_check(dir, "version");
    put_runner(dir, PLAIN);
}

/// A project with one required check, a correct test and a run.
fn project() -> common::TempDir {
    let dir = common::temp_folder("required");
    put_person_files(&dir);
    put_test(&dir, CORRECT);
    put(&dir.join(PAPER).join("README.md"), "how\n");
    put(&dir.join(RUN).join("papers/spec/spec.md"), "the spec\n");
    put(&dir.join("typed.txt"), "typed\n");
    put(&dir.join("short.txt"), "14\n");
    fs::create_dir(dir.join("bin")).unwrap();
    common::put_tool(&dir.join("bin"), "sleep", SLEEP);
    write_log(&dir, &[entry("ste_check_plan", true, "looked")]);
    dir
}

/// One line of a run log, with the layout of the log.
fn entry(name: &str, ok: bool, summary: &str) -> String {
    let line = json!({
        "ok": ok,
        "seconds": 1,
        "step": name,
        "summary": summary,
        "time": "2026-12-26T10:00:00Z"
    });
    line.to_string()
}

/// Writes the log of the run.
fn write_log(dir: &Path, log: &[String]) {
    let text = log.join("\n") + "\n";
    put(&dir.join(RUN).join("log.jsonl"), &text);
}

/// The commands of a step, as the supervisor starts them. For a person
/// step, these are the commands of `skip_if`.
fn commands(name: &str) -> Vec<Vec<String>> {
    let graph = common::default_sheet();
    let step = graph.step(name).unwrap();
    let mut found = Vec::new();
    for words in step.run.iter().chain(&step.skip_if) {
        let words = words.iter().map(|w| w.replace("{run}", "run-1"));
        found.push(words.collect());
    }
    found
}

/// Makes a command of its words, in the project folder.
fn command(dir: &Path, words: &[String]) -> Command {
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    let path = std::env::var("PATH").unwrap();
    command.env("PATH", format!("{}/bin:{path}", dir.display()));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

/// Runs one command. Its input is the file `typed.txt`.
fn start(dir: &Path, words: &[String]) -> Output {
    let typed = fs::File::open(dir.join("typed.txt")).unwrap();
    command(dir, words).stdin(typed).output().unwrap()
}

/// Puts limits for one start into the last two words of the step.
fn set_limits(words: &mut [String], seconds: &str, bytes: &str) {
    let count = words.len();
    seconds.clone_into(&mut words[count - 2]);
    bytes.clone_into(&mut words[count - 1]);
}

/// The one command of the new step.
fn step_words() -> Vec<String> {
    let words = commands(STEP).remove(0);
    assert_eq!(words[0], "sh");
    words
}

/// Runs the new step with these limits for one start.
fn check_with(dir: &Path, seconds: &str, bytes: &str) -> Output {
    let mut words = step_words();
    set_limits(&mut words, seconds, bytes);
    start(dir, &words)
}

/// Runs the new step with a different shell.
fn check_on(dir: &Path, shell: &str) -> Output {
    let mut words = step_words();
    set_limits(&mut words, LONG, "100000");
    shell.clone_into(&mut words[0]);
    start(dir, &words)
}

/// Runs the new step with limits that no usual start gets to.
fn check(dir: &Path) -> Output {
    check_with(dir, LONG, "100000")
}

/// Runs a shell text in the folder `.codeumbrella`.
fn shell(dir: &Path, text: &str) {
    let mut command = Command::new("sh");
    command.args(["-euc", text]);
    command.current_dir(dir.join(".codeumbrella"));
    let out = command.output().unwrap();
    assert!(out.status.success(), "{text}: {out:?}");
}

/// Checks the exit code and the text. A good result has its text in the
/// output, and a bad one in the error output. Gives that text.
#[track_caller]
fn ends(out: &Output, code: i32, wanted: &[&str]) -> String {
    let error = String::from_utf8_lossy(&out.stderr);
    let good = String::from_utf8_lossy(&out.stdout);
    let found = out.status.code();
    assert_eq!(found, Some(code), "{good}\n{error}");
    let text = if code == 0 { good } else { error };
    for word in wanted {
        assert!(text.contains(word), "no {word}: {text}");
    }
    text.into_owned()
}

/// Checks that the run has no good result of the step.
#[track_caller]
fn no_good_result(dir: &Path) {
    let good = dir.join(RESULTS).join("good");
    assert!(!good.exists(), "a good result stays");
}

/// The names in the folder of the results.
fn results(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for item in fs::read_dir(dir.join(RESULTS)).unwrap() {
        let name = item.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

/// Reads a file of the project folder. With no file, the text is empty.
fn text(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_default()
}

/// The two parts of a line in `FAULTS` and `CHANGES`.
fn parts(line: &str) -> (&str, &str) {
    line.split_once(" | ").unwrap()
}

// ---------------------------------------------------------------------
// The default sheet
// ---------------------------------------------------------------------

#[test]
fn the_step_is_in_the_sheet_and_no_step_goes_to_it() {
    let graph = common::default_sheet();
    let step = graph.step(STEP).unwrap();
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("look_at_tests"));
    assert_eq!(step.on_bad.as_deref(), Some("plan"));
    assert_eq!(step.on_bad_exit, Some(1));
    assert_eq!(step.run.len(), 1);
    let words = &step.run[0];
    assert_eq!(words[words.len() - 2..], ["600", "1000000"]);
    for (name, other) in &graph.steps {
        let to = Some(STEP.to_owned());
        let goes = [&other.next, &other.on_bad].contains(&&to);
        assert!(!goes, "{name}");
    }
    let inspector = graph.inspector.as_ref().unwrap();
    let list = &inspector.no_start;
    assert!(list.iter().any(|s| s == STEP), "{list:?}");
}

// ---------------------------------------------------------------------
// The results of a test
// ---------------------------------------------------------------------

#[test]
fn a_correct_test_gives_a_line_and_then_the_result_before() {
    let dir = project();
    // A backslash and a percent sign also stay as they are.
    let before = "looked at a\\new\\table, 5%s\n\nBase commit: 1234567";
    let mut log = vec![
        entry("ste_check_plan", true, "an earlier one"),
        entry("ste_check_plan", true, before),
    ];
    write_log(&dir, &log);
    let said = ends(&check(&dir), 0, &[]);
    assert_eq!(said.trim(), format!("{GOOD_LINE}\n{before}"));
    assert_eq!(text(&dir, "starts.txt"), "start\nstart\n");
    assert_eq!(results(&dir), ["good", "hashes"]);
    // With no text before, the line is the full output.
    log.push(entry("ste_check_plan", true, ""));
    write_log(&dir, &log);
    let said = ends(&check(&dir), 0, &[]);
    assert_eq!(said.trim(), GOOD_LINE);
}

/// The first line of some results has a meaning for the chat, so it stays the
/// first line. The proof of a merge stays in one part.
#[test]
fn the_line_of_a_check_comes_after_a_first_line_with_a_meaning() {
    let dir = project();
    for output in OUTPUTS {
        // An output with no `LINE` is for a result with one line.
        let one_line = format!("{output}\nLINE");
        let output = if output.contains("LINE") {
            output
        } else {
            one_line.as_str()
        };
        let mut before: Vec<&str> = output.lines().collect();
        before.retain(|line| *line != "LINE");
        let before = before.join("\n");
        write_log(&dir, &[entry("ste_check_plan", true, &before)]);
        let said = ends(&check(&dir), 0, &[]);
        assert_eq!(said.trim(), output.replace("LINE", GOOD_LINE));
    }
}

#[test]
fn the_lines_of_two_checks_stay_together() {
    let dir = project();
    add_check(&dir, "other");
    let lines = GOOD_LINE.replace("version", "other") + "\n" + GOOD_LINE;
    let cases = [
        ("looked\nmore", format!("{lines}\nlooked\nmore")),
        (
            "Not complete: a\nlooked",
            format!("Not complete: a\n{lines}\nlooked"),
        ),
    ];
    for (before, want) in cases {
        write_log(&dir, &[entry("ste_check_plan", true, before)]);
        let said = ends(&check(&dir), 0, &[]);
        assert_eq!(said.trim(), want);
    }
}

#[test]
fn an_incorrect_test_gives_exit_1_and_a_report() {
    let refused = "Required check version, good input: the test refused it.";
    let other = "Required check version, bad input: \
         the test refused it with a different error.";
    let different = PRINTS.replace("PRINTED", "no such file");
    let cases = [
        (ACCEPTS, ACCEPTED),
        (REFUSES, refused),
        (different.as_str(), other),
    ];
    for (test, report) in cases {
        let dir = project();
        put_test(&dir, test);
        put(&dir.join(RESULTS).join("good"), "of before\n");
        let said = ends(&check(&dir), 1, &[report]);
        no_good_result(&dir);
        if report == other {
            assert!(said.contains("above the maximum"), "{said}");
            assert!(said.contains("no such file"), "{said}");
        }
    }
}

#[test]
fn the_report_has_only_the_end_of_a_long_output() {
    let dir = project();
    let long = "x".repeat(5000) + " THE END";
    put_test(&dir, &PRINTS.replace("PRINTED", &long));
    let said = ends(&check(&dir), 1, &["THE END"]);
    let count = said.matches('x').count();
    assert!((1..=1100).contains(&count), "{count}");
}

#[test]
fn the_expected_error_is_plain_text() {
    let cases = [
        ("a.c", "abc", 1),
        ("a.c", "xa.cx", 0),
        ("-v", "a -v b", 0),
        ("[", "a [ b", 0),
        ("$(touch ran)", "a $(touch ran) b", 0),
    ];
    for (error, printed, code) in cases {
        let dir = project();
        put(&dir.join(LIST).join("version/error"), error);
        put_test(&dir, &PRINTS.replace("PRINTED", printed));
        ends(&check(&dir), code, &["Required check version"]);
        assert!(!dir.join("ran").exists(), "{error}");
    }
}

#[test]
fn each_bad_check_is_in_the_report_and_one_good_check_is_not_sufficient() {
    let dir = project();
    put_test(&dir, ACCEPTS);
    add_check(&dir, "other");
    let second = ACCEPTED.replace("version", "other");
    ends(&check(&dir), 1, &[ACCEPTED, &second]);

    let dir = project();
    put_test(&dir, ACCEPTS);
    add_check(&dir, "z");
    put(&dir.join(LIST).join("z/test"), "tests/z.sh\n");
    put(&dir.join(PAPER).join("tests/z.sh"), CORRECT);
    ends(&check(&dir), 1, &[ACCEPTED]);
    no_good_result(&dir);
}

// ---------------------------------------------------------------------
// The faults of the setup
// ---------------------------------------------------------------------

#[test]
fn a_fault_of_the_setup_gives_exit_2_and_starts_no_runner() {
    for line in FAULTS.lines() {
        let (word, change) = parts(line);
        let dir = project();
        put(&dir.join(RESULTS).join("good"), "of before\n");
        shell(&dir, change);
        let out = check(&dir);
        assert_eq!(out.status.code(), Some(2), "{line}: {out:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(word), "{line}: {error}");
        assert_eq!(text(&dir, "starts.txt"), "", "{line}");
        no_good_result(&dir);
        // The person can correct the fault, so no hash stays.
        let hashes = dir.join(RESULTS).join("hashes");
        assert!(!hashes.exists(), "{line}");
    }
}

#[test]
fn a_corrected_fault_of_the_setup_gives_a_good_result() {
    let dir = project();
    let error = dir.join(LIST).join("version/error");
    fs::remove_file(&error).unwrap();
    ends(&check(&dir), 2, &["version/error"]);
    put(&error, "above the maximum\n");
    ends(&check(&dir), 0, &[GOOD_LINE]);
}

/// The step cannot make a folder or a file in the run folder. That is a
/// fault of the setup, so the planner must not get it.
#[test]
fn a_run_folder_with_no_write_right_gives_exit_2() {
    let locks = "chmod 500 runs/run-1
mkdir runs/run-1/required-checks; chmod 500 runs/run-1/required-checks";
    for lock in locks.lines() {
        let dir = project();
        shell(&dir, lock);
        let out = check(&dir);
        // The test gives the right back, so its own folder can go.
        shell(&dir, "chmod -R u+w runs");
        let error = ends(&out, 2, &[]);
        assert!(!error.trim().is_empty(), "{lock}: no text");
        assert_eq!(text(&dir, "starts.txt"), "", "{lock}");
        no_good_result(&dir);
    }
}

#[test]
fn a_name_in_the_list_starts_no_command() {
    let names = [
        "a$(touch ran)",
        "a`touch ran`",
        "a;touch ran",
        "a b",
        "a\nb",
        "-a",
        ".a",
    ];
    for name in names {
        let dir = project();
        add_check(&dir, name);
        ends(&check(&dir), 2, &["required-checks"]);
        assert!(!dir.join("ran").exists(), "{name}");
        assert_eq!(text(&dir, "starts.txt"), "", "{name}");
    }
    let dir = project();
    let test = dir.join(LIST).join("version/test");
    put(&test, "$(touch ran)\n");
    ends(&check(&dir), 2, &["version/test"]);
    assert!(!dir.join("ran").exists());
}

#[test]
fn a_runner_fault_is_not_a_result_of_the_test() {
    let runners = [
        "#!/bin/sh\necho broke >&2\nexit 2\n",
        "#!/bin/sh\necho broke >&2\nexit 101\n",
        "#!/bin/sh\necho broke >&2\nexit 126\n",
        "#!/bin/sh\necho broke >&2\nexit 127\n",
        "#!/bin/sh\necho broke >&2\nkill -9 $$\n",
    ];
    for runner in runners {
        let dir = project();
        put_runner(&dir, runner);
        ends(&check(&dir), 2, &["version", "good input", "broke"]);
        no_good_result(&dir);
    }
    let dir = project();
    put_runner(&dir, "#!/no/such/tool\n");
    ends(&check(&dir), 2, &["version"]);
}

/// A runner that is good for the good input. For the bad input it prints
/// the expected error, and `END` is its last command.
const BAD_ONLY: &str = r#"#!/bin/sh
grep -q 9 "$4" || exit 0
echo above the maximum
END
"#;

#[test]
fn a_runner_fault_with_the_expected_error_is_not_proof() {
    let ends_of_runner = "exit 2\nexit 101\nexit 126\nexit 127\nkill -9 $$";
    for end in ends_of_runner.lines() {
        let dir = project();
        put_runner(&dir, &BAD_ONLY.replace("END", end));
        let wanted = ["version", "bad input", "above the maximum"];
        ends(&check(&dir), 2, &wanted);
        no_good_result(&dir);
    }
    // With exit code 1, the same runner gives proof.
    let dir = project();
    put_runner(&dir, &BAD_ONLY.replace("END", "exit 1"));
    ends(&check(&dir), 0, &[GOOD_LINE]);
}

#[test]
fn a_fault_wins_over_a_bad_test() {
    let dir = project();
    put_test(&dir, ACCEPTS);
    add_check(&dir, "z");
    put(&dir.join(LIST).join("z/test"), "tests/z.sh\n");
    put(&dir.join(PAPER).join("tests/z.sh"), "exit 5\n");
    ends(&check(&dir), 2, &["z"]);
}

// ---------------------------------------------------------------------
// The limits and the clean-up
// ---------------------------------------------------------------------

/// Commands that start the time and then work for 600 seconds. They end
/// sooner when the folder of the test goes away.
const HANG: &str = "rm hold-clock
i=0
while [ -e typed.txt ] && [ $i -lt 6000 ]; do sleep .1; i=$((i + 1)); done";

/// A runner with a child that ignores the first signal. The child writes a
/// tick each 0.1 seconds. `END` is the last command of the runner.
const TICKS: &str = r"#!/bin/sh
(
  trap '' TERM
  i=0
  while [ -e typed.txt ] && [ $i -lt 6000 ]; do
    echo tick >> ticks.txt
    sleep .1
    i=$((i + 1))
  done
) > /dev/null 2>&1 &
i=0
while [ -e typed.txt ] && [ ! -e ticks.txt ] && [ $i -lt 180000 ]; do sleep .01; i=$((i + 1)); done
END
";

/// Checks that no child of the runner writes a tick in the time of 5 ticks.
#[track_caller]
fn no_more_ticks(dir: &Path) {
    let before = text(dir, "ticks.txt");
    assert!(before.contains("tick"), "the child did not start");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(text(dir, "ticks.txt"), before, "a child stays");
}

#[test]
fn a_time_limit_stops_the_run_and_no_child_stays() {
    let dir = project();
    put_runner(&dir, &TICKS.replace("END", HANG));
    put(&dir.join("hold-clock"), "");
    let out = check_with(&dir, "3", "100000");
    no_more_ticks(&dir);
    ends(&out, 2, &["version", "good input", "time limit"]);
    no_good_result(&dir);
    assert_eq!(results(&dir), ["hashes"]);
}

#[test]
fn no_child_of_a_good_runner_stays() {
    let dir = project();
    let end = r#"exec sh "$2/$3" "$4""#;
    put_runner(&dir, &TICKS.replace("END", end));
    let out = check(&dir);
    no_more_ticks(&dir);
    ends(&out, 0, &[GOOD_LINE]);
}

#[test]
fn no_child_stays_after_the_output_limit_or_a_runner_fault() {
    let cases = [
        ("yes above | head -c 3000000", "output limit"),
        ("echo broke; exit 5", "broke"),
    ];
    for (end, word) in cases {
        let dir = project();
        put_runner(&dir, &TICKS.replace("END", end));
        let out = check_with(&dir, LONG, "1000");
        no_more_ticks(&dir);
        ends(&out, 2, &["version", "good input", word]);
        no_good_result(&dir);
    }
}

/// The path of the shell `dash`.
fn dash() -> &'static str {
    let places = ["/bin/dash", "/usr/bin/dash"];
    let mut found = places.into_iter().filter(|p| Path::new(p).exists());
    found.next().expect("no dash on this computer")
}

/// With no terminal, some versions of `dash` make no process group. The
/// step then refuses the shell. With a different version, the step works.
#[test]
fn a_shell_with_no_process_group_starts_no_runner() {
    // On a terminal, `dash` can stop the other tests, so it does not run.
    if fs::File::open("/dev/tty").is_ok() {
        assert!(std::env::var_os("CI").is_none(), "CI has a terminal");
        let line = "not run: the test of dash, because a terminal is there";
        writeln!(std::io::stderr(), "{line}").unwrap();
        return;
    }
    let dir = project();
    let end = r#"echo start >> starts.txt; exec sh "$2/$3" "$4""#;
    put_runner(&dir, &TICKS.replace("END", end));
    let out = check_on(&dir, dash());
    if out.status.success() {
        no_more_ticks(&dir);
        ends(&out, 0, &[GOOD_LINE]);
        return;
    }
    ends(&out, 2, &["process group", "bash"]);
    assert_eq!(text(&dir, "starts.txt"), "");
    assert_eq!(text(&dir, "ticks.txt"), "");
    no_good_result(&dir);
    let hashes = dir.join(RESULTS).join("hashes");
    assert!(!hashes.exists(), "a hash stays");
    // The solution in the error text works.
    let out = check_on(&dir, "bash");
    no_more_ticks(&dir);
    ends(&out, 0, &[GOOD_LINE]);
}

#[test]
fn a_runner_can_clean_up_at_the_time_limit() {
    let dir = project();
    let runner = r"#!/bin/sh
trap 'echo yes > cleaned.txt; kill $!; exit 1' TERM
sleep 600 &
rm hold-clock
wait
";
    put_runner(&dir, runner);
    put(&dir.join("hold-clock"), "");
    // After the time limit, the runner has the usual time for its clean-up.
    put(&dir.join("short.txt"), "3\n");
    ends(&check_with(&dir, "3", "100000"), 2, &["time limit"]);
    assert_eq!(text(&dir, "cleaned.txt"), "yes\n");
}

#[test]
fn a_large_output_stops_the_run() {
    let dir = project();
    put_runner(&dir, "#!/bin/sh\nyes above | head -c 3000000\n");
    let out = check_with(&dir, LONG, "1000");
    ends(&out, 2, &["version", "good input", "output limit"]);
    no_good_result(&dir);
    assert_eq!(results(&dir), ["hashes"]);
}

#[test]
fn the_limits_are_also_for_the_bad_input() {
    let dir = project();
    put_runner(&dir, &BAD_ONLY.replace("END", HANG));
    put(&dir.join("hold-clock"), "");
    let out = check_with(&dir, "3", "100000");
    ends(&out, 2, &["version", "bad input", "time limit"]);
    no_good_result(&dir);

    let dir = project();
    let end = "yes above | head -c 3000000\nexit 1";
    put_runner(&dir, &BAD_ONLY.replace("END", end));
    let out = check_with(&dir, LONG, "1000");
    ends(&out, 2, &["version", "bad input", "output limit"]);
    no_good_result(&dir);
}

/// The runner looks for a file that is larger than the limit and one byte.
/// The step can keep the output in its results or in the temp folder.
#[test]
fn the_step_keeps_no_more_output_than_the_limit() {
    let dir = project();
    let runner = r#"#!/bin/sh
yes above | head -c 3000000
find "$TMPDIR" .codeumbrella/runs -type f -size +100001c > big.txt
"#;
    put_runner(&dir, runner);
    fs::create_dir(dir.join("tmp")).unwrap();
    let mut words = step_words();
    set_limits(&mut words, LONG, "100000");
    let mut step = command(&dir, &words);
    step.env("TMPDIR", dir.join("tmp")).stdin(Stdio::null());
    let out = step.output().unwrap();
    ends(&out, 2, &["version", "good input", "output limit"]);
    assert_eq!(text(&dir, "big.txt"), "", "the step keeps too much");
}

#[test]
fn a_bad_clean_up_stops_the_run() {
    let dir = project();
    let runner = r#"#!/bin/sh
mkdir "$5/locked"
: > "$5/locked/file"
chmod 500 "$5/locked"
"#;
    put_runner(&dir, runner);
    let out = check(&dir);
    // The test gives the right back, so its own folder can go.
    shell(&dir, "chmod -R u+w runs");
    ends(&out, 2, &["version", "clean-up"]);
    no_good_result(&dir);
}

#[test]
fn a_second_start_after_a_kill_is_good() {
    let dir = project();
    // The second start lets the first runner go, and waits for its end.
    let runner = r#"#!/bin/sh
echo start >> starts.txt
wait_until() {
  i=0
  until "$@" || [ $i -ge 6000 ]; do sleep .1; i=$((i + 1)); done
}
if [ -e second.txt ] && [ -e hold.txt ]; then
  rm hold.txt
  wait_until [ -e ended.txt ]
  # Time for the shell that started the first runner to write its result.
  sleep 2
fi
wait_until [ ! -e hold.txt ]
sh "$2/$3" "$4"
code=$?
echo > ended.txt
exit $code
"#;
    put_runner(&dir, runner);
    ends(&check(&dir), 0, &[GOOD_LINE]);
    fs::remove_file(dir.join("starts.txt")).unwrap();
    put(&dir.join("hold.txt"), "hold\n");
    let words = step_words();
    let mut step = command(&dir, &words);
    step.stdin(Stdio::null()).stdout(Stdio::null());
    let mut child = step.stderr(Stdio::null()).spawn().unwrap();
    common::wait_for(
        common::SILENCE,
        "the start of the runner",
        || 0,
        || dir.join("starts.txt").exists(),
    );
    child.kill().unwrap();
    child.wait().unwrap();
    // The good result of the first start does not stay.
    no_good_result(&dir);
    // The first runner is still there.
    fs::remove_file(dir.join("ended.txt")).unwrap();
    put(&dir.join("second.txt"), "");
    ends(&check(&dir), 0, &[GOOD_LINE]);
    assert_eq!(results(&dir), ["good", "hashes"]);
}

// ---------------------------------------------------------------------
// What the runner gets
// ---------------------------------------------------------------------

#[test]
fn each_start_gets_the_same_test_files_and_a_new_scratch_folder() {
    let dir = project();
    let runner = r#"#!/bin/sh
echo "$# $1 $3 ${4##*/}" >> words.txt
cat >> typed-got.txt
pwd -P >> places.txt
cat "$2/$3" >> tests.txt
ls -A "$5" >> scratch.txt
echo "$5" >> folders.txt
echo "$2" >> folders.txt
echo "$4" >> folders.txt
: > "$5/file"
sh "$2/$3" "$4"
code=$?
echo changed > "$2/$3"
echo changed > "$2/new-file"
exit $code
"#;
    put_runner(&dir, runner);
    ends(&check(&dir), 0, &[GOOD_LINE]);
    assert_eq!(text(&dir, "tests.txt"), CORRECT.repeat(2));
    assert_eq!(text(&dir, "scratch.txt"), "");
    assert_eq!(text(&dir, "typed-got.txt"), "");
    let place = format!("{}\n", dir.display());
    assert_eq!(text(&dir, "places.txt"), place.repeat(2));
    // The words are the same for the two inputs.
    let words = text(&dir, "words.txt");
    let words: Vec<&str> = words.lines().collect();
    assert_eq!(words.len(), 2, "{words:?}");
    assert_eq!(words[0], words[1]);
    let first = format!("5 run-1 {TEST} ");
    assert!(words[0].starts_with(&first), "{words:?}");
    // Each path is a full one. The two starts have different folders.
    let folders = text(&dir, "folders.txt");
    let folders: Vec<&str> = folders.lines().collect();
    assert_eq!(folders.len(), 6, "{folders:?}");
    assert!(folders.iter().all(|f| f.starts_with('/')));
    assert_ne!(folders[0], folders[3]);
    // The paper did not change.
    let paper = dir.join(PAPER);
    let test = fs::read_to_string(paper.join(TEST)).unwrap();
    assert_eq!(test, CORRECT);
    assert!(!paper.join("new-file").exists());
}

#[test]
fn an_input_goes_to_the_runner_with_no_change() {
    let runner = r#"#!/bin/sh
cat "$4" >> got.txt
if cmp -s "$4" .codeumbrella/required-checks/version/bad; then
  echo above the maximum
  exit 1
fi
"#;
    let odd: &[u8] = b" \0\xff\xfe$(touch ran)`touch ran`\\n\"'*\r\n\n\n";
    let json: &[u8] = b"{\"a\": NaN, \"a\": true, \"b\": 1}";
    let empty: &[u8] = b"";
    for (good, bad) in [(odd, json), (json, odd), (empty, odd)] {
        let dir = project();
        put_runner(&dir, runner);
        let check_folder = dir.join(LIST).join("version");
        fs::write(check_folder.join("good"), good).unwrap();
        fs::write(check_folder.join("bad"), bad).unwrap();
        ends(&check(&dir), 0, &[GOOD_LINE]);
        let got = fs::read(dir.join("got.txt")).unwrap();
        assert_eq!(got, [good, bad].concat());
        assert!(!dir.join("ran").exists());
    }
}

// ---------------------------------------------------------------------
// The files stay the same for the full run
// ---------------------------------------------------------------------

#[test]
fn a_changed_file_of_the_person_stops_the_run() {
    let dir = project();
    // One of the changes selects this second test.
    put(&dir.join(PAPER).join("tests/second.sh"), CORRECT);
    ends(&check(&dir), 0, &[GOOD_LINE]);
    for line in CHANGES.lines() {
        let (word, change) = parts(line);
        let starts = text(&dir, "starts.txt");
        shell(&dir, change);
        // A second start does not accept the change.
        for _ in 0..2 {
            ends(&check(&dir), 2, &[word, "hashes"]);
            assert_eq!(text(&dir, "starts.txt"), starts, "{line}");
            no_good_result(&dir);
        }
        // The person accepts the change.
        fs::remove_file(dir.join(RESULTS).join("hashes")).unwrap();
        ends(&check(&dir), 0, &[GOOD_LINE]);
    }
}

/// Makes the sheet a link to `sheet.yaml` in the project folder.
fn link_sheet(dir: &Path) {
    shell(dir, "mv graph.yaml ../sheet.yaml");
    shell(dir, "ln -s ../sheet.yaml graph.yaml");
}

#[test]
fn a_change_of_a_linked_sheet_stops_the_run() {
    let dir = project();
    link_sheet(&dir);
    ends(&check(&dir), 0, &[GOOD_LINE]);
    // With no change, a second start is good.
    ends(&check(&dir), 0, &[GOOD_LINE]);
    for change in LINK_CHANGES {
        let starts = text(&dir, "starts.txt");
        shell(&dir, change);
        ends(&check(&dir), 2, &["graph.yaml", "hashes"]);
        assert_eq!(text(&dir, "starts.txt"), starts, "{change}");
        no_good_result(&dir);
        // The person accepts the change.
        fs::remove_file(dir.join(RESULTS).join("hashes")).unwrap();
        ends(&check(&dir), 0, &[GOOD_LINE]);
    }
}

#[test]
fn a_changed_file_after_a_bad_result_also_stops_the_run() {
    let dir = project();
    put_test(&dir, ACCEPTS);
    ends(&check(&dir), 1, &[ACCEPTED]);
    shell(&dir, "echo 9.1 > required-checks/version/bad");
    ends(&check(&dir), 2, &["version/bad"]);
    // A corrected paper test is no change of a file of the person.
    shell(&dir, "echo 9.0 > required-checks/version/bad");
    put_test(&dir, CORRECT);
    ends(&check(&dir), 0, &[GOOD_LINE]);
}

// ---------------------------------------------------------------------
// The second look after the yes
// ---------------------------------------------------------------------

/// Runs the actual `git` in the work copy.
fn git(dir: &Path, args: &[&str]) {
    let mut words = vec!["git", "-C", ".codeumbrella/runs/run-1/work"];
    words.extend(["-c", "user.name=t", "-c", "user.email=t@t"]);
    words.extend(args);
    let words: Vec<String> = words.into_iter().map(Into::into).collect();
    let out = start(dir, &words);
    assert!(out.status.success(), "{args:?}: {out:?}");
}

/// A project as `project`, with a work copy that has one commit.
fn project_with_work() -> common::TempDir {
    let dir = project();
    put(&dir.join(RUN).join("work/first.txt"), "text\n");
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    git(&dir, &["add", "--all"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    dir
}

/// Runs the two commands of `mark`. Each one must be good.
fn mark(dir: &Path) {
    for words in commands("mark") {
        ends(&start(dir, &words), 0, &[]);
    }
    assert!(dir.join(RUN).join("said-yes/commit").exists());
}

#[test]
fn mark_accepts_the_files_that_the_step_saw() {
    let dir = project_with_work();
    ends(&check(&dir), 0, &[GOOD_LINE]);
    mark(&dir);
}

#[test]
fn mark_works_as_today_when_the_step_did_not_run() {
    let dir = project_with_work();
    fs::remove_dir_all(dir.join(LIST)).unwrap();
    fs::remove_file(dir.join(RUNNER)).unwrap();
    mark(&dir);
}

#[test]
fn mark_stops_after_a_change_and_changes_nothing() {
    let cases = r"version/bad | echo 9.1 > required-checks/version/bad
required-check-runner | echo '# more' >> required-check-runner
graph.yaml | echo '# more' >> graph.yaml
paper tests | echo exit 0 > runs/run-1/papers/tests/tests/version.sh
paper tests | echo a > runs/run-1/papers/tests/new.sh
paper tests | rm runs/run-1/papers/tests/README.md
required_checks | rm runs/run-1/required-checks/good
required_checks | rm runs/run-1/required-checks/hashes";
    let dir = project_with_work();
    ends(&check(&dir), 0, &[GOOD_LINE]);
    let mark = commands("mark").remove(0);
    for line in cases.lines() {
        let (word, change) = parts(line);
        shell(&dir, "rm -rf keep; mkdir keep");
        shell(&dir, "cp -Rp required-check* graph.yaml runs keep");
        shell(&dir, change);
        let out = start(&dir, &mark);
        assert!(!out.status.success(), "{line}");
        let error = String::from_utf8_lossy(&out.stderr);
        // The text also gives the next step.
        for word in [word, STEP, "state.json", "resume"] {
            assert!(error.contains(word), "{line}: no {word}: {error}");
        }
        if ![STEP, "paper tests"].contains(&word) {
            assert!(error.contains("hashes"), "{line}: {error}");
        }
        let run = dir.join(RUN);
        assert!(!run.join("said-yes").exists(), "{line}");
        assert!(!run.join("first-yes.txt").exists(), "{line}");
        // Put the files back for the next change.
        shell(&dir, "rm -rf required-check* graph.yaml runs");
        shell(&dir, "cp -Rp keep/* .");
    }
    ends(&start(&dir, &mark), 0, &[]);
}

#[test]
fn mark_stops_after_a_change_of_a_linked_sheet() {
    let words = commands("mark").remove(0);
    // The last change uses a file of the change before it.
    for change in &LINK_CHANGES[..2] {
        let dir = project_with_work();
        link_sheet(&dir);
        ends(&check(&dir), 0, &[GOOD_LINE]);
        shell(&dir, change);
        let out = start(&dir, &words);
        assert!(!out.status.success(), "{change}");
        let error = String::from_utf8_lossy(&out.stderr);
        for word in ["graph.yaml", "hashes", STEP, "resume"] {
            assert!(error.contains(word), "{change}: no {word}: {error}");
        }
        assert!(!dir.join(RUN).join("said-yes").exists(), "{change}");
    }
    // With no change, `mark` accepts the linked sheet.
    let dir = project_with_work();
    link_sheet(&dir);
    ends(&check(&dir), 0, &[GOOD_LINE]);
    mark(&dir);
}

#[test]
fn skip_if_does_not_count_the_lines_of_the_step() {
    let dir = project_with_work();
    ends(&check(&dir), 0, &[GOOD_LINE]);
    mark(&dir);
    put_test(&dir, &format!("# corrected\n{CORRECT}"));
    let bad = format!("Bad test: {TEST}");
    let mut log = vec![
        entry("build", false, &bad),
        entry("plan", true, "planned"),
        entry("attack_plan", true, "looked"),
        entry("check_attack", true, "looked"),
        entry("fresh_attack", true, "looked"),
        entry("ste_check_plan", true, "looked"),
        entry(STEP, true, GOOD_LINE),
    ];
    write_log(&dir, &log);
    let skip = commands("look_at_tests").remove(0);
    let want = format!("No tests question. Changed paper tests: {TEST}");
    let said = ends(&start(&dir, &skip), 0, &[]);
    assert_eq!(said.trim(), want);
    // After a bad result of the step, a second plan gives the question.
    log.pop();
    log.push(entry(STEP, false, ACCEPTED));
    log.push(entry("plan", true, "planned"));
    log.push(entry("attack_plan", true, "looked"));
    log.push(entry("check_attack", true, "looked"));
    log.push(entry("fresh_attack", true, "looked"));
    write_log(&dir, &log);
    let out = start(&dir, &skip);
    assert!(!out.status.success(), "{out:?}");
}

// ---------------------------------------------------------------------
// The path of a run, with a simulated worker
// ---------------------------------------------------------------------

/// A simulated worker. Each plan writes the next test of `tests`, and the
/// last one again after that.
struct Planner {
    tests: Vec<&'static str>,
    calls: Mutex<Vec<String>>,
    before: Mutex<Vec<String>>,
}

impl Planner {
    fn new(tests: &[&'static str]) -> Self {
        Self {
            tests: tests.to_vec(),
            calls: Mutex::default(),
            before: Mutex::default(),
        }
    }

    /// The steps of the workers, in their sequence.
    fn steps(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    /// The count of the plans.
    fn plans(&self) -> usize {
        self.steps().iter().filter(|s| *s == "plan").count()
    }
}

impl Worker for Planner {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let papers = job.dir.join("papers");
        for paper in job.writes {
            put(&papers.join(paper).join("file.md"), job.step);
        }
        if job.step == "plan" {
            let number = self.plans().min(self.tests.len() - 1);
            put(&papers.join("tests").join(TEST), self.tests[number]);
            let before = job.before.map(|b| b.summary.clone());
            let mut all = self.before.lock().unwrap();
            all.push(before.unwrap_or_default());
        }
        // `attack_tests` starts beside `attack_risks`, in each sequence.
        if job.step != "attack_tests" {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The default sheet. Each command does nothing, but not the new step.
fn quiet_sheet() -> Graph {
    let mut graph = common::default_sheet();
    for (name, step) in &mut graph.steps {
        if !step.run.is_empty() && name != STEP {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// The words of a command that works in the folder `dir`.
fn in_folder(dir: &Path, words: Vec<String>) -> Vec<String> {
    let cd = r#"cd "$1" && shift && exec "$@""#;
    let place = dir.display().to_string();
    let mut all: Vec<String> = vec!["sh".into(), "-c".into(), cd.into()];
    all.extend(["sh".to_owned(), place]);
    all.extend(words);
    all
}

/// Turns the step on, as the person does. The step works in `dir`.
fn turn_on(graph: &mut Graph, dir: &Path) {
    let before = graph.steps.get_mut("ste_check_plan").unwrap();
    before.next = Some(STEP.to_owned());
    let mut words = step_words();
    set_limits(&mut words, LONG, "100000");
    let step = graph.steps.get_mut(STEP).unwrap();
    step.run = vec![in_folder(dir, words)];
}

/// Opens the run again at the new step. The person writes that step into
/// `at` of the notebook.
fn open_at_the_step(dir: &Path) -> Run {
    let path = dir.join(RUN).join("state.json");
    let notebook = fs::read_to_string(&path).unwrap();
    let mut notebook: Value = serde_json::from_str(&notebook).unwrap();
    notebook["at"] = json!(STEP);
    put(&path, &notebook.to_string());
    Run::open(dir.join(RUN)).unwrap()
}

/// Starts the run `run-1` of the project `dir`. The run works until it
/// waits or stops.
fn go(dir: &Path, graph: &Graph, worker: &Planner) -> Run {
    let mut run = Run::start(dir.join(RUN), "a task", graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(graph, &root().join("roles"), worker).unwrap();
    run
}

#[test]
fn with_the_step_off_the_path_of_a_run_is_as_today() {
    let dir = common::temp_folder("required-off");
    put_person_files(&dir);
    let worker = Planner::new(&[ACCEPTS]);
    let run = go(&dir, &quiet_sheet(), &worker);
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(
        worker.steps(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    assert!(!run.state.results.contains_key(STEP));
    assert!(!dir.join("starts.txt").exists());
}

/// The status shows only the first characters of the note. The note has the
/// path of the papers, so the test puts a path of a usual length there.
#[test]
fn the_note_at_the_tests_question_shows_the_line_for_a_long_result() {
    let long = "The attack found no problem in the plan. ".repeat(40);
    let cases = [
        (long.clone(), GOOD_LINE.to_owned()),
        (
            format!("Not complete: the lint.\n{long}"),
            "Not complete: the lint.\nRequired check version: ".to_owned(),
        ),
    ];
    for (result, want) in cases {
        let dir = common::temp_folder("required-note");
        put_person_files(&dir);
        let mut graph = quiet_sheet();
        turn_on(&mut graph, &dir);
        let words = ["printf", "%s", result.as_str()].map(str::to_owned);
        let before = graph.steps.get_mut("ste_check_plan").unwrap();
        before.run = vec![words.to_vec()];
        let run = go(&dir, &graph, &Planner::new(&[CORRECT]));
        assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
        assert_eq!(run.state.status, Status::Waiting);
        let note = run.state.note.strip_prefix(&run.head());
        let note = note.expect("the note has no start with the task");
        let place = dir.display().to_string();
        let note = note.replace(&place, "/Users/person/Github/usual-project");
        let shown: String = note.chars().take(NOTE_CHARS).collect();
        assert!(shown.contains(&want), "no {want}: {shown}");
        // No text of the result before goes away.
        assert!(note.contains(long.trim()), "{note}");
    }
}

#[test]
fn a_test_that_accepts_the_bad_input_goes_back_to_the_planner() {
    let dir = common::temp_folder("required-on");
    put_person_files(&dir);
    let mut graph = quiet_sheet();
    turn_on(&mut graph, &dir);
    graph.check(&root().join("roles")).unwrap();
    let worker = Planner::new(&[ACCEPTS, CORRECT]);
    let run = go(&dir, &graph, &worker);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(worker.plans(), 2);
    let before = worker.before.lock().unwrap();
    assert!(before[1].contains(ACCEPTED), "{before:?}");
    let note = &run.state.note;
    assert!(note.contains(GOOD_LINE), "{note}");
}

#[test]
fn the_maximum_of_the_plan_stops_a_circle() {
    let dir = common::temp_folder("required-circle");
    put_person_files(&dir);
    let mut graph = quiet_sheet();
    turn_on(&mut graph, &dir);
    let worker = Planner::new(&[ACCEPTS]);
    let run = go(&dir, &graph, &worker);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(worker.plans(), 3);
    assert!(!run.state.results.contains_key("look_at_tests"));
}

#[test]
fn a_fault_of_the_setup_stops_the_run_and_no_planner_gets_it() {
    let dir = common::temp_folder("required-fault");
    put_person_files(&dir);
    put_runner(&dir, "#!/bin/sh\necho broke >&2\nexit 2\n");
    let mut graph = quiet_sheet();
    turn_on(&mut graph, &dir);
    let worker = Planner::new(&[CORRECT]);
    let run = go(&dir, &graph, &worker);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some(STEP));
    assert_eq!(worker.plans(), 1);
    let note = &run.state.note;
    assert!(note.contains("broke"), "{note}");
}

#[test]
fn after_a_stop_of_mark_the_checks_and_the_question_come_again() {
    let dir = common::temp_folder("required-again");
    put_person_files(&dir);
    let mut graph = quiet_sheet();
    turn_on(&mut graph, &dir);
    let mark = commands("mark").into_iter();
    let mark = mark.map(|words| in_folder(&dir, words)).collect();
    graph.steps.get_mut("mark").unwrap().run = mark;
    let roles = root().join("roles");
    let worker = Planner::new(&[CORRECT]);
    let mut run = go(&dir, &graph, &worker);
    let changes = r"paper tests | echo '# more' >> runs/run-1/papers/tests/tests/version.sh
version/bad | echo 9.1 > required-checks/version/bad";
    for line in changes.lines() {
        let (word, change) = parts(line);
        assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
        assert_eq!(run.state.status, Status::Waiting, "{line}");
        shell(&dir, change);
        run.answer(true, "").unwrap();
        run.go(&graph, &roles, &worker).unwrap();
        assert_eq!(run.state.at.as_deref(), Some("mark"), "{line}");
        assert_eq!(run.state.status, Status::Stopped, "{line}");
        // The part after this text is the command itself.
        let note = run.state.note.split("The command `").next();
        assert!(note.unwrap().contains(word), "{line}: {note:?}");
        // The person accepts a changed file of the list.
        if word == "version/bad" {
            let hashes = dir.join(RESULTS).join("hashes");
            fs::remove_file(hashes).unwrap();
        }
        let starts = text(&dir, "starts.txt");
        run = open_at_the_step(&dir);
        run.go(&graph, &roles, &worker).unwrap();
        // The good input and the bad input ran again.
        let wanted = starts + "start\nstart\n";
        assert_eq!(text(&dir, "starts.txt"), wanted, "{line}");
    }
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    assert_eq!(run.state.status, Status::Waiting);
    assert_eq!(worker.plans(), 1);
}
