//! Tests of `codeumbrella goal`. A worker proposes a list of small tasks,
//! the supervisor sets the sequence, and the person gives the yes. They start
//! the built command with a simulated `claude`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::{Graph, Kind};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{env, fs};

/// The queue folder of a project.
const QUEUE: &str = ".codeumbrella/queue";

/// The folder of the runs of a project.
const RUNS: &str = ".codeumbrella/runs";

/// The sheet of a project.
const SHEET: &str = ".codeumbrella/graph.yaml";

/// The text of the goal.
const TEXT: &str = "Make the tool quick.";

/// The command lines of a goal. Each task gets them with no change.
const LINES: &str = r#"Test command: cargo test && echo "$HOME  `id`" \n '%s'
Full check:make all
Limit check: ./size 10	20
"#;

/// The words of `goal` with no check of the free space.
const GOAL: [&str; 4] = ["--min-free-gb", "0", "goal", TEXT];

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The words of a usual run with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The words that start a key line of a task.
const KEYS: [&str; 6] = [
    "Test command:",
    "Full check:",
    "Limit check:",
    "Needs:",
    "Files:",
    "Purpose:",
];

/// White space that a key line cannot have at its start.
const SPACES: [&str; 2] = [" ", "\t  "];

/// A sheet with a person step first. A run of it waits immediately.
const WAITS: &str = r#"start: look
steps:
  look:
    type: person
    next: done
  done:
    type: command
    run: [["true"]]
"#;

/// The simulated `claude`. For the planner of the tasks, it counts its starts
/// and keeps its prompt and its words. Then it gives the reply with its number,
/// or the usual reply. For the inspector, it gives the file `inspector`.
const CLAUDE: &str = r#"#!/bin/sh
cd "$CU_DATA" || exit 1
cat > prompt
if ! grep -q 'the step "propose_tasks"' prompt; then
  cat inspector
  exit
fi
n=$(($(cat count) + 1))
echo "$n" > count
mv prompt "prompt.$n"
printf '%s\n' "$@" > "args.$n"
if [ -f "reply.$n" ]; then cat "reply.$n"; else cat reply; fi
"#;

/// A simulated `mv`. It gives an error at the move with the number in `stop`.
const MOVE: &str = r#"#!/bin/sh
n=$(($(cat "$CU_DATA/moves") + 1))
echo "$n" > "$CU_DATA/moves"
[ "$n" -ne "$(cat "$CU_DATA/stop")" ] || exit 1
exec /bin/mv "$@"
"#;

/// A `ps` that finds no `process`. The sandbox of a worker blocks the usual one.
const NO_PS: &str = "#!/bin/sh\nexit 1\n";

/// A list in an incorrect sequence, with a comment before the first task.
const LIST: &str = "I read the code.
Task file: use-it.txt

Use the part.
Purpose: a quick tool.
Files: src/use.rs
Needs: make-it.txt

Task file: make-it.txt
Make the part.
Purpose: one part for all.

It has one function.
Files: `src/part.rs`, docs/part.md
";

/// The text of the task `make-it.txt` in the queue.
const MAKE: &str = "Make the part.
Purpose: one part for all.

It has one function.
Files: `src/part.rs`, docs/part.md
";

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Makes a command for `dir`, with the simulated tools first on the `PATH`.
fn command(tool: &str, dir: &Path) -> Command {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", NO_PS);
    let path = env::var("PATH").unwrap_or_default();
    let mut command = Command::new(tool);
    command.current_dir(dir).env("CU_DATA", &bin);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command
}

/// Starts the built command in `dir`.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let mut command = command(env!("CARGO_BIN_EXE_codeumbrella"), dir);
    command.args(args).output().expect("start codeumbrella")
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its standard output.
fn good(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Runs `git` in `dir` with no settings of the computer.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = command.args(args).output().expect("start git");
    assert!(out.status.success(), "git {args:?}: {}", all(&out));
}

/// The output line of `claude` for one result.
fn result(ok: bool, summary: &str) -> String {
    let said = json!({"ok": ok, "summary": summary});
    let mut line = json!({"type": "result", "is_error": false, "result": ""});
    line["structured_output"] = said;
    format!("{line}\n")
}

/// A project after `init`, with the simulated `claude` and one commit.
fn project() -> common::TempDir {
    let dir = common::temp_folder("goal");
    good(&dir, &["init"]);
    let bin = dir.join("bin");
    common::put_tool(&bin, "claude", CLAUDE);
    let look = result(true, "For the person: look at it.");
    fs::write(bin.join("inspector"), look).unwrap();
    git(&dir, &["init", "--quiet", "--initial-branch=master"]);
    let args = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(&dir, &args);
    dir
}

/// Sets the lists that the worker gives, one for each start. The last one is
/// also for each start after that.
fn lists(dir: &Path, texts: &[&str]) {
    let bin = dir.join("bin");
    for n in 1..=9 {
        fs::remove_file(bin.join(format!("reply.{n}"))).ok();
    }
    for (at, text) in texts.iter().enumerate() {
        let name = format!("reply.{}", at + 1);
        fs::write(bin.join(name), result(true, text)).unwrap();
        fs::write(bin.join("reply"), result(true, text)).unwrap();
    }
    fs::write(bin.join("count"), "0\n").unwrap();
}

