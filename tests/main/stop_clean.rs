//! Tests of the cleanup of a run that the person stopped. They start the built
//! command on run folders that the tests write. No worker, no network. Each
//! `ps` is simulated, so each test works in a sandbox.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::CHANGED;
use serde_json::{Value, json};
use std::io::Read;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Output, Stdio};
use std::{env, fs};

const ID: &str = "run-1700000000-0001";
const GOAL: &str = "run-1700000000-0002";

/// The file that tells that the person asked for the stop.
const MARK: &str = "stop-asked";

/// The text of that file after the start of the removal.
const REMOVING: &str = "removing\n";

/// The file and the folders with the rules of a run. The file tells that the
/// first folder has all its files, so it must go away first.
const RULES: [&str; 4] = [
    "approved-rules.full",
    "approved-rules",
    "approved-rules.new",
    "approved-rules.old",
];

/// The usual sheet. It has one question.
const SHEET: &str = "start: one\nsteps:\n  one: {type: person}\n";

/// The name of a second sheet, which has the line `auto_start`.
const AUTO: &str = "auto.yaml";

/// The sheet of a goal. Its step `work` does the task runs.
const GOAL_SHEET: &str = r#"conductor: {max_runs: 1, after: one, next: work, again: try}
start: one
goal: one
steps:
  one: {type: person}
  work: {type: runs, next: try}
  try: {type: command, run: [["true"]]}
"#;

/// The files of a run folder that stay.
const RECORD: [&str; 4] = [
    "state.json",
    "events.jsonl",
    "log.jsonl",
    "papers/spec/spec.md",
];

/// An event and its field `why`.
type Event = (&'static str, &'static str);

/// The events of a run that waits at its question.
const ASKED: [Event; 2] = [("started", ""), ("asked", "")];

const PERSON_STOP: Event = ("stopped", "person_stop");
const PROBLEM: Event = ("stopped", "problem");
const KILL: Event = ("stopped", "kill");
const CLOSED: Event = ("closed", "");

/// The start of the line that offers the command `resume`.
const OFFER: &str = "To continue: codeumbrella resume";

/// The line after it.
const RULE: &str = "Resume only after the person says yes. An AI must not give this approval.\n";

/// The line of a run that cannot continue.
const NO_WORK: &str = "This run cannot continue, because a cleanup removed its folders.\n";

/// The line of such a run if one or more of its folders stay.
const PART: &str = "This run cannot continue, because a cleanup of its folders started.\n";

/// A part of each text that tells the person to put a changed paper back.
const BACK: &str = "must put the paper";

/// The start of the note of a goal that stopped at its task runs.
const LEFT: &str = "Step work: tasks are not complete.";

/// The next line for a task that did not come from the queue.
const TEXT_AT: &str = "The text of its task is in the field 'task' of state.json.";

/// The text for a run with no push.
const ALL: &str = "Unpushed: all commits and changes of this run are only in these folders.\n";

/// A simulated `ps`. With the file `ps.kill` next to it, it ends the command
/// that started it with a hard kill.
const PS_KILL: &str = r#"#!/bin/sh
if test -f "$0.kill"; then
    rm "$0.kill"
    kill -9 "$PPID"
fi
echo 'S Mon Jan  1 08:00:00 2024'
"#;

/// A simulated `ps`. Each live command has the name `codeumbrella`. With the
/// file `ps.kill` next to it, a look at a start time ends the command that
/// started this `ps`. The command `stop` does that look directly before it ends
/// the command of a run.
const PS_RUNNER: &str = r#"#!/bin/sh
for last in "$@"; do :; done
kill -0 "${last#-p}" 2> /dev/null || exit 1
case "$*" in
*comm=*) echo 'S codeumbrella' ;;
*)
    if test -f "$0.kill"; then
        rm "$0.kill"
        kill -9 "$PPID"
    fi
    echo 'S Mon Jan  1 08:00:00 2024'
    ;;
esac
"#;

/// A simulated `ps`. At each call, it writes into the file `ps.saw` next to it
/// if the folder `work` is there.
const PS_LOOK: &str = r#"#!/bin/sh
work=.codeumbrella/runs/run-1700000000-0001/work
if test -d "$work"; then echo there >> "$0.saw"; else echo gone >> "$0.saw"; fi
echo 'S Mon Jan  1 08:00:00 2024'
"#;

/// A simulated `ps` that gives an error.
const PS_BAD: &str = "#!/bin/sh
echo 'ps: operation not permitted' >&2
exit 1
";

/// A simulated `kill`. It makes the file `kill.saw` next to it, and then it
/// waits for the file `kill.go`. Its good result tells that the command is
/// live. It ends after about 2 minutes, also with no such file.
const KILL_WAITS: &str = r#"#!/bin/sh
: > "$0.saw"
n=0
while ! test -f "$0.go" && test "$n" -lt 2400; do
    sleep 0.05
    n=$((n + 1))
done
"#;

/// With this count of temp folders, the lines `Removes:` have more bytes than
/// a pipe of the computer holds.
const FOLDERS: usize = 400;

