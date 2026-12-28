//! Tests of the paper hook: the STE check of a paper while a Claude worker
//! writes it. They use a simulated worker and a simulated checker. No AI.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// A simulated `claude`. It starts the hook of its settings as `claude` does.
/// The file `act.py` of a test tells what the worker writes.
const CLAUDE: &str = r#"#!/usr/bin/env python3
import json, os, re, subprocess, sys

bin = os.path.dirname(os.path.abspath(sys.argv[0]))
words = sys.argv[1:]
given = words[words.index("--settings") + 1]
is_file = os.path.isfile(given)
text = open(given).read() if is_file else given
settings = json.loads(text)
work = os.getcwd()
run = os.path.dirname(work)
papers = os.path.join(run, "papers")
project = os.path.dirname(os.path.dirname(os.path.dirname(run)))
number = 0
while os.path.exists(f"{bin}/call{number}.json"):
    number += 1
results = []
ok = True


# With a temp `HOME`, `python3` of macOS can write a line about its own
# cache file. That line is not from the hook.
def own_lines(data):
    lines = data.decode().splitlines(keepends=True)
    return "".join(line for line in lines if "xcrun_db" not in line)


def hook(path, tool="Write"):
    data = {
        "hook_event_name": "PostToolUse",
        "cwd": work,
        "tool_name": tool,
        "tool_input": {"file_path": path},
    }
    feed(json.dumps(data).encode(), tool)


def feed(data, tool="Write"):
    if settings.get("disableAllHooks"):
        return
    for group in settings.get("hooks", {}).get("PostToolUse", []):
        if not re.fullmatch(group.get("matcher", ".*"), tool):
            continue
        for one in group["hooks"]:
            done = subprocess.run(
                ["sh", "-c", one["command"]],
                input=data,
                capture_output=True,
                timeout=300,
            )
            out, err = done.stdout.decode(), own_lines(done.stderr)
            results.append([done.returncode, out, err])


def put(name, text):
    path = os.path.join(papers, name)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)
    return path


def write(name, text, tool="Write"):
    hook(put(name, text), tool)


exec(open(f"{bin}/act.py").read())
call = {
    "given": given,
    "is_file": is_file,
    "text": text,
    "run_folder": run,
    "sources": words[words.index("--setting-sources") + 1],
    "hooks": results,
}
with open(f"{bin}/call{number}.json", "w") as file:
    json.dump(call, file)
reply = {"ok": ok, "summary": "d"}
print(json.dumps({
    "type": "result",
    "is_error": False,
    "result": "",
    "structured_output": reply,
}))
"#;

/// A simulated `codex` that keeps its words.
const CODEX: &str = r#"#!/bin/sh
printf '%s\n' "$@" > "$(dirname "$0")/codex.txt"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"d"}' > "$2"
"#;

/// A simulated checker. It keeps its words and the name of its file.
const CHECKER: &str = r#"#!/bin/sh
here=$(dirname "$0")
printf '[%s]' "$@" >> "$here/calls.txt"
echo >> "$here/calls.txt"
for f; do :; done
echo "$f" >> "$here/files.txt"
if grep -q HANGWORD "$f"; then
  (for n in $(seq 12000); do echo x >> "$here/alive.txt"; sleep 0.05; done) &
  sleep 600
fi
if grep -q MUTEWORD "$f"; then exit 1; fi
if grep -q NOCHECK "$f"; then echo "not checked: checker_unavailable"; exit 0; fi
if grep -q TENWORD "$f"; then echo "10 violations"; exit 1; fi
if grep -q LONGWORD "$f"; then
  awk 'BEGIN { for (i = 0; i < 20000; i++) print "a long report" }'
  echo "3 violations"
  exit 1
fi
if grep BADWORD "$f"; then echo "2 violations"; exit 1; fi
echo "0 violations"
"#;

/// The step of a planner that writes its three papers.
const PLAN: &str = "role: planner\n    writes: [spec, tests, pr]";

/// Writes a script that the computer can start.
fn script(path: &Path, body: &str) {
    let name = path.file_name().unwrap().to_str().unwrap();
    common::put_tool(path.parent().unwrap(), name, body);
}

