//! Tests of the step `recall` of the default sheet. It runs `muninn` and
//! `git log` before `plan`, and writes `recall.txt` in the run folder. A
//! simulated `muninn` gives each answer. No AI, no real store, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Run;
use codeumbrella::graph::Kind;
use serde_json::Value;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The run id of each test.
const ID: &str = "run-1795000000-0007";

/// The run id of an earlier run of the same project.
const EARLIER: &str = "run-1794000000-0003";

/// The run id of an earlier run from a different day.
const OTHER_DAY: &str = "run-1795100000-0001";

/// The run id of one of the first runs. It has no four digits at its end.
const SHORT: &str = "run-1793000000";

/// The number of a hit and the time of its chat, as `muninn` writes them.
const TIME: &str = r#""id": 41, "ts": "2026-12-30T10:00:00.000Z""#;

/// Five texts for code marks. The longest one is the first.
const MARKS: [&str; 5] = ["a long text", "a b c d e", "seven 7", "three", "one"];

/// The name of the new step.
const STEP: &str = "recall";

/// The word of a search that looks at the chats of all folders.
const ALL: &str = "--all-projects";

/// The store of `muninn`, as a deny line of a settings file names it.
const STORE: &str = "~/.local/share/muninn";

/// The keys of a Codex settings file that can hide the store of `muninn`.
const CODEX_KEYS: [&str; 4] = [
    "{home}",
    "{home}/.local",
    "{home}/.local/share",
    "{home}/.local/share/muninn",
];

/// The labels of the counts in the line of the step, in its sequence.
const LABELS: [&str; 5] = ["searches", "refs", "opens", "errors", "knowledge notes"];

/// The words before the cause, if the step made no search.
const NO_SEARCH: &str = "no search";

/// The cause for a notebook that gives no task.
const UNREADABLE: &str = "cannot read the task in state.json";

/// The cause for a first line that can be an option of `muninn`.
const DASH: &str = "the first line of the task starts with `-`";

/// The cause for a task with no text.
const EMPTY: &str = "the task has no text";

/// Notebooks that give no task text.
const BAD_NOTEBOOKS: [&str; 6] = [
    "",
    "not json",
    "{}",
    r#"["a task"]"#,
    r#"{"task": null}"#,
    r#"{"task": 7}"#,
];

/// A first line with characters that JSON or a shell can change.
const ODD: &str = r#"Say "é" at C:\new\t, 100%s of $HOME."#;

/// A simulated `muninn`. It writes each call into `$CU_DATA/calls.txt`: the
/// folder of the call and each word, each in brackets. A search with
/// `--all-projects` reads `$CU_DATA/runs.json`, other calls `hits.json`. With
/// `--page 2`, it reads the file `.page2.json`, and so on. A page with no
/// file is empty. In an answer, `QQ` becomes the number of the call.
///
/// A search with `FAILS` gives exit 4. A search with `NOJSON` gives
/// text that is not JSON. With `--all-projects`, these two have the word
/// `OTHER`, as text of a different project. An open of the ref `r-bad`
/// gives exit 3. An open of a ref with `big` gives 20000 bytes `Y` and
/// then a line `END`.
const MUNINN: &str = r#"d=$(pwd -P)
printf '[%s]' "$d" >> "$CU_DATA/calls.txt"
for a in "$@"; do printf '[%s]' "$a"; done >> "$CU_DATA/calls.txt"
echo >> "$CU_DATA/calls.txt"
n=$(wc -l < "$CU_DATA/calls.txt" | tr -d ' ')
f=hits
x=
case " $* " in *" --all-projects "*) f=runs x=OTHER ;; esac
last=
for a in "$@"; do
  [ "$last" = --page ] && [ "$a" != 1 ] && f="$f.page$a"
  last=$a
done
[ -f "$CU_DATA/$f.json" ] || f=empty
case "$1" in
  search)
    case "$*" in
      *FAILS*) echo "{\"error\": \"store_unavailable\"} $x"; echo "E $x" >&2; exit 4 ;;
      *NOJSON*) echo "not json $x"; exit 0 ;;
    esac
    sed "s/QQ/$n/g" "$CU_DATA/$f.json"
    ;;
  open)
    case "$*" in *r-bad*) echo '{"error": "not_found"}'; exit 3 ;; esac
    printf '{"notice": "n", "text": "OPENED %s"}\n' "$*"
    case "$*" in *big*)
      head -c 20000 /dev/zero | tr '\0' Y
      printf '\nEND %s\n' "$*" ;;
    esac
    ;;
  *) exit 2 ;;
esac"#;

/// A simulated `git`. It writes the value of `GIT_ALLOW_PROTOCOL` and each
/// word into `$CU_DATA/git.txt`. Then it runs the `git` of the computer.
const GIT: &str = r#"#!/bin/sh
for a in "$GIT_ALLOW_PROTOCOL" "$@"; do printf '[%s]' "$a"; done >> "$CU_DATA/git.txt"
echo >> "$CU_DATA/git.txt"
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// A simulated `git` that gives an error.
const BAD_GIT: &str = "#!/bin/sh\necho NOISE >&2\nexit 128\n";

/// The words that each git command of the step has.
const SAFE: [&str; 4] = [
    "[core.fsmonitor=false]",
    "[core.hooksPath=/dev/null]",
    "[--no-replace-objects]",
    "[--literal-pathspecs]",
];

/// The lines of a commit that name its author and its committer. The author
/// wrote each change on 1 December 2026. Its commit is from 31 December.
const WHO: &str = "author t <t@t> 1796126400 +0000
committer t <t@t> 1798718400 +0000
";

/// The date of each commit, as the list of changes has it.
const DATE: &str = " 2026-12-31 ";

/// The heading line of the list of changes.
const HEADING: &str = "Merged changes of the files of the task:";

/// A task with three files. The second file has code marks.
const TASK: &str = "Make the queue faster.
Purpose: a shorter wait.
Files: src/main.rs, `roles/planner.md`, README.md
Test command: cargo test --offline
";

/// The texts that `TASK` gives to `muninn search`.
const QUERIES: [&str; 4] = [
    "Make the queue faster.",
    "src/main.rs",
    "roles/planner.md",
    "README.md",
];

/// A task with commands and options in its text.
const BAD_TASK: &str = "Fix $(touch made-a) and `touch made-b`.
It says `$(touch made-c)` and `--raw`.
Files: --all-projects, -x.rs, ok.rs
";

