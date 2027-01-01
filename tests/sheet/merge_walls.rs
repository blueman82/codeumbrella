//! Tests of walls near the merge. The first four walls are these. The line `Joined code:` has no hidden
//! character, and `join_master` refuses a change of a locked file. A run at
//! the lock sees a dead run after two minutes with each `find`. The merge
//! commit gets a body with no text of a worker. The helper `Flow` is in
//! `merge_head.rs`.
//!
//! The last tests are for the look of `take_master` and
//! `look_for_outdated_test` at the folder `.git` of the work copy.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_checks::{base, clock, lock, lock_text, merged, stopped};
use crate::merge_head::{AGAIN, Answer, Flow, HISTORY_FILE, git, good, pair};

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

/// The full name of the run branch.
const BRANCH: &str = "refs/heads/codeumbrella/run-1";

/// The characters that change the direction of a text, and the two that end
/// a line.
const HIDDEN: &str = "\u{61c}\u{200e}\u{200f}\u{2028}\u{2029}\u{202a}\u{202b}\
                      \u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}";

/// Usual text, with characters near the ones of `HIDDEN`. The marks at its
/// end change in the name of a check, but not in this line.
const USUAL: &str = "\u{61b}\u{200d}\u{2010}\u{2027}\u{202f}\u{206a} é [a] #3 `b` https://c";

/// The body of each merge commit.
const BODY: &str = "Merged by codeumbrella.";

/// A simulated `gh` in front of the one of `Flow`, which is `gh-flow`. The
/// file `merge-words` gets each word of the merge command on its own line.
const GH: &str = r#"#!/bin/sh
if [ "$1 $2" = "pr merge" ]; then printf '%s\n' "$@" > "$CU_DATA/merge-words"; fi
exec "$0-flow" "$@"
"#;

/// A simulated `sleep`. At the time 300, the other run ends and its lock goes
/// away, if the file `held` is there.
const SLEEP: &str = r#"#!/bin/sh
d=$CU_DATA
c=$(cat "$d/clock" 2>/dev/null || echo 0)
c=$((c + ${1%s}))
echo "$c" > "$d/clock"
if [ "$c" -ge 300 ] && [ -f "$d/held" ]; then
  rm "$d/held" "$CU_PROJECT/.codeumbrella/merge.lock"
fi
"#;

/// A `git` that gives an error for the comparison of the locked folders. Each
/// other command goes to the actual `git`. The file `broken-diff` gets the
/// words of each command with the error.
const BROKEN_DIFF: &str = r#"#!/bin/sh
PATH=${PATH#*:}
export PATH
case " $*" in
  *" diff"*.github*)
    printf '%s\n' "$*" >> "$CU_DATA/broken-diff"
    echo "fatal: a simulated error" >&2
    exit 128
    ;;
esac
exec git "$@"
"#;

