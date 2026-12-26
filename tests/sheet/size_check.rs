//! Tests of the step `size_check` of the default sheet. The step counts
//! the lines and the bytes of `AGENTS.md` and of each file of `docs/rules/`
//! in the run branch. A file above its limit gives a bad result only if
//! the run changed it.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The line limit of `AGENTS.md`.
const AGENTS_LINES: usize = 230;

/// The byte limit of `AGENTS.md`: 22 KB.
const AGENTS_BYTES: usize = 22 * 1024;

/// The byte limit of each file of `docs/rules/`: 40 KB.
const RULES_BYTES: usize = 40 * 1024;

/// The end of the line of a file above its limit.
const ABOVE: &str = " Above the limit.";

/// Builds the work copy and the clean copy of a run. `$1` is the run
/// folder. The line `BASE` gets the commands of one test before the base
/// commit. The clean copy is a clone of that commit. The files of the
/// folder `files` go into the last commit of the run branch. The line
/// `EXTRA` gets the commands of one test, before that commit. The commands
/// of `after.sh` run after it.
const SETUP: &str = r#"set -e
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null
r=$1
g() {
  git -c user.name=t -c user.email=t@t -c commit.gpgsign=false \
    -c core.hooksPath=/dev/null -C "$r/work" "$@"
}
mkdir -p "$r/work"
g init --quiet --initial-branch=master
echo base > "$r/work/base.txt"
BASE
g add -A
g commit --quiet -m base
git clone --quiet "$r/work" "$r/clean"
g checkout --quiet -b "codeumbrella/${r##*/}"
cp -R files/. "$r/work/"
EXTRA
g add -A
g commit --quiet -m work
[ ! -f after.sh ] || . ./after.sh
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_graph() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

/// A new empty project folder with a space in its name. It gives the
/// full path.
fn folder() -> common::TempDir {
    let dir = common::temp_folder("size folder");
    fs::create_dir_all(dir.join("files")).unwrap();
    dir
}

/// Puts a file into the folder `files` of a project.
fn put(dir: &Path, rel: &str, body: &str) {
    let path = dir.join("files").join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// A text of `lines` lines and `bytes` bytes. Each line ends with a line
/// end. The last line holds the bytes that the short lines do not hold.
fn sized(lines: usize, bytes: usize) -> String {
    let mut body = "a\n".repeat(lines - 1);
    let fill = bytes - body.len() - 1;
    body.push_str(&"a".repeat(fill));
    body.push('\n');
    assert_eq!(body.len(), bytes);
    body
}

/// The line of `AGENTS.md` in the output of the step.
fn agents_line(lines: usize, bytes: usize) -> String {
    let limit = format!("Limit: {AGENTS_LINES} lines, {AGENTS_BYTES} bytes.");
    format!("AGENTS.md: {lines} lines, {bytes} bytes. {limit}")
}

/// The line of a file of `docs/rules/` in the output of the step.
fn rules_line(rel: &str, lines: usize, bytes: usize) -> String {
    let limit = format!("Limit: {RULES_BYTES} bytes.");
    format!("{rel}: {lines} lines, {bytes} bytes. {limit}")
}

/// Fails if no line of `text` is the same as `line`.
fn has(text: &str, line: &str) {
    let found = text.lines().any(|l| l == line);
    assert!(found, "no line {line:?} in:\n{text}");
}
/// Puts a simulated `muninn` in `dir/bin`, first on the `PATH` of `command`.
/// So the step `recall` reads no store of the person.
fn muninn_first(command: &mut Command, dir: &Path) {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = env::var("PATH").unwrap_or_default();
    command.env("PATH", format!("{}:{path}", tools.display()));
}

/// Starts the built command.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    muninn_first(&mut command, dir);
    command.output().expect("start codeumbrella")
}

fn all(out: &Output) -> String {
    let first = String::from_utf8_lossy(&out.stdout);
    let second = String::from_utf8_lossy(&out.stderr);
    format!("{first}{second}")
}

/// The folder of the one run of a project.
fn run_folder(dir: &Path) -> PathBuf {
    let runs = dir.join(".codeumbrella/runs");
    fs::read_dir(runs).unwrap().next().unwrap().unwrap().path()
}

