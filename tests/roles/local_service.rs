//! Tests of the socket of a local service for one role. They start the
//! built command with a simulated `claude` and `codex`. No AI, no network,
//! and no test connects to a socket.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::io::ErrorKind;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// A socket that each Mac has. See the function `socket`.
const SYSTEM: &str = "/private/var/run/mDNSResponder";

/// The repair for an entry that is not one good path.
const ONE: &str = "Write one full path of a socket, or remove the entry.";

/// The repair for a Claude entry that opens each socket.
const ALL: &str = "Remove allowAllUnixSockets.";

/// The repair for a Claude role with a socket and a host.
const BOTH: &str = "Keep the socket or the internet host, not the two.";

/// The repair for a Codex entry with a different format.
const FORMAT: &str = concat!(
    r#"Write it as network={enabled=true, mode="limited", "#,
    r#"unix_sockets={"<full path>"="allow"}}, or remove it."#,
);

/// The network entry of some default Codex files.
const BINDING: &str = r#"network={enabled=true, mode="limited", allow_local_binding=true}, "#;

/// The simulated tool, for `claude` and for `codex`. Each start gets a
/// folder `call<n>` in `BIN`. The folder holds the prompt, the words, the
/// settings and the environment.
const TOOL: &str = r#"#!/bin/sh
n=0
# Two attackers start at the same time, so each start takes a free folder.
until mkdir "BIN/call$n" 2>/dev/null; do n=$((n+1)); done
c="BIN/call$n"
env > "$c/env.txt"
cat > "$c/prompt.txt"
for a in "$@"; do echo "$a"; done > "$c/args.txt"
last=""
result=""
for a in "$@"; do
  case "$last" in
    --settings) printf '%s' "$a" > "$c/settings.txt" ;;
    --output-last-message) result="$a" ;;
  esac
  case "$a" in
    permissions.role=*) printf '%s' "${a#permissions.role=}" > "$c/settings.txt" ;;
  esac
  last="$a"
done
if [ -n "$result" ]; then
  echo '{"ok":true,"summary":"done"}' > "$result"
  exit 0
fi
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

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

/// Starts the built command with the simulated tools first on the PATH.
/// `HOME` and `XDG_CONFIG_HOME` are folders of the test.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin");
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

/// A new project with the factory files and the two simulated tools. The
/// sheet has no inspector line, so a stop starts no worker.
fn project() -> common::TempDir {
    let dir = common::temp_folder("ls");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(dir.join("home")).unwrap();
    common::simulated_muninn(&bin);
    let init = cu(&dir, &["init"]);
    assert!(init.status.success(), "{}", out(&init));
    let sheet = dir.join(".codeumbrella/graph.yaml");
    let text = read(&sheet);
    let mut kept: Vec<&str> = text.lines().collect();
    kept.retain(|l| !l.starts_with("inspector:"));
    fs::write(&sheet, kept.join("\n") + "\n").unwrap();
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
    let commit = ["commit", "--quiet", "--allow-empty", "-m", "x"];
    git(&dir, &[&who[..], &commit[..]].concat());
    let script = TOOL.replace("BIN", bin.to_str().unwrap());
    for name in ["claude", "codex"] {
        let tool = bin.join(name);
        fs::write(&tool, &script).unwrap();
        let mode = fs::Permissions::from_mode(0o755);
        fs::set_permissions(&tool, mode).unwrap();
    }
    dir
}

