//! Tests of the script `test-kept`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

/// The value with the factory version.
const VERSION: &str = "CODEUMBRELLA_VERSION";

/// The value with the path of the sheet.
const SHEET: &str = "CODEUMBRELLA_SHEET";

/// The value with the path of the role folder.
const ROLES: &str = "CODEUMBRELLA_ROLES";

/// A task with a test command.
const TASK: &str = "A.\nTest command: cargo test";

/// The files of the factory in `.codeumbrella`, each with its text.
const FILES: [(&str, &str); 5] = [
    ("graph.yaml", "start: one\n"),
    ("roles/builder.claude.json", "{\"a\": 1}\n"),
    ("roles/builder.codex.txt", "{ a = 1 }\n"),
    ("roles/planner.claude.json", "{\"a\": 2}\n"),
    ("roles/builder.md", "rules\n"),
];

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .unwrap();
    assert!(done.success(), "git {args:?}");
}

/// A new run in `top` with `task`. Gives its folder.
fn new_run(top: &Path, id: &str, task: &str) -> PathBuf {
    let run = top.join(".codeumbrella/runs").join(id);
    let work = run.join("work");
    fs::create_dir_all(&work).unwrap();
    git(
        &work,
        &[
            "clone",
            "--quiet",
            &top.join("code").display().to_string(),
            ".",
        ],
    );
    let state = serde_json::json!({ "task": task }).to_string();
    fs::write(run.join("state.json"), state).unwrap();
    run
}

/// Writes the files of the factory into the folder `own`.
fn write_files(own: &Path) {
    fs::create_dir_all(own.join("roles")).unwrap();
    for (name, text) in FILES {
        fs::write(own.join(name), text).unwrap();
    }
}

/// The values that the supervisor gives to the script. The two paths are in
/// the folder `own`.
fn values_of(own: &Path) -> [(&'static str, String); 3] {
    let path = |name: &str| own.join(name).display().to_string();
    [
        (VERSION, "1.0.0".to_owned()),
        (SHEET, path("graph.yaml")),
        (ROLES, path("roles")),
    ]
}

/// `true`: the script lets the run `id` go past `test_before`.
fn kept(top: &Path, id: &str) -> bool {
    kept_with(top, id, &std::env::var("PATH").unwrap())
}

/// As `kept`, with the search path `path` for the script.
fn kept_with(top: &Path, id: &str, path: &str) -> bool {
    let values = values_of(&top.join(".codeumbrella"));
    kept_by(top, id, path, &values)
}

/// As `kept_with`, with only these values from the supervisor.
fn kept_by(top: &Path, id: &str, path: &str, values: &[(&str, String)]) -> bool {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/test-kept");
    let mut command = Command::new(script);
    command.arg(id).current_dir(top).env("PATH", path);
    for name in [VERSION, SHEET, ROLES] {
        command.env_remove(name);
    }
    for (name, value) in values {
        command.env(name, value);
    }
    command.output().unwrap().status.success()
}

fn log(run: &Path, ok: bool) {
    let line = serde_json::json!({ "step": "test_before", "ok": ok }).to_string();
    fs::write(run.join("log.jsonl"), line).unwrap();
}

#[test]
fn only_a_good_result_of_the_same_commit_and_command_is_used_one_time_removed() {
    let top = common::temp_folder("test-kept");
    let code = top.join("code");
    fs::create_dir_all(&code).unwrap();
    write_files(&top.join(".codeumbrella"));
    git(&code, &["init", "--quiet"]);
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    let task = "A.\nTest command: cargo test";

    let first = new_run(&top, "run-1", task);
    assert!(!kept(&top, "run-1"), "no earlier run");
    log(&first, false);
    new_run(&top, "run-2", task);
    assert!(!kept(&top, "run-2"), "a bad result is not kept");
    log(&first, true);
    let third = new_run(&top, "run-3", task);
    assert!(kept(&top, "run-3"));
    // A run that used a result is no source.
    log(&third, true);
    log(&first, false);
    new_run(&top, "run-4", task);
    assert!(!kept(&top, "run-4"));
    log(&first, true);
    new_run(&top, "run-5", "A.\nTest command: cargo test --lib");
    assert!(!kept(&top, "run-5"), "a different command");
    new_run(&top, "run-6", "A.");
    assert!(!kept(&top, "run-6"), "no test command");
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "y"]);
    new_run(&top, "run-7", task);
    assert!(!kept(&top, "run-7"), "a different commit");
}

/// A code folder with one commit, the files of the factory, and a first run
/// with a good result.
fn good_first(top: &Path, task: &str) -> PathBuf {
    let code = top.join("code");
    fs::create_dir_all(&code).unwrap();
    write_files(&top.join(".codeumbrella"));
    git(&code, &["init", "--quiet"]);
    git(&code, &["commit", "--quiet", "--allow-empty", "-m", "x"]);
    let first = new_run(top, "run-1", task);
    assert!(!kept(top, "run-1"));
    log(&first, true);
    first
}

