//! Tests of the five steps of the default sheet that write with git in the
//! work copy after a worker. A worker puts a link into the folder `.git` of its
//! work copy. Git writes through such a link, so each of the steps looks for
//! links before it writes. The git folders are actual ones.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::{Flow, commit, git};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The steps that write with git in the work copy.
const STEPS: [&str; 5] = [
    "mark",
    "copy_tests",
    "take_master",
    "look_for_outdated_test",
    "set_version",
];

/// The steps whose look for links is new.
const NEW: [&str; 3] = ["mark", "copy_tests", "set_version"];

/// The branch of the run.
const BRANCH: &str = "refs/heads/codeumbrella/run-1";

/// The ref of master in the work copy.
const MASTER: &str = "refs/remotes/origin/master";

/// The ref of the run branch of the server in the work copy.
const TRACK: &str = "refs/remotes/origin/codeumbrella/run-1";

/// The ref that the version script of these tests writes.
const VERSION: &str = "refs/codeumbrella/version";

/// The proof of a builder. The file is in the paper `tests` of the run.
const PROOF: &str = "Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2";

/// The end of each error of the look. `status` reads this sentence.
const NEXT: &str = "Start the task again in a new run.";

/// The sentence directly before `NEXT` in each error of the look.
const WALL: &str = "Do not open, change or remove a file through this path.";

/// Words of an instruction to remove the link.
const REMOVALS: [&str; 4] = ["remove", "delete", "unlink", "rm "];

/// The first line of the function that looks for links.
const LOOK: &str = "look_for_links() {";

/// A version script. Its usual start writes a ref in the work copy.
const SCRIPT: &str = r#"# two-texts
[ -z "${2-}" ] || exit 0
git -C "$1" update-ref refs/codeumbrella/version HEAD
"#;

/// Symbolic links of a worker. Each one has its path in `.git` and its target
/// in the `.git` of a different project.
const LINKS: [(&str, &str); 6] = [
    ("refs/remotes/origin", "refs/heads"),
    ("refs/codeumbrella", "refs/heads"),
    ("refs/heads/codeumbrella", "refs/heads"),
    ("logs/refs/remotes/origin", "refs/heads"),
    ("logs", "logs"),
    ("info/exclude", "HEAD"),
];

/// The files of `.git` that must have no second hard link.
const FILES: [&str; 6] = [
    "logs/refs/remotes/origin/master",
    "refs/remotes/origin/master",
    "packed-refs",
    "HEAD",
    "FETCH_HEAD",
    "MERGE_MSG",
];

/// A simulated `git`. It cannot tell if the ref of master is a symbolic ref.
/// For each other command, it starts the actual one.
const GIT: &str = r#"#!/bin/sh
case "$*" in
  *symbolic-ref*" refs/remotes/origin/master") exit 128 ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// The folder with all folders of the test.
fn base(flow: &Flow) -> &Path {
    flow.server.parent().unwrap()
}

fn project(flow: &Flow) -> PathBuf {
    flow.home().parent().unwrap().to_owned()
}

fn work(flow: &Flow) -> PathBuf {
    flow.run.dir.join("work")
}

fn git_folder(flow: &Flow) -> PathBuf {
    work(flow).join(".git")
}

/// A run with a good correction and a proof. `take_master` and
/// `look_for_outdated_test` write the ref of master, because that ref is at a
/// different commit.
fn with_a_correction() -> Flow {
    let flow = Flow::at_approval();
    let work = work(&flow);
    flow.set_version(SCRIPT);
    let head = git(&work, &["rev-parse", "HEAD"]);
    let record = flow.run.dir.join("two-texts");
    fs::write(record, format!("{head}\n")).unwrap();
    let path = flow.run.dir.join("log.jsonl");
    let line = json!({"step": "fix_merge", "ok": false, "summary": PROOF});
    let text = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{text}{line}\n")).unwrap();
    git(&work, &["pack-refs", "--all"]);
    git(&work, &["update-ref", MASTER, "HEAD"]);
    flow
}

/// Makes a different project with one commit. Gives its folder `.git`.
fn second_project(flow: &Flow) -> PathBuf {
    let project = base(flow).join("second");
    fs::create_dir(&project).unwrap();
    git(&project, &["init", "--quiet", "--initial-branch=master"]);
    commit(&project, "file", "one\n");
    let folder = project.join(".git");
    let branch = folder.join("refs/heads/master");
    assert!(branch.is_file(), "no file {}", branch.display());
    folder
}

/// Puts a symbolic link at `path`. A file or a folder there goes away.
fn put_link(target: &Path, path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    if path.is_dir() {
        fs::remove_dir_all(path).unwrap();
    } else if path.exists() {
        fs::remove_file(path).unwrap();
    }
    symlink(target, path).unwrap();
}