fn read(path: &Path) -> String {
    let text = fs::read_to_string(path);
    text.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The count of the starts of the worker since the last call of `lists`.
fn starts(dir: &Path) -> String {
    read(&dir.join("bin/count")).trim().to_owned()
}

/// The names in a folder, sorted.
fn names(folder: &Path) -> Vec<String> {
    let found = fs::read_dir(folder);
    let found = found.unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let name = |e: fs::DirEntry| e.file_name().to_string_lossy().into_owned();
    let mut names: Vec<String> = found.map(|e| name(e.unwrap())).collect();
    names.sort();
    names
}

/// The file names in the queue, sorted.
fn queued(dir: &Path) -> Vec<String> {
    names(&dir.join(QUEUE))
}

/// The count of the run folders of the project.
fn run_count(dir: &Path) -> usize {
    fs::read_dir(dir.join(RUNS)).map_or(0, Iterator::count)
}

/// The run folder that the output `text` names.
fn run_of(dir: &Path, text: &str) -> PathBuf {
    let id = text.lines().find_map(|l| l.strip_prefix("Run:"));
    let id = id.unwrap_or_else(|| panic!("no run: {text}"));
    dir.join(RUNS).join(id.trim())
}

/// Starts a run for the goal `text`. Gives the run folder.
fn start_with(dir: &Path, text: &str) -> PathBuf {
    let args = ["--min-free-gb", "0", "goal", text];
    run_of(dir, &good(dir, &args))
}

/// Starts a run for the usual goal. Gives the run folder.
fn start(dir: &Path) -> PathBuf {
    start_with(dir, TEXT)
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = read(&run.join("state.json"));
    serde_json::from_str(&text).expect("a notebook")
}

/// The run has the status `status` at the step `step`. Gives its note.
fn is_at(run: &Path, status: &str, step: &str) -> String {
    let state = state(run);
    assert_eq!(state["status"], status, "{state}");
    assert_eq!(state["at"], step, "{state}");
    state["note"].as_str().expect("a note").to_owned()
}

/// The run waits for the person at the list. Gives its note.
fn waits(run: &Path) -> String {
    is_at(run, "Waiting", "look_at_tasks")
}

/// The run stopped at the step that fills the queue. Gives its note.
fn stopped(run: &Path) -> String {
    is_at(run, "Stopped", "queue_tasks")
}

fn is_done(run: &Path) {
    let state = state(run);
    assert_eq!(state["status"], "Done", "{state}");
}

/// Answers the question about the list.
fn answer(dir: &Path, run: &Path, words: &[&str]) {
    let mut args = vec!["answer", id(run), "look_at_tasks"];
    args.extend(words);
    good(dir, &args);
}

fn resume(dir: &Path, run: &Path) {
    good(dir, &["resume", id(run)]);
}

/// The queue names of `tasks` for a run, in this sequence.
fn queue_names(run: &Path, tasks: &[&str]) -> Vec<String> {
    let id = id(run);
    let name = |(at, task): (usize, &&str)| format!("{id}-{:02}-{task}", at + 1);
    tasks.iter().enumerate().map(name).collect()
}

/// The two queue names of `LIST`.
fn two(run: &Path) -> Vec<String> {
    queue_names(run, &["make-it.txt", "use-it.txt"])
}

/// The text of the task `use-it.txt` in the queue.
fn use_it(run: &Path) -> String {
    let first = &two(run)[0];
    format!("Use the part.\nPurpose: a quick tool.\nFiles: src/use.rs\nNeeds: {first}\n")
}

/// A good task with the name `name`, and `lines` at its end.
fn task(name: &str, lines: &str) -> String {
    let start = "Do the work.\nPurpose: a test.\nFiles: x.rs\n";
    format!("Task file: {name}\n{start}{lines}")
}

/// `count` good tasks.
fn many(count: usize) -> String {
    let one = |n: usize| task(&format!("t{n}.txt"), "");
    let tasks: Vec<String> = (1..=count).map(one).collect();
    tasks.concat()
}

/// The error for the task `name` with white space before the word `key`.
fn indented(name: &str, key: &str) -> String {
    let fault = format!("the task {name} has a space or a tab before `{key}`");
    format!("{fault}. Write no space and no tab before this word, or remove the line")
}

/// The error that the worker got at its start number `n`. The text of the
/// command that gave the error does not count.
fn error_at(dir: &Path, n: usize) -> String {
    let prompt = read(&dir.join(format!("bin/prompt.{n}")));
    let start = "Result of the step before (bad): Error: ";
    let (_, error) = prompt.split_once(start).expect("a bad result");
    let (error, _) = error.split_once("\nThe command `").expect("a command");
    error.to_owned()
}

// ---------------------------------------------------------------------
// The question
// ---------------------------------------------------------------------

#[test]
fn the_list_waits_for_the_person_in_the_sequence_of_the_supervisor() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let note = waits(&run);
    let names_of_run = two(&run);
    let [first, second] = names_of_run.as_slice() else {
        panic!("{names_of_run:?}");
    };
    let (one, two) = (note.find(first), note.find(second));
    assert!(one.is_some() && one < two, "{note}");
    let count = note.find("Tasks: 2\n");
    assert!(count.is_some() && count < one, "{note}");
    let shown = [
        "Make the part.",
        "Purpose: one part for all.",
        "Files: `src/part.rs`, docs/part.md",
        "Use the part.",
        "Purpose: a quick tool.",
        "Files: src/use.rs",
        "no test run",
    ];
    for line in shown {
        assert!(note.contains(line), "no {line}: {note}");
    }
    assert!(note.contains(&format!("Needs: {first}")), "{note}");
    let tasks = run.join("papers/tasks");
    assert_eq!(names(&tasks), names_of_run);
    assert_eq!(read(&tasks.join(first)), MAKE);
    assert_eq!(read(&tasks.join(second)), use_it(&run));
    assert_eq!(state(&run)["task"], TEXT);
    assert_eq!(queued(&dir), Vec::<String>::new(), "a task with no yes");
    assert_eq!(run_count(&dir), 1);
    let prompt = read(&dir.join("bin/prompt.1"));
    assert!(prompt.contains(TEXT), "{prompt}");
}