/// The built command. An automatic start after it keeps the pipe of the test
/// open as number 9. So the output is complete only after that start ends.
fn command(dir: &Path, args: &[&str]) -> Command {
    let path = env::var("PATH").expect("PATH");
    let temp = dir.join("tmp");
    fs::create_dir_all(&temp).unwrap();
    let mut command = Command::new("/bin/sh");
    command.args(["-c", r#"exec 9>&1 "$@""#, "sh"]);
    command.arg(env!("CARGO_BIN_EXE_codeumbrella")).args(args);
    command.current_dir(dir).env("TMPDIR", temp);
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env_remove("CLAUDE_CODE_TMPDIR");
    command
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    command(dir, args).output().expect("start codeumbrella")
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// The output of a command that must be good.
#[track_caller]
fn good(dir: &Path, args: &[&str]) -> String {
    let o = cu(dir, args);
    assert!(o.status.success(), "{args:?}: {}", all(&o));
    all(&o)
}

/// The output of a command that must give an error.
#[track_caller]
fn refused(dir: &Path, args: &[&str]) -> String {
    let o = cu(dir, args);
    assert_eq!(o.status.code(), Some(1), "{args:?}: {}", all(&o));
    all(&o)
}

/// A project after `init`, with the two sheets and the simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("stop-clean");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::simulated_muninn(&bin);
    common::simulated_ps(&bin);
    good(&dir, &["init"]);
    fs::write(dir.join(".codeumbrella/graph.yaml"), SHEET).unwrap();
    let auto = format!("auto_start: {{max_runs: 1}}\n{SHEET}");
    fs::write(dir.join(AUTO), auto).unwrap();
    dir
}

/// Writes a file with a length of `bytes`. It uses almost no disk space.
fn large(path: &Path, bytes: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(path).unwrap();
    file.set_len(bytes).unwrap();
}

/// Writes the run `id` with these events. Its two folders have 3,000,000
/// bytes. A run folder from before goes away.
fn record(dir: &Path, id: &str, status: &str, events: &[Event]) -> PathBuf {
    let run = dir.join(".codeumbrella/runs").join(id);
    fs::remove_dir_all(&run).ok();
    fs::create_dir_all(run.join("papers/spec")).unwrap();
    let book = json!({
        "task": "a task", "status": status, "at": "one", "note": "",
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), book.to_string()).unwrap();
    let mut text = String::new();
    for (at, (name, why)) in events.iter().enumerate() {
        let line = json!({
            "seq": at + 1, "time": "2026-01-01T00:00:00Z", "event": name,
            "step": "one", "why": why,
        });
        text.push_str(&line.to_string());
        text.push('\n');
    }
    fs::write(run.join("events.jsonl"), text).unwrap();
    fs::write(run.join("log.jsonl"), "").unwrap();
    fs::write(run.join("papers/spec/spec.md"), "x").unwrap();
    large(&run.join("work/file"), 2_000_000);
    large(&run.join("clean/file"), 1_000_000);
    run
}

/// A run that waits at its question.
fn waiting(dir: &Path) -> PathBuf {
    record(dir, ID, "Waiting", &ASKED)
}

/// A stopped run whose last event is `last`.
fn stopped(dir: &Path, last: Event) -> PathBuf {
    record(dir, ID, "Stopped", &[&ASKED[..], &[last]].concat())
}

/// Makes the run a run of a task from the queue.
fn from_queue(run: &Path) {
    let path = run.join("events.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let start = r#""event":"started""#;
    assert!(text.contains(start), "no start: {text}");
    let named = format!(r#"{start},"queue_file":"01-a.txt""#);
    fs::write(&path, text.replacen(start, &named, 1)).unwrap();
    fs::write(run.join("task.txt"), "a task").unwrap();
}

/// Gives the run a pushed commit, and a PR link in its log.
fn with_pull_request(run: &Path) {
    fs::write(run.join("pushed"), common::PUSHED).unwrap();
    let link = "https://github.com/o/r/pull/7";
    let opened = json!({"step": "open_pr", "ok": true, "summary": link});
    fs::write(run.join("log.jsonl"), format!("{opened}\n")).unwrap();
}

/// Gives the run its rules.
fn with_rules(run: &Path) {
    fs::write(run.join(RULES[0]), "full\n").unwrap();
    for name in &RULES[1..] {
        let folder = run.join(name);
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("AGENTS.md"), "rules").unwrap();
    }
}

/// All four parts of the rules are there, or none of them.
#[track_caller]
fn has_rules(run: &Path, there: bool, said: &str) {
    for name in RULES {
        assert_eq!(run.join(name).exists(), there, "{name}: {said}");
    }
}

fn state(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// Sets the field `key` of the notebook.
fn set(run: &Path, key: &str, value: Value) {
    let mut book = state(run);
    book[key] = value;
    fs::write(run.join("state.json"), book.to_string()).unwrap();
}

/// The bytes of the notebook and of the events.
fn books(run: &Path) -> [Vec<u8>; 2] {
    ["state.json", "events.jsonl"].map(|name| fs::read(run.join(name)).unwrap())
}

/// The name and the field `why` of each event.
fn events(run: &Path) -> Vec<(String, String)> {
    let text = fs::read_to_string(run.join("events.jsonl")).unwrap();
    let field = |l: &Value, key: &str| l[key].as_str().unwrap_or_default().to_owned();
    let pair = |line: &str| {
        let line: Value = serde_json::from_str(line).unwrap();
        (field(&line, "event"), field(&line, "why"))
    };
    text.lines().map(pair).collect()
}

/// The count of the events with this name.
fn count(run: &Path, name: &str) -> usize {
    events(run).iter().filter(|(n, _)| n == name).count()
}

/// The field `why` of the last event.
#[track_caller]
fn last_why(run: &Path) -> String {
    events(run).pop().expect("an event").1
}

/// The events of a run after one stop of the person.
#[track_caller]
fn one_stop(run: &Path, said: &str) {
    let want = [&ASKED[..], &[PERSON_STOP]].concat();
    let owned = |(n, w): &Event| ((*n).to_owned(), (*w).to_owned());
    let want: Vec<(String, String)> = want.iter().map(owned).collect();
    assert_eq!(events(run), want, "{said}");
}

/// The two folders are gone, and the record and no sign of the stop stay.
#[track_caller]
fn gone(run: &Path, said: &str) {
    for name in ["work", "clean", MARK, "lock"] {
        assert!(!run.join(name).exists(), "{name} stays: {said}");
    }
    for name in RECORD {
        assert!(run.join(name).is_file(), "{name} is gone: {said}");
    }
}

/// The two folders are there with their files.
#[track_caller]
fn kept(run: &Path, said: &str) {
    for name in ["work/file", "clean/file"] {
        assert!(run.join(name).is_file(), "{name} is gone: {said}");
    }
}

/// `stop` ended the run and kept its folders for good. So the text offers
/// `resume`, and no subsequent command does a cleanup.
#[track_caller]
fn kept_by_stop(run: &Path, said: &str) {
    assert_eq!(state(run)["status"], "Stopped", "{said}");
    kept(run, said);
    in_sequence(said, &["Status:   Stopped\n", OFFER, RULE]);
    lacks(said, "Removes:");
    lacks(said, "Not cleaned:");
    assert!(!run.join(MARK).exists(), "{MARK} stays: {said}");
}

/// A cleanup removed all folders of the run `id`. `status` offers no `resume`,
/// and `resume` gives an error and changes nothing.
#[track_caller]
fn cannot_continue(dir: &Path, id: &str) {
    let run = dir.join(".codeumbrella/runs").join(id);
    let said = good(dir, &["status", id]);
    in_sequence(&said, &["Status:   Stopped\n", NO_WORK]);
    lacks(&said, "codeumbrella resume");
    let before = books(&run);
    let said = refused(dir, &["resume", id]);
    let cause = "cannot continue, because a cleanup removed its folders.";
    in_sequence(&said, &[id, cause]);
    assert!(books(&run) == before, "resume changed the run: {said}");
    assert!(!run.join("lock").exists(), "the lock stays: {said}");
}

#[track_caller]
fn lacks(said: &str, word: &str) {
    assert!(!said.contains(word), "{word:?} is there: {said}");
}

/// Each of `parts` is in the text, one after the other.
#[track_caller]
fn in_sequence(said: &str, parts: &[&str]) {
    let mut rest = said;
    for part in parts {
        let Some((_, after)) = rest.split_once(*part) else {
            panic!("no {part:?} there: {said}");
        };
        rest = after;
    }
}

/// The first line of the text that starts with `word`.
#[track_caller]
fn line_of<'a>(said: &'a str, word: &str) -> &'a str {
    let found = said.lines().find(|l| l.starts_with(word));
    found.unwrap_or_else(|| panic!("no line {word}: {said}"))
}

/// The note of a goal whose task `name` is not complete because of `cause`.
fn goal_note(name: &str, cause: &str) -> Value {
    Value::String(format!("{LEFT}\n{name}: {cause}"))
}

/// The note of a run that stopped because a paper changed.
fn paper_note() -> Value {
    Value::String(format!("The paper spec is {CHANGED}"))
}

/// The line about the folder `name` of the run.
fn removes(run: &Path, name: &str, size: &str) -> String {
    format!("Removes:  {}, {size}\n", run.join(name).display())
}

/// The two lines of a run that keeps one or more folders after a cleanup.
fn part() -> String {
    format!("{PART}Some folders stay. To remove them: codeumbrella clean {ID}\n")
}

fn set_mode(path: &Path, mode: u32) {
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, mode).unwrap();
}

/// Puts a folder into `work` whose file the computer does not remove.
fn shut(run: &Path) -> PathBuf {
    let path = run.join("work/shut");
    fs::create_dir(&path).unwrap();
    fs::write(path.join("file"), "x").unwrap();
    set_mode(&path, 0o500);
    path
}

/// The number of a command that ended.
fn dead_number() -> String {
    let mut child = Command::new("true").spawn().unwrap();
    child.wait().unwrap();
    child.id().to_string()
}

/// Gives the project this `ps`.
fn set_ps(dir: &Path, script: &str) {
    common::put_tool(&dir.join("bin"), "ps", script);
}

/// Gives the run the record of one worker. A command that ends the workers of
/// the run thus uses `ps`.
fn add_worker(run: &Path) {
    let worker = run.join(format!("worker.{}", dead_number()));
    fs::write(worker, "Tue Jan  2 08:00:00 2024\n").unwrap();
}

/// A run at work with the record of one worker, and this `ps`.
fn with_worker(dir: &Path, script: &str) -> PathBuf {
    set_ps(dir, script);
    let run = record(dir, ID, "Running", &ASKED);
    add_worker(&run);
    run
}

/// A live command. The end of the value ends it.
struct Sleeper(Child);

impl Sleeper {
    fn start() -> Self {
        let sleeper = Command::new("sleep").arg("600").spawn();
        Self(sleeper.unwrap())
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

// ---------------------------------------------------------------------
// The stop of the person
// ---------------------------------------------------------------------

/// This is the full output of a usual `stop`.
#[test]
fn stop_removes_the_folders_after_the_message() {
    let dir = project();
    let run = waiting(&dir);
    let o = cu(&dir, &["stop", ID]);
    let said = all(&o);
    assert!(o.status.success(), "{said}");
    let want: [&str; 10] = [
        &removes(&run, "work", "2 MB"),
        &removes(&run, "clean", "1 MB"),
        ALL,
        "Freed:    3 MB\n",
        &format!("Run:      {ID}\n"),
        "Status:   Stopped\n",
        "Note:     A person stopped the run at the question one.\n",
        NO_WORK,
        &format!("{TEXT_AT}\n"),
        &format!("More:     {}\n", run.join("log.jsonl").display()),
    ];
    assert_eq!(String::from_utf8_lossy(&o.stdout), want.concat());
    gone(&run, &said);
    one_stop(&run, &said);
}

/// `requeue` gives an error for a task that did not come from the queue. So the
/// text names it only for a task from the queue.
#[test]
fn stop_names_the_command_that_starts_the_task_again() {
    let dir = project();
    let run = waiting(&dir);
    from_queue(&run);
    let said = good(&dir, &["stop", ID]);
    let again = format!("To start the task again: codeumbrella requeue {ID}");
    let next = format!("{NO_WORK}{again}\n");
    in_sequence(&said, &[&next, "More:     "]);
    lacks(&said, OFFER);
    let said = refused(&dir, &["resume", ID]);
    in_sequence(&said, &["cannot continue", &again]);
    let said = good(&dir, &["requeue", ID]);
    in_sequence(&said, &["Requeued: 01-a.txt\n"]);
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &[NO_WORK, TEXT_AT]);
    lacks(&said, "codeumbrella requeue");
}

#[test]
fn stop_removes_the_folders_of_a_run_with_a_dead_command() {
    let dir = project();
    let run = record(&dir, ID, "Running", &ASKED);
    fs::write(run.join("lock"), dead_number()).unwrap();
    let said = good(&dir, &["stop", ID]);
    gone(&run, &said);
    one_stop(&run, &said);
}

#[test]
fn stop_removes_the_marked_temp_folder_of_its_run_only() {
    let dir = project();
    waiting(&dir);
    let folders = [ID, GOAL].map(|id| {
        let path = dir.join("tmp").join(format!("scratch.{id}"));
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("codeumbrella-run"), format!("{id}\n")).unwrap();
        path
    });
    let said = good(&dir, &["stop", ID]);
    let line = format!("Removes:  {}, ", folders[0].display());
    in_sequence(&said, &[&line]);
    assert!(!folders[0].exists(), "{said}");
    assert!(folders[1].is_dir(), "{said}");
}

/// A worker can choose the name of a temp folder. Its codes must not change what
/// the terminal shows.
#[test]
fn the_message_hides_the_codes_in_the_name_of_a_folder() {
    let dir = project();
    let run = waiting(&dir);
    let path = dir.join("tmp/scratch.a\u{1b}[2Jb\nc");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("codeumbrella-run"), ID).unwrap();
    // The computer does not remove the file in this folder.
    set_mode(&path, 0o500);
    let stop = cu(&dir, &["stop", ID]);
    set_mode(&path, 0o700);
    let said = all(&stop);
    assert!(stop.status.success(), "{said}");
    let shown = dir.join("tmp/scratch.ab c").display().to_string();
    let line = format!("Removes:  {shown}, ");
    let error = format!("Not cleaned: {ID}: {shown}: ");
    in_sequence(&said, &[&line, &error]);
    lacks(&said, "\u{1b}");
    let said = good(&dir, &["clean", ID]);
    in_sequence(&said, &[&line]);
    lacks(&said, "\u{1b}");
    assert!(!path.exists(), "{said}");
    // `clean` also completes the cleanup of that stop.
    gone(&run, &said);
}

/// The file `pushed` has the last commit that went to the server. With no PR,
/// the run cannot merge, so its folders go away.
#[test]
fn the_message_names_the_commit_that_the_run_pushed() {
    let dir = project();
    let run = waiting(&dir);
    fs::write(run.join("pushed"), common::PUSHED).unwrap();
    let said = good(&dir, &["stop", ID]);
    let commit = common::PUSHED.trim();
    let line = format!("the changes after the commit {commit} are only in these folders.");
    in_sequence(&said, &["Unpushed: ", &line, "Freed:"]);
    lacks(&said, ALL);
    gone(&run, &said);
    // A text that is no commit does not go to the screen.
    let run = waiting(&dir);
    fs::write(run.join("pushed"), "no commit\n").unwrap();
    let said = good(&dir, &["stop", ID]);
    in_sequence(&said, &[ALL, "Freed:"]);
    lacks(&said, "no commit");
}

#[test]
fn the_message_has_no_unpushed_work_with_no_folder_work() {
    let dir = project();
    let run = waiting(&dir);
    fs::remove_dir_all(run.join("work")).unwrap();
    let said = good(&dir, &["stop", ID]);
    in_sequence(&said, &[&removes(&run, "clean", "1 MB")]);
    lacks(&said, "Unpushed:");
    gone(&run, &said);
}

/// The run stopped with a fault before. With `auto_start`, the person can end
/// it with `stop`.
#[test]
fn stop_of_a_run_with_a_fault_removes_its_folders() {
    for why in ["problem", "kill"] {
        let dir = project();
        let run = stopped(&dir, ("stopped", why));
        let said = good(&dir, &["--sheet", AUTO, "stop", ID]);
        gone(&run, &said);
        assert_eq!(last_why(&run), "person_stop", "{said}");
        lacks(&said, OFFER);
    }
}

/// A worker can continue after the fault of its run. `stop` looks at it before
/// it removes a folder. With no good look, all folders stay.
#[test]
fn stop_of_a_run_with_a_fault_ends_its_workers_first() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    add_worker(&run);
    set_ps(&dir, PS_BAD);
    let said = good(&dir, &["--sheet", AUTO, "stop", ID]);
    let error = format!("Not cleaned: {ID}: ");
    in_sequence(&said, &[&error, "Status:   Stopped\n", OFFER]);
    lacks(&said, "Removes:");
    kept(&run, &said);
    assert_eq!(last_why(&run), "person_stop", "{said}");
    assert!(run.join(MARK).is_file(), "no file {MARK}: {said}");

    set_ps(&dir, PS_LOOK);
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
    looked_before_the_removal(&dir, &said);
}

