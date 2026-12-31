//! Tests of the names that new tasks get in the queue. The step
//! `queue_follow_ups` and the command of a chat use the same rule. The tests
//! use no AI and no network.
//!
//! With no `python3`, the tests of the chat command print one line and do no
//! more. But with the value `CI` in the environment, they are bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};
use time::OffsetDateTime;

/// The run of the tests.
const ID: &str = "run-1795000000-0007";

/// The paper `follow_ups` of the run `ID`.
const PAPER: &str = ".codeumbrella/runs/run-1795000000-0007/papers/follow_ups";

/// The queue of the project.
const QUEUE: &str = ".codeumbrella/queue";

/// A follow-up task.
const TASK_A: &str = "Make the temp file safe.

Purpose: no user can guess its name.
";

/// A second follow-up task.
const TASK_B: &str = "Refuse a link in the paper.

Purpose: no file of the person goes into the queue.
";

/// The text of each task that waits in the queue.
const WAITS: &str = "a task that waits";

/// The last name of a queue, and the name that a new task `a` gets. The two
/// have no `.txt`. `<now>` is the time of the test in UTC. A follow-up task
/// also gets the id of its run, as `with_run` tells.
const NAMES: [(&str, &str); 18] = [
    ("01-a", "<now>-a"),
    ("01-a~run-1794000000-0001-1-a", "<now>-a"),
    ("20200101-000000-000-x", "<now>-a"),
    // A name of today that sorts after the time gives one `~`.
    ("76-one", "~<now>-a"),
    ("90-1231003512-x", "~<now>-a"),
    ("run-1795000000-0001-01-x", "~<now>-a"),
    ("~20200101-000000-000-x", "~<now>-a"),
    ("~hollis-20261231-1", "~~<now>-a"),
    ("ü-last", "ü<now>-a"),
    // The clock went back, or the moment is the same.
    ("20990101-000000-000-x", "20990101-000000-001-a"),
    ("~20990101-000000-000-x", "~20990101-000000-001-a"),
    ("20991231-235959-999-x", "21000101-000000-000-a"),
    ("20960228-235959-999-x", "20960229-000000-000-a"),
    // These are not times.
    ("20990230-000000-000-x", "~<now>-a"),
    ("20991341-000000-000-x", "~<now>-a"),
    ("20990101-246060-000-x", "~<now>-a"),
    ("20990101-x", "~<now>-a"),
    // The last time of the layout has no next one.
    ("99991231-235959-999-x", "~<now>-a"),
];

/// The names of paper files, and the short names in the queue.
const SHORT: [(&str, &str); 5] = [
    ("1-clean-a-stopped-run.txt", "clean-a-stopped-run"),
    ("2-Make_the--Page.v2.txt", "make-the-page-v2"),
    ("3.txt", "3"),
    ("1-.txt", "task"),
    ("1-__.txt", "task"),
];

/// A simulated tool. Before its first move into the queue, a different run
/// puts a file with the same name there.
const OTHER_FIRST: &str = r#"#!/bin/sh
for to in "$@"; do :; done
case "$to" in
*.codeumbrella/queue/?*)
  if [ ! -e "$CU_DATA/done" ]; then
    : > "$CU_DATA/done"
    echo other > "$to"
  fi ;;
esac
exec /bin/TOOL "$@"
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A new empty folder. The path is the full one: on a Mac,
/// `/private/var/...` and not `/var/...`.
fn folder() -> common::TempDir {
    common::temp_folder("qnames")
}

/// A folder with the tasks that wait in the queue, and with the files of
/// the paper `follow_ups` of the run `ID`.
fn place(queue: &[&str], paper: &[(&str, &str)]) -> common::TempDir {
    let dir = folder();
    fs::create_dir_all(dir.join(PAPER)).unwrap();
    fs::create_dir_all(dir.join(QUEUE)).unwrap();
    for name in queue {
        fs::write(dir.join(QUEUE).join(name), WAITS).unwrap();
    }
    for (name, text) in paper {
        fs::write(dir.join(PAPER).join(name), text).unwrap();
    }
    common::merge_record(&dir.join(".codeumbrella/runs").join(ID));
    dir
}

