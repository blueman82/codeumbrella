//! Tests of the STE check: the `ste` line of the sheet, the line of each
//! worker, the step `ste_check`, the rules pages and the documents. They use
//! a simulated checker command. No Claude, no Codex.

use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// A simulated checker. It writes its words into `calls.txt` of its folder.
const CHECKER: &str = r#"here=$(dirname "$0")
printf '[%s]' "$@" >> "$here/calls.txt"
echo >> "$here/calls.txt"
for f; do :; done
(cd "$(dirname "$f")" && pwd -P) >> "$here/places.txt"
if grep -q TENWORD "$f"; then
  echo "10 violations"
  exit 1
fi
if grep -q BADWORD "$f"; then
  grep BADWORD "$f"
  echo "2 violations"
  exit 1
fi
if grep -q NOCHECK "$f"; then
  echo "not checked: checker_unavailable"
  exit 0
fi
echo "0 violations"
"#;

/// Builds the work copy, the clean copy and the papers of a run. `$1` is the
/// run folder. The line `EXTRA` gets the commands of one test. The commands
/// of `after.sh` run after the last commit.
const SETUP: &str = r#"set -e
r=$1
g() {
  git -c user.name=t -c user.email=t@t -c commit.gpgsign=false -C "$r/work" "$@"
}
mkdir -p "$r/papers/pr" "$r/papers/lessons"
g init --quiet
echo base > "$r/work/base.txt"
echo 'BADWORD untouched' > "$r/work/untouched.md"
echo 'BADWORD gone' > "$r/work/gone.md"
printf '%s\n' one two three four five six > "$r/work/old.md"
g add -A
g commit --quiet -m base
git clone --quiet "$r/work" "$r/clean"
g checkout --quiet -b "codeumbrella/${r##*/}"
echo 'A title' > "$r/papers/pr/title.txt"
printf '## Purpose\n\nText.\n' > "$r/papers/pr/body.md"
echo '- A new line.' > "$r/papers/lessons/lessons.md"
: > "$r/lessons.before.md"
mkdir "$r/work/docs"
echo good > "$r/work/docs/a b.md"
echo BADWORD > "$r/work/code.txt"
g rm --quiet gone.md
EXTRA
g add -A
g commit --quiet -m work
[ ! -f after.sh ] || . ./after.sh
rm -f bin/git.txt
"#;

/// A `git` that writes its words into `git.txt`, then starts the real git.
const GIT: &str = r#"log="$(dirname "$0")/git.txt"
printf '%s ' "$@" >> "$log"
echo >> "$log"
PATH=${PATH#*:}
export PATH
exec git "$@""#;

/// A private file of the person, in the run folder.
const SECRET: &str = r#"echo 'BADWORD SECRET42' > "$r/secret.txt""#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    let read = fs::read_to_string(path);
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn default_graph() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

/// A new empty folder with a space in its name. It gives the full path.
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-ste {}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::canonicalize(&dir).unwrap()
}

/// Writes a shell script that the computer can start.
fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, mode).unwrap();
}

/// Starts the built command with the folder `bin` first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let bin = dir.join("bin").display().to_string();
    let path = format!("{bin}:{}", env::var("PATH").unwrap());
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("PATH", path);
    // A test with the folder `tmp` gets it as the temp folder.
    if dir.join("tmp").is_dir() {
        command.env("TMPDIR", dir.join("tmp"));
    }
    command.output().expect("start codeumbrella")
}