/// The `ps` of `PS_LOOK` got a call, and `work` was there at each call.
#[track_caller]
fn looked_before_the_removal(dir: &Path, said: &str) {
    let saw = fs::read_to_string(dir.join("bin/ps.saw")).unwrap_or_default();
    assert!(saw.starts_with("there\n"), "no look at the worker: {said}");
    lacks(&saw, "gone");
}

/// The rules of the run are a full copy of the project files.
#[test]
fn stop_also_removes_the_rules_of_the_run() {
    let dir = project();
    let run = waiting(&dir);
    with_rules(&run);
    let said = good(&dir, &["stop", ID]);
    in_sequence(&said, &[&removes(&run, RULES[1], "0 MB"), "Freed:"]);
    gone(&run, &said);
    has_rules(&run, false, &said);
    cannot_continue(&dir, ID);
}

// ---------------------------------------------------------------------
// The runs that keep their folders after `stop`
// ---------------------------------------------------------------------

/// `requeue` refuses a run that merged its PR. Only `resume` can do the steps
/// after the merge.
#[test]
fn stop_keeps_the_folders_of_a_run_that_merged() {
    let dir = project();
    let run = waiting(&dir);
    common::merge_record(&run);
    with_rules(&run);
    let said = good(&dir, &["stop", ID]);
    kept_by_stop(&run, &said);
    has_rules(&run, true, &said);
}

/// The PR is open, and the run has no record of a merge. `resume` continues it.
#[test]
fn stop_in_wait_for_merge_keeps_the_folders_and_resume_continues_the_run() {
    let dir = project();
    let sheet = SHEET.replace("one", "wait_for_merge");
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let run = record(&dir, ID, "Running", &ASKED);
    set(&run, "at", json!("wait_for_merge"));
    with_pull_request(&run);
    let said = good(&dir, &["stop", ID]);
    kept_by_stop(&run, &said);
    one_stop(&run, &said);
    kept_by_stop(&run, &good(&dir, &["status", ID]));
    let said = good(&dir, &["resume", ID]);
    in_sequence(&said, &["Status:   Waiting\n"]);
    kept(&run, &said);
}

/// A pushed run at the step that opens its PR. Its log has no PR link.
fn opens_pr(dir: &Path, status: &str, after: &[Event]) -> PathBuf {
    let sheet = SHEET.replace("one", "open_pr");
    fs::write(dir.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    let run = record(dir, ID, status, &[&ASKED[..], after].concat());
    set(&run, "at", json!("open_pr"));
    fs::write(run.join("pushed"), common::PUSHED).unwrap();
    with_rules(&run);
    run
}

/// GitHub can have the PR before the log has its link. `resume` does the step
/// again, and that step finds the PR.
#[test]
fn stop_keeps_the_folders_of_a_run_that_opens_its_pr() {
    let dir = project();
    let run = opens_pr(&dir, "Running", &[]);
    fs::write(run.join("lock"), dead_number()).unwrap();
    let said = good(&dir, &["stop", ID]);
    kept_by_stop(&run, &said);
    has_rules(&run, true, &said);
    one_stop(&run, &said);
    kept_by_stop(&run, &good(&dir, &["status", ID]));
    let said = good(&dir, &["resume", ID]);
    in_sequence(&said, &["Status:   Waiting\n"]);
    kept(&run, &said);
}

/// A kill ended `stop`. The next command completes that stop, and it keeps the
/// folders too.
#[test]
fn a_stop_that_a_kill_ended_keeps_the_folders_of_a_run_that_opens_its_pr() {
    let dir = project();
    let rows: [(&str, &[Event]); 2] = [("Running", &[]), ("Stopped", &[PERSON_STOP])];
    for (status, after) in rows {
        let run = opens_pr(&dir, status, after);
        fs::write(run.join(MARK), "").unwrap();
        let said = good(&dir, &["status", ID]);
        kept_by_stop(&run, &said);
        has_rules(&run, true, &said);
        one_stop(&run, &said);
    }
}

/// GitHub made the PR, and its answer did not come back. So the step gave an
/// error. Then the person ends the hold of that fault.
#[test]
fn stop_after_an_error_of_the_step_that_opens_the_pr_keeps_the_folders() {
    let dir = project();
    let run = opens_pr(&dir, "Stopped", &[PROBLEM]);
    let said = good(&dir, &["--sheet", AUTO, "stop", ID]);
    kept_by_stop(&run, &said);
    assert_eq!(last_why(&run), "person_stop", "{said}");
}

/// With no push, GitHub can have no PR of the run.
#[test]
fn stop_at_the_step_that_opens_the_pr_with_no_push_removes_the_folders() {
    let dir = project();
    let run = opens_pr(&dir, "Running", &[]);
    fs::remove_file(run.join("pushed")).unwrap();
    fs::write(run.join("lock"), dead_number()).unwrap();
    let said = good(&dir, &["stop", ID]);
    gone(&run, &said);
}

/// With no readable log, no command can tell that the run has no PR.
#[test]
fn stop_keeps_the_folders_of_a_pushed_run_whose_log_is_not_readable() {
    let dir = project();
    let run = waiting(&dir);
    fs::write(run.join("pushed"), common::PUSHED).unwrap();
    fs::remove_file(run.join("log.jsonl")).unwrap();
    fs::create_dir(run.join("log.jsonl")).unwrap();
    let said = good(&dir, &["stop", ID]);
    kept_by_stop(&run, &said);
}

#[test]
fn stop_of_a_goal_keeps_its_folders_and_those_of_its_task_runs() {
    let dir = project();
    let goal = record(&dir, GOAL, "Waiting", &ASKED);
    set(&goal, "is_goal", json!(true));
    set(&goal, "goal_tasks", json!({"01-a.txt": 1}));
    let task = waiting(&dir);
    set(&task, "goal", json!(GOAL));
    let said = good(&dir, &["stop", GOAL]);
    for run in [&goal, &task] {
        kept_by_stop(run, &said);
    }
}

#[test]
fn stop_of_a_task_run_looks_at_its_goal() {
    let dir = project();
    for (status, stays) in [("Stopped", true), ("Done", false)] {
        record(&dir, GOAL, status, &ASKED);
        let task = waiting(&dir);
        set(&task, "goal", json!(GOAL));
        let said = good(&dir, &["stop", ID]);
        if stays {
            kept_by_stop(&task, &said);
        } else {
            gone(&task, &said);
        }
    }
}

/// The notebook of the goal has a bad text, or it is not there.
#[test]
fn stop_of_a_task_run_with_an_unreadable_goal_keeps_the_folders() {
    for is_there in [true, false] {
        let dir = project();
        let goal = record(&dir, GOAL, "Done", &ASKED);
        let task = waiting(&dir);
        set(&task, "goal", json!(GOAL));
        let book = goal.join("state.json");
        if is_there {
            fs::write(book, "no notebook").unwrap();
        } else {
            fs::remove_file(book).unwrap();
        }
        let said = good(&dir, &["stop", ID]);
        kept_by_stop(&task, &said);
    }
}

/// The link can go to a folder that is not of the factory. `clean` also keeps
/// these folders.
#[test]
fn stop_keeps_the_folders_behind_a_link() {
    let dir = project();
    let run = waiting(&dir);
    let other = dir.join("other");
    fs::rename(&run, &other).unwrap();
    symlink(&other, &run).unwrap();
    let said = good(&dir, &["stop", ID]);
    kept_by_stop(&run, &said);
    kept(&other, &good(&dir, &["clean"]));
}

/// A command that a worker left can hold the lock of the run folder. It can
/// also use `work`, so the folders stay until that lock is free.
#[test]
fn stop_keeps_the_folders_while_a_command_of_a_worker_holds_the_lock() {
    let dir = project();
    let run = record(&dir, ID, "Running", &ASKED);
    fs::write(run.join("lock"), dead_number()).unwrap();
    let held = fs::File::open(&run).unwrap();
    held.try_lock().expect("lock the run folder");
    let error = format!("Not cleaned: {ID}: ");
    for args in [["stop", ID], ["status", ID]] {
        let said = good(&dir, &args);
        in_sequence(&said, &[&error, "Status:   Stopped\n", OFFER]);
        lacks(&said, "Removes:");
        kept(&run, &said);
        one_stop(&run, &said);
        assert!(run.join(MARK).is_file(), "no file {MARK}: {said}");
    }
    held.unlock().expect("unlock the run folder");
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
}

/// Starts `stop` for a run with many temp folders. The lines `Removes:` do not
/// go into one pipe, and the test reads them late. So `stop` waits before the
/// first removal.
fn stop_that_waits(dir: &Path) -> (Child, ChildStdout) {
    let long = "x".repeat(200);
    for n in 0..FOLDERS {
        let path = dir.join(format!("tmp/scratch.{n}.{long}"));
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("codeumbrella-run"), ID).unwrap();
    }
    let mut stop = command(dir, &["stop", ID]);
    let mut child = stop.stdout(Stdio::piped()).spawn().unwrap();
    let mut pipe = child.stdout.take().expect("the pipe");
    let mut start = [0; 8];
    pipe.read_exact(&mut start).unwrap();
    assert_eq!(&start, b"Removes:");
    (child, pipe)
}

/// A second command comes before the first removal.
#[test]
fn the_cleanup_keeps_each_other_command_away() {
    for status in ["Waiting", "Running"] {
        let dir = project();
        let run = record(&dir, ID, status, &ASKED);
        let (mut child, mut pipe) = stop_that_waits(&dir);
        let said = refused(&dir, &["resume", ID]);
        in_sequence(&said, &["another command works on "]);
        kept(&run, &said);
        let mut said = String::new();
        pipe.read_to_string(&mut said).unwrap();
        assert!(child.wait().unwrap().success(), "{said}");
        gone(&run, &said);
        one_stop(&run, &said);
    }
}

// ---------------------------------------------------------------------
// The other causes of a stop
// ---------------------------------------------------------------------

/// The commands that look at a stopped run keep its folders and offer `resume`.
#[track_caller]
fn stays(dir: &Path, run: &Path) {
    for args in [&["status", ID][..], &["status", "--wait", ID], &["queue"]] {
        let said = good(dir, args);
        kept(run, &said);
        lacks(&said, "Removes:");
    }
    let said = good(dir, &["status", ID]);
    in_sequence(&said, &["Status:   Stopped\n", OFFER, RULE]);
    lacks(&said, NO_WORK);
}

/// A hard kill or a new start of the computer ended the command of the run.
#[test]
fn a_kill_keeps_the_folders() {
    let dir = project();
    let run = record(&dir, ID, "Running", &ASKED);
    fs::write(run.join("lock"), dead_number()).unwrap();
    stays(&dir, &run);
    assert_eq!(last_why(&run), "kill");
}

#[test]
fn an_error_in_a_step_keeps_the_folders() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    stays(&dir, &run);
}

/// The run can continue, because `resume` asks the same question again.
#[test]
fn a_no_of_the_person_keeps_the_folders_and_the_run_can_continue() {
    let dir = project();
    let run = waiting(&dir);
    let said = good(&dir, &["answer", ID, "one", "no"]);
    kept(&run, &said);
    assert_eq!(last_why(&run), "person_no", "{said}");
    stays(&dir, &run);
    let said = good(&dir, &["resume", ID]);
    in_sequence(&said, &["Status:   Waiting\n"]);
    kept(&run, &said);
}