/// The log line of the last try of a step in the one run of a project.
fn log_line(dir: &Path, step: &str) -> Value {
    let log = run_folder(dir).join("log.jsonl");
    let log = fs::read_to_string(log).unwrap();
    let lines = log.lines().map(|l| serde_json::from_str(l).unwrap());
    let mut found: Vec<Value> = lines.collect();
    found.retain(|l| l["step"] == step);
    found.pop().unwrap_or_else(|| panic!("no {step}: {log}"))
}

/// The result of one run of the step `size_check`.
struct Done {
    run: String,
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
}

/// Runs the step `size_check` of the default sheet in a new run of the
/// project `dir`. `base` runs before the base commit. `extra` runs before
/// the commit of the run branch. `after` runs after that commit. At the
/// end, the folder of the project goes away.
fn check_all(dir: &Path, base: &str, extra: &str, after: &str) -> Done {
    let setup = dir.join("setup.sh");
    let script = SETUP.replace("BASE", base).replace("EXTRA", extra);
    fs::write(&setup, script).unwrap();
    if !after.is_empty() {
        let after = format!("{after}\n");
        fs::write(dir.join("after.sh"), after).unwrap();
    }
    let graph = default_graph();
    let step = graph.step("size_check").expect("no step size_check");
    let run = serde_json::to_string(&step.run).unwrap();
    let setup = setup.display().to_string();
    let setup = serde_json::to_string(&setup).unwrap();
    let sheet = format!(
        r#"start: setup
steps:
  setup:
    type: command
    run: [[sh, {setup}, ".codeumbrella/runs/{{run}}"]]
    next: size_check
  size_check:
    type: command
    run: {run}
"#
    );
    fs::write(dir.join("sheet.yaml"), sheet).unwrap();
    let out = cu(
        dir,
        &[
            "--min-free-gb",
            "0",
            "--sheet",
            "sheet.yaml",
            "run",
            "a task",
        ],
    );
    assert!(out.status.success(), "{}", all(&out));
    let found = log_line(dir, "size_check");
    let ok = found["ok"].as_bool().unwrap();
    let summary = found["summary"].as_str().unwrap().to_owned();
    let name = run_folder(dir).file_name().unwrap().to_owned();
    let run = name.to_string_lossy().into_owned();
    fs::remove_dir_all(dir).unwrap();
    Done { run, ok, summary }
}

/// Runs the step with no commands before the base commit.
fn check(dir: &Path, extra: &str, after: &str) -> Done {
    check_all(dir, "", extra, after)
}

// The default sheet.

#[test]
fn the_step_comes_between_write_pr_and_ste_check() {
    let graph = default_graph();
    let step = graph.step("size_check").expect("no step size_check");
    assert_eq!(step.kind, Kind::Command);
    assert!(step.role.is_none(), "the step has a role");
    assert_eq!(step.next.as_deref(), Some("ste_check"));
    assert_eq!(step.on_bad.as_deref(), Some("repair"));
    let writer = graph.step("write_pr").unwrap();
    assert_eq!(writer.next.as_deref(), Some("size_check"));
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.max_tries, Some(3));
}

// The limits.

#[test]
fn files_at_the_limits_give_a_good_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(AGENTS_LINES, AGENTS_BYTES));
    put(&dir, "docs/rules/sheet.md", &sized(300, RULES_BYTES));
    put(&dir, "docs/rules/a b.md", &sized(2, 10));
    let done = check(&dir, "", "");
    let lines = [
        agents_line(AGENTS_LINES, AGENTS_BYTES),
        rules_line("docs/rules/a b.md", 2, 10),
        rules_line("docs/rules/sheet.md", 300, RULES_BYTES),
    ];
    assert_eq!(done.good(), lines.join("\n"));
}