/// Runs the commands of `queue_follow_ups` in `dir`, as the supervisor
/// does. Each pair of `vars` goes into the environment. `false` means a
/// bad result.
fn queue_step(dir: &Path, vars: &[(&str, &str)]) -> bool {
    let graph = common::default_sheet();
    let step = graph.step("queue_follow_ups").unwrap();
    for words in &step.run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        command.env_remove("LC_ALL").env_remove("LC_COLLATE");
        command.envs(vars.iter().copied());
        if !command.output().unwrap().status.success() {
            return false;
        }
    }
    true
}

/// A chat adds the task `TASK_A` with the short name `a`. `None` means that
/// the computer has no `python3`.
fn chat_adds(dir: &Path) -> Option<Output> {
    let task = dir.join("task.txt");
    fs::write(&task, TASK_A).unwrap();
    let tool = root().join("monitoring/hollis/queue_names.py");
    let mut command = Command::new("python3");
    command.arg("-B").arg(tool).arg("add").arg(dir).arg("a");
    command.stdin(File::open(task).unwrap());
    match command.output() {
        Ok(out) => Some(out),
        Err(e) if env::var_os("CI").is_none() => {
            writeln!(io::stderr(), "skipped: no python3: {e}").ok();
            None
        }
        Err(e) => panic!("no python3: {e}"),
    }
}

/// The names of the entries of the queue, in byte sequence.
fn queue_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir.join(QUEUE)).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

/// The names of the queue that are not in `before`, in byte sequence.
fn added(dir: &Path, before: &[String]) -> Vec<String> {
    let mut names = queue_names(dir);
    names.retain(|n| !before.contains(n));
    names
}

/// The text of a file of the queue.
fn read(dir: &Path, name: &str) -> String {
    let path = dir.join(QUEUE).join(name);
    let found = fs::read_to_string(&path);
    found.unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// Each task that waited in the queue stays with its text.
fn assert_kept(dir: &Path, before: &[String]) {
    for name in before {
        assert_eq!(read(dir, name), WAITS, "{name}");
    }
}

/// The one new name of the queue. It sorts after each name of `before`, by
/// bytes, and its file has the full text of `TASK_A`.
fn one_new(dir: &Path, before: &[String]) -> String {
    let new = added(dir, before);
    assert_eq!(new.len(), 1, "{new:?}");
    let name = &new[0];
    for earlier in before {
        let last = name.as_bytes() > earlier.as_bytes();
        assert!(last, "{name} does not sort after {earlier}");
    }
    assert_kept(dir, before);
    assert_eq!(read(dir, name), TASK_A);
    name.clone()
}

/// Runs the step with one paper file `1-a.txt` and the queue `queue`.
/// Gives the new name of the queue.
fn one_new_name(queue: &[&str], vars: &[(&str, &str)]) -> String {
    let dir = place(queue, &[("1-a.txt", TASK_A)]);
    let before = queue_names(&dir);
    let good = queue_step(&dir, vars);
    assert!(good, "{queue:?}: the step must be good");
    one_new(&dir, &before)
}

/// The name that a chat gets for the same task and the same queue.
fn one_chat_name(queue: &[&str]) -> Option<String> {
    let dir = place(queue, &[]);
    let before = queue_names(&dir);
    let out = chat_adds(&dir)?;
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{queue:?}: {error}");
    Some(one_new(&dir, &before))
}

/// The time of this moment in UTC, with the layout of a queue name.
fn moment() -> String {
    let now = OffsetDateTime::now_utc();
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}-{:03}",
        now.year(),
        u8::from(now.month()),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
        now.millisecond()
    )
}

/// The name with `<now>` in the position of a time from `from` to `to`.
fn shape(name: &str, from: &str, to: &str) -> String {
    let start = name.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
    let end = start + from.len();
    let Some(at) = name.get(start..end) else {
        return name.to_owned();
    };
    if !(from..=to).contains(&at) {
        return name.to_owned();
    }
    format!("{}<now>{}", &name[..start], &name[end..])
}