#[test]
fn a_stop_with_no_event_keeps_the_folders() {
    let dir = project();
    let run = record(&dir, ID, "Stopped", &ASKED);
    stays(&dir, &run);
}

#[test]
fn a_stop_with_an_event_that_is_not_readable_keeps_the_folders() {
    let dir = project();
    let run = stopped(&dir, PERSON_STOP);
    fs::write(run.join("events.jsonl"), b"\xff\xfe\n").unwrap();
    stays(&dir, &run);
}

#[test]
fn a_stop_with_a_different_cause_keeps_the_folders() {
    let dir = project();
    let run = stopped(&dir, ("stopped", "new_cause"));
    stays(&dir, &run);
}

/// An earlier version stopped this run. No command removes its folders with no
/// new word of the person.
#[test]
fn a_stop_from_an_earlier_version_keeps_the_folders() {
    let dir = project();
    let run = stopped(&dir, PERSON_STOP);
    stays(&dir, &run);
}

// ---------------------------------------------------------------------
// A stop that did not come to its end
// ---------------------------------------------------------------------

/// The computer stopped during `stop`. Each next command completes that stop.
/// `after` are the events of the stop itself, and `mark` is the text of the
/// file `stop-asked`.
#[track_caller]
fn completes(status: &str, after: &[Event], mark: &str) {
    let dir = project();
    let commands = [
        &["status", ID][..],
        &["status", "--wait", ID],
        &["--sheet", AUTO, "queue"],
        &["--sheet", AUTO, "auto-start"],
        &["stop", ID],
    ];
    for args in commands {
        let events = [&ASKED[..], after].concat();
        let run = record(&dir, ID, status, &events);
        fs::write(run.join(MARK), mark).unwrap();
        let said = good(&dir, args);
        in_sequence(&said, &["Removes:  ", "Unpushed: ", "Freed:    3 MB"]);
        gone(&run, &said);
        one_stop(&run, &said);
        let book = state(&run);
        assert_eq!(book["status"], "Stopped", "{args:?}: {said}");
        let note = book["note"].as_str().unwrap_or_default();
        let told = note.starts_with("A person stopped the run at the ");
        assert_eq!(told, status != "Stopped", "{args:?}: {note}");
        lacks(&good(&dir, &["status", ID]), OFFER);
    }
}

#[test]
fn the_next_command_completes_a_stop_of_a_run_that_waits() {
    completes("Waiting", &[], "");
}

#[test]
fn the_next_command_completes_a_stop_of_a_run_that_is_running() {
    completes("Running", &[], "");
}

#[test]
fn the_next_command_completes_a_stop_with_no_event() {
    completes("Stopped", &[], "");
}

#[test]
fn the_next_command_completes_a_stop_with_no_cleanup() {
    completes("Stopped", &[PERSON_STOP], "");
}

#[test]
fn the_next_command_completes_a_cleanup_that_started() {
    completes("Stopped", &[PERSON_STOP], REMOVING);
}

/// A hard kill ends the actual command `stop` while it looks at the worker of
/// the run. The command of the run ended before.
#[test]
fn a_kill_of_the_command_stop_does_not_change_its_cause() {
    let dir = project();
    let run = with_worker(&dir, PS_KILL);
    fs::write(dir.join("bin/ps.kill"), "").unwrap();
    let ended = cu(&dir, &["stop", ID]);
    assert_eq!(ended.status.signal(), Some(9), "{}", all(&ended));
    kept(&run, &all(&ended));
    assert!(run.join(MARK).is_file(), "no file {MARK}");
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
    one_stop(&run, &said);
}

/// A hard kill ends only `stop`, directly before it ends the command of the
/// run. The run continues and writes no event. Then the computer starts again.
/// The person did not ask for that second end, so the folders stay.
#[test]
fn a_run_that_continued_after_a_kill_of_stop_keeps_its_folders() {
    let dir = project();
    let run = record(&dir, ID, "Running", &ASKED);
    let mut runner = Sleeper::start();
    let lock = run.join("lock");
    fs::write(&lock, runner.0.id().to_string()).unwrap();
    let held = fs::File::open(&lock).unwrap();
    held.try_lock().expect("lock the file");
    set_ps(&dir, PS_RUNNER);
    fs::write(dir.join("bin/ps.kill"), "").unwrap();
    let ended = cu(&dir, &["stop", ID]);
    let said = all(&ended);
    assert_eq!(ended.status.signal(), Some(9), "{said}");
    let is_live = runner.0.try_wait().unwrap().is_none();
    assert!(is_live, "stop ended the command of the run: {said}");
    fs::write(run.join("work/new"), "x").unwrap();

    drop(runner);
    held.unlock().expect("unlock the file");
    stays(&dir, &run);
    assert_eq!(last_why(&run), "kill");
    assert!(run.join("work/new").is_file(), "the new work is gone");
    assert!(!run.join(MARK).exists(), "{MARK} is there");
}

/// A worker of the run can still be there after a kill of `stop`. The next
/// command looks at it before it removes a folder. With no good look, all stays.
#[test]
fn the_next_command_ends_the_workers_before_the_cleanup() {
    let dir = project();
    let run = with_worker(&dir, PS_BAD);
    fs::write(run.join(MARK), "").unwrap();
    let said = all(&cu(&dir, &["status", ID]));
    kept(&run, &said);
    assert!(run.join(MARK).is_file(), "no file {MARK}: {said}");

    set_ps(&dir, PS_LOOK);
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
    one_stop(&run, &said);
    looked_before_the_removal(&dir, &said);
}

/// The stop did not occur, so no subsequent command completes it.
#[test]
fn a_stop_with_an_error_leaves_no_file_and_keeps_the_folders() {
    let dir = project();
    let run = with_worker(&dir, PS_BAD);
    let said = refused(&dir, &["stop", ID]);
    in_sequence(&said, &["cannot inspect processes with ps"]);
    kept(&run, &said);
    assert!(!run.join(MARK).exists(), "{said}");
    assert_eq!(events(&run).len(), ASKED.len(), "{said}");
    fs::remove_file(dir.join("bin/ps")).unwrap();
    common::simulated_ps(&dir.join("bin"));
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &["Status:   Running\n"]);
    kept(&run, &said);
}

/// Puts a folder at the path of the file `stop-asked`. Then no command can
/// write that file.
fn block_mark(run: &Path) {
    fs::remove_file(run.join(MARK)).ok();
    fs::create_dir(run.join(MARK)).unwrap();
}

/// `stop` could not write its file. The run stopped, and it keeps its folders,
/// also at the next command.
#[track_caller]
fn stopped_with_no_file(dir: &Path, run: &Path, said: &str) {
    let path = run.join(MARK);
    let error = format!("Not cleaned: {ID}: cannot write {}: ", path.display());
    in_sequence(said, &[&error, "Status:   Stopped\n", OFFER]);
    kept(run, said);
    one_stop(run, said);
    fs::remove_dir(&path).unwrap();
    stays(dir, run);
}

#[test]
fn an_error_of_the_first_write_of_the_file_keeps_the_folders() {
    let dir = project();
    let run = waiting(&dir);
    block_mark(&run);
    let said = good(&dir, &["stop", ID]);
    stopped_with_no_file(&dir, &run, &said);
}

/// The write directly before the first removal is bad.
#[test]
fn an_error_of_the_last_write_of_the_file_keeps_the_folders() {
    let dir = project();
    let run = waiting(&dir);
    let (mut child, mut pipe) = stop_that_waits(&dir);
    assert!(run.join(MARK).is_file(), "no file {MARK}");
    block_mark(&run);
    let mut said = String::new();
    pipe.read_to_string(&mut said).unwrap();
    assert!(child.wait().unwrap().success(), "{said}");
    stopped_with_no_file(&dir, &run, &said);
}

/// Each command can read the events, but it cannot write into the file. The
/// folders go away only after the event is there.
#[test]
fn an_error_of_the_event_keeps_the_folders_until_a_next_command() {
    let rows: [(&str, &[Event]); 2] = [("Waiting", &[]), ("Stopped", &[PROBLEM])];
    for (status, after) in rows {
        let dir = project();
        let before = [&ASKED[..], after].concat();
        let run = record(&dir, ID, status, &before);
        let file = run.join("events.jsonl");
        set_mode(&file, 0o400);
        let cause = format!("cannot write the event stopped into {}", file.display());
        let error = format!("Not cleaned: {ID}: {cause}: ");
        for args in [&["--sheet", AUTO, "stop", ID][..], &["status", ID]] {
            let said = good(&dir, args);
            in_sequence(&said, &[&error, "Status:   Stopped\n"]);
            kept(&run, &said);
            assert_eq!(events(&run).len(), before.len(), "{said}");
        }
        assert!(run.join(MARK).is_file(), "no file {MARK}");
        set_mode(&file, 0o600);
        let said = good(&dir, &["status", ID]);
        gone(&run, &said);
        assert_eq!(last_why(&run), "person_stop", "{said}");
    }
}

#[test]
fn a_stop_with_a_file_and_events_that_are_not_readable_keeps_the_folders() {
    let dir = project();
    let run = stopped(&dir, PERSON_STOP);
    fs::write(run.join("events.jsonl"), b"\xff\xfe\n").unwrap();
    fs::write(run.join(MARK), "").unwrap();
    let said = all(&cu(&dir, &["status", ID]));
    kept(&run, &said);
    lacks(&said, "Removes:");
}

#[test]
fn a_resume_before_the_cleanup_keeps_the_folders() {
    let rows: [(&str, &[Event]); 3] = [
        ("Waiting", &[]),
        ("Stopped", &[]),
        ("Stopped", &[PERSON_STOP]),
    ];
    for (status, after) in rows {
        let dir = project();
        let events_before = [&ASKED[..], after].concat();
        let run = record(&dir, ID, status, &events_before);
        fs::write(run.join(MARK), "").unwrap();
        let said = good(&dir, &["resume", ID]);
        in_sequence(&said, &["Status:   Waiting\n"]);
        kept(&run, &said);
        assert!(!run.join(MARK).exists(), "{said}");
        let names = events(&run).into_iter().map(|(name, _)| name);
        let names: Vec<String> = names.collect();
        let want = ["started", "asked", "stopped", "resumed", "asked"];
        assert_eq!(names, want, "{said}");
        for args in [&["status", ID][..], &["--sheet", AUTO, "queue"]] {
            kept(&run, &good(&dir, args));
        }
        assert_eq!(state(&run)["status"], "Waiting");
    }
}

/// Starts a command on a run with the file `stop-asked`. A different command
/// holds the lock of the run folder at the repair of that run. The lock is free
/// directly after that, before the command takes the locks of the run.
fn with_overlap(dir: &Path, run: &Path, args: &[&str]) -> String {
    fs::write(run.join("lock.dead"), dead_number()).unwrap();
    let bin = dir.join("bin");
    common::put_tool(&bin, "kill", KILL_WAITS);
    let held = fs::File::open(run).unwrap();
    held.try_lock().expect("lock the run folder");
    let mut next = command(dir, args);
    next.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = next.spawn().unwrap();
    // The command found the lock. Now it looks if the holder is dead.
    let saw = bin.join("kill.saw");
    let ready = || saw.exists();
    common::wait_for(common::SILENCE, "the repair", || 0, ready);
    held.unlock().expect("unlock the run folder");
    fs::write(bin.join("kill.go"), "").unwrap();
    let o = common::finish(child);
    for name in ["kill", "kill.saw", "kill.go"] {
        fs::remove_file(bin.join(name)).unwrap();
    }
    let said = all(&o);
    assert_eq!(o.status.code(), Some(1), "{args:?}: {said}");
    said
}