/// A read of a FIFO does not end, so the page reads only plain files. No other
/// bad file is there, so the command gets to the FIFO.
#[test]
fn the_page_reads_only_plain_files() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let fifo = run.join(format!("papers/tasks/{}-09-pipe.txt", id(&run)));
    let made = Command::new("mkfifo").arg(&fifo).status().unwrap();
    assert!(made.success(), "mkfifo");
    let mut status = command(env!("CARGO_BIN_EXE_codeumbrella"), &dir);
    status.args(["status", id(&run)]);
    status.stdout(Stdio::piped()).stderr(Stdio::piped());
    let out = common::finish(status.spawn().expect("start codeumbrella"));
    assert!(out.status.success(), "{}", all(&out));
    let page = read(&run.join("plan.md"));
    assert!(!page.contains("09-pipe"), "{page}");
}

/// A read error of a task file is a bad write: one line, and no page with a gap.
#[test]
fn a_read_error_of_a_task_file_is_a_bad_write_of_the_page() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let tasks = run.join("papers/tasks");
    let bad = tasks.join(&two(&run)[0]);
    fs::write(&bad, [0xff]).unwrap();
    let text = all(&cu(&dir, &["status", id(&run)]));
    let line = format!("cannot read {}", bad.canonicalize().unwrap().display());
    assert_eq!(text.matches(&line).count(), 1, "{text}");
    assert!(text.contains("cannot write the page"), "{text}");
    assert!(!run.join("plan.md").exists(), "a page with a gap: {text}");
}

/// A goal whose tasks the command cannot list has no old page, and one line
/// tells it.
#[test]
fn an_error_in_the_search_of_the_goal_removes_the_old_page() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let page = run.join("plan.md");
    assert!(page.is_file(), "{}", page.display());
    let tasks = run.join("papers/tasks");
    fs::remove_dir_all(&tasks).unwrap();
    fs::write(&tasks, "").unwrap();
    let text = all(&cu(&dir, &["status", id(&run)]));
    assert!(text.contains("cannot write the page"), "{text}");
    assert!(text.contains("papers/tasks"), "{text}");
    assert!(!page.exists(), "the old page stays: {text}");
}

#[test]
fn a_yes_puts_each_task_into_the_queue_and_starts_no_task() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    let names = two(&run);
    assert_eq!(queued(&dir), names);
    let queue = dir.join(QUEUE);
    assert_eq!(read(&queue.join(&names[0])), MAKE);
    assert_eq!(read(&queue.join(&names[1])), use_it(&run));
    assert!(!run.join("work").exists(), "the copy stays");
    assert_eq!(run_count(&dir), 1, "a task started");
    assert_eq!(starts(&dir), "1");
}

#[test]
fn run_next_starts_the_first_task_and_holds_the_second() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    answer(&dir, &run, &["yes"]);
    fs::write(dir.join(SHEET), WAITS).unwrap();
    let names = two(&run);
    let text = good(&dir, &["queue"]);
    let held = format!("Held: {} is in the queue", names[0]);
    assert_eq!(text.matches("Held:").count(), 1, "{text}");
    assert!(text.contains(&held), "{text}");
    let next = run_of(&dir, &good(&dir, &NEXT));
    assert_eq!(read(&next.join("task.txt")), MAKE);
    assert_eq!(queued(&dir), names[1..]);
}

#[test]
fn a_no_gives_the_text_to_the_worker_and_replaces_the_list() {
    let dir = project();
    let one = task("one.txt", "");
    lists(&dir, &[LIST, &one]);
    let run = start(&dir);
    answer(&dir, &run, &["no", "Make it one task."]);
    let note = waits(&run);
    assert_eq!(starts(&dir), "2");
    let prompt = read(&dir.join("bin/prompt.2"));
    assert!(prompt.contains("Make it one task."), "{prompt}");
    let want = queue_names(&run, &["one.txt"]);
    assert!(note.contains(&want[0]), "{note}");
    assert_eq!(names(&run.join("papers/tasks")), want);
    assert_eq!(queued(&dir), Vec::<String>::new(), "a task after a no");
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    assert_eq!(queued(&dir), want);
}

#[test]
fn a_no_gives_the_worker_new_tries() {
    let dir = project();
    let bad = "No task is necessary.";
    lists(&dir, &[bad, bad, LIST, bad, bad, LIST]);
    let run = start(&dir);
    waits(&run);
    assert_eq!(starts(&dir), "3");
    answer(&dir, &run, &["no", "Try again."]);
    waits(&run);
    assert_eq!(starts(&dir), "6");
}

// ---------------------------------------------------------------------
// The command lines of the goal
// ---------------------------------------------------------------------

#[test]
fn each_task_gets_the_command_lines_of_the_goal() {
    let dir = project();
    lists(&dir, &[LIST]);
    let goal = format!("{TEXT}\nPurpose: speed.\n{LINES}More text.");
    let run = start_with(&dir, &goal);
    let note = waits(&run);
    for line in LINES.lines() {
        assert_eq!(note.matches(line).count(), 1, "{line}: {note}");
    }
    assert!(!note.contains("no test run"), "{note}");
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    let queue = dir.join(QUEUE);
    let names = two(&run);
    assert_eq!(queued(&dir), names);
    let first = read(&queue.join(&names[0]));
    assert_eq!(first, format!("{MAKE}{LINES}"));
    let second = read(&queue.join(&names[1]));
    assert_eq!(second, format!("{}{LINES}", use_it(&run)));
}

/// With such a line and no test command, each task of the goal stops.
#[test]
fn a_limit_of_the_goal_with_no_test_command_stops_before_the_worker() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start_with(&dir, &format!("{TEXT}\nLimit check: true"));
    let note = is_at(&run, "Stopped", "copy_goal");
    for word in ["Limit check:", "Test command:"] {
        assert!(note.contains(word), "no {word}: {note}");
    }
    assert_eq!(starts(&dir), "0");
}