#[test]
fn one_line_above_the_limit_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(AGENTS_LINES + 1, 1000));
    let done = check(&dir, "", "");
    let line = agents_line(AGENTS_LINES + 1, 1000);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_last_line_with_no_line_end_counts_as_a_line() {
    let dir = folder();
    let body = format!("{}a", "a\n".repeat(AGENTS_LINES));
    put(&dir, "AGENTS.md", &body);
    let done = check(&dir, "", "");
    let line = agents_line(AGENTS_LINES + 1, body.len());
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn one_byte_above_the_limit_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, AGENTS_BYTES + 1));
    let done = check(&dir, "", "");
    let line = agents_line(10, AGENTS_BYTES + 1);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_large_file_of_docs_rules_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    put(&dir, "docs/rules/safety.md", &sized(10, RULES_BYTES + 1));
    let done = check(&dir, "", "");
    let rules = rules_line("docs/rules/safety.md", 10, RULES_BYTES + 1);
    let lines = [agents_line(10, 100), format!("{rules}{ABOVE}")];
    assert_eq!(done.error(), lines.join("\n"));
}

#[test]
fn a_large_file_in_a_folder_of_docs_rules_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let rel = "docs/rules/more/notes.md";
    put(&dir, rel, &sized(10, RULES_BYTES + 1));
    let done = check(&dir, "", "");
    let rules = rules_line(rel, 10, RULES_BYTES + 1);
    has(done.error(), &format!("{rules}{ABOVE}"));
}

#[test]
fn a_large_file_out_of_docs_rules_is_not_counted() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    put(&dir, "docs/decisions.md", &sized(10, 50_000));
    put(&dir, "docs/rules.md", &sized(10, 50_000));
    put(&dir, "README.md", &sized(500, 50_000));
    let done = check(&dir, "", "");
    assert_eq!(done.good(), agents_line(10, 100));
}

#[test]
fn a_name_with_a_quote_is_in_the_line_as_it_is() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let rel = "docs/rules/a\"b.md";
    put(&dir, rel, &sized(10, RULES_BYTES + 1));
    let done = check(&dir, "", "");
    let rules = rules_line(rel, 10, RULES_BYTES + 1);
    has(done.error(), &format!("{rules}{ABOVE}"));
}

/// The line of a name of `docs/rules/` with a control character.
const CONTROL: &str = "docs/rules: a name with a control character.";

#[test]
fn a_name_with_a_line_end_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let extra = r#"mkdir -p "$r/work/docs/rules"
printf 'a\n' > "$r/work/docs/rules/a
b.md""#;
    let done = check(&dir, extra, "");
    let error = done.error();
    has(error, CONTROL);
    assert!(!error.lines().any(|l| l == "b.md"), "{error}");
}

#[test]
fn a_name_with_a_tab_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let extra = r#"mkdir -p "$r/work/docs/rules"
n=$(printf 'a\tb.md')
printf 'a\n' > "$r/work/docs/rules/$n""#;
    let done = check(&dir, extra, "");
    has(done.error(), CONTROL);
}

// A project with no `AGENTS.md`.

#[test]
fn a_project_with_no_agents_md_gives_a_good_result() {
    let dir = folder();
    put(&dir, "README.md", "a\n");
    let done = check(&dir, "", "");
    assert_eq!(done.good(), "AGENTS.md: no file.");
}

#[test]
fn with_no_agents_md_a_large_rules_file_gives_a_bad_result() {
    let dir = folder();
    let rel = "docs/rules/sheet.md";
    put(&dir, rel, &sized(10, RULES_BYTES + 1));
    let done = check(&dir, "", "");
    let error = done.error();
    has(error, "AGENTS.md: no file.");
    let rules = rules_line(rel, 10, RULES_BYTES + 1);
    has(error, &format!("{rules}{ABOVE}"));
}

// A file that the run did not change.

/// Commands before the base commit. They write a long `AGENTS.md` and a
/// large file of `docs/rules/`.
const LARGE_BASE: &str = r#"seq 1 400 > "$r/work/AGENTS.md"
mkdir -p "$r/work/docs/rules"
head -c 50000 /dev/zero | tr '\0' a > "$r/work/docs/rules/old.md""#;

#[test]
fn a_large_file_that_the_run_did_not_change_gives_a_good_result() {
    let dir = folder();
    put(&dir, "README.md", "a\n");
    let done = check_all(&dir, LARGE_BASE, "", "");
    let lines = [
        "AGENTS.md: above the limit, not changed by this run.",
        "docs/rules/old.md: above the limit, not changed by this run.",
    ];
    assert_eq!(done.good(), lines.join("\n"));
}