/// The command did not complete the stop, so it does not continue the run. Its
/// error gives the next step `next`.
#[track_caller]
fn stop_is_open(run: &Path, before: &[Vec<u8>; 2], said: &str, next: &str) {
    in_sequence(said, &[ID, "did not come to its end", next]);
    assert!(books(run) == *before, "the run changed: {said}");
    assert!(run.join(MARK).is_file(), "no file {MARK}: {said}");
    assert!(!run.join("lock").exists(), "the lock stays: {said}");
    kept(run, said);
}

/// If `resume` continues the run and the file `stop-asked` stays, a later
/// command removes the folders of a run that continued.
#[test]
fn a_resume_that_missed_the_repair_does_not_continue_the_run() {
    let rows: [(&str, &[Event]); 2] = [("Waiting", &[]), ("Stopped", &[PERSON_STOP])];
    for (status, after) in rows {
        let dir = project();
        let run = record(&dir, ID, status, &[&ASKED[..], after].concat());
        fs::write(run.join(MARK), "").unwrap();
        let before = books(&run);
        let said = with_overlap(&dir, &run, &["resume", ID]);
        stop_is_open(&run, &before, &said, "Run the same command again.");

        // The same command works with no overlap. Then no command removes the
        // folders of the run.
        let said = good(&dir, &["resume", ID]);
        in_sequence(&said, &["Status:   Waiting\n"]);
        assert!(!run.join(MARK).exists(), "{said}");
        for args in [&["status", ID][..], &["--sheet", AUTO, "queue"]] {
            kept(&run, &good(&dir, args));
        }
        assert_eq!(state(&run)["status"], "Waiting");
    }
}

/// The answer does not go through. The next command completes the stop.
#[test]
fn an_answer_that_missed_the_repair_does_not_continue_the_run() {
    let dir = project();
    let run = waiting(&dir);
    fs::write(run.join(MARK), "").unwrap();
    let before = books(&run);
    let said = with_overlap(&dir, &run, &["answer", ID, "one", "yes"]);
    let next = format!("codeumbrella status {ID}");
    stop_is_open(&run, &before, &said, &next);
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
    one_stop(&run, &said);
}

/// The answer completes the stop, and a folder stays. A second answer changes
/// nothing there, so the error names `clean`.
#[test]
fn an_answer_while_a_folder_stays_names_clean() {
    let dir = project();
    let run = waiting(&dir);
    fs::write(run.join(MARK), "").unwrap();
    let locked = shut(&run);
    let words = ["answer", ID, "one", "yes"];
    let tries = [(); 2].map(|()| cu(&dir, &words));
    set_mode(&locked, 0o700);
    let next = format!("codeumbrella clean {ID}");
    for o in &tries {
        let said = all(o);
        assert_eq!(o.status.code(), Some(1), "{said}");
        in_sequence(&said, &["cannot continue", &next]);
        lacks(&said, "same command");
    }
    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    assert_eq!(count(&run, "stopped"), 1, "{said}");
    cannot_continue(&dir, ID);
}

/// Gives a file a flag of macOS. With `uchg`, no command can remove the file.
/// The flag `nouchg` ends that.
fn set_flag(path: &Path, flag: &str) {
    let mut chflags = Command::new("/usr/bin/chflags");
    let status = chflags.arg(flag).arg(path).status().unwrap();
    assert!(status.success(), "chflags {flag}: {status}");
}

/// If the file stays, a next command removes the folders of a run that
/// continued. So `resume` gives an error and does not continue the run.
#[test]
fn a_resume_that_cannot_remove_the_file_does_not_continue_the_run() {
    let rows: [(&str, &[Event]); 2] = [("Waiting", &[]), ("Stopped", &[PERSON_STOP])];
    for (status, after) in rows {
        let dir = project();
        let before = [&ASKED[..], after].concat();
        let run = record(&dir, ID, status, &before);
        let mark = run.join(MARK);
        fs::write(&mark, "").unwrap();
        set_flag(&mark, "uchg");
        let o = cu(&dir, &["resume", ID]);
        // The guard of the temp folder must be able to remove the file.
        set_flag(&mark, "nouchg");
        let said = all(&o);
        assert_eq!(o.status.code(), Some(1), "{said}");
        let error = format!("cannot remove {}: ", mark.display());
        in_sequence(&said, &[&error]);
        kept(&run, &said);
        one_stop(&run, &said);
        assert_eq!(state(&run)["status"], "Stopped", "{said}");
        // The person can try again after the repair of the cause.
        let said = good(&dir, &["resume", ID]);
        in_sequence(&said, &["Status:   Waiting\n"]);
        kept(&run, &said);
        assert!(!mark.exists(), "{said}");
    }
}

/// Makes the folder `clean` of the goal a git copy with the trial branch. Its
/// `origin` is the same folder, so the goal gets that branch with no network.
fn with_trial_branch(goal: &Path) {
    let clean = goal.join("clean");
    let origin = clean.display().to_string();
    let branch = format!("--initial-branch=codeumbrella/{GOAL}");
    let commands = [
        &["init", "--quiet", branch.as_str()][..],
        &["commit", "--quiet", "--allow-empty", "-m", "first"],
        &["remote", "add", "origin", origin.as_str()],
    ];
    for args in commands {
        let mut git = Command::new("git");
        git.arg("-C").arg(&clean);
        git.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
        git.env("GIT_CONFIG_GLOBAL", "/dev/null");
        git.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let o = git.args(args).output().expect("start git");
        assert!(o.status.success(), "{args:?}: {}", all(&o));
    }
}

/// A goal that stopped at its task runs. Its one task is `01-a.txt`.
fn stopped_goal(dir: &Path) -> PathBuf {
    fs::write(dir.join(".codeumbrella/graph.yaml"), GOAL_SHEET).unwrap();
    let events = [&ASKED[..], &[PROBLEM]].concat();
    let goal = record(dir, GOAL, "Stopped", &events);
    set(&goal, "at", json!("work"));
    set(&goal, "is_goal", json!(true));
    set(&goal, "conducting", json!(true));
    set(&goal, "goal_tasks", json!({"01-a.txt": 1}));
    with_trial_branch(&goal);
    goal
}

/// The run of the task `01-a.txt` of that goal.
fn task_run(dir: &Path, status: &str, events: &[Event]) -> PathBuf {
    let task = record(dir, ID, status, events);
    from_queue(&task);
    set(&task, "goal", json!(GOAL));
    task
}

/// The computer stopped during the stop of a task run. Then the person
/// continues the goal. The goal completes that stop, and it does not start the
/// task run again. The goal is open, so the folders stay.
#[test]
fn the_start_of_a_task_run_of_a_goal_completes_its_stop() {
    for status in ["Running", "Waiting"] {
        let dir = project();
        let goal = stopped_goal(&dir);
        let task = task_run(&dir, status, &ASKED);
        fs::write(task.join(MARK), "").unwrap();
        let said = good(&dir, &["resume", GOAL]);
        lacks(&said, "cannot read the trial branch");
        lacks(&said, "Start: ");
        one_stop(&task, &said);
        kept_by_stop(&task, &said);
        assert_eq!(state(&goal)["at"], "work", "{said}");
    }
}

/// A goal starts a task run again after a kill of its command. But `clean`
/// removed the folders of this task run, so no worker can start in it.
#[test]
fn a_goal_does_not_continue_a_task_run_after_clean() {
    let dir = project();
    stopped_goal(&dir);
    let task = task_run(&dir, "Stopped", &[&ASKED[..], &[KILL]].concat());
    good(&dir, &["clean", ID]);
    let before = books(&task);
    let said = good(&dir, &["resume", GOAL]);
    lacks(&said, "cannot read the trial branch");
    assert!(books(&task) == before, "the task run continued: {said}");
    assert!(!task.join("lock").exists(), "the lock stays: {said}");
}

/// The person stopped this run, so an answer does not continue it. The command
/// completes the stop, and then it gives its error.
#[test]
fn an_answer_before_the_cleanup_completes_the_stop_and_gives_an_error() {
    let dir = project();
    let run = waiting(&dir);
    fs::write(run.join(MARK), "").unwrap();
    let said = refused(&dir, &["answer", ID, "one", "yes"]);
    in_sequence(&said, &["Removes:  ", ALL, "Freed:    3 MB"]);
    gone(&run, &said);
    one_stop(&run, &said);
}

// ---------------------------------------------------------------------
// A cleanup with an error
// ---------------------------------------------------------------------

#[test]
fn an_error_of_the_cleanup_does_not_change_the_result_of_stop() {
    let dir = project();
    let run = waiting(&dir);
    let locked = shut(&run);
    let o = cu(&dir, &["stop", ID]);
    let again = cu(&dir, &["status", ID]);
    let resumed = cu(&dir, &["resume", ID]);
    // The guard of the temp folder must be able to remove the folder.
    set_mode(&locked, 0o700);
    let said = all(&o);
    assert!(o.status.success(), "{said}");
    let error = format!("Not cleaned: {ID}: {}: ", run.join("work").display());
    let next = format!("{}{TEXT_AT}\n", part());
    in_sequence(&said, &["Removes:  ", ALL, &error, "Status:   Stopped\n"]);
    in_sequence(&said, &["Status:   Stopped\n", &next, "More:     "]);
    lacks(&said, OFFER);
    assert!(!run.join("clean").exists(), "{said}");
    one_stop(&run, &said);
    // The next command tries again, and `resume` does not use a part of `work`.
    let said = all(&again);
    assert!(again.status.success(), "{said}");
    in_sequence(&said, &[&error, "Status:   Stopped\n", &next]);
    lacks(&said, OFFER);
    let said = all(&resumed);
    assert_eq!(resumed.status.code(), Some(1), "{said}");
    let next = format!("codeumbrella clean {ID}");
    in_sequence(&said, &["cannot continue", "Some folders stay.", &next]);
    let said = good(&dir, &["status", ID]);
    gone(&run, &said);
    one_stop(&run, &said);
    cannot_continue(&dir, ID);
}

