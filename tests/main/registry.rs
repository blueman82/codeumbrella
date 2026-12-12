//! Tests of the list of projects: the file `codeumbrella/projects` in the
//! config folder of the person. No Claude, no Codex and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;
use std::{env, fs, thread};

/// A sheet with one question, so a run stops at once.
const SHEET: &str = "start: ask\nsteps:\n  ask: {type: person}\n";

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "a task"];

/// The words of `run --next` with no check of the free space.
const NEXT: [&str; 4] = ["--min-free-gb", "0", "run", "--next"];

/// The list file in a config folder.
const LIST: &str = "codeumbrella/projects";

/// The start of each error line of the list.
const PREFIX: &str = "cannot add the project to the list:";

/// Line ends of a reader of lines, and other control characters.
const BAD: &str = "\n\r\t\u{b}\u{c}\u{1c}\u{1d}\u{1e}\u{7f}\u{85}\u{2028}\u{2029}";

/// Test files where the own temp folder is only for `clean` or
/// `requeue`. These two commands do not write the list.
const NO_LIST: [&str; 2] = ["events.rs", "requeue.rs"];

/// A test file where each start of the command sets the two folders.
const ALL_STARTS: &str = "init_update.rs";

/// Test files that must have a checked start.
const KNOWN: [&str; 4] = [
    "disk_space.rs",
    "init_update.rs",
    "registry.rs",
    "ste_check.rs",
];

/// A new empty test folder, with its full path.
fn test() -> common::TempDir {
    common::temp_folder("registry")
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

/// The built command in `cwd`. Its temp folder is `temp`.
/// Its config folder is `dir/config`, and its home is `dir/home`.
fn command(dir: &Path, cwd: &Path, temp: &Path, args: &[&str]) -> Command {
    fs::create_dir_all(temp).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(cwd);
    muninn_first(&mut command, dir);
    command.env("TMPDIR", temp);
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("HOME", dir.join("home"));
    command.env_remove("CLAUDE_CODE_TMPDIR");
    command
}

/// The built command in `cwd`, with `dir/tmp` as its temp folder.
fn cu(dir: &Path, cwd: &Path, args: &[&str]) -> Output {
    let temp = dir.join("tmp");
    command(dir, cwd, &temp, args).output().unwrap()
}

/// Starts `init` in `cwd` with its output in pipes.
fn spawn_init(dir: &Path, cwd: &Path) -> std::process::Child {
    let temp = dir.join("tmp");
    let mut c = command(dir, cwd, &temp, &["init"]);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    c.spawn().unwrap()
}

fn all(o: &Output) -> String {
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    format!("{stdout}{stderr}")
}

/// Fails if the command did not end well.
fn good(o: &Output) {
    assert!(o.status.success(), "{}", all(o));
}

/// The list file of the config folder `dir/config`.
fn list(dir: &Path) -> PathBuf {
    dir.join("config").join(LIST)
}

/// The lines of a list file. A file that is not there has none.
fn lines(path: &Path) -> Vec<String> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// The text of a path.
fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

/// Puts the sheet of one question into the project `path`.
fn sheet(path: &Path) {
    let file = path.join(".codeumbrella/graph.yaml");
    fs::write(file, SHEET).unwrap();
}

/// Makes the folder `dir/<name>`, runs `init` in it and puts in the
/// sheet of one question. It gives the full path of the project.
fn project(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    fs::create_dir_all(&path).unwrap();
    let path = fs::canonicalize(&path).unwrap();
    good(&cu(dir, &path, &["init"]));
    sheet(&path);
    path
}

/// The status in the notebook of the run that `o` started.
fn status(path: &Path, o: &Output) -> Value {
    let out = String::from_utf8_lossy(&o.stdout);
    let line = out.lines().find(|l| l.starts_with("Run:"));
    let line = line.unwrap_or_else(|| panic!("no line Run:\n{}", all(o)));
    let id = line["Run:".len()..].trim();
    let runs = path.join(".codeumbrella/runs");
    let file = runs.join(id).join("state.json");
    let state = fs::read_to_string(file).unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    state["status"].clone()
}

/// The stderr lines of `o` that start with the error prefix.
fn errors(o: &Output) -> Vec<String> {
    let stderr = String::from_utf8_lossy(&o.stderr);
    let found = stderr.lines().filter(|l| l.starts_with(PREFIX));
    found.map(str::to_owned).collect()
}

/// Fails if `o` has not one error line with `path` after the prefix.
/// It also fails if a second stderr line names `path`.
fn one_error_for(o: &Output, path: &Path) {
    let found = errors(o);
    assert_eq!(found.len(), 1, "{}", all(o));
    let name = text(path);
    let start = format!("{PREFIX} {name}:");
    assert!(found[0].starts_with(&start), "{}", all(o));
    let stderr = String::from_utf8_lossy(&o.stderr);
    let named = stderr.lines().filter(|l| l.contains(&name));
    assert_eq!(named.count(), 1, "{}", all(o));
}

/// Fails if the command wrote a list file or a config folder.
fn nothing_written(dir: &Path, path: &Path) {
    assert!(!list(dir).exists());
    assert!(!dir.join("home/.config").exists());
    assert!(!path.join(".config").exists());
    assert!(!path.join("codeumbrella").exists());
    assert!(!path.join("rel").exists());
}

/// Runs `init` in a new project `dir/other`, out of the temp folder.
/// Fails if the list then holds anything other than that one line.
/// Thus a skip test shows that the command keeps the list at all.
fn only_the_other_project_is_listed(dir: &Path) {
    let other = project(dir, "other");
    assert_eq!(lines(&list(dir)), [text(&other)]);
}

#[test]
fn init_adds_the_full_path_of_the_project() {
    let dir = test();
    let path = project(&dir, "proj");
    let want = format!("{}\n", text(&path));
    assert_eq!(fs::read_to_string(list(&dir)).unwrap(), want);
}

#[test]
fn init_update_adds_the_project() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    good(&cu(&dir, &path, &["init", "--update"]));
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn run_adds_the_project() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    let o = cu(&dir, &path, &RUN);
    good(&o);
    assert_eq!(status(&path, &o), "Waiting", "{}", all(&o));
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn run_next_adds_the_project() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    let queue = path.join(".codeumbrella/queue");
    fs::create_dir_all(&queue).unwrap();
    let task = queue.join("01 task.txt");
    fs::write(task, "Do a thing.\n").unwrap();
    let o = cu(&dir, &path, &NEXT);
    good(&o);
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn a_refused_run_adds_nothing() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    // The queue is empty, so `run --next` starts no run.
    let o = cu(&dir, &path, &NEXT);
    assert!(!o.status.success(), "{}", all(&o));
    assert!(!list(&dir).exists(), "{}", all(&o));
}