/// The name of a follow-up task. It is `name` with `.` and the id of the run
/// before `.txt`. The dashboard counts the repairs with that id.
fn with_run(name: &str) -> String {
    let start = name.strip_suffix(".txt").unwrap_or(name);
    format!("{start}.{ID}.txt")
}

/// Adds the task to `queue` with the step, and then with the command of a
/// chat. The name of the chat must have the shape `want`. The name of the
/// step must also have the run id.
fn assert_name(queue: &[&str], want: &str) {
    let from = moment();
    let step = one_new_name(queue, &[]);
    let chat = one_chat_name(queue);
    let to = moment();
    let found = shape(&step, &from, &to);
    assert_eq!(found, with_run(want), "{queue:?}: {step}");
    if let Some(chat) = chat {
        let found = shape(&chat, &from, &to);
        assert_eq!(found, want, "{queue:?}: {chat}");
    }
}

#[test]
fn a_new_name_sorts_after_each_last_name() {
    for (last, want) in NAMES {
        let last = format!("{last}.txt");
        assert_name(&["00-first.txt", &last], &format!("{want}.txt"));
    }
}

#[test]
fn a_queue_with_no_usual_file_gives_a_name_too() {
    assert_name(&[], "<now>-a.txt");
    assert_name(&[".first"], "<now>-a.txt");
    // `run --next` also sorts a file with no `.txt`.
    assert_name(&["01-a.txt", "zz"], "~<now>-a.txt");
    assert_name(&["01-a.txt", "~~~b.txt", "ü"], "ü<now>-a.txt");
}

#[test]
fn a_last_name_of_203_characters_gives_a_name_of_usual_length() {
    let last = format!("01-a{}.txt", "x".repeat(195));
    assert_eq!(last.len(), 203);
    assert_name(&["00-first.txt", &last], "<now>-a.txt");
}

#[test]
fn many_runs_give_names_of_the_same_length() {
    let mut queue = vec!["90-1231003512-x.txt".to_owned()];
    let want = with_run("~20261231-003512-104-a.txt").len();
    for _ in 0..5 {
        let names: Vec<&str> = queue.iter().map(String::as_str).collect();
        let name = one_new_name(&names, &[]);
        assert_eq!(name.len(), want, "{name} after {queue:?}");
        queue.push(name);
    }
}

#[test]
fn the_tasks_of_one_paper_keep_their_sequence() {
    let queue = ["01-a.txt", "20990101-000000-000-x.txt"];
    // The first paper file has a name that sorts after the second one.
    let paper = [("1-z.txt", TASK_A), ("2-b.txt", TASK_B)];
    let dir = place(&queue, &paper);
    let before = queue_names(&dir);
    assert!(queue_step(&dir, &[]), "the step must be good");
    let new = added(&dir, &before);
    let want = ["20990101-000000-001-z.txt", "20990101-000000-002-b.txt"];
    assert_eq!(new, want.map(with_run));
    assert_kept(&dir, &before);
    assert_eq!(read(&dir, &new[0]), TASK_A);
    assert_eq!(read(&dir, &new[1]), TASK_B);
}

#[test]
fn a_different_locale_and_time_zone_change_no_name() {
    let vars = [("LANG", "en_IE.UTF-8"), ("TZ", "Asia/Tokyo")];
    let from = moment();
    // By bytes, `~b.txt` is the last name. In that locale, it is `zz.txt`.
    let name = one_new_name(&["01-a.txt", "zz.txt", "~b.txt"], &vars);
    let to = moment();
    let found = shape(&name, &from, &to);
    assert_eq!(found, with_run("~~<now>-a.txt"), "{name}");
}