/// `requeue` refuses a run whose cleanup did not come to its end. `status` and
/// that error name `clean`, and `clean` names the folder. Then `requeue` works.
#[test]
fn requeue_names_clean_while_a_folder_stays_after_stop() {
    let dir = project();
    let run = waiting(&dir);
    from_queue(&run);
    let locked = shut(&run);
    let words = [["stop", ID], ["status", ID], ["requeue", ID]];
    let [stop, status, requeue] = words.map(|args| cu(&dir, &args));
    let clean = cu(&dir, &["clean", ID]);
    set_mode(&locked, 0o700);
    let next = format!("After that, to start the task again: codeumbrella requeue {ID}\n");
    let next = format!("{}{next}", part());
    for o in [&stop, &status] {
        assert!(o.status.success(), "{}", all(o));
        in_sequence(&all(o), &[&next, "More:     "]);
    }
    let said = all(&requeue);
    assert_eq!(requeue.status.code(), Some(1), "{said}");
    let next = format!("codeumbrella clean {ID}");
    in_sequence(&said, &[ID, "did not come to its end", &next]);
    lacks(&said, "codeumbrella status");
    let entry = dir.join(".codeumbrella/queue/01-a.txt");
    assert!(!entry.exists(), "the task is in the queue: {said}");
    assert_eq!(count(&run, "requeued"), 0, "{said}");
    let said = all(&clean);
    assert_eq!(clean.status.code(), Some(1), "{said}");
    let error = format!("Not cleaned: {ID}: {}: ", run.join("work").display());
    in_sequence(&said, &[&error]);

    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    let said = good(&dir, &["status", ID]);
    let next = format!("{NO_WORK}To start the task again: codeumbrella requeue {ID}\n");
    in_sequence(&said, &[&next]);
    let said = good(&dir, &["requeue", ID]);
    in_sequence(&said, &["Requeued: 01-a.txt\n"]);
    assert_eq!(fs::read(entry).unwrap(), b"a task");
    // The same stop gives the task back one time only.
    let said = refused(&dir, &["requeue", ID]);
    in_sequence(&said, &["went back to the queue"]);
    assert_eq!(count(&run, "stopped"), 1, "{said}");
    assert_eq!(count(&run, "requeued"), 1, "{said}");
}

/// A run whose folders the command `name` removes.
fn ready_for(dir: &Path, name: &str) -> PathBuf {
    if name == "stop" {
        waiting(dir)
    } else {
        stopped(dir, PROBLEM)
    }
}

/// A temp folder of a worker is also a folder of the cleanup.
#[test]
fn a_temp_folder_that_stays_has_its_correct_next_step() {
    for name in ["clean", "stop"] {
        let dir = project();
        let run = ready_for(&dir, name);
        let path = dir.join("tmp/scratch.one");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("codeumbrella-run"), ID).unwrap();
        // The computer does not remove the file in this folder.
        set_mode(&path, 0o500);
        let words = [[name, ID], ["status", ID], ["resume", ID]];
        let [first, status, resume] = words.map(|args| cu(&dir, &args));
        set_mode(&path, 0o700);
        let said = all(&first);
        let error = format!("Not cleaned: {ID}: {}: ", path.display());
        in_sequence(&said, &[&error]);
        for folder in ["work", "clean"] {
            assert!(!run.join(folder).exists(), "{folder} stays: {said}");
        }
        let said = all(&status);
        in_sequence(&said, &["Status:   Stopped\n", &part()]);
        lacks(&said, NO_WORK);
        let said = all(&resume);
        assert_eq!(resume.status.code(), Some(1), "{said}");
        let next = format!("codeumbrella clean {ID}");
        in_sequence(&said, &["cannot continue", "Some folders stay.", &next]);
        let said = good(&dir, &["clean", ID]);
        gone(&run, &said);
        assert!(!path.exists(), "the temp folder stays: {said}");
        cannot_continue(&dir, ID);
    }
}

/// The run has the event `closed`, and a folder stays. So it cannot continue,
/// and no text tells that all its folders are gone.
#[test]
fn a_folder_that_stays_after_clean_has_its_correct_next_step() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    let locked = shut(&run);
    let clean = cu(&dir, &["clean", ID]);
    let status = cu(&dir, &["status", ID]);
    let resume = cu(&dir, &["resume", ID]);
    set_mode(&locked, 0o700);
    assert_eq!(clean.status.code(), Some(1), "{}", all(&clean));
    let next = format!("{}{TEXT_AT}\n", part());
    in_sequence(&all(&status), &["Status:   Stopped\n", &next]);
    lacks(&all(&status), OFFER);
    let said = all(&resume);
    assert_eq!(resume.status.code(), Some(1), "{said}");
    let next = format!("codeumbrella clean {ID}");
    in_sequence(&said, &["cannot continue", "Some folders stay.", &next]);
    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    assert_eq!(count(&run, "closed"), 1, "{said}");
    cannot_continue(&dir, ID);
}

// ---------------------------------------------------------------------
// The texts for a run with no folders
// ---------------------------------------------------------------------

#[test]
fn resume_after_the_cleanup_gives_an_error_and_changes_nothing() {
    let dir = project();
    let run = waiting(&dir);
    good(&dir, &["stop", ID]);
    let before = fs::read(run.join("state.json")).unwrap();
    let said = refused(&dir, &["resume", ID]);
    let cause = "cannot continue, because a cleanup removed its folders.";
    let error = format!("the run {ID} {cause} {TEXT_AT}");
    in_sequence(&said, &[&error]);
    assert_eq!(fs::read(run.join("state.json")).unwrap(), before);
    gone(&run, &said);
    one_stop(&run, &said);
}

/// The cause of the stop makes no difference. After `clean`, `status` and
/// `resume` give the same answer.
#[test]
fn no_run_continues_after_clean() {
    let dir = project();
    let rows: [&[Event]; 5] = [
        &[PROBLEM],
        &[KILL],
        &[("stopped", "person_no")],
        &[("stopped", "new_cause")],
        &[],
    ];
    for args in [&["clean"][..], &["clean", ID]] {
        for after in rows {
            let run = record(&dir, ID, "Stopped", &[&ASKED[..], after].concat());
            let said = good(&dir, args);
            gone(&run, &said);
            cannot_continue(&dir, ID);
        }
    }
}

/// A changed paper stopped the run. Before `clean`, the person must put that
/// paper back. After `clean`, this does not help, because the run cannot
/// continue.
#[test]
fn a_run_with_a_changed_paper_cannot_continue_after_clean() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    set(&run, "note", paper_note());
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &["Status:   Stopped\n", BACK]);
    lacks(&said, "cannot continue");

    let locked = shut(&run);
    let clean = cu(&dir, &["clean", ID]);
    let status = cu(&dir, &["status", ID]);
    set_mode(&locked, 0o700);
    assert_eq!(clean.status.code(), Some(1), "{}", all(&clean));
    let said = all(&status);
    let next = format!("{}{TEXT_AT}\n", part());
    in_sequence(&said, &["Status:   Stopped\n", &next]);
    lacks(&said, BACK);

    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    cannot_continue(&dir, ID);
    let said = good(&dir, &["status", ID]);
    let next = format!("{NO_WORK}{TEXT_AT}\n");
    in_sequence(&said, &[&next]);
    lacks(&said, BACK);
}

/// An earlier version continued a run after `clean`. Its newest event of the
/// three is `resumed`, so the run can continue.
#[test]
fn a_run_that_continued_after_clean_can_continue() {
    let dir = project();
    for status in ["Waiting", "Stopped"] {
        let after = [PROBLEM, CLOSED, ("resumed", "")];
        let run = record(&dir, ID, status, &[&ASKED[..], &after].concat());
        let said = good(&dir, &["status", ID]);
        lacks(&said, "cannot continue");
        let said = good(&dir, &["resume", ID]);
        in_sequence(&said, &["Status:   Waiting\n"]);
        kept(&run, &said);
    }
}

#[test]
fn status_offers_resume_only_for_a_run_that_can_continue() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    in_sequence(&good(&dir, &["status", ID]), &[OFFER, RULE]);
    good(&dir, &["clean", ID]);
    let said = good(&dir, &["status", ID]);
    let next = format!("{NO_WORK}{TEXT_AT}\n");
    in_sequence(&said, &["Status:   Stopped\n", &next, "More:     "]);
    lacks(&said, OFFER);
    // The step after the merge removed the folders and then had an error.
    common::merge_record(&run);
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &[OFFER, RULE]);
    lacks(&said, NO_WORK);
    // The step that makes the folders had an error. `resume` makes them.
    let run = stopped(&dir, PROBLEM);
    for name in ["work", "clean"] {
        fs::remove_dir_all(run.join(name)).unwrap();
    }
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &[OFFER, RULE]);
    lacks(&said, NO_WORK);
    let said = good(&dir, &["resume", ID]);
    in_sequence(&said, &["Status:   Waiting\n"]);
}

/// `clean` with the id of a stopped goal removes the folders that `stop` kept.
#[test]
fn status_of_a_goal_offers_no_resume_after_clean() {
    let dir = project();
    let goal = record(&dir, GOAL, "Waiting", &ASKED);
    set(&goal, "is_goal", json!(true));
    good(&dir, &["stop", GOAL]);
    // A goal has no folder `work`.
    fs::remove_dir_all(goal.join("work")).unwrap();
    in_sequence(&good(&dir, &["status", GOAL]), &[OFFER, RULE]);
    good(&dir, &["clean", GOAL]);
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &["Status:   Stopped\n", NO_WORK, TEXT_AT]);
    lacks(&said, OFFER);
    cannot_continue(&dir, GOAL);
}

/// A kill ended `clean` of a goal after its event `closed`. The folder `clean`
/// stays, but the goal cannot continue.
#[test]
fn a_closed_goal_with_a_folder_cannot_continue() {
    let dir = project();
    let events = [&ASKED[..], &[PROBLEM, CLOSED]].concat();
    let goal = record(&dir, GOAL, "Stopped", &events);
    set(&goal, "is_goal", json!(true));
    // A goal has no folder `work`.
    fs::remove_dir_all(goal.join("work")).unwrap();
    let said = good(&dir, &["status", GOAL]);
    let next = part().replace(ID, GOAL);
    in_sequence(&said, &["Status:   Stopped\n", &next, TEXT_AT]);
    lacks(&said, OFFER);
    let before = books(&goal);
    let said = refused(&dir, &["resume", GOAL]);
    let next = format!("codeumbrella clean {GOAL}");
    in_sequence(&said, &["cannot continue", "Some folders stay.", &next]);
    assert!(books(&goal) == before, "resume changed the goal: {said}");
    assert!(goal.join("clean").is_dir(), "the folder is gone: {said}");
    let said = good(&dir, &["clean", GOAL]);
    gone(&goal, &said);
    assert_eq!(count(&goal, "closed"), 1, "{said}");
    cannot_continue(&dir, GOAL);
}

/// A task run of the goal waits at its question. After `clean` of the goal, the
/// person can answer that question, but `resume` of the goal gives an error.
#[test]
fn a_goal_after_clean_names_only_the_answer_of_a_waiting_task_run() {
    let dir = project();
    stopped_goal(&dir);
    let task = task_run(&dir, "Waiting", &ASKED);
    set(&task, "goal_cause", json!("one: a cause"));
    let answer = format!("codeumbrella answer {ID} one yes|no");
    let resume = format!("codeumbrella resume {GOAL}");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(line_of(&said, "Waits:"), &[ID, &answer, &resume]);

    good(&dir, &["clean", GOAL]);
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &["Status:   Stopped\n", NO_WORK]);
    in_sequence(line_of(&said, "Waits:"), &[ID, "a cause", &answer]);
    lacks(&said, &resume);
}