// ---------------------------------------------------------------------
// The sequence
// ---------------------------------------------------------------------

#[test]
fn a_task_comes_after_each_task_that_it_needs() {
    let dir = project();
    let four = [
        task("last.txt", "Needs: right.txt\nNeeds:left.txt\n"),
        task("right.txt", "Needs: base.txt\n"),
        task("left.txt", "Needs:  base.txt\n"),
        task("base.txt", ""),
    ];
    // Two tasks can come next at the same time. The list then decides.
    let late = [
        task("use.txt", "Needs: make.txt\n"),
        task("free.txt", ""),
        task("make.txt", ""),
    ];
    let early = [
        task("a.txt", ""),
        task("b.txt", "Needs: a.txt\n"),
        task("c.txt", ""),
    ];
    let cases: [(String, &[&str]); 3] = [
        (late.concat(), &["free.txt", "make.txt", "use.txt"]),
        (early.concat(), &["a.txt", "b.txt", "c.txt"]),
        (
            four.concat(),
            &["base.txt", "right.txt", "left.txt", "last.txt"],
        ),
    ];
    let mut run = PathBuf::new();
    for (list, want) in &cases {
        lists(&dir, &[list]);
        run = start(&dir);
        waits(&run);
        let want = queue_names(&run, want);
        assert_eq!(names(&run.join("papers/tasks")), want);
    }
    let want = queue_names(&run, cases[2].1);
    let text = read(&run.join("papers/tasks").join(&want[3]));
    let needs = format!("Needs: {}\nNeeds: {}\n", want[1], want[2]);
    assert!(text.ends_with(&needs), "{text}");
}

#[test]
fn a_list_can_have_99_tasks() {
    let dir = project();
    lists(&dir, &[&many(99)]);
    let run = start(&dir);
    let note = waits(&run);
    assert!(note.contains("Tasks: 99\n"), "{note}");
    assert_eq!(starts(&dir), "1");
    let found = names(&run.join("papers/tasks"));
    assert_eq!(found.len(), 99, "{found:?}");
    // The sequence of the names is the sequence of the list.
    let tenth = format!("{}-10-t10.txt", id(&run));
    assert_eq!(found[9], tenth, "{found:?}");
}

#[test]
fn a_task_name_can_have_100_characters() {
    let dir = project();
    let name = format!("{}.txt", "a".repeat(96));
    lists(&dir, &[&task(&name, "")]);
    let run = start(&dir);
    waits(&run);
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    assert_eq!(starts(&dir), "1");
    assert_eq!(queued(&dir), queue_names(&run, &[&name]));
}

#[test]
fn no_text_of_a_task_or_of_the_goal_runs() {
    let dir = project();
    let body = r#"Say $(touch made) and `touch made` and ${HOME}; touch made
A line with %s \n \\ 'a' "b" & * ~, é, a JOINER and a tab	here.
Purpose: $(touch made) `touch made`
Files: `src/a.rs`, $(id).rs
  See Needs: no line of this type
  See Test command: touch made
"#;
    // This character joins two signs. It does not change a direction.
    let body = &body.replace("JOINER", "\u{200d}");
    lists(&dir, &[&format!("Task file: odd.txt\n{body}")]);
    let goal = "$(touch made) `touch made`\nTest command: touch made";
    let run = start_with(&dir, goal);
    waits(&run);
    let copy = run.join("work/made").exists();
    assert!(!copy, "a command ran in the copy");
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    let name = &queue_names(&run, &["odd.txt"])[0];
    let want = format!("{body}Test command: touch made\n");
    assert_eq!(read(&dir.join(QUEUE).join(name)), want);
    assert!(!dir.join("made").exists(), "a command ran");
}

// ---------------------------------------------------------------------
// A list with a fault
// ---------------------------------------------------------------------

/// Each list with a fault, and words that its error must have.
fn faults() -> Vec<(String, Vec<&'static str>)> {
    let no_files = "Task file: a.txt\nDo a.\nPurpose: a.\n";
    let no_text = "Task file: a.txt\nPurpose: a.\nFiles: x.rs\nNeeds: b.txt\n";
    let files = |f: &str| (format!("{no_files}Files:{f}\n"), vec!["a.txt", "Files:"]);
    let line = |l: &str, word| (task("a.txt", l), vec!["a.txt", word]);
    let name = |n: &'static str| (task(n, ""), vec![n]);
    let long = format!("{}.txt", "a".repeat(97));
    let purpose = |p: &str| {
        let text = format!("Task file: a.txt\nDo a.\n{p}Files: x.rs\n");
        (text, vec!["a.txt", "Purpose:"])
    };
    vec![
        ("No task is necessary.".to_owned(), vec!["Task file:"]),
        (many(100), vec!["99"]),
        name("A.txt"),
        name("a b.txt"),
        name("a_b.txt"),
        name("../up.txt"),
        name("make-it"),
        name(".txt"),
        name("-x.txt"),
        (task(&long, ""), vec!["aaaa", "100"]),
        (task("a.txt", "").repeat(2), vec!["a.txt"]),
        (no_files.to_owned(), vec!["a.txt", "Files:"]),
        files("  "),
        files(" a b.rs"),
        files(" a.rs, b.rs (new)"),
        files(" `a.rs`, `b c.rs`"),
        files(" a.rs,, b.rs"),
        line("Files: y.rs\n", "Files:"),
        purpose(""),
        purpose("Purpose:  \n"),
        (format!("{no_text}{}", task("b.txt", "")), vec!["a.txt"]),
        line("Needs: b.txt\n", "b.txt"),
        line("Needs:b.txt\n", "b.txt"),
        line("Needs: a.txt\n", "a.txt"),
        line("Needs:\n", "a.txt"),
        line("Test command: false\n", "Test command:"),
        line("Full check: true\n", "Full check:"),
        line("Limit check:true\n", "Limit check:"),
    ]
}

