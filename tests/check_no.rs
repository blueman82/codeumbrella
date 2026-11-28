//! Tests: after a no, the step `check_no` comes right after the build. The
//! worker is simulated. Only the step `look_for_no` keeps its commands.

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The summary of a bad result of `check_no`.
const LIST: &str = "1. not found";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap()
}

fn default_sheet() -> Graph {
    let roles = root().join("roles");
    Graph::load(&root().join("graph.example.yaml"), &roles).unwrap()
}

/// A new empty project folder, with its full path.
fn project() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-check-no-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

/// The default sheet for a run in `dir`. The step `look_for_no` reads the
/// log there. Each other command step does nothing.
fn sheet(dir: &Path) -> Graph {
    let mut graph = default_sheet();
    let full = format!("{}/.codeumbrella/runs/{{run}}", dir.display());
    for (name, step) in &mut graph.steps {
        if name == "look_for_no" {
            for word in step.run.iter_mut().flatten() {
                *word = word.replace(".codeumbrella/runs/{run}", &full);
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    graph
}

/// A simulated worker. The step `check_no` gives `bad` bad results first.
/// It records each step with the result before it.
struct Sim {
    bad: Mutex<u32>,
    calls: Mutex<Vec<(String, String)>>,
}

impl Sim {
    fn new(bad: u32) -> Self {
        Self {
            bad: Mutex::new(bad),
            calls: Mutex::default(),
        }
    }

    /// The results before each call of the step `name`.
    fn got(&self, name: &str) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        let mine = calls.iter().filter(|(s, _)| s == name);
        mine.map(|(_, before)| before.clone()).collect()
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map_or_else(String::new, |o| o.summary.clone());
        let entry = (job.step.to_owned(), before);
        self.calls.lock().unwrap().push(entry);
        for paper in job.writes {
            let folder = job.dir.join("papers").join(paper);
            fs::write(folder.join("file.md"), job.step)?;
        }
        let mut left = self.bad.lock().unwrap();
        let bad = job.step == "check_no" && *left > 0;
        let summary = if bad {
            *left -= 1;
            LIST.to_owned()
        } else {
            format!("{} ran", job.step)
        };
        let ok = !bad;
        Ok(Outcome { ok, summary })
    }
}

/// A new run with one file in its work folder.
fn start(dir: &Path, graph: &Graph) -> Run {
    let folder = dir.join(".codeumbrella/runs/run-1");
    let run = Run::start(folder, "a task", graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run
}

fn go(run: &mut Run, graph: &Graph, worker: &Sim) {
    let roles = root().join("roles");
    run.go(graph, &roles, worker).unwrap();
}

/// Answers the open question and goes on.
fn answer(run: &mut Run, graph: &Graph, worker: &Sim, ok: bool) {
    let words = if ok { "" } else { "Change the heading." };
    run.answer(ok, words).unwrap();
    go(run, graph, worker);
}

/// Says yes to the first tests and goes to the PR question.
fn to_approval(run: &mut Run, graph: &Graph, worker: &Sim) {
    go(run, graph, worker);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(run, graph, worker, true);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
}

/// A no at the PR question, then a yes for the new tests.
fn no_then_yes(run: &mut Run, graph: &Graph, worker: &Sim) {
    answer(run, graph, worker, false);
    assert_eq!(run.state.at.as_deref(), Some("look_at_tests"));
    answer(run, graph, worker, true);
}

/// The log after the last answer at `look_at_tests`: each line is the step
/// and `good` or `bad`.
fn after_yes(run: &Run) -> Vec<String> {
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let mut found = Vec::new();
    for line in log.lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let step = value["step"].as_str().unwrap();
        let ok = value["ok"].as_bool().unwrap();
        if step == "look_at_tests" {
            found.clear();
        } else {
            let word = if ok { "good" } else { "bad" };
            found.push(format!("{step} {word}"));
        }
    }
    found
}

/// The first lines of `after` are the lines of `want`.
fn begins(after: &[String], want: &[&str]) {
    let first = after.iter().take(want.len());
    let first: Vec<&str> = first.map(String::as_str).collect();
    assert_eq!(first, want, "{after:?}");
}

#[test]
fn a_first_build_goes_to_simplify_with_no_worker_of_check_no() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(9);
    to_approval(&mut run, &graph, &worker);
    let want = [
        "mark good",
        "copy_tests good",
        "build good",
        "look_for_no good",
        "simplify good",
    ];
    begins(&after_yes(&run), &want);
    let checks = worker.got("check_no");
    assert!(checks.is_empty(), "{checks:?}");
}

#[test]
fn after_a_no_a_build_with_all_points_done_goes_on_to_simplify() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(0);
    to_approval(&mut run, &graph, &worker);
    no_then_yes(&mut run, &graph, &worker);
    let want = [
        "mark good",
        "copy_tests good",
        "build good",
        "look_for_no bad",
        "check_no good",
        "simplify good",
    ];
    begins(&after_yes(&run), &want);
    assert_eq!(worker.got("check_no").len(), 1);
    assert_eq!(worker.got("build").len(), 2);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
}

