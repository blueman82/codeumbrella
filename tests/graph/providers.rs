//! Tests of the lines `provider`, `model` and `effort` of the sheet, and of
//! the block `global_override`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

/// The three lines of each worker step.
const KEYS: [&str; 3] = ["provider", "model", "effort"];

/// A good sheet with one worker step, with no block `global_override`.
const GOOD: &str = r"start: a
steps:
  a: {role: planner, provider: claude, model: opus, effort: high}
";

/// Missing lines in two steps, in one fan part and in the inspector.
const MISSING: &str = r"start: a
inspector: {role: inspector, provider: claude, model: m, max_starts: 3, max_dollars: 2}
steps:
  a: {role: planner, model: opus, effort: low, next: b}
  b: {role: builder, provider: codex, next: c}
  c: {type: fan, fan: [d, e], next: f}
  d: {role: checker}
  e: {role: safety, provider: claude, model: opus, effort: low}
  f: {type: person}
";

/// A fan step and one part. `ONE` and `TWO` get the lines of each step.
const FAN: &str = r"start: a
steps:
  a:
    type: fan
    fan: [b]
    ONE
  b:
    role: planner
    TWO
";

/// The three good lines of a step in block form.
const LINES: &str = "provider: codex\n    model: gpt-6.2-sol\n    effort: high";

/// The characters that `model` and `effort` must not have.
const BAD: &str = " \"}{'\\/;$=,\t\n:#é*";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Loads a sheet from a file, as the command does.
fn load(text: &str) -> Result<Graph> {
    let dir = common::temp_folder("graph-providers");
    let path = dir.join("graph.yaml");
    fs::write(&path, text).unwrap();
    Graph::load(&path, &root().join("roles"))
}

/// The error of a bad sheet.
fn error(text: &str) -> String {
    match load(text) {
        Ok(_) => panic!("not refused: {text}"),
        Err(e) => format!("{e:#}"),
    }
}

fn refused(text: &str) -> bool {
    load(text).is_err()
}

/// Fails if the check refuses the sheet.
fn good(text: &str) {
    if let Err(e) = load(text) {
        panic!("{e:#}\n{text}");
    }
}

/// Fails if no line of `text` is `want`.
fn has(text: &str, want: &str) {
    let found = text.lines().any(|l| l.trim() == want);
    assert!(found, "no line {want:?} in:\n{text}");
}

/// A sheet with one worker step that has these three values.
fn worker(provider: &str, model: &str, effort: &str) -> String {
    let values = format!("provider: {provider}, model: {model}");
    format!("start: a\nsteps:\n  a: {{role: planner, {values}, effort: {effort}}}\n")
}

/// `GOOD` with a block `global_override`.
fn with_block(lines: &str) -> String {
    format!("global_override: {{{lines}}}\n{GOOD}")
}

#[test]
fn the_error_names_each_step_and_each_missing_line() {
    let said = error(MISSING);
    has(&said, "step a: add `provider:`");
    has(&said, "step b: add `model:`, `effort:`");
    has(&said, "step d: add `provider:`, `model:`, `effort:`");
    has(&said, "the inspector line: add `effort:`");
    for name in ["c", "e", "f"] {
        assert!(!said.contains(&format!("step {name}:")), "{said}");
    }
}

#[test]
fn each_missing_line_of_a_step_and_of_the_inspector_is_an_error() {
    let all = ["provider: claude", "model: opus", "effort: high"];
    for (i, key) in KEYS.iter().enumerate() {
        let mut two = all.to_vec();
        two.remove(i);
        let two = two.join(", ");
        let step = format!("start: a\nsteps:\n  a: {{role: planner, {two}}}\n");
        has(&error(&step), &format!("step a: add `{key}:`"));
        let role = "role: inspector, max_starts: 3, max_dollars: 2";
        let line = format!("inspector: {{{role}, {two}}}\n{GOOD}");
        let want = format!("the inspector line: add `{key}:`");
        has(&error(&line), &want);
    }
    good(GOOD);
}

#[test]
fn a_tool_line_gives_an_error_that_tells_to_write_provider() {
    let text = r"start: a
inspector: {role: inspector, tool: codex, model: m, effort: low, max_starts: 3, max_dollars: 2}
steps:
  a: {role: planner, tool: claude, model: opus, effort: low, next: b}
  b: {role: builder, tool: codex, next: c}
  c: {role: builder}
";
    let said = error(text);
    has(&said, "step a: write `provider:`, not `tool:`");
    has(&said, "step b: write `provider:`, not `tool:`");
    has(&said, "step b: add `model:`, `effort:`");
    has(&said, "step c: add `provider:`, `model:`, `effort:`");
    has(&said, "the inspector line: write `provider:`, not `tool:`");
    // A step with `tool:` gets one line about its provider, not two.
    assert!(!said.contains("step a: add"), "{said}");
}

#[test]
fn a_provider_that_is_not_claude_or_codex_is_an_error() {
    for name in ["claude", "codex"] {
        good(&worker(name, "opus", "high"));
    }
    let bad = ["gemini", "Claude", "CODEX", "'claude '", "''"];
    for name in bad {
        assert!(refused(&worker(name, "opus", "high")), "{name}");
    }
}

