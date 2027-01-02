//! Tests of the step `ste_check_plan`: the STE check of the spec and of
//! the paper tests before the tests question. Also the planner step
//! `correct_words`, the line `skip_if` and the planner settings. They use a simulated checker and a simulated worker. No
//! Claude, no Codex.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::{env, fs};

/// The new command step.
const STEP: &str = "ste_check_plan";

/// The new planner step.
const FIX: &str = "correct_words";

/// The steps that go to the new step.
const BEFORE: [&str; 3] = ["fresh_attack", "check_fresh_attack", "attack_plan_5"];

/// A simulated checker. It writes its words into `calls.txt` of its
/// folder. Its result comes from the words of the file.
const CHECKER: &str = r#"here=$(dirname "$0")
printf '[%s]' "$@" >> "$here/calls.txt"
echo >> "$here/calls.txt"
for f; do :; done
if grep -q TENWORD "$f"; then
  echo "10 violations"
  exit 1
fi
if grep -q BADWORD "$f"; then
  grep BADWORD "$f"
  echo "2 violations"
  exit 1
fi
if grep -q NOCHECK "$f"; then
  echo "not checked: checker_unavailable"
  exit 0
fi
if grep -q NOCOUNT "$f"; then
  echo "a line with no count"
  exit 0
fi
echo "0 violations"
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn roles() -> PathBuf {
    root().join("roles")
}

fn text(rel: &str) -> String {
    let read = fs::read_to_string(root().join(rel));
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// A new empty folder with no space in its name. It gives the full path.
fn folder() -> common::TempDir {
    common::temp_folder("planwords")
}

/// Writes a shell script that the computer can start.
fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, mode).unwrap();
}

/// The words of the simulated checker, as the `ste` line of a sheet.
fn setting(dir: &Path) -> Vec<String> {
    let checker = dir.join("checker.sh");
    script(&checker, CHECKER);
    let checker = checker.display().to_string();
    vec!["sh".to_owned(), checker, "--check".to_owned()]
}