#[test]
fn after_a_no_a_point_not_done_goes_back_to_build_with_the_list() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(1);
    to_approval(&mut run, &graph, &worker);
    no_then_yes(&mut run, &graph, &worker);
    let want = [
        "mark good",
        "copy_tests good",
        "build good",
        "look_for_no bad",
        "check_no bad",
        "build good",
        "look_for_no bad",
        "check_no good",
        "simplify good",
    ];
    begins(&after_yes(&run), &want);
    let builds = worker.got("build");
    assert_eq!(builds.last().map(String::as_str), Some(LIST));
    // The first plan and the no. A bad check uses no try of the plan.
    assert_eq!(run.state.tries.get("plan"), Some(&2));
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
}

#[test]
fn a_no_for_the_tests_before_the_first_build_also_gets_the_check() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(0);
    go(&mut run, &graph, &worker);
    answer(&mut run, &graph, &worker, false);
    answer(&mut run, &graph, &worker, true);
    let want = [
        "mark good",
        "copy_tests good",
        "build good",
        "look_for_no bad",
        "check_no good",
        "simplify good",
    ];
    begins(&after_yes(&run), &want);
}

#[test]
fn a_third_bad_result_of_check_no_stops_the_run() {
    let dir = project();
    let graph = sheet(&dir);
    let mut run = start(&dir, &graph);
    let worker = Sim::new(3);
    to_approval(&mut run, &graph, &worker);
    no_then_yes(&mut run, &graph, &worker);
    let want = [
        "mark good",
        "copy_tests good",
        "build good",
        "look_for_no bad",
        "check_no bad",
        "build good",
        "look_for_no bad",
        "check_no bad",
        "build good",
        "look_for_no bad",
        "check_no bad",
        "build good",
        "look_for_no bad",
    ];
    let after = after_yes(&run);
    assert_eq!(after.len(), want.len(), "{after:?}");
    begins(&after, &want);
    assert_eq!(run.state.status, Status::Stopped);
    assert_eq!(run.state.at.as_deref(), Some("check_no"));
    let note = &run.state.note;
    assert!(note.contains("check_no"), "{note}");
    assert!(note.contains("maximum of 3"), "{note}");
    assert_eq!(worker.got("check_no").len(), 3);
    // Only the first build of the run went on to the simplifier.
    assert_eq!(worker.got("simplify").len(), 1);

    // After `resume`, the check looks at the last build.
    run.state.tries.remove("check_no");
    go(&mut run, &graph, &worker);
    assert_eq!(worker.got("check_no").len(), 4);
    let at = run.state.at.as_deref();
    assert_eq!(at, Some("approval"), "{}", run.state.note);
}

/// Does only the step `look_for_no`, with this log in the run folder.
fn only_look(log: Option<&str>) -> Status {
    let dir = project();
    let mut graph = sheet(&dir);
    let alone = graph.steps.get_mut("look_for_no").unwrap();
    alone.next = None;
    alone.on_bad = None;
    let mut run = start(&dir, &graph);
    if let Some(log) = log {
        fs::write(run.dir.join("log.jsonl"), log).unwrap();
    }
    run.state.at = Some("look_for_no".to_owned());
    go(&mut run, &graph, &Sim::new(0));
    run.state.status
}

