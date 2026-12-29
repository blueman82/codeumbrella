//! Tests of the step `recall` of the default sheet. It runs `muninn`
//! before `plan`, and writes `recall.txt` in the run folder. A simulated
//! `muninn` gives each answer. No AI, no real store.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Run;
use codeumbrella::graph::Kind;
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The run id of each test.
const ID: &str = "run-1795000000-0007";

/// The name of the new step.
const STEP: &str = "recall";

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
/// folder of the call and each word, each in brackets. A call from a
/// folder `work` reads `$CU_DATA/work*.json`, other calls `$CU_DATA/hits*.json`.
/// A call with `--page 2` reads the file `.page2.json`. In an answer,
/// `QQ` becomes the number of the call.
///
/// A search with `FAILS` gives exit 4. A search with `NOJSON` gives
/// text that is not JSON. An open of the ref `r-bad` gives exit 3. An
/// open of a ref with `big` gives 20000 bytes `Y` and then a line `END`.
const MUNINN: &str = r#"d=$(pwd -P)
printf '[%s]' "$d" >> "$CU_DATA/calls.txt"
for a in "$@"; do printf '[%s]' "$a"; done >> "$CU_DATA/calls.txt"
echo >> "$CU_DATA/calls.txt"
n=$(wc -l < "$CU_DATA/calls.txt" | tr -d ' ')
f=hits
case "$d" in */work) f=work ;; esac
case " $* " in *" --page 2 "*) f="$f.page2" ;; esac
case "$1" in
  search)
    case "$*" in
      *FAILS*) echo '{"error": "store_unavailable"}'; exit 4 ;;
      *NOJSON*) echo 'not json'; exit 0 ;;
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
Files: --all-projects, -x.rs, ok.rs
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