fn out(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The id of the run that an output names.
fn id(o: &Output) -> String {
    let all = out(o);
    let line = all.lines().find_map(|l| l.strip_prefix("Run:      "));
    line.expect("a run").to_owned()
}

/// Starts a run of the task "a task" with the workers of `tool`.
fn run(dir: &Path, tool: &str) -> Output {
    common::override_provider(dir, tool);
    let args = ["--min-free-gb", "0", "run", "a task"];
    cu(dir, &args)
}

/// Starts a run that must go to the tests question, and gives its id.
fn waits(dir: &Path, tool: &str) -> String {
    let started = run(dir, tool);
    let all = out(&started);
    assert!(all.contains("Status:   Waiting"), "{all}");
    id(&started)
}

/// Starts a run that must stop before its first worker. It gives the full
/// note of the notebook. `entry` is for the messages.
fn refused(dir: &Path, tool: &str, entry: &str) -> String {
    let started = run(dir, tool);
    let all = out(&started);
    assert!(all.contains("Status:   Stopped"), "{entry}: {all}");
    assert!(calls(dir).is_empty(), "{entry}: a worker started");
    let runs = dir.join(".codeumbrella/runs");
    let text = read(&runs.join(id(&started)).join("state.json"));
    let state: Value = serde_json::from_str(&text).unwrap();
    state["note"].as_str().expect("a note").to_owned()
}

/// Checks that the note names the file, the bad value and the repair.
fn names(note: &str, file: &str, value: &str, repair: &str) {
    let start = format!("the settings file {file} has a bad socket entry");
    for part in [start.as_str(), value, repair] {
        assert!(note.contains(part), "no {part} in: {note}");
    }
}

/// The settings file of a role in the project. `end` is the end of its name.
fn role_file(dir: &Path, role: &str, end: &str) -> PathBuf {
    dir.join(format!(".codeumbrella/roles/{role}.{end}"))
}

/// Puts `value` into `sandbox.network` of the Claude file of a role.
fn give_claude(dir: &Path, role: &str, key: &str, value: &Value) {
    let path = role_file(dir, role, "claude.json");
    let mut file: Value = serde_json::from_str(&read(&path)).unwrap();
    file["sandbox"]["network"][key] = value.clone();
    let text = serde_json::to_string_pretty(&file).unwrap();
    fs::write(&path, text).unwrap();
}

/// Puts `entry` into the Codex file of a role, after the first entry. The
/// default network entry goes away.
fn give_codex(dir: &Path, role: &str, entry: &str) {
    let path = role_file(dir, role, "codex.txt");
    let text = read(&path);
    let (first, rest) = text.split_once(", ").expect("two entries");
    let rest = rest.strip_prefix(BINDING).unwrap_or(rest);
    fs::write(&path, format!("{first}, {entry}, {rest}")).unwrap();
}

/// The network entry of a Codex role with the socket `path`.
fn codex_entry(path: &str) -> String {
    let start = r#"network={enabled=true, mode="limited", "#;
    format!(r#"{start}unix_sockets={{"{path}"="allow"}}}}"#)
}

/// The same entry for a role that also has the local network.
fn codex_entry_with_binding(path: &str) -> String {
    let binding = r#"mode="limited", allow_local_binding=true, "#;
    codex_entry(path).replace(r#"mode="limited", "#, binding)
}

/// A settings text with the values of the project and the run in it.
fn filled(text: &str, dir: &Path, run: &str) -> String {
    let project = dir.to_str().unwrap();
    let home = format!("{project}/home");
    let text = text.replace("{project}", project).replace("{run}", run);
    text.replace("{home}", &home)
}

/// The folders of the starts of the simulated tools.
fn calls(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir.join("bin")).unwrap();
    let mut paths: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    paths.retain(|p| {
        let name = p.file_name().unwrap().to_string_lossy();
        name.starts_with("call")
    });
    paths
}

/// The folder of the start for one step.
fn call_of(dir: &Path, step: &str) -> PathBuf {
    let words = format!("the step \"{step}\" of the run");
    let has = |p: &PathBuf| read(&p.join("prompt.txt")).contains(&words);
    let found = calls(dir).into_iter().find(has);
    found.unwrap_or_else(|| panic!("no start for the step {step}"))
}

/// The settings that the worker of a step got.
fn settings_of(dir: &Path, step: &str) -> String {
    read(&call_of(dir, step).join("settings.txt"))
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

/// The path `name` in the folder `dir`, as text.
fn at(dir: &Path, name: &str) -> String {
    format!("{}/{name}", dir.display())
}

/// The full path of a socket. The test makes the socket in `dir`. The
/// sandbox of a worker refuses that. Then the path is `SYSTEM`, so the tests
/// also run there.
fn socket(dir: &Path) -> String {
    let own = at(dir, "s");
    match UnixListener::bind(&own) {
        Ok(_) => own,
        Err(e) if e.kind() == ErrorKind::PermissionDenied => SYSTEM.to_owned(),
        Err(e) => panic!("cannot make the socket {own}: {e}"),
    }
}

/// Each bad path with its repair. The files and the links are in `dir`.
fn bad_paths(dir: &Path) -> Vec<(String, String)> {
    let good = socket(dir);
    let (parent, name) = good.rsplit_once('/').expect("a full path");
    fs::create_dir(dir.join("d")).unwrap();
    fs::write(dir.join("f"), "x").unwrap();
    symlink(&good, dir.join("link")).unwrap();
    symlink(parent, dir.join("linked")).unwrap();
    symlink("gone", dir.join("dangling")).unwrap();
    let actual = |path: &str| format!("Use the actual path {path}.");
    let mut bad = vec![
        (at(dir, "link"), actual(&good)),
        (format!("{}/{name}", at(dir, "linked")), actual(&good)),
        (at(dir, "dangling"), actual(&at(dir, "gone"))),
    ];
    let not_one = [
        at(dir, "d"),
        at(dir, "f"),
        at(dir, "f/s"),
        at(dir, "*"),
        at(dir, "?"),
        at(dir, "a[b"),
        at(dir, "a]b"),
        at(dir, "a{b"),
        at(dir, "a}b"),
        at(dir, "a\\b"),
        // Codex reads this path as `link`.
        at(dir, "lin\\u006b"),
        at(dir, "a\nb"),
        at(dir, "a\u{7f}b"),
        at(dir, "d/../off"),
        at(dir, "./off"),
        at(dir, "/off"),
        at(dir, "off/"),
        "/".to_owned(),
        "off".to_owned(),
        "~".to_owned(),
        "~/off".to_owned(),
        "*".to_owned(),
        String::new(),
    ];
    bad.extend(not_one.map(|path| (path, ONE.to_owned())));
    bad
}

/// Makes a folder and a link to it, and gives two paths with no file. The
/// second path goes through the link.
fn off_paths(dir: &Path) -> (String, String) {
    fs::create_dir(dir.join("d")).unwrap();
    symlink("d", dir.join("linked")).unwrap();
    (at(dir, "a ~b (1).sock"), at(dir, "linked/off"))
}

/// Good before the code: it guards the default settings.
#[test]
fn no_default_settings_file_has_a_socket() {
    let (mut claude, mut codex) = (0, 0);
    for entry in fs::read_dir(root().join("roles")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if name.ends_with(".claude.json") {
            let file: Value = serde_json::from_str(&read(&path)).unwrap();
            let network = &file["sandbox"]["network"];
            for key in ["allowUnixSockets", "allowAllUnixSockets"] {
                assert!(network[key].is_null(), "{name}: {network}");
            }
            claude += 1;
        } else if name.ends_with(".codex.txt") {
            let text = read(&path);
            assert!(!text.contains("unix_sockets"), "{name}: {text}");
            codex += 1;
        }
    }
    assert!(claude >= 12, "{claude} Claude files");
    assert!(codex >= 12, "{codex} Codex files");
}

/// Good before the code: a check that refuses too much makes it bad.
#[test]
fn a_claude_role_with_one_good_path_starts() {
    let dir = project();
    let (off, linked) = off_paths(&dir);
    let good = socket(&dir);
    give_claude(&dir, "checker", "allowUnixSockets", &json!([off]));
    give_claude(&dir, "planner", "allowUnixSockets", &json!([linked]));
    give_claude(&dir, "attacker", "allowUnixSockets", &json!([good]));
    // These two values open no socket.
    give_claude(&dir, "checker", "allowAllUnixSockets", &json!(false));
    give_claude(&dir, "planner", "allowAllUnixSockets", &Value::Null);
    let run_id = waits(&dir, "claude");
    let steps = [
        ("test_before", "checker"),
        ("plan", "planner"),
        ("attack_risks", "attacker"),
        ("attack_tests", "attacker"),
    ];
    for (step, role) in steps {
        let text = read(&role_file(&dir, role, "claude.json"));
        let wanted = filled(&text, &dir, &run_id);
        assert_eq!(settings_of(&dir, step), wanted, "{step}");
    }
}

/// Good before the code: a check that refuses too much makes it bad.
#[test]
fn a_codex_role_with_one_good_path_starts() {
    let dir = project();
    let (off, linked) = off_paths(&dir);
    let good = socket(&dir);
    give_codex(&dir, "checker", &codex_entry_with_binding(&off));
    give_codex(&dir, "planner", &codex_entry(&linked));
    give_codex(&dir, "attacker", &codex_entry(&good));
    let run_id = waits(&dir, "codex");
    let steps = [
        ("test_before", "checker"),
        ("plan", "planner"),
        ("attack_risks", "attacker"),
        ("attack_tests", "attacker"),
    ];
    for (step, role) in steps {
        let text = read(&role_file(&dir, role, "codex.txt"));
        let wanted = filled(text.trim(), &dir, &run_id);
        assert_eq!(settings_of(&dir, step), wanted, "{step}");
    }
}

/// Good before the code: it guards the walls of today.
#[test]
fn a_claude_role_with_a_socket_keeps_its_other_walls() {
    let dir = project();
    let good = socket(&dir);
    give_claude(&dir, "attacker", "allowUnixSockets", &json!([good]));
    let run_id = waits(&dir, "claude");
    let text = settings_of(&dir, "attack_risks");
    let mut file: Value = serde_json::from_str(&text).unwrap();
    let network = file["sandbox"]["network"].as_object_mut().unwrap();
    let sockets = network.remove("allowUnixSockets").expect("the entry");
    assert_eq!(list(&sockets), [good.as_str()]);
    // Without the entry, the settings are the default ones.
    let default = read(&root().join("roles/attacker.claude.json"));
    let default = filled(&default, &dir, &run_id);
    let default: Value = serde_json::from_str(&default).unwrap();
    assert_eq!(file, default);
    let args = read(&call_of(&dir, "attack_risks").join("args.txt"));
    let lines: Vec<&str> = args.lines().collect();
    let after = |word: &str| {
        let found = lines.iter().position(|l| *l == word);
        lines[found.expect(word) + 1]
    };
    assert_eq!(after("--permission-mode"), "dontAsk");
    assert_eq!(after("--setting-sources"), "");
    assert!(lines.contains(&"--strict-mcp-config"), "{args}");
    let worker_env = read(&call_of(&dir, "attack_risks").join("env.txt"));
    assert!(!worker_env.contains("a-secret"), "a GitHub token");
    // A different role gets no socket.
    let plan = settings_of(&dir, "plan");
    assert!(!plan.contains("allowUnixSockets"), "{plan}");
}

/// Good before the code: it guards the walls of today.
#[test]
fn a_codex_role_with_a_socket_keeps_its_other_walls() {
    let dir = project();
    let entry = codex_entry(&socket(&dir));
    give_codex(&dir, "attacker", &entry);
    let run_id = waits(&dir, "codex");
    let text = settings_of(&dir, "attack_risks");
    let entry = format!("{entry}, ");
    assert_eq!(text.matches(entry.as_str()).count(), 1, "{text}");
    // Without the entry, the settings are the default ones.
    let default = read(&root().join("roles/attacker.codex.txt"));
    let default = filled(default.trim(), &dir, &run_id);
    assert_eq!(text.replacen(&entry, "", 1), default);
    let args = read(&call_of(&dir, "attack_risks").join("args.txt"));
    let lines: Vec<&str> = args.lines().collect();
    let pair = |a: &str, b: &str| lines.windows(2).any(|w| w == [a, b]);
    assert!(pair("--enable", "network_proxy"), "{args}");
    let role = r#"default_permissions="role""#;
    assert!(pair("-c", role), "{args}");
    assert!(lines.contains(&"--ignore-user-config"), "{args}");
    let worker_env = read(&call_of(&dir, "attack_risks").join("env.txt"));
    assert!(!worker_env.contains("a-secret"), "a GitHub token");
    // A different role gets no socket.
    let plan = settings_of(&dir, "plan");
    assert!(!plan.contains("unix_sockets"), "{plan}");
}

#[test]
fn a_claude_role_with_a_bad_path_does_not_start() {
    let count = bad_paths(&project()).len();
    for i in 0..count {
        let dir = project();
        let (path, repair) = bad_paths(&dir).swap_remove(i);
        give_claude(&dir, "checker", "allowUnixSockets", &json!([path]));
        let note = refused(&dir, "claude", &path);
        let value = format!("{path:?}");
        names(&note, "checker.claude.json", &value, &repair);
    }
    // Claude settings have no value `{home}`. A Codex path cannot hold a `"`,
    // so the test of the Codex formats has that character.
    for path in ["{home}/off", "/private/a\"b"] {
        let dir = project();
        give_claude(&dir, "checker", "allowUnixSockets", &json!([path]));
        let note = refused(&dir, "claude", path);
        let value = format!("{path:?}");
        names(&note, "checker.claude.json", &value, ONE);
    }
}

#[test]
fn a_codex_role_with_a_bad_path_does_not_start() {
    let count = bad_paths(&project()).len();
    for i in 0..count {
        let dir = project();
        let (path, repair) = bad_paths(&dir).swap_remove(i);
        give_codex(&dir, "checker", &codex_entry(&path));
        let note = refused(&dir, "codex", &path);
        let value = format!("{path:?}");
        names(&note, "checker.codex.txt", &value, &repair);
    }
}

#[test]
fn a_claude_role_with_a_bad_entry_does_not_start() {
    let one = "allowUnixSockets";
    let all = "allowAllUnixSockets";
    let net = "allowedDomains";
    let host = json!(["api.anthropic.com"]);
    let off = "/private/var/run/cu-off";
    // The entries of the file, the bad value and the repair.
    let bad = [
        (vec![(one, json!([off, "/private/b"]))], 0, ONE),
        (vec![(one, json!([off, off]))], 0, ONE),
        (vec![(one, json!([]))], 0, ONE),
        (vec![(one, json!(off))], 0, ONE),
        (vec![(one, json!([1]))], 0, ONE),
        (vec![(one, json!({ off: true }))], 0, ONE),
        (vec![(one, json!(true))], 0, ONE),
        (vec![(all, json!(true))], 0, ALL),
        (vec![(all, json!("true"))], 0, ALL),
        (vec![(one, json!([off])), (all, json!(true))], 1, ALL),
        (vec![(one, json!([off])), (net, host)], 1, BOTH),
    ];
    for (entries, shown, repair) in bad {
        let dir = project();
        for (key, value) in &entries {
            give_claude(&dir, "checker", key, value);
        }
        let value = entries[shown].1.to_string();
        let note = refused(&dir, "claude", &value);
        names(&note, "checker.claude.json", &value, repair);
    }
}

#[test]
fn a_codex_role_with_a_different_format_does_not_start() {
    let on = r#"enabled=true, mode="limited""#;
    let good = r#"unix_sockets={"/private/a"="allow"}"#;
    let all = "dangerously_allow_all_unix_sockets";
    let host = r#"domains={"example.com"="allow"}"#;
    let two = r#""/private/a"="allow", "/private/b"="allow""#;
    let bad = [
        // More than one path, or no path.
        format!("network={{{on}, unix_sockets={{{two}}}}}"),
        format!("network={{{on}, unix_sockets={{}}}}"),
        // A path with the character that ends it.
        format!(r#"network={{{on}, unix_sockets={{"/private/a"b"="allow"}}}}"#),
        format!(r#"network={{{on}, unix_sockets={{"/private/a\"b"="allow"}}}}"#),
        // A different format of the entry.
        format!(r#"network={{{on}, unix_sockets=["/private/a"]}}"#),
        format!(r#"network={{{on}, unix_sockets={{"/private/a"="deny"}}}}"#),
        format!(r#"network={{{on}, unix_sockets={{'/private/a'="allow"}}}}"#),
        format!(r#"network={{{on}, unix_sockets={{"/private/a" = "allow"}}}}"#),
        format!(r#"network={{{on}, "unix_sockets"={{"/private/a"="allow"}}}}"#),
        format!("network={{{good}, {on}}}"),
        format!("network={{{on}, {good}, allow_upstream_proxy=true}}"),
        format!("network.{good}"),
        // Each socket is open.
        format!("network={{{on}, {all}=true}}"),
        format!("network={{{on}, {all}=true, {good}}}"),
        format!("network={{{on}, {good}, {all}=true}}"),
        // The internet is open too.
        format!("network={{{on}, {host}, {good}}}"),
        format!("network={{{on}, {good}, {host}}}"),
        format!(r#"network={{enabled=true, mode="full", {good}}}"#),
        format!("network={{enabled=true, {good}}}"),
    ];
    for entry in bad {
        let dir = project();
        give_codex(&dir, "checker", &entry);
        let note = refused(&dir, "codex", &entry);
        names(&note, "checker.codex.txt", &entry, FORMAT);
    }
}