/// The worker gives two bad lists of `cases` and then a good one. Gives each
/// bad list with its words and its error.
fn errors<T: Clone>(dir: &Path, cases: &[(String, T)]) -> Vec<(String, T, String)> {
    let mut found = Vec::new();
    for pair in cases.chunks(2) {
        let mut texts: Vec<&str> = pair.iter().map(|(t, _)| t.as_str()).collect();
        texts.push(LIST);
        lists(dir, &texts);
        let run = start(dir);
        waits(&run);
        assert_eq!(starts(dir), texts.len().to_string(), "{texts:?}");
        for (at, (text, words)) in pair.iter().enumerate() {
            let error = error_at(dir, at + 2);
            found.push((text.clone(), words.clone(), error));
        }
        assert_eq!(names(&run.join("papers/tasks")), two(&run));
    }
    found
}

#[test]
fn the_worker_gets_the_error_of_each_bad_list() {
    let dir = project();
    for (bad, words, error) in errors(&dir, &faults()) {
        for word in words {
            assert!(error.contains(word), "no {word} for {bad}: {error}");
        }
    }
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// The second task of each list has the bad line, so the error must name it.
#[test]
fn a_key_line_with_a_space_or_a_tab_before_it_is_a_fault() {
    let dir = project();
    let mut cases = Vec::new();
    for key in KEYS {
        for space in SPACES {
            let first = task("add-reader.txt", "");
            let line = format!("{space}{key} add-reader.txt\n");
            let second = task("use-reader.txt", &line);
            let want = indented("use-reader.txt", key);
            cases.push((format!("{first}{second}"), want));
        }
    }
    // These two tasks have no good line of the same type.
    let alone = [
        ("Purpose: a.\n  Files: x.rs\n", "Files:"),
        ("  Purpose: a.\nFiles: x.rs\n", "Purpose:"),
    ];
    for (lines, key) in alone {
        let list = format!("Task file: a.txt\nDo a.\n{lines}");
        cases.push((list, indented("a.txt", key)));
    }
    for (bad, want, error) in errors(&dir, &cases) {
        assert_eq!(error, want, "{bad}");
    }
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// The two steps accept such a line. This test is good before the code.
#[test]
fn a_key_word_after_a_different_word_is_no_fault() {
    let dir = project();
    let line = |key: &&str| format!("  See {key} one\n\t- {key} two\n");
    let lines: Vec<String> = KEYS.iter().map(line).collect();
    let list = task("words.txt", &format!("{}  Needs care\n", lines.concat()));
    lists(&dir, &[&list]);
    let run = start(&dir);
    waits(&run);
    assert_eq!(starts(&dir), "1");
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    let want = queue_names(&run, &["words.txt"]);
    assert_eq!(queued(&dir), want);
    let text = read(&dir.join(QUEUE).join(&want[0]));
    assert_eq!(format!("Task file: words.txt\n{text}"), list);
}

#[test]
fn a_control_or_direction_character_is_a_fault() {
    let dir = project();
    let control = "\u{1b}\r\u{7f}\u{9b}";
    let direction = "\u{61c}\u{200e}\u{200f}\u{2028}\u{202e}\u{2066}\u{2069}";
    let signs = format!("{control}{direction}");
    let case = |c: char| (task("a.txt", &format!("More{c}text.\n")), c);
    let cases: Vec<_> = signs.chars().map(case).collect();
    for (_, sign, error) in errors(&dir, &cases) {
        assert!(error.contains("a.txt"), "{sign:?}: {error:?}");
        assert!(!error.contains(sign), "{sign:?}: {error:?}");
    }
}

#[test]
fn the_error_of_a_circle_names_only_the_tasks_of_the_circle() {
    let dir = project();
    let circle = [
        task("free.txt", ""),
        task("only-waits.txt", "Needs: left.txt\n"),
        task("left.txt", "Needs: right.txt\n"),
        task("right.txt", "Needs: left.txt\n"),
    ];
    let cases = [(circle.concat(), ())];
    let error = &errors(&dir, &cases)[0].2;
    for (name, want) in [
        ("left.txt", true),
        ("right.txt", true),
        ("only-waits.txt", false),
        ("free.txt", false),
    ] {
        assert_eq!(error.contains(name), want, "{name}: {error}");
    }
}

#[test]
fn three_bad_lists_stop_the_run_and_the_log_has_the_fault() {
    let dir = project();
    lists(&dir, &["No task is necessary."]);
    let run = start(&dir);
    let note = is_at(&run, "Stopped", "propose_tasks");
    assert!(note.contains("its maximum of 3 tries"), "{note}");
    assert_eq!(starts(&dir), "3");
    assert_eq!(queued(&dir), Vec::<String>::new());
    let log = read(&run.join("log.jsonl"));
    let parse = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    let mut lines = log.lines().map(parse);
    let last = lines.rfind(|l| l["step"] == "sequence_tasks");
    let last = last.expect("a line of sequence_tasks");
    let fault = last["summary"].as_str().expect("a summary");
    assert!(fault.starts_with("Error: "), "{fault}");
    assert!(fault.contains("Task file:"), "{fault}");
}

#[test]
fn a_goal_that_is_not_clear_stops_the_run() {
    let dir = project();
    lists(&dir, &[LIST]);
    let text = "The goal has two meanings.";
    fs::write(dir.join("bin/reply.1"), result(false, text)).unwrap();
    let run = start(&dir);
    let note = is_at(&run, "Stopped", "propose_tasks");
    assert!(note.contains(text), "{note}");
    assert_eq!(starts(&dir), "1");
    assert_eq!(queued(&dir), Vec::<String>::new());
}

/// The usual `jq` can also end with the code 3, the code of a fault.
#[test]
fn an_error_of_a_tool_is_not_a_fault_of_the_list() {
    let dir = project();
    let bin = dir.join("bin");
    for code in [1, 3] {
        lists(&dir, &[LIST]);
        let broken = format!("#!/bin/sh\necho 'jq is bad' >&2\nexit {code}\n");
        common::put_tool(&bin, "jq", &broken);
        let run = start(&dir);
        is_at(&run, "Stopped", "sequence_tasks");
        assert_eq!(starts(&dir), "1", "{code}: the worker started again");
        fs::remove_file(bin.join("jq")).unwrap();
        resume(&dir, &run);
        waits(&run);
        assert_eq!(starts(&dir), "1", "{code}");
        assert_eq!(names(&run.join("papers/tasks")), two(&run));
    }
}

// ---------------------------------------------------------------------
// The queue
// ---------------------------------------------------------------------

#[test]
fn a_change_of_the_person_during_the_question_goes_into_the_queue() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let tasks = run.join("papers/tasks");
    let names = two(&run);
    let text = "Make a smaller part.\nFiles: src/part.rs\n";
    fs::write(tasks.join(&names[0]), text).unwrap();
    // The person does not want the second task. No task needs it.
    fs::remove_file(tasks.join(&names[1])).unwrap();
    // Tools of the person can add these files.
    fs::write(tasks.join(".DS_Store"), "x").unwrap();
    fs::write(tasks.join(format!("{}~", names[0])), "x").unwrap();
    answer(&dir, &run, &["yes"]);
    is_done(&run);
    assert_eq!(queued(&dir), names[..1]);
    assert_eq!(read(&dir.join(QUEUE).join(&names[0])), text);
}

/// The yes gives a stop with each of `words`, and no task goes into the queue.
fn yes_stops(dir: &Path, run: &Path, words: &[&str]) {
    answer(dir, run, &["yes"]);
    let note = stopped(run);
    for word in words {
        assert!(note.contains(word), "no {word}: {note}");
    }
    assert_eq!(queued(dir), Vec::<String>::new(), "{note}");
}

#[test]
fn a_changed_list_that_is_not_complete_stops_before_the_first_move() {
    let dir = project();
    lists(&dir, &[LIST]);
    // A task needs a file that is not there. A repair by hand is possible.
    let run = start(&dir);
    let tasks = run.join("papers/tasks");
    let names = two(&run);
    fs::remove_file(tasks.join(&names[0])).unwrap();
    yes_stops(&dir, &run, &[&names[1], &names[0]]);
    fs::write(tasks.join(&names[0]), MAKE).unwrap();
    resume(&dir, &run);
    is_done(&run);
    assert_eq!(queued(&dir), names);
    for name in &names {
        fs::remove_file(dir.join(QUEUE).join(name)).unwrap();
    }
    // A task has no line `Files:`.
    let run = start(&dir);
    let last = &two(&run)[1];
    fs::write(run.join("papers/tasks").join(last), "Do it.\n").unwrap();
    yes_stops(&dir, &run, &[last, "Files:"]);
    // No task is there.
    let run = start(&dir);
    for name in two(&run) {
        fs::remove_file(run.join("papers/tasks").join(name)).unwrap();
    }
    yes_stops(&dir, &run, &["papers/tasks"]);
}

/// After each stop, the person writes a different bad line and starts the step
/// again. At the end, the person removes the bad line.
#[test]
fn a_changed_task_with_a_space_before_a_key_word_stops_before_the_first_move() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let tasks = run.join("papers/tasks");
    let names = two(&run);
    let texts = [MAKE.to_owned(), use_it(&run)];
    let mut is_first = true;
    for key in KEYS {
        for (at, space) in SPACES.iter().enumerate() {
            let file = tasks.join(&names[at]);
            let bad = format!("{}{space}{key} x.rs\n", texts[at]);
            fs::write(&file, bad).unwrap();
            if is_first {
                answer(&dir, &run, &["yes"]);
            } else {
                resume(&dir, &run);
            }
            is_first = false;
            let note = stopped(&run);
            let want = indented(&names[at], key);
            assert!(note.contains(&want), "no {want}: {note}");
            assert_eq!(queued(&dir), Vec::<String>::new(), "{note}");
            assert!(!run.join("tasks").exists(), "a move: {note}");
            fs::write(&file, &texts[at]).unwrap();
        }
    }
    resume(&dir, &run);
    is_done(&run);
    assert_eq!(queued(&dir), names);
    for (name, text) in names.iter().zip(texts) {
        assert_eq!(read(&dir.join(QUEUE).join(name)), text);
    }
}