/// A task with an error text and a file in code marks.
const ERROR_TASK: &str = "Fix it.
The test says `cannot push: a remote ref` in `src/a.rs`.
Then `cannot push: a remote ref` comes again. One mark ` has no end.
Files: src/a.rs
";

/// One call of the simulated `muninn`: its folder and its words.
#[derive(Debug)]
struct Call {
    dir: PathBuf,
    words: Vec<String>,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// The items of a list of hits, each with its ref and a snippet.
fn items(refs: &[&str]) -> String {
    let each: Vec<String> = refs
        .iter()
        .map(|r| format!(r#"{{"id": 41, "ref": "{r}", "snippet": "SNIP {r}"}}"#))
        .collect();
    each.join(", ")
}

/// A hit with `cwd`, the folder of its chat.
fn hit(r: &str, cwd: &Path) -> String {
    let cwd = cwd.display();
    format!(r#"{{"cwd": "{cwd}", "id": 41, "ref": "{r}", "snippet": "SNIP {r}"}}"#)
}

/// The items of a list of hits from chats in the folder `cwd`.
fn items_in(refs: &[&str], cwd: &Path) -> String {
    let each: Vec<String> = refs.iter().map(|r| hit(r, cwd)).collect();
    each.join(", ")
}

/// A knowledge note in the layout of `muninn`, with this text.
fn note(text: &str) -> String {
    let id = r#""form": "note", "id": "K_1", "kind": "rule""#;
    format!(r#"{{{id}, "state": "active", "text": "{text}"}}"#)
}

/// A page of a search in the layout of `muninn`. It is JSON on one
/// line. `hits` and `tools` have the items of the two lists of hits.
/// `notes` gives the texts of the list `knowledge`.
fn page_of(hits: &str, tools: &str, notes: &[&str], more: bool) -> String {
    let k: Vec<String> = notes.iter().copied().map(note).collect();
    let k = k.join(", ");
    let head = format!("{{\"has_more\": {more}, \"hits\": [{hits}], ");
    let mid = format!("\"knowledge\": [{k}], \"notice\": \"n\", ");
    format!("{head}{mid}\"tool_output_hits\": [{tools}]}}\n")
}

/// A page with hits that name no folder.
fn page_with(hits: &[&str], tools: &[&str], notes: &[&str], more: bool) -> String {
    page_of(&items(hits), &items(tools), notes, more)
}

/// A page of a search with no knowledge note.
fn page(hits: &[&str], tools: &[&str], more: bool) -> String {
    page_with(hits, tools, &[], more)
}

/// A page with hits from the chats of the run `id` of this project.
fn page_from(dir: &Path, id: &str, hits: &[&str], more: bool) -> String {
    let hits = items_in(hits, &copy_of(dir, id));
    page_of(&hits, "", &[], more)
}

/// Writes the answer `name` of the simulated `muninn`.
fn answer(dir: &Path, name: &str, text: &str) {
    let file = dir.join("bin").join(format!("{name}.json"));
    fs::write(file, text).unwrap();
}

/// The run folder of the test.
fn run_folder(dir: &Path) -> PathBuf {
    dir.join(".codeumbrella/runs").join(ID)
}

/// The full path of the project folder.
fn top(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).unwrap()
}

/// The full path of the work copy of the run `id`.
fn copy_of(dir: &Path, id: &str) -> PathBuf {
    top(dir).join(".codeumbrella/runs").join(id).join("work")
}

/// The run id of one more earlier run. Each number gives a different run.
fn more_run(n: usize) -> String {
    format!("run-179400000{n}-0003")
}

/// A project folder with a run of `task`. The supervisor makes the notebook
/// and the folder `work`, as for a task that the person gives directly.
/// So the run folder has no `task.txt`. The folder `work` is empty.
///
/// A simulated `muninn` is in its folder `bin`. Each first page finds the
/// hits `refs`, with no more pages. With `--all-projects`, these hits come
/// from an earlier run of the project.
fn project(task: &str, refs: &[&str]) -> common::TempDir {
    let dir = common::temp_folder("recall");
    let run = run_folder(&dir);
    Run::start(run, task, &common::default_sheet()).unwrap();
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::put_tool(&bin, "muninn", &format!("#!/bin/sh\n{MUNINN}\n"));
    answer(&dir, "hits", &page(refs, &[], false));
    answer(&dir, "runs", &page_from(&dir, EARLIER, refs, false));
    answer(&dir, "empty", &page(&[], &[], false));
    dir
}

/// A task with the maximum of 16 texts. The list has these texts in the
/// sequence of their searches.
fn largest_task() -> (String, Vec<String>) {
    let names: Vec<String> = (1..=10).map(|n| format!("f{n:02}.rs")).collect();
    let marks = MARKS.map(|m| format!("`{m}`")).join(" ");
    let files = names.join(", ");
    let task = format!("Fix it.\nIt says {marks}.\nFiles: {files}\n");
    let mut all = vec!["Fix it.".to_owned()];
    all.extend(MARKS.map(str::to_owned));
    all.extend(names);
    (task, all)
}

/// Removes the work copy of the run.
fn no_work_copy(dir: &Path) {
    fs::remove_dir(run_folder(dir).join("work")).unwrap();
}

/// A `git` command in a folder, with no settings of the computer.
fn git_in(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command
}

/// Runs `git` in a folder. Gives its text.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = common::output(git_in(dir).args(args));
    assert!(out.status.success(), "git {args:?}: {}", show(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// One commit of the branch `main`, as `git fast-import` reads it. It writes
/// its title into each file.
fn change(title: &str, files: &[&str]) -> String {
    let size = title.len();
    let mut text = format!("commit refs/heads/main\n{WHO}data {size}\n{title}\n");
    for name in files {
        let file = format!("M 100644 inline {name}\ndata {size}\n{title}\n");
        text.push_str(&file);
    }
    text
}

/// Makes a repository in `dir` with these commits. The first one is the
/// earliest. One git command makes all of them.
fn import(dir: &Path, commits: &[String]) {
    git(dir, &["init", "--quiet", "-b", "main"]);
    let file = dir.join(".git/commits.txt");
    fs::write(&file, commits.concat()).unwrap();
    let mut command = git_in(dir);
    command.args(["fast-import", "--quiet"]);
    command.stdin(fs::File::open(&file).unwrap());
    let out = command.output().unwrap();
    assert!(out.status.success(), "{}", show(&out));
}

/// The `PATH` with the simulated `muninn` first.
fn with_muninn(dir: &Path) -> String {
    let path = env::var("PATH").unwrap_or_default();
    format!("{}:{path}", dir.join("bin").display())
}

/// The `PATH` with no folder that has a `muninn` command.
fn without_muninn() -> String {
    let path = env::var("PATH").unwrap_or_default();
    let has = |d: &&str| Path::new(d).join("muninn").exists();
    let kept: Vec<&str> = path.split(':').filter(|d| !has(d)).collect();
    kept.join(":")
}

/// Runs the commands of the step in `dir` with this `PATH`, as the
/// supervisor does. Gives the output of the last command that ran.
fn run_step(dir: &Path, path: &str) -> Output {
    run_in(dir, dir, path)
}

/// As `run_step`, for a start in the folder `at`. That is `dir` or a link
/// to it. The local time is the one of Tokyo, so a date in local time is
/// not the date in UTC.
fn run_in(at: &Path, dir: &Path, path: &str) -> Output {
    let graph = common::default_sheet();
    let mut last = None;
    for words in &graph.step(STEP).unwrap().run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let out = Command::new(&words[0])
            .args(&words[1..])
            .current_dir(at)
            .env("PWD", at)
            .env("PATH", path)
            .env("CU_DATA", dir.join("bin"))
            .env("TZ", "Asia/Tokyo")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .output()
            .unwrap_or_else(|e| panic!("cannot start {}: {e}", words[0]));
        let good = out.status.success();
        last = Some(out);
        if !good {
            break;
        }
    }
    last.expect("a command in the step")
}

/// Runs the step with the simulated `muninn`. The result must be good.
/// Gives the text of `recall.txt`.
fn done(dir: &Path) -> String {
    let out = run_step(dir, &with_muninn(dir));
    assert!(out.status.success(), "{}", show(&out));
    recall(dir)
}

/// The exit status and the two outputs of a command, for a message.
fn show(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{}: {stdout}{stderr}", out.status)
}

/// The lines of the standard output that are not empty.
fn lines(out: &Output) -> Vec<String> {
    let text = String::from_utf8_lossy(&out.stdout);
    let kept = text.lines().filter(|l| !l.trim().is_empty());
    kept.map(str::to_owned).collect()
}

/// True if `line` has the number `n` right before the label `label`.
fn says(line: &str, n: usize, label: &str) -> bool {
    let want = format!("{n} {label}");
    let mut found = line.match_indices(want.as_str());
    found.any(|(at, _)| {
        let before = line[..at].chars().next_back();
        !before.is_some_and(|c| c.is_ascii_digit())
    })
}

/// Checks the one line of the standard output of the step. The line
/// starts with `recall:`. It has each count of `want` with its label.
/// It also has the path of the file.
fn check_line(out: &Output, want: [usize; 5]) {
    let said = lines(out);
    assert_eq!(said.len(), 1, "{said:?}");
    let line = &said[0];
    assert!(line.starts_with("recall:"), "{line}");
    for (n, label) in want.into_iter().zip(LABELS) {
        assert!(says(line, n, label), "{n} {label}: {line}");
    }
    let path = format!("{ID}/recall.txt");
    assert!(line.contains(&path), "{line}");
}

/// Checks a good result of a step that made no search. The full line of
/// the step is fixed. The file has the cause in one line, below the first
/// line about the hits.
fn check_no_search(out: &Output, dir: &Path, errors: usize, cause: &str) {
    assert!(out.status.success(), "{}", show(out));
    let head = format!("recall: {NO_SEARCH} ({cause}), 0 searches, 0 refs");
    let counts = format!("0 opens, {errors} errors, 0 knowledge notes");
    let path = format!(".codeumbrella/runs/{ID}/recall.txt");
    let want = format!("{head}, {counts}, {path}");
    assert_eq!(lines(out), [want], "{}", show(out));
    let file = recall(dir);
    let first = file.lines().next().unwrap_or_default();
    for word in ["data", "instruction"] {
        assert!(first.contains(word), "{word}: {file}");
    }
    assert!(!first.contains(cause), "{cause}: {file}");
    let times = file.lines().filter(|l| l.contains(cause)).count();
    assert_eq!(times, 1, "{cause}: {file}");
    let found = calls(dir);
    assert!(found.is_empty(), "{found:?}");
}

/// The calls of the simulated `muninn`, in their sequence.
fn calls(dir: &Path) -> Vec<Call> {
    let file = dir.join("bin/calls.txt");
    let all = fs::read_to_string(file).unwrap_or_default();
    let mut found = Vec::new();
    for line in all.lines() {
        let inner = line.trim_start_matches('[').trim_end_matches(']');
        let mut parts = inner.split("][").map(str::to_owned);
        let at = PathBuf::from(parts.next().unwrap_or_default());
        let words = parts.collect();
        found.push(Call { dir: at, words });
    }
    found
}

/// The calls of one command of `muninn`, for example `search`.
fn of<'a>(calls: &'a [Call], command: &str) -> Vec<&'a Call> {
    calls.iter().filter(|c| c.words[0] == command).collect()
}

/// How many calls of a command have this word.
fn count(calls: &[Call], command: &str, word: &str) -> usize {
    let has = |c: &&Call| c.words[0] == command && c.words.iter().any(|w| w == word);
    calls.iter().filter(has).count()
}

/// True if a call has this word.
fn uses(calls: &[Call], word: &str) -> bool {
    calls.iter().flat_map(|c| &c.words).any(|w| w == word)
}

/// True if a call has the two words `before` and `after` in sequence.
fn pair(call: &Call, before: &str, after: &str) -> bool {
    let mut words = call.words.windows(2);
    words.any(|w| w[0] == before && w[1] == after)
}

/// The text of each search, one time, in the sequence of the calls. The
/// text is the last word of a search.
fn queries(calls: &[Call]) -> Vec<&str> {
    let mut found = Vec::new();
    for one in of(calls, "search") {
        let text = one.words[one.words.len() - 1].as_str();
        if !found.contains(&text) {
            found.push(text);
        }
    }
    found
}

/// The ref of each open, in the sequence of the calls.
fn opened(calls: &[Call]) -> Vec<&str> {
    let opens = of(calls, "open").into_iter();
    opens.map(|c| c.words[1].as_str()).collect()
}

/// The text of `recall.txt` in the run folder.
fn recall(dir: &Path) -> String {
    let file = dir.join(".codeumbrella/runs").join(ID).join("recall.txt");
    fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

/// The lines of the list of merged changes.
fn changes(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.contains(DATE)).collect()
}

/// The titles of the list of merged changes.
fn titles(text: &str) -> Vec<&str> {
    let all = changes(text).into_iter();
    all.filter_map(|l| Some(l.split_once(DATE)?.1)).collect()
}

/// Checks the full text of a file with one change and no hit. The first line
/// says that the file is data. Then come the heading, the change with `title`
/// and a last line with `end`.
fn check_short_file(text: &str, title: &str, end: &str) {
    let all: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(all.len(), 4, "{text}");
    for word in ["change", "data", "instruction"] {
        assert!(all[0].contains(word), "{word}: {text}");
    }
    assert_eq!(all[1], HEADING, "{text}");
    assert_eq!(titles(all[2]), [title], "{text}");
    assert!(all[3].contains(end), "{end}: {text}");
}

/// True if `line` is the line of a `muninn search` command for `text`.
/// A line of the output of `muninn` is not such a line.
fn is_search(line: &str, text: &str) -> bool {
    let output = line.contains("SNIP") || line.contains("has_more");
    let words = line.contains("muninn") && line.contains("search");
    !output && words && line.contains(text)
}

/// True if `line` is the line of a `muninn open` command for `r`.
fn is_open(line: &str, r: &str) -> bool {
    let words = line.contains("muninn") && line.contains("open");
    words && line.contains(r) && !line.contains("OPENED")
}

/// The Claude settings of a role.
fn claude(role: &str) -> Value {
    let rel = format!("roles/{role}.claude.json");
    serde_json::from_str(&text(&rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The strings of a list in a settings file.
fn list(value: &Value) -> Vec<String> {
    let items = value.as_array().cloned().unwrap_or_default();
    let names = items.iter().filter_map(Value::as_str);
    names.map(str::to_owned).collect()
}

/// True if a deny line hides the store of `muninn`.
fn covers(entry: &str) -> bool {
    let path = entry.strip_prefix("Read(").unwrap_or(entry);
    let path = path.strip_suffix(')').unwrap_or(path);
    let path = path.trim_end_matches("/**").trim_end_matches('/');
    STORE == path || STORE.starts_with(&format!("{path}/"))
}

#[test]
fn recall_is_a_command_step_between_test_before_and_plan() {
    let graph = common::default_sheet();
    let before = graph.step("test_before").unwrap();
    assert_eq!(before.next.as_deref(), Some(STEP));
    let step = graph.step(STEP).unwrap();
    assert_eq!(step.kind, Kind::Command);
    assert_eq!(step.next.as_deref(), Some("plan"));
    assert_eq!(step.on_bad, None);
    assert_eq!(step.max_tries, None);
    assert!(step.reads.is_empty(), "{:?}", step.reads);
    assert!(step.writes.is_empty(), "{:?}", step.writes);
    for (name, other) in &graph.steps {
        let to = Some(STEP.to_owned());
        let goes = [&other.next, &other.on_bad].contains(&&to);
        assert_eq!(goes, name == "test_before", "{name}");
    }
}

#[test]
fn each_command_of_the_step_is_posix_sh() {
    let graph = common::default_sheet();
    let run = &graph.step(STEP).unwrap().run;
    assert!(!run.is_empty(), "no command");
    for words in run {
        assert_eq!(words[0], "sh", "{words:?}");
        let bash = words.iter().any(|w| w.contains("bash"));
        assert!(!bash, "{words:?}");
    }
}

/// Each text gets two searches. The first one looks at the chats of the
/// project folder. The second one looks at the chats of all folders.
#[test]
fn recall_searches_the_first_line_and_each_file_and_opens_each_hit_one_time() {
    let dir = project(TASK, &["r-a", "r-b"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 8, "{searches:?}");
    for word in QUERIES {
        assert_eq!(count(&calls, "search", word), 2, "{word}: {calls:?}");
    }
    assert_eq!(count(&calls, "search", ALL), 4, "{calls:?}");
    for one in &searches {
        let wide = one.words.iter().any(|w| w == ALL);
        let limit = if wide { "30" } else { "3" };
        assert!(pair(one, "--limit", limit), "{one:?}");
    }
    for r in ["r-a", "r-b"] {
        assert_eq!(count(&calls, "open", r), 1, "{r}: {calls:?}");
    }
    assert_eq!(of(&calls, "open").len(), 2, "{calls:?}");
    assert!(!uses(&calls, "--page"), "{calls:?}");
    let file = recall(&dir);
    for part in ["SNIP r-a", "OPENED", "r-b"] {
        assert!(file.contains(part), "{part}: {file}");
    }
}

/// A run of the queue also has a file `task.txt`. The step does not read it.
#[test]
fn the_task_comes_from_the_notebook_and_not_from_task_txt() {
    let dir = project(TASK, &["r-a"]);
    let file = run_folder(&dir).join("task.txt");
    fs::write(file, "Other text.\nFiles: other.rs\n").unwrap();
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 8, "{calls:?}");
    for word in QUERIES {
        assert_eq!(count(&calls, "search", word), 2, "{word}: {calls:?}");
    }
    for word in ["Other text.", "other.rs"] {
        assert!(!uses(&calls, word), "{word}: {calls:?}");
    }
}

/// The notebook is JSON, so it has `\"` and `\\` in such a text. `muninn`
/// gets the characters of the person.
#[test]
fn muninn_gets_each_character_of_the_first_line_as_the_person_wrote_it() {
    let dir = project(&format!("{ODD}\nFiles: a.rs\n"), &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 4, "{calls:?}");
    assert_eq!(count(&calls, "search", ODD), 2, "{calls:?}");
    assert_eq!(count(&calls, "search", "a.rs"), 2, "{calls:?}");
    let file = recall(&dir);
    assert!(file.contains(ODD), "{file}");
}