/// A `find` that counts `-mmin` as GNU does. GNU compares the age in seconds.
/// The manual of macOS tells that `find` first makes the age a full minute.
/// The `find` of macOS 27.0.1 does not do that, but a different version can.
/// So this command uses a `-mtime` with seconds there. On Linux, the command
/// of the computer is the one of GNU.
const GNU_FIND: &str = r#"#!/bin/sh
[ "$(uname)" = Darwin ] || exec /usr/bin/find "$@"
minutes=
for word do
  shift
  if [ -n "$minutes" ]; then
    count=${word#[+-]}
    word=${word%"$count"}$((count * 60))s
    minutes=
  elif [ "$word" = -mmin ]; then
    word=-mtime
    minutes=yes
  fi
  set -- "$@" "$word"
done
exec /usr/bin/find "$@"
"#;

/// The two types of `find`. The first one is the command of this computer.
const FINDS: [(&str, Option<&str>); 2] = [("own", None), ("GNU", Some(GNU_FIND))];

// ---------------------------------------------------------------------
// The line `Joined code:`
// ---------------------------------------------------------------------

/// The line about the joined code at the PR question, after this problem.
fn joined_line(problem: String) -> String {
    let mut flow = Flow::at_approval();
    flow.new_master("other.txt", "other\n");
    flow.answer_joined(Answer::Problem(problem));
    flow.yes();
    flow.waits_at_approval();
    let last = flow.run.state.last.clone().unwrap().summary;
    last.lines().next().unwrap_or_default().to_owned()
}

#[test]
fn the_line_about_the_joined_code_has_no_character_for_the_direction() {
    let problem = HIDDEN.chars().flat_map(|c| ['a', c, 'b']).collect();
    let want = "a b".repeat(HIDDEN.chars().count());
    assert_eq!(joined_line(problem), format!("Joined code: {want}"));
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn the_line_about_the_joined_code_keeps_usual_text() {
    let line = joined_line(USUAL.to_owned());
    assert_eq!(line, format!("Joined code: {USUAL}"));
}

// ---------------------------------------------------------------------
// The locked files in the joined commit
// ---------------------------------------------------------------------

/// A different run changes the files of master with `change`.
fn on_master(flow: &Flow, change: impl Fn(&Path)) {
    let top = base(flow);
    let copy = top.join("changed-master");
    let from = flow.server.display().to_string();
    let to = copy.display().to_string();
    git(&top, &["clone", "--quiet", &from, &to]);
    change(&copy);
    git(&copy, &["add", "--all", "--force"]);
    git(&copy, &["commit", "--quiet", "-m", "a change"]);
    let words = ["push", "--quiet", "origin", "HEAD:refs/heads/master"];
    git(&copy, &words);
}

/// Master gives the history file the new path `name`. The run changed that
/// file, so git puts the edit of the run into the new path.
fn move_on_master(flow: &Flow, name: &str) {
    on_master(flow, |copy| {
        let path = copy.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::rename(copy.join(HISTORY_FILE), path).unwrap();
    });
}

/// Checks that nothing on GitHub and no record of the run changed. `first` is
/// the commit before the step.
fn nothing_changed(flow: &Flow, first: &str, name: &str) {
    assert_eq!(flow.tip(), first, "{name}");
    assert_eq!(flow.pushed(), first, "{name}");
    assert_eq!(flow.tested(), first, "{name}");
    let clean = flow.run.dir.join("clean");
    assert_eq!(git(&clean, &["rev-parse", BRANCH]), first, "{name}");
}

#[test]
fn an_edit_of_the_run_in_a_locked_folder_does_not_get_into_the_joined_commit() {
    let names = [
        ".github/page.md",
        ".GitHub/page.md",
        ".claude/page.md",
        ".Claude/page.md",
        ".codeumbrella/page.md",
        ".CodeUmbrella/page.md",
    ];
    for name in names {
        let mut flow = Flow::at_approval();
        let first = flow.pushed();
        move_on_master(&flow, name);
        assert!(!flow.alone("join_master"), "{name}: a good result");
        let error = flow.error();
        assert!(error.contains(name), "{name}: {error}");
        nothing_changed(&flow, &first, name);
    }
}

/// With an error of the comparison, the step does not know if a locked file
/// changed. The first change of master has no locked file, so only the error
/// can make the result bad. The second one has the edit of the run.
#[test]
fn an_error_of_the_comparison_of_the_locked_folders_gives_a_bad_result() {
    for name in ["docs/page.md", ".github/page.md"] {
        let mut flow = Flow::at_approval();
        let first = flow.pushed();
        move_on_master(&flow, name);
        flow.tool("git", BROKEN_DIFF);
        assert!(!flow.alone("join_master"), "{name}: a good result");
        let ran = flow.data("broken-diff");
        assert!(!ran.is_empty(), "{name}: no error: {}", flow.error());
        nothing_changed(&flow, &first, name);
    }
}

/// The path of today then finds the edit too, and the run stops for the
/// person.
#[test]
fn an_edit_of_the_run_in_a_locked_folder_stops_the_run_before_the_merge() {
    let mut flow = Flow::at_approval();
    move_on_master(&flow, ".github/page.md");
    flow.yes();
    flow.stopped_at("no_locked_files");
    let guard = AGAIN.iter().position(|n| *n == "no_locked_files");
    let mut path = vec![pair("same_master", false), pair("join_master", false)];
    path.extend(good(&AGAIN[..guard.unwrap()]));
    path.push(pair("no_locked_files", false));
    assert_eq!(flow.after_yes(), path);
    assert_eq!(flow.merge_calls(), 0);
    flow.wrote_nothing();
}

/// This test is good before the work too. It is a guard of today. A change of
/// a locked file that master made is not a change of the run.
#[test]
fn a_change_of_master_in_a_locked_folder_gets_into_the_joined_commit() {
    let mut flow = Flow::at_approval();
    let first = flow.pushed();
    on_master(&flow, |copy| {
        fs::create_dir_all(copy.join(".github")).unwrap();
        fs::write(copy.join(".github/ci.yml"), "a check\n").unwrap();
    });
    assert!(flow.alone("join_master"), "{}", flow.run.state.note);
    assert_ne!(flow.pushed(), first);
    assert_eq!(flow.tip(), flow.pushed());
}

/// This test is good before the work too. It is a guard of today. Only the
/// three folders at the top of the project are locked.
#[test]
fn a_new_path_that_is_not_locked_gets_into_the_joined_commit() {
    for name in ["docs/.github/page.md", ".github.md"] {
        let mut flow = Flow::at_approval();
        let first = flow.pushed();
        move_on_master(&flow, name);
        assert!(flow.alone("join_master"), "{name}: {}", flow.error());
        assert_ne!(flow.pushed(), first, "{name}");
        assert_eq!(flow.tip(), flow.pushed(), "{name}");
    }
}

// ---------------------------------------------------------------------
// The age of the heartbeat at the lock
// ---------------------------------------------------------------------

/// Makes an empty file with this age in seconds.
fn aged(path: &Path, seconds: u64) {
    let file = fs::File::create(path).unwrap();
    let age = Duration::from_secs(seconds);
    file.set_modified(SystemTime::now() - age).unwrap();
}

/// A run at the PR question. The run `run-2` has the lock of the merge, the
/// status `Running` and a heartbeat with this age in seconds.
fn behind_a_run(find: Option<&str>, seconds: u64) -> Flow {
    let flow = Flow::at_approval();
    if let Some(text) = find {
        flow.tool("find", text);
    }
    flow.tool("sleep", SLEEP);
    let dir = flow.home().join("runs/run-2");
    fs::create_dir_all(&dir).unwrap();
    let state = r#"{"task": "t", "status": "Running"}"#;
    fs::write(dir.join("state.json"), state).unwrap();
    fs::write(lock(&flow), "run-2\n").unwrap();
    aged(&dir.join("alive"), seconds);
    flow
}

/// This test is good before the work too. It checks the simulated command and
/// not the sheet.
#[test]
fn the_simulated_find_counts_the_minutes_as_gnu_does() {
    let dir = common::temp_folder("find");
    let find = common::put_tool(&dir, "find", GNU_FIND);
    let file = dir.join("alive");
    aged(&file, 150);
    let rows = [("-3", true), ("+2", true), ("-2", false), ("+3", false)];
    for (limit, want) in rows {
        let mut command = Command::new(&find);
        command.arg(&file).args(["-prune", "-mmin", limit]);
        let out = command.output().unwrap();
        assert!(out.status.success(), "{limit}: {out:?}");
        assert_eq!(!out.stdout.is_empty(), want, "{limit}: {out:?}");
    }
}

#[test]
fn a_heartbeat_of_more_than_two_minutes_is_a_dead_run_with_each_find() {
    for (name, find) in FINDS {
        let mut flow = behind_a_run(find, 125);
        flow.yes();
        let error = stopped(&flow);
        assert!(error.contains("run that does not work"), "{name}: {error}");
        assert!(clock(&flow) <= 120, "{name}: {}", clock(&flow));
        assert_eq!(lock_text(&flow).as_deref(), Some("run-2\n"), "{name}");
    }
}

/// This test is good before the work too. It is a guard of today. The run
/// waits until the other run ends, and then it merges.
#[test]
fn a_heartbeat_of_less_than_two_minutes_is_a_working_run_with_each_find() {
    for (name, find) in FINDS {
        let mut flow = behind_a_run(find, 70);
        flow.put("held", "on");
        flow.yes();
        merged(&flow);
        assert!(clock(&flow) >= 300, "{name}: {}", clock(&flow));
    }
}

// ---------------------------------------------------------------------
// The body of the merge commit
// ---------------------------------------------------------------------

/// The step `merge_goal` has the same commands, as a test in `conductor.rs`
/// shows.
#[test]
fn the_merge_commit_gets_a_body_with_no_text_of_a_worker() {
    let mut flow = Flow::at_approval();
    let usual = fs::read_to_string(base(&flow).join("bin/gh")).unwrap();
    flow.tool("gh-flow", &usual);
    flow.tool("gh", GH);
    flow.yes();
    merged(&flow);
    let text = flow.data("merge-words");
    let words: Vec<&str> = text.lines().collect();
    let at = words.iter().position(|w| *w == "--body");
    let at = at.unwrap_or_else(|| panic!("no --body: {words:?}"));
    assert_eq!(words.get(at + 1), Some(&BODY), "{words:?}");
    let bodies = words.iter().filter(|w| w.starts_with("--body"));
    assert_eq!(bodies.count(), 1, "{words:?}");
}

/// The exit status and the error of one step of the default sheet.
fn runs(flow: &Flow, name: &str) -> (Option<i32>, String) {
    let sheet = common::default_sheet();
    let step = sheet.step(name).unwrap();
    let [words] = &step.run[..] else {
        panic!("not one command: {:?}", step.run);
    };
    let own = |word: &String| word.replace("{run}", "run-1");
    let words: Vec<String> = words.iter().map(own).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]);
    command.current_dir(flow.home().parent().unwrap());
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = common::output(&mut command);
    let error = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code(), error)
}