#[test]
fn a_link_in_the_list_stops_the_run() {
    let dir = project();
    lists(&dir, &[LIST]);
    let private = dir.join("private.txt");
    fs::write(&private, MAKE).unwrap();
    for is_hard in [false, true] {
        let run = start(&dir);
        let last = &two(&run)[1];
        let path = run.join("papers/tasks").join(last);
        fs::remove_file(&path).unwrap();
        if is_hard {
            fs::hard_link(&private, &path).unwrap();
        } else {
            symlink(&private, &path).unwrap();
        }
        yes_stops(&dir, &run, &[last]);
    }
    assert_eq!(read(&private), MAKE);
}

#[test]
fn a_queue_that_is_a_link_stops_the_run() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let other = dir.join("other");
    fs::rename(dir.join(QUEUE), &other).unwrap();
    symlink(&other, dir.join(QUEUE)).unwrap();
    yes_stops(&dir, &run, &[QUEUE]);
    assert_eq!(names(&other), Vec::<String>::new());
}

#[test]
fn a_file_with_the_same_name_stays_and_stops_the_run_before_the_first_move() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    let names = two(&run);
    let mine = dir.join(QUEUE).join(&names[1]);
    fs::write(&mine, "mine\n").unwrap();
    answer(&dir, &run, &["yes"]);
    let note = stopped(&run);
    assert!(note.contains(&names[1]), "{note}");
    assert_eq!(read(&mine), "mine\n");
    assert_eq!(queued(&dir), names[1..], "a task moved");
    // A link to a file that is not there is also a file with this name.
    fs::remove_file(&mine).unwrap();
    symlink("nowhere", &mine).unwrap();
    resume(&dir, &run);
    let note = stopped(&run);
    assert!(note.contains(&names[1]), "{note}");
    assert_eq!(queued(&dir), names[1..], "a task moved");
    fs::remove_file(&mine).unwrap();
    resume(&dir, &run);
    is_done(&run);
    assert_eq!(queued(&dir), names);
    assert_eq!(read(&mine), use_it(&run));
}

