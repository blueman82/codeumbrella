//! Tests of the host `api.anthropic.com` for a Claude role. They start the
//! real command with a simulated `claude`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The keys of the person, two folders of the factory, and the browsers.
const DENY_READ: [&str; 18] = [
    "~/.ssh",
    "~/.config/gh",
    "~/.netrc",
    "~/.git-credentials",
    "~/Library/Keychains",
    "~/.config/codeumbrella",
    "~/.local/share/codeumbrella",
    "~/Library/Safari",
    "~/Library/Containers/com.apple.Safari",
    "~/Library/Application Support/Google",
    "~/Library/Application Support/Chromium",
    "~/Library/Application Support/Firefox",
    "~/Library/Application Support/Microsoft Edge",
    "~/Library/Application Support/BraveSoftware",
    "~/Library/Application Support/Arc",
    "~/Library/Application Support/Vivaldi",
    "~/Library/Application Support/com.operasoftware.Opera",
    "~/Library/Application Support/Claude",
];

/// The fix at the end of the error text.
const FIX: &str = "Keep only \"api.anthropic.com\" in allowedDomains.";

/// A simulated `claude`. Each start gets a folder `call<n>` in `bin`.
/// The folder holds the prompt, the words, the settings and the environment.
const CLAUDE: &str = r#"n=0
# Two attackers start at the same time, so each start takes a free folder.
until mkdir "$PWD/bin/call$n" 2>/dev/null; do n=$((n+1)); done
c="$PWD/bin/call$n"
env > "$c/env.txt"
cat > "$c/prompt.txt"
for a in "$@"; do echo "$a"; done > "$c/args.txt"
p=""; for a in "$@"; do [ "$p" = "--settings" ] && printf '%s' "$a" > "$c/settings.json"; p="$a"; done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// Runs git in `dir` with no settings of the person.
fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .status()
        .expect("start git");
    assert!(status.success(), "git {args:?}");
}

/// Starts the real command with the simulated `claude` first on the PATH.
/// `HOME` and `XDG_CONFIG_HOME` are folders of the test.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("home/config"))
        .env("GH_TOKEN", "a-secret")
        .env("GITHUB_TOKEN", "a-secret")
        .output()
        .expect("start codeumbrella")
}

/// A new project with the factory files and the simulated `claude`.
/// It gives back the full path that the computer gives.
fn project() -> common::TempDir {
    let dir = common::temp_folder("live");
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::create_dir_all(dir.join("home")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "x"];
    git(&dir, &[&who[..], &commit[..]].concat());
    let tool = dir.join("bin/claude");
    let script = CLAUDE.replace("$PWD/bin", &dir.join("bin").display().to_string());
    fs::write(&tool, format!("#!/bin/sh\n{script}\n")).unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The id of the run that an output names.
fn id(o: &Output) -> String {
    let all = out(o);
    let line = all.lines().find(|l| l.starts_with("Run:      "));
    line.expect("a run")["Run:      ".len()..].to_owned()
}

/// Starts a run of the task "a task".
fn run(dir: &Path) -> Output {
    cu(dir, &["--min-free-gb", "0", "run", "a task"])
}

/// The settings file of a role in the project.
fn role_file(dir: &Path, role: &str) -> PathBuf {
    dir.join(format!(".codeumbrella/roles/{role}.claude.json"))
}

/// Puts `hosts` into `sandbox.network.allowedDomains` of a role.
fn give_hosts(dir: &Path, role: &str, hosts: &Value) {
    let path = role_file(dir, role);
    let text = fs::read_to_string(&path).unwrap();
    let mut file: Value = serde_json::from_str(&text).unwrap();
    file["sandbox"]["network"]["allowedDomains"] = hosts.clone();
    let text = serde_json::to_string_pretty(&file).unwrap();
    fs::write(&path, text).unwrap();
}

/// The text of a role file with the project path and the run id in it.
fn expected(dir: &Path, role: &str, run: &str) -> String {
    let text = fs::read_to_string(role_file(dir, role)).unwrap();
    let project = dir.to_str().unwrap();
    text.replace("{project}", project).replace("{run}", run)
}

/// The folders of the starts of the simulated `claude`.
fn calls(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir.join("bin")).unwrap();
    let paths = entries.map(|e| e.unwrap().path());
    let start = |p: &PathBuf| {
        let name = p.file_name().unwrap().to_string_lossy();
        name.starts_with("call")
    };
    paths.filter(start).collect()
}