#[test]
fn a_run_with_a_bad_sheet_adds_nothing() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    let file = path.join(".codeumbrella/graph.yaml");
    fs::write(file, "start: [\n").unwrap();
    let o = cu(&dir, &path, &RUN);
    assert!(!o.status.success(), "{}", all(&o));
    assert!(!list(&dir).exists(), "{}", all(&o));
}

#[test]
fn a_failed_init_update_adds_nothing() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    // The copy, the sheet and the default differ, so the update starts git.
    let copy = path.join(".codeumbrella/defaults/graph.yaml");
    fs::write(copy, "x\n").unwrap();
    // An empty folder as the only path, so the command finds no `git`.
    let empty = dir.join("no-tools");
    fs::create_dir_all(&empty).unwrap();
    let temp = dir.join("tmp");
    let mut c = command(&dir, &path, &temp, &["init", "--update"]);
    c.env("PATH", &empty);
    let o = c.output().unwrap();
    assert!(!o.status.success(), "{}", all(&o));
    assert!(!list(&dir).exists(), "{}", all(&o));
}

#[test]
fn a_second_run_adds_no_second_line() {
    let dir = test();
    let path = project(&dir, "proj");
    good(&cu(&dir, &path, &RUN));
    good(&cu(&dir, &path, &RUN));
    good(&cu(&dir, &path, &["init"]));
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn the_other_lines_of_the_list_stay() {
    let dir = test();
    let path = project(&dir, "proj");
    // No line end at the end of the file.
    fs::write(list(&dir), "/a/one\n/b/two").unwrap();
    good(&cu(&dir, &path, &RUN));
    let want = text(&path);
    let found = lines(&list(&dir));
    assert_eq!(found, ["/a/one", "/b/two", want.as_str()]);
}

#[test]
fn a_line_that_only_starts_with_the_path_is_no_match() {
    let dir = test();
    let path = project(&dir, "proj");
    let longer = format!("{}/old", text(&path));
    fs::write(list(&dir), format!("{longer}\n")).unwrap();
    good(&cu(&dir, &path, &RUN));
    let want = text(&path);
    let found = lines(&list(&dir));
    assert_eq!(found, [longer.as_str(), want.as_str()]);
}

#[test]
fn two_projects_get_two_lines() {
    let dir = test();
    let first = project(&dir, "one");
    let second = project(&dir, "two");
    let found = lines(&list(&dir));
    assert_eq!(found, [text(&first), text(&second)]);
}

#[test]
fn a_project_under_the_temp_folder_is_skipped() {
    let dir = test();
    let path = dir.join("proj");
    fs::create_dir_all(&path).unwrap();
    // The temp folder of the command is the parent of the project.
    let o = command(&dir, &path, &dir, &["init"]).output().unwrap();
    good(&o);
    sheet(&path);
    let o = command(&dir, &path, &dir, &RUN).output().unwrap();
    good(&o);
    assert!(!list(&dir).exists(), "{:?}", lines(&list(&dir)));
    only_the_other_project_is_listed(&dir);
}

#[test]
fn a_temp_project_with_no_home_gives_no_output() {
    let dir = test();
    let path = dir.join("proj");
    fs::create_dir_all(&path).unwrap();
    // The temp folder of the command is the parent of the project.
    let mut c = command(&dir, &path, &dir, &["init"]);
    c.env_remove("HOME").env_remove("XDG_CONFIG_HOME");
    let o = c.output().unwrap();
    good(&o);
    // The skip comes before the check of the two values.
    assert!(o.stderr.is_empty(), "{}", all(&o));
    nothing_written(&dir, &path);
}

#[test]
fn a_temp_folder_given_with_a_link_also_skips() {
    let dir = test();
    let path = dir.join("proj");
    fs::create_dir_all(&path).unwrap();
    let link = dir.join("link");
    symlink(&dir, &link).unwrap();
    let o = command(&dir, &path, &link, &["init"]).output().unwrap();
    good(&o);
    assert!(!list(&dir).exists(), "{:?}", lines(&list(&dir)));
    only_the_other_project_is_listed(&dir);
}

#[test]
fn a_name_that_only_starts_like_the_temp_folder_is_added() {
    let dir = test();
    let path = dir.join("t2");
    fs::create_dir_all(&path).unwrap();
    let temp = dir.join("t");
    let o = command(&dir, &path, &temp, &["init"]).output().unwrap();
    good(&o);
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn xdg_config_home_is_used() {
    let dir = test();
    let path = project(&dir, "proj");
    let file = dir.join("config/codeumbrella/projects");
    assert_eq!(lines(&file), [text(&path)]);
    // The helper sets `HOME` to `dir/home`, so this file can be there.
    let home = dir.join("home/.config").join(LIST);
    assert!(!home.exists());
}

#[test]
fn home_is_used_with_no_xdg_config_home() {
    let dir = test();
    let path = project(&dir, "proj");
    let temp = dir.join("tmp");
    let mut c = command(&dir, &path, &temp, &RUN);
    c.env_remove("XDG_CONFIG_HOME");
    good(&c.output().unwrap());
    let file = dir.join("home/.config").join(LIST);
    assert_eq!(lines(&file), [text(&path)]);
}

#[test]
fn an_empty_xdg_config_home_counts_as_not_set() {
    let dir = test();
    let path = project(&dir, "proj");
    let temp = dir.join("tmp");
    let mut c = command(&dir, &path, &temp, &RUN);
    c.env("XDG_CONFIG_HOME", "");
    good(&c.output().unwrap());
    let file = dir.join("home/.config").join(LIST);
    assert_eq!(lines(&file), [text(&path)]);
}

#[test]
fn no_home_and_no_xdg_config_home_give_one_error_line() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    let temp = dir.join("tmp");
    let mut c = command(&dir, &path, &temp, &["init"]);
    c.env_remove("HOME").env_remove("XDG_CONFIG_HOME");
    let o = c.output().unwrap();
    good(&o);
    assert_eq!(errors(&o).len(), 1, "{}", all(&o));
    let mut c = command(&dir, &path, &temp, &["init"]);
    c.env_remove("HOME").env("XDG_CONFIG_HOME", "");
    let o = c.output().unwrap();
    good(&o);
    assert_eq!(errors(&o).len(), 1, "{}", all(&o));
    nothing_written(&dir, &path);
}

#[test]
fn a_relative_xdg_config_home_gives_one_error_line() {
    let dir = test();
    let path = project(&dir, "proj");
    fs::remove_file(list(&dir)).unwrap();
    let temp = dir.join("tmp");
    let mut c = command(&dir, &path, &temp, &RUN);
    c.env("XDG_CONFIG_HOME", "rel");
    let o = c.output().unwrap();
    good(&o);
    assert_eq!(status(&path, &o), "Waiting", "{}", all(&o));
    assert_eq!(errors(&o).len(), 1, "{}", all(&o));
    nothing_written(&dir, &path);
}

#[test]
fn a_failed_write_does_not_stop_a_run() {
    let dir = test();
    let path = project(&dir, "proj");
    let config = dir.join("config");
    fs::remove_dir_all(&config).unwrap();
    // A plain file where the config folder must be.
    fs::write(&config, "a file").unwrap();
    let o = cu(&dir, &path, &RUN);
    good(&o);
    assert_eq!(status(&path, &o), "Waiting", "{}", all(&o));
    one_error_for(&o, &config.join("codeumbrella"));
    assert_eq!(fs::read_to_string(&config).unwrap(), "a file");
}

#[test]
fn a_failed_write_does_not_stop_init() {
    let dir = test();
    let path = project(&dir, "proj");
    let file = list(&dir);
    fs::remove_file(&file).unwrap();
    // A folder where the list file must be.
    fs::create_dir(&file).unwrap();
    let o = cu(&dir, &path, &["init"]);
    good(&o);
    one_error_for(&o, &file);
    assert!(file.is_dir());
}

#[test]
fn a_path_with_a_control_character_is_not_added() {
    let dir = test();
    let file = list(&dir);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "/a/one\n").unwrap();
    // The list has `\r` and each other character of `BAD`.
    for (n, c) in BAD.chars().enumerate() {
        let path = dir.join(format!("p{n}{c}x"));
        fs::create_dir_all(&path).unwrap();
        let o = cu(&dir, &path, &["init"]);
        good(&o);
        one_error_for(&o, &file);
        let found = fs::read_to_string(&file).unwrap();
        assert_eq!(found, "/a/one\n", "{c:?}");
    }
    let other = project(&dir, "other");
    let want = text(&other);
    assert_eq!(lines(&file), ["/a/one", want.as_str()]);
}