/// Says yes, but the move number `stop` of the step gives an error. Then the
/// usual `mv` is there again.
fn yes_with_a_stop_at(dir: &Path, run: &Path, stop: u32) {
    let bin = dir.join("bin");
    fs::write(bin.join("moves"), "0\n").unwrap();
    fs::write(bin.join("stop"), format!("{stop}\n")).unwrap();
    let tool = common::put_tool(&bin, "mv", MOVE);
    answer(dir, run, &["yes"]);
    stopped(run);
    fs::remove_file(tool).unwrap();
}

#[test]
fn a_stop_during_the_copy_loses_no_task() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    yes_with_a_stop_at(&dir, &run, 1);
    assert_eq!(queued(&dir), Vec::<String>::new());
    assert!(!run.join("tasks").exists(), "a copy that is not complete");
    // A kill can leave a part of a file, and a file of an earlier list.
    let part = run.join("tasks.part");
    let names = two(&run);
    fs::remove_file(part.join(&names[0])).unwrap();
    fs::write(part.join(&names[1]), "Use").unwrap();
    let gone = format!("{}-03-gone.txt", id(&run));
    fs::write(part.join(gone), MAKE).unwrap();
    resume(&dir, &run);
    is_done(&run);
    assert_eq!(queued(&dir), names);
    assert_eq!(read(&dir.join(QUEUE).join(&names[0])), MAKE);
    assert_eq!(read(&dir.join(QUEUE).join(&names[1])), use_it(&run));
}

#[test]
fn a_stop_between_two_moves_loses_no_task_and_no_task_comes_back() {
    let dir = project();
    lists(&dir, &[LIST]);
    let run = start(&dir);
    yes_with_a_stop_at(&dir, &run, 3);
    let names = two(&run);
    assert_eq!(queued(&dir), names[..1]);
    // The first task leaves the queue, as with `run --next`.
    fs::remove_file(dir.join(QUEUE).join(&names[0])).unwrap();
    resume(&dir, &run);
    is_done(&run);
    assert_eq!(queued(&dir), names[1..]);
    assert_eq!(read(&dir.join(QUEUE).join(&names[1])), use_it(&run));
}

// ---------------------------------------------------------------------
// The command
// ---------------------------------------------------------------------

/// The command gives an error with each of `words` and makes no run folder.
fn refused(dir: &Path, args: &[&str], words: &[&str]) {
    let count = run_count(dir);
    let out = cu(dir, args);
    let text = all(&out);
    assert!(!out.status.success(), "{args:?}: {text}");
    for word in words {
        assert!(text.contains(word), "no {word}: {text}");
    }
    assert_eq!(run_count(dir), count, "{args:?}: {text}");
}

#[test]
fn an_empty_goal_makes_no_run() {
    let dir = project();
    lists(&dir, &[LIST]);
    for goal in ["", " \n\t"] {
        let args = ["--min-free-gb", "0", "goal", goal];
        refused(&dir, &args, &["the goal is empty"]);
    }
    assert_eq!(starts(&dir), "0");
}

#[test]
fn a_goal_obeys_the_limit_of_the_free_space() {
    let dir = project();
    lists(&dir, &[LIST]);
    let args = ["--min-free-gb", "1000000", "goal", TEXT];
    refused(&dir, &args, &["the limit is 1000000 GB"]);
    assert_eq!(starts(&dir), "0");
}

/// Removes the line `goal:` from the sheet of the project, as in a sheet from
/// before this command. Gives the sheet with the line.
fn drop_goal(dir: &Path) -> String {
    let path = dir.join(SHEET);
    let text = read(&path);
    let line = "\ngoal: copy_goal\n";
    assert_eq!(text.matches(line).count(), 1, "the lines goal:");
    fs::write(path, text.replace(line, "\n")).unwrap();
    text
}

#[test]
fn a_sheet_with_no_line_goal_gets_the_repair() {
    let dir = project();
    lists(&dir, &[LIST]);
    drop_goal(&dir);
    let update = "codeumbrella init --update";
    refused(&dir, &GOAL, &[SHEET, "goal:", update]);
    assert_eq!(starts(&dir), "0");
    // A usual run needs no such line.
    fs::write(dir.join(SHEET), WAITS).unwrap();
    let usual = run_of(&dir, &good(&dir, &RUN));
    is_at(&usual, "Waiting", "look");
    good(&dir, &["answer", id(&usual), "look", "yes"]);
    is_done(&usual);
}

