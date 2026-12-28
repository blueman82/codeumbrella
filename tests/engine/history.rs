//! Tests of the sheet lines `history` and `again_model` of a step. The
//! commands of `history` tell the number of a try and a text for the worker.
//! A simulated worker does the steps. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// The step `a` is bad and goes to `w`. A bad `w` goes to `p`. The word
/// `TOLD` becomes the output of `history`.
const SHEET: &str = r#"start: a
steps:
  a: {role: checker, provider: claude, model: m, effort: low, on_bad: w, next: end}
  w:
    role: builder
    provider: claude
    model: weak
    effort: low
    max_tries: 3
    again_model: {claude: strong}
    history: [[printf, "%s", "TOLD"]]
    on_bad: p
    next: end
  p: {role: planner, provider: claude, model: m, effort: low, max_tries: 1, next: end}
  end: {type: command, run: [["true"]]}
"#;

/// The lines that each worker step has.
const WORKER: &str = "role: builder, provider: claude, model: m, effort: low";

/// One start of the simulated worker.
struct Call {
    step: String,
    model: String,
    before: String,
}

/// A simulated worker. Only the step `a` is bad.
#[derive(Default)]
struct Sim {
    calls: Mutex<Vec<Call>>,
}

impl Sim {
    /// The names of the started steps, in their sequence.
    fn steps(&self) -> Vec<String> {
        let calls = self.calls.lock().unwrap();
        calls.iter().map(|c| c.step.clone()).collect()
    }

    /// The model and the result before of the one start of `step`.
    fn got(&self, step: &str) -> (String, String) {
        let calls = self.calls.lock().unwrap();
        let call = calls.iter().find(|c| c.step == step);
        let call = call.unwrap_or_else(|| panic!("no start of {step}"));
        (call.model.clone(), call.before.clone())
    }
}