#[test]
fn a_large_file_that_the_run_changed_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(AGENTS_LINES + 1, 1000));
    let done = check_all(&dir, LARGE_BASE, "", "");
    let error = done.error();
    let line = agents_line(AGENTS_LINES + 1, 1000);
    has(error, &format!("{line}{ABOVE}"));
    let old = "docs/rules/old.md: above the limit, not changed by this run.";
    has(error, old);
}

#[test]
fn a_change_of_master_after_the_base_is_not_a_change_of_the_run() {
    let dir = folder();
    put(&dir, "README.md", "a\n");
    let after = r#"g checkout --quiet master
seq 1 500 > "$r/work/AGENTS.md"
g add AGENTS.md
g commit --quiet -m master
git -C "$r/clean" fetch --quiet origin"#;
    let done = check_all(&dir, LARGE_BASE, "", after);
    let line = "AGENTS.md: above the limit, not changed by this run.";
    has(done.good(), line);
}

/// The line of a step with no base.
const NO_BASE: &str = "size_check: no base, each file counts as changed.";

#[test]
fn with_no_clean_copy_each_file_counts_as_changed() {
    let dir = folder();
    put(&dir, "README.md", "a\n");
    let done = check_all(&dir, LARGE_BASE, "", r#"rm -rf "$r/clean""#);
    let error = done.error();
    has(error, NO_BASE);
    let line = agents_line(400, 1492);
    has(error, &format!("{line}{ABOVE}"));
}

#[test]
fn a_base_that_the_work_copy_has_not_gives_the_no_base_line() {
    let dir = folder();
    put(&dir, "README.md", "a\n");
    let after = r#"c() { git -c core.hooksPath=/dev/null -C "$r/clean" "$@"; }
t=$(c rev-parse 'HEAD^{tree}')
s=$(echo other | c -c user.name=t -c user.email=t@t commit-tree "$t")
c update-ref refs/remotes/origin/master "$s""#;
    let done = check_all(&dir, LARGE_BASE, "", after);
    let error = done.error();
    has(error, NO_BASE);
    let line = agents_line(400, 1492);
    has(error, &format!("{line}{ABOVE}"));
}

#[test]
fn a_renamed_rules_file_that_is_too_large_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let base = r#"mkdir -p "$r/work/docs/rules"
head -c 30000 /dev/zero | tr '\0' a > "$r/work/docs/rules/old.md""#;
    let extra = r#"g mv docs/rules/old.md docs/rules/new.md
head -c 11000 /dev/zero | tr '\0' a >> "$r/work/docs/rules/new.md""#;
    let done = check_all(&dir, base, extra, "");
    let rules = rules_line("docs/rules/new.md", 1, 41_000);
    has(done.error(), &format!("{rules}{ABOVE}"));
}

// The step reads the commit of the run branch.

#[test]
fn a_small_file_in_the_folder_hides_no_byte_of_the_commit() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, AGENTS_BYTES + 1));
    let after = r#"printf 'a\n' > "$r/work/AGENTS.md""#;
    let done = check(&dir, "", after);
    let line = agents_line(10, AGENTS_BYTES + 1);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_large_file_that_is_not_committed_is_not_counted() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let big = sized(AGENTS_LINES + 10, AGENTS_BYTES + 10);
    fs::write(dir.join("big.txt"), big).unwrap();
    let after = r#"cp big.txt "$r/work/AGENTS.md""#;
    let done = check(&dir, "", after);
    assert_eq!(done.good(), agents_line(10, 100));
}

#[test]
fn another_head_of_the_work_copy_hides_no_file() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, AGENTS_BYTES + 1));
    let done = check(&dir, "", "g checkout --quiet master");
    let line = agents_line(10, AGENTS_BYTES + 1);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_tag_with_the_short_name_of_the_branch_hides_no_file() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, AGENTS_BYTES + 1));
    let after = r#"g checkout --quiet master
printf 'a\n' > "$r/work/AGENTS.md"
g add AGENTS.md
g commit --quiet -m small
g tag "codeumbrella/${r##*/}""#;
    let done = check(&dir, "", after);
    let line = agents_line(10, AGENTS_BYTES + 1);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_replace_ref_of_the_work_copy_hides_no_byte() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, AGENTS_BYTES + 1));
    let after = r#"small=$(printf 'a\n' | g hash-object -w --stdin)