fn all(out: &Output) -> String {
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// The words of the simulated checker, as the setting of a sheet.
fn setting(dir: &Path) -> Vec<String> {
    let checker = dir.join("checker.sh");
    script(&checker, CHECKER);
    let checker = checker.display().to_string();
    vec!["sh".to_owned(), checker, "--check".to_owned()]
}

/// The line `ste` of a sheet. No words give no line.
fn ste_line(words: &[String]) -> String {
    if words.is_empty() {
        return String::new();
    }
    format!("ste: {}\n", serde_json::to_string(words).unwrap())
}

/// The log line of the last try of a step in the one run of a project.
fn log_line(dir: &Path, step: &str) -> Value {
    let runs = dir.join(".codeumbrella/runs");
    let run = fs::read_dir(runs).unwrap().next().unwrap().unwrap();
    let log = fs::read_to_string(run.path().join("log.jsonl")).unwrap();
    let lines = log.lines().map(|l| serde_json::from_str(l).unwrap());
    let mut found: Vec<Value> = lines.collect();
    found.retain(|l| l["step"] == step);
    found.pop().unwrap_or_else(|| panic!("no {step}: {log}"))
}

/// The result of one run of the step `ste_check`.
struct Done {
    dir: PathBuf,
    ok: bool,
    summary: String,
}

impl Done {
    /// The error text of a bad result, with no words of the command.
    fn error(&self) -> &str {
        assert!(!self.ok, "a good result: {}", self.summary);
        let rest = self.summary.strip_prefix("Error: ");
        let rest = rest.expect("no error text");
        let parts = rest.rsplit_once("\nThe command `");
        parts.expect("no command").0
    }

    /// The summary of a good result.
    fn good(&self) -> &str {
        assert!(self.ok, "a bad result: {}", self.summary);
        &self.summary
    }

    /// The words of each call of the simulated checker.
    fn calls(&self) -> String {
        let path = self.dir.join("calls.txt");
        fs::read_to_string(path).unwrap_or_default()
    }
}

/// Runs the step `ste_check` of the default sheet in a new project.
fn check_with(dir: PathBuf, words: &[String], extra: &str) -> Done {
    let setup = dir.join("setup.sh");
    script(&setup, &SETUP.replace("EXTRA", extra));
    let graph = default_graph();
    let step = graph.step("ste_check").expect("no step ste_check");
    let run = serde_json::to_string(&step.run).unwrap();
    let setup = serde_json::to_string(&setup.display().to_string());
    let setup = setup.unwrap();
    let line = ste_line(words);
    let sheet = format!(
        r#"start: setup
{line}steps:
  setup:
    type: command
    run: [[sh, {setup}, ".codeumbrella/runs/{{run}}"]]
    next: ste_check
  ste_check:
    type: command
    run: {run}
"#
    );
    fs::write(dir.join("sheet.yaml"), sheet).unwrap();
    let out = cu(&dir, &["--sheet", "sheet.yaml", "run", "a task"]);
    assert!(out.status.success(), "{}", all(&out));
    let found = log_line(&dir, "ste_check");
    let ok = found["ok"].as_bool().unwrap();
    let summary = found["summary"].as_str().unwrap().to_owned();
    Done { dir, ok, summary }
}

/// Runs the step with the simulated checker.
fn check(extra: &str) -> Done {
    let dir = folder();
    let words = setting(&dir);
    check_with(dir, &words, extra)
}

/// As `check`, with commands that run after the last commit of the branch.
fn check_after(extra: &str, after: &str) -> Done {
    let dir = folder();
    let words = setting(&dir);
    fs::write(dir.join("after.sh"), format!("{after}\n")).unwrap();
    check_with(dir, &words, extra)
}

// The default sheet.

#[test]
fn the_step_ste_check_comes_between_write_pr_and_check() {
    let graph = default_graph();
    let step = graph.step("ste_check").expect("no step ste_check");
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("check"));
    assert_eq!(step.on_bad.as_deref(), Some("repair"));
    let writer = graph.step("write_pr").unwrap();
    assert_eq!(writer.next.as_deref(), Some("ste_check"));
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    assert_eq!(repair.max_tries, Some(3));
}

#[test]
fn the_default_sheet_has_no_ste_setting() {
    let sheet = text("graph.example.yaml");
    let has = sheet.lines().any(|l| l.starts_with("ste:"));
    assert!(!has, "the default sheet has a ste line");
}

#[test]
fn the_comment_of_the_default_sheet_tells_the_ste_line() {
    let sheet = text("graph.example.yaml");
    let notes = sheet.lines().filter(|l| l.trim().starts_with('#'));
    let notes: Vec<&str> = notes.collect();
    assert!(notes.iter().any(|l| l.contains("ste:")), "no ste:");
    let step = notes.iter().any(|l| l.contains("ste_check"));
    assert!(step, "no comment with ste_check");
}

// The step `ste_check`.