#[test]
fn only_a_no_of_the_person_makes_look_for_no_bad() {
    let quiet = concat!(
        r#"{"step":"plan","ok":false,"summary":"x"}"#,
        "\n",
        r#"{"step":"look_at_tests","ok":true,"summary":"x"}"#,
        "\n",
        r#"{"step":"build","ok":false,"summary":"x"}"#,
        "\n",
        r#"{"step":"check","ok":false,"summary":"x"}"#,
        "\n",
        r#"{"step":"approval","ok":true,"summary":"x"}"#,
        "\n",
    );
    assert_eq!(only_look(Some(quiet)), Status::Done);
    for name in ["look_at_tests", "approval"] {
        let no = format!(r#"{{"step":"{name}","ok":false,"summary":"x"}}"#);
        let log = format!("{no}\n{quiet}");
        assert_eq!(only_look(Some(&log)), Status::Stopped, "{name}");
    }
}

#[test]
fn look_for_no_is_bad_when_it_cannot_read_the_log() {
    assert_eq!(only_look(None), Status::Stopped);
    assert_eq!(only_look(Some("not json\n")), Status::Stopped);
}

#[test]
fn the_default_sheet_has_check_no_between_build_and_simplify() {
    let graph = default_sheet();
    let build = graph.step("build").unwrap();
    assert_eq!(build.next.as_deref(), Some("look_for_no"));
    assert_eq!(build.on_bad.as_deref(), Some("plan"));
    assert_eq!(build.max_tries, Some(6));

    let look = graph.step("look_for_no").unwrap();
    assert_eq!(look.kind, Kind::Command);
    assert_eq!(look.next.as_deref(), Some("simplify"));
    assert_eq!(look.on_bad.as_deref(), Some("check_no"));

    let check = graph.step("check_no").unwrap();
    assert_eq!(check.kind, Kind::Worker);
    assert_eq!(check.role.as_deref(), Some("reviewer"));
    assert_eq!(check.reads, ["spec"]);
    assert!(check.writes.is_empty(), "{:?}", check.writes);
    assert_eq!(check.max_tries, Some(3));
    assert_eq!(check.next.as_deref(), Some("simplify"));
    assert_eq!(check.on_bad.as_deref(), Some("build"));

    for (name, step) in &graph.steps {
        let targets = [&step.next, &step.on_bad];
        let to_look = targets.contains(&&Some("look_for_no".to_owned()));
        assert_eq!(to_look, name == "build", "{name} to look_for_no");
        let to_check = targets.contains(&&Some("check_no".to_owned()));
        assert_eq!(to_check, name == "look_for_no", "{name} to check_no");
    }
}

#[test]
fn rule_1_of_the_reviewer_tells_the_step_check_no() {
    let page = text("roles/reviewer.md");
    let (_, from_one) = page.split_once("\n1. ").expect("no rule 1");
    let (one, _) = from_one.split_once("\n2. ").expect("no rule 2");
    let words = [
        "`check_no`",
        "Points of the no",
        "`found`",
        "`not found`",
        "`removed`",
        "grep",
    ];
    for word in words {
        assert!(one.contains(word), "{word}: {one}");
    }
}

/// The sub-points of rule `number` of a rules page: one line for each.
fn sub_points(rel: &str, number: u32) -> Vec<String> {
    let page = text(rel);
    let head = format!("{number}. ");
    let mut lines = page.lines().skip_while(|l| !l.starts_with(&head));
    assert!(lines.next().is_some(), "{rel}: no rule {number}");
    let inside = lines.take_while(|l| l.starts_with(' '));
    let subs = inside.map(str::trim_start);
    let subs = subs.filter(|l| l.starts_with("- "));
    subs.map(str::to_owned).collect()
}

/// One sub-point has all of `words`.
fn one_has(subs: &[String], words: &[&str]) {
    let found = subs.iter().any(|s| words.iter().all(|w| s.contains(w)));
    assert!(found, "no sub-point with {words:?}: {subs:?}");
}

#[test]
fn the_sub_points_of_rule_1_give_each_result_of_check_no() {
    let subs = sub_points("roles/reviewer.md", 1);
    one_has(&subs, &["`check_no`"]);
    one_has(&subs, &["other points of the spec"]);
    let words = [
        "`found`",
        "`not found`",
        "`removed`",
        "`kept`",
        "`not kept`",
        "`paper`",
        "`later step`",
    ];
    for word in words {
        one_has(&subs, &[word]);
    }
    let result = ["`not found`", "`not kept`", "`ok: false`", "`ok: true`"];
    one_has(&subs, &result);
    // A spec with no part `Points of the no` is a good result.
    one_has(&subs, &["`Points of the no`", "`ok: true`"]);
    one_has(&subs, &["100 words"]);
}

#[test]
fn the_learner_page_makes_no_lesson_from_look_for_no() {
    let subs = sub_points("roles/learner.md", 4);
    one_has(&subs, &["`look_for_no`"]);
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

#[test]
fn the_documents_tell_the_new_step() {
    let agents = section("AGENTS.md", "The sheet");
    for word in ["`check_no`", "`look_for_no`"] {
        assert!(agents.contains(word), "AGENTS.md: {word}");
    }
    let route = section("ARCHITECTURE.md", "The path of a task");
    for word in ["check_no", "look_for_no"] {
        assert!(route.contains(word), "ARCHITECTURE.md: {word}");
    }
    let table = section("AGENTS.md", "Structure");
    assert!(table.contains("`tests/check_no.rs`"), "{table}");
}

/// The comment lines right above the step `name` in the default sheet.
fn comment_above(name: &str) -> String {
    let sheet = text("graph.example.yaml");
    let lines: Vec<&str> = sheet.lines().collect();
    let head = format!("  {name}:");
    let at = lines.iter().position(|l| *l == head).expect(&head);
    let mut found = Vec::new();
    for line in lines[..at].iter().rev() {
        if !line.trim_start().starts_with('#') {
            break;
        }
        found.push(line.trim_start().trim_start_matches('#').trim());
    }
    found.reverse();
    found.join(" ")
}

#[test]
fn the_comments_of_the_sheet_tell_the_two_new_steps() {
    let look = comment_above("look_for_no");
    assert!(look.contains("check_no"), "{look}");
    let check = comment_above("check_no");
    for word in ["not found", "build"] {
        assert!(check.contains(word), "{word}: {check}");
    }
}

#[test]
fn the_chat_page_tells_each_point_after_a_stop_at_check_no() {
    let part = section("skills/codeumbrella/SKILL.md", "After each command");
    let found = part
        .lines()
        .any(|l| l.contains("`check_no`") && l.contains("Stopped"));
    assert!(found, "no line for a stop at check_no");
    assert!(part.contains("`not found`"), "{part}");
}
