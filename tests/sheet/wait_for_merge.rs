//! Tests of the step `wait_for_merge`. It reads the PR until GitHub reports
//! the merge. The clock, `sleep` and `gh` are simulated, so no test waits.
//! The helper `Flow` is in `merge_head.rs`.
//!
//! The second part tests the update of the project folder after the merge.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::{Flow, MERGE_COMMIT, git};

use codeumbrella::engine::Status;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::{env, fs};

/// The time limit of the step in seconds.
const LIMIT: u64 = 3600;

/// The time after the limit in which the step must stop.
const SLACK: u64 = 120;

/// The seconds of the simulated clock.
fn clock(flow: &Flow) -> u64 {
    flow.data("clock").trim().parse().unwrap_or(0)
}

/// How many times the step read the open PR after the merge.
fn views(flow: &Flow) -> usize {
    flow.data("views").lines().count()
}

/// Checks a run that stopped at `wait_for_merge` with one merge. It wrote
/// no lesson and no follow-up task. Gives the error text.
fn stopped(flow: &Flow) -> String {
    flow.stopped_at("wait_for_merge");
    flow.wrote_nothing();
    assert_eq!(flow.merge_calls(), 1);
    let steps = flow.after_yes();
    let last = steps.last().cloned();
    assert_eq!(last, Some(("wait_for_merge".to_owned(), false)));
    flow.error()
}

#[test]
fn the_step_waits_while_the_queue_has_the_pr() {
    let mut flow = Flow::at_approval();
    flow.put("left", "2");
    flow.yes();
    // The PR was `OPEN` two times. The third read gave `MERGED`.
    assert_eq!(views(&flow), 3);
    assert!(clock(&flow) > 0, "the step did not wait");
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
}

#[test]
fn a_closed_pr_stops_the_run() {
    let mut flow = Flow::at_approval();
    flow.put("left", "1");
    flow.put("end", "CLOSED");
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("CLOSED"), "{error}");
    assert_eq!(views(&flow), 2);
}

#[test]
fn a_merge_of_a_different_commit_stops_the_run() {
    let mut flow = Flow::at_approval();
    let other = "1".repeat(40);
    flow.put("end-head", &other);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(&other), "{error}");
    assert!(error.contains(&flow.pushed()), "{error}");
}

#[test]
fn a_changed_head_of_an_open_pr_stops_the_run() {
    let mut flow = Flow::at_approval();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.put("left", "5");
    flow.put("swap-open", &other);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(&other), "{error}");
    assert!(error.contains(&flow.pushed()), "{error}");
    // One changed head is sufficient.
    assert_eq!(views(&flow), 1);
}

#[test]
fn an_error_of_gh_is_not_a_merge_and_the_step_tries_again() {
    let mut flow = Flow::at_approval();
    flow.put("errors", "3");
    flow.yes();
    assert_eq!(views(&flow), 4);
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), 1);
}

#[test]
fn output_that_the_step_does_not_know_is_not_a_merge() {
    for name in ["odd", "empty"] {
        let mut flow = Flow::at_approval();
        flow.put(name, "2");
        flow.yes();
        // Two reads gave no known status. The third read gave `MERGED`.
        assert_eq!(views(&flow), 3, "{name}: {}", flow.run.state.note);
        flow.done_with_lessons();
        assert_eq!(flow.merge_calls(), 1, "{name}");
    }
}

#[test]
fn unknown_output_up_to_the_time_limit_stops_the_run() {
    for name in ["odd", "empty"] {
        let mut flow = Flow::at_approval();
        flow.put(name, "100000");
        flow.yes();
        let error = stopped(&flow);
        assert!(error.contains("60 minutes"), "{name}: {error}");
    }
}

#[test]
fn a_merge_before_the_time_limit_is_good() {
    let mut flow = Flow::at_approval();
    flow.put("at", "3400");
    flow.yes();
    flow.done_with_lessons();
    let time = clock(&flow);
    assert!((3400..=LIMIT).contains(&time), "{time}");
}

#[test]
fn at_the_time_limit_the_run_stops_and_a_new_try_only_waits() {
    let mut flow = Flow::at_approval();
    flow.put("end", "OPEN");
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("60 minutes"), "{error}");
    assert!(error.contains("OPEN"), "{error}");
    let time = clock(&flow);
    let good = LIMIT - SLACK..=LIMIT + SLACK;
    assert!(good.contains(&time), "{time}");
    // The next try gets its own 60 minutes, and it starts no merge.
    flow.go();
    stopped(&flow);
    let more = clock(&flow) - time;
    assert!(good.contains(&more), "{more}");
    // GitHub merges the PR, and the next try ends the run.
    flow.remove("end");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), 1);
    assert_eq!(flow.merges(), [flow.pushed()]);
}

/// The status text shows 300 characters of a note. So the errors of `gh` do
/// not hide the cause of the stop.
#[test]
fn errors_of_gh_up_to_the_time_limit_stop_the_run_with_a_clear_note() {
    let mut flow = Flow::at_approval();
    flow.put("errors", "100000");
    flow.yes();
    let error = stopped(&flow);
    let shown: String = error.chars().take(300).collect();
    assert!(shown.contains("60 minutes"), "{error}");
    assert!(shown.contains("HTTP 502"), "{error}");
    assert_eq!(error.matches("HTTP 502").count(), 1, "{error}");
}

