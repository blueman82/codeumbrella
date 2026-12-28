//! Tests of the fault rule: the line `history` of the default sheet. A start
//! uses a try only if the same fault comes back. The first part runs the
//! commands of the line on a run folder. The last part does a run of the
//! default sheet with a simulated worker. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Provider};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// The id of the run in each test.
const ID: &str = "run-1";

/// The `max_tries` of each step with the line.
const MAX: u32 = 3;

/// The cost in dollars at which each start uses a try.
const DOLLARS: f64 = 200.0;

/// This many starts of one cycle can use no try.
const STARTS: usize = 20;

/// The text keeps this many characters of the result of a start.
const SAID_CHARS: usize = 300;

/// The first line of a stop or of a new plan has this many characters at the
/// maximum.
const LINE_CHARS: usize = 200;

/// Runs the words after `$1` in the folder `$1`.
const IN: &str = r#"cd "$1" && shift && exec "$@""#;

/// Each start of a report of a checker with no result.
const NO_RESULT: [&str; 7] = [
    "No check: the shell does not start, ENOTSUP",
    "Not complete: cargo test stopped two times",
    "No test run: the checker ran no command",
    "Hidden exit code: a marked command has a pipe",
    "Exit code 126: the shell could not start it",
    "Exit code 127: the shell could not start it",
    "Exit code 137: a signal killed it",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

/// A report of the fan `check` where `check_review` names these faults.
fn fan(faults: &[&str]) -> String {
    let mut text = "check_tests (good): ok\n".to_owned();
    text.push_str("check_review (bad): The change is not good.\n");
    for fault in faults {
        text.push_str("Fault: ");
        text.push_str(fault);
        text.push('\n');
    }
    text + "check_use (good): ok\n"
}

/// A report of the fan `check` where only `check_tests` is bad.
fn tests_say(text: &str) -> String {
    format!("check_tests (bad): {text}\ncheck_review (good): ok\n")
}

/// The report of a bad command step, as the supervisor writes it.
fn command(text: &str) -> String {
    format!("Error: {text}\nThe command `sh -c x` gave it.")
}

/// Runs the commands of `history` of the step in the project folder.
fn output(project: &Path, name: &str) -> String {
    let graph = default_sheet();
    let step = graph.step(name).unwrap();
    assert!(!step.history.is_empty(), "{name} has no line history");
    let mut text = String::new();
    for words in &step.history {
        let fill = |w: &String| w.replace("{run}", ID);
        let words: Vec<String> = words.iter().map(fill).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(project);
        let out = command.output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {error}");
        text = String::from_utf8_lossy(&out.stdout).into_owned();
    }
    text
}

/// A run folder with the part of the notebook that the line reads. It keeps
/// the count of the tries as the supervisor does.
struct Book {
    top: common::TempDir,
    step: &'static str,
    tries: u32,
    dollars: f64,
    starts: usize,
    /// The summary of the worker after each start.
    said: String,
    /// The text for the worker, from the last start.
    text: String,
}

impl Book {
    fn new(step: &'static str) -> Self {
        let top = common::temp_folder("history");
        let run = top.join(".codeumbrella/runs").join(ID);
        fs::create_dir_all(run).unwrap();
        Self {
            top,
            step,
            tries: 0,
            dollars: 0.0,
            starts: 0,
            said: "I repaired it.".to_owned(),
            text: String::new(),
        }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.top.join(".codeumbrella/runs").join(ID).join(name)
    }

    /// Adds the end of a start to the log of the run.
    fn log(&self, ok: bool, summary: &str) {
        let time = "2026-12-28T10:00:00Z";
        let line = json!({"time": time, "step": self.step, "ok": ok, "summary": summary});
        let mut options = fs::OpenOptions::new();
        let file = options.create(true).append(true);
        let mut file = file.open(self.file("log.jsonl")).unwrap();
        writeln!(file, "{line}").unwrap();
    }

    /// Does one start after the result `report`. Gives its number.
    fn start(&mut self, report: &str) -> u32 {
        let mut tries = serde_json::Map::new();
        tries.insert(self.step.to_owned(), json!(self.tries));
        let state = json!({
            "task": "a task",
            "tries": tries,
            "last": {"ok": false, "summary": report},
            "total": {"dollars": self.dollars},
        });
        fs::write(self.file("state.json"), state.to_string()).unwrap();
        let text = output(&self.top, self.step);
        let (first, rest) = text.split_once('\n').unwrap_or((text.as_str(), ""));
        let number = first.parse::<u32>();
        let number = number.unwrap_or_else(|e| panic!("{e}: {text}"));
        self.text = rest.trim_end().to_owned();
        self.starts += 1;
        if number <= MAX {
            self.tries = number;
            let summary = if number == 0 { &self.text } else { &self.said };
            self.log(number > 0, summary);
        }
        number
    }

    /// Does one start for each report. Gives the numbers.
    fn all(&mut self, reports: &[String]) -> Vec<u32> {
        reports.iter().map(|r| self.start(r)).collect()
    }

    /// The lines of the file that the commands of `history` write.
    fn record(&self) -> Vec<Value> {
        let path = self.file(&format!("history-{}.jsonl", self.step));
        let text = fs::read_to_string(&path);
        let text = text.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let lines = text.lines().map(serde_json::from_str);
        lines.collect::<Result<_, _>>().unwrap()
    }
}

// ---------------------------------------------------------------------
// Which start uses a try
// ---------------------------------------------------------------------

#[test]
fn a_new_fault_uses_no_try() {
    let mut book = Book::new("repair");
    for n in 1..=6 {
        let fault = format!("tests/a.rs | the test a_{n}");
        assert_eq!(book.start(&fan(&[&fault])), 1, "{n}: {}", book.text);
    }
}

#[test]
fn the_same_fault_gets_a_new_plan_and_then_parks_the_run() {
    let mut book = Book::new("repair");
    let same = fan(&["src/a.rs | no error text"]);
    let four = vec![same.clone(); 4];
    assert_eq!(book.all(&four), [1, 2, 3, 0]);
    assert!(book.text.starts_with("New plan: "), "{}", book.text);
    assert!(book.text.contains("no error text"), "{}", book.text);
    assert_eq!(book.all(&four), [1, 2, 3, 4]);
    assert!(book.text.starts_with("Parked: "), "{}", book.text);
    assert!(book.text.contains("no error text"), "{}", book.text);
}

/// The new plan was for a different fault, so this one gets its own.
#[test]
fn a_different_fault_after_a_new_plan_gets_a_new_plan_too() {
    let mut book = Book::new("repair");
    for fault in ["src/a.rs | one", "src/b.rs | two"] {
        let four = vec![fan(&[fault]); 4];
        assert_eq!(book.all(&four), [1, 2, 3, 0], "{fault}");
    }
}

#[test]
fn a_report_with_fewer_faults_uses_no_try() {
    let mut book = Book::new("repair");
    let reports = [fan(&["a", "b", "c"]), fan(&["a", "b"]), fan(&["a"])];
    assert_eq!(book.all(&reports), [1, 1, 1]);
    assert_eq!(book.start(&fan(&["a"])), 2);
}

#[test]
fn a_fault_that_comes_back_later_uses_a_try() {
    let mut book = Book::new("repair");
    let reports = [fan(&["a"]), fan(&["b"]), fan(&["a"])];
    assert_eq!(book.all(&reports), [1, 1, 2]);
}

#[test]
fn a_new_fault_next_to_the_same_fault_does_not_hide_it() {
    let mut book = Book::new("repair");
    let reports = [fan(&["a"]), fan(&["a", "b"]), fan(&["c", "a"])];
    assert_eq!(book.all(&reports), [1, 2, 3]);
}

/// With no line `Fault:`, no step can tell that the fault is new.
#[test]
fn a_report_with_no_fault_line_uses_a_try() {
    let mut book = Book::new("repair");
    let reports = ["It is bad.", "It is bad in a different way."];
    let reports = reports.map(tests_say);
    assert_eq!(book.all(&reports), [1, 2]);
}

#[test]
fn a_bad_exit_code_is_a_fault() {
    for line in ["Exit code 101: it ended", "Failed tests: a pipe"] {
        let mut book = Book::new("repair");
        let same = vec![tests_say(line); 2];
        assert_eq!(book.all(&same), [1, 2], "{line}");
    }
}

/// The report of a command has no line `Fault:`. Each line counts, and a
/// different number in a line makes no new fault.
#[test]
fn a_new_line_of_a_command_is_a_new_fault() {
    let mut book = Book::new("repair");
    let size = "AGENTS.md: 231 lines. Above the limit.";
    let more = "AGENTS.md: 240 lines. Above the limit.";
    let sizes = [command(size), command(more)];
    assert_eq!(book.all(&sizes), [1, 2]);

    let mut book = Book::new("repair");
    let words = |w: &str| command(&format!("body.md\nA bad word: {w}\n2 violations"));
    let reports = [words("save"), words("keep"), words("save")];
    assert_eq!(book.all(&reports), [1, 1, 2]);
}

/// The report of one worker, such as `check_limit`, has no name of a part.
#[test]
fn a_report_of_one_worker_is_one_bad_part() {
    let limit = "Exit code 1: the marked test command ended with exit code 1.";
    let say = |text: &str| format!("{limit}\n{text}");
    let mut book = Book::new("repair");
    // Only the first line counts, so a new line after it is no new fault.
    let reports = [say("The size is 900."), say("The file is too large.")];
    assert_eq!(book.all(&reports), [1, 2]);

    let mut book = Book::new("repair");
    let fault = |f: &str| say(&format!("Fault: src/{f} | the size"));
    let reports = [fault("a.rs"), fault("b.rs"), fault("a.rs")];
    assert_eq!(book.all(&reports), [1, 1, 2]);

    let mut book = Book::new("repair");
    let reports = ["It is bad.", "It is bad in a different way."];
    assert_eq!(book.all(&reports.map(str::to_owned)), [1, 2]);

    let mut book = Book::new("repair");
    let none = vec![NO_RESULT[0].to_owned(); 3];
    assert_eq!(book.all(&none), [1, 1, 4]);
}

/// The report of a bad GitHub check has a line `Fault:` with a number. The
/// lines of its log do not count, and the digits of the number do.
#[test]
fn a_new_number_of_a_github_check_is_a_new_fault() {
    let bad = |n: u32, log: &str| {
        let fault = format!("Fault: GitHub | test | {n}");
        command(&format!("{fault}\n{log}"))
    };
    let mut book = Book::new("repair");
    let reports = [bad(11, "| one"), bad(22, "| one"), bad(11, "| two")];
    assert_eq!(book.all(&reports), [1, 1, 2]);
}

#[test]
fn the_plan_and_the_words_stop_with_no_new_plan() {
    for step in ["plan", "correct_words"] {
        let mut book = Book::new(step);
        let new = [fan(&["a"]), fan(&["b"]), fan(&["c"]), fan(&["d"])];
        assert_eq!(book.all(&new), [1, 1, 1, 1], "{step}");
        let same = vec![fan(&["d"]); 3];
        assert_eq!(book.all(&same), [2, 3, 4], "{step}");
        assert!(book.text.starts_with("Parked: "), "{}", book.text);
    }
}

// ---------------------------------------------------------------------
// A checker with no result
// ---------------------------------------------------------------------

#[test]
fn a_checker_with_no_result_uses_no_try_until_it_stays() {
    for line in NO_RESULT {
        let mut book = Book::new("repair");
        let same = vec![tests_say(line); 3];
        assert_eq!(book.all(&same), [1, 1, 4], "{line}");
        assert!(book.text.starts_with("Parked: "), "{}", book.text);
        assert!(book.text.contains("no result"), "{}", book.text);
    }
}

#[test]
fn no_result_between_two_faults_changes_no_count() {
    let mut book = Book::new("repair");
    let (fault, none) = (fan(&["a"]), tests_say(NO_RESULT[0]));
    let reports = [&fault, &none, &fault, &none, &none, &fault];
    let reports = reports.map(String::clone);
    assert_eq!(book.all(&reports), [1, 1, 2, 2, 2, 3]);
}

#[test]
fn a_part_with_no_result_does_not_hide_a_fault() {
    let mut book = Book::new("repair");
    let none = format!("check_use (bad): {}\n", NO_RESULT[1]);
    let same = vec![format!("{none}{}", fan(&["a"])); 2];
    assert_eq!(book.all(&same), [1, 2]);
}

// ---------------------------------------------------------------------
// The limits of the cost and of the starts
// ---------------------------------------------------------------------

#[test]
fn at_the_limit_of_the_cost_each_start_uses_a_try() {
    let reports = ["a", "b", "c", "d"].map(|f| fan(&[f]));
    let mut book = Book::new("repair");
    book.dollars = DOLLARS - 0.01;
    assert_eq!(book.all(&reports), [1, 1, 1, 1]);

    let mut book = Book::new("repair");
    book.dollars = DOLLARS;
    // At the limit, no new plan comes.
    assert_eq!(book.all(&reports), [1, 2, 3, 4]);
    assert!(book.text.starts_with("Parked: "), "{}", book.text);
    assert!(book.text.contains("cost"), "{}", book.text);
}

#[test]
fn after_20_starts_each_start_uses_a_try() {
    let mut book = Book::new("repair");
    for n in 1..=STARTS {
        let fault = format!("fault {n}");
        assert_eq!(book.start(&fan(&[&fault])), 1, "{n}");
    }
    assert_eq!(book.start(&fan(&["one more"])), 2);
    assert_eq!(book.start(&fan(&["and one more"])), 3);
}

/// Each of 20 known faults had only one start. With a count for each fault,
/// the cycle has 60 starts.
#[test]
fn after_20_starts_a_known_fault_adds_1_to_the_last_number() {
    let one = |n: usize| fan(&[&format!("fault {n}")]);
    let mut book = Book::new("repair");
    let known: Vec<String> = (1..=STARTS).map(one).collect();
    let numbers = book.all(&known);
    assert!(numbers.iter().all(|n| *n == 1), "{numbers:?}");
    assert_eq!(book.all(&known[..3]), [2, 3, 0]);
    assert!(book.text.starts_with("New plan: "), "{}", book.text);

    // The number of the fault stays if it is larger.
    let mut book = Book::new("repair");
    let same = vec![one(1); 3];
    assert_eq!(book.all(&same), [1, 2, 3]);
    let new: Vec<String> = (2..=STARTS - 2).map(one).collect();
    let numbers = book.all(&new);
    assert!(numbers.iter().all(|n| *n == 1), "{numbers:?}");
    assert_eq!(book.start(&one(1)), 0);
}

#[test]
fn at_a_limit_a_smaller_report_and_no_result_use_a_try() {
    let reports = [fan(&["a", "b"]), fan(&["a"]), tests_say(NO_RESULT[0])];
    let mut book = Book::new("repair");
    book.dollars = DOLLARS;
    assert_eq!(book.all(&reports), [1, 2, 3]);

    let mut book = Book::new("repair");
    for n in 1..STARTS {
        assert_eq!(book.start(&fan(&[&format!("fault {n}")])), 1, "{n}");
    }
    assert_eq!(book.all(&reports), [1, 2, 3]);
}

// ---------------------------------------------------------------------
// The file of the step
// ---------------------------------------------------------------------

/// The checkers read this file, and it is the proof of a parked run.
#[test]
fn the_file_of_the_step_has_a_line_for_each_number() {
    let two = ["src/a.rs | one", "src/b.rs | two"];
    let one = &two[..1];
    for (step, last) in [("plan", 4), ("repair", 0)] {
        let mut book = Book::new(step);
        let mut reports = vec![fan(one); 5];
        reports[0] = fan(&two);
        let numbers = book.all(&reports);
        assert_eq!(numbers, [1, 1, 2, 3, last], "{step}");
        let lines = book.record();
        assert_eq!(lines.len(), numbers.len(), "{lines:?}");
        for (n, line) in lines.iter().enumerate() {
            let want = if n == 0 { &two[..] } else { one };
            assert_eq!(line["number"], numbers[n], "{line}");
            assert_eq!(line["faults"], json!(want), "{line}");
        }

        let name = format!("history-{step}.jsonl");
        let parked = book.text.starts_with("Parked: ");
        assert_eq!(parked, last > MAX, "{}", book.text);
        if parked {
            let path = format!("{ID}/{name}");
            assert!(book.text.contains(&path), "{}", book.text);
        }
        // The commands write no different file into the run folder.
        let files = fs::read_dir(book.file(".")).unwrap();
        let mut names: Vec<_> = files.map(|f| f.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, [name.as_str(), "log.jsonl", "state.json"]);
    }
}

// ---------------------------------------------------------------------
// The text for the worker
// ---------------------------------------------------------------------

#[test]
fn a_retry_gets_each_earlier_fault_and_try_and_the_line_of_the_inspector() {
    let mut book = Book::new("repair");
    book.said = "I changed one line.".to_owned();
    book.start(&fan(&["src/a.rs | one", "src/a.rs | more"]));
    assert_eq!(book.text, "");
    book.said = "I changed two lines.".to_owned();
    let line = "Start again: the network is back.";
    let first = json!({"step": "build", "line": "Start again: not this one."});
    let last = json!({"step": "repair", "line": line});
    let record = format!("{first}\n{last}\n");
    fs::write(book.file("inspector.jsonl"), record).unwrap();
    book.start(&fan(&["src/b.rs | two"]));
    book.start(&fan(&["src/c.rs | three"]));
    let want = [
        "src/a.rs | one",
        "src/a.rs | more",
        "I changed one line.",
        "src/b.rs | two",
        "I changed two lines.",
        line,
    ];
    for word in want {
        assert!(book.text.contains(word), "{word}: {}", book.text);
    }
    assert!(!book.text.contains("not this one"), "{}", book.text);
    let place = |word: &str| book.text.find(word).unwrap();
    assert!(place(want[0]) < place(want[3]), "{}", book.text);
}

/// A cycle can have 22 starts, and a run can have more than one cycle.
#[test]
fn a_retry_gets_all_earlier_starts_of_the_run() {
    let mut book = Book::new("repair");
    let last = STARTS + 5;
    for n in 1..=last {
        if n == STARTS {
            // An answer of the person starts a new cycle.
            book.tries = 0;
        }
        book.said = format!("[result {n}]");
        let fault = format!("[fault {n}]");
        assert_eq!(book.start(&fan(&[&fault])), 1, "{n}");
    }
    book.start(&fan(&["one more"]));
    for n in 1..=last {
        for word in [format!("[fault {n}]"), format!("[result {n}]")] {
            assert!(book.text.contains(&word), "{word}: {}", book.text);
        }
    }
}

#[test]
fn the_text_keeps_300_characters_of_each_result() {
    let mut book = Book::new("repair");
    book.said = "é".repeat(SAID_CHARS) + "ü";
    book.start(&fan(&["a"]));
    book.start(&fan(&["b"]));
    let kept = book.text.matches('é').count();
    assert_eq!(kept, SAID_CHARS, "{}", book.text);
    assert!(!book.text.contains('ü'), "{}", book.text);
}

#[test]
fn the_first_line_of_a_stop_has_200_characters_at_the_maximum() {
    let mut book = Book::new("repair");
    let fault = "é".repeat(LINE_CHARS * 2);
    let four = vec![fan(&[&fault]); 4];
    for start in ["New plan: ", "Parked: "] {
        book.all(&four);
        let line = book.text.lines().next().unwrap_or_default();
        assert!(line.starts_with(start), "{line}");
        assert!(line.chars().count() <= LINE_CHARS, "{line}");
        // The line keeps a large part of the fault.
        let kept = line.matches('é').count();
        assert!(kept >= LINE_CHARS / 2, "{line}");
    }
    // The cut does not remove the path of the proof.
    let path = format!("{ID}/history-repair.jsonl");
    assert!(book.text.contains(&path), "{}", book.text);
}

/// A step with no AI reads such lines in the summary of a builder.
#[test]
fn no_line_of_the_text_starts_as_a_line_for_a_step() {
    let marks = ["Outdated test:", "Limit check:", "Merged commit:"];
    let mut book = Book::new("repair");
    book.said = format!("ok\n{} a | b | c | d", marks.join(" x\n"));
    let same = fan(&["src/a.rs | one"]);
    for number in [1, 2, 3, 0] {
        assert_eq!(book.start(&same), number);
        for line in book.text.lines() {
            let found = marks.iter().any(|m| line.starts_with(m));
            assert!(!found, "{line}");
        }
    }
    assert!(book.text.contains(marks[0]), "{}", book.text);
}

#[test]
fn a_report_is_data_and_no_command() {
    let mut book = Book::new("repair");
    let evil = "$(touch hacked) `touch hacked`; touch hacked \u{1b}[31m' \"";
    book.said = evil.to_owned();
    assert_eq!(book.start(&fan(&[evil])), 1);
    assert_eq!(book.start(&fan(&[evil])), 2);
    assert!(book.text.contains("touch hacked"), "{}", book.text);
    assert!(!book.text.contains('\u{1b}'), "{:?}", book.text);
    assert!(!book.top.join("hacked").exists(), "a part of it ran");
}

// ---------------------------------------------------------------------
// A new commit of the default branch
// ---------------------------------------------------------------------

/// Runs git in `dir`, with no config of the person. Gives its output.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Gives the default branch of GitHub a new commit in the clean copy.
fn new_master(clean: &Path) {
    let name = "refs/remotes/origin/master";
    git(clean, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    git(clean, &["update-ref", name, "HEAD"]);
    git(clean, &["symbolic-ref", "refs/remotes/origin/HEAD", name]);
}

#[test]
fn a_moved_default_branch_uses_no_try() {
    for step in ["same_master", "join_master", "take_master"] {
        let mut book = Book::new(step);
        let clean = book.file("clean");
        fs::create_dir_all(&clean).unwrap();
        git(&clean, &["init", "--quiet", "--initial-branch=x"]);
        let report = command("the default branch has a new commit");
        for n in 1..=5 {
            new_master(&clean);
            assert_eq!(book.start(&report), 1, "{step} {n}");
        }
        // The default branch stays at its commit, so each start counts.
        let same = vec![report.clone(); 3];
        assert_eq!(book.all(&same), [2, 3, 4], "{step}");
        new_master(&clean);
        assert_eq!(book.start(&report), 1, "{step}");
    }
}

// ---------------------------------------------------------------------
// The tests question after a new plan
// ---------------------------------------------------------------------

/// Tells if `skip_if` skips the tests question after a bad repair with this
/// summary. The planner changed only the paper test `a.rs`.
fn skips(summary: &str) -> bool {
    let top = common::temp_folder("history-question");
    let run = top.join(".codeumbrella/runs").join(ID);
    for (folder, text) in [("papers", "new"), ("said-yes", "before")] {
        for paper in ["spec", "tests"] {
            fs::create_dir_all(run.join(folder).join(paper)).unwrap();
        }
        fs::write(run.join(folder).join("spec/spec.md"), "same").unwrap();
        fs::write(run.join(folder).join("tests/a.rs"), text).unwrap();
    }
    let work = run.join("work");
    fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet", "--initial-branch=x"]);
    git(&work, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    let commit = git(&work, &["rev-parse", "HEAD"]);
    fs::write(run.join("said-yes/commit"), commit).unwrap();
    let steps = [
        ("repair", false, summary),
        ("plan", true, "ok"),
        ("attack_plan", true, "ok"),
    ];
    let mut log = String::new();
    for (step, ok, summary) in steps {
        let line = json!({"step": step, "ok": ok, "summary": summary});
        log.push_str(&format_line(&line));
    }
    fs::write(run.join("log.jsonl"), log).unwrap();
    let graph = default_sheet();
    let step = graph.step("look_at_tests").unwrap();
    step.skip_if.iter().all(|words| {
        let fill = |w: &String| w.replace("{run}", ID);
        let words: Vec<String> = words.iter().map(fill).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(&top);
        command.output().unwrap().status.success()
    })
}

/// One line of a log.
fn format_line(line: &serde_json::Value) -> String {
    format!("{line}\n")
}

/// The first condition is the behaviour of today.
#[test]
fn a_new_plan_always_gives_the_tests_question() {
    assert!(skips("Paper test: a.rs has a bad setup."));
    assert!(!skips("New plan: it came back.\n- Try 1: a.rs | one"));
}

// ---------------------------------------------------------------------
// A run of the default sheet
// ---------------------------------------------------------------------

/// One start of the simulated worker: the step, the model and the result
/// before.
type Call = (String, String, String);

/// A simulated worker. `check_tests` is bad one time for each fault.
struct Ladder {
    faults: Mutex<Vec<String>>,
    calls: Mutex<Vec<Call>>,
}

impl Ladder {
    fn new(faults: Vec<String>) -> Self {
        let (faults, calls) = (Mutex::new(faults), Mutex::default());
        Self { faults, calls }
    }

    /// The starts of the step.
    fn starts(&self, step: &str) -> Vec<Call> {
        let calls = self.calls.lock().unwrap();
        calls.iter().filter(|c| c.0 == step).cloned().collect()
    }

    /// The model of each start of `repair`.
    fn models(&self) -> Vec<String> {
        let starts = self.starts("repair");
        starts.into_iter().map(|c| c.1).collect()
    }
}

impl Worker for Ladder {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map(|o| o.summary.clone());
        let model = job.model.unwrap_or_default().to_owned();
        let call = (job.step.to_owned(), model, before.unwrap_or_default());
        self.calls.lock().unwrap().push(call);
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("file.md"), job.step)?;
        }
        let mut faults = self.faults.lock().unwrap();
        let ok = job.step != "check_tests" || faults.is_empty();
        let summary = if ok {
            "good".to_owned()
        } else {
            format!("A test is bad.\nFault: {}", faults.remove(0))
        };
        Ok(Outcome { ok, summary })
    }
}