/// The lines about the tasks, the note of the goal and the page `plan.md` also
/// name `resume` of the goal. After `clean`, that command gives an error.
#[test]
fn the_tasks_and_the_page_of_a_goal_offer_no_resume_after_clean() {
    let dir = project();
    let name = format!("{GOAL}-01-a.txt");
    let events = [&ASKED[..], &[PROBLEM]].concat();
    let goal = record(&dir, GOAL, "Stopped", &events);
    let offer = format!("codeumbrella resume {GOAL}");
    let cause = format!("its command got a kill. To start the task again, run `{offer}`");
    set(&goal, "note", goal_note(&name, &cause));
    set(&goal, "is_goal", json!(true));
    set(&goal, "conducting", json!(true));
    set(&goal, "goal_tasks", json!({name.as_str(): 1}));
    set(&goal, "goal_killed", json!([name]));
    set(&goal, "goal_failed", json!({name.as_str(): cause}));
    let yes = json!({"ok": true, "summary": ""});
    set(&goal, "results", json!({"look_at_tasks": yes}));
    let queue = dir.join(".codeumbrella/queue");
    for folder in [goal.join("papers/tasks"), queue] {
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(&name), "Do a\n").unwrap();
    }
    let page = goal.join("plan.md");
    let waits = format!("Waits:    {name}  its command got a kill");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &[&waits, &offer, OFFER]);
    in_sequence(line_of(&said, "Note:"), &[LEFT, &name, &offer]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["the goal stopped.", &offer, LEFT, &offer]);

    good(&dir, &["clean", GOAL]);
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &[&waits, NO_WORK]);
    in_sequence(line_of(&said, "Note:"), &[LEFT, &name, "got a kill"]);
    lacks(&said, &offer);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["cannot continue"]);
    in_sequence(&text, &[LEFT, &name, "got a kill"]);
    lacks(&text, &offer);
}

/// A stopped goal with the page `plan.md`, and the name of its one task. The
/// run of that task stopped with the event `last`.
fn goal_with_page(dir: &Path, last: Event) -> (PathBuf, String) {
    let name = format!("{GOAL}-01-a.txt");
    let goal = stopped_goal(dir);
    set(&goal, "goal_tasks", json!({name.as_str(): 1}));
    let yes = json!({"ok": true, "summary": ""});
    set(&goal, "results", json!({"look_at_tasks": yes}));
    fs::create_dir(goal.join("papers/tasks")).unwrap();
    fs::write(goal.join("papers/tasks").join(&name), "Do a\n").unwrap();
    let task = task_run(dir, "Stopped", &[&ASKED[..], &[last]].concat());
    let path = task.join("events.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replacen("01-a.txt", &name, 1)).unwrap();
    (goal, name)
}

/// Writes into the goal that a kill ended the commands of these tasks. Gives the
/// sentence about the next step, which each of these causes has at its end.
fn with_kill(goal: &Path, names: &[&str]) -> String {
    let resume = format!("codeumbrella resume {GOAL}");
    let kill = format!("To start the task again, run `{resume}`");
    let cause = format!("its command got a kill. {kill}");
    let line = |name: &&str| format!("{name}: {cause}");
    let lines: Vec<String> = names.iter().map(line).collect();
    let note = format!("{LEFT}\n{}", lines.join("\n"));
    let mut failed = json!({});
    for name in names {
        failed[*name] = json!(cause);
    }
    set(goal, "note", json!(note));
    set(goal, "goal_killed", json!(names));
    set(goal, "goal_failed", failed);
    kill
}

/// A kill ended the task run, and then `clean` removed its folders. The goal
/// does not start that run again, so `resume` of the goal alone does not help.
#[test]
fn a_goal_names_requeue_for_a_killed_task_run_after_clean() {
    let dir = project();
    let (goal, name) = goal_with_page(&dir, KILL);
    let resume = format!("codeumbrella resume {GOAL}");
    let kill = with_kill(&goal, &[&name]);
    let page = goal.join("plan.md");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(line_of(&said, "Waits:"), &[&name, &kill]);
    in_sequence(line_of(&said, "Note:"), &[LEFT, &name, &kill]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["task 1 stopped.", &kill, LEFT, &kill]);

    good(&dir, &["clean", ID]);
    let again = format!("codeumbrella requeue {ID}");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(line_of(&said, "Waits:"), &[&name, &again, &resume]);
    in_sequence(line_of(&said, "Note:"), &[LEFT, &name, "got a kill"]);
    lacks(&said, &kill);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["task 1 stopped.", &again]);
    in_sequence(&text, &[LEFT, &name, "got a kill"]);
    lacks(&text, &kill);
}

/// A kill ended the commands of two tasks, and the file of the second task is in
/// the queue. After `clean` of the first run, `resume` of the goal helps only the
/// second task. So the note keeps the sentence for that task only.
#[test]
fn the_note_of_a_goal_keeps_the_sentence_of_a_different_task() {
    let dir = project();
    let (goal, first) = goal_with_page(&dir, KILL);
    let second = format!("{GOAL}-02-b.txt");
    let queue = dir.join(".codeumbrella/queue");
    for folder in [goal.join("papers/tasks"), queue] {
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(&second), "Do b\n").unwrap();
    }
    let tasks = json!({first.as_str(): 1, second.as_str(): 1});
    set(&goal, "goal_tasks", tasks);
    let kill = with_kill(&goal, &[&first, &second]);
    let said = good(&dir, &["status", GOAL]);
    let note = line_of(&said, "Note:");
    assert_eq!(note.matches(&kill).count(), 2, "{said}");

    good(&dir, &["clean", ID]);
    let said = good(&dir, &["status", GOAL]);
    let note = line_of(&said, "Note:");
    in_sequence(note, &[LEFT, &first, "got a kill", &second, &kill]);
    assert_eq!(note.matches(&kill).count(), 1, "{said}");
    let page = goal.join("plan.md");
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &[LEFT, &first, "got a kill", &second, &kill]);
    let (_, note) = text.rsplit_once(LEFT).expect("the note");
    assert_eq!(note.matches(&kill).count(), 1, "{text}");
}

/// The task run stopped with an error, and the goal can continue. After `clean`
/// of the task run, `status` and the page tell how to start the task again. The
/// page must not name `resume` of that task run.
#[test]
fn a_goal_names_requeue_for_a_task_run_with_an_error_after_clean() {
    let dir = project();
    let (goal, name) = goal_with_page(&dir, PROBLEM);
    let task = goal.with_file_name(ID);
    set(&task, "note", json!("one: the disk is full"));
    let page = goal.join("plan.md");
    let offer = format!("codeumbrella resume {ID}");
    good(&dir, &["status", GOAL]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["task 1 stopped.", &offer]);

    good(&dir, &["clean", ID]);
    let again = format!("codeumbrella requeue {ID}");
    let resume = format!("codeumbrella resume {GOAL}");
    let said = good(&dir, &["status", GOAL]);
    let waits = line_of(&said, "Waits:");
    in_sequence(waits, &[&name, "the disk is full", &again, &resume]);
    lacks(&said, &offer);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["task 1 stopped.", &again]);
    lacks(&text, &offer);
}

/// After `clean` of the task run, the line about the task also names `resume` of
/// the goal. After `clean` of the goal, that command gives an error.
#[test]
fn a_goal_offers_no_resume_after_clean_of_its_task_run_and_itself() {
    for last in [PROBLEM, KILL] {
        let dir = project();
        let (goal, name) = goal_with_page(&dir, last);
        if last == KILL {
            with_kill(&goal, &[&name]);
        }
        let again = format!("codeumbrella requeue {ID}");
        let resume = format!("codeumbrella resume {GOAL}");
        good(&dir, &["clean", ID]);
        let said = good(&dir, &["status", GOAL]);
        in_sequence(line_of(&said, "Waits:"), &[&name, &again, &resume]);

        good(&dir, &["clean", GOAL]);
        let said = good(&dir, &["status", GOAL]);
        in_sequence(&said, &["Status:   Stopped\n", NO_WORK]);
        in_sequence(line_of(&said, "Waits:"), &[&name, &again]);
        lacks(&said, &resume);
        let page = goal.join("plan.md");
        let text = fs::read_to_string(&page).expect("read the page");
        in_sequence(&text, &["cannot continue"]);
        in_sequence(&text, &[&again]);
        lacks(&text, &resume);
    }
}

/// A changed paper stopped the task run. After `clean` of that run, the page does
/// not tell the person to put the paper back.
#[test]
fn the_page_names_requeue_for_a_task_run_with_a_changed_paper_after_clean() {
    let dir = project();
    let (goal, _) = goal_with_page(&dir, PROBLEM);
    set(&goal.with_file_name(ID), "note", paper_note());
    let page = goal.join("plan.md");
    good(&dir, &["status", GOAL]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["task 1 stopped.", BACK]);

    good(&dir, &["clean", ID]);
    good(&dir, &["status", GOAL]);
    let text = fs::read_to_string(&page).expect("read the page");
    let again = format!("codeumbrella requeue {ID}");
    in_sequence(&text, &["task 1 stopped.", &again]);
    lacks(&text, BACK);
}

/// A changed paper stopped the goal. Then the part of a task also tells the
/// person to put that paper back. After `clean` of the goal, no text tells this.
#[test]
fn a_goal_with_a_changed_paper_cannot_continue_after_clean() {
    let dir = project();
    let (goal, name) = goal_with_page(&dir, PROBLEM);
    set(&goal, "note", paper_note());
    let failed = json!({name.as_str(): "the disk is full"});
    set(&goal, "goal_failed", failed);
    let page = goal.join("plan.md");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &["Status:   Stopped\n", BACK]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["the goal stopped.", BACK, "Next: ", BACK]);

    good(&dir, &["clean", GOAL]);
    let resume = format!("codeumbrella resume {GOAL}");
    let said = good(&dir, &["status", GOAL]);
    in_sequence(&said, &["Status:   Stopped\n", NO_WORK]);
    let text = fs::read_to_string(&page).expect("read the page");
    in_sequence(&text, &["cannot continue"]);
    for shown in [&said, &text] {
        lacks(shown, BACK);
        lacks(shown, &resume);
    }
    let said = refused(&dir, &["resume", GOAL]);
    in_sequence(&said, &[GOAL, "cannot continue"]);
}

/// The run has a PR and no record of a merge. `requeue` needs the word of the
/// person about that PR, and after `clean` no text names `resume`.
#[test]
fn a_run_with_a_pr_has_its_correct_next_step_after_clean() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    from_queue(&run);
    with_pull_request(&run);
    let resume = format!("codeumbrella resume {ID}");
    let again = format!("codeumbrella requeue {ID} --not-merged");
    let said = refused(&dir, &["requeue", ID]);
    in_sequence(&said, &["has a PR", &resume, &again]);

    good(&dir, &["clean", ID]);
    let said = good(&dir, &["status", ID]);
    let next = "PR on GitHub. If it merged, its task is complete.";
    in_sequence(&said, &[NO_WORK, next, &again]);
    lacks(&said, &resume);
    let said = refused(&dir, &["requeue", ID]);
    in_sequence(&said, &["has a PR", "its task is complete", &again]);
    lacks(&said, &resume);
    let said = good(&dir, &["requeue", ID, "--not-merged"]);
    in_sequence(&said, &["Requeued: 01-a.txt\n"]);
    let said = good(&dir, &["status", ID]);
    in_sequence(&said, &[NO_WORK, TEXT_AT]);
    lacks(&said, "codeumbrella requeue");
}