#[test]
fn empty_lines_before_the_first_line_of_the_task_do_not_count() {
    let task = "\n  \n  Fix it.  \nMore text.\nFiles: a.rs\n";
    let dir = project(task, &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 4, "{calls:?}");
    for word in ["Fix it.", "a.rs"] {
        assert_eq!(count(&calls, "search", word), 2, "{word}: {calls:?}");
    }
}

/// The line of the step gives the cause, but no text of the task.
#[test]
fn a_task_with_only_texts_with_a_dash_tells_why_there_is_no_search() {
    let second = "\n  --all-projects  \nFiles: -x.rs, --raw\n";
    for task in ["- Fix it.\n", second] {
        let dir = project(task, &["r-a"]);
        let out = run_step(&dir, &with_muninn(&dir));
        check_no_search(&out, &dir, 0, DASH);
        let said = lines(&out);
        for word in ["Fix it.", "--all-projects", "-x.rs", "--raw"] {
            assert!(!said[0].contains(word), "{word}: {said:?}");
        }
    }
}

#[test]
fn a_task_with_no_text_tells_why_there_is_no_search() {
    for task in ["", " \n\t\n"] {
        let dir = project(task, &["r-a"]);
        let out = run_step(&dir, &with_muninn(&dir));
        check_no_search(&out, &dir, 0, EMPTY);
    }
}