/// Puts the words into a command that starts in the project folder.
fn in_project(project: &Path, words: &mut Vec<String>) {
    let project = project.display().to_string();
    let mut all: Vec<String> = ["sh", "-c", IN, "sh"].map(str::to_owned).to_vec();
    all.push(project);
    all.append(words);
    *words = all;
}

/// The default sheet. Only `look_for_outdated_test` and each line `history`
/// run their own commands. The tests question always comes.
fn sheet(mut graph: Graph, project: &Path) -> Graph {
    for (name, step) in &mut graph.steps {
        let own = name == "look_for_outdated_test";
        if !own && !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
        if !step.skip_if.is_empty() {
            step.skip_if = vec![vec!["false".to_owned()]];
        }
        let real = step.run.iter_mut().filter(|_| own);
        for words in real.chain(&mut step.history) {
            in_project(project, words);
        }
    }
    graph
}

/// A run of the default sheet with this worker, up to the tests question.
struct World {
    graph: Graph,
    run: Run,
    sim: Ladder,
    _top: common::TempDir,
}

impl World {
    fn new(faults: Vec<String>) -> Self {
        Self::of(default_sheet(), faults)
    }

    fn of(graph: Graph, faults: Vec<String>) -> Self {
        let top = common::temp_folder("history-run");
        let graph = sheet(graph, &top);
        let dir = top.join(".codeumbrella/runs").join(ID);
        let run = Run::start(dir, "a task", &graph).unwrap();
        fs::write(run.dir.join("work/file"), "x").unwrap();
        let sim = Ladder::new(faults);
        let mut world = Self {
            graph,
            run,
            sim,
            _top: top,
        };
        world.go();
        world.waits_at("look_at_tests");
        world
    }