big=$(g rev-parse "HEAD:AGENTS.md")
g replace "$big" "$small""#;
    let done = check(&dir, "", after);
    let line = agents_line(10, AGENTS_BYTES + 1);
    has(done.error(), &format!("{line}{ABOVE}"));
}

#[test]
fn a_work_copy_with_no_run_branch_gives_a_bad_result() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let after = r#"g checkout --quiet master
g branch --quiet -D "codeumbrella/${r##*/}""#;
    let done = check(&dir, "", after);
    let branch = format!("refs/heads/codeumbrella/{}", done.run);
    let line = format!("size_check: no branch {branch}.");
    has(done.error(), &line);
}

// An entry that is not a plain file, or a `docs/rules` that is not a folder.

#[test]
fn a_link_as_agents_md_is_not_checked() {
    let dir = folder();
    let extra = r#"ln -s base.txt "$r/work/AGENTS.md""#;
    let done = check(&dir, extra, "");
    let line = "AGENTS.md: not a plain file, not checked.";
    assert_eq!(done.good(), line);
}

#[test]
fn a_link_in_docs_rules_is_not_checked() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let extra = r#"mkdir -p "$r/work/docs/rules"
ln -s ../../base.txt "$r/work/docs/rules/link.md""#;
    let done = check(&dir, extra, "");
    let link = "docs/rules/link.md: not a plain file, not checked.";
    let lines = [agents_line(10, 100), link.to_owned()];
    assert_eq!(done.good(), lines.join("\n"));
}

#[test]
fn a_file_as_docs_rules_is_not_checked() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    put(&dir, "docs/rules", &sized(10, RULES_BYTES + 1));
    let done = check(&dir, "", "");
    let rules = "docs/rules: not a folder, not checked.";
    let lines = [agents_line(10, 100), rules.to_owned()];
    assert_eq!(done.good(), lines.join("\n"));
}

#[test]
fn a_link_as_docs_is_not_checked() {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    let extra = r#"ln -s base.txt "$r/work/docs""#;
    let done = check(&dir, extra, "");
    let rules = "docs/rules: not a folder, not checked.";
    let lines = [agents_line(10, 100), rules.to_owned()];
    assert_eq!(done.good(), lines.join("\n"));
}

// The `<!--` in `body.md` of the paper `pr`.

/// Runs the step with `body` as the file `body.md` of the paper `pr`.
fn check_body(body: &str) -> Done {
    let dir = folder();
    put(&dir, "AGENTS.md", &sized(10, 100));
    fs::write(dir.join("body.md"), body).unwrap();
    let after = r#"mkdir -p "$r/papers/pr"
cp body.md "$r/papers/pr/body.md""#;
    check(&dir, "", after)
}

/// The line that ends a fence, and the text before a fence, do not change
/// how the check reads the text after the fence.
#[test]
fn a_comment_sign_in_code_after_a_fence_is_good() {
    let bodies = [
        "```\ncode\n```\nThe `<!--` sign.\n",
        "```\ncode\n````\nThe `<!--` sign.\n",
        "- a\n\n  ```\n  code\n  ```\n  The `<!--` sign.\n",
        "A ` sign.\n```\ncode\n```\nThe `<!--` sign.\n",
    ];
    for body in bodies {
        let done = check_body(body);
        assert!(done.ok, "{body:?}: {}", done.summary);
    }
}

#[test]
fn a_comment_after_a_fence_gives_a_bad_result() {
    let bodies = [
        "```\ncode\n```\n<!-- a -->\n",
        "```\ncode\n```\nA `code\nof two lines` <!-- a ` b\n",
    ];
    for body in bodies {
        let done = check_body(body);
        assert!(done.error().contains("<!--"), "{body:?}");
    }
}

/// A backslash makes only the next backtick text.
#[test]
fn a_backslash_before_backticks_hides_no_comment() {
    for body in ["\\`` a ` <!-- b `\n", "\\\\` a ` <!-- b `\n"] {
        let done = check_body(body);
        assert!(done.error().contains("<!--"), "{body:?}");
    }
    let done = check_body("A \\` sign and the `<!--` sign.\n");
    assert!(done.ok, "{}", done.summary);
}