#[test]
fn with_no_file_pushed_the_step_stops_and_reads_no_pr() {
    let mut flow = Flow::at_approval();
    flow.put("end", "OPEN");
    flow.yes();
    stopped(&flow);
    let before = views(&flow);
    std::fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    flow.go();
    let error = stopped(&flow);
    assert!(error.contains("pushed"), "{error}");
    assert_eq!(views(&flow), before);
}

/// `echo` of `sh` changes such text into control characters, or cuts it.
#[test]
fn a_backslash_in_the_reason_of_the_queue_stays_as_it_is() {
    let reason = r"bad check \033[31m a\nb \c the end";
    let mut flow = Flow::at_approval();
    flow.put("queue", "on");
    flow.put("fate", "remove");
    flow.put("leaves", "90");
    flow.put("reason", reason);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(reason), "{error:?}");
}

// ---------------------------------------------------------------------
// The project folder gets the merge
// ---------------------------------------------------------------------

/// The note of a run with no line about the project folder.
const DONE: &str = "All steps are complete.";

/// The start of the line about a project folder with no update. The cause
/// comes after it.
const LINE: &str = "The project folder does not have the merge. \
    Go to its branch `master` and run `git pull`. The cause: ";

/// The start of the line with no branch name, for a bad record of the merge.
const NO_NAME: &str = "The project folder does not have the merge. \
    Go to its default branch and run `git pull`. The cause: ";

/// The words of the cause for a folder with unsaved work.
const UNSAVED: &str = "unsaved work";

/// The time limit for the answer of the server, in seconds.
const ANSWER: u64 = 120;

/// The file of the run folder with the line for the note.
const NOTE: &str = "done-note";

/// The step of a task run that has the second command.
const STEP: &str = "wait_for_merge";

/// A `git pull` of the person in the project folder.
const PULL: [&str; 5] = ["pull", "--quiet", "--ff-only", "origin", "master"];

/// A simulated `gh`. After the merge, the default branch of the server has the
/// commit in the file `squash`. All other work goes to the `gh` of `Flow`.
const GH: &str = r#"#!/bin/sh
out=$("$0-real" "$@")
code=$?
new=$(cat "$CU_DATA/squash")
if [ "$1 $2 $code" = "pr merge 0" ]; then
  git --git-dir="$CU_SERVER" update-ref refs/heads/master "$new"
fi
[ -z "$out" ] || printf '%s\n' "$out" | sed "s/SQUASHED/$new/g"
exit "$code"
"#;

/// A simulated `sleep`. The clock moves only after the start of the fetch of
/// `NO_ANSWER`.
const AFTER_START: &str = r#"#!/bin/sh
[ -s "$CU_DATA/child" ] || exec /bin/sleep 0.05
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
echo $((c + $1)) > "$CU_DATA/clock"
"#;

/// A simulated `sleep`. It waits a short time, and the clock does not move.
/// So a good `git fetch` on a slow computer does not come to the limit.
const STILL: &str = "#!/bin/sh\nexec /bin/sleep 0.05\n";

/// Starts the command in the words after it. A test in the background gets
/// some signals that do nothing, and a shell keeps that. So this text first
/// gives each signal its usual effect.
const SIGNALS_ON: &str = "import os, signal, sys
for name in ('SIGTERM', 'SIGINT', 'SIGHUP'):
    signal.signal(getattr(signal, name), signal.SIG_DFL)
os.execvp(sys.argv[1], sys.argv[1:])
";