#[test]
fn a_model_or_effort_with_a_bad_character_is_an_error() {
    for value in ["opus", "gpt-6.2-sol", "a_b.c-1", "xhigh", "A9", "a-b"] {
        good(&worker("claude", value, "high"));
        good(&worker("claude", "opus", value));
    }
    let mut bad = vec![String::new()];
    // A value that starts with `-` looks like an option.
    bad.extend(["-x", "--dangerous", "-", "-1"].map(str::to_owned));
    bad.extend(BAD.chars().map(|c| format!("a{c}b")));
    for value in bad {
        // A JSON text is also a YAML text.
        let shown = Value::from(value).to_string();
        let model = worker("claude", &shown, "high");
        assert!(refused(&model), "model {shown}");
        let effort = worker("claude", "opus", &shown);
        assert!(refused(&effort), "effort {shown}");
    }
}

#[test]
fn only_a_worker_step_can_have_one_of_the_three_lines() {
    let person = "start: a\nsteps:\n  a:\n    type: person\n";
    let command = "start: a\nsteps:\n  a:\n    type: command\n    run: [[true]]\n";
    let one = ["provider: claude", "model: opus", "effort: high"];
    for base in [person, command] {
        good(base);
        for line in one {
            let text = format!("{base}    {line}\n");
            assert!(refused(&text), "{text}");
        }
    }
    let fan = FAN.replace("TWO", LINES);
    good(&fan.replace("ONE", ""));
    for line in one {
        assert!(refused(&fan.replace("ONE", line)), "a fan with {line}");
    }
}

#[test]
fn with_the_override_on_each_of_its_three_values_is_necessary() {
    let all = ["provider: codex", "model: m", "effort: low"];
    good(&with_block(&format!("enabled: true, {}", all.join(", "))));
    for (i, key) in KEYS.iter().enumerate() {
        let mut two = all.to_vec();
        two.remove(i);
        let block = format!("enabled: true, {}", two.join(", "));
        let want = format!("global_override: add `{key}:`");
        has(&error(&with_block(&block)), &want);
    }
    let want = "global_override: add `provider:`, `model:`, `effort:`";
    has(&error(&with_block("enabled: true")), want);
}

#[test]
fn with_the_override_off_its_values_are_not_necessary() {
    good(&with_block("enabled: false"));
    good(&with_block("enabled: false, model: m"));
}

#[test]
fn the_override_does_not_replace_a_missing_line_of_a_step() {
    let on = "enabled: true, provider: codex, model: m, effort: low";
    let said = error(&format!("global_override: {{{on}}}\n{MISSING}"));
    has(&said, "step a: add `provider:`");
    has(&said, "step b: add `model:`, `effort:`");
    has(&said, "the inspector line: add `effort:`");
}

#[test]
fn a_bad_value_of_the_override_is_an_error_on_and_off() {
    let words = "global_override: a bad model or effort line";
    let all = [
        ("provider: gemini, model: m, effort: low", "gemini"),
        ("provider: codex, model: 'a b', effort: low", words),
        ("provider: codex, model: m, effort: '-x'", words),
    ];
    for on in ["true", "false"] {
        for (bad, cause) in all {
            let said = error(&with_block(&format!("enabled: {on}, {bad}")));
            assert!(said.contains(cause), "{on}, {bad}: {said}");
        }
    }
    let values = "provider: codex, model: m, effort: low";
    let said = error(&with_block(values));
    assert!(said.contains("`enabled`"), "{said}");
    let more = format!("enabled: true, {values}, role: builder");
    let said = error(&with_block(&more));
    assert!(said.contains("unknown field `role`"), "{said}");
}

#[test]
fn the_example_sheet_gives_each_worker_its_three_lines() {
    let path = root().join("graph.example.yaml");
    let text = fs::read_to_string(&path).unwrap();
    good(&text);
    let sheet: Value = yaml_serde::from_str(&text).unwrap();
    let steps = sheet["steps"].as_object().expect("the steps");
    let mut workers = 0;
    for (name, step) in steps {
        let Some(role) = step["role"].as_str() else {
            for key in KEYS {
                assert!(step[key].is_null(), "{name}: {key}");
            }
            continue;
        };
        // A fan has the role of its parts, and no line of a worker.
        if step["type"] == "fan" {
            for key in KEYS {
                assert!(step[key].is_null(), "{name}: {key}");
            }
            continue;
        }
        workers += 1;
        let hard = ["planner", "attacker", "verifier", "task_planner"].contains(&role);
        // The last attack looks at the plan with a different model.
        let hard = hard && !["attack_plan_4", "attack_plan_5"].contains(&name.as_str());
        let model = if hard { "opus" } else { "sonnet" };
        assert_eq!(step["provider"], "claude", "{name}");
        assert_eq!(step["model"], model, "{name}");
        assert_eq!(step["effort"], "medium", "{name}");
    }
    assert!(workers > 0, "no worker step");
    let last = &sheet["steps"]["attack_plan_4"];
    assert_eq!(last["model"], "sonnet", "{last}");
    let line = &sheet["inspector"];
    assert_eq!(line["provider"], "claude", "{line}");
    assert_eq!(line["model"], "sonnet", "{line}");
    assert_eq!(line["effort"], "medium", "{line}");
    let block = json!({
        "enabled": false, "provider": "claude",
        "model": "sonnet", "effort": "medium",
    });
    assert_eq!(sheet["global_override"], block);
}