#[test]
fn with_no_violation_the_step_is_good_and_runs_the_checker() {
    let done = check("");
    done.good();
    let calls = done.calls();
    // The title, the text, the new lesson and the one changed `.md` file.
    assert_eq!(calls.lines().count(), 4, "{calls}");
    let flag = calls.lines().all(|l| l.starts_with("[--check]["));
    assert!(flag, "{calls}");
}

#[test]
fn with_no_setting_the_step_is_good_and_runs_no_command() {
    let extra = r#"echo BADWORD > "$r/papers/pr/title.txt"
echo BADWORD > "$r/work/new.md"
rm -r "$r/clean""#;
    let dir = folder();
    let _ = setting(&dir);
    let done = check_with(dir, &[], extra);
    assert_eq!(done.good(), "");
    assert_eq!(done.calls(), "");
}

#[test]
fn a_changed_md_file_with_violations_gives_a_bad_result() {
    let extra = r#"echo 'BADWORD one' > "$r/work/docs/a b.md"
echo 'BADWORD two' > "$r/work/né.md""#;
    let done = check(extra);
    let error = done.error();
    let words = ["docs/a b.md", "né.md", "BADWORD one", "BADWORD two"];
    for word in words {
        assert!(error.contains(word), "{word}: {error}");
    }
    assert!(error.contains("2 violations"), "{error}");
    for word in ["untouched", "gone.md", "code.txt", "body.md"] {
        assert!(!error.contains(word), "{word}: {error}");
    }
}

#[test]
fn a_renamed_and_changed_md_file_is_checked() {
    let extra = r#"g mv old.md new.md
echo 'BADWORD moved' >> "$r/work/new.md""#;
    let done = check(extra);
    let error = done.error();
    assert!(error.contains("new.md"), "{error}");
    assert!(error.contains("BADWORD moved"), "{error}");
    assert!(!error.contains("old.md"), "{error}");
}

#[test]
fn ten_violations_give_a_bad_result() {
    let extra = r#"echo TENWORD > "$r/papers/pr/title.txt""#;
    let done = check(extra);
    let error = done.error();
    assert!(error.contains("10 violations"), "{error}");
}

#[test]
fn each_git_call_of_the_step_has_the_safety_flags() {
    let dir = folder();
    script(&dir.join("bin/git"), GIT);
    let words = setting(&dir);
    let done = check_with(dir, &words, "");
    done.good();
    let log = fs::read_to_string(done.dir.join("bin/git.txt"));
    let log = log.expect("no git call");
    let mut diffs = 0;
    for call in log.lines() {
        for flag in [
            "-c core.fsmonitor=false ",
            "-c core.hooksPath=/dev/null ",
            "--no-replace-objects ",
        ] {
            assert!(call.contains(flag), "{flag}: {call}");
        }
        let mut parts = call.split(' ');
        if parts.any(|w| w == "diff" || w == "diff-tree") {
            diffs += 1;
            assert!(call.contains("--no-ext-diff "), "{call}");
            assert!(call.contains("--no-textconv "), "{call}");
        }
    }
    assert!(diffs > 0, "no diff: {log}");
}

#[test]
fn a_file_of_an_earlier_commit_of_the_branch_is_checked() {
    let extra = r#"echo 'BADWORD first' > "$r/work/first.md"
g add -A
g commit --quiet -m first
echo more > "$r/work/more.txt""#;
    let done = check(extra);
    assert!(done.error().contains("first.md"), "{}", done.summary);
}

#[test]
fn another_head_of_the_work_copy_hides_no_file() {
    let extra = r#"echo 'BADWORD hidden' > "$r/work/hidden.md""#;
    let done = check_after(extra, "g checkout --quiet -b other HEAD~1");
    let error = done.error();
    assert!(error.contains("hidden.md"), "{error}");
    assert!(error.contains("BADWORD hidden"), "{error}");
}

/// The commit has one text and the work folder gets a private text. Git does
/// not see that change.
fn reads_the_commit(change: &str) {
    let commit = r#"echo 'BADWORD commit' > "$r/work/docs/a b.md""#;
    let hide = r#"g update-index --assume-unchanged "docs/a b.md""#;
    let extra = format!("{SECRET}\n{commit}");
    let done = check_after(&extra, &format!("{hide}\n{change}"));
    let error = done.error();
    assert!(error.contains("BADWORD commit"), "{error}");
    assert!(!done.summary.contains("SECRET42"), "{}", done.summary);
}