impl Worker for Sim {
    fn run(&self, job: &Job) -> Result<Outcome> {
        let before = job.before.map(|o| o.summary.clone());
        let call = Call {
            step: job.step.to_owned(),
            model: job.model.unwrap_or_default().to_owned(),
            before: before.unwrap_or_default(),
        };
        self.calls.lock().unwrap().push(call);
        let ok = job.step != "a";
        let summary = format!("{} ran", job.step);
        Ok(Outcome { ok, summary })
    }
}

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// Starts a run of the sheet `text`. The step `w` has `tries` tries before.
fn go_from(text: &str, tries: u32) -> (Run, Sim, common::TempDir) {
    let dir = common::temp_folder("history-line");
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    graph.check(&roles()).unwrap();
    let mut run = Run::start(dir.join("run-1"), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    if tries > 0 {
        run.state.tries.insert("w".to_owned(), tries);
    }
    let sim = Sim::default();
    run.go(&graph, &roles(), &sim).unwrap();
    (run, sim, dir)
}

/// Starts a run where `history` prints `told`. In `told`, `\n` is a line end.
fn go(told: &str) -> (Run, Sim, common::TempDir) {
    go_from(&SHEET.replace("TOLD", told), 0)
}

/// Checks that the run is complete, and that `w` used this try.
fn done_at(run: &Run, tries: u32) {
    assert_eq!(run.state.status, Status::Done, "{}", run.state.note);
    assert_eq!(run.state.tries.get("w"), Some(&tries));
}

#[test]
fn the_first_line_is_the_try_and_the_worker_gets_the_other_lines() {
    let (run, sim, _dir) = go(r"2\nEarlier: one\nEarlier: two");
    done_at(&run, 2);
    let (model, before) = sim.got("w");
    assert_eq!(before, "a ran\nEarlier: one\nEarlier: two");
    assert_eq!(model, "strong");
}

#[test]
fn the_first_try_has_the_usual_model() {
    let (run, sim, _dir) = go("1");
    done_at(&run, 1);
    let (model, before) = sim.got("w");
    assert_eq!(before, "a ran");
    assert_eq!(model, "weak");
}

/// A model name of one provider is an error for the other provider. With no
/// name for its provider, the worker keeps its usual model.
#[test]
fn a_try_above_1_gets_the_model_of_its_provider() {
    let two = "{claude: strong, codex: large}";
    let text = SHEET.replace("TOLD", "2");
    let text = text.replace("{claude: strong}", two);
    let codex = text.replace("    provider: claude\n", "    provider: codex\n");
    let gone = codex.replace(two, "{claude: strong}");
    for (text, want) in [(text, "strong"), (codex, "large"), (gone, "weak")] {
        let (run, sim, _dir) = go_from(&text, 0);
        done_at(&run, 2);
        assert_eq!(sim.got("w").0, want);
    }
}

/// The commands can give the same number again and again. Then no try counts.
#[test]
fn the_number_replaces_the_count_of_before() {
    let text = SHEET.replace("TOLD", "1");
    let (run, sim, _dir) = go_from(&text, 3);
    done_at(&run, 1);
    assert_eq!(sim.got("w").0, "weak");
}

#[test]
fn a_number_above_the_maximum_stops_the_run_with_the_text() {
    let (run, sim, _dir) = go(r"4\nParked: it stays bad.");
    let note = &run.state.note;
    assert_eq!(run.state.status, Status::Stopped, "{note}");
    assert_eq!(run.state.at.as_deref(), Some("w"), "{note}");
    assert_eq!(sim.steps(), ["a"]);
    let start = "Step w reached its maximum of 3 tries.";
    assert!(note.starts_with(start), "{note}");
    assert!(note.contains("Parked: it stays bad."), "{note}");
}

#[test]
fn the_number_0_is_a_bad_result_with_no_worker() {
    let (run, sim, _dir) = go(r"0\nNew plan: it came back.\n- one");
    done_at(&run, 0);
    assert_eq!(sim.steps(), ["a", "p"]);
    let want = "New plan: it came back.\n- one";
    assert_eq!(sim.got("p").1, want);
    let log = fs::read_to_string(run.dir.join("log.jsonl")).unwrap();
    let lines = log.lines().map(|l| serde_json::from_str(l).unwrap());
    let mut lines: Vec<Value> = lines.collect();
    lines.retain(|l| l["step"] == "w");
    assert_eq!(lines.len(), 1, "{log}");
    assert_eq!(lines[0]["ok"], false, "{log}");
    assert_eq!(lines[0]["summary"], want, "{log}");
}

/// An error of the commands must not give a try for nothing.
#[test]
fn with_no_number_the_start_counts_as_before() {
    for told in ["", "x", "-1", "2.5", r"one\n2", "99999999999"] {
        let (run, sim, _dir) = go(told);
        done_at(&run, 1);
        let (model, before) = sim.got("w");
        assert_eq!(before, "a ran", "{told:?}");
        assert_eq!(model, "weak", "{told:?}");
    }
    let bad = SHEET.replace(r#"[[printf, "%s", "TOLD"]]"#, r#"[["false"]]"#);
    let gone = SHEET.replace("printf,", "no-such-command-42,");
    for text in [bad, gone] {
        let (run, sim, _dir) = go_from(&text, 1);
        done_at(&run, 2);
        assert_eq!(sim.got("w").0, "strong");
        let (run, sim, _dir) = go_from(&text, 3);
        let note = &run.state.note;
        assert_eq!(run.state.status, Status::Stopped, "{note}");
        assert_eq!(sim.steps(), ["a"]);
    }
}

#[test]
fn a_command_step_can_have_the_line_too() {
    let text = concat!(
        "start: w\nsteps:\n",
        "  w: {type: command, run: [[\"true\"]], max_tries: 3, history: [[echo, \"3\"]]}\n",
    );
    let (run, _sim, _dir) = go_from(text, 0);
    done_at(&run, 3);
}

/// Parses a sheet with the one step `a` of these lines, and checks it.
fn check(lines: &str) -> Result<()> {
    let text = format!("start: a\nsteps:\n  a: {{{lines}}}\n");
    let graph: Graph = yaml_serde::from_str(&text)?;
    graph.check(&roles())
}

#[test]
fn the_sheet_check_knows_the_two_lines() {
    let history = "history: [[echo, \"1\"]]";
    let command = "type: command, run: [[\"true\"]], max_tries: 2";
    let good = [
        format!("{WORKER}, max_tries: 2, again_model: {{claude: x, codex: y}}, {history}"),
        format!("{command}, {history}"),
    ];
    for lines in good {
        check(&lines).unwrap();
    }
    let bad = [
        format!("{WORKER}, {history}"),
        format!("{WORKER}, again_model: {{claude: x}}"),
        format!("{WORKER}, max_tries: 2, again_model: {{claude: -x}}"),
        format!("{WORKER}, max_tries: 2, again_model: {{codex: \"x y\"}}"),
        format!("{WORKER}, max_tries: 2, history: [[]]"),
        format!("{command}, again_model: {{claude: x}}"),
        format!("type: person, max_tries: 2, {history}"),
    ];
    for lines in bad {
        let error = check(&lines).expect_err(&lines);
        let error = format!("{error:#}");
        assert!(error.contains("step a"), "{lines}: {error}");
    }
    let other = format!("{WORKER}, max_tries: 2, again_model: {{other: x}}");
    assert!(check(&other).is_err(), "a name that is not a provider");
}

#[test]
fn an_enabled_override_also_replaces_the_stronger_model() {
    let dir = common::temp_folder("history-override");
    let path = dir.join("sheet.yaml");
    let block = "provider: claude, model: sonnet, effort: medium";
    for (enabled, want) in [(false, Some("strong")), (true, None)] {
        let line = format!("global_override: {{enabled: {enabled}, {block}}}\n");
        fs::write(&path, format!("{line}{SHEET}")).unwrap();
        let graph = Graph::load(&path, &roles()).unwrap();
        let step = graph.step("w").unwrap();
        let found = step.again_model.values().next();
        assert_eq!(found.map(String::as_str), want, "{enabled}");
    }
}

/// A stop with `Parked:` had all its tries. The inspector does not start it
/// again, also if its rules page does not stop it.
#[test]
fn the_inspector_starts_no_parked_step_again() {
    struct Again;
    impl Worker for Again {
        fn run(&self, job: &Job) -> Result<Outcome> {
            let ok = job.step != "a";
            let summary = if job.step == "inspect" {
                "Start again: try it.\nCause: run: x\nProof: y".to_owned()
            } else {
                "ran".to_owned()
            };
            let ok = ok || job.step == "inspect";
            Ok(Outcome { ok, summary })
        }
    }
    let line = "inspector: {role: inspector, provider: claude, model: m, effort: low, \
                max_starts: 3, max_dollars: 200}\nstart: a";
    let text = SHEET
        .replace("start: a", line)
        .replace("TOLD", r"4\nParked: it stays.");
    let dir = common::temp_folder("history-parked");
    let graph: Graph = yaml_serde::from_str(&text).unwrap();
    graph.check(&roles()).unwrap();
    let mut run = Run::start(dir.join("run-1"), "a task", &graph).unwrap();
    fs::write(run.dir.join("work/file"), "x").unwrap();
    run.go(&graph, &roles(), &Again).unwrap();
    assert_eq!(run.state.status, Status::Stopped, "{}", run.state.note);
    assert_eq!(run.state.starts, 0);
    assert_eq!(run.state.at.as_deref(), Some("w"));
}
