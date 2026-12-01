//! Tests of the step `ste_check_plan`: the STE check of the spec and of
//! the paper tests before the tests question. Also the planner step
//! `correct_words`, the line `skip_if`, the planner settings and the
//! documents. They use a simulated checker and a simulated worker. No
//! Claude, no Codex.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

/// The new command step.
const STEP: &str = "ste_check_plan";

/// The new planner step.
const FIX: &str = "correct_words";

/// The steps that go to the new step.
const BEFORE: [&str; 4] = [
    "attack_plan",
    "attack_plan_2",
    "attack_plan_3",
    "correct_plan_3",
];

static COUNT: AtomicU32 = AtomicU32::new(0);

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

fn default_graph() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &roles()).unwrap()
}

/// A new empty folder with no space in its name. It gives the full path.
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-planwords-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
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
        self.calls.lock().unwrap().push(job.step.to_owned());
        let papers = job.dir.join("papers");
        let mut summary = "done";
        if job.step == "plan" {
            (self.plan)(&papers);
        } else if job.step == FIX {
            (self.fix)(&papers);
            summary = "words corrected";
        } else if job.step == "attack_plan_2" {
            summary = "a second look";
        } else if job.step.starts_with("attack") {
            summary = "looked";
        }
        let ok = !(self.bad_first && job.step == "attack_plan");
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
    dir: PathBuf,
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
fn run_in(dir: PathBuf, words: &[String], worker: Sim) -> Done {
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
    let graph = default_graph();
    let step = graph.step(STEP).expect("no step ste_check_plan");
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("look_at_tests"));
    assert_eq!(step.on_bad.as_deref(), Some(FIX));
    assert!(step.max_tries.is_none());
    let has = step.run.iter().flatten().any(|w| w == "{ste}");
    assert!(has, "no word {{ste}} in the run line");
    for name in BEFORE {
        let before = graph.step(name).unwrap();
        assert_eq!(before.next.as_deref(), Some(STEP), "{name}");
    }
    // Only the new step goes to the tests question.
    for (name, s) in &graph.steps {
        let to = Some("look_at_tests".to_owned());
        let goes = [&s.next, &s.on_bad].contains(&&to);
        assert_eq!(goes, name == STEP, "{name}");
    }
}

#[test]
fn the_step_correct_words_is_a_planner_step_with_three_tries() {
    let graph = default_graph();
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
    let graph = default_graph();
    let plans = ["plan", "correct_plan", "correct_plan_2"];
    for name in plans.into_iter().chain(["correct_plan_3"]) {
        let step = graph.step(name).unwrap();
        assert_eq!(step.max_tries, Some(3), "{name}");
    }
    let tests = graph.step("look_at_tests").unwrap();
    assert_eq!(tests.reset_tries, ["repair", "correct_follow_ups"]);
}

#[test]
fn the_fuzz_seed_is_a_copy_of_the_default_sheet() {
    let seed = text("fuzz/seeds/fuzz_sheet/graph.example.yaml");
    let same = seed == text("graph.example.yaml");
    assert!(same, "the seed is not a copy of the default sheet");
}

/// The comment lines right above the step `name`, as one line.
fn comment_above(name: &str) -> String {
    let page = text("graph.example.yaml");
    let lines: Vec<&str> = page.lines().collect();
    let head = format!("  {name}:");
    let at = lines.iter().position(|l| *l == head).expect(&head);
    let above = lines[..at].iter().rev();
    let comments = above.take_while(|l| l.trim_start().starts_with('#'));
    let mut found: Vec<&str> = comments
        .map(|l| l.trim_start().trim_start_matches('#').trim())
        .collect();
    found.reverse();
    found.join(" ")
}

#[test]
fn the_comments_of_the_sheet_tell_the_new_steps() {
    let attack = comment_above("attack_plan");
    let new = "`next` of `plan` to `ste_check_plan`";
    assert!(attack.contains(new), "{attack}");
    let old = "`next` of `plan` to `look_at_tests`";
    assert!(!attack.contains(old), "{attack}");
    let check = comment_above(STEP);
    assert!(check.contains("`spec.md`"), "{check}");
    assert!(check.contains("`correct_words`"), "{check}");
    let fix = comment_above(FIX);
    assert!(fix.contains("planner"), "{fix}");
}

// The step `ste_check_plan` in a run.

#[test]
fn good_papers_go_to_the_tests_question_with_the_result_of_the_attack() {
    let done = go_with(Sim::new(good, nothing), true);
    assert_eq!(done.run.state.status, Status::Waiting);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(done.worker.calls(), ["plan", "attack_plan"]);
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
    let want = ["plan", "attack_plan", "correct_plan", "attack_plan_2"];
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
    assert_eq!(done.worker.calls(), ["plan", "attack_plan"]);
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
    assert_eq!(done.worker.calls(), ["plan", "attack_plan", FIX]);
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
    assert_eq!(done.worker.calls(), ["plan", "attack_plan", FIX]);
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
    let want = ["plan", "attack_plan", FIX, FIX, FIX];
    assert_eq!(done.worker.calls(), want);
    let checks = done.checks();
    assert_eq!(checks.len(), 4, "{checks:?}");
    assert!(checks.iter().all(|(ok, _)| !ok), "{checks:?}");
}

#[test]
fn not_checked_is_good_and_goes_into_the_log() {
    let done = go_with(Sim::new(nocheck_readme, nothing), true);
    assert_eq!(done.at(), Some("look_at_tests"), "{}", done.note());
    assert_eq!(done.worker.calls(), ["plan", "attack_plan"]);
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
    for top in [root(), done.dir.clone()] {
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
    ]
}