#[test]
fn a_changed_file_is_read_from_the_commit() {
    reads_the_commit(r#"cp "$r/secret.txt" "$r/work/docs/a b.md""#);
}

#[test]
fn a_linked_folder_of_the_work_copy_is_not_followed() {
    let change = r#"mkdir "$r/other"
cp "$r/secret.txt" "$r/other/a b.md"
rm -r "$r/work/docs"
ln -s "$PWD/$r/other" "$r/work/docs""#;
    reads_the_commit(change);
}

#[test]
fn a_title_with_violations_gives_a_bad_result() {
    let extra = r#"echo 'BADWORD t' > "$r/papers/pr/title.txt""#;
    let done = check(extra);
    let error = done.error();
    assert!(error.contains("title.txt"), "{error}");
    assert!(error.contains("BADWORD t"), "{error}");
    assert!(!error.contains("body.md"), "{error}");
}

#[test]
fn a_body_with_violations_gives_a_bad_result() {
    let extra = r#"printf 'BADWORD b\n\n## PR text checklist\n' \
  > "$r/papers/pr/body.md""#;
    let done = check(extra);
    let error = done.error();
    assert!(error.contains("body.md"), "{error}");
    assert!(error.contains("BADWORD b"), "{error}");
    assert!(!error.contains("title.txt"), "{error}");
}

#[test]
fn the_checklist_of_the_body_is_not_checked() {
    let extra = r#"printf 'Good.\n\n## PR text checklist\n\n- BADWORD\n' \
  > "$r/papers/pr/body.md""#;
    check(extra).good();
}

#[test]
fn a_new_lesson_with_violations_is_a_note_and_not_a_bad_result() {
    let extra = r#"echo '- BADWORD new.' > "$r/papers/lessons/lessons.md""#;
    let done = check(extra);
    let summary = done.good();
    let words = ["STE note:", "lessons", "BADWORD new", "2 violations"];
    for word in words {
        assert!(summary.contains(word), "{word}: {summary}");
    }
}

#[test]
fn a_lesson_from_before_the_run_is_not_checked() {
    let extra = r#"echo '- BADWORD kept.' > "$r/lessons.before.md"
printf '%s\n' 'Runs read to: BADWORD' '- BADWORD kept.' '- Good.' \
  '- ~~BADWORD done.~~ (run-1, a date) Done: run-2' \
  > "$r/papers/lessons/lessons.md""#;
    let done = check(extra);
    let summary = done.good();
    assert!(!summary.contains("STE note:"), "{summary}");
    assert!(!summary.contains("BADWORD"), "{summary}");
}

#[test]
fn a_paper_file_that_is_not_there_gets_no_check() {
    let extra = r#"rm -r "$r/papers/lessons"
rm "$r/papers/pr/title.txt""#;
    let done = check(extra);
    done.good();
    assert_eq!(done.calls().lines().count(), 2, "{}", done.calls());
}

#[test]
fn a_git_error_gives_a_bad_result() {
    let done = check(r#"rm -rf "$r/clean""#);
    assert!(!done.ok, "a good result: {}", done.summary);
}

#[test]
fn not_checked_is_good_and_goes_into_the_log() {
    let extra = r#"echo NOCHECK > "$r/papers/pr/title.txt""#;
    let done = check(extra);
    let summary = done.good();
    let line = "not checked: checker_unavailable";
    assert!(summary.contains(line), "{summary}");
    assert!(summary.contains("title.txt"), "{summary}");
}

#[test]
fn a_checker_that_cannot_start_is_not_a_bad_result() {
    let words = ["/no/such/checker".to_owned()];
    let done = check_with(folder(), &words, "");
    let summary = done.good();
    assert!(summary.contains("not checked:"), "{summary}");
}

#[test]
fn the_words_of_the_setting_get_to_no_shell() {
    let dir = folder();
    let mut words = setting(&dir);
    words.push("x y; touch hacked $(touch hacked2)".to_owned());
    let done = check_with(dir, &words, "");
    done.good();
    let calls = done.calls();
    let one = "[x y; touch hacked $(touch hacked2)]";
    assert!(calls.contains(one), "{calls}");
    assert!(!done.dir.join("hacked").exists(), "a shell ran");
    assert!(!done.dir.join("hacked2").exists(), "a shell ran");
}

/// The step refuses a paper of the PR and shows no text of the private file.
fn refused_paper(extra: &str) {
    let done = check(&format!("{SECRET}\n{extra}"));
    assert!(!done.ok, "a good result: {}", done.summary);
    assert!(!done.summary.contains("SECRET42"), "{}", done.summary);
}

#[test]
fn a_symbolic_link_as_the_body_is_refused() {
    let extra = r#"rm "$r/papers/pr/body.md"
ln -s "$PWD/$r/secret.txt" "$r/papers/pr/body.md""#;
    refused_paper(extra);
}

#[test]
fn a_second_hard_link_as_the_title_is_refused() {
    let extra = r#"rm "$r/papers/pr/title.txt"
ln "$r/secret.txt" "$r/papers/pr/title.txt""#;
    refused_paper(extra);
}

#[test]
fn a_symbolic_link_as_the_folder_of_the_pr_is_refused() {
    let extra = r#"mkdir "$r/other"
cp "$r/secret.txt" "$r/other/title.txt"
cp "$r/secret.txt" "$r/other/body.md"
rm -r "$r/papers/pr"
ln -s "$PWD/$r/other" "$r/papers/pr""#;
    refused_paper(extra);
}

/// The step does not read a linked paper `lessons`, and tells it.
fn unread_lessons(extra: &str) {
    let done = check(&format!("{SECRET}\n{extra}"));
    let summary = done.good();
    assert!(summary.contains("not checked:"), "{summary}");
    assert!(!summary.contains("SECRET42"), "{summary}");
}

#[test]
fn a_linked_lessons_file_is_not_read() {
    let extra = r#"rm "$r/papers/lessons/lessons.md"
ln -s "$PWD/$r/secret.txt" "$r/papers/lessons/lessons.md""#;
    unread_lessons(extra);
}

#[test]
fn a_linked_lessons_folder_is_not_read() {
    let extra = r#"mkdir "$r/other"
cp "$r/secret.txt" "$r/other/lessons.md"
rm -r "$r/papers/lessons"
ln -s "$PWD/$r/other" "$r/papers/lessons""#;
    unread_lessons(extra);
}

#[test]
fn a_second_hard_link_as_the_lessons_file_is_not_read() {
    let extra = r#"rm "$r/papers/lessons/lessons.md"
ln "$r/secret.txt" "$r/papers/lessons/lessons.md""#;
    unread_lessons(extra);
}

#[test]
fn each_file_for_the_checker_is_in_the_run_folder() {
    let dir = folder();
    // The temp folder of this run of the step is not in the run folder.
    fs::create_dir(dir.join("tmp")).unwrap();
    let words = setting(&dir);
    let done = check_with(dir, &words, "");
    done.good();
    let places = fs::read_to_string(done.dir.join("places.txt"));
    let places = places.expect("no call of the checker");
    assert_eq!(places.lines().count(), 4, "{places}");
    let runs = done.dir.join(".codeumbrella/runs");
    for place in places.lines() {
        let rest = Path::new(place).strip_prefix(&runs);
        let rest = rest.unwrap_or_else(|_| panic!("{place}"));
        // A worker can write in the work copy.
        let part = rest.components().nth(1);
        let work = part.is_some_and(|p| p.as_os_str() == "work");
        assert!(!work, "{place}");
    }
}

/// A `.md` paper test and its copy on the run branch.
const DATA: &str = r#"mkdir -p "$r/papers/tests/data" "$r/work/data"
echo 'BADWORD data' > "$r/papers/tests/data/a b.md"
cp "$r/papers/tests/data/a b.md" "$r/work/data/""#;

#[test]
fn a_paper_test_with_the_end_md_is_not_checked() {
    let done = check(DATA);
    let summary = done.good();
    assert!(!summary.contains("BADWORD"), "{summary}");
}

#[test]
fn a_paper_test_that_the_branch_changed_is_checked() {
    let extra = r#"echo 'BADWORD more' >> "$r/work/data/a b.md""#;
    let done = check(&format!("{DATA}\n{extra}"));
    let error = done.error();
    assert!(error.contains("data/a b.md"), "{error}");
    assert!(error.contains("BADWORD more"), "{error}");
}

#[test]
fn the_readme_of_the_paper_tests_hides_no_file() {
    let extra = r#"mkdir -p "$r/papers/tests"
echo 'BADWORD readme' > "$r/papers/tests/README.md"
cp "$r/papers/tests/README.md" "$r/work/README.md""#;
    let done = check(extra);
    let error = done.error();
    assert!(error.contains("BADWORD readme"), "{error}");
}

#[test]
fn a_committed_link_with_the_end_md_is_not_followed() {
    let extra = r#"ln -s "$PWD/$r/secret.txt" "$r/work/link.md""#;
    let done = check(&format!("{SECRET}\n{extra}"));
    assert!(!done.summary.contains("SECRET42"), "{}", done.summary);
}

// The supervisor and the sheet.

#[test]
fn a_word_ste_of_a_command_gets_the_words_of_the_setting() {
    for (line, want) in [
        ("ste: [one, 'two three']\n", "[one][two three][end]"),
        ("", "[end]"),
    ] {
        let dir = folder();
        let sheet = format!(
            r#"start: a
{line}steps:
  a:
    type: command
    run: [[printf, '[%s]', "{{ste}}", end]]
"#
        );
        fs::write(dir.join("sheet.yaml"), sheet).unwrap();
        let out = cu(&dir, &["--sheet", "sheet.yaml", "run", "a task"]);
        assert!(out.status.success(), "{}", all(&out));
        assert_eq!(log_line(&dir, "a")["summary"], want);
    }
}

#[test]
fn a_word_ste_of_skip_if_gets_the_words_of_the_setting() {
    for (line, test) in [
        ("ste: [one, 'two three']\n", r#""$#/$2" = "2/two three""#),
        ("", r#""$#" = 0"#),
    ] {
        let dir = folder();
        let sheet = format!(
            r#"start: a
{line}steps:
  a:
    type: person
    skip_if:
      - [sh, -c, 'test {test}', sh, "{{ste}}"]
"#
        );
        fs::write(dir.join("sheet.yaml"), sheet).unwrap();
        let out = cu(&dir, &["--sheet", "sheet.yaml", "run", "a task"]);
        let found = all(&out);
        assert!(found.contains("Status:   Done"), "{line}: {found}");
    }
}

#[test]
fn an_empty_word_in_the_ste_line_is_an_error() {
    let sheet = "start: a\nste: [\"\"]\nsteps:\n  a:\n    type: person\n";
    let good = sheet.replace("[\"\"]", "[sh]");
    let roles = root().join("roles");
    let dir = folder();
    let path = dir.join("sheet.yaml");
    fs::write(&path, good).unwrap();
    assert!(Graph::load(&path, &roles).is_ok());
    fs::write(&path, sheet).unwrap();
    assert!(Graph::load(&path, &roles).is_err());
}

/// A simulated `claude` that keeps the text after `-p`.
const CLAUDE: &str = r#"p=""
for a in "$@"; do
  [ "$p" = "-p" ] && printf '%s' "$a" > "BIN/prompt.txt"
  p="$a"
done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"d"}}'"#;

/// A simulated `codex` that keeps its last word, the prompt.
const CODEX: &str = r#"for a; do :; done
printf '%s' "$a" > "BIN/prompt.txt"
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"d"}' > "$2""#;

/// The prompt of one planner worker, with the sheet line `line`.
fn prompt(dir: &Path, tool: &str, line: &str) -> String {
    let out = cu(dir, &["init"]);
    assert!(out.status.success(), "{}", all(&out));
    let bin = dir.join("bin");
    let name = bin.display().to_string();
    script(&bin.join("claude"), &CLAUDE.replace("BIN", &name));
    script(&bin.join("codex"), &CODEX.replace("BIN", &name));
    let sheet = format!(
        r"start: copy
{line}steps:
  copy:
    type: command
    run: [[sh, -c, 'echo x > .codeumbrella/runs/{{run}}/work/x']]
    next: plan
  plan:
    role: planner
"
    );
    fs::write(dir.join("sheet.yaml"), sheet).unwrap();
    let args = ["--sheet", "sheet.yaml", "--tool", tool, "run", "t"];
    let out = cu(dir, &args);
    assert!(all(&out).contains("Status:   Done"), "{}", all(&out));
    fs::read_to_string(bin.join("prompt.txt")).unwrap()
}

/// The command of the line `STE command:` of a prompt.
fn command_of(prompt: &str) -> Option<&str> {
    let mut lines = prompt.lines();
    lines.find_map(|l| l.strip_prefix("STE command: "))
}

#[test]
fn each_worker_gets_the_command_of_the_setting() {
    for tool in ["claude", "codex"] {
        let dir = folder();
        let mut words = setting(&dir);
        words.push("it's; touch hacked".to_owned());
        let found = prompt(&dir, tool, &ste_line(&words));
        let command = command_of(&found).expect("no STE command");
        fs::write(dir.join("draft.md"), "BADWORD draft\n").unwrap();
        // The worker adds the name of a file and runs the line in a shell.
        let mut shell = Command::new("sh");
        shell.args(["-c", &format!("{command} draft.md")]);
        let out = shell.current_dir(&dir).output().unwrap();
        assert!(all(&out).contains("2 violations"), "{}", all(&out));
        let calls = fs::read_to_string(dir.join("calls.txt")).unwrap();
        let want = "[--check][it's; touch hacked][draft.md]";
        assert!(calls.contains(want), "{tool}: {calls}");
        assert!(!dir.join("hacked").exists(), "{tool}: {command}");
    }
}

#[test]
fn with_no_setting_a_worker_gets_no_command() {
    let found = prompt(&folder(), "claude", "");
    assert!(command_of(&found).is_none(), "{found}");
}

// The rules pages.

/// The sentences of the draft check, for each page that writes a text.
const DRAFT: [&str; 7] = [
    "A line `STE command:` in your instructions gives the command that checks plain English.",
    "Before you end, write each text for the person to its file.",
    "Run that command with the name of the file at its end.",
    "Correct the file until the last line is `0 violations`.",
    "A line that starts with `not checked:` is not a bad result.",
    "Say that line in your summary.",
    "With no line `STE command:`, skip these points.",
];

fn has_all(rel: &str, sentences: &[&str]) {
    let page = text(rel);
    for sentence in sentences {
        assert!(page.contains(sentence), "{rel}: {sentence}");
    }
}

#[test]
fn each_page_that_writes_a_text_has_the_draft_check() {
    for role in ["planner", "builder", "writer", "learner"] {
        has_all(&format!("roles/{role}.md"), &DRAFT);
    }
}

#[test]
fn the_planner_page_tells_its_files_and_the_role_with_no_shell() {
    has_all(
        "roles/planner.md",
        &[
            "Your files are `spec.md`, `title.txt` and `body.md`.",
            "With no shell, you cannot run the command.",
            "Then the step `ste_check` checks your paper `pr` after the build.",
        ],
    );
}

#[test]
fn the_builder_page_tells_who_corrects_the_paper_pr() {
    has_all(
        "roles/builder.md",
        &[
            "Your files are the `.md` files that you change.",
            "The step `ste_check` can name `title.txt` or `body.md` of the paper `pr`.",
            "The writer corrects them, so change no file for them and give `ok: true`.",
            "A problem of a checker in `title.txt` gives `ok: false`",
        ],
    );
}

#[test]
fn the_writer_page_corrects_the_violations_of_the_paper_pr() {
    let rel = "roles/writer.md";
    has_all(
        rel,
        &[
            "Your files are `title.txt` and `body.md` of the paper `pr`.",
            "Run the command before you add the part `## PR text checklist`.",
            "Correct also the title or a sentence of parts 1 to 5 that the command names.",
            "Then read the last bad line of the step `check` or `ste_check`.",
            "Do not change `title.txt` if it has no violation of STE.",
        ],
    );
    let page = text(rel);
    let gone = [
        "Then read the last line of the step `check`.",
        "Do not change the title,",
    ];
    for sentence in gone {
        assert!(!page.contains(sentence), "{sentence}");
    }
}

#[test]
fn the_learner_page_checks_only_its_new_entries() {
    has_all(
        "roles/learner.md",
        &[
            "Your text is the new entries only.",
            "Write them to a new file in the temp folder, and check that file.",
            "Then copy them into `lessons.md`.",
        ],
    );
}

#[test]
fn each_claude_role_keeps_its_hooks_off() {
    let roles = fs::read_dir(root().join("roles")).unwrap();
    let mut seen = 0;
    for entry in roles {
        let path = entry.unwrap().path();
        let name = path.display().to_string();
        if !name.ends_with(".claude.json") {
            continue;
        }
        let found = fs::read_to_string(&path).unwrap();
        let found: Value = serde_json::from_str(&found).unwrap();
        assert_eq!(found["disableAllHooks"], true, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 12);
}

// The documents.

#[test]
fn the_chat_page_tells_the_notes_of_the_step() {
    has_all(
        "skills/codeumbrella/SKILL.md",
        &[
            "At the question `approval`, read the last line of `ste_check` in `log.jsonl` of the run.",
            "Tell the person each line with `not checked:` before the person answers.",
            "Tell the person each line with `STE note:` too.",
            "Correct the paper `lessons` only on the word of the person.",
        ],
    );
}

#[test]
fn agents_md_has_no_list_of_refused_words_and_keeps_the_code_marks() {
    let page = text("AGENTS.md");
    let head = page.lines().any(|l| l == "### Refused words");
    assert!(!head, "the part Refused words is there");
    let list = page.lines().any(|l| l.starts_with("- Words:"));
    assert!(!list, "the list is there");
    let gone = [
        "The workers obey this list",
        "A word in code marks is not refused.",
        "This list is for this project only.",
        "They name no word of a list.",
        "the reviewer refused two words",
        "the list of `AGENTS.md`",
    ];
    for sentence in gone {
        assert!(!page.contains(sentence), "{sentence}");
    }
    has_all(
        "AGENTS.md",
        &[
            "Write `security` in code marks.",
            "Write `process` in code marks",
            "Write `trace` in code marks.",
            "Write `command`, not `program`.",
        ],
    );
}

#[test]
fn no_page_and_no_document_tells_about_refused_words() {
    for rel in [
        "roles/planner.md",
        "roles/builder.md",
        "roles/writer.md",
        "roles/learner.md",
        "roles/reviewer.md",
        "roles/attacker.md",
        "AGENTS.md",
        "README.md",
    ] {
        let low = text(rel).to_lowercase();
        let old = ["refused word", "no such list", "word of that list"];
        for gone in old.into_iter().chain(["the list stays in"]) {
            assert!(!low.contains(gone), "{rel}: {gone}");
        }
    }
}

#[test]
fn the_pages_keep_the_sentence_limits() {
    for role in ["planner", "builder", "writer", "learner", "reviewer"] {
        let rel = format!("roles/{role}.md");
        has_all(&rel, &["20 words", "6 sentences", "semicolon"]);
    }
    has_all("README.md", &["20 words"]);
}

#[test]
fn the_safety_rules_put_the_ste_check_in_the_place_of_the_list() {
    let names: [&[&str]; 3] = [
        &["reviewer", "plain words", "19 November 2026"],
        &["`ste`", "`ste_check`", "28 November 2026"],
        &["PR text", "bad review", "`plan`"],
    ];
    let page = text("AGENTS.md");
    for group in names {
        let all = |l: &str| group.iter().all(|n| l.contains(n));
        assert!(page.lines().any(all), "AGENTS.md: {group:?}");
    }
}

/// The sentence of rule 5 of the writer about the causes of a correction.
const CAUSES: &str =
    "The causes are a violation of STE, a sentence limit, or a disagreement with the change.";

#[test]
fn the_writer_page_names_the_causes_of_a_correction() {
    has_all("roles/writer.md", &[CAUSES]);
}

#[test]
fn the_documents_name_the_step_and_the_setting() {
    for rel in ["AGENTS.md", "README.md", "ARCHITECTURE.md"] {
        let page = text(rel);
        assert!(page.contains("ste_check"), "{rel}: ste_check");
    }
    for rel in ["AGENTS.md", "README.md"] {
        let page = text(rel);
        assert!(page.contains("ste:"), "{rel}: ste:");
        assert!(page.contains("--check"), "{rel}: --check");
    }
    let page = text("AGENTS.md");
    let row = |l: &str| l.starts_with("| `tests/ste_check.rs`");
    assert!(page.lines().any(row), "no row for the test file");
}