/// A run has a known PR only with the file `pushed` and a PR link in its log.
/// With only one of the two, `requeue` needs no word about a PR.
#[test]
fn a_run_with_no_known_pr_gets_the_usual_requeue_after_clean() {
    for is_pushed in [true, false] {
        let dir = project();
        let run = stopped(&dir, PROBLEM);
        from_queue(&run);
        with_pull_request(&run);
        if is_pushed {
            fs::write(run.join("log.jsonl"), "").unwrap();
        } else {
            fs::remove_file(run.join("pushed")).unwrap();
        }
        good(&dir, &["clean", ID]);
        let said = good(&dir, &["status", ID]);
        let next = format!("{NO_WORK}To start the task again: codeumbrella requeue {ID}\n");
        in_sequence(&said, &[&next, "More:     "]);
        lacks(&said, "PR on GitHub");
        let said = good(&dir, &["requeue", ID]);
        in_sequence(&said, &["Requeued: 01-a.txt\n"]);
    }
}

// ---------------------------------------------------------------------
// The command `clean`
// ---------------------------------------------------------------------

/// `clean` tells which run it cleans and why that run stopped, before it
/// removes the folders.
#[test]
fn clean_names_each_stopped_run_with_its_cause_before_it_removes() {
    let dir = project();
    let rows: [(&[Event], &str); 4] = [
        (&[("stopped", "kill")], "kill"),
        (&[PROBLEM], "problem"),
        (&[("stopped", "person_no")], "person_no"),
        (&[], "no known cause"),
    ];
    for args in [&["clean"][..], &["clean", ID]] {
        for (after, cause) in rows {
            let events = [&ASKED[..], after].concat();
            let run = record(&dir, ID, "Stopped", &events);
            let said = good(&dir, args);
            let first = format!("Stopped:  {ID} ({cause})\n");
            let work = removes(&run, "work", "2 MB");
            in_sequence(&said, &[&first, &work, ALL, "Freed:    3 MB\n"]);
            let last = said.lines().next_back();
            assert_eq!(last, Some("Freed:    3 MB"), "{said}");
            gone(&run, &said);
            // With no folders, there is nothing to name.
            let said = good(&dir, args);
            lacks(&said, "Stopped:");
        }
    }
}

#[test]
fn clean_names_the_run_before_an_error() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    let locked = shut(&run);
    let o = cu(&dir, &["clean"]);
    set_mode(&locked, 0o700);
    let said = all(&o);
    assert!(!o.status.success(), "{said}");
    in_sequence(&said, &["Stopped:  ", "Removes:  ", "Not cleaned: "]);
}

/// A usual complete run has the file `merged`. It has no next worker, so its
/// rules go away too.
#[test]
fn clean_does_not_name_a_complete_run() {
    let dir = project();
    for is_merged in [true, false] {
        let run = record(&dir, ID, "Done", &[("started", ""), ("done", "")]);
        with_rules(&run);
        if is_merged {
            common::merge_record(&run);
        }
        let said = good(&dir, &["clean"]);
        lacks(&said, ID);
        gone(&run, &said);
        has_rules(&run, false, &said);
    }
}

/// The file `approved-rules.full` goes away first. So no folder with only a
/// part of the rules looks complete.
#[test]
fn clean_removes_the_rules_of_a_stopped_run() {
    let dir = project();
    for args in [&["clean"][..], &["clean", ID]] {
        let run = stopped(&dir, PROBLEM);
        with_rules(&run);
        let said = good(&dir, args);
        let rows = RULES.map(|name| removes(&run, name, "0 MB"));
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        in_sequence(&said, &rows);
        gone(&run, &said);
        has_rules(&run, false, &said);
        cannot_continue(&dir, ID);
    }
}

/// The rules are a full copy of the project files, so their size counts.
#[test]
fn the_freed_space_has_the_size_of_the_rules() {
    let dir = project();
    for name in ["clean", "stop"] {
        let run = ready_for(&dir, name);
        with_rules(&run);
        large(&run.join(RULES[0]), 1_000_000);
        large(&run.join(RULES[1]).join("big"), 4_000_000);
        large(&run.join(RULES[3]).join("big"), 5_000_000);
        let said = good(&dir, &[name, ID]);
        let sizes = [(0, "1 MB"), (1, "4 MB"), (3, "5 MB")];
        let rows = sizes.map(|(n, size)| removes(&run, RULES[n], size));
        in_sequence(&said, &[&rows[0], &rows[1], &rows[2]]);
        // The folders `work` and `clean` have 3 MB.
        in_sequence(&said, &[&rows[2], "Freed:    13 MB\n"]);
        has_rules(&run, false, &said);
    }
}

/// An earlier version continued the run after `clean`. No command could write
/// the event of its next stop, so the newest event is `resumed`.
#[test]
fn clean_closes_a_run_that_continued_after_its_close() {
    let dir = project();
    let after = [PROBLEM, CLOSED, ("resumed", "")];
    let run = record(&dir, ID, "Stopped", &[&ASKED[..], &after].concat());
    with_rules(&run);
    let said = good(&dir, &["clean", ID]);
    assert_eq!(count(&run, "closed"), 2, "{said}");
    gone(&run, &said);
    has_rules(&run, false, &said);
    cannot_continue(&dir, ID);
}

#[test]
fn clean_keeps_the_rules_if_their_first_file_stays() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    with_rules(&run);
    let full = run.join(RULES[0]);
    set_flag(&full, "uchg");
    let clean = cu(&dir, &["clean", ID]);
    let status = cu(&dir, &["status", ID]);
    // The guard of the temp folder must be able to remove the file.
    set_flag(&full, "nouchg");
    let said = all(&clean);
    assert_eq!(clean.status.code(), Some(1), "{said}");
    let error = format!("Not cleaned: {ID}: {}: ", full.display());
    in_sequence(&said, &[&error]);
    has_rules(&run, true, &said);
    in_sequence(&all(&status), &["Status:   Stopped\n", &part()]);
    let said = good(&dir, &["clean", ID]);
    has_rules(&run, false, &said);
    gone(&run, &said);
    cannot_continue(&dir, ID);
}

/// The steps after the merge can continue with no `work`. But each worker of
/// these steps reads the rules.
#[test]
fn clean_keeps_the_rules_of_a_run_that_merged() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    with_rules(&run);
    common::merge_record(&run);
    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    has_rules(&run, true, &said);
    in_sequence(&good(&dir, &["status", ID]), &[OFFER, RULE]);
    let said = good(&dir, &["resume", ID]);
    in_sequence(&said, &["Status:   Waiting\n"]);
    has_rules(&run, true, &said);
}

/// With no event `closed`, `resume` continues the run. So the run keeps all
/// that its next worker uses.
#[test]
fn clean_that_cannot_write_its_event_keeps_the_folders_and_the_rules() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    with_rules(&run);
    let file = run.join("events.jsonl");
    set_mode(&file, 0o400);
    for args in [&["clean"][..], &["clean", ID]] {
        let said = refused(&dir, args);
        let error = format!("Not closed: {ID}: ");
        in_sequence(&said, &[&error]);
        let error = format!("Not cleaned: {ID}: ");
        in_sequence(&said, &[&error]);
        lacks(&said, "Removes:");
        kept(&run, &said);
        has_rules(&run, true, &said);
    }
    in_sequence(&good(&dir, &["status", ID]), &[OFFER, RULE]);
    set_mode(&file, 0o600);
    let said = good(&dir, &["clean", ID]);
    gone(&run, &said);
    has_rules(&run, false, &said);
}

/// `clean` with no run id keeps all of a stopped goal and its open task runs.
/// With the id of the goal, it removes the rules of the goal only.
#[test]
fn clean_keeps_the_rules_of_a_stopped_goal_and_its_open_task_runs() {
    let dir = project();
    let goal = stopped_goal(&dir);
    let task = task_run(&dir, "Stopped", &[&ASKED[..], &[PROBLEM]].concat());
    with_rules(&goal);
    with_rules(&task);
    let said = good(&dir, &["clean"]);
    for run in [&goal, &task] {
        kept(run, &said);
        has_rules(run, true, &said);
    }
    let said = good(&dir, &["clean", GOAL]);
    gone(&goal, &said);
    has_rules(&goal, false, &said);
    kept(&task, &said);
    has_rules(&task, true, &said);
}

/// An earlier version cleaned this run and did not remove the rules.
#[test]
fn clean_removes_the_rules_of_a_run_from_an_earlier_version() {
    let dir = project();
    let events = [&ASKED[..], &[PROBLEM, CLOSED]].concat();
    let run = record(&dir, ID, "Stopped", &events);
    for name in ["work", "clean"] {
        fs::remove_dir_all(run.join(name)).unwrap();
    }
    with_rules(&run);
    in_sequence(&good(&dir, &["status", ID]), &[&part()]);
    let said = good(&dir, &["clean"]);
    has_rules(&run, false, &said);
    assert_eq!(count(&run, "closed"), 1, "{said}");
    cannot_continue(&dir, ID);
}

/// A link at the path of the rules goes away. Its target stays.
#[test]
fn clean_follows_no_link_at_the_path_of_the_rules() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    let other = dir.join("other");
    fs::create_dir(&other).unwrap();
    fs::write(other.join("file"), "x").unwrap();
    symlink(other.join("file"), run.join(RULES[0])).unwrap();
    symlink(&other, run.join(RULES[1])).unwrap();
    let said = good(&dir, &["clean", ID]);
    has_rules(&run, false, &said);
    assert!(other.join("file").is_file(), "the target is gone: {said}");
}

/// A goal that `clean` closed starts no task. The hold of its task stays.
#[test]
fn a_cleaned_goal_does_not_say_that_it_starts_its_tasks() {
    let dir = project();
    let (goal, name) = goal_with_page(&dir, PROBLEM);
    let queue = dir.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join(&name), "Do a\n").unwrap();
    good(&dir, &["clean", GOAL]);
    let said = good(&dir, &["queue"]);
    in_sequence(&said, &["Held:", GOAL, "cannot continue", "a new name"]);
    lacks(&said, "starts this task");
    fs::remove_dir_all(dir.join(".codeumbrella/runs").join(ID)).unwrap();
    good(&dir, &["status", GOAL]);
    let text = fs::read_to_string(goal.join("plan.md")).expect("read the page");
    in_sequence(&text, &["Next: the goal cannot continue.", "a new name"]);
    lacks(&text, "the goal starts this task.");
}

#[test]
fn status_of_a_goal_with_events_that_are_not_readable_offers_resume() {
    let dir = project();
    let goal = stopped_goal(&dir);
    set_mode(&goal.join("events.jsonl"), 0o000);
    let said = good(&dir, &["status", GOAL]);
    set_mode(&goal.join("events.jsonl"), 0o600);
    in_sequence(&said, &["Status:   Stopped\n", OFFER, RULE]);
}

#[test]
fn status_names_a_log_that_is_not_readable() {
    let dir = project();
    let run = stopped(&dir, PROBLEM);
    from_queue(&run);
    with_pull_request(&run);
    good(&dir, &["clean", ID]);
    set_mode(&run.join("log.jsonl"), 0o000);
    let said = good(&dir, &["status", ID]);
    set_mode(&run.join("log.jsonl"), 0o600);
    in_sequence(
        &said,
        &[
            "cannot tell if the run has a PR",
            "cannot read",
            "log.jsonl",
        ],
    );
    lacks(&said, "codeumbrella requeue");
}