#[test]
fn a_result_older_than_24_hours_is_not_used() {
    let top = common::temp_folder("test-kept-old");
    let task = "A.\nTest command: cargo test";
    let first = good_first(&top, task);
    let key = fs::File::options()
        .write(true)
        .open(first.join("test-kept.key"))
        .unwrap();
    let hours = |n: u64| SystemTime::now() - Duration::from_secs(n * 3600);
    key.set_modified(hours(25)).unwrap();
    new_run(&top, "run-2", task);
    assert!(!kept(&top, "run-2"), "25 hours");
    key.set_modified(hours(23)).unwrap();
    new_run(&top, "run-3", task);
    assert!(kept(&top, "run-3"), "23 hours");
}

#[test]
fn a_result_of_a_different_rust_version_is_not_used() {
    let top = common::temp_folder("test-kept-rust");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let bin = top.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("rustc"), "#!/bin/sh\necho rustc 0.0.1\n").unwrap();
    fs::set_permissions(bin.join("rustc"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    new_run(&top, "run-2", task);
    assert!(!kept_with(&top, "run-2", &path));
}

#[test]
fn a_new_bad_result_cancels_an_earlier_good_one() {
    let top = common::temp_folder("test-kept-bad");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let second = new_run(&top, "run-2", task);
    assert!(kept(&top, "run-2"));
    // A run that has the key and ran the test step with a bad result.
    fs::remove_file(second.join("test-kept.used")).unwrap();
    log(&second, false);
    new_run(&top, "run-3", task);
    assert!(!kept(&top, "run-3"));
}

/// A worker can write the work copy. So the script reads it only before a
/// worker ran, and it never runs `rustc` there.
#[test]
fn the_script_runs_no_tool_in_the_work_copy() {
    let top = common::temp_folder("test-kept-safe");
    let task = "A.\nTest command: cargo test";
    good_first(&top, task);
    let (bin, seen) = (top.join("bin"), top.join("seen"));
    fs::create_dir_all(&bin).unwrap();
    let text = format!("#!/bin/sh\npwd -P >> '{}'\necho rustc 1\n", seen.display());
    fs::write(bin.join("rustc"), text).unwrap();
    fs::set_permissions(bin.join("rustc"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let root = fs::canonicalize(&*top).unwrap().display().to_string();
    new_run(&top, "run-2", task);
    kept_with(&top, "run-2", &path);
    assert_eq!(fs::read_to_string(&seen).unwrap(), format!("{root}\n"));
    // A second start of the step: the script ends at once.
    kept_with(&top, "run-2", &path);
    // A run with a worker that started.
    let third = new_run(&top, "run-3", task);
    fs::write(third.join("plan.1.trace.jsonl"), "").unwrap();
    assert!(!kept_with(&top, "run-3", &path));
    assert_eq!(fs::read_to_string(&seen).unwrap(), format!("{root}\n"));
}

/// A project with a good first run. Each new run has the next number.
struct Project {
    top: common::TempDir,
    count: u32,
}

impl Project {
    fn new(name: &str) -> Self {
        let top = common::temp_folder(name);
        good_first(&top, TASK);
        Self { top, count: 1 }
    }

    /// The folder with the files of the factory.
    fn own(&self) -> PathBuf {
        self.top.join(".codeumbrella")
    }

    /// Makes a new run and starts the script. `true`: it uses a result.
    fn next(&mut self) -> bool {
        let values = values_of(&self.own());
        self.next_by(&values)
    }

    /// As `next`, with only these values from the supervisor.
    fn next_by(&mut self, values: &[(&str, String)]) -> bool {
        self.count += 1;
        let id = format!("run-{}", self.count);
        new_run(&self.top, &id, TASK);
        let path = std::env::var("PATH").unwrap();
        kept_by(&self.top, &id, &path, values)
    }

    /// Checks two new runs with the same values. The first one gets a good
    /// result, and the second one does not use it.
    fn never_uses(&mut self, values: &[(&str, String)], what: &str) {
        assert!(!self.next_by(values), "{what}: the first run");
        let id = format!("run-{}", self.count);
        log(&self.own().join("runs").join(id), true);
        assert!(!self.next_by(values), "{what}: the second run");
    }
}

#[test]
fn a_changed_sheet_or_settings_file_gives_no_kept_result() {
    let mut project = Project::new("test-kept-change");
    for name in [
        "graph.yaml",
        "roles/builder.claude.json",
        "roles/builder.codex.txt",
    ] {
        let path = project.own().join(name);
        let old = fs::read_to_string(&path).unwrap();
        fs::write(&path, format!("{old}\n")).unwrap();
        assert!(!project.next(), "a changed {name}");
        fs::write(&path, old).unwrap();
        assert!(project.next(), "the first text of {name}");
    }
}

#[test]
fn a_new_removed_or_swapped_settings_file_gives_no_kept_result() {
    let mut project = Project::new("test-kept-files");
    let roles = project.own().join("roles");
    for name in ["new.claude.json", "new.codex.txt"] {
        fs::write(roles.join(name), "").unwrap();
        assert!(!project.next(), "a new {name}");
        fs::remove_file(roles.join(name)).unwrap();
        assert!(project.next(), "no {name}");
    }
    let one = roles.join("builder.claude.json");
    let two = roles.join("planner.claude.json");
    let texts = [&one, &two].map(|path| fs::read_to_string(path).unwrap());
    fs::remove_file(&two).unwrap();
    assert!(!project.next(), "a removed file");
    fs::write(&one, &texts[1]).unwrap();
    fs::write(&two, &texts[0]).unwrap();
    assert!(!project.next(), "two files with the text of the other");
    fs::write(&one, &texts[0]).unwrap();
    fs::write(&two, &texts[1]).unwrap();
    assert!(project.next(), "the first files");
}

#[test]
fn a_different_factory_version_gives_no_kept_result() {
    let mut project = Project::new("test-kept-version");
    let mut values = values_of(&project.own());
    values[0].1 = "1.0.1".to_owned();
    assert!(!project.next_by(&values), "a different version");
    assert!(project.next(), "the first version");
}

/// The options `--sheet` and `--roles` can name different files.
#[test]
fn the_key_uses_the_sheet_and_the_roles_of_the_command() {
    let mut project = Project::new("test-kept-paths");
    let other = project.top.join("other");
    write_files(&other);
    fs::write(other.join("graph.yaml"), "start: two\n").unwrap();
    fs::write(other.join("roles/builder.codex.txt"), "x\n").unwrap();
    for n in [1, 2] {
        let mut values = values_of(&project.own());
        values[n].1.clone_from(&values_of(&other)[n].1);
        assert!(!project.next_by(&values), "a different {}", values[n].0);
    }
    assert!(project.next(), "the first paths");
}

#[test]
fn a_key_of_an_earlier_script_gives_no_kept_result() {
    let mut project = Project::new("test-kept-form");
    let said = |command: &mut Command| {
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let mut git = Command::new("git");
    git.args(["rev-parse", "HEAD"]);
    let commit = said(git.current_dir(project.top.join("code")));
    let mut rustc = Command::new("rustc");
    let rust = said(rustc.arg("--version").current_dir(&*project.top));
    let key = format!("{commit}\n{rust}\nTest command: cargo test");
    let first = project.own().join("runs/run-1/test-kept.key");
    fs::write(first, key).unwrap();
    assert!(!project.next(), "with all values");
    assert!(!project.next_by(&[]), "with no value");
}

/// An earlier supervisor gives no value to the script.
#[test]
fn a_missing_or_empty_value_gives_no_kept_result() {
    let mut project = Project::new("test-kept-values");
    let all = values_of(&project.own());
    project.never_uses(&[], "no value");
    for (n, (name, _)) in all.iter().enumerate() {
        let mut values = all.to_vec();
        values[n].1.clear();
        project.never_uses(&values, &format!("an empty {name}"));
        values.remove(n);
        project.never_uses(&values, &format!("no {name}"));
    }
    assert!(project.next(), "all values");
}

#[test]
fn a_file_that_the_script_cannot_read_gives_no_kept_result() {
    let mut project = Project::new("test-kept-read");
    let all = values_of(&project.own());
    for n in [1, 2] {
        let mut values = all.clone();
        values[n].1.push_str("-not-there");
        project.never_uses(&values, &format!("a bad {}", all[n].0));
    }
    let path = project.own().join("roles/builder.claude.json");
    let mode = |mode| fs::set_permissions(&path, fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();
    project.never_uses(&all, "a file with no right to read");
    mode(0o644).unwrap();
    assert!(project.next(), "all files");
}

#[test]
fn a_role_folder_with_one_type_of_settings_file_can_keep_a_result() {
    let mut project = Project::new("test-kept-one-type");
    let roles = project.own().join("roles");
    fs::remove_file(roles.join("builder.codex.txt")).unwrap();
    assert!(!project.next(), "a removed file");
    log(&project.own().join("runs/run-2"), true);
    assert!(project.next(), "the same files");
}

/// The rules pages and the `.before` files have no part in the test of the
/// start.
#[test]
fn a_changed_rules_page_or_before_file_keeps_the_result() {
    let mut project = Project::new("test-kept-pages");
    for name in [
        "graph.yaml.before",
        "roles/builder.md",
        "roles/builder.claude.json.before",
        "roles/builder.codex.txt.before",
    ] {
        fs::write(project.own().join(name), "new\n").unwrap();
        assert!(project.next(), "{name}");
    }
}