    fn go(&mut self) {
        let roles = root().join("roles");
        self.run.go(&self.graph, &roles, &self.sim).unwrap();
    }

    fn yes(&mut self) {
        self.run.answer(true, "").unwrap();
        self.go();
    }

    fn waits_at(&self, step: &str) {
        let state = &self.run.state;
        assert_eq!(state.status, Status::Waiting, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some(step), "{}", state.note);
    }

    /// The two models of the step `repair`.
    fn two_models(&self) -> [String; 2] {
        let step = self.graph.step("repair").unwrap();
        let strong = step.again_model.get(&step.provider.unwrap());
        let strong = strong.expect("no again_model").clone();
        let weak = step.model.clone().unwrap();
        assert_ne!(weak, strong);
        [weak, strong]
    }
}

/// A person can change `repair` to `provider: codex`. Codex knows no `opus`.
#[test]
fn repair_has_a_stronger_model_for_each_provider() {
    let graph = default_sheet();
    let again = &graph.step("repair").unwrap().again_model;
    let claude = again.get(&Provider::Claude);
    let codex = again.get(&Provider::Codex);
    assert!(claude.is_some() && codex.is_some(), "{again:?}");
    assert_ne!(claude, codex);
}

#[test]
fn six_different_faults_get_six_repairs_and_the_pr_question() {
    let faults = (1..=6).map(|n| format!("a.rs | fault {n}")).collect();
    let mut world = World::new(faults);
    world.yes();
    world.waits_at("approval");
    let [weak, _] = world.two_models();
    assert_eq!(world.sim.models(), vec![weak; 6]);
    assert_eq!(world.sim.starts("plan").len(), 1);
    let (_, _, last) = &world.sim.starts("repair")[5];
    for n in 1..=6 {
        assert!(last.contains(&format!("fault {n}")), "{n}: {last}");
    }
}