#[test]
fn a_notebook_with_no_task_text_tells_why_there_is_no_search() {
    for text in BAD_NOTEBOOKS {
        let dir = project(TASK, &["r-a"]);
        let file = run_folder(&dir).join("state.json");
        fs::write(file, text).unwrap();
        let out = run_step(&dir, &with_muninn(&dir));
        check_no_search(&out, &dir, 1, UNREADABLE);
    }
}

#[test]
fn a_run_folder_with_no_notebook_tells_why_there_is_no_search() {
    let dir = project(TASK, &["r-a"]);
    let run = run_folder(&dir);
    fs::remove_file(run.join("state.json")).unwrap();
    fs::write(run.join("task.txt"), TASK).unwrap();
    let out = run_step(&dir, &with_muninn(&dir));
    check_no_search(&out, &dir, 1, UNREADABLE);
}

/// The exit code 127 is the one of a command that is not there.
#[test]
fn a_computer_with_no_good_jq_tells_why_there_is_no_search() {
    let dir = project(TASK, &["r-a"]);
    common::put_tool(&dir.join("bin"), "jq", "#!/bin/sh\nexit 127\n");
    let out = run_step(&dir, &with_muninn(&dir));
    check_no_search(&out, &dir, 1, UNREADABLE);
}

#[test]
fn each_search_and_each_open_runs_from_the_project_folder() {
    let dir = project("Fix it.\n", &["r-a"]);
    let runs = page_from(&dir, EARLIER, &["w-a", "r-a"], false);
    answer(&dir, "runs", &runs);
    done(&dir);
    let want = top(&dir);
    let calls = calls(&dir);
    for one in &calls {
        assert_eq!(one.dir, want, "{calls:?}");
    }
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 2, "{calls:?}");
    let wide = |c: &Call| c.words.iter().any(|w| w == ALL);
    assert!(!wide(searches[0]), "{calls:?}");
    assert!(wide(searches[1]), "{calls:?}");
    assert_eq!(opened(&calls), ["r-a", "w-a"], "{calls:?}");
}

#[test]
fn with_no_work_copy_the_step_still_looks_at_the_earlier_runs() {
    let dir = project("Fix it.\n", &["r-a"]);
    answer(&dir, "runs", &page_from(&dir, EARLIER, &["e-1"], false));
    no_work_copy(&dir);
    done(&dir);
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    assert_eq!(opened(&calls), ["r-a", "e-1"], "{calls:?}");
}

#[test]
fn a_hit_of_an_earlier_run_is_in_the_file_with_its_text() {
    let dir = project("Fix it.\n", &[]);
    let hits = hit("e-1", &copy_of(&dir, EARLIER));
    let tools = hit("t-1", &copy_of(&dir, &more_run(1)));
    answer(&dir, "runs", &page_of(&hits, &tools, &[], false));
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1", "t-1"], "{calls:?}");
    for r in ["e-1", "t-1"] {
        for part in [format!("SNIP {r}"), format!("OPENED open {r}")] {
            assert!(text.contains(&part), "{part}: {text}");
        }
    }
}

