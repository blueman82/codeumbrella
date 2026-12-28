//! Tests of the word hook for the documents of a builder. A builder gets the
//! STE check of each `.md` file while it writes that file. The hook never
//! checks a code file. They use a simulated worker and a simulated checker.
//! No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// A simulated `claude`. It starts each hook of its settings after a write,
/// as `claude` does. The file `act.py` tells what the worker writes. Each
/// write gives the largest exit code and the output of its hooks.
const CLAUDE: &str = r#"#!/usr/bin/env python3
import json, os, re, subprocess, sys

bin = os.path.dirname(os.path.abspath(sys.argv[0]))
words = sys.argv[1:]
given = words[words.index("--settings") + 1]
settings = json.loads(open(given).read() if os.path.isfile(given) else given)
work = os.getcwd()
run = os.path.dirname(work)
project = os.path.dirname(os.path.dirname(os.path.dirname(run)))
results = []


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
    code, text = 0, ""
    if not settings.get("disableAllHooks"):
        for group in settings.get("hooks", {}).get("PostToolUse", []):
            if not re.fullmatch(group.get("matcher", ".*"), tool):
                continue
            for one in group["hooks"]:
                done = subprocess.run(
                    ["sh", "-c", one["command"]],
                    input=json.dumps(data).encode(),
                    capture_output=True,
                    timeout=60,
                )
                code = max(code, done.returncode)
                text += done.stdout.decode() + own_lines(done.stderr)
    results.append([code, text])


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as file:
        file.write(text)


def write(name, text, tool="Write"):
    path = os.path.join(work, name)
    put(path, text)
    hook(path, tool)


exec(open(f"{bin}/act.py").read())
with open(f"{bin}/results.json", "w") as file:
    json.dump(results, file)
print(json.dumps({
    "type": "result",
    "is_error": False,
    "result": "",
    "structured_output": {"ok": True, "summary": "d"},
}))
"#;

/// A simulated checker. The file `calls.txt` gets the name of each file.
const CHECKER: &str = r#"#!/bin/sh
for f; do :; done
echo "$f" >> "$(dirname "$0")/calls.txt"
if grep BADWORD "$f"; then echo "2 violations"; exit 1; fi
echo "0 violations"
"#;

/// Writes a script that the computer can start.
fn script(path: &Path, body: &str) {
    fs::write(path, body).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, mode).unwrap();
}

/// Starts the built command with the folder `bin` first on the `PATH`.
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

/// What one worker did.
struct Done {
    dir: common::TempDir,
    /// The exit code and the output for each write.
    results: Value,
}

impl Done {
    fn codes(&self) -> Vec<i64> {
        let results = self.results.as_array().unwrap();
        results.iter().map(|r| r[0].as_i64().unwrap()).collect()
    }

