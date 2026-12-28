//! A test of the step `ste_check` with code files. It is a guard: the step
//! reads only `.md` files, and never the comments of a code file. It uses a
//! simulated checker. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::Graph;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Makes the run folder `$1`. The run branch adds the file `$2`, which has a
/// comment with a bad word.
const SETUP: &str = r#"set -e
r=$1
g() {
  git -c user.name=t -c user.email=t@t -c commit.gpgsign=false -C "$r/work" "$@"
}
mkdir -p "$r/work" "$r/papers/pr"
g init --quiet
g commit --quiet --allow-empty -m base
git clone --quiet "$r/work" "$r/clean"
g checkout --quiet -b codeumbrella/run-1
mkdir -p "$(dirname "$r/work/$2")"
printf '%s\n' '// BADWORD one' '# BADWORD two' '/* BADWORD three */' > "$r/work/$2"
g add -A
g commit --quiet -m work
"#;

/// A simulated checker. The file `calls` gets the name of each file.
const CHECKER: &str = r#"for f; do :; done
echo "$f" >> "$(dirname "$0")/calls"
if grep BADWORD "$f"; then echo "3 violations"; exit 1; fi
echo "0 violations"
"#;

/// Runs a shell script with no git config of the person.
fn sh(dir: &Path, words: &[String]) -> Output {
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.output().unwrap()
}

/// Runs `ste_check` after a change that adds the file `name`. Tells if the
/// result is good, and gives the count of the checked files.
fn check(name: &str) -> (bool, usize) {
    let top = common::temp_folder("ste-code");
    let run = ".codeumbrella/runs/run-1";
    fs::create_dir_all(top.join(run)).unwrap();
    let setup = ["sh", "-c", SETUP, "sh", run, name].map(str::to_owned);
    let out = sh(&top, &setup);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{name}: {error}");
    let checker = top.join("checker.sh");
    fs::write(&checker, CHECKER).unwrap();
    let checker = ["sh".to_owned(), checker.display().to_string()];

    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let sheet = root.join("graph.example.yaml");
    let graph = Graph::load(&sheet, &root.join("roles")).unwrap();
    let step = graph.step("ste_check").unwrap();
    let good = step.run.iter().all(|words| {
        let mut all = Vec::new();
        for word in words {
            if word == "{ste}" {
                all.extend(checker.clone());
            } else {
                all.push(word.replace("{run}", "run-1"));
            }
        }
        sh(&top, &all).status.success()
    });
    let calls = fs::read_to_string(top.join("calls")).unwrap_or_default();
    (good, calls.lines().count())
}

#[test]
fn ste_check_reads_no_comment_of_a_code_file() {
    let names = ["src/a.rs", "a.py", "web/a.js", "a.sh", "a.md.txt"];
    for name in names {
        assert_eq!(check(name), (true, 0), "{name}");
    }
    // The same text in a document gives a bad result.
    assert_eq!(check("docs/a.md"), (false, 1));
}