/// A simulated `git`. Its fetch gives an error text with control characters.
const ODD_ERROR: &str = r#"#!/bin/sh
PATH=${PATH#*:}
for word in "$@"; do
  [ "$word" = fetch ] || continue
  printf 'bad\033[31m\tword\rand\007more\177end\nsecond\n' >&2
  exit 1
done
exec git "$@"
"#;

/// A simulated `git`. It gives an error for the look for unsaved work.
const NO_STATUS: &str = r#"#!/bin/sh
PATH=${PATH#*:}
for word in "$@"; do
  [ "$word" = status ] || continue
  echo "no status today" >&2
  exit 128
done
exec git "$@"
"#;

/// A simulated `git`. Directly after a good fetch, the person does the work
/// in the file `late`.
const LATE: &str = r#"#!/bin/sh
PATH=${PATH#*:}
for word in "$@"; do
  [ "$word" = fetch ] || continue
  git "$@" || exit 1
  cd "$CU_PROJECT" && . "$CU_DATA/late"
  exit 0
done
exec git "$@"
"#;

/// A simulated `git`. Its fetch keeps the values that stop a question, and
/// then the text of its standard input.
const KEEP_ENV: &str = r#"#!/bin/sh
PATH=${PATH#*:}
for word in "$@"; do
  [ "$word" = fetch ] || continue
  {
    echo "$GIT_TERMINAL_PROMPT"
    echo "$GIT_ASKPASS"
    echo "$SSH_ASKPASS"
    echo "$SSH_ASKPASS_REQUIRE"
    cat
  } > "$CU_DATA/fetch-env"
  exit 1
done
exec git "$@"
"#;

/// A simulated `git`. After the record of the merge, the server gives no
/// answer to a fetch. As with SSH, a second command waits for the server.
const NO_ANSWER: &str = r#"#!/bin/sh
PATH=${PATH#*:}
if [ -f "$CU_PROJECT/.codeumbrella/runs/run-1/merged" ]; then
  for word in "$@"; do
    [ "$word" = fetch ] || continue
    /bin/sleep 300 &
    echo "$!" > "$CU_DATA/child"
    wait
    exit 1
  done
fi
exec git "$@"
"#;

/// A hook that keeps its name and gives an error.
const HOOK: &str = r#"#!/bin/sh
[ -z "$CU_DATA" ] || echo "$0" >> "$CU_DATA/started"
exit 1
"#;

/// The names of the planted hooks. The setting `core.fsmonitor` names the
/// last one.
const HOOKS: [&str; 5] = [
    "post-merge",
    "post-checkout",
    "post-index-change",
    "reference-transaction",
    "monitor",
];

/// A filter of the person. It keeps the setting for submodules that the
/// merge has.
const FILTER: &str = r#"git config submodule.recurse > "$CU_DATA/recurse"; cat"#;

/// The project folder of the test.
fn project(flow: &Flow) -> PathBuf {
    flow.home().parent().unwrap().to_path_buf()
}

/// Git ignores the folder `.codeumbrella`, as after `codeumbrella init`.
/// With no such file, that folder is unsaved work.
fn after_init(flow: &Flow) {
    fs::write(flow.home().join(".gitignore"), "*\n").unwrap();
}

/// A run at the PR question. The merge changes `file` and adds `later.txt` on
/// the server. Gives the merge commit too.
fn at_question() -> (Flow, String) {
    let flow = Flow::at_approval();
    after_init(&flow);
    let made = flow.later_masters(&["file", "later.txt"]);
    let sha = made.last().unwrap().clone();
    let gh = project(&flow).with_file_name("bin").join("gh");
    let gh = fs::read_to_string(gh).unwrap();
    flow.tool("gh-real", &gh);
    flow.tool("gh", &GH.replace("SQUASHED", MERGE_COMMIT));
    flow.tool("sleep", STILL);
    flow.put("squash", &sha);
    (flow, sha)
}

/// The run of [`at_question`] after its step `merge`.
fn merged() -> (Flow, String) {
    let (mut flow, sha) = at_question();
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    (flow, sha)
}

/// The run of [`merged`] with the record of its merge. So a test can start
/// only the second command of the step.
fn recorded() -> (Flow, String) {
    let (flow, sha) = merged();
    let record = common::RECORD.replace(&"2".repeat(40), &sha);
    fs::write(flow.run.dir.join("merged"), record).unwrap();
    (flow, sha)
}

/// Does only the step `wait_for_merge`. It must be good.
fn wait(flow: &mut Flow) {
    assert!(flow.alone(STEP), "{}", flow.run.state.note);
}

/// The second command of a step, in the project folder. It gets the
/// simulated tools.
fn second(flow: &Flow, name: &str) -> Command {
    let sheet = common::default_sheet();
    let step = sheet.step(name).unwrap();
    let [_, words] = &step.run[..] else {
        panic!("not two commands: {}", step.run.len());
    };
    let dir = project(flow);
    let bin = dir.with_file_name("bin");
    let old = env::var("PATH").unwrap();
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", SIGNALS_ON]);
    command.args(words.iter().map(|w| w.replace("{run}", "run-1")));
    command.current_dir(&dir);
    command.env("PATH", format!("{}:{old}", bin.display()));
    command.env("CU_PROJECT", &dir);
    command.env("CU_DATA", dir.with_file_name("data"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

/// Waits for the end of a command of [`second`]. It must be good. Gives the
/// text of the file `done-note`. The text is empty with no such file.
fn update(flow: &Flow, command: &mut Command) -> String {
    let out = common::output(command);
    assert!(out.status.success(), "{out:?}");
    fs::read_to_string(flow.run.dir.join(NOTE)).unwrap_or_default()
}

/// The commit of the project folder.
fn head(flow: &Flow) -> String {
    git(&project(flow), &["rev-parse", "HEAD"])
}

/// What the person has in the project folder: the branch, the commit, the
/// files and each kept change.
fn seen(flow: &Flow) -> Vec<String> {
    let dir = project(flow);
    let mut all = Vec::new();
    for name in [".git/HEAD", "file", "later.txt", "own.txt", "AGENTS.md"] {
        all.push(fs::read_to_string(dir.join(name)).unwrap_or_default());
    }
    all.push(head(flow));
    all.push(git(&dir, &["status", "--porcelain"]));
    all.push(git(&dir, &["stash", "list"]));
    all
}

/// Each ref of the project folder, and the record of its last fetch.
fn all_refs(flow: &Flow) -> [String; 2] {
    let dir = project(flow);
    let record = fs::read_to_string(dir.join(".git/FETCH_HEAD"));
    [git(&dir, &["for-each-ref"]), record.unwrap_or_default()]
}

/// Checks that the run is Done and that its note has the one line. Gives the
/// cause in that line.
fn told(flow: &Flow) -> String {
    let state = &flow.run.state;
    let note = &state.note;
    assert_eq!(state.status, Status::Done, "{note}");
    assert!(!note.contains(char::is_control), "{note:?}");
    let start = format!("{DONE} {LINE}");
    let cause = note.strip_prefix(&start);
    let cause = cause.unwrap_or_else(|| panic!("a different note: {note}"));
    assert!(!cause.trim().is_empty(), "no cause: {note}");
    // The result of the step has the line too.
    let result = &state.results[STEP].summary;
    assert!(result.starts_with(LINE), "{result}");
    cause.to_owned()
}

/// Makes a change in the project folder, and then does `wait_for_merge`. The
/// folder has no unsaved work, but git refuses the update. The files and the
/// branch must stay the same.
fn not_updated(change: impl Fn(&Path)) {
    let (mut flow, _) = merged();
    change(&project(&flow));
    let before = seen(&flow);
    wait(&mut flow);
    assert_eq!(seen(&flow), before, "{}", flow.run.state.note);
    let cause = told(&flow);
    assert!(!cause.contains(UNSAVED), "{cause}");
}

/// Makes a change in the project folder, and then does `wait_for_merge`. The
/// step must not touch the folder, so it also fetches nothing. Gives the
/// cause in the note.
fn left_alone(change: impl Fn(&Path)) -> String {
    let (mut flow, _) = merged();
    change(&project(&flow));
    let before = (seen(&flow), all_refs(&flow));
    wait(&mut flow);
    assert_eq!((seen(&flow), all_refs(&flow)), before);
    told(&flow)
}

/// Makes the run the one of the queue task `01-a.txt`.
fn from_queue(flow: &Flow) {
    let line = r#"{"event": "started", "queue_file": "01-a.txt"}"#;
    let events = flow.run.dir.join("events.jsonl");
    fs::write(events, format!("{line}\n")).unwrap();
    fs::write(flow.run.dir.join("task.txt"), "a task\n").unwrap();
}

/// The output of `codeumbrella queue` in the project folder.
fn queue(flow: &Flow) -> String {
    let dir = project(flow);
    let home = dir.with_file_name("home");
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.arg("queue").current_dir(&dir);
    command.env("HOME", &home);
    command.env("XDG_CONFIG_HOME", home.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Tells if the command with this number is there.
fn lives(number: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", number]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

/// Waits for the end of the second command of `NO_ANSWER`.
fn fetch_ends(flow: &Flow) {
    let child = flow.data("child").trim().to_owned();
    assert!(!child.is_empty(), "no fetch started");
    let end = "the end of each command of the fetch";
    let gone = || !lives(&child);
    common::wait_for(common::SILENCE, end, || 0, gone);
}

/// The follow-up task of the run waits for the merge. So it is free directly
/// after the run, and its work copy has the merge.
#[test]
fn the_project_folder_has_the_merge_before_the_next_task_starts() {
    let (mut flow, sha) = at_question();
    from_queue(&flow);
    flow.yes();
    flow.done_with_lessons();
    assert_eq!(flow.run.state.note, DONE);
    assert_eq!(head(&flow), sha);
    let dir = project(&flow);
    let branch = git(&dir, &["symbolic-ref", "HEAD"]);
    assert_eq!(branch, "refs/heads/master");
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
    let text = fs::read_to_string(dir.join("later.txt")).unwrap();
    assert_eq!(text, "later\n");
    let shown = queue(&flow);
    assert!(!shown.contains("Held:"), "{shown}");
    let free = "Needs: 01-a.txt is done in run-1";
    assert!(shown.contains(free), "{shown}");
    // The first command of the step `copy` of the next task.
    let next = dir.with_file_name("next");
    let to = next.display().to_string();
    git(&dir, &["clone", "--quiet", "--no-hardlinks", ".", &to]);
    assert_eq!(git(&next, &["rev-parse", "HEAD"]), sha);
}

#[test]
fn the_follow_up_task_waits_with_no_update_and_is_free_after_git_pull() {
    let (mut flow, sha) = at_question();
    from_queue(&flow);
    let dir = project(&flow);
    fs::write(dir.join("file"), "mine\n").unwrap();
    flow.yes();
    flow.done_with_lessons();
    told(&flow);
    let shown = queue(&flow);
    assert!(shown.contains("Held:"), "{shown}");
    fs::write(dir.join("file"), "one\n").unwrap();
    git(&dir, &PULL);
    assert_eq!(head(&flow), sha);
    let shown = queue(&flow);
    assert!(!shown.contains("Held:"), "{shown}");
}

/// The update is only for a folder with no unsaved work. The merge changes
/// `file` and adds `later.txt`. Work in each other file stops the update too.
#[test]
fn a_folder_with_unsaved_work_stays_as_it_is() {
    let rows = [
        ("AGENTS.md", false),
        ("AGENTS.md", true),
        ("own.txt", false),
        ("own.txt", true),
        ("file", false),
        ("later.txt", false),
    ];
    for (name, staged) in rows {
        let cause = left_alone(|dir| {
            fs::write(dir.join(name), "mine\n").unwrap();
            if staged {
                git(dir, &["add", name]);
            }
        });
        assert!(cause.contains(UNSAVED), "{name} {staged}: {cause}");
    }
}

#[test]
fn a_removed_file_is_unsaved_work_too() {
    let cause = left_alone(|dir| {
        fs::remove_file(dir.join("AGENTS.md")).unwrap();
    });
    assert!(cause.contains(UNSAVED), "{cause}");
}

/// With this setting, a plain `git status` shows no new file.
#[test]
fn a_setting_does_not_hide_unsaved_work() {
    let cause = left_alone(|dir| {
        git(dir, &["config", "status.showUntrackedFiles", "no"]);
        fs::write(dir.join("own.txt"), "mine\n").unwrap();
    });
    assert!(cause.contains(UNSAVED), "{cause}");
}

/// With this setting, git keeps the change out of the way and then puts it
/// back. That can write the marks of a `conflict` into the file.
#[test]
fn the_setting_for_an_automatic_stash_has_no_effect() {
    let cause = left_alone(|dir| {
        git(dir, &["config", "merge.autostash", "true"]);
        fs::write(dir.join("file"), "mine\n").unwrap();
    });
    assert!(cause.contains(UNSAVED), "{cause}");
}

/// An error of the look is no proof of a folder with no unsaved work.
#[test]
fn an_error_of_the_look_for_unsaved_work_stops_the_update() {
    let (flow, _) = recorded();
    flow.tool("git", NO_STATUS);
    let before = (seen(&flow), all_refs(&flow));
    let note = update(&flow, &mut second(&flow, STEP));
    assert!(note.starts_with(LINE), "{note:?}");
    assert!(note.contains("no status today"), "{note:?}");
    assert_eq!((seen(&flow), all_refs(&flow)), before);
}

/// A fetch can use two minutes, and the person can work in that time.
#[test]
fn work_that_starts_during_the_fetch_stays() {
    let rows = [
        ("echo mine > AGENTS.md", UNSAVED),
        ("git checkout --quiet -b own-work", "own-work"),
    ];
    for (late, cause) in rows {
        let (flow, _) = recorded();
        flow.tool("git", LATE);
        flow.put("late", late);
        let before = head(&flow);
        let note = update(&flow, &mut second(&flow, STEP));
        assert!(note.starts_with(LINE), "{late}: {note:?}");
        assert!(note.contains(cause), "{late}: {note:?}");
        assert_eq!(head(&flow), before, "{late}");
    }
}

/// Git usually writes over an ignored file with no word.
#[test]
fn an_ignored_file_in_the_way_stays() {
    not_updated(|dir| {
        let info = dir.join(".git/info");
        fs::create_dir_all(&info).unwrap();
        fs::write(info.join("exclude"), "later.txt\n").unwrap();
        fs::write(dir.join("later.txt"), "mine\n").unwrap();
    });
}

#[test]
fn a_different_branch_stays() {
    let cause = left_alone(|dir| {
        git(dir, &["checkout", "--quiet", "-b", "own-work"]);
    });
    assert!(cause.contains("own-work"), "{cause}");
}

/// The merge is on the default branch, but a run copies `HEAD`.
#[test]
fn a_different_branch_without_the_merge_gets_the_line() {
    let cause = left_alone(|dir| {
        git(dir, &["branch", "own-work"]);
        git(dir, &PULL);
        git(dir, &["checkout", "--quiet", "own-work"]);
    });
    assert!(cause.contains("own-work"), "{cause}");
}

/// `HEAD` counts, and not the name of its branch.
#[test]
fn a_different_branch_that_has_the_merge_gets_no_line() {
    let (mut flow, _) = merged();
    let dir = project(&flow);
    git(&dir, &PULL);
    git(&dir, &["checkout", "--quiet", "-b", "own-work"]);
    wait(&mut flow);
    assert_eq!(flow.run.state.note, DONE);
}

#[test]
fn a_folder_on_no_branch_stays() {
    left_alone(|dir| {
        git(dir, &["checkout", "--quiet", "--detach"]);
    });
}

#[test]
fn a_local_commit_stays() {
    not_updated(|dir| {
        fs::write(dir.join("own.txt"), "mine\n").unwrap();
        git(dir, &["add", "own.txt"]);
        git(dir, &["commit", "--quiet", "-m", "own"]);
    });
}

#[test]
fn a_lock_of_git_stays() {
    let lock = ".git/index.lock";
    let (mut flow, _) = merged();
    let path = project(&flow).join(lock);
    fs::write(&path, "").unwrap();
    let before = seen(&flow);
    wait(&mut flow);
    assert_eq!(seen(&flow), before);
    assert!(path.exists(), "the lock of the person went away");
    told(&flow);
}

#[test]
fn a_dead_address_changes_nothing() {
    not_updated(|dir| {
        let dead = dir.with_file_name("no-server.git");
        let dead = dead.display().to_string();
        git(dir, &["remote", "set-url", "origin", &dead]);
    });
}

/// A fetch writes through a symbolic ref, and so it moves a different branch.
#[test]
fn a_symbolic_ref_at_the_name_of_the_fetch_moves_no_branch() {
    let cause = left_alone(|dir| {
        let name = "refs/remotes/origin/master";
        git(dir, &["branch", "keep"]);
        git(dir, &["symbolic-ref", name, "refs/heads/keep"]);
    });
    assert!(cause.contains("symbolic ref"), "{cause}");
}

/// With a second line `remote.origin.fetch`, a fetch can also move a local
/// branch. The update moves only the default branch.
#[test]
fn a_fetch_line_in_the_settings_moves_no_other_branch() {
    let (mut flow, sha) = merged();
    let dir = project(&flow);
    git(&dir, &["branch", "mine"]);
    let kept = git(&dir, &["rev-parse", "mine"]);
    let line = "+refs/heads/master:refs/heads/mine";
    git(&dir, &["config", "--add", "remote.origin.fetch", line]);
    wait(&mut flow);
    assert_eq!(flow.run.state.note, DONE);
    assert_eq!(head(&flow), sha);
    assert_eq!(git(&dir, &["rev-parse", "mine"]), kept);
}

/// The server gives its default branch, but that branch does not have the
/// merge commit. So a good `git merge` alone is no proof.
#[test]
fn a_branch_with_no_merge_commit_gives_the_line() {
    let mut flow = Flow::at_approval();
    after_init(&flow);
    flow.tool("sleep", STILL);
    flow.yes();
    flow.done_with_lessons();
    let cause = told(&flow);
    assert!(!cause.contains(UNSAVED), "{cause}");
}

/// The limit is for each type of address, because the step has the clock.
#[test]
fn a_server_with_no_answer_stops_the_update_at_the_limit() {
    let (mut flow, _) = merged();
    flow.tool("sleep", AFTER_START);
    flow.tool("git", NO_ANSWER);
    let before = seen(&flow);
    let start = clock(&flow);
    wait(&mut flow);
    let time = clock(&flow) - start;
    assert!((ANSWER..=ANSWER + SLACK).contains(&time), "{time}");
    assert_eq!(seen(&flow), before);
    let cause = told(&flow);
    assert!(cause.contains("120 seconds"), "{cause}");
    fetch_ends(&flow);
}

/// `codeumbrella stop` can end the command while the server gives no answer.
#[test]
fn a_signal_for_the_command_also_ends_the_fetch() {
    for signal in ["-TERM", "-INT", "-HUP"] {
        let (flow, _) = recorded();
        flow.tool("git", NO_ANSWER);
        let mut command = second(&flow, STEP);
        command.stdin(Stdio::null()).stdout(Stdio::null());
        let mut shell = common::start(&mut command);
        let ready = || flow.data("child").ends_with('\n');
        let what = "the start of the fetch";
        common::wait_for(common::SILENCE, what, || 0, ready);
        let number = shell.id().to_string();
        let kill = Command::new("kill").args([signal, &number]).status();
        assert!(kill.unwrap().success(), "{signal}: no signal");
        let dir = project(&flow);
        let end = common::ended(&mut shell, &dir, common::SILENCE);
        assert!(end.is_some(), "{signal}: the command stays");
        fetch_ends(&flow);
    }
}

/// No person sees a question of git or of SSH at that time.
#[test]
fn the_fetch_gives_no_question() {
    let (flow, _) = recorded();
    flow.tool("git", KEEP_ENV);
    let typed = project(&flow).with_file_name("typed");
    fs::write(&typed, "a password\n").unwrap();
    let mut command = second(&flow, STEP);
    command.stdin(fs::File::open(&typed).unwrap());
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let kept = flow.data("fetch-env");
    assert_eq!(kept, "0\nfalse\nfalse\nforce\n");
}

/// The name of the default branch comes from the record of the merge.
#[test]
fn a_default_branch_with_a_different_name_gets_the_merge() {
    let (flow, sha) = recorded();
    let dir = project(&flow);
    let name = "release/main";
    for place in [&flow.server, &dir] {
        git(place, &["branch", "--move", "master", name]);
    }
    let path = flow.run.dir.join("merged");
    let record = fs::read_to_string(&path).unwrap();
    let record = record.replace("Branch: master", "Branch: release/main");
    fs::write(&path, record).unwrap();
    fs::write(dir.join("file"), "mine\n").unwrap();
    let note = update(&flow, &mut second(&flow, STEP));
    let line = LINE.replace("master", name);
    assert!(note.starts_with(&line), "{note:?}");
    fs::write(dir.join("file"), "one\n").unwrap();
    assert_eq!(update(&flow, &mut second(&flow, STEP)), "");
    assert_eq!(head(&flow), sha);
    let branch = git(&dir, &["symbolic-ref", "--short", "HEAD"]);
    assert_eq!(branch, name);
}

/// Each other branch and each tag of the server stays there.
#[test]
fn the_update_gets_only_the_default_branch() {
    /// The refs of a folder. A new git can add the ref `HEAD` of `origin`.
    fn refs(dir: &Path) -> Vec<String> {
        let all = git(dir, &["for-each-ref", "--format=%(refname)"]);
        let own = all.lines().filter(|l| !l.ends_with("/HEAD"));
        own.map(str::to_owned).collect()
    }
    let (mut flow, sha) = merged();
    let dir = project(&flow);
    git(&flow.server, &["branch", "other", &sha]);
    git(&flow.server, &["tag", "v9", &sha]);
    let before = refs(&dir);
    wait(&mut flow);
    assert_eq!(head(&flow), sha);
    assert_eq!(refs(&dir), before);
    let track = ["rev-parse", "refs/remotes/origin/master"];
    assert_eq!(git(&dir, &track), sha);
}

/// The first command of the step has the `GIT_DIR` of the copy `clean`. With
/// that value, the second command would change the copy. The copy has no
/// commit at `HEAD`, so the test compares its refs.
#[test]
fn a_git_folder_in_the_environment_has_no_effect() {
    let (flow, sha) = recorded();
    let clean = flow.run.dir.join("clean");
    let before = git(&clean, &["for-each-ref"]);
    let mut command = second(&flow, STEP);
    command.env("GIT_DIR", clean.join(".git"));
    command.env("GIT_WORK_TREE", &clean);
    command.env("GIT_INDEX_FILE", clean.join(".git/index"));
    assert_eq!(update(&flow, &mut command), "");
    assert_eq!(head(&flow), sha);
    assert_eq!(git(&clean, &["for-each-ref"]), before);
}

/// Git starts this work after a fetch and after a merge. It can continue in
/// the background, and the next task copies the folder at that time.
#[test]
fn git_starts_no_maintenance_of_the_project_folder() {
    let (flow, sha) = recorded();
    let trace = project(&flow).with_file_name("git-trace");
    let mut command = second(&flow, STEP);
    command.env("GIT_TRACE", &trace);
    assert_eq!(update(&flow, &mut command), "");
    assert_eq!(head(&flow), sha);
    let text = fs::read_to_string(&trace).unwrap();
    for word in ["git fetch ", "git merge "] {
        assert!(text.contains(word), "no {word}: {text}");
    }
    for word in ["maintenance run", "gc --auto"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
}

#[test]
fn each_control_character_of_the_cause_becomes_a_space() {
    let (flow, _) = recorded();
    flow.tool("git", ODD_ERROR);
    let note = update(&flow, &mut second(&flow, STEP));
    let line = note.strip_suffix('\n').unwrap_or(&note);
    assert!(line.starts_with(LINE), "{note:?}");
    assert!(!line.contains(char::is_control), "{note:?}");
    let words: Vec<&str> = line.split_whitespace().collect();
    let text = words.join(" ");
    let want = "bad [31m word and more end second";
    assert!(text.contains(want), "{note:?}");
}

/// With no good record, the command cannot know the branch or the commit.
#[test]
fn a_bad_record_of_the_merge_gives_the_line() {
    let (flow, sha) = merged();
    let path = flow.run.dir.join("merged");
    let before = seen(&flow);
    let check = |what: &str| {
        let note = update(&flow, &mut second(&flow, STEP));
        assert!(note.starts_with(NO_NAME), "{what:?}: {note:?}");
        assert_eq!(seen(&flow), before, "{what:?}");
        fs::remove_file(flow.run.dir.join(NOTE)).unwrap();
    };
    check("no file");
    let commit = format!("Merge commit: {sha}\n");
    for text in ["", "Branch: master\n", commit.as_str()] {
        fs::write(&path, text).unwrap();
        check(text);
    }
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    check("a folder");
}

/// The last PR of a goal merges into the default branch. Only a task of a
/// goal has the field `goal`.
#[test]
fn a_goal_run_updates_the_project_folder_after_its_last_merge() {
    let (flow, sha) = recorded();
    let state = r#"{"task": "t", "is_goal": true}"#;
    fs::write(flow.run.dir.join("state.json"), state).unwrap();
    let mut command = second(&flow, "wait_for_goal");
    assert_eq!(update(&flow, &mut command), "");
    assert_eq!(head(&flow), sha);
}

/// A merge with no new commit is the effect of `--squash` in the settings.
#[test]
fn hooks_and_settings_of_the_project_have_no_effect() {
    let (mut flow, sha) = merged();
    let dir = project(&flow);
    let hooks = dir.join(".git/own-hooks");
    fs::create_dir_all(&hooks).unwrap();
    for name in HOOKS {
        common::put_tool(&hooks, name, HOOK);
    }
    let info = dir.join(".git/info");
    fs::create_dir_all(&info).unwrap();
    let filter = "later.txt filter=look\n";
    fs::write(info.join("attributes"), filter).unwrap();
    let monitor = hooks.join("monitor").display().to_string();
    let hooks = hooks.display().to_string();
    let settings = [
        ("filter.look.smudge", FILTER),
        ("submodule.recurse", "true"),
        ("fetch.recurseSubmodules", "true"),
        ("merge.ff", "false"),
        ("branch.master.mergeOptions", "--squash"),
        ("core.hooksPath", hooks.as_str()),
        ("core.fsmonitor", monitor.as_str()),
    ];
    for (name, value) in settings {
        git(&dir, &["config", name, value]);
    }
    wait(&mut flow);
    assert_eq!(flow.data("started"), "", "a hook started");
    assert_eq!(flow.run.state.note, DONE);
    assert_eq!(head(&flow), sha);
    assert_eq!(flow.data("recurse"), "false\n");
}

/// With such a strategy, git ignores `--ff-only`. It makes a new commit that
/// has the merge as a parent, but not its changes.
#[test]
fn a_merge_strategy_in_the_settings_has_no_effect() {
    let rows = [
        ("branch.master.mergeOptions", "-s ours"),
        ("pull.twohead", "ours"),
    ];
    for (name, value) in rows {
        let (mut flow, sha) = merged();
        git(&project(&flow), &["config", name, value]);
        wait(&mut flow);
        assert_eq!(flow.run.state.note, DONE, "{name}");
        assert_eq!(head(&flow), sha, "{name}");
    }
}

/// The commits of the test have no signature. So git refuses the merge.
#[test]
fn a_check_of_signatures_in_the_settings_stays() {
    let rows = [
        ("merge.verifySignatures", "true"),
        ("branch.master.mergeOptions", "--verify-signatures"),
    ];
    for (name, value) in rows {
        not_updated(|dir| {
            git(dir, &["config", name, value]);
        });
    }
}

/// The PR of a goal task merges into the trial branch.
#[test]
fn a_goal_task_does_nothing_in_the_project_folder() {
    let (mut flow, _) = merged();
    flow.run.state.goal = Some("run-0".to_owned());
    let before = (seen(&flow), all_refs(&flow));
    wait(&mut flow);
    assert_eq!((seen(&flow), all_refs(&flow)), before);
    assert_eq!(flow.run.state.note, DONE);
    assert!(!flow.run.dir.join(NOTE).exists(), "a line for a goal task");
}

/// The person was quicker. Then the step has no work, also with no network.
#[test]
fn a_project_folder_that_has_the_merge_gets_no_line() {
    let (mut flow, sha) = merged();
    let dir = project(&flow);
    git(&dir, &PULL);
    git(&dir, &["remote", "set-url", "origin", "/dev/null/no"]);
    fs::write(dir.join("file"), "mine\n").unwrap();
    wait(&mut flow);
    assert_eq!(flow.run.state.note, DONE);
    assert_eq!(head(&flow), sha);
}

#[test]
fn a_second_start_with_a_good_update_removes_the_line() {
    let (mut flow, sha) = merged();
    let path = project(&flow).join("file");
    fs::write(&path, "mine\n").unwrap();
    wait(&mut flow);
    told(&flow);
    fs::write(&path, "one\n").unwrap();
    wait(&mut flow);
    assert_eq!(flow.run.state.note, DONE);
    assert_eq!(head(&flow), sha);
}

/// A folder has the position of the file `done-note`. The run is Done, and
/// the log has the line.
#[test]
fn a_line_that_the_step_cannot_write_does_not_stop_the_run() {
    let (mut flow, _) = merged();
    fs::create_dir(flow.run.dir.join(NOTE)).unwrap();
    fs::write(flow.run.dir.join(NOTE).join("x"), "").unwrap();
    fs::write(project(&flow).join("file"), "mine\n").unwrap();
    wait(&mut flow);
    assert_eq!(flow.run.state.note, DONE);
    let result = &flow.run.state.results[STEP].summary;
    assert!(result.starts_with(LINE), "{result}");
}

/// Each command step can write the file. The supervisor knows no step name.
#[test]
fn the_note_has_the_first_line_of_the_file_done_note() {
    let long = "x".repeat(400);
    let rows = [
        ("one line\n", format!("{DONE} one line")),
        ("no line end", format!("{DONE} no line end")),
        ("first\nsecond\n", format!("{DONE} first")),
        ("a\u{1b}[31mb\u{9b}c\n", format!("{DONE} a [31mb c")),
        (long.as_str(), format!("{DONE} {}", "x".repeat(300))),
        ("", DONE.to_owned()),
        (" \n", DONE.to_owned()),
    ];
    let mut flow = Flow::at_approval();
    let path = flow.run.dir.join(NOTE);
    for (text, want) in rows {
        fs::write(&path, text).unwrap();
        assert!(flow.alone("find_pr"), "{}", flow.run.state.note);
        assert_eq!(flow.run.state.note, want, "{text:?}");
    }
    fs::remove_file(&path).unwrap();
    assert!(flow.alone("find_pr"), "{}", flow.run.state.note);
    assert_eq!(flow.run.state.note, DONE);
    // A read error does not stop the run.
    fs::create_dir(&path).unwrap();
    assert!(flow.alone("find_pr"), "{}", flow.run.state.note);
    assert_eq!(flow.run.state.note, DONE);
}