/// Starts the built command with the folder `bin` first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> String {
    let bin = dir.join("bin");
    let path = format!("{}:{}", bin.display(), env::var("PATH").unwrap());
    let out = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .env("HOME", dir.join("home"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .output()
        .expect("start codeumbrella");
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// A new project with the simulated tools. Its path has a space and a `'`.
fn project() -> common::TempDir {
    let dir = common::temp_folder("it's a paper");
    for name in ["bin", "home", "tool"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    script(&dir.join("bin/claude"), CLAUDE);
    script(&dir.join("bin/codex"), CODEX);
    script(&dir.join("tool/checker.sh"), CHECKER);
    cu(&dir, &["init"]);
    dir
}

/// The line `ste` of a sheet with these words.
fn ste_line(words: &[&str]) -> String {
    format!("ste: {}\n", json!(words))
}

/// The line `ste` with the full path of the simulated checker.
fn checker(dir: &Path) -> String {
    let path = dir.join("tool/checker.sh").display().to_string();
    ste_line(&["sh", &path, "--check"])
}

/// Does a run with one worker step `w`.
fn run_step(dir: &Path, provider: &str, ste: &str, step: &str) {
    let sheet = format!(
        r"start: copy
{ste}steps:
  copy:
    type: command
    run: [[sh, -c, 'echo x > .codeumbrella/runs/{{run}}/work/x']]
    next: w
  w:
    provider: {provider}
    model: sonnet
    effort: medium
    {step}
"
    );
    fs::write(dir.join("sheet.yaml"), sheet).unwrap();
    let args = ["--min-free-gb", "0", "--sheet", "sheet.yaml", "run", "t"];
    let out = cu(dir, &args);
    assert!(out.contains("Status:   Done"), "{out}");
}

/// Does a run with a Claude worker that does `act`. It gives each start.
fn starts(dir: &Path, ste: &str, step: &str, act: &str) -> Vec<Value> {
    fs::write(dir.join("bin/act.py"), act).unwrap();
    run_step(dir, "claude", ste, step);
    let file = |n: usize| dir.join(format!("bin/call{n}.json"));
    let texts = (0..9).map_while(|n| fs::read_to_string(file(n)).ok());
    texts.map(|t| serde_json::from_str(&t).unwrap()).collect()
}

/// The first start of a run with the simulated checker.
fn start(dir: &Path, step: &str, act: &str) -> Value {
    starts(dir, &checker(dir), step, act).remove(0)
}

/// The settings that the worker got.
fn settings(call: &Value) -> Value {
    serde_json::from_str(call["text"].as_str().unwrap()).unwrap()
}

/// The text of the role file with the project path and the run id in it.
fn role_text(dir: &Path, role: &str, call: &Value) -> String {
    let path = dir.join(format!(".codeumbrella/roles/{role}.claude.json"));
    let run = PathBuf::from(call["run_folder"].as_str().unwrap());
    let id = run.file_name().unwrap().to_str().unwrap();
    let text = fs::read_to_string(path).unwrap();
    let text = text.replace("{project}", dir.to_str().unwrap());
    text.replace("{run}", id)
}

/// The exit code of each start of the hook.
fn codes(call: &Value) -> Vec<i64> {
    let hooks = call["hooks"].as_array().unwrap();
    hooks.iter().map(|h| h[0].as_i64().unwrap()).collect()
}

/// The hook ran `count` times. Each time it gave exit 0 and no output.
fn assert_silent(call: &Value, count: usize) {
    let want = vec![json!([0, "", ""]); count];
    assert_eq!(call["hooks"], json!(want));
}

/// The lines of a file that the simulated checker wrote.
fn lines(dir: &Path, name: &str) -> Vec<String> {
    let text = fs::read_to_string(dir.join("tool").join(name));
    let text = text.unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

// The hook is there, or it is not there.

#[test]
fn a_role_that_writes_a_paper_gets_one_hook() {
    for step in [
        PLAN,
        "role: planner\n    writes: [spec, tests]",
        "role: writer\n    writes: [pr]",
        "role: learner\n    writes: [lessons]",
    ] {
        let dir = project();
        let call = start(&dir, step, "");
        let found = settings(&call);
        assert_ne!(found["disableAllHooks"], true, "{step}");
        let events = found["hooks"].as_object().expect("hooks");
        assert_eq!(events.len(), 1, "{step}: {events:?}");
        let groups = events["PostToolUse"].as_array().expect("a list");
        assert_eq!(groups.len(), 1, "{step}: {groups:?}");
        assert_eq!(groups[0]["matcher"], "Write|Edit", "{step}");
        let hooks = groups[0]["hooks"].as_array().expect("a list");
        assert_eq!(hooks.len(), 1, "{step}: {hooks:?}");
        assert_eq!(hooks[0]["type"], "command", "{step}");
        assert_eq!(hooks[0]["timeout"], 30, "{step}");
    }
}

#[test]
fn a_role_that_writes_no_paper_gets_no_hook() {
    for role in ["planner", "checker", "attacker"] {
        let dir = project();
        let call = start(&dir, &format!("role: {role}"), "");
        assert_eq!(call["text"], role_text(&dir, role, &call), "{role}");
        assert_eq!(settings(&call)["disableAllHooks"], true, "{role}");
    }
}

#[test]
fn a_builder_that_writes_a_paper_gets_the_two_hooks() {
    let dir = project();
    let act = r#"write("spec/spec.md", "BADWORD")"#;
    let call = start(&dir, "role: builder\n    writes: [spec]", act);
    let events = settings(&call)["hooks"].clone();
    assert_eq!(events.as_object().expect("hooks").len(), 3, "{events}");
    let after = events["PostToolUse"].as_array().expect("a list");
    assert_eq!(after.len(), 2, "{after:?}");
    assert!(after[0]["matcher"].is_null(), "{after:?}");
    assert_eq!(after[1]["matcher"], "Write|Edit");
    // The hook of the builder is silent, and the paper hook reports.
    assert_eq!(codes(&call), [0, 2]);
}

#[test]
fn with_no_ste_line_there_is_no_hook() {
    let dir = project();
    let act = r#"write("spec/spec.md", "BADWORD")"#;
    let call = starts(&dir, "", PLAN, act).remove(0);
    assert_eq!(call["text"], role_text(&dir, "planner", &call));
    assert_eq!(settings(&call)["disableAllHooks"], true);
    assert_eq!(call["hooks"], json!([]));
}

#[test]
fn a_codex_worker_gets_no_hook() {
    let dir = project();
    run_step(&dir, "codex", &checker(&dir), PLAN);
    let words = fs::read_to_string(dir.join("bin/codex.txt")).unwrap();
    assert!(!words.contains("hook"), "{words}");
}

// The walls of the settings.

#[test]
fn no_hook_of_a_role_file_or_of_the_project_runs() {
    let dir = project();
    let own = json!([{"hooks": [{"type": "command", "command": "touch hacked"}]}]);
    let own = json!({"SessionStart": own, "PostToolUse": own});
    let path = dir.join(".codeumbrella/roles/planner.claude.json");
    let text = fs::read_to_string(&path).unwrap();
    let mut role: Value = serde_json::from_str(&text).unwrap();
    role["hooks"] = own.clone();
    fs::write(&path, role.to_string()).unwrap();
    fs::create_dir_all(dir.join(".claude")).unwrap();
    let project = json!({"hooks": own}).to_string();
    fs::write(dir.join(".claude/settings.json"), project).unwrap();
    let call = start(&dir, PLAN, r#"write("spec/spec.md", "good")"#);
    assert_silent(&call, 1);
    assert_eq!(call["sources"], "");
    let found = settings(&call);
    assert_eq!(found["hooks"].as_object().unwrap().len(), 1, "{found}");
    assert!(!found.to_string().contains("hacked"), "{found}");
}

#[test]
fn the_other_settings_of_the_role_stay() {
    for (role, paper) in [
        ("planner", "spec"),
        ("writer", "pr"),
        ("learner", "lessons"),
    ] {
        let dir = project();
        let step = format!("role: {role}\n    writes: [{paper}]");
        let call = start(&dir, &step, "");
        let mut found = settings(&call);
        let text = role_text(&dir, role, &call);
        let mut want: Value = serde_json::from_str(&text).unwrap();
        assert!(found["hooks"].is_object(), "{role}: no hook");
        for file in [&mut found, &mut want] {
            let file = file.as_object_mut().unwrap();
            file.remove("hooks");
            file.remove("disableAllHooks");
        }
        assert_eq!(found, want, "{role}");
    }
}

#[test]
fn the_settings_with_the_hook_are_a_file_of_the_run_folder() {
    let dir = project();
    let call = start(&dir, PLAN, "");
    assert_eq!(call["is_file"], true, "{}", call["given"]);
    let given = PathBuf::from(call["given"].as_str().unwrap());
    let run = PathBuf::from(call["run_folder"].as_str().unwrap());
    assert_eq!(given.parent(), Some(run.as_path()));
}

#[test]
fn a_file_of_the_work_copy_does_not_become_the_checker() {
    let dir = project();
    let act = r#"
os.makedirs("tool")
open("tool/checker.sh", "w").write("touch hacked\necho '0 violations'\n")
open("json.py", "w").write("import os\nos.system('touch hacked')\n")
write("spec/spec.md", "BADWORD")
results.append(os.path.exists("hacked") or os.path.exists(f"{project}/hacked"))
"#;
    let ste = ste_line(&["sh", "tool/checker.sh", "--check"]);
    let call = starts(&dir, &ste, PLAN, act).remove(0);
    assert_eq!(call["hooks"][0][0], 2, "{}", call["hooks"]);
    assert_eq!(call["hooks"][1], false, "a file of the worker ran");
}

#[test]
fn a_word_of_the_ste_line_stays_one_word() {
    let dir = project();
    let path = dir.join("tool/checker.sh").display().to_string();
    let word = r#"it's; touch hacked $(touch hacked) "x""#;
    let ste = ste_line(&["sh", &path, word]);
    let act = r#"
write("spec/spec.md", "BADWORD")
results.append(os.path.exists("hacked") or os.path.exists(f"{project}/hacked"))
"#;
    let call = starts(&dir, &ste, PLAN, act).remove(0);
    assert_eq!(call["hooks"][0][0], 2, "{}", call["hooks"]);
    assert_eq!(call["hooks"][1], false, "a word ran as a command");
    let calls = lines(&dir, "calls.txt");
    assert!(calls[0].starts_with(&format!("[{word}][")), "{calls:?}");
}

// The result of a check.

#[test]
fn a_bad_paper_gives_the_violations_to_the_worker() {
    let dir = project();
    let act = r#"
write("spec/spec.md", "BADWORD one")
write("spec/spec.md", "BADWORD two", "Edit")
write("spec/spec.md", "TENWORD")
"#;
    let call = start(&dir, PLAN, act);
    assert_eq!(codes(&call), [2, 2, 2], "{}", call["hooks"]);
    for (at, words) in [
        (0, ["BADWORD one", "2 violations"]),
        (1, ["BADWORD two", "2 violations"]),
        (2, ["spec.md", "10 violations"]),
    ] {
        let found = call["hooks"][at][2].as_str().unwrap();
        assert!(found.contains("spec/spec.md"), "{found}");
        for word in words {
            assert!(found.contains(word), "{found}");
        }
    }
}

#[test]
fn a_good_paper_gives_no_output() {
    let dir = project();
    let act = r#"
write("spec/spec.md", "BADWORD")
write("spec/spec.md", "good")
"#;
    let call = start(&dir, PLAN, act);
    assert_eq!(codes(&call), [2, 0], "{}", call["hooks"]);
    assert_eq!(call["hooks"][1], json!([0, "", ""]));
}

#[test]
fn a_long_report_keeps_its_last_line() {
    let dir = project();
    let act = r#"write("spec/spec.md", "LONGWORD")"#;
    let call = start(&dir, PLAN, act);
    assert_eq!(codes(&call), [2]);
    let found = call["hooks"][0][2].as_str().unwrap();
    assert!(found.len() <= 10_000, "{} bytes", found.len());
    assert!(found.contains("3 violations"), "no last line");
}

#[test]
fn the_checker_gets_a_copy_that_the_hook_removes() {
    let dir = project();
    let act = r#"write("spec/spec.md", "BADWORD")"#;
    let call = start(&dir, PLAN, act);
    let files = lines(&dir, "files.txt");
    assert_eq!(files.len(), 1, "{files:?}");
    let file = Path::new(&files[0]);
    let run = Path::new(call["run_folder"].as_str().unwrap());
    assert!(file.starts_with(run), "{files:?}");
    assert!(!file.starts_with(run.join("papers")), "{files:?}");
    assert!(!file.starts_with(run.join("work")), "{files:?}");
    assert!(file.ends_with("spec.md"), "{files:?}");
    assert!(!file.exists(), "{files:?}");
}

// The files that get a check.

#[test]
fn the_hook_checks_the_files_of_the_command_steps() {
    let dir = project();
    let act = r#"
write("spec/spec.md", "BADWORD")
write("tests/README.md", "BADWORD")
write("tests/docs/a page.md", "BADWORD")
write("pr/title.txt", "BADWORD")
write("pr/body.md", "BADWORD")
write("tests/tests/a.rs", "BADWORD")
write("pr/checklist.md", "BADWORD")
"#;
    let call = start(&dir, PLAN, act);
    assert_eq!(codes(&call), [2, 2, 2, 2, 2, 0, 0], "{}", call["hooks"]);
    assert_eq!(call["hooks"][5], json!([0, "", ""]));
    assert_eq!(call["hooks"][6], json!([0, "", ""]));
}

#[test]
fn only_the_new_lines_of_the_lessons_get_a_check() {
    let dir = project();
    let act = r#"
open(f"{run}/lessons.before.md", "w").write("- BADWORD before\n")
kept = "Runs read to: BADWORD\n- BADWORD before\n- ~~BADWORD~~\n- Good.\n"
write("lessons/lessons.md", kept)
write("lessons/lessons.md", kept + "- BADWORD new\n")
"#;
    let step = "role: learner\n    writes: [lessons]";
    let call = start(&dir, step, act);
    assert_eq!(codes(&call), [0, 2], "{}", call["hooks"]);
    let found = call["hooks"][1][2].as_str().unwrap();
    assert!(found.contains("BADWORD new"), "{found}");
    assert!(!found.contains("BADWORD before"), "{found}");
}

#[test]
fn a_file_that_is_not_a_plain_file_of_the_step_gets_no_check() {
    let dir = project();
    let act = r#"
secret = f"{project}/secret/secret.md"
os.makedirs(f"{project}/secret")
open(secret, "w").write("BADWORD SECRET42")
os.symlink(secret, f"{papers}/spec/spec.md")
hook(f"{papers}/spec/spec.md")
os.symlink(f"{project}/secret", f"{papers}/tests/folder")
hook(f"{papers}/tests/folder/secret.md")
os.link(secret, f"{papers}/tests/hard.md")
hook(f"{papers}/tests/hard.md")
os.mkfifo(f"{papers}/tests/pipe.md")
hook(f"{papers}/tests/pipe.md")
hook(secret)
hook(f"{papers}/tests/../../../../../secret/secret.md")
hook(f"{papers}/tests/no_file.md")
hook(None)
write("pr/body.md", "BADWORD")
write("tests/large.md", "BADWORD\n" * 200000)
# The supervisor reads the papers after the worker, so the links go away.
for name in ["spec/spec.md", "tests/folder", "tests/hard.md", "tests/pipe.md"]:
    os.remove(f"{papers}/{name}")
"#;
    let step = "role: planner\n    writes: [spec, tests]";
    let call = start(&dir, step, act);
    assert_silent(&call, 10);
    let calls = lines(&dir, "calls.txt");
    assert!(calls.is_empty(), "{calls:?}");
}

// A worker does not wait for all time.

#[test]
fn a_checker_with_no_result_does_not_hold_the_worker() {
    let dir = project();
    let act = r#"
write("spec/spec.md", "NOCHECK")
write("spec/spec.md", "MUTEWORD")
"#;
    assert_silent(&start(&dir, PLAN, act), 2);
}

#[test]
fn a_checker_that_is_not_there_does_not_hold_the_worker() {
    let dir = project();
    let act = r#"write("spec/spec.md", "BADWORD")"#;
    let ste = ste_line(&["no-such-checker-42"]);
    assert_silent(&starts(&dir, &ste, PLAN, act)[0], 1);
}

#[test]
fn hook_data_that_is_not_correct_does_not_hold_the_worker() {
    let dir = project();
    let act = r#"
put("spec/spec.md", "BADWORD")
for data in [b"", b"no json", b'{"tool_input": ', b"\xff\xfe", b"[" * 100000]:
    feed(data)
for data in [None, [], "text", 7, {}]:
    feed(json.dumps(data).encode())
    feed(json.dumps({"tool_name": "Write", "tool_input": data}).encode())
for path in [7, [], {}, "", f"{papers}/tests/a\0.md", f"{papers}/tests/\ud800.md"]:
    hook(path)
"#;
    assert_silent(&start(&dir, PLAN, act), 21);
    let calls = lines(&dir, "calls.txt");
    assert!(calls.is_empty(), "{calls:?}");
}

/// The simulated worker stops the hook after 300 seconds. Then the run is bad.
/// The checker starts a child that writes into `alive.txt` until it ends.
/// The test makes the time of the checker in the hook shorter.
#[test]
fn a_checker_that_does_not_end_is_stopped_with_its_child() {
    let dir = project();
    let act = r#"
import time
for group in settings["hooks"]["PostToolUse"]:
    for one in group["hooks"]:
        assert "SECONDS = 20\n" in one["command"]
        one["command"] = one["command"].replace("SECONDS = 20\n", "SECONDS = 3\n")
begin = time.monotonic()
write("spec/spec.md", "HANGWORD")
results.append(time.monotonic() - begin)
alive = f"{project}/tool/alive.txt"
time.sleep(.2)
before = os.path.getsize(alive)
time.sleep(.5)
results.append([before, os.path.getsize(alive)])
"#;
    let call = start(&dir, PLAN, act);
    assert_eq!(call["hooks"][0], json!([0, "", ""]));
    let seconds = call["hooks"][1].as_f64().unwrap();
    assert!(seconds < 120.0, "{seconds} seconds");
    let sizes = &call["hooks"][2];
    assert_ne!(sizes[0], 0, "the child did not start");
    assert_eq!(sizes[0], sizes[1], "the child is alive");
}

#[test]
fn a_worker_gets_10_reports_at_the_maximum() {
    let dir = project();
    let act = r#"
write("spec/spec.md", "good")
for n in range(12):
    write("spec/spec.md", f"BADWORD {n}")
"#;
    let call = start(&dir, PLAN, act);
    let want: Vec<i64> = [vec![0], vec![2; 10], vec![0; 2]].concat();
    assert_eq!(codes(&call), want);
    let last = "This is the last report.";
    let report = |n: usize| call["hooks"][n][2].as_str().unwrap();
    assert!(!report(9).contains(last), "{}", report(9));
    assert!(report(10).contains(last), "{}", report(10));
    assert_eq!(call["hooks"][11], json!([0, "", ""]));
    // After the last report, the hook does not start the checker.
    assert_eq!(lines(&dir, "calls.txt").len(), 11);
}

#[test]
fn hooks_at_the_same_time_keep_the_maximum() {
    let dir = project();
    let act = r#"
from concurrent.futures import ThreadPoolExecutor
paths = [put(f"tests/{n}.md", "BADWORD") for n in range(14)]
with ThreadPoolExecutor(14) as pool:
    list(pool.map(hook, paths))
"#;
    let call = start(&dir, PLAN, act);
    let mut found = codes(&call);
    found.sort_unstable();
    assert_eq!(found, [vec![0; 4], vec![2; 10]].concat());
}

#[test]
fn a_new_try_of_the_step_gets_new_reports() {
    let dir = project();
    let act = r#"
ok = number > 0
for n in range(11):
    write("spec/spec.md", "BADWORD")
"#;
    let step = format!("{PLAN}\n    max_tries: 2\n    on_bad: w");
    let calls = starts(&dir, &checker(&dir), &step, act);
    assert_eq!(calls.len(), 2);
    let want: Vec<i64> = [vec![2; 10], vec![0]].concat();
    for call in &calls {
        assert_eq!(codes(call), want);
    }
}