/// The folder of the start for one step.
fn call_of(dir: &Path, step: &str) -> PathBuf {
    let words = format!("the step \"{step}\" of the run");
    let has = |p: &PathBuf| {
        let prompt = fs::read_to_string(p.join("prompt.txt")).unwrap();
        prompt.contains(&words)
    };
    let found = calls(dir).into_iter().find(has);
    found.unwrap_or_else(|| panic!("no start for the step {step}"))
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

#[test]
fn no_default_claude_role_has_an_internet_host() {
    let mut count = 0;
    for entry in fs::read_dir(root().join("roles")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.ends_with(".claude.json") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        let hosts = &file["sandbox"]["network"]["allowedDomains"];
        assert!(hosts.is_null(), "{name}: {hosts}");
        count += 1;
    }
    assert!(count >= 12, "{count} settings files");
}

#[test]
fn a_worker_gets_the_settings_text_of_its_role_with_no_change() {
    let dir = project();
    let started = run(&dir);
    let all = out(&started);
    assert!(all.contains("Status:   Waiting"), "{all}");
    let run_id = id(&started);
    let steps = [
        ("test_before", "checker"),
        ("plan", "planner"),
        ("attack_risks", "attacker"),
        ("attack_tests", "attacker"),
    ];
    for (step, role) in steps {
        let got = fs::read_to_string(call_of(&dir, step).join("settings.json"));
        assert_eq!(got.unwrap(), expected(&dir, role, &run_id), "{step}");
    }
}

#[test]
fn a_role_with_the_host_keeps_its_walls() {
    let dir = project();
    give_hosts(&dir, "attacker", &json!(["api.anthropic.com"]));
    // A null list is the same as no list.
    give_hosts(&dir, "planner", &Value::Null);
    let started = run(&dir);
    let all = out(&started);
    assert!(all.contains("Status:   Waiting"), "{all}");
    let run_id = id(&started);
    let plan = fs::read_to_string(call_of(&dir, "plan").join("settings.json"));
    assert_eq!(plan.unwrap(), expected(&dir, "planner", &run_id));
    let attack = call_of(&dir, "attack_risks");
    let text = fs::read_to_string(attack.join("settings.json")).unwrap();
    assert_eq!(text, expected(&dir, "attacker", &run_id));
    let file: Value = serde_json::from_str(&text).unwrap();
    let sandbox = &file["sandbox"];
    let network = sandbox["network"].as_object().expect("network");
    let mut keys: Vec<&str> = network.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["allowLocalBinding", "allowedDomains"]);
    assert_eq!(network["allowLocalBinding"], true);
    assert_eq!(list(&network["allowedDomains"]), ["api.anthropic.com"]);
    assert_eq!(sandbox["enabled"], true);
    assert_eq!(sandbox["allowUnsandboxedCommands"], false);
    assert_eq!(sandbox["failIfUnavailable"], true);
    assert_eq!(list(&sandbox["filesystem"]["denyRead"]), DENY_READ);
    assert_eq!(file["disableAllHooks"], true);
    let deny = list(&file["permissions"]["deny"]);
    for rule in [
        "WebFetch",
        "WebSearch",
        "Read(~/.ssh/**)",
        "Read(~/.config/gh/**)",
        "Read(~/.netrc)",
        "Read(~/.git-credentials)",
        "Read(~/Library/Keychains/**)",
    ] {
        assert!(deny.contains(&rule), "{rule}");
    }
    let args = fs::read_to_string(attack.join("args.txt")).unwrap();
    let lines: Vec<&str> = args.lines().collect();
    let at = |word: &str| lines.iter().position(|l| *l == word).expect(word);
    assert_eq!(lines[at("--permission-mode") + 1], "dontAsk");
    assert_eq!(lines[at("--setting-sources") + 1], "");
    at("--strict-mcp-config");
    let worker_env = fs::read_to_string(attack.join("env.txt")).unwrap();
    assert!(!worker_env.contains("a-secret"), "a GitHub token");
}

#[test]
fn a_settings_text_that_is_not_json_goes_to_claude() {
    let dir = project();
    fs::write(role_file(&dir, "attacker"), "not json {").unwrap();
    let started = run(&dir);
    let all = out(&started);
    assert!(all.contains("Status:   Waiting"), "{all}");
    let got = fs::read_to_string(call_of(&dir, "attack_risks").join("settings.json"));
    assert_eq!(got.unwrap(), "not json {");
}

#[test]
fn a_role_with_a_different_host_does_not_start() {
    for bad in [
        json!(["example.com"]),
        json!(["api.anthropic.com", "github.com"]),
        json!(["*.anthropic.com"]),
        json!(["*"]),
        json!(["API.anthropic.com"]),
        json!(["api.anthropic.com."]),
        json!([]),
        json!("api.anthropic.com"),
    ] {
        let dir = project();
        // With no inspector line, the stop starts no worker at all.
        let sheet = dir.join(".codeumbrella/graph.yaml");
        let text = fs::read_to_string(&sheet).unwrap();
        let kept: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with("inspector:"))
            .collect();
        fs::write(&sheet, kept.join("\n") + "\n").unwrap();
        give_hosts(&dir, "checker", &bad);
        let started = run(&dir);
        let all = out(&started);
        assert!(all.contains("Status:   Stopped"), "{bad}: {all}");
        let value = serde_json::to_string(&bad).unwrap();
        let file = "the settings file checker.claude.json";
        let error = format!("{file} lets a worker connect to {value}. {FIX}");
        assert!(all.contains(&error), "{bad}: {all}");
        assert!(calls(&dir).is_empty(), "{bad}: a worker started");
    }
}
