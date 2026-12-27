//! Tests of the provider, the model and the effort that each worker gets.
//! They start the real command with a simulated `claude` and `codex`. No
//! worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::{env, fs};

/// One start of a worker: the provider, the model and the effort.
type Call = (String, String, String);

/// A simulated `claude`. Each start writes its words into its own file.
const CLAUDE: &str = r#"for a in "$@"; do echo "$a"; done > "BIN/claude.$$"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// A simulated `codex`. Each start writes its words into its own file.
const CODEX: &str = r#"for a in "$@"; do echo "$a"; done > "BIN/codex.$$"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2""#;

/// Two worker steps, a fan with two parts, and a bad last step. So the
/// inspector starts too. `GLOBAL` gets the block `global_override`.
const SHEET: &str = r#"start: fill
GLOBAL
inspector:
  role: inspector
  provider: claude
  model: m-inspector
  effort: low
  max_starts: 3
  max_dollars: 200
steps:
  fill:
    type: command
    run:
      - [touch, ".codeumbrella/runs/{run}/work/file"]
    next: plan
  plan:
    role: planner
    provider: claude
    model: m-plan
    effort: high
    writes: [spec]
    next: build
  build:
    role: builder
    provider: codex
    model: m-build
    effort: low
    next: check
  check:
    type: fan
    fan: [one, two]
    next: end
  one:
    role: checker
    provider: claude
    model: m-one
    effort: medium
  two:
    role: safety
    provider: codex
    model: m-two
    effort: xhigh
  end:
    type: command
    run: [[false]]
"#;

/// The real command, with the simulated tools first on the `PATH`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap_or_default();
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", format!("{}:{path}", bin.display()))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella")
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Writes a simulated tool into the folder `bin` of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let bin = dir.join("bin");
    let file = bin.join(name);
    let script = script.replace("BIN", &bin.display().to_string());
    fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&file, mode).unwrap();
}

/// A project with the factory files and the two simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("providers");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let o = cu(&dir, &["init"]);
    assert!(o.status.success(), "{}", all(&o));
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "codex", CODEX);
    dir
}

/// The word directly after `key`, or `none`.
fn after(words: &[&str], key: &str) -> String {
    let at = words.iter().position(|w| *w == key);
    let word = at.and_then(|i| words.get(i + 1));
    word.copied().unwrap_or("none").to_owned()
}

/// The effort in the words of a start of `codex`, or `none`.
fn codex_effort(words: &[&str]) -> String {
    let key = "model_reasoning_effort=";
    let found = words.iter().find_map(|w| w.strip_prefix(key));
    found.unwrap_or("none").trim_matches('"').to_owned()
}

/// Each start of a worker, sorted.
fn calls(dir: &Path) -> Vec<Call> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join("bin")).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((provider, _)) = name.split_once('.') else {
            continue;
        };
        let text = fs::read_to_string(entry.path()).unwrap();
        let words: Vec<&str> = text.lines().collect();
        let (model, effort) = if provider == "claude" {
            (after(&words, "--model"), after(&words, "--effort"))
        } else {
            (after(&words, "-m"), codex_effort(&words))
        };
        found.push((provider.to_owned(), model, effort));
    }
    found.sort();
    found
}

fn call(provider: &str, model: &str, effort: &str) -> Call {
    (provider.to_owned(), model.to_owned(), effort.to_owned())
}

/// The starts with the lines of each step.
fn own_values() -> Vec<Call> {
    vec![
        call("claude", "m-inspector", "low"),
        call("claude", "m-one", "medium"),
        call("claude", "m-plan", "high"),
        call("codex", "m-build", "low"),
        call("codex", "m-two", "xhigh"),
    ]
}

/// Does a run of `SHEET` with the block `global`. Gives the starts.
fn run(global: &str) -> Vec<Call> {
    let dir = project();
    let text = SHEET.replace("GLOBAL", global);
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
    let o = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let text = all(&o);
    // The last step is bad, so the inspector looked at the stop.
    assert!(text.contains("Status:   Stopped"), "{text}");
    assert!(text.contains("Cause:"), "{text}");
    calls(&dir)
}

#[test]
fn each_step_gets_its_own_provider_model_and_effort_in_one_run() {
    assert_eq!(run(""), own_values());
}

#[test]
fn with_the_override_off_each_step_gets_its_own_values() {
    let block = "{enabled: false, provider: codex, model: m-all, effort: max}";
    let found = run(&format!("global_override: {block}"));
    assert_eq!(found, own_values());
    let found = run("global_override: {enabled: false}");
    assert_eq!(found, own_values());
}

#[test]
fn with_the_override_on_each_worker_gets_its_values() {
    for provider in ["claude", "codex"] {
        let values = format!("provider: {provider}, model: m-all, effort: max");
        let block = format!("global_override: {{enabled: true, {values}}}");
        // Two steps, two fan parts and the inspector.
        let want = vec![call(provider, "m-all", "max"); 5];
        assert_eq!(run(&block), want, "{provider}");
    }
}