/// A project with a run folder. The planner changed only `tests/a.rs`
/// after the yes, and `log` is the log of the run.
fn changed_test(log: &[String]) -> PathBuf {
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
    dir
}

/// Runs the line `skip_if` of `look_at_tests` of the default sheet in the
/// project `dir`. Gives the result and the output.
fn skip(dir: &Path) -> (bool, String) {
    let graph = default_graph();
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

// The rules page and the documents.

fn has_all(rel: &str, sentences: &[&str]) {
    let page = text(rel);
    for sentence in sentences {
        assert!(page.contains(sentence), "{rel}: {sentence}");
    }
}

/// The text of the part `## title` of a document.
fn section(rel: &str, title: &str) -> String {
    let page = text(rel);
    let head = format!("## {title}");
    let mut found = Vec::new();
    let mut inside = false;
    for line in page.lines() {
        if line.starts_with("## ") {
            inside = line == head;
        } else if inside {
            found.push(line);
        }
    }
    assert!(!found.is_empty(), "{rel}: no part {title}");
    found.join("\n")
}

/// The new sentences of rule 19 of the planner page.
const PLANNER: [&str; 8] = [
    "The step `ste_check_plan` runs that command on `spec.md` and each `.md` file of the paper `tests`.",
    "It runs before the tests question, also for a planner with no shell.",
    "A bad result goes to the step `correct_words`, with the name of each bad file and its sentences.",
    "In the step `correct_words`, correct only the sentences that the result of the step before names.",
    "Keep their meaning, each decision, each example and each numbered point.",
    "Change no other sentence, no code and no other file.",
    "A result with `refused` names a file with a link.",
    "Write that file again as a plain file.",
];

#[test]
fn the_planner_page_tells_the_correction_of_the_words() {
    has_all("roles/planner.md", &PLANNER);
    // The new sentences are in rule 19, the last rule.
    let page = text("roles/planner.md");
    let (_, rule) = page.split_once("\n19. ").expect("no rule 19");
    for sentence in PLANNER {
        assert!(rule.contains(sentence), "not in rule 19: {sentence}");
    }
    assert!(!rule.contains("\n20. "), "rule 19 is not the last");
}

/// The new sentences of the part "The sheet" of `AGENTS.md`.
const SHEET: [&str; 9] = [
    "The command step `ste_check_plan` has no AI.",
    "It comes after the attack steps and before `look_at_tests`.",
    "It checks `spec.md` and each `.md` file of the paper `tests` with the command of the `ste` line.",
    "A bad result goes to the planner step `correct_words`, and then to `ste_check_plan` again.",
    "`correct_words` has `max_tries: 3`.",
    "With no `ste` line, the step runs no checker.",
    "A good result starts with the result of the step before the check.",
    "Thus the note at `look_at_tests` keeps the result of the attack.",
    "The line `skip_if` of `look_at_tests` does not count the lines of `ste_check_plan` in the log.",
];

/// The new sentences of the part "Safety rules" of `AGENTS.md`.
const SAFETY: [&str; 5] = [
    "`ste_check_plan` checks the spec and the paper tests before the tests question, from 30 November 2026.",
    "The cause: in a run of this project, no step checked the `spec.md` of the Claude planner.",
    "The Claude planner keeps `deny: Bash`. The person decided this on 30 November 2026.",
    "`ste_check_plan` runs with no sandbox.",
    "It refuses a link and a file with a second hard link in the two papers.",
];

/// The sentence of before, and the sentence of today, about the end of
/// the attacks.
const THIRD_OLD: &str = "After the third correction, the person sees the tests.";
const THIRD_NEW: &str = "After the third correction, `ste_check_plan` checks the words. Then the person sees the tests.";

#[test]
fn agents_md_tells_the_sheet_and_the_safety_rules() {
    let sheet = section("AGENTS.md", "The sheet");
    for sentence in SHEET {
        assert!(sheet.contains(sentence), "The sheet: {sentence}");
    }
    let safety = section("AGENTS.md", "Safety rules");
    for sentence in SAFETY {
        assert!(safety.contains(sentence), "Safety rules: {sentence}");
    }
    has_all("AGENTS.md", &[THIRD_NEW]);
    let page = text("AGENTS.md");
    assert!(!page.contains(THIRD_OLD), "AGENTS.md: {THIRD_OLD}");
    let row = |l: &str| l.starts_with("| `tests/ste_check_plan.rs`");
    assert!(page.lines().any(row), "no row for the test file");
}

#[test]
fn the_chat_page_tells_the_not_checked_lines_at_the_tests_question() {
    let page = text("skills/codeumbrella/SKILL.md");
    let first =
        "At `look_at_tests`, read the last line of `ste_check_plan` in `log.jsonl` of the run.";
    let line = page.lines().find(|l| l.contains(first));
    let line = line.unwrap_or_else(|| panic!("no line: {first}"));
    let tell = "Tell the person each line with `not checked:` before the person answers.";
    assert!(line.contains(tell), "{line}");
}

#[test]
fn the_guides_name_the_new_steps() {
    has_all(
        "README.md",
        &[
            "Before the tests question, the step `ste_check_plan` checks `spec.md` and each `.md` file of the paper tests.",
            "A violation goes back to the planner, in the step `correct_words`.",
            "At the tests question, the chat tells you each line `not checked:` of that step.",
        ],
    );
    let page = text("ARCHITECTURE.md");
    for word in [STEP, FIX, THIRD_NEW] {
        assert!(page.contains(word), "ARCHITECTURE.md: {word}");
    }
    assert!(!page.contains(THIRD_OLD), "ARCHITECTURE.md: {THIRD_OLD}");
}