/// A run in which each of the two steps writes in the work copy. The project
/// folder has the run branch too, so git gives no other refusal when it goes
/// up to that folder.
fn before_a_write() -> Flow {
    let flow = Flow::at_approval();
    let work = flow.run.dir.join("work");
    let home = flow.home();
    let project = home.parent().unwrap();
    let from = work.display().to_string();
    git(project, &["fetch", "--quiet", &from, BRANCH]);
    git(project, &["update-ref", BRANCH, "FETCH_HEAD"]);
    git(project, &["symbolic-ref", "HEAD", BRANCH]);
    flow.set_version("# two-texts\nexit 0\n");
    let head = git(&work, &["rev-parse", "HEAD"]);
    let record = flow.run.dir.join("two-texts");
    fs::write(record, format!("{head}\n")).unwrap();
    let path = flow.run.dir.join("log.jsonl");
    let proof = "Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2";
    let line = serde_json::json!({"step": "fix_merge", "ok": false, "summary": proof});
    let log = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{log}{line}\n")).unwrap();
    flow
}

/// The two steps stop with the exit status 2 and name `path`. Each error has
/// `next` too. The folder `.git` of the project keeps each file with the same
/// text.
fn the_look_stops(flow: &Flow, path: &str, next: &str) {
    let folder = flow.home().parent().unwrap().join(".git");
    let listing = || {
        let mut command = Command::new("find");
        command
            .arg(&folder)
            .args(["-type", "f", "-exec", "cksum", "{}", "+"]);
        let out = common::output(&mut command);
        assert!(out.status.success(), "{out:?}");
        let mut lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_owned)
            .collect();
        lines.sort();
        lines
    };
    let before = listing();
    for step in ["take_master", "look_for_outdated_test"] {
        let (code, error) = runs(flow, step);
        assert_eq!(code, Some(2), "{step}: {error}");
        for part in [path, next] {
            assert!(error.contains(part), "{step}: no {part}: {error}");
        }
        assert!(listing() == before, "{step}: a file changed: {error}");
    }
}