/// The default sheet for a run in `dir`, with the `ste` words `words`.
/// The step `ste_check_plan` and the line `skip_if` run there. Each
/// other command step does nothing.
fn sheet(dir: &Path, words: &[String]) -> Graph {
    let full = format!("{}/.codeumbrella/runs/", dir.display());
    let page = text("graph.example.yaml");
    let page = page.replace(".codeumbrella/runs/", &full);
    let path = dir.join("sheet.yaml");
    fs::write(&path, page).unwrap();
    let mut graph = Graph::load(&path, &roles()).unwrap();
    graph.ste = words.to_vec();
    for (name, step) in &mut graph.steps {
        if name != STEP && !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// Writes the files of the papers into the folder `papers`.
type Papers = fn(&Path);

/// A simulated worker. `plan` writes the papers of the plan, and
/// `correct_words` runs `fix`. Each attack is good, but with
/// `bad_first` the attack `attack_plan` is bad.
struct Sim {
    plan: Papers,
    fix: Papers,
    bad_first: bool,
    calls: Mutex<Vec<String>>,
}

impl Sim {
    fn new(plan: Papers, fix: Papers) -> Self {
        Self {
            plan,
            fix,
            bad_first: false,
            calls: Mutex::default(),
        }
    }

    /// As `new`, but the first attack is bad.
    fn bad_first(plan: Papers, fix: Papers) -> Self {
        Self {
            bad_first: true,
            ..Self::new(plan, fix)
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        // `attack_tests` starts beside `attack_risks`, in each sequence.
        if !job.step.starts_with("attack_tests") {
            self.calls.lock().unwrap().push(job.step.to_owned());
        }
        let papers = job.dir.join("papers");
        let mut summary = "done";
        if job.step == "plan" {
            (self.plan)(&papers);
        } else if job.step == FIX {
            (self.fix)(&papers);
            summary = "words corrected";
        } else if job.step.starts_with("attack") && job.step.ends_with("_2") {
            summary = "a second look";
        } else if job.step.starts_with("attack") {
            summary = "looked";
        }
        // A check gives the result of the attack before it.
        let first = ["attack_risks", "check_attack"].contains(&job.step);
        let ok = !(self.bad_first && first);
        Ok(Outcome {
            ok,
            summary: summary.to_owned(),
        })
    }
}

/// Writes `body` into the file `rel` of the papers.
fn put(papers: &Path, rel: &str, body: &str) {
    let path = papers.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// Good papers: a spec, two `.md` paper tests, a code file and a PR.
/// The code file and the PR have words that the checker refuses.
fn good(papers: &Path) {
    put(papers, "spec/spec.md", "A good spec.\n");
    put(papers, "tests/README.md", "Run the tests.\n");
    put(papers, "tests/docs/a b.md", "A good text.\n");
    let code = "// BADWORD in a comment\nfn main() {}\n";
    put(papers, "tests/tests/x.rs", code);
    put(papers, "pr/title.txt", "BADWORD title\n");
    put(papers, "pr/body.md", "BADWORD body\n");
}

fn nothing(_: &Path) {}

fn bad_spec(papers: &Path) {
    good(papers);
    put(papers, "spec/spec.md", "A BADWORD spec.\n");
}

fn ten_spec(papers: &Path) {
    good(papers);
    put(papers, "spec/spec.md", "A TENWORD spec.\n");
}

fn fix_spec(papers: &Path) {
    put(papers, "spec/spec.md", "A good spec.\n");
}

fn bad_test(papers: &Path) {
    good(papers);
    put(papers, "tests/docs/a b.md", "A BADWORD test.\n");
}

fn fix_test(papers: &Path) {
    put(papers, "tests/docs/a b.md", "A good text.\n");
}

fn nocheck_readme(papers: &Path) {
    good(papers);
    put(papers, "tests/README.md", "NOCHECK\n");
}

fn nocount_spec(papers: &Path) {
    good(papers);
    put(papers, "spec/spec.md", "NOCOUNT\n");
}

/// A private file of the person, in the run folder.
fn secret(papers: &Path) -> PathBuf {
    let path = papers.with_file_name("secret.txt");
    fs::write(&path, "BADWORD SECRET42\n").unwrap();
    path
}

fn linked_spec(papers: &Path) {
    good(papers);
    let spec = papers.join("spec/spec.md");
    fs::remove_file(&spec).unwrap();
    symlink(secret(papers), spec).unwrap();
}

fn hard_linked_spec(papers: &Path) {
    good(papers);
    let spec = papers.join("spec/spec.md");
    fs::remove_file(&spec).unwrap();
    fs::hard_link(secret(papers), spec).unwrap();
}

fn linked_test(papers: &Path) {
    good(papers);
    let link = papers.join("tests/docs/link.md");
    symlink(secret(papers), link).unwrap();
}

fn hard_linked_test(papers: &Path) {
    good(papers);
    let link = papers.join("tests/docs/c.md");
    fs::hard_link(secret(papers), link).unwrap();
}

fn linked_spec_folder(papers: &Path) {
    good(papers);
    let other = papers.with_file_name("other");
    fs::create_dir_all(&other).unwrap();
    fs::copy(secret(papers), other.join("spec.md")).unwrap();
    fs::remove_dir_all(papers.join("spec")).unwrap();
    symlink(&other, papers.join("spec")).unwrap();
}

fn linked_tests_folder(papers: &Path) {
    good(papers);
    let other = papers.with_file_name("other_tests");
    fs::create_dir_all(&other).unwrap();
    fs::copy(secret(papers), other.join("secret.md")).unwrap();
    fs::remove_dir_all(papers.join("tests")).unwrap();
    symlink(&other, papers.join("tests")).unwrap();
}

/// A symbolic link to a folder outside the papers, as the folder `more`
/// inside the paper folder `top`. The folder has a private `.md` file.
fn linked_inner_folder(papers: &Path, top: &str) {
    good(papers);
    let other = papers.with_file_name(format!("other_{top}"));
    fs::create_dir_all(&other).unwrap();
    fs::copy(secret(papers), other.join("secret.md")).unwrap();
    let link = papers.join(top).join("docs/more");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&other, link).unwrap();
}

fn linked_folder_in_tests(papers: &Path) {
    linked_inner_folder(papers, "tests");
}

fn linked_folder_in_spec(papers: &Path) {
    linked_inner_folder(papers, "spec");
}

/// A paper test in a folder `x` with a line end. After the line end, its
/// path is the full path of a private `.md` file outside the papers.
fn line_end_name(papers: &Path) {
    good(papers);
    let secret = papers.with_file_name("secret.md");
    fs::write(&secret, "BADWORD SECRET42\n").unwrap();
    let name = format!("tests/x\n{}", secret.display());
    put(papers, &name, "A good text.\n");
}

/// A run of the quiet default sheet that waits or stopped.
struct Done {
    run: Run,
    dir: common::TempDir,
    worker: Sim,
}

impl Done {
    fn at(&self) -> Option<&str> {
        self.run.state.at.as_deref()
    }

    fn note(&self) -> &str {
        &self.run.state.note
    }

    /// The log lines of the step `step`.
    fn lines(&self, step: &str) -> Vec<Value> {
        let path = self.run.dir.join("log.jsonl");
        let log = fs::read_to_string(path).expect("no log");
        let all = log.lines().map(|l| serde_json::from_str(l).unwrap());
        all.filter(|v: &Value| v["step"] == step).collect()
    }

    /// The result and the summary of each run of `ste_check_plan`.
    fn checks(&self) -> Vec<(bool, String)> {
        let mut found = Vec::new();
        for line in self.lines(STEP) {
            let ok = line["ok"].as_bool().expect("no ok");
            let summary = line["summary"].as_str().expect("no summary");
            found.push((ok, summary.to_owned()));
        }
        found
    }

    /// The words of each call of the simulated checker.
    fn checked(&self) -> String {
        let path = self.dir.join("calls.txt");
        fs::read_to_string(path).unwrap_or_default()
    }
}

/// Runs the quiet default sheet in `dir` with the `ste` words `words`,
/// until the run waits or stops.
fn run_in(dir: common::TempDir, words: &[String], worker: Sim) -> Done {
    let graph = sheet(&dir, words);
    let place = dir.join(".codeumbrella/runs/run-1");
    let mut run = Run::start(place, "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), &worker).unwrap();
    Done { run, dir, worker }
}

/// As `run_in`, in a new folder. With `ste`, the sheet has the words of
/// the simulated checker. Without it, the sheet has no `ste` line.
fn go_with(worker: Sim, ste: bool) -> Done {
    let dir = folder();
    let words = setting(&dir);
    let words = if ste { words } else { Vec::new() };
    run_in(dir, &words, worker)
}

/// The error text of a bad summary, with no words of the command.
fn error(summary: &str) -> &str {
    let rest = summary.strip_prefix("Error: ").expect("no error text");
    let parts = rest.rsplit_once("\nThe command `");
    parts.expect("no command").0
}

// The default sheet.

#[test]
fn the_new_step_comes_after_the_attacks_and_before_the_tests_question() {
    let graph = common::default_sheet();
    let step = graph.step(STEP).expect("no step ste_check_plan");
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("look_at_tests"));
    assert_eq!(step.on_bad.as_deref(), Some(FIX));
    // The `on_bad` line of the last attack makes a maximum necessary.
    assert_eq!(step.max_tries, Some(100));
    let has = step.run.iter().flatten().any(|w| w == "{ste}");
    assert!(has, "no word {{ste}} in the run line");
    for name in BEFORE {
        let before = graph.step(name).unwrap();
        assert_eq!(before.next.as_deref(), Some(STEP), "{name}");
    }
    // Only the new step and the optional step after it go to the tests
    // question.
    for (name, s) in &graph.steps {
        let to = Some("look_at_tests".to_owned());
        let goes = [&s.next, &s.on_bad].contains(&&to);
        let expected = [STEP, "required_checks"].contains(&name.as_str());
        assert_eq!(goes, expected, "{name}");
    }
}

#[test]
fn the_step_correct_words_is_a_planner_step_with_three_tries() {
    let graph = common::default_sheet();
    let fix = graph.step(FIX).expect("no step correct_words");
    assert_eq!(fix.kind, Kind::Worker);
    assert_eq!(fix.role.as_deref(), Some("planner"));
    assert_eq!(fix.writes, ["spec", "tests"]);
    assert_eq!(fix.max_tries, Some(3));
    assert_eq!(fix.next.as_deref(), Some(STEP));
    assert!(fix.on_bad.is_none());
    // Only the new check goes to `correct_words`.
    for (name, s) in &graph.steps {
        let to = Some(FIX.to_owned());
        let goes = [&s.next, &s.on_bad].contains(&&to);
        assert_eq!(goes, name == STEP, "{name}");
    }
}

#[test]
fn the_plan_tries_and_the_reset_of_the_tests_question_stay() {
    let graph = common::default_sheet();
    let plans = ["plan", "correct_plan", "correct_plan_2"];
    for name in plans
        .into_iter()
        .chain(["correct_plan_3", "correct_plan_4"])
    {
        let step = graph.step(name).unwrap();
        assert_eq!(step.max_tries, Some(3), "{name}");
    }
    let tests = graph.step("look_at_tests").unwrap();
    for name in ["plan", "correct_words", "repair"] {
        assert!(tests.reset_tries.iter().any(|s| s == name), "{name}");
    }
}

#[test]
fn the_fuzz_seed_is_a_copy_of_the_default_sheet() {
    let seed = text("fuzz/seeds/fuzz_sheet/graph.example.yaml");
    let same = seed == text("graph.example.yaml");
    assert!(same, "the seed is not a copy of the default sheet");
}

// The step `ste_check_plan` in a run.

#[test]
fn good_papers_go_to_the_tests_question_with_the_result_of_the_attack() {
    let done = go_with(Sim::new(good, nothing), true);
    assert_eq!(done.run.state.status, Status::Waiting);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(
        done.worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    let checks = done.checks();
    assert_eq!(checks.len(), 1, "{checks:?}");
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    assert!(summary.starts_with("looked"), "{summary}");
    let note = done.note();
    assert!(note.contains("Result before: looked"), "{note}");
    // The spec, the README and one `.md` paper test. No code file and no
    // file of the paper `pr`.
    let calls = done.checked();
    assert_eq!(calls.lines().count(), 3, "{calls}");
    let flag = calls.lines().all(|l| l.starts_with("[--check]["));
    assert!(flag, "{calls}");
}

#[test]
fn a_second_attack_gives_its_own_result_to_the_check() {
    let done = go_with(Sim::bad_first(good, nothing), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    let want = [
        "test_before",
        "plan",
        "attack_risks",
        "check_attack",
        "correct_plan",
        "attack_risks_2",
        "check_attack_2",
        "fresh_attack",
    ];
    assert_eq!(done.worker.calls(), want);
    let checks = done.checks();
    assert_eq!(checks.len(), 1, "{checks:?}");
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    // The result of the last attack, not the result of the first.
    assert!(summary.starts_with("a second look"), "{summary}");
    assert!(!summary.contains("looked"), "{summary}");
    let note = done.note();
    let want = "Result before: a second look";
    assert!(note.contains(want), "{note}");
}

#[test]
fn with_no_setting_the_step_is_good_and_runs_no_checker() {
    let done = go_with(Sim::new(bad_spec, nothing), false);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(
        done.worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    assert_eq!(done.checked(), "");
    let checks = done.checks();
    assert_eq!(checks.len(), 1, "{checks:?}");
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    assert!(summary.starts_with("looked"), "{summary}");
}

#[test]
fn a_spec_with_violations_goes_to_correct_words_and_then_to_the_check() {
    let done = go_with(Sim::new(bad_spec, fix_spec), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    // The attacker does not look again after a correction of words.
    assert_eq!(
        done.worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            FIX
        ]
    );
    let checks = done.checks();
    assert_eq!(checks.len(), 2, "{checks:?}");
    let (ok, summary) = checks[0].clone();
    assert!(!ok, "{summary}");
    let found = error(&summary);
    for word in ["spec/spec.md", "A BADWORD spec.", "2 violations"] {
        assert!(found.contains(word), "{word}: {found}");
    }
    for word in ["README.md", "a b.md", "x.rs", "title.txt"] {
        assert!(!found.contains(word), "{word}: {found}");
    }
    let (ok, summary) = checks[1].clone();
    assert!(ok, "{summary}");
    // The result of the attack, not the result of the correction.
    assert!(summary.starts_with("looked"), "{summary}");
    assert!(!summary.contains("words corrected"), "{summary}");
}

#[test]
fn a_paper_test_with_violations_is_named_with_its_path() {
    let done = go_with(Sim::new(bad_test, fix_test), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(
        done.worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack",
            FIX
        ]
    );
    let checks = done.checks();
    let (ok, summary) = checks[0].clone();
    assert!(!ok, "{summary}");
    let found = error(&summary);
    for word in ["tests/docs/a b.md", "A BADWORD test."] {
        assert!(found.contains(word), "{word}: {found}");
    }
    assert!(!found.contains("spec.md"), "{found}");
}

#[test]
fn ten_violations_give_a_bad_result() {
    let done = go_with(Sim::new(ten_spec, fix_spec), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    let checks = done.checks();
    let (ok, summary) = checks[0].clone();
    assert!(!ok, "{summary}");
    assert!(error(&summary).contains("10 violations"), "{summary}");
}

#[test]
fn violations_that_stay_stop_the_run_after_three_corrections() {
    let done = go_with(Sim::new(bad_spec, nothing), true);
    assert_eq!(done.run.state.status, Status::Stopped);
    let note = done.note();
    assert!(note.contains(FIX), "{note}");
    assert!(note.contains("maximum of 3 tries"), "{note}");
    // The inspector looks at the stop.
    let want = [
        "test_before",
        "plan",
        "attack_risks",
        "check_attack",
        "fresh_attack",
        FIX,
        FIX,
        FIX,
        "inspect",
    ];
    assert_eq!(done.worker.calls(), want);
    let checks = done.checks();
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert!(checks.iter().all(|(ok, _)| !ok), "{checks:?}");
}

#[test]
fn not_checked_is_good_and_goes_into_the_log() {
    let done = go_with(Sim::new(nocheck_readme, nothing), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(
        done.worker.calls(),
        [
            "test_before",
            "plan",
            "attack_risks",
            "check_attack",
            "fresh_attack"
        ]
    );
    let checks = done.checks();
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    assert!(summary.starts_with("looked"), "{summary}");
    let line = "not checked: checker_unavailable";
    assert!(summary.contains(line), "{summary}");
    assert!(summary.contains("tests/README.md"), "{summary}");
}

#[test]
fn a_last_line_with_no_count_is_not_checked() {
    let done = go_with(Sim::new(nocount_spec, nothing), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    let checks = done.checks();
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    assert!(summary.contains("not checked:"), "{summary}");
    assert!(summary.contains("spec/spec.md"), "{summary}");
}

#[test]
fn a_checker_that_cannot_start_is_not_a_bad_result() {
    let words = ["/no/such/checker".to_owned()];
    let done = run_in(folder(), &words, Sim::new(good, nothing));
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    let checks = done.checks();
    let (ok, summary) = checks[0].clone();
    assert!(ok, "{summary}");
    assert!(summary.contains("not checked:"), "{summary}");
}

#[test]
fn the_words_of_the_setting_get_to_no_shell() {
    let dir = folder();
    let mut words = setting(&dir);
    words.push("x y; touch hacked $(touch hacked2)".to_owned());
    let done = run_in(dir, &words, Sim::new(good, nothing));
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    let calls = done.checked();
    let one = "[x y; touch hacked $(touch hacked2)]";
    assert!(calls.contains(one), "{calls}");
    for top in [root(), done.dir.to_path_buf()] {
        for name in ["hacked", "hacked2"] {
            let path = top.join(name);
            assert!(!path.exists(), "a shell ran: {}", path.display());
        }
    }
}

/// The step refuses the papers of `plan` each time. It starts no checker,
/// and its results show no text of the private file.
fn refused(plan: Papers) -> Done {
    let done = go_with(Sim::new(plan, nothing), true);
    let checks = done.checks();
    assert!(!checks.is_empty(), "no check: {}", done.note());
    for (ok, summary) in &checks {
        assert!(!ok, "a good result: {summary}");
        assert!(!summary.contains("SECRET42"), "{summary}");
    }
    assert_eq!(done.run.state.status, Status::Stopped);
    assert_eq!(done.checked(), "", "a checker started");
    done
}

/// Each refusal of `done` names the path `rel` of the link.
fn names_the_link(done: &Done, rel: &str) {
    for (_, summary) in done.checks() {
        assert!(summary.contains(rel), "{rel}: {summary}");
    }
}

#[test]
fn a_linked_folder_inside_the_paper_tests_is_refused() {
    let done = refused(linked_folder_in_tests);
    names_the_link(&done, "tests/docs/more");
}

#[test]
fn a_linked_folder_inside_the_paper_spec_is_refused() {
    let done = refused(linked_folder_in_spec);
    names_the_link(&done, "spec/docs/more");
}

#[test]
fn a_symbolic_link_as_the_spec_is_refused() {
    refused(linked_spec);
}

#[test]
fn a_second_hard_link_as_the_spec_is_refused() {
    refused(hard_linked_spec);
}

#[test]
fn a_symbolic_link_in_the_paper_tests_is_refused() {
    refused(linked_test);
}

#[test]
fn a_second_hard_link_in_the_paper_tests_is_refused() {
    refused(hard_linked_test);
}

#[test]
fn a_symbolic_link_as_the_folder_of_the_spec_is_refused() {
    refused(linked_spec_folder);
}

#[test]
fn a_symbolic_link_as_the_paper_tests_is_refused() {
    refused(linked_tests_folder);
}

#[test]
fn a_line_end_in_a_name_of_the_paper_tests_is_refused() {
    refused(line_end_name);
}

// The line `skip_if` of `look_at_tests`.

/// One line of a run log, with the layout of the log.
fn entry(step: &str, ok: bool, summary: &str) -> String {
    let line = json!({
        "ok": ok,
        "seconds": 1,
        "step": step,
        "summary": summary,
        "time": "2026-11-30T10:00:00Z"
    });
    line.to_string()
}

/// The log of a bad build, a new plan and a good attack.
fn base_log() -> Vec<String> {
    vec![
        entry("build", false, "Bad test:\ntests/a.rs, line 3."),
        entry("plan", true, "done"),
        entry("attack_plan", true, "looked"),
        entry("check_attack", true, "looked"),
        entry("fresh_attack", true, "looked"),
    ]
}

/// Runs `git` in a folder with no settings of the computer. Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A project with a run folder. The planner changed only `tests/a.rs`
/// after the yes, and `log` is the log of the run.
fn changed_test(log: &[String]) -> common::TempDir {
    let dir = folder();
    let r = dir.join(".codeumbrella/runs/run-1");
    for top in ["said-yes", "papers"] {
        put(&r.join(top), "spec/spec.md", "the spec");
        put(&r.join(top), "tests/README.md", "how");
    }
    put(&r.join("said-yes"), "tests/tests/a.rs", "a1");
    put(&r.join("papers"), "tests/tests/a.rs", "a2");
    let all = log.join("\n") + "\n";
    fs::write(r.join("log.jsonl"), all).unwrap();
    // The yes was at the commit of this moment, so no merge came after it.
    let work = r.join("work");
    fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet"]);
    git(
        &work,
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
    );
    let yes = git(&work, &["rev-parse", "HEAD"]);
    fs::write(r.join("said-yes/commit"), yes).unwrap();
    dir
}

/// Runs the line `skip_if` of `look_at_tests` of the default sheet in the
/// project `dir`. Gives the result and the output.
fn skip(dir: &Path) -> (bool, String) {
    let graph = common::default_sheet();
    let tests = graph.step("look_at_tests").unwrap();
    assert_eq!(tests.skip_if.len(), 1);
    let fill = |w: &String| w.replace("{run}", "run-1");
    let words: Vec<String> = tests.skip_if[0].iter().map(fill).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    let out = command.output().expect("start the skip_if command");
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.success(), said)
}

#[test]
fn skip_if_does_not_count_a_good_check_of_the_words() {
    let mut log = base_log();
    log.push(entry(STEP, true, "looked"));
    let (ok, said) = skip(&changed_test(&log));
    assert!(ok, "the question came: {said}");
    let want = "No tests question. Changed paper tests: tests/a.rs";
    assert_eq!(said.trim(), want);
}

#[test]
fn skip_if_asks_after_a_correction_of_the_words() {
    // With no correction, the question stays away.
    let mut log = base_log();
    log.push(entry(STEP, true, "looked"));
    let (ok, said) = skip(&changed_test(&log));
    assert!(ok, "the question came: {said}");
    let mut log = base_log();
    log.push(entry(STEP, false, "Error: spec/spec.md"));
    log.push(entry(FIX, true, "words corrected"));
    log.push(entry(STEP, true, "looked"));
    let (ok, said) = skip(&changed_test(&log));
    assert!(!ok, "no question: {said}");
}

// The settings of the planner.

#[test]
fn the_claude_planner_keeps_its_wall_against_a_shell() {
    let found = text("roles/planner.claude.json");
    let found: Value = serde_json::from_str(&found).unwrap();
    let deny = found["permissions"]["deny"].as_array().unwrap();
    assert!(deny.contains(&json!("Bash")), "{deny:?}");
    let allow = found["permissions"]["allow"].as_array().unwrap();
    let bash = |a: &Value| a.as_str().is_some_and(|s| s.starts_with("Bash"));
    assert!(!allow.iter().any(bash), "{allow:?}");
}

// The numbers of the new steps of the plan.

/// A worker writes its counts, so a count can be too large for the shell. Such
/// a line adds nothing, and the step does not fail.
#[test]
fn a_huge_count_of_a_worker_does_not_stop_the_step() {
    let dir = folder();
    let huge = "99999999999999999999";
    let found = format!("Fresh attack: serious {huge}, small 0");
    let mut log = vec![
        entry("fresh_attack", false, &found),
        entry("fresh_attack", false, "Fresh attack: serious 2, small 0"),
    ];
    // Each line has one count that is too large.
    let line = "confirmed 1, not correct 2, not known 3, changed weight 4, serious not correct 5";
    for digit in '1'..='5' {
        let checked = format!("Attack check: {}", line.replace(digit, huge));
        log.push(entry("check_fresh_attack", false, &checked));
    }
    let log = log.join("\n") + "\n";
    for n in 0..30 {
        let run = dir.join(format!(".codeumbrella/runs/run-9{n}"));
        fs::create_dir_all(&run).unwrap();
        fs::write(run.join("state.json"), r#"{"status":"Done"}"#).unwrap();
        fs::write(run.join("log.jsonl"), &log).unwrap();
    }
    let graph = common::default_sheet();
    let words: Vec<String> = graph.step(STEP).unwrap().run[0]
        .iter()
        .filter(|word| *word != "{ste}")
        .map(|word| word.replace("{run}", "run-1"))
        .collect();
    let mut command = Command::new(&words[0]);
    let out = common::output(command.args(&words[1..]).current_dir(&dir));
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    for want in [
        "claimed 60 serious faults in 30 runs, 0 of them not correct.",
        "examined 0 problems: 0 not correct or changed in weight.",
    ] {
        assert!(said.contains(want), "{want}: {said}");
    }
}