#[test]
fn a_path_that_is_not_utf8_is_not_added() {
    let dir = test();
    let name = OsStr::from_bytes(b"pro\xffj");
    let path = dir.join(name);
    // A Mac refuses such a name. Then this test has no work.
    if fs::create_dir(&path).is_err() {
        return;
    }
    let o = cu(&dir, &path, &["init"]);
    good(&o);
    one_error_for(&o, &list(&dir));
    only_the_other_project_is_listed(&dir);
}

#[test]
fn commands_at_the_same_time_keep_each_line() {
    let dir = test();
    let mut paths = Vec::new();
    for n in 0..16 {
        let path = dir.join(format!("p{n:02}"));
        fs::create_dir_all(&path).unwrap();
        paths.push(fs::canonicalize(&path).unwrap());
    }
    // All commands start before the first one ends.
    let children: Vec<_> = paths.iter().map(|p| spawn_init(&dir, p)).collect();
    for child in children {
        good(&child.wait_with_output().unwrap());
    }
    let mut found = lines(&list(&dir));
    found.sort();
    let want: Vec<String> = paths.iter().map(PathBuf::as_path).map(text).collect();
    assert_eq!(found, want);
}

#[test]
fn eight_commands_in_one_project_give_one_line() {
    let dir = test();
    let path = project(&dir, "proj");
    // The test makes the list empty and locks it.
    let file = fs::File::create(list(&dir)).unwrap();
    file.lock().unwrap();
    let mut children: Vec<_> = (0..8).map(|_| spawn_init(&dir, &path)).collect();
    // Each command now waits for the lock of the test.
    thread::sleep(Duration::from_secs(2));
    for child in &mut children {
        let state = child.try_wait().unwrap();
        assert!(state.is_none(), "a command ended with no lock: {state:?}");
    }
    let before = fs::read_to_string(list(&dir)).unwrap();
    assert_eq!(before, "", "a command wrote with no lock");
    file.unlock().unwrap();
    for child in children {
        good(&child.wait_with_output().unwrap());
    }
    assert_eq!(lines(&list(&dir)), [text(&path)]);
}

#[test]
fn each_start_with_its_own_temp_folder_sets_the_config_folders() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut checked = Vec::new();
    // The test files are in the area folders of `tests`.
    let areas = fs::read_dir(tests).unwrap().map(|e| e.unwrap().path());
    let files = areas.filter_map(|area| fs::read_dir(area).ok()).flatten();
    for entry in files {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if NO_LIST.contains(&name.as_str()) {
            continue;
        }
        // A folder gives an error here, and it does not count.
        let Ok(code) = fs::read_to_string(&path) else {
            continue;
        };
        // Each part from one top-level `fn` to the next is one function.
        for body in code.split("\nfn ").skip(1) {
            let starts = body.contains("CARGO_BIN_EXE_codeumbrella");
            let own = body.contains("\"TMPDIR\"");
            let checks = starts && (own || name == ALL_STARTS);
            if !checks {
                continue;
            }
            let head = body.lines().next().unwrap_or_default();
            assert!(body.contains("\"XDG_CONFIG_HOME\","), "{name}: {head}");
            assert!(body.contains("\"HOME\","), "{name}: {head}");
            checked.push(name.clone());
        }
    }
    for name in KNOWN {
        assert!(checked.iter().any(|c| c == name), "{name}");
    }
}