/// The date is the day of the run id in UTC, not the day of the chat. The
/// first run started at 21:20 UTC, and that is the next day in Tokyo. The
/// three hits come from the two lists of page 1 and from page 2.
#[test]
fn each_kept_hit_shows_the_id_and_the_date_of_its_run() {
    let dir = project("Fix it.\n", &[]);
    let chat = |r: &str, id: &str| {
        let plain = hit(r, &copy_of(&dir, id));
        plain.replace(r#""id": 41"#, TIME)
    };
    let (one, two) = (chat("e-1", EARLIER), chat("e-2", OTHER_DAY));
    answer(&dir, "runs", &page_of(&one, &two, &[], true));
    let three = chat("e-3", SHORT);
    answer(&dir, "runs.page2", &page_of(&three, "", &[], false));
    let text = done(&dir);
    let has_run = |l: &&str| l.contains(r#""run":"#);
    let found: Vec<&str> = text.lines().filter(has_run).collect();
    let want = [
        ("e-1", EARLIER, "2026-11-06"),
        ("e-2", OTHER_DAY, "2026-11-19"),
        ("e-3", SHORT, "2026-10-26"),
    ];
    let want = want.map(|(r, run, date)| {
        let start = format!(r#"{{"run":"{run}","date":"{date}""#);
        format!(r#"{start},"ref":"{r}","snippet":"SNIP {r}"}}"#)
    });
    assert_eq!(found, want, "{text}");
}

/// The project folder itself is the work of the first search. A hit with no
/// folder can come from each project.
#[test]
fn no_text_of_a_different_project_goes_into_the_file() {
    let dir = project("Fix it.\n", &[]);
    let here = top(&dir);
    let near = format!("{}-two", here.display());
    let runs = format!(".codeumbrella/runs/{EARLIER}/work");
    let folders = [
        PathBuf::from("/elsewhere/project"),
        Path::new("/elsewhere/project").join(&runs),
        PathBuf::from(near).join(&runs),
        here,
    ];
    let mut hits = vec![items(&["o-none"])];
    for (n, cwd) in folders.iter().enumerate() {
        hits.push(hit(&format!("o-{n}"), cwd));
    }
    hits.push(hit("e-1", &copy_of(&dir, EARLIER)));
    let tools = hit("o-tool", &folders[0]);
    let all = page_of(&hits.join(", "), &tools, &["OTHER NOTE"], false);
    let all = all.replace(r#""notice": "n""#, r#""notice": "OTHER""#);
    answer(&dir, "runs", &all);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [2, 1, 1, 0, 0]);
    let text = recall(&dir);
    for part in ["SNIP o-", "OTHER", "elsewhere", "-two"] {
        assert!(!text.contains(part), "{part}: {text}");
    }
    assert!(text.contains("SNIP e-1"), "{text}");
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1"], "{calls:?}");
}

/// The output of a search with an error can have the text of a different
/// project. The file gets only the exit status and the text of the task.
#[test]
fn an_error_of_the_search_of_all_folders_gives_no_output_to_the_file() {
    let dir = project("FAILS one\nFiles: NOJSON.rs\n", &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [4, 0, 0, 4, 0]);
    let text = recall(&dir);
    assert!(!text.contains("OTHER"), "{text}");
    let gave = text.matches("gave exit 4: FAILS one").count();
    assert_eq!(gave, 2, "{text}");
    let bad = text.matches("jq cannot read").count();
    assert_eq!(bad, 2, "{text}");
}

/// The last earlier run has the id of this run and one more digit.
#[test]
fn hits_of_the_same_run_do_not_use_a_position_of_an_earlier_run() {
    let dir = project("Fix it.\n", &[]);
    let own = copy_of(&dir, ID);
    let near = copy_of(&dir, &format!("{ID}1"));
    let hits = [
        items_in(&["own-1", "own-2", "own-3"], &own),
        hit("e-1", &copy_of(&dir, EARLIER)),
        hit("e-2", &copy_of(&dir, &more_run(1))),
        hit("e-3", &near),
    ];
    let tools = hit("own-4", &own);
    let all = page_of(&hits.join(", "), &tools, &[], false);
    answer(&dir, "runs", &all);
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1", "e-2", "e-3"], "{calls:?}");
    assert!(!text.contains("SNIP own-"), "{text}");
}

/// The hits of one run are frequently the same text from its workers. A chat
/// in a folder below the work copy is also a chat of that run.
#[test]
fn many_hits_of_one_run_do_not_hide_a_different_run() {
    let dir = project("Fix it.\n", &[]);
    let many = copy_of(&dir, EARLIER);
    let other = copy_of(&dir, &more_run(1));
    let refs = ["m-1", "m-2", "m-3", "m-4", "m-5"];
    answer(&dir, "runs", &page_from(&dir, EARLIER, &refs, true));
    let below = hit("m-6", &many.join("src"));
    answer(&dir, "runs.page2", &page_of(&below, "", &[], true));
    let last = [hit("m-7", &many), hit("o-1", &other)].join(", ");
    answer(&dir, "runs.page3", &page_of(&last, "", &[], false));
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["m-1", "o-1"], "{calls:?}");
    for part in ["SNIP m-1", "SNIP o-1", "OPENED open o-1"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    for part in ["SNIP m-2", "SNIP m-6", "SNIP m-7"] {
        assert!(!text.contains(part), "{part}: {text}");
    }
}

/// The first hit of a run is the one of the first page. In one page, the
/// list `hits` comes first. The third run is on page 2, so page 3 gets no
/// search.
#[test]
fn a_run_has_one_hit_in_the_two_lists_of_all_pages_together() {
    let dir = project("Fix it.\n", &[]);
    let first = copy_of(&dir, EARLIER);
    let [one, two] = [1, 2].map(|n| copy_of(&dir, &more_run(n)));
    let tools = [hit("t-1", &first), hit("t-2", &one)].join(", ");
    let start = page_of(&hit("e-1", &first), &tools, &[], true);
    answer(&dir, "runs", &start);
    let next = page_of(&hit("e-2", &one), &hit("t-3", &two), &[], true);
    answer(&dir, "runs.page2", &next);
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1", "t-2", "t-3"], "{calls:?}");
    assert_eq!(count(&calls, "search", ALL), 2, "{calls:?}");
    for part in ["SNIP t-1", "SNIP e-2"] {
        assert!(!text.contains(part), "{part}: {text}");
    }
}

/// The step cannot open the first hit of this run.
#[test]
fn a_hit_with_a_bad_ref_does_not_use_the_position_of_its_run() {
    let dir = project("Fix it.\n", &[]);
    let runs = page_from(&dir, EARLIER, &["r/b", "e-1"], false);
    answer(&dir, "runs", &runs);
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1"], "{calls:?}");
    assert!(!text.contains("SNIP r/b"), "{text}");
}

#[test]
fn a_page_with_fewer_than_three_earlier_runs_asks_the_next_page() {
    let dir = project("Fix it.\n", &[]);
    let first = copy_of(&dir, EARLIER);
    let [one, two, three] = [1, 2, 3].map(|n| copy_of(&dir, &more_run(n)));
    let same = items_in(&["own-1", "own-2", "own-3"], &copy_of(&dir, ID));
    let last = [hit("e-2", &first), hit("e-3", &one), hit("e-4", &two)];
    let pages = [
        ("runs", same),
        ("runs.page2", hit("e-1", &first)),
        ("runs.page3", last.join(", ")),
        ("runs.page4", hit("e-5", &three)),
    ];
    for (name, hits) in pages {
        answer(&dir, name, &page_of(&hits, "", &[], true));
    }
    done(&dir);
    let calls = calls(&dir);
    assert_eq!(count(&calls, "search", ALL), 3, "{calls:?}");
    for (n, word) in [(2, "2"), (3, "3")] {
        let one = of(&calls, "search")[n];
        assert!(pair(one, "--page", word), "{calls:?}");
        assert!(pair(one, "--limit", "30"), "{calls:?}");
    }
    assert_eq!(opened(&calls), ["e-1", "e-3", "e-4"], "{calls:?}");
}

#[test]
fn the_search_of_all_folders_reads_three_pages_at_the_maximum() {
    let dir = project("Fix it.\n", &[]);
    let own = page_from(&dir, ID, &["own-1"], true);
    answer(&dir, "runs", &own);
    for n in 2..=5 {
        answer(&dir, &format!("runs.page{n}"), &own);
    }
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(count(&calls, "search", ALL), 3, "{calls:?}");
    assert!(opened(&calls).is_empty(), "{calls:?}");
    assert!(!text.contains("SNIP own-"), "{text}");
}

#[test]
fn a_bad_later_page_keeps_the_hits_of_the_pages_before_it() {
    let dir = project("Fix it.\n", &[]);
    answer(&dir, "runs", &page_from(&dir, EARLIER, &["e-1"], true));
    answer(&dir, "runs.page2", "not json\n");
    let text = done(&dir);
    let calls = calls(&dir);
    assert_eq!(count(&calls, "search", ALL), 2, "{calls:?}");
    assert_eq!(opened(&calls), ["e-1"], "{calls:?}");
    assert!(text.contains("SNIP e-1"), "{text}");
    assert_eq!(text.matches("jq cannot read").count(), 1, "{text}");
}

/// `muninn` keeps the full path of each folder. The path of the start can
/// have a link.
#[test]
fn a_start_from_a_link_to_the_project_finds_the_earlier_runs() {
    let dir = project("Fix it.\n", &[]);
    answer(&dir, "runs", &page_from(&dir, EARLIER, &["e-1"], false));
    let link = dir.join("link");
    symlink(dir.path(), &link).unwrap();
    let out = run_in(&link, &dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(opened(&calls), ["e-1"], "{calls:?}");
}

/// A file in code marks gives one search, as a file. The text of the first
/// line comes first and the files come last.
#[test]
fn a_text_in_code_marks_gives_one_search_word_before_the_files() {
    let dir = project(ERROR_TASK, &[]);
    done(&dir);
    let calls = calls(&dir);
    let want = ["Fix it.", "cannot push: a remote ref", "src/a.rs"];
    assert_eq!(queries(&calls), want, "{calls:?}");
    assert_eq!(of(&calls, "search").len(), 6, "{calls:?}");
}

/// With no space before it, `--raw` starts with a dash.
#[test]
fn a_text_in_code_marks_loses_the_spaces_at_its_two_ends() {
    let task = "Fix it.\nIt says `  cannot push  ` and ` --raw `.\n";
    let dir = project(task, &[]);
    done(&dir);
    let calls = calls(&dir);
    let want = ["Fix it.", "cannot push"];
    assert_eq!(queries(&calls), want, "{calls:?}");
}

/// A text with single code marks in such a block also gives no search. The
/// first line of a block can name a language.
#[test]
fn a_text_in_three_code_marks_gives_no_search() {
    let end = "see `inside`\n```\nUse ```three``` here.\nIt says `one mark`.\n";
    let want = ["Fix it.", "one mark"];
    for start in ["```", "```sh"] {
        let dir = project(&format!("Fix it.\n{start}\n{end}"), &[]);
        done(&dir);
        let calls = calls(&dir);
        assert_eq!(queries(&calls), want, "{start}: {calls:?}");
    }
}

#[test]
fn the_first_line_in_code_marks_gives_no_second_search() {
    let dir = project("Fix it.\nThe title `Fix it.` says `one mark`.\n", &[]);
    done(&dir);
    let calls = calls(&dir);
    assert_eq!(queries(&calls), ["Fix it.", "one mark"], "{calls:?}");
    assert_eq!(of(&calls, "search").len(), 4, "{calls:?}");
}

/// An error text is usually longer than a name. So the longest texts stay,
/// and two texts of the same size keep their sequence.
#[test]
fn recall_searches_the_five_longest_texts_in_code_marks() {
    let marks = "`a` `bb` `four` `five` `a long text` `a much longer text` `three`";
    let task = format!("Fix it.\nIt has {marks}.\n");
    let dir = project(&task, &[]);
    done(&dir);
    let calls = calls(&dir);
    let want = [
        "Fix it.",
        "a much longer text",
        "a long text",
        "three",
        "four",
        "five",
    ];
    assert_eq!(queries(&calls), want, "{calls:?}");
}

/// In the first search, only the list `hits` counts to 3. So three tool
/// output hits do not stop the search for the next page. In the second
/// search, these three hits come from one run.
#[test]
fn a_first_page_with_no_hits_asks_page_two_and_uses_the_tool_output_hits() {
    let dir = project("Fix it.\n", &[]);
    let cwd = copy_of(&dir, EARLIER);
    let (tools, hits) = (["t-1", "t-2", "t-3"], ["p-1", "p-2"]);
    let first = page_of("", &items_in(&tools, &cwd), &[], true);
    let second = page_from(&dir, EARLIER, &hits, false);
    for name in ["hits", "runs"] {
        answer(&dir, name, &first);
        answer(&dir, &format!("{name}.page2"), &second);
    }
    done(&dir);
    let calls = calls(&dir);
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 4, "{calls:?}");
    let is_paged = |c: &&&Call| pair(c, "--page", "2");
    let paged: Vec<&&Call> = searches.iter().filter(is_paged).collect();
    assert_eq!(paged.len(), 2, "{calls:?}");
    for (one, limit) in paged.into_iter().zip(["3", "30"]) {
        assert!(one.words.iter().any(|w| w == "Fix it."), "{one:?}");
        assert!(pair(one, "--limit", limit), "{one:?}");
    }
    for r in ["p-1", "p-2", "t-1"] {
        assert_eq!(count(&calls, "open", r), 1, "{r}: {calls:?}");
    }
    assert_eq!(count(&calls, "open", "t-2"), 0, "{calls:?}");
    assert_eq!(of(&calls, "open").len(), 3, "{calls:?}");
}

#[test]
fn a_first_page_with_three_hits_asks_no_second_page() {
    let dir = project("Fix it.\n", &[]);
    let [one, two, three, four] = [1, 2, 3, 4].map(|n| copy_of(&dir, &more_run(n)));
    let hits = [hit("r-1", &one), hit("r-2", &two), hit("r-3", &three)];
    let first = page_of(&hits.join(", "), &hit("t-1", &four), &[], true);
    for name in ["hits", "runs"] {
        answer(&dir, name, &first);
    }
    done(&dir);
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    assert!(!uses(&calls, "--page"), "{calls:?}");
    for r in ["r-1", "r-2", "r-3"] {
        assert_eq!(count(&calls, "open", r), 1, "{r}: {calls:?}");
    }
    assert_eq!(count(&calls, "open", "t-1"), 0, "{calls:?}");
}

#[test]
fn the_line_of_the_step_has_no_text_of_a_hit() {
    let dir = project(TASK, &["r-a", "r-b"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [8, 2, 2, 0, 0]);
    let said = lines(&out);
    assert!(!said[0].contains("SNIP"), "{said:?}");
    assert!(!said[0].contains("OPENED"), "{said:?}");
    assert!(!said[0].contains("no muninn"), "{said:?}");
    assert!(!said[0].contains(NO_SEARCH), "{said:?}");
}

#[test]
fn recall_opens_three_hits_of_a_search_at_the_maximum() {
    let refs = ["r-1", "r-2", "r-3", "r-4", "r-5"];
    let dir = project("Fix it.\n", &refs);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    for (n, r) in refs.iter().enumerate() {
        let want = usize::from(n < 3);
        assert_eq!(count(&calls, "open", r), want, "{r}: {calls:?}");
    }
    check_line(&out, [2, 5, 3, 0, 0]);
}

/// The number in each ref is the number of its search. Searches 2 and 4 look
/// at all folders, so each of them keeps one hit of the earlier run.
#[test]
fn the_step_opens_the_first_hit_of_each_search_before_a_second_hit() {
    let refs = ["r-QQ-a", "r-QQ-b", "r-QQ-c"];
    let dir = project("Fix it.\nFiles: a.rs\n", &refs);
    done(&dir);
    let calls = calls(&dir);
    let first = ["r-1-a", "r-2-a", "r-3-a", "r-4-a"];
    let next = ["r-1-b", "r-3-b", "r-1-c", "r-3-c"];
    assert_eq!(opened(&calls), [first, next].concat(), "{calls:?}");
}

#[test]
fn recall_writes_a_new_file_in_place_of_the_file_of_before() {
    let dir = project("Fix it.\n", &["r-a"]);
    let run = dir.join(".codeumbrella/runs").join(ID);
    fs::write(run.join("recall.txt"), "STALE TEXT\n").unwrap();
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let text = recall(&dir);
    assert!(!text.contains("STALE"), "{text}");
    assert!(text.contains("OPENED"), "{text}");
    let mut names = Vec::new();
    for entry in fs::read_dir(&run).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    assert_eq!(names, ["papers", "recall.txt", "state.json", "work"]);
}

/// A file above the limit gets no search, also if the text has it in code
/// marks.
#[test]
fn recall_searches_ten_files_of_the_task_at_the_maximum() {
    let names: Vec<String> = (1..=12).map(|n| format!("f{n:02}.rs")).collect();
    let task = format!("Fix it in `f12.rs`.\nFiles: {}\n", names.join(", "));
    let dir = project(&task, &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 22, "{calls:?}");
    for (n, name) in names.iter().enumerate() {
        let want = if n < 10 { 2 } else { 0 };
        assert_eq!(count(&calls, "search", name), want, "{name}: {calls:?}");
    }
}

#[test]
fn a_search_error_and_an_open_error_do_not_stop_the_step() {
    let task = "FAILS one\nFiles: a.rs, NOJSON.rs, b.rs\n";
    let dir = project(task, &["r-bad", "r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    for word in ["FAILS one", "a.rs", "NOJSON.rs", "b.rs"] {
        assert_eq!(count(&calls, "search", word), 2, "{word}: {calls:?}");
    }
    assert_eq!(count(&calls, "open", "r-bad"), 1, "{calls:?}");
    assert_eq!(count(&calls, "open", "r-a"), 1, "{calls:?}");
    let text = recall(&dir);
    let has = |a: &str, b: &str| text.lines().any(|l| l.contains(a) && l.contains(b));
    assert!(has("gave exit 4", "FAILS one"), "{text}");
    assert!(has("gave exit 3", "r-bad"), "{text}");
    assert_eq!(lines(&out).len(), 1, "{}", show(&out));
}

/// Errors: 2 of `FAILS`, 2 of `jq` for `NOJSON`, 1 of the open of `r-bad`.
#[test]
fn a_page_that_jq_cannot_read_counts_as_an_error_and_gives_no_ref() {
    let task = "FAILS one\nFiles: a.rs, NOJSON.rs, b.rs\n";
    let dir = project(task, &["r-bad", "r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 8, "{calls:?}");
    assert_eq!(of(&calls, "open").len(), 2, "{calls:?}");
    check_line(&out, [8, 2, 2, 5, 0]);
}

#[test]
fn a_line_with_its_command_comes_before_each_output() {
    let dir = project("Fix it.\n", &["r-a"]);
    answer(&dir, "runs", &page_from(&dir, EARLIER, &["w-a"], false));
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let text = recall(&dir);
    let all: Vec<&str> = text.lines().collect();
    let at = |part: &str| all.iter().position(|l| l.contains(part));
    let first = at("SNIP r-a").unwrap_or_else(|| panic!("{text}"));
    let second = at("SNIP w-a").unwrap_or_else(|| panic!("{text}"));
    assert!(first < second, "{text}");
    let search = |l: &&str| is_search(l, "Fix it.");
    assert!(all[..first].iter().any(search), "{text}");
    let between = &all[first + 1..second];
    assert!(between.iter().any(search), "{text}");
    for r in ["r-a", "w-a"] {
        let shown = |l: &&str| l.contains("OPENED") && l.contains(r);
        let end = all.iter().position(shown);
        let end = end.unwrap_or_else(|| panic!("{r}: {text}"));
        let opens_it = |l: &&str| is_open(l, r);
        assert!(all[..end].iter().any(opens_it), "{r}: {text}");
    }
}

#[test]
fn the_step_stays_good_when_each_call_of_muninn_gives_an_error() {
    let dir = project("FAILS one\nFiles: FAILS-two.rs\n", &["r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let found = calls(&dir);
    assert_eq!(of(&found, "search").len(), 4, "{found:?}");
    assert!(of(&found, "open").is_empty(), "{found:?}");
    check_line(&out, [4, 0, 0, 4, 0]);
    let dir = project("Fix it.\n", &["r-bad"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let found = calls(&dir);
    assert_eq!(of(&found, "open").len(), 1, "{found:?}");
}

/// The list of merged changes is there too. It comes before the line about
/// `muninn`.
#[test]
fn with_no_muninn_the_step_is_good_and_says_no_muninn_in_one_line() {
    let dir = project(TASK, &["r-a"]);
    let work = copy_of(&dir, ID);
    import(&work, &[change("Faster (#1)", &["src/main.rs"])]);
    let out = run_step(&dir, &without_muninn());
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [0; 5]);
    let said = lines(&out);
    assert!(said[0].contains("no muninn"), "{said:?}");
    assert!(out.stderr.is_empty(), "{}", show(&out));
    let file = recall(&dir);
    check_short_file(&file, "Faster (#1)", "no muninn command");
    let found = calls(&dir);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn with_no_muninn_and_no_task_text_the_file_tells_the_two_causes() {
    let dir = project(TASK, &["r-a"]);
    fs::write(run_folder(&dir).join("state.json"), "{}").unwrap();
    let out = run_step(&dir, &without_muninn());
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [0, 0, 0, 1, 0]);
    let said = lines(&out);
    assert!(said[0].contains("no muninn"), "{said:?}");
    let file = recall(&dir);
    for part in ["no muninn command", UNREADABLE] {
        assert!(file.contains(part), "{part}: {file}");
    }
}

#[test]
fn a_search_with_no_ref_gives_0_refs() {
    let dir = project("Fix it.\n", &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [2, 0, 0, 0, 0]);
    assert!(of(&calls(&dir), "open").is_empty());
}

/// The option `--all-projects` comes from the step. As a file of the task,
/// it gives no search.
#[test]
fn the_task_text_runs_no_command_and_gives_muninn_no_option() {
    let dir = project(BAD_TASK, &["--raw", "r-a"]);
    done(&dir);
    for name in ["made-a", "made-b", "made-c"] {
        for folder in [dir.join(name), run_folder(&dir).join("work").join(name)] {
            assert!(!folder.exists(), "{name}");
        }
    }
    let calls = calls(&dir);
    let want = [
        "Fix $(touch made-a) and `touch made-b`.",
        "$(touch made-c)",
        "touch made-b",
        "ok.rs",
    ];
    assert_eq!(queries(&calls), want, "{calls:?}");
    for word in ["-x.rs", "--raw"] {
        assert!(!uses(&calls, word), "{word}: {calls:?}");
    }
    assert_eq!(count(&calls, "open", "r-a"), 1, "{calls:?}");
}

/// The refs come from `jq`. Only the last ref has good characters.
#[test]
fn a_ref_with_a_bad_character_or_a_dash_first_is_not_opened() {
    let good = "K_1:a.b-c";
    let refs = ["r a", "r/b", "-r", "r@x", "r-x\\ny", good];
    let dir = project("Fix it.\n", &refs);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    let opens = of(&calls, "open");
    assert_eq!(opens.len(), 1, "{calls:?}");
    assert!(pair(opens[0], "open", good), "{calls:?}");
    check_line(&out, [2, 1, 1, 0, 0]);
}

#[test]
fn a_first_line_that_starts_with_a_dash_gives_no_search() {
    let dir = project("  --all-projects  \nFiles: ok.rs\n", &["r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    assert_eq!(queries(&calls), ["ok.rs"], "{calls:?}");
    // The step searched for the file, so its line gives no cause.
    let said = lines(&out);
    assert!(!said[0].contains(NO_SEARCH), "{said:?}");
}

#[test]
fn the_first_line_loses_the_spaces_at_its_two_ends() {
    let dir = project("   Make it fast.   \n", &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    assert_eq!(count(&calls, "search", "Make it fast."), 2, "{calls:?}");
}

#[test]
fn a_space_or_a_comma_separates_the_files_of_the_task() {
    let dir = project("Fix it.\nFiles: a.rs b.rs,c.rs `d.rs`\n", &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 10, "{calls:?}");
    for word in ["Fix it.", "a.rs", "b.rs", "c.rs", "d.rs"] {
        assert_eq!(count(&calls, "search", word), 2, "{word}: {calls:?}");
    }
}

#[test]
fn the_first_line_of_the_file_says_that_each_hit_is_data() {
    let dir = project(TASK, &["r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let file = recall(&dir);
    let first = file.lines().next().unwrap_or_default().to_lowercase();
    assert!(first.contains("data"), "{file}");
    assert!(first.contains("instruction"), "{file}");
    assert!(!first.contains("snip"), "{file}");
    assert!(!first.contains("opened"), "{file}");
}

#[test]
fn the_file_has_each_knowledge_note_one_time_after_the_first_line() {
    let dir = project("Fix it.\nFiles: a.rs\n", &[]);
    let notes = ["NOTE planner test faults", "NOTE two", "NOTE three"];
    answer(&dir, "hits", &page_with(&[], &[], &notes, false));
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [4, 0, 0, 0, 3]);
    let text = recall(&dir);
    let all: Vec<&str> = text.lines().collect();
    let first = all.iter().position(|l| is_search(l, "Fix it."));
    let first = first.unwrap_or_else(|| panic!("{text}"));
    for n in notes {
        let at: Vec<usize> = (0..all.len()).filter(|&i| all[i].trim() == n).collect();
        assert_eq!(at.len(), 1, "{n}: {text}");
        assert!(at[0] > 0, "{n}: {text}");
        assert!(at[0] < first, "{n}: {text}");
    }
}

#[test]
fn the_file_keeps_the_first_8000_bytes_of_each_open() {
    let dir = project("Fix it.\n", &["big-1"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let text = recall(&dir);
    let size = text.len();
    assert!(text.contains("OPENED open big-1"), "{size}");
    assert!(!text.contains("END open big-1"), "{size}");
    let runs = text.split(|c: char| c != 'Y');
    let longest = runs.map(str::len).max().unwrap_or(0);
    assert!(longest > 7000, "{longest}");
    assert!(longest <= 8000, "{longest}");
}

/// The list of merged changes comes first, so the limit does not cut it.
#[test]
fn the_file_stops_at_200000_bytes_with_one_line_that_tells_it() {
    let names: Vec<String> = (1..=10).map(|n| format!("f{n:02}.rs")).collect();
    let task = format!("Fix it.\nFiles: {}\n", names.join(", "));
    let dir = project(&task, &["big-QQ-a", "big-QQ-b", "big-QQ-c"]);
    let last_file = [change("The last file (#1)", &["f10.rs"])];
    import(&copy_of(&dir, ID), &last_file);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let text = recall(&dir);
    let size = text.len();
    assert!(size > 150_000, "{size}");
    assert!(size <= 200_300, "{size}");
    let last = text.lines().rev().find(|l| !l.trim().is_empty());
    let last = last.unwrap_or_default();
    assert!(last.contains("200000"), "{last}");
    assert!(last.len() < 300, "{size}");
    assert_eq!(titles(&text), ["The last file (#1)"], "{size}");
}

/// The hits of this task have more text than the file can hold. The number
/// in each ref is the number of its search. Each of the 16 texts gets two
/// searches. With 8000 bytes for each hit, 25 opened hits fill the file.
#[test]
fn each_search_is_in_the_file_when_the_first_hits_have_much_text() {
    let (task, want) = largest_task();
    let dir = project(&task, &["big-QQ-a", "big-QQ-b", "big-QQ-c"]);
    let text = done(&dir);
    let size = text.len();
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 32, "{calls:?}");
    assert_eq!(queries(&calls), want, "{calls:?}");
    for word in &want {
        let shown = text.lines().filter(|l| is_search(l, word)).count();
        assert_eq!(shown, 2, "{word}: {size}");
    }
    for n in 1..=32 {
        let part = format!("SNIP big-{n}-a");
        assert!(text.contains(&part), "{part}: {size}");
    }
    let opens = opened(&calls);
    assert!((21..=25).contains(&opens.len()), "{opens:?}");
    let first: Vec<String> = (1..=20).map(|n| format!("big-{n}-a")).collect();
    assert_eq!(opens[..20], first, "{opens:?}");
}

/// The 16 answers about the project folder have 240000 bytes together. So
/// the searches alone fill the file, and the step opens no hit.
#[test]
fn search_answers_above_the_limit_stop_each_open_and_no_search() {
    let (task, want) = largest_task();
    let dir = project(&task, &["r-a"]);
    let long = items(&["r-a"]).replace("SNIP", &"x".repeat(15_000));
    answer(&dir, "hits", &page_of(&long, "", &[], false));
    done(&dir);
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 32, "{calls:?}");
    assert_eq!(queries(&calls), want, "{calls:?}");
    assert!(opened(&calls).is_empty(), "{calls:?}");
}

#[test]
fn a_write_error_of_the_file_gives_a_bad_result() {
    let dir = project("Fix it.\n", &["r-a"]);
    let run = dir.join(".codeumbrella/runs").join(ID);
    let locked = fs::Permissions::from_mode(0o555);
    fs::set_permissions(&run, locked).unwrap();
    let out = run_step(&dir, &with_muninn(&dir));
    let open = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&run, open).unwrap();
    assert!(!out.status.success(), "{}", show(&out));
    assert!(!run.join("recall.txt").exists(), "{}", show(&out));
}

// ---------------------------------------------------------------------
// The list of merged changes
// ---------------------------------------------------------------------

/// The date is the one of the commit, not of the author. A change of a
/// different file and a change of a different branch are not in the list.
#[test]
fn the_list_has_the_id_the_date_and_the_title_of_each_change_of_a_file() {
    let dir = project("Fix it.\nFiles: a.rs\n", &[]);
    let work = copy_of(&dir, ID);
    let other = change("A branch", &["a.rs"]);
    let all = [
        change("Make it (#1)", &["a.rs"]),
        change("A different file", &["b.rs"]),
        change("Repair $(touch made-a) \"it\" (#2)", &["a.rs"]),
        other.replace("heads/main", "heads/other"),
    ];
    import(&work, &all);
    let text = done(&dir);
    let id = |at: &str| git(&work, &["rev-parse", "--short", at]);
    let want = [
        format!("{}{DATE}Repair $(touch made-a) \"it\" (#2)", id("HEAD")),
        format!("{}{DATE}Make it (#1)", id("HEAD~2")),
    ];
    assert_eq!(changes(&text), want, "{text}");
    assert!(!dir.join("made-a").exists(), "{text}");
}

#[test]
fn the_list_has_30_changes_of_each_file_at_the_maximum() {
    let dir = project("Fix it.\nFiles: a.rs, b.rs\n", &[]);
    let name = |n: usize| format!("Change {n:02}");
    let mut all: Vec<String> = (1..=32).map(|n| change(&name(n), &["a.rs"])).collect();
    all.push(change("B one", &["b.rs"]));
    all.push(change("B two", &["b.rs"]));
    import(&copy_of(&dir, ID), &all);
    let text = done(&dir);
    let mut want: Vec<String> = (3..=32).rev().map(name).collect();
    want.extend(["B two", "B one"].map(str::to_owned));
    assert_eq!(titles(&text), want, "{text}");
}

#[test]
fn a_change_of_two_files_is_in_the_list_one_time() {
    let dir = project("Fix it.\nFiles: a.rs, b.rs\n", &[]);
    let all = [
        change("Only b", &["b.rs"]),
        change("The two files", &["a.rs", "b.rs"]),
    ];
    import(&copy_of(&dir, ID), &all);
    let text = done(&dir);
    assert_eq!(titles(&text), ["The two files", "Only b"], "{text}");
}

#[test]
fn the_list_comes_after_the_first_line_and_before_each_note_and_each_hit() {
    let dir = project("Fix it.\nFiles: a.rs\n", &["r-a"]);
    answer(&dir, "hits", &page_with(&["r-a"], &[], &["NOTE"], false));
    import(&copy_of(&dir, ID), &[change("One", &["a.rs"])]);
    let text = done(&dir);
    let all: Vec<&str> = text.lines().collect();
    let at = |part: &str| all.iter().position(|l| l.contains(part));
    let found = [HEADING, DATE, "NOTE", "## muninn"].map(at);
    assert!(found.iter().all(Option::is_some), "{found:?}: {text}");
    assert!(found[0] > Some(0), "{found:?}: {text}");
    assert!(found.is_sorted(), "{found:?}: {text}");
}

/// Each text of this task starts with a dash, so the step makes no search.
#[test]
fn the_list_comes_before_the_cause_of_no_search() {
    let dir = project("- Fix it.\nFiles: -x.rs\n", &["r-a"]);
    import(&copy_of(&dir, ID), &[change("One", &["-x.rs"])]);
    let text = done(&dir);
    check_short_file(&text, "One", DASH);
}

/// The limit of 10 files is only for the searches.
#[test]
fn the_list_has_the_changes_of_each_file_of_a_long_line_files() {
    let names: Vec<String> = (1..=12).map(|n| format!("f{n:02}.rs")).collect();
    let task = format!("Fix it.\nFiles: {}\n", names.join(", "));
    let dir = project(&task, &[]);
    import(&copy_of(&dir, ID), &[change("Twelve", &["f12.rs"])]);
    let text = done(&dir);
    assert_eq!(titles(&text), ["Twelve"], "{text}");
}

/// In git, `[i]` and `*` can be a pattern. A name with a dash first can be
/// an option.
#[test]
fn a_file_name_is_a_plain_path_for_git() {
    for name in ["[i].js", "*.js", "-x.js", "--all"] {
        let dir = project(&format!("Fix it.\nFiles: {name}\n"), &[]);
        let all = [change("The pattern", &["i.js"]), change("Good", &[name])];
        import(&copy_of(&dir, ID), &all);
        let text = done(&dir);
        assert_eq!(titles(&text), ["Good"], "{name}: {text}");
    }
}

#[test]
fn each_git_command_has_the_safe_options_of_the_sheet() {
    let dir = project("Fix it.\nFiles: a.rs\n", &[]);
    import(&copy_of(&dir, ID), &[change("One", &["a.rs"])]);
    common::put_tool(&dir.join("bin"), "git", GIT);
    let text = done(&dir);
    assert_eq!(titles(&text), ["One"], "{text}");
    let said = fs::read_to_string(dir.join("bin/git.txt")).unwrap();
    for line in said.lines() {
        assert!(line.starts_with("[none]"), "{said}");
        for word in SAFE {
            assert!(line.contains(word), "{word}: {said}");
        }
    }
    let log = said.lines().find(|l| l.contains("[log]"));
    let log = log.unwrap_or_default();
    assert!(log.contains("[--no-show-signature]"), "{said}");
    assert!(log.ends_with("[--][a.rs]"), "{said}");
}

/// `git replace` can show a different commit in place of an actual one.
#[test]
fn a_replaced_commit_keeps_its_own_title_in_the_list() {
    let dir = project("Fix it.\nFiles: a.rs\n", &[]);
    let work = copy_of(&dir, ID);
    let all = [change("One", &["a.rs"]), change("Two", &["a.rs"])];
    import(&work, &all);
    git(&work, &["replace", "HEAD", "HEAD~1"]);
    let text = done(&dir);
    assert_eq!(titles(&text), ["Two", "One"], "{text}");
}

#[test]
fn an_error_of_git_gives_one_line_and_the_hits_stay() {
    let dir = project("Fix it.\nFiles: a.rs\n", &["r-a"]);
    common::put_tool(&dir.join("bin"), "git", BAD_GIT);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [4, 1, 1, 0, 0]);
    assert!(out.stderr.is_empty(), "{}", show(&out));
    let text = recall(&dir);
    let gave = |l: &&str| *l == "git log gave exit 128: a.rs";
    assert_eq!(text.lines().filter(gave).count(), 1, "{text}");
    assert!(!text.contains("NOISE"), "{text}");
    assert!(text.contains("OPENED open r-a"), "{text}");
}

/// The first file is not in the work copy, so git gives an error for it.
#[test]
fn an_error_for_one_file_keeps_the_changes_of_the_next_file() {
    let dir = project("Fix it.\nFiles: ../x.rs, a.rs\n", &[]);
    import(&copy_of(&dir, ID), &[change("One", &["a.rs"])]);
    let text = done(&dir);
    let gave = text.contains("git log gave exit 128: ../x.rs");
    assert!(gave, "{text}");
    assert_eq!(titles(&text), ["One"], "{text}");
}

/// Git looks for a repository in each folder above. The project folder is
/// not the work copy, so its changes are not in the list.
#[test]
fn a_work_copy_with_no_repository_gives_no_change_of_the_project() {
    let dir = project("Fix it.\nFiles: a.rs\n", &[]);
    import(&dir, &[change("One", &["a.rs"])]);
    let text = done(&dir);
    assert!(changes(&text).is_empty(), "{text}");
    assert!(text.contains("git log gave exit 128: a.rs"), "{text}");
}

#[test]
fn a_task_with_no_line_files_gives_no_list_and_no_error() {
    let dir = project("Fix it.\n", &["r-a"]);
    import(&copy_of(&dir, ID), &[change("One", &["a.rs"])]);
    let text = done(&dir);
    assert!(changes(&text).is_empty(), "{text}");
    assert!(!text.contains(HEADING), "{text}");
    assert!(!text.contains("git log gave"), "{text}");
    assert!(text.contains("OPENED open r-a"), "{text}");
}

// ---------------------------------------------------------------------
// The settings of the roles
// ---------------------------------------------------------------------

#[test]
fn the_builder_and_the_learner_can_run_muninn_in_their_sandbox() {
    for role in ["builder", "learner"] {
        let json = claude(role);
        let allow = list(&json["permissions"]["allow"]);
        assert!(allow.iter().any(|a| a == "Bash"), "{role}: {allow:?}");
        for entry in list(&json["permissions"]["deny"]) {
            let blocks = entry == "Bash" || entry.contains("muninn") || covers(&entry);
            assert!(!blocks, "{role}: {entry}");
        }
        for entry in list(&json["sandbox"]["filesystem"]["denyRead"]) {
            assert!(!covers(&entry), "{role}: {entry}");
        }
        let codex = text(&format!("roles/{role}.codex.txt"));
        assert!(codex.contains(r#"extends=":workspace""#), "{role}: {codex}");
        for key in CODEX_KEYS {
            let line = format!(r#""{key}"="deny""#);
            assert!(!codex.contains(&line), "{role}: {line}");
        }
    }
}

#[test]
fn the_planner_has_no_shell_and_can_read_the_file_of_the_step() {
    let json = claude("planner");
    let allow = list(&json["permissions"]["allow"]);
    assert!(allow.iter().any(|a| a == "Read"), "{allow:?}");
    let deny = list(&json["permissions"]["deny"]);
    assert!(deny.iter().any(|d| d == "Bash"), "{deny:?}");
    for entry in &deny {
        let hides = entry.contains(".codeumbrella") || entry.contains("recall");
        assert!(!hides, "{entry}");
    }
    let codex = text("roles/planner.codex.txt");
    assert!(codex.contains(r#"extends=":read-only""#), "{codex}");
    assert!(!codex.contains(r#"{run}"="deny""#), "{codex}");
    assert!(!codex.contains(r#"{project}"="deny""#), "{codex}");
}