/// The next step that each error of the look has.
const NEXT: &str = "Start the task again in a new run.";

#[test]
fn a_git_folder_with_no_head_writes_nothing_into_the_project() {
    let flow = before_a_write();
    fs::remove_file(flow.run.dir.join("work/.git/HEAD")).unwrap();
    the_look_stops(&flow, "runs/run-1/work/.git ", NEXT);
}

#[test]
fn a_work_copy_with_no_git_folder_stops_the_two_steps() {
    let flow = before_a_write();
    let folder = flow.run.dir.join("work/.git");
    fs::rename(folder, flow.run.dir.join("gone")).unwrap();
    the_look_stops(&flow, "runs/run-1/work/.git ", NEXT);
}

#[test]
fn a_work_copy_that_is_a_link_stops_the_two_steps() {
    let flow = before_a_write();
    let work = flow.run.dir.join("work");
    let moved = flow.run.dir.join("moved");
    fs::rename(&work, &moved).unwrap();
    symlink(&moved, &work).unwrap();
    the_look_stops(&flow, "runs/run-1/work ", NEXT);
}

/// Git itself cannot read a folder `commondir`, so it stops each step before
/// the look.
#[test]
fn a_folder_commondir_stops_the_two_steps() {
    let flow = before_a_write();
    fs::create_dir(flow.run.dir.join("work/.git/commondir")).unwrap();
    the_look_stops(&flow, "runs/run-1/work/.git/commondir", "");
}

#[test]
fn a_link_to_a_path_that_is_not_there_stops_the_two_steps() {
    let flow = before_a_write();
    let link = flow.run.dir.join("work/.git/refs/heads/gone");
    symlink(flow.run.dir.join("no-such-path"), link).unwrap();
    the_look_stops(&flow, "runs/run-1/work/.git/refs/heads/gone", NEXT);
}
