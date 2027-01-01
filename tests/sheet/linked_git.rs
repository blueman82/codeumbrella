//! Tests of `take_master` and `look_for_outdated_test` of the default sheet.
//! A worker puts a link into the folder `.git` of its work copy. Git writes
//! through such a link, so the two steps look for links before they write.
//! The git folders are actual ones.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::{Flow, commit, git};
use serde_json::json;
use std::collections::BTreeMap;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The two steps that write with git in the work copy.
const STEPS: [&str; 2] = ["take_master", "look_for_outdated_test"];

/// The branch of the run.
const BRANCH: &str = "refs/heads/codeumbrella/run-1";

/// The ref of master in the work copy.
const MASTER: &str = "refs/remotes/origin/master";

/// The ref of the run branch of the server in the work copy.
const TRACK: &str = "refs/remotes/origin/codeumbrella/run-1";

/// The proof of a builder. The file is in the paper `tests` of the run.
const PROOF: &str = "Outdated test: file.md | one_try | CHANGELOG.md:1 | left: 2";

/// Symbolic links of a worker. Each one has its path in `.git` and its target
/// in the `.git` of a different project.
const LINKS: [(&str, &str); 4] = [
    ("refs/remotes/origin", "refs/heads"),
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

fn work(flow: &Flow) -> PathBuf {
    flow.run.dir.join("work")
}

fn git_folder(flow: &Flow) -> PathBuf {
    work(flow).join(".git")
}

/// A run with a good correction and a proof. Each of the two steps writes the
/// ref of master, because that ref is at a different commit.
fn with_a_correction() -> Flow {
    let flow = Flow::at_approval();
    let work = work(&flow);
    flow.set_version("# two-texts\nexit 0\n");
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

/// The command of a step in the project folder.
fn command(flow: &Flow, name: &str) -> Command {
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
    command
}

fn start(flow: &Flow, name: &str) -> Output {
    common::output(&mut command(flow, name))
}

fn error(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The two steps stop with the exit status 2. The error has the path of
/// `.git` with `bad` at its end. No file of `.git` or of `other` changes.
fn refuses(flow: &Flow, bad: &str, other: &Path) {
    let bad = format!("work/.git{bad}");
    let before = [texts(&git_folder(flow)), texts(other)];
    for step in STEPS {
        let out = start(flow, step);
        let error = error(&out);
        assert_eq!(out.status.code(), Some(2), "{bad}, {step}: {error}");
        assert!(error.contains(&bad), "{step}: no {bad}: {error}");
        let after = [texts(&git_folder(flow)), texts(other)];
        assert!(after == before, "{bad}, {step}: a file changed: {error}");
    }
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
fn a_shared_folder_of_a_worker_stops_the_two_steps() {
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

/// Git writes into `FETCH_HEAD` and `MERGE_MSG` if they are there.
#[test]
fn a_second_hard_link_of_a_ref_or_a_log_stops_the_two_steps() {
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
fn a_git_folder_at_a_different_path_stops_the_two_steps() {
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

/// Git can write into this folder, but no command can list its links.
#[test]
fn a_folder_that_the_look_cannot_read_stops_the_two_steps() {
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
    let mut command = command(&flow, "take_master");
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
fn a_usual_work_copy_is_good_for_the_two_steps() {
    let mut flow = with_a_correction();
    let work = work(&flow);
    let head = git(&work, &["rev-parse", "HEAD"]);
    let (folder, file) = head.split_at(2);
    let object = git_folder(&flow).join("objects").join(folder);
    let twin = base(&flow).join("twin");
    fs::hard_link(object.join(file), twin).unwrap();
    let out = start(&flow, "look_for_outdated_test");
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let path = flow.run.dir.join("default-commit.txt");
    let tip = fs::read_to_string(path).unwrap();
    assert_eq!(git(&work, &["rev-parse", MASTER]), tip.trim());
    assert!(flow.alone("take_master"), "{}", flow.run.state.note);
}
