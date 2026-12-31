//! A guard of the step `ste_check`. The step does not look for a changelog
//! entry, so a change with no entry is good. The checker of words is
//! simulated. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::Path;
use std::process::{Command, Output};

/// Builds the work copy and the clean copy of a run. The branch adds a code
/// file and no changelog entry.
const SETUP: &str = r#"set -e
r=.codeumbrella/runs/run-1
g() {
  git -c user.name=t -c user.email=t@t -c commit.gpgsign=false -C "$r/work" "$@"
}
mkdir -p "$r/work"
g init --quiet --initial-branch=master
printf '# Changelog\n\n## [Unreleased]\n' > "$r/work/CHANGELOG.md"
g add -A
g commit --quiet -m base
git clone --quiet "$r/work" "$r/clean"
g checkout --quiet -b codeumbrella/run-1
echo code > "$r/work/a.rs"
g add -A
g commit --quiet -m work
echo a.rs > "$r/files.txt"
"#;

/// A simulated checker of words that finds no violation.
const CHECKER: [&str; 3] = ["sh", "-c", "echo '0 violations'"];

/// Runs a command in `dir` with no git settings of the computer.
fn run(dir: &Path, words: &[String]) -> Output {
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// This test is good before the change. It keeps the behaviour of today.
#[test]
fn a_change_with_no_changelog_entry_is_good() {
    let dir = common::temp_folder("changelog-check");
    let setup = ["sh", "-c", SETUP].map(str::to_owned);
    let made = run(dir.path(), &setup);
    assert!(made.status.success(), "the setup: {made:?}");
    let graph = common::default_sheet();
    let step = graph.step("ste_check").expect("no step ste_check");
    for ste in [false, true] {
        for line in &step.run {
            let mut words = Vec::new();
            for word in line {
                if word != "{ste}" {
                    words.push(word.replace("{run}", "run-1"));
                } else if ste {
                    words.extend(CHECKER.map(str::to_owned));
                }
            }
            let out = run(dir.path(), &words);
            assert!(out.status.success(), "ste {ste}: {out:?}");
            assert!(out.stdout.is_empty(), "ste {ste}: {out:?}");
        }
    }
}