/// Each file at `path` or below it, with its text.
fn texts(path: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    if !path.is_dir() {
        return BTreeMap::from([(path.to_owned(), fs::read(path).unwrap())]);
    }
    let entries = fs::read_dir(path).unwrap();
    entries.flat_map(|e| texts(&e.unwrap().path())).collect()
}

/// Copies each file below the folder `from` into the folder `to`.
fn copy_files(from: &Path, to: &Path) {
    for (path, text) in texts(from) {
        let file = to.join(path.strip_prefix(from).unwrap());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
}

/// Runs the commands of a step in the project folder, as the supervisor does.
/// It stops at the first bad one. Gives the output of the last command.
fn start(flow: &Flow, name: &str) -> Output {
    let sheet = common::default_sheet();
    let step = sheet.step(name).unwrap();
    let mut last = None;
    for words in &step.run {
        let own = |word: &String| word.replace("{run}", "run-1");
        let words: Vec<String> = words.iter().map(own).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(project(flow));
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let out = common::output(&mut command);
        let good = out.status.success();
        last = Some(out);
        if !good {
            break;
        }
    }
    last.expect("the step has no command")
}

fn error(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The error ends with `WALL` and the next step. Its other text does not tell
/// the person to remove the link.
fn gives_the_next_step(step: &str, error: &str) {
    let text = error.trim_end().strip_suffix(NEXT);
    let text = text.and_then(|t| t.trim_end().strip_suffix(WALL));
    let text = text.unwrap_or_else(|| panic!("{step}: no next step: {error}"));
    let text = text.to_lowercase();
    for word in REMOVALS {
        assert!(!text.contains(word), "{step}: {word:?} is in: {error}");
    }
}

/// Each of these steps stops with the exit status 2. The error has `bad`, and
/// it ends with the next step. No file of `kept` changes.
fn stops(flow: &Flow, steps: &[&str], bad: &str, kept: &[&Path]) {
    let look = || kept.iter().map(|p| texts(p)).collect::<Vec<_>>();
    let before = look();
    for step in steps {
        let out = start(flow, step);
        let error = error(&out);
        assert_eq!(out.status.code(), Some(2), "{bad}, {step}: {error}");
        assert!(error.contains(bad), "{step}: no {bad}: {error}");
        gives_the_next_step(step, &error);
        assert!(look() == before, "{bad}, {step}: a file changed: {error}");
    }
}

/// All steps stop. The error has the path of `.git` with `bad` at its end. No
/// file of `.git` or of `other` changes.
fn refuses(flow: &Flow, bad: &str, other: &Path) {
    let bad = format!("work/.git{bad}");
    stops(flow, &STEPS, &bad, &[&git_folder(flow), other]);
}

/// With one text, a correction of the look changes all five steps. The sheet
/// gives that text to each step by its name.
#[test]
fn the_five_steps_share_one_text_of_the_look() {
    let sheet = common::default_sheet();
    let shared = |name: &str| -> Vec<String> {
        let words = sheet.step(name).unwrap().run.iter().flatten();
        words.filter(|w| w.contains(LOOK)).cloned().collect()
    };
    let first = shared("take_master");
    assert_eq!(first.len(), 1, "take_master: {first:?}");
    for name in STEPS {
        assert_eq!(shared(name), first, "{name} has a different text");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(root.join("graph.example.yaml")).unwrap();
    let copies = text.lines().filter(|l| l.trim() == LOOK).count();
    assert_eq!(copies, 1, "the sheet has {copies} texts of the look");
}

/// The trial of the no. The log of the symbolic ref is at the position of the
/// branch of a different project, so a removal of the ref removes the branch.
#[test]
fn a_symbolic_ref_with_a_linked_log_removes_no_branch_of_a_project() {
    let flow = with_a_correction();
    let other = second_project(&flow);
    git(&work(&flow), &["symbolic-ref", MASTER, BRANCH]);
    let name = "logs/refs/remotes/origin";
    put_link(&other.join("refs/heads"), &git_folder(&flow).join(name));
    refuses(&flow, &format!("/{name}"), &other);

    // The error must not tell a person to remove the ref through the link.
    let error = error(&start(&flow, "take_master"));
    assert!(!error.contains("symbolic-ref"), "{error}");
}

#[test]
fn a_symbolic_link_in_the_git_folder_changes_no_file_of_a_project() {
    for (name, target) in LINKS {
        let flow = with_a_correction();
        let other = second_project(&flow);
        put_link(&other.join(target), &git_folder(&flow).join(name));
        refuses(&flow, &format!("/{name}"), &other);
    }
}

/// The trial of the attacker. Git reads the path of a shared folder from the
/// file `commondir`. The worker made that folder, and it has a link to the
/// branches of a different project.
#[test]
fn a_shared_folder_of_a_worker_stops_each_step() {
    for name in ["commondir", "COMMONDIR"] {
        let flow = with_a_correction();
        let other = second_project(&flow);
        let folder = git_folder(&flow);
        let shared = base(&flow).join("shared");
        copy_files(&folder, &shared);
        let link = shared.join("refs/remotes/origin");
        put_link(&other.join("refs/heads"), &link);
        let text = format!("{}\n", shared.display());
        fs::write(folder.join(name), text).unwrap();
        // Some disks do not open the second name for `commondir`.
        if folder.join("commondir").exists() {
            refuses(&flow, "/commondir", &other);
        }
    }
}

/// Git itself cannot read a folder `commondir` or an empty file. It then stops
/// before it does a command of the step. The error of the look is about
/// `commondir`, not about the folder that git uses.
#[test]
fn a_commondir_that_git_cannot_read_also_gives_the_next_step() {
    for kind in ["folder", "empty file"] {
        let flow = with_a_correction();
        let folder = git_folder(&flow);
        let path = folder.join("commondir");
        if kind == "folder" {
            fs::create_dir(path).unwrap();
        } else {
            fs::write(path, "").unwrap();
        }
        stops(&flow, &STEPS, "work/.git/commondir", &[&folder]);
        // The error of git itself also has that path.
        for step in STEPS {
            let error = error(&start(&flow, step));
            let late = error.contains("is not the folder");
            assert!(!late, "{kind}, {step}: {error}");
        }
    }
}

/// Git writes into `FETCH_HEAD` and `MERGE_MSG` if they are there.
#[test]
fn a_second_hard_link_of_a_ref_or_a_log_stops_each_step() {
    let flow = with_a_correction();
    for name in FILES {
        let path = git_folder(&flow).join(name);
        if !path.exists() {
            fs::write(&path, "one\n").unwrap();
        }
        let twin = base(&flow).join("twin");
        fs::hard_link(&path, &twin).unwrap();
        refuses(&flow, &format!("/{name}"), &twin);
        fs::remove_file(&twin).unwrap();
    }
    let out = start(&flow, "look_for_outdated_test");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
}

/// The folder `.git` has a different path. The work copy has a link to it, or
/// a file with its path.
#[test]
fn a_git_folder_at_a_different_path_stops_each_step() {
    let flow = with_a_correction();
    let path = git_folder(&flow);
    let moved = base(&flow).join("moved");
    fs::rename(&path, &moved).unwrap();
    symlink(&moved, &path).unwrap();
    refuses(&flow, "", &moved);
    fs::remove_file(&path).unwrap();
    fs::write(&path, format!("gitdir: {}\n", moved.display())).unwrap();
    refuses(&flow, "", &moved);
}

/// Git goes up to the project folder when the work copy has no usable folder
/// `.git`. Then it writes there. `merge_walls.rs` tests the other two steps.
#[test]
fn with_no_usable_git_folder_the_new_steps_write_nothing_into_the_project() {
    for name in [".git", ".git/HEAD"] {
        let flow = with_a_correction();
        let gone = flow.run.dir.join("gone");
        fs::rename(work(&flow).join(name), gone).unwrap();
        let home = project(&flow).join(".git");
        stops(&flow, &NEW, "run-1/work/.git is not", &[&home]);
    }
}

/// With no folder `.git`, git reads the config of the project. `copy_tests`
/// must not give a name of that config as the error.
#[test]
fn with_no_git_folder_copy_tests_shows_no_config_error_of_the_project() {
    let flow = with_a_correction();
    let home = project(&flow);
    git(&home, &["config", "alias.one", "status"]);
    let gone = flow.run.dir.join("gone");
    fs::rename(git_folder(&flow), gone).unwrap();
    let bad = "run-1/work/.git is not a folder";
    stops(&flow, &["copy_tests"], bad, &[&home.join(".git")]);
}

#[test]
fn a_work_copy_that_is_a_link_stops_the_new_steps() {
    let flow = with_a_correction();
    let moved = base(&flow).join("moved");
    fs::rename(work(&flow), &moved).unwrap();
    symlink(&moved, work(&flow)).unwrap();
    let folder = moved.join(".git");
    let bad = "run-1/work is a symbolic link";
    stops(&flow, &NEW, bad, &[&folder]);
}

/// Git can write into this folder, but no command can list its links.
#[test]
fn a_folder_that_the_look_cannot_read_stops_each_step() {
    let flow = with_a_correction();
    let other = base(&flow).join("other.txt");
    fs::write(&other, "one\n").unwrap();
    let folder = git_folder(&flow).join("logs/refs/remotes/origin");
    put_link(&other, &folder.join("master"));
    let set_mode = |mode| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(&folder, mode).unwrap();
    };
    for step in STEPS {
        set_mode(0o300);
        let out = start(&flow, step);
        set_mode(0o755);
        assert_eq!(out.status.code(), Some(2), "{step}: {out:?}");
        let text = fs::read_to_string(&other).unwrap();
        assert_eq!(text, "one\n", "{step}: {out:?}");
    }
}

/// The look comes before the first write of `mark`, so the record of an
/// earlier yes stays. `copy_tests` keeps no list after a bad result.
#[test]
fn a_refused_step_keeps_the_record_of_the_yes_and_no_list_of_tests() {
    let flow = with_a_correction();
    let other = second_project(&flow);
    let link = git_folder(&flow).join("logs");
    put_link(&other.join("logs"), &link);
    let yes = flow.run.dir.join("said-yes");
    fs::create_dir_all(&yes).unwrap();
    fs::write(yes.join("earlier"), "one\n").unwrap();
    let before = texts(&yes);
    let list = flow.run.dir.join("approved-tests");
    assert!(list.is_file(), "the run has no list");
    for step in ["mark", "copy_tests"] {
        let out = start(&flow, step);
        assert_eq!(out.status.code(), Some(2), "{step}: {out:?}");
    }
    assert!(texts(&yes) == before, "mark changed the record of the yes");
    assert!(!list.exists(), "the list stays after a bad result");
}

/// A task run of a goal sets no version, so the step writes nothing in the
/// work copy. This test is good before the code.
#[test]
fn set_version_does_no_look_in_a_task_run_of_a_goal() {
    let flow = with_a_correction();
    let other = second_project(&flow);
    put_link(&other.join("logs"), &git_folder(&flow).join("logs"));
    let path = flow.run.dir.join("state.json");
    let text = fs::read_to_string(&path).unwrap();
    let mut state: Value = serde_json::from_str(&text).unwrap();
    state["goal"] = json!("run-2");
    fs::write(&path, state.to_string()).unwrap();
    let before = texts(&other);
    let out = start(&flow, "set_version");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(texts(&other) == before, "a file changed: {out:?}");
}

/// The fetch writes the two names. The step removes no ref and starts no
/// fetch, so no file of `.git` changes.
#[test]
fn a_symbolic_ref_at_a_name_of_the_fetch_stops_take_master() {
    let flow = with_a_correction();
    let work = work(&flow);
    for name in [MASTER, TRACK] {
        git(&work, &["symbolic-ref", name, BRANCH]);
        let before = texts(&git_folder(&flow));
        let out = start(&flow, "take_master");
        let error = error(&out);
        assert_eq!(out.status.code(), Some(2), "{name}: {error}");
        assert!(error.contains(name), "no {name}: {error}");
        let after = texts(&git_folder(&flow));
        assert!(after == before, "{name}: a file changed: {error}");
        git(&work, &["symbolic-ref", "--delete", name]);
    }
}

#[test]
fn an_error_of_git_for_a_name_of_the_fetch_stops_take_master() {
    let flow = with_a_correction();
    let tools = common::temp_folder("linked-git");
    common::put_tool(&tools, "git", GIT);
    let before = texts(&git_folder(&flow));
    let mut command = flow.command("take_master");
    let path = env::var("PATH").unwrap();
    command.env("PATH", format!("{}:{path}", tools.display()));
    let out = common::output(&mut command);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let after = texts(&git_folder(&flow));
    assert!(after == before, "a file changed: {out:?}");
}

/// Git itself can give an object a second hard link, in a clone of a folder.
/// This test is good before the code.
#[test]
fn a_usual_work_copy_is_good_for_each_step() {
    let mut flow = with_a_correction();
    let work = work(&flow);
    let head = git(&work, &["rev-parse", "HEAD"]);
    let (folder, file) = head.split_at(2);
    let object = git_folder(&flow).join("objects").join(folder);
    let twin = base(&flow).join("twin");
    fs::hard_link(object.join(file), twin).unwrap();
    for step in ["mark", "copy_tests", "set_version"] {
        let out = start(&flow, step);
        assert_eq!(out.status.code(), Some(0), "{step}: {out:?}");
    }
    // The version script started.
    git(&work, &["rev-parse", "--verify", VERSION]);
    let out = start(&flow, "look_for_outdated_test");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let path = flow.run.dir.join("default-commit.txt");
    let tip = fs::read_to_string(path).unwrap();
    assert_eq!(git(&work, &["rev-parse", MASTER]), tip.trim());
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}