#[test]
fn a_goal_uses_the_sheet_of_the_option() {
    let dir = project();
    lists(&dir, &[LIST]);
    let other = ".codeumbrella/other.yaml";
    fs::write(dir.join(other), drop_goal(&dir)).unwrap();
    refused(&dir, &GOAL, &[SHEET]);
    let option = ["--sheet", other];
    let args = [&option[..], &GOAL].concat();
    let run = run_of(&dir, &good(&dir, &args));
    waits(&run);
    let yes = ["answer", id(&run), "look_at_tasks", "yes"];
    good(&dir, &[&option[..], &yes].concat());
    is_done(&run);
    assert_eq!(queued(&dir), two(&run));
}

/// The output goes to a file that is past a size limit. So each print gives an
/// error. The first character goes there before the start, because macOS can
/// accept one write past the limit.
#[test]
fn a_print_error_does_not_stop_the_steps_of_a_goal() {
    let dir = project();
    lists(&dir, &[LIST]);
    let full = dir.join("full.txt");
    fs::write(&full, vec![b'x'; 4 << 20]).unwrap();
    let script = "ulimit -f 2048; trap '' XFSZ; exec 1>>full.txt
printf x 2>/dev/null; exec \"$0\" \"$@\"";
    let mut command = command("sh", &dir);
    command.args(["-c", script, env!("CARGO_BIN_EXE_codeumbrella")]);
    let out = command.args(GOAL).output().expect("start sh");
    let text = all(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("cannot print to the output"), "{text}");
    let runs = names(&dir.join(RUNS));
    assert_eq!(runs.len(), 1, "{runs:?}");
    waits(&dir.join(RUNS).join(&runs[0]));
}

#[test]
fn the_help_of_answer_names_the_question_of_a_goal() {
    let dir = common::temp_folder("goal-help");
    let text = good(&dir, &["answer", "--help"]);
    assert!(text.contains("look_at_tasks"), "{text}");
}

// ---------------------------------------------------------------------
// The default files
// ---------------------------------------------------------------------

#[test]
fn init_writes_the_three_files_of_the_role() {
    let dir = common::temp_folder("goal-init");
    good(&dir, &["init"]);
    let files = [
        "roles/task_planner.md",
        "roles/task_planner.claude.json",
        "roles/task_planner.codex.txt",
    ];
    for file in files {
        let want = read(&root().join(file));
        for folder in [".codeumbrella", ".codeumbrella/defaults"] {
            let found = read(&dir.join(folder).join(file));
            assert_eq!(found, want, "{folder}/{file}");
        }
    }
}

/// The steps that a run can reach from the step `first`.
fn reached(graph: &Graph, first: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut open = vec![first.to_owned()];
    while let Some(name) = open.pop() {
        if found.insert(name.clone()) {
            let step = graph.step(&name).unwrap();
            let after = step.next.iter().chain(&step.on_bad).chain(&step.fan);
            open.extend(after.cloned());
        }
    }
    found
}

/// The default sheet and the steps of its goal.
fn goal_steps() -> (Graph, BTreeSet<String>) {
    let graph = common::default_sheet();
    let first = graph.goal.clone().expect("a line goal");
    let steps = reached(&graph, &first);
    (graph, steps)
}

/// This is a wall: no list goes into the queue with no yes of the person.
#[test]
fn only_the_yes_of_the_person_goes_to_the_queue() {
    let (graph, steps) = goal_steps();
    let want = [
        "copy_goal",
        "look_at_tasks",
        "propose_tasks",
        "queue_tasks",
        "sequence_tasks",
    ];
    assert_eq!(steps.iter().collect::<Vec<_>>(), want);
    let is_apart = reached(&graph, &graph.start).is_disjoint(&steps);
    assert!(is_apart, "a task goes into a goal");
    let target = Some("queue_tasks".to_owned());
    for (name, step) in &graph.steps {
        assert_ne!(step.on_bad, target, "{name}");
        let is_question = name == "look_at_tasks";
        assert_eq!(step.next == target, is_question, "{name}");
    }
    for name in &steps {
        let step = graph.step(name).unwrap();
        let is_question = name == "look_at_tasks";
        assert_eq!(step.kind == Kind::Person, is_question, "{name}");
        assert!(step.skip_if.is_empty(), "{name}");
        let words = step.run.concat().join(" ");
        let has_queue = words.contains(".codeumbrella/queue");
        assert_eq!(has_queue, name == "queue_tasks", "{name}: {words}");
    }
    assert_eq!(graph.step("queue_tasks").unwrap().next, None);
}

#[test]
fn the_worker_of_a_goal_writes_no_paper() {
    let (graph, steps) = goal_steps();
    let step = graph.step("propose_tasks").unwrap();
    assert_eq!(step.role.as_deref(), Some("task_planner"));
    assert_eq!(step.model.as_deref(), Some("opus"));
    assert_eq!(step.effort.as_deref(), Some("medium"));
    assert_eq!(step.max_tries, Some(3));
    assert!(step.writes.is_empty(), "{:?}", step.writes);
    let is_worker = |n: &&String| graph.step(n).unwrap().kind == Kind::Worker;
    assert_eq!(steps.iter().filter(is_worker).count(), 1);
}

/// macOS writes the file `.DS_Store` into a folder. It is no goal of the list.
#[test]
fn a_hidden_file_is_no_goal_of_the_list() {
    let dir = project();
    let goals = dir.join(".codeumbrella/goals");
    fs::create_dir_all(&goals).unwrap();
    fs::write(goals.join(".DS_Store"), "no goal\n").unwrap();
    let out = cu(&dir, &["--min-free-gb", "0", "goal", "--next"]);
    assert!(!out.status.success(), "{}", all(&out));
    let text = all(&out);
    assert!(text.contains("the list of goals is empty"), "{text}");
    assert_eq!(run_count(&dir), 0);
    assert_eq!(names(&goals), [".DS_Store"]);
}