#[test]
fn the_same_fault_gets_a_stronger_model_then_a_new_plan_then_parks() {
    let mut world = World::new(vec!["a.rs | it stays".to_owned(); 8]);
    let [weak, strong] = world.two_models();
    let ladder = [weak, strong.clone(), strong];
    world.yes();
    // No person said no: the fourth report went to the plan.
    world.waits_at("look_at_tests");
    assert_eq!(world.sim.models(), ladder);
    let plans = world.sim.starts("plan");
    assert_eq!(plans.len(), 2);
    let (_, _, before) = &plans[1];
    assert!(before.starts_with("New plan: "), "{before}");
    assert!(before.contains("it stays"), "{before}");

    world.yes();
    let note = &world.run.state.note;
    assert_eq!(world.run.state.status, Status::Stopped, "{note}");
    assert_eq!(world.run.state.at.as_deref(), Some("repair"), "{note}");
    assert!(note.contains("Parked: "), "{note}");
    assert!(note.contains("it stays"), "{note}");
    assert_eq!(world.sim.models(), [ladder.clone(), ladder].concat());
    assert_eq!(world.sim.starts("plan").len(), 2);
}

/// The default sheet with this `max_tries` of the step, as a person edits it.
fn with_maximum(step: &str, max: u32) -> Graph {
    let text = std::fs::read_to_string(root().join("graph.example.yaml")).unwrap();
    let start = text.find(&format!("\n  {step}:\n")).unwrap();
    let line = start + text[start..].find("    max_tries: ").unwrap();
    let end = line + text[line..].find('\n').unwrap();
    let new = text[line..end].replace('3', &max.to_string());
    let text = format!("{}{new}{}", &text[..line], &text[end..]);
    let graph: Graph = yaml_serde::from_str(&text).unwrap();
    graph.check(&root().join("roles")).unwrap();
    graph
}

/// The script and the supervisor have one maximum.
#[test]
fn the_fault_rule_uses_the_maximum_of_the_step() {
    for max in [2, 5] {
        let faults = vec!["a.rs | it stays".to_owned(); 2 * max as usize + 2];
        let mut world = World::of(with_maximum("repair", max), faults);
        let [weak, strong] = world.two_models();
        let mut ladder = vec![strong; max as usize];
        ladder[0] = weak;
        world.yes();
        world.waits_at("look_at_tests");
        assert_eq!(world.sim.models(), ladder, "{max}");
        world.yes();
        let note = &world.run.state.note;
        assert!(note.contains("Parked: "), "{max}: {note}");
        assert_eq!(world.sim.models().len(), 2 * max as usize, "{note}");
    }
}