    /// The names of the files that the checker got.
    fn calls(&self) -> Vec<String> {
        let text = fs::read_to_string(self.dir.join("tool/calls.txt"));
        let text = text.unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Each write gave exit code 0 and no output, and no check started.
    fn assert_silent(&self, count: usize) {
        let want = vec![json!([0, ""]); count];
        assert_eq!(self.results, json!(want));
        assert_eq!(self.calls(), Vec::<String>::new());
    }
}

/// Does a run with one Claude worker `step` that does `act`. With `ste`, the
/// sheet has the line of the checker.
fn worker(step: &str, ste: bool, act: &str) -> Done {
    let dir = common::temp_folder("a document hook");
    for name in ["bin", "home", "tool"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    script(&dir.join("bin/claude"), CLAUDE);
    let checker = dir.join("tool/checker.sh");
    script(&checker, CHECKER);
    cu(&dir, &["init"]);
    fs::write(dir.join("bin/act.py"), act).unwrap();
    let words = json!(["sh", checker.display().to_string(), "--check"]);
    let line = if ste {
        format!("ste: {words}\n")
    } else {
        String::new()
    };
    let sheet = format!(
        r"start: copy
{line}steps:
  copy:
    type: command
    run: [[sh, -c, 'echo x > .codeumbrella/runs/{{run}}/work/x']]
    next: w
  w:
    provider: claude
    model: sonnet
    effort: medium
    {step}
"
    );
    fs::write(dir.join("sheet.yaml"), sheet).unwrap();
    let args = ["--min-free-gb", "0", "--sheet", "sheet.yaml", "run", "t"];
    let out = cu(&dir, &args);
    assert!(out.contains("Status:   Done"), "{out}");
    let text = fs::read_to_string(dir.join("bin/results.json")).unwrap();
    let results = serde_json::from_str(&text).unwrap();
    Done { dir, results }
}

/// A builder with the line `ste` in the sheet.
fn builder(act: &str) -> Done {
    worker("role: builder", true, act)
}

#[test]
fn a_builder_gets_the_violations_of_a_document_while_it_writes_it() {
    let act = r#"
write("README.md", "BADWORD one")
write("docs/a page.md", "BADWORD two", "Edit")
write("docs/a page.md", "good")
"#;
    let done = builder(act);
    assert_eq!(done.codes(), [2, 2, 0], "{}", done.results);
    let text = |n: usize| done.results[n][1].as_str().unwrap();
    for word in ["README.md", "BADWORD one", "2 violations"] {
        assert!(text(0).contains(word), "{word}: {}", text(0));
    }
    for word in ["docs/a page.md", "BADWORD two", "2 violations"] {
        assert!(text(1).contains(word), "{word}: {}", text(1));
    }
    assert_eq!(text(2), "");
}

#[test]
fn a_code_file_never_gets_a_check() {
    let act = r#"
names = ["src/a.rs", "a.py", "web/a.js", "a.sh", "a.yaml", "a.txt"]
names += ["md", "a.md.rs", "docs.md/a.rs", ".md/a.go"]
for name in names:
    write(name, "// BADWORD\n# BADWORD\n/* BADWORD */\n")
"#;
    builder(act).assert_silent(10);
}

/// The hook runs with no sandbox. So it reads only a plain file of the work
/// copy.
#[test]
fn a_file_that_is_not_a_plain_file_of_the_work_copy_gets_no_check() {
    let act = r#"
secret = f"{project}/secret/secret.md"
put(secret, "BADWORD SECRET42")
os.makedirs("docs")
os.symlink(secret, "docs/link.md")
hook(f"{work}/docs/link.md")
os.symlink(f"{project}/secret", "folder")
hook(f"{work}/folder/secret.md")
os.link(secret, "docs/hard.md")
hook(f"{work}/docs/hard.md")
hook(secret)
hook(f"{work}/../../../../secret/secret.md")
hook(f"{work}/no_file.md")
put(f"{run}/notes.md", "BADWORD")
hook(f"{run}/notes.md")
put(f"{run}/papers/spec/spec.md", "BADWORD")
hook(f"{run}/papers/spec/spec.md")
write(".git/notes.md", "BADWORD")
write("docs/large.md", "BADWORD\n" * 200000)
"#;
    builder(act).assert_silent(10);
}

/// A builder must not change an approved test for its words. The top
/// `README.md` of the paper is no test.
#[test]
fn a_document_of_the_paper_tests_gets_no_check() {
    let act = r#"
put(f"{run}/papers/tests/data/a.md", "BADWORD")
put(f"{run}/papers/tests/README.md", "BADWORD")
write("data/a.md", "BADWORD")
write("README.md", "BADWORD")
"#;
    let done = builder(act);
    assert_eq!(done.codes(), [0, 2], "{}", done.results);
    assert_eq!(done.calls().len(), 1, "{:?}", done.calls());
}

#[test]
fn a_builder_gets_10_reports_at_the_maximum() {
    let act = r#"
for n in range(12):
    write("docs/a.md", f"BADWORD {n}")
"#;
    let done = builder(act);
    let want: Vec<i64> = [vec![2; 10], vec![0; 2]].concat();
    assert_eq!(done.codes(), want, "{}", done.results);
}

/// These conditions are the behaviour of today.
#[test]
fn a_different_role_and_a_sheet_with_no_ste_line_get_no_such_check() {
    let act = r#"write("docs/a.md", "BADWORD")"#;
    let writer = "role: planner\n    writes: [spec, tests, pr]";
    worker(writer, true, act).assert_silent(1);
    worker("role: simplifier", true, act).assert_silent(1);
    worker("role: builder", false, act).assert_silent(1);
}

/// An old line of a document is not the work of the builder. So a change of
/// one line in a long page gives no report for the other lines.
#[test]
fn a_document_of_the_project_gets_a_check_of_its_new_lines_only() {
    let act = r#"
def git(*words):
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    subprocess.run(["git", "-C", f"{run}/clean", *who, *words], check=True, capture_output=True)

old = "BADWORD old\n- ~~BADWORD struck\n\n```\ncode\n```\n"
os.makedirs(f"{run}/clean", exist_ok=True)
git("init", "-q")
put(f"{run}/clean/docs/a.md", old)
git("add", "-A")
git("commit", "-q", "-m", "x")
git("update-ref", "refs/remotes/origin/HEAD", "HEAD")
write("docs/a.md", old)
write("docs/a.md", old + "good\n")
write("docs/a.md", old + "BADWORD new\n")
write("docs/a.md", old + "- ~~BADWORD again\n")
write("docs/a.md", old + "Runs read to: BADWORD\n")
write("docs/new.md", "BADWORD old\n")
"#;
    let done = builder(act);
    assert_eq!(done.codes(), [0, 0, 2, 2, 2, 2], "{}", done.results);
    let text = done.results[2][1].as_str().unwrap();
    assert!(text.contains("BADWORD new"), "{text}");
    assert!(!text.contains("BADWORD old"), "{text}");
}

/// The first build comes before the step that makes the clean copy. The
/// project has the old lines then. No worker can write its `.git`.
#[test]
fn with_no_clean_copy_the_old_lines_come_from_the_project() {
    let act = r#"
def git(*words):
    who = ["-c", "user.name=t", "-c", "user.email=t@t"]
    subprocess.run(["git", "-C", project, *who, *words], check=True, capture_output=True)

git("init", "-q")
put(f"{project}/docs/a.md", "BADWORD old\n")
git("add", "docs/a.md")
git("commit", "-q", "-m", "x")
write("docs/a.md", "BADWORD old\ngood\n")
write("docs/a.md", "BADWORD old\nBADWORD new\n")
"#;
    let done = builder(act);
    assert_eq!(done.codes(), [0, 2], "{}", done.results);
    let text = done.results[1][1].as_str().unwrap();
    assert!(!text.contains("BADWORD old"), "{text}");
}