/// A knowledge note in the layout of `muninn`, with this text.
fn note(text: &str) -> String {
    let id = r#""form": "note", "id": "K_1", "kind": "rule""#;
    format!(r#"{{{id}, "state": "active", "text": "{text}"}}"#)
}

/// A page of a search in the layout of `muninn`. It is JSON on one
/// line. `hits` and `tools` give the refs of the two lists of hits.
/// `notes` gives the texts of the list `knowledge`.
fn page_with(hits: &[&str], tools: &[&str], notes: &[&str], more: bool) -> String {
    let (h, t) = (items(hits), items(tools));
    let k: Vec<String> = notes.iter().copied().map(note).collect();
    let k = k.join(", ");
    let head = format!("{{\"has_more\": {more}, \"hits\": [{h}], ");
    let mid = format!("\"knowledge\": [{k}], \"notice\": \"n\", ");
    format!("{head}{mid}\"tool_output_hits\": [{t}]}}\n")
}

/// A page of a search with no knowledge note.
fn page(hits: &[&str], tools: &[&str], more: bool) -> String {
    page_with(hits, tools, &[], more)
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

/// A project folder with a run of `task`. The supervisor makes the notebook
/// and the folder `work`, as for a task that the person gives directly.
/// So the run folder has no `task.txt`.
///
/// A simulated `muninn` is in its folder `bin`. Each first page finds
/// the hits `refs`, with no more pages.
fn project(task: &str, refs: &[&str]) -> common::TempDir {
    let dir = common::temp_folder("recall");
    let run = run_folder(&dir);
    Run::start(run, task, &common::default_sheet()).unwrap();
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::put_tool(&bin, "muninn", &format!("#!/bin/sh\n{MUNINN}\n"));
    let first = page(refs, &[], false);
    let empty = page(&[], &[], false);
    for name in ["hits", "work"] {
        answer(&dir, name, &first);
        answer(&dir, &format!("{name}.page2"), &empty);
    }
    dir
}

/// Removes the work copy of the run, so each search runs one time.
fn no_work_copy(dir: &Path) {
    let run = dir.join(".codeumbrella/runs").join(ID);
    fs::remove_dir(run.join("work")).unwrap();
}

/// The full paths of the project folder and of the work copy.
fn folders(dir: &Path) -> (PathBuf, PathBuf) {
    let top = fs::canonicalize(dir).unwrap();
    let work = top.join(".codeumbrella/runs").join(ID).join("work");
    (top, work)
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
    let graph = common::default_sheet();
    let mut last = None;
    for words in &graph.step(STEP).unwrap().run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let out = Command::new(&words[0])
            .args(&words[1..])
            .current_dir(dir)
            .env("PATH", path)
            .env("CU_DATA", dir.join("bin"))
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

/// The text of `recall.txt` in the run folder.
fn recall(dir: &Path) -> String {
    let file = dir.join(".codeumbrella/runs").join(ID).join("recall.txt");
    fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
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
    for one in &searches {
        assert!(pair(one, "--limit", "3"), "{one:?}");
    }
    for r in ["r-a", "r-b"] {
        assert_eq!(count(&calls, "open", r), 1, "{r}: {calls:?}");
    }
    assert_eq!(of(&calls, "open").len(), 2, "{calls:?}");
    for word in ["--all-projects", "--page"] {
        assert!(!uses(&calls, word), "{word}: {calls:?}");
    }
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
fn each_search_runs_from_the_project_folder_and_then_from_the_work_copy() {
    let dir = project("Fix it.\n", &["r-a"]);
    answer(&dir, "work", &page(&["w-a", "r-a"], &[], false));
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let (top, work) = folders(&dir);
    let calls = calls(&dir);
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 2, "{calls:?}");
    assert_eq!(searches[0].dir, top, "{calls:?}");
    assert_eq!(searches[1].dir, work, "{calls:?}");
    let opens = of(&calls, "open");
    assert_eq!(opens.len(), 2, "{calls:?}");
    for (r, want) in [("r-a", &top), ("w-a", &work)] {
        let has = |c: &&&Call| c.words.iter().any(|w| w == r);
        let dirs: Vec<&PathBuf> = opens.iter().filter(has).map(|c| &c.dir).collect();
        assert_eq!(dirs, [want], "{r}: {calls:?}");
    }
}

#[test]
fn with_no_work_copy_the_step_searches_only_from_the_project_folder() {
    let dir = project("Fix it.\n", &["r-a"]);
    no_work_copy(&dir);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let (top, _) = folders(&dir);
    let calls = calls(&dir);
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 1, "{calls:?}");
    assert_eq!(searches[0].dir, top, "{calls:?}");
    assert_eq!(count(&calls, "open", "r-a"), 1, "{calls:?}");
}

#[test]
fn a_first_page_with_no_hits_asks_page_two_and_uses_the_tool_output_hits() {
    let dir = project("Fix it.\n", &[]);
    let first = page(&[], &["t-1", "t-2"], true);
    let second = page(&["p-1", "p-2"], &[], false);
    for name in ["hits", "work"] {
        answer(&dir, name, &first);
        answer(&dir, &format!("{name}.page2"), &second);
    }
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    let searches = of(&calls, "search");
    assert_eq!(searches.len(), 4, "{calls:?}");
    let is_paged = |c: &&&Call| pair(c, "--page", "2");
    let paged: Vec<&&Call> = searches.iter().filter(is_paged).collect();
    assert_eq!(paged.len(), 2, "{calls:?}");
    for one in paged {
        assert!(one.words.iter().any(|w| w == "Fix it."), "{one:?}");
        assert!(pair(one, "--limit", "3"), "{one:?}");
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
    let first = page(&["r-1", "r-2", "r-3"], &["t-1"], true);
    for name in ["hits", "work"] {
        answer(&dir, name, &first);
    }
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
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

#[test]
fn recall_searches_ten_files_of_the_task_at_the_maximum() {
    let names: Vec<String> = (1..=12).map(|n| format!("f{n:02}.rs")).collect();
    let task = format!("Fix it.\nFiles: {}\n", names.join(", "));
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
    answer(&dir, "work", &page(&["w-a"], &[], false));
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

#[test]
fn with_no_muninn_the_step_is_good_and_says_no_muninn_in_one_line() {
    let dir = project(TASK, &["r-a"]);
    let out = run_step(&dir, &without_muninn());
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [0; 5]);
    let said = lines(&out);
    assert!(said[0].contains("no muninn"), "{said:?}");
    assert!(out.stderr.is_empty(), "{}", show(&out));
    let file = recall(&dir);
    assert!(file.contains("muninn"), "{file}");
    let found = calls(&dir);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_search_with_no_ref_gives_0_refs() {
    let dir = project("Fix it.\n", &[]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [2, 0, 0, 0, 0]);
    assert!(of(&calls(&dir), "open").is_empty());
}

#[test]
fn the_task_text_runs_no_command_and_gives_muninn_no_option() {
    let dir = project(BAD_TASK, &["--raw", "r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    for name in ["made-a", "made-b"] {
        assert!(!dir.join(name).exists(), "{name}");
    }
    let calls = calls(&dir);
    let first = "Fix $(touch made-a) and `touch made-b`.";
    assert_eq!(count(&calls, "search", first), 2, "{calls:?}");
    assert_eq!(count(&calls, "search", "ok.rs"), 2, "{calls:?}");
    for word in ["--all-projects", "-x.rs", "--raw"] {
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
    no_work_copy(&dir);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    let opens = of(&calls, "open");
    assert_eq!(opens.len(), 1, "{calls:?}");
    assert!(pair(opens[0], "open", good), "{calls:?}");
    check_line(&out, [1, 1, 1, 0, 0]);
}

#[test]
fn a_first_line_that_starts_with_a_dash_gives_no_search() {
    let dir = project("  --all-projects  \nFiles: ok.rs\n", &["r-a"]);
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    let calls = calls(&dir);
    assert_eq!(of(&calls, "search").len(), 2, "{calls:?}");
    assert_eq!(count(&calls, "search", "ok.rs"), 2, "{calls:?}");
    let mut words = calls.iter().flat_map(|c| &c.words);
    let used = words.any(|w| w.contains("--all-projects"));
    assert!(!used, "{calls:?}");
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
    let dir = project("Fix it.\n", &[]);
    let notes = ["NOTE planner test faults", "NOTE two", "NOTE three"];
    answer(&dir, "hits", &page_with(&[], &[], &notes, false));
    answer(&dir, "work", &page_with(&[], &[], &notes[..1], false));
    let out = run_step(&dir, &with_muninn(&dir));
    assert!(out.status.success(), "{}", show(&out));
    check_line(&out, [2, 0, 0, 0, 3]);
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
    no_work_copy(&dir);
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

#[test]
fn the_file_stops_at_200000_bytes_with_one_line_that_tells_it() {
    let names: Vec<String> = (1..=10).map(|n| format!("f{n:02}.rs")).collect();
    let task = format!("Fix it.\nFiles: {}\n", names.join(", "));
    let dir = project(&task, &["big-QQ-a", "big-QQ-b", "big-QQ-c"]);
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