/// The part of a new name between its time and the id of the run.
fn short_name(paper: &str) -> String {
    let dir = place(&["20990101-000000-000-x.txt"], &[(paper, TASK_A)]);
    let before = queue_names(&dir);
    assert!(queue_step(&dir, &[]), "{paper}: the step must be good");
    let name = one_new(&dir, &before);
    let end = format!(".{ID}.txt");
    let start = name.strip_prefix("20990101-000000-001-");
    let short = start.and_then(|n| n.strip_suffix(end.as_str()));
    short
        .unwrap_or_else(|| panic!("{paper}: {name}"))
        .to_owned()
}

#[test]
fn the_short_name_comes_from_the_paper_file_name() {
    for (paper, want) in SHORT {
        assert_eq!(short_name(paper), want, "{paper}");
    }
    // A short name has 40 characters at the maximum, and no `-` at its end.
    let long = format!("1-{}.txt", "x".repeat(60));
    assert_eq!(short_name(&long), "x".repeat(40));
    let cut = format!("1-{}-bc.txt", "x".repeat(39));
    assert_eq!(short_name(&cut), "x".repeat(39));
}

/// A name of the queue that starts with `count` characters `~`.
fn tildes(count: usize) -> String {
    format!("{}.txt", "~".repeat(count))
}

#[test]
fn the_step_refuses_a_name_above_200_bytes_with_no_change() {
    // 155 + 19 + 1 + 1 + 20 + 4 = 200 bytes, with the run id.
    let last = tildes(155);
    let name = one_new_name(&["01-a.txt", &last], &[]);
    assert_eq!(name.len(), 200, "{name}");

    let last = tildes(156);
    let dir = place(&["01-a.txt", &last], &[("1-a.txt", TASK_A)]);
    let before = queue_names(&dir);
    assert!(!queue_step(&dir, &[]), "the step must refuse");
    assert_eq!(queue_names(&dir), before);
    let copy = dir.join(".codeumbrella/runs").join(ID).join("follow-ups");
    assert!(!copy.exists(), "a refusal comes before the first copy");
    assert_kept(&dir, &before);
}

#[test]
fn the_chat_command_refuses_a_name_above_200_bytes_with_no_change() {
    // 175 + 19 + 1 + 1 + 4 = 200 bytes, with no run id.
    let last = tildes(175);
    if let Some(name) = one_chat_name(&["01-a.txt", &last]) {
        assert_eq!(name.len(), 200, "{name}");
    }

    let last = tildes(176);
    let dir = place(&["01-a.txt", &last], &[]);
    let before = queue_names(&dir);
    if let Some(out) = chat_adds(&dir) {
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(!out.stderr.is_empty(), "no cause");
        assert_eq!(queue_names(&dir), before);
    }
    assert_kept(&dir, &before);
}

#[test]
fn a_file_that_comes_at_the_same_moment_is_not_replaced() {
    let dir = place(&["01-a.txt"], &[("1-a.txt", TASK_A)]);
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for name in ["mv", "ln"] {
        let text = OTHER_FIRST.replace("TOOL", name);
        common::put_tool(&bin, name, &text);
    }
    let data = bin.display().to_string();
    let path = env::var("PATH").unwrap_or_default();
    let path = format!("{data}:{path}");
    let vars = [("CU_DATA", data.as_str()), ("PATH", path.as_str())];
    let before = queue_names(&dir);
    assert!(queue_step(&dir, &vars), "the step must be good");
    assert!(bin.join("done").exists(), "no different file came");
    let new = added(&dir, &before);
    assert_eq!(new.len(), 2, "{new:?}");
    assert_eq!(read(&dir, &new[0]), "other\n", "{new:?}");
    assert_eq!(read(&dir, &new[1]), TASK_A, "{new:?}");
    assert_kept(&dir, &before);
}

#[test]
fn the_fuzz_seed_stays_a_copy_of_the_sheet() {
    let root = root();
    let seed = root.join("fuzz/seeds/fuzz_sheet/graph.example.yaml");
    let sheet = root.join("graph.example.yaml");
    let same = fs::read(seed).unwrap() == fs::read(sheet).unwrap();
    assert!(same, "the fuzz seed is not a copy of the sheet");
}
