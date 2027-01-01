//! Tests of `codeumbrella init` and `codeumbrella init --update`.
//! They start the real command in a new temp folder. No Claude, no Codex, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The files that `init` writes into `.codeumbrella/`, as paths from that folder.
const FILES: &[&str] = &[
    ".gitignore",
    "graph.yaml",
    "roles/planner.md",
    "roles/planner.claude.json",
    "roles/planner.codex.txt",
    "roles/builder.md",
    "roles/builder.claude.json",
    "roles/builder.codex.txt",
    "roles/checker.md",
    "roles/checker.claude.json",
    "roles/checker.codex.txt",
    "roles/attacker.md",
    "roles/attacker.claude.json",
    "roles/attacker.codex.txt",
    "roles/safety.md",
    "roles/safety.claude.json",
    "roles/safety.codex.txt",
    "roles/user.md",
    "roles/user.claude.json",
    "roles/user.codex.txt",
];

/// A line that the project adds at the end of its sheet.
const STE: &str = "ste: [a, b]\n";

/// A line of a default of before that the new default does not have.
const DEAD: &str = "# a dead default line\n";

/// The index of the line that the tests change in the sheet.
const AT: usize = 20;

/// The index of a line that the project adds in the middle of the sheet.
const MID: usize = 8;

/// The folder of the copies, from the folder of the factory.
const COPIES: &str = ".codeumbrella/defaults";

/// A new empty project folder.
fn project() -> common::TempDir {
    common::temp_folder("init")
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn home(dir: &Path, rel: &str) -> PathBuf {
    dir.join(".codeumbrella").join(rel)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// The lines of the output that name a file of the factory.
fn lines_for(output: &str, rel: &str) -> usize {
    output.lines().filter(|l| l.contains(rel)).count()
}

/// The one line of the output that names a file of the factory.
fn line_for(output: &str, rel: &str) -> String {
    let path = format!(".codeumbrella/{rel}");
    let found: Vec<&str> = output.lines().filter(|l| l.contains(&path)).collect();
    assert_eq!(found.len(), 1, "one line for {rel}: {output}");
    found[0].to_owned()
}

fn after_init() -> common::TempDir {
    let dir = project();
    assert!(cu(&dir, &["init"]).status.success());
    dir
}

/// The copy of a default in the folder of the copies.
fn copy_of(dir: &Path, rel: &str) -> PathBuf {
    dir.join(COPIES).join(rel)
}

/// Writes a copy, as the default of a version before.
fn put_copy(dir: &Path, rel: &str, text: &str) {
    let path = copy_of(dir, rel);
    let parent = path.parent().expect("a parent folder");
    fs::create_dir_all(parent).expect("make the folder of the copy");
    fs::write(&path, text).expect("write the copy");
}

/// Removes the copies, as in a project from before this change.
fn forget_copies(dir: &Path) {
    let copies = dir.join(COPIES);
    fs::remove_dir_all(&copies).expect("remove the folder of the copies");
}

/// The text with no line at this index.
fn without_line(text: &str, index: usize) -> String {
    text.split_inclusive('\n')
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, l)| l)
        .collect()
}

/// The text with one more line at this index.
fn with_line(text: &str, index: usize, line: &str) -> String {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines.insert(index, line);
    lines.concat()
}

/// The default text of a factory file, from the source folder.
fn shipped(rel: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    match rel {
        ".gitignore" => "*\n".to_owned(),
        "graph.yaml" => read(&root.join("graph.example.yaml")),
        _ => read(&root.join(rel)),
    }
}

/// The paths of all files in a folder and its sub folders.
fn files_in(top: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![top.to_path_buf()];
    while let Some(folder) = todo.pop() {
        let entries = fs::read_dir(&folder).expect("read a folder");
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let rel = path.strip_prefix(top).expect("a path in the folder");
                found.push(rel.to_string_lossy().into_owned());
            }
        }
    }
    found
}

/// Each copy is the text of its default, and each file of the list has one.
fn copies_are_the_defaults(dir: &Path) {
    let top = dir.join(COPIES);
    for rel in files_in(&top) {
        assert_eq!(read(&top.join(&rel)), shipped(&rel), "copy {rel}");
    }
    for f in FILES {
        assert!(copy_of(dir, f).is_file(), "no copy of {f}");
    }
}

#[test]
fn init_writes_all_default_files() {
    let dir = after_init();
    for f in FILES {
        assert!(home(&dir, f).is_file(), "missing {f}");
    }
}

#[test]
fn init_without_flag_does_not_replace_a_file_and_makes_no_before() {
    let dir = after_init();
    fs::write(home(&dir, "graph.yaml"), "mine").unwrap();
    fs::write(home(&dir, "roles/builder.md"), "mine too").unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    assert_eq!(read(&home(&dir, "graph.yaml")), "mine");
    assert_eq!(read(&home(&dir, "roles/builder.md")), "mine too");
    assert!(!home(&dir, "graph.yaml.before").exists());
    assert!(!home(&dir, "roles/builder.md.before").exists());
}

#[test]
fn init_keeps_a_copy_of_each_default_that_it_writes() {
    let dir = after_init();
    for f in FILES {
        assert_eq!(read(&copy_of(&dir, f)), read(&home(&dir, f)), "{f}");
    }
    copies_are_the_defaults(&dir);
    assert_eq!(read(&home(&dir, ".gitignore")), "*\n");
    assert!(!copy_of(&dir, "set-version").exists());
}

#[test]
fn init_without_flag_makes_no_copy_for_a_file_that_is_there() {
    let dir = after_init();
    forget_copies(&dir);
    assert!(cu(&dir, &["init"]).status.success());
    assert!(!copy_of(&dir, "graph.yaml").exists());
    assert!(!copy_of(&dir, "roles/planner.md").exists());
}

#[test]
fn update_keeps_a_line_of_the_project_and_takes_a_new_default() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    assert!(new.ends_with('\n'));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), format!("{old}{STE}")).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{new}{STE}"));
    assert!(!home(&dir, "graph.yaml.before").exists());
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Merged "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_keeps_a_line_of_the_project_in_the_middle() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    let line = "# a line of the project\n";
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), with_line(&old, MID, line)).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    let sheet = read(&home(&dir, "graph.yaml"));
    assert_eq!(sheet, with_line(&new, MID, line));
    assert!(!home(&dir, "graph.yaml.before").exists());
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Merged "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_keeps_a_binary_role_page_as_before_with_all_its_bytes() {
    let dir = after_init();
    let new = read(&home(&dir, "roles/builder.md"));
    let old = without_line(&new, AT);
    put_copy(&dir, "roles/builder.md", &old);
    let mut ours = b"\0\n".to_vec();
    ours.extend_from_slice(old.as_bytes());
    fs::write(home(&dir, "roles/builder.md"), &ours).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "roles/builder.md")), new);
    let kept = fs::read(home(&dir, "roles/builder.md.before")).unwrap();
    assert_eq!(kept, ours);
    let said = line_for(&out(&o), "roles/builder.md");
    assert!(said.starts_with("Kept as .before "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_names_git_and_the_file_when_git_cannot_start() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), format!("{old}{STE}")).unwrap();
    // An empty folder as the only path, so no `git` is found.
    let empty = dir.join("no-tools");
    fs::create_dir_all(&empty).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(["init", "--update"])
        .current_dir(&dir)
        .env("PATH", &empty)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella");
    assert!(!o.status.success(), "{}", out(&o));
    let text = err(&o);
    assert!(text.contains("git"), "{text}");
    assert!(text.contains("graph.yaml"), "{text}");
}

#[test]
fn update_does_not_follow_a_link_in_the_folder_of_the_merge() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = after_init();
    // Two keys differ from the copy, so the update starts git two times or more.
    let new = read(&home(&dir, "graph.yaml"));
    let old = new
        .replacen("max_dollars: 200", "max_dollars: 100", 1)
        .replacen("\n    max_tries: 2\n", "\n    max_tries: 9\n", 1);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), &old).unwrap();
    let victim = dir.join("victim");
    fs::write(&victim, "the file of the person\n").unwrap();
    // This `git` puts a link where the merge wrote the text of the person.
    let path = env::var_os("PATH").unwrap();
    let real = env::split_paths(&path)
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .unwrap();
    let tools = dir.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let script = format!(
        "#!/bin/sh\n'{}' \"$@\"\ncode=$?\n[ \"$3\" = --diff3 ] && rm -f \"$4\" && ln -s '{}' \"$4\"\nexit $code\n",
        real.display(),
        victim.display()
    );
    fs::write(tools.join("git"), script).unwrap();
    fs::set_permissions(tools.join("git"), fs::Permissions::from_mode(0o755)).unwrap();
    let all = env::join_paths([tools].into_iter().chain(env::split_paths(&path))).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(["init", "--update"])
        .current_dir(&dir)
        .env("PATH", all)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella");
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&victim), "the file of the person\n");
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
}

#[test]
fn update_with_no_copies_keeps_a_file_that_is_not_utf8() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    forget_copies(&dir);
    let ours = b"\xFFmine\n".to_vec();
    fs::write(home(&dir, "graph.yaml"), &ours).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    let kept = fs::read(home(&dir, "graph.yaml.before")).unwrap();
    assert_eq!(kept, ours);
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Kept as .before "), "{said}");
}

#[test]
fn update_removes_a_default_line_that_the_new_version_does_not_have() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = with_line(&new, AT, DEAD);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), format!("{old}{STE}")).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    let sheet = read(&home(&dir, "graph.yaml"));
    assert!(!sheet.contains(DEAD), "the dead line stays");
    assert_eq!(sheet, format!("{new}{STE}"));
    assert!(!home(&dir, "graph.yaml.before").exists());
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Merged "), "{said}");
}

#[test]
fn update_keeps_the_old_copy_when_the_before_file_cannot_be_written() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let gap = without_line(&new, AT);
    let old = with_line(&gap, AT, "# an old default line\n");
    let ours = with_line(&gap, AT, "# a line of the project\n");
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), &ours).unwrap();
    // A folder in the place of the `.before` file stops its write.
    let block = home(&dir, "graph.yaml.before");
    fs::create_dir_all(&block).unwrap();
    fs::write(block.join("keep"), "x").unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains("graph.yaml"), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), ours);
    assert_eq!(read(&copy_of(&dir, "graph.yaml")), old);
    assert!(copy_of(&dir, "roles/planner.md").is_file());
}

#[test]
fn update_gives_the_new_default_to_a_file_that_the_project_did_not_change() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), &old).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    assert!(!home(&dir, "graph.yaml.before").exists());
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Updated "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_names_the_merge_that_keeps_each_line_of_the_project() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let mine = new.replace("max_dollars: 200", "max_dollars: 900");
    let old = new.replace("max_dollars: 200", "max_dollars: 100");
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), &mine).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Merged "), "{said}");
}

#[test]
fn update_merges_a_block_of_the_project_with_comments() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let line = new
        .lines()
        .find(|l| l.starts_with("inspector: {"))
        .expect("the line inspector");
    let block = "inspector:
  role: inspector
  provider: claude
  model: sonnet
  # my own line
  effort: low   # my own note
  max_starts: 3
  max_dollars: 100
  no_start: [push]";
    put_copy(
        &dir,
        "graph.yaml",
        &new.replace("max_dollars: 200", "max_dollars: 100"),
    );
    fs::write(home(&dir, "graph.yaml"), new.replace(line, block)).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{} {}", out(&o), err(&o));
    let sheet = read(&home(&dir, "graph.yaml"));
    let want = [
        "  # my own line\n  effort: low   # my own note\n",
        "  max_dollars: 200\n",
    ];
    for part in want {
        assert!(sheet.contains(part), "no {part:?} in:\n{sheet}");
    }
}

#[test]
fn update_in_the_same_version_keeps_a_change_of_the_project() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let mine = format!("{new}{STE}");
    fs::write(home(&dir, "graph.yaml"), &mine).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    assert!(!home(&dir, "graph.yaml.before").exists());
    let text = out(&o);
    assert_eq!(lines_for(&text, "graph.yaml"), 0, "{text}");
    assert_eq!(lines_for(&text, COPIES), 0, "{text}");
}

#[test]
fn update_in_a_project_with_no_copies_works_as_before_and_says_so() {
    let dir = after_init();
    let default = read(&home(&dir, "graph.yaml"));
    forget_copies(&dir);
    fs::write(home(&dir, "graph.yaml"), "old sheet").unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), default);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), "old sheet");
    let text = out(&o);
    assert_eq!(lines_for(&text, COPIES), 1, "{text}");
    let said = line_for(&text, "graph.yaml");
    assert!(said.starts_with("Kept as .before "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_with_no_copy_for_one_file_keeps_that_file_as_before() {
    let dir = after_init();
    let default = read(&home(&dir, "roles/builder.md"));
    fs::remove_file(copy_of(&dir, "roles/builder.md")).unwrap();
    fs::write(home(&dir, "roles/builder.md"), "mine").unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "roles/builder.md")), default);
    assert_eq!(read(&home(&dir, "roles/builder.md.before")), "mine");
    let text = out(&o);
    let said = line_for(&text, "roles/builder.md");
    assert!(said.starts_with("Kept as .before "), "{said}");
    assert_eq!(lines_for(&text, COPIES), 0, "{text}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_names_the_folder_of_the_copies_in_an_error() {
    let dir = after_init();
    forget_copies(&dir);
    fs::write(dir.join(COPIES), "not a folder").unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(err(&o).contains(COPIES), "{}", err(&o));
}

#[test]
fn update_replaces_a_changed_file_and_keeps_the_old_one_as_before() {
    let dir = after_init();
    forget_copies(&dir);
    let default = read(&home(&dir, "graph.yaml"));
    fs::write(home(&dir, "graph.yaml"), "old sheet").unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(read(&home(&dir, "graph.yaml")), default);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), "old sheet");
}

#[test]
fn update_covers_every_kind_of_default_file() {
    let dir = after_init();
    forget_copies(&dir);
    let defaults: Vec<String> = FILES.iter().map(|f| read(&home(&dir, f))).collect();
    for f in FILES {
        fs::write(home(&dir, f), format!("changed {f}")).unwrap();
    }
    assert!(cu(&dir, &["init", "--update"]).status.success());
    for (f, default) in FILES.iter().zip(&defaults) {
        assert_eq!(&read(&home(&dir, f)), default, "{f} not updated");
        assert_eq!(
            read(&home(&dir, &format!("{f}.before"))),
            format!("changed {f}"),
            "{f}.before wrong"
        );
    }
}

#[test]
fn update_prints_one_line_for_each_changed_file_only() {
    let dir = after_init();
    forget_copies(&dir);
    fs::write(home(&dir, "graph.yaml"), "x").unwrap();
    fs::write(home(&dir, "roles/checker.codex.txt"), "y").unwrap();
    let o = out(&cu(&dir, &["init", "--update"]));
    assert_eq!(lines_for(&o, "graph.yaml"), 1, "{o}");
    assert_eq!(lines_for(&o, "roles/checker.codex.txt"), 1, "{o}");
    for f in ["roles/planner.md", "roles/builder.claude.json"] {
        assert_eq!(lines_for(&o, f), 0, "line for unchanged {f}: {o}");
    }
}

#[test]
fn update_with_nothing_changed_prints_no_file_line_and_makes_no_before() {
    let dir = after_init();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success());
    let text = out(&o);
    for f in FILES {
        assert_eq!(lines_for(&text, f), 0, "line for {f}: {text}");
        assert!(!home(&dir, &format!("{f}.before")).exists(), "{f}.before");
    }
}

#[test]
fn update_writes_a_missing_file_without_a_before_file() {
    let dir = after_init();
    let default = read(&home(&dir, "roles/planner.md"));
    fs::remove_file(home(&dir, "roles/planner.md")).unwrap();
    let o = out(&cu(&dir, &["init", "--update"]));
    assert_eq!(read(&home(&dir, "roles/planner.md")), default);
    assert!(!home(&dir, "roles/planner.md.before").exists());
    assert_eq!(lines_for(&o, "roles/planner.md"), 1, "{o}");
}

#[test]
fn update_replaces_an_old_before_file() {
    let dir = after_init();
    forget_copies(&dir);
    fs::write(home(&dir, "graph.yaml.before"), "very old").unwrap();
    fs::write(home(&dir, "graph.yaml"), "newer").unwrap();
    assert!(cu(&dir, &["init", "--update"]).status.success());
    assert_eq!(read(&home(&dir, "graph.yaml.before")), "newer");
}

#[test]
fn update_does_not_touch_the_runs_folder() {
    let dir = after_init();
    let papers = home(&dir, "runs/run-1/papers/spec");
    fs::create_dir_all(&papers).unwrap();
    fs::write(papers.join("spec.md"), "keep").unwrap();
    let state = r#"{"task": "a", "status": "Stopped", "at": "plan", "note": "",
"tries": {}, "results": {}, "prints": {}, "last": null}"#;
    fs::write(home(&dir, "runs/run-1/state.json"), state).unwrap();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), format!("{old}{STE}")).unwrap();
    let files = files_in(&home(&dir, "runs"));
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(files_in(&home(&dir, "runs")), files);
    assert_eq!(read(&papers.join("spec.md")), "keep");
    assert_eq!(read(&home(&dir, "runs/run-1/state.json")), state);
}

#[test]
fn update_does_not_touch_the_gitignore_of_the_project() {
    let dir = project();
    // A project with its own ignore file.
    fs::write(dir.join(".gitignore"), "my rules\n").unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    assert_eq!(read(&dir.join(".gitignore")), "my rules\n");
    assert!(cu(&dir, &["init", "--update"]).status.success());
    assert_eq!(read(&dir.join(".gitignore")), "my rules\n");
    assert!(!dir.join(".gitignore.before").exists());
}

#[test]
fn update_does_not_create_the_gitignore_of_the_project() {
    let dir = after_init();
    fs::remove_file(dir.join(".gitignore")).unwrap();
    assert!(cu(&dir, &["init", "--update"]).status.success());
    assert!(!dir.join(".gitignore").exists());
}

#[test]
fn update_leaves_a_file_that_the_person_added() {
    let dir = after_init();
    fs::write(home(&dir, "roles/custom.md"), "my role").unwrap();
    assert!(cu(&dir, &["init", "--update"]).status.success());
    assert_eq!(read(&home(&dir, "roles/custom.md")), "my role");
    assert!(!home(&dir, "roles/custom.md.before").exists());
}

#[test]
fn update_works_in_a_project_with_no_factory_folder() {
    let dir = project();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    for f in FILES {
        assert!(home(&dir, f).is_file(), "missing {f}");
    }
}

/// The `sh` text that puts a link to `$1` at the name in `$t`.
const LINK: &str = "ln -s \"$1\" \"$t\"";

/// The `sh` text that starts the command with the number of the shell.
const RUN: &str = "exec \"$0\" init --update";

/// The start of the name of the temp file or temp folder of the update.
const TEMP_NAME: &str = "codeumbrella-default-";

/// Makes the sheet ready for a merge, and gives back its text.
fn ready_to_merge(dir: &Path) -> String {
    let new = read(&home(dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(dir, "graph.yaml", &old);
    let mine = format!("{old}{STE}");
    fs::write(home(dir, "graph.yaml"), &mine).expect("write the sheet");
    mine
}

/// A new empty folder for the temp files of the command.
fn temp_of(dir: &Path) -> PathBuf {
    let tmp = dir.join("tmp");
    fs::create_dir_all(&tmp).expect("make the temp folder");
    tmp
}

/// The paths in a folder.
fn entries(folder: &Path) -> Vec<PathBuf> {
    let list = fs::read_dir(folder).expect("read a folder");
    list.flatten().map(|e| e.path()).collect()
}

/// The paths with the temp name of the update in the folder of the factory.
fn merge_temps(dir: &Path) -> Vec<PathBuf> {
    let mut found = entries(&home(dir, ""));
    found.retain(|path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().starts_with(TEMP_NAME)
    });
    found
}

/// Runs `init --update` with `tmp` as its temp folder. Before that, `sh`
/// runs `plant` with the name of the temp file of the update in `$t`.
/// `exec` keeps the number of the shell, so `$$` gives that name.
fn update_after(dir: &Path, tmp: &Path, target: &Path, plant: &str) -> Output {
    let script = format!("t=\".codeumbrella/{TEMP_NAME}$$\"; {plant} && {RUN}");
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg(env!("CARGO_BIN_EXE_codeumbrella"))
        .arg(target)
        .current_dir(dir)
        .env("TMPDIR", tmp)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start sh")
}

#[test]
fn update_does_not_write_through_a_link_with_the_temp_name() {
    let dir = after_init();
    let mine = ready_to_merge(&dir);
    let tmp = temp_of(&dir);
    let target = dir.join("target.txt");
    fs::write(&target, "keep\n").expect("write the target");
    let o = update_after(&dir, &tmp, &target, LINK);
    assert!(!o.status.success(), "{}", out(&o));
    assert_eq!(read(&target), "keep\n");
    let text = err(&o);
    assert!(text.contains(TEMP_NAME), "{text}");
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    let left = merge_temps(&dir);
    assert_eq!(left.len(), 1, "{left:?}");
    let meta = fs::symlink_metadata(&left[0]).expect("read the link");
    assert!(meta.file_type().is_symlink(), "{left:?}");
    let points = fs::read_link(&left[0]).expect("read the link");
    assert_eq!(points, target);
}

#[test]
fn update_makes_no_file_through_a_link_to_nothing() {
    let dir = after_init();
    let mine = ready_to_merge(&dir);
    let tmp = temp_of(&dir);
    let target = dir.join("none.txt");
    let o = update_after(&dir, &tmp, &target, LINK);
    assert!(!o.status.success(), "{}", out(&o));
    assert!(!target.exists(), "the update made {}", target.display());
    let text = err(&o);
    assert!(text.contains(TEMP_NAME), "{text}");
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
}

#[test]
fn update_does_not_write_into_a_file_with_the_temp_name() {
    let dir = after_init();
    let mine = ready_to_merge(&dir);
    let tmp = temp_of(&dir);
    let o = update_after(&dir, &tmp, &dir, "echo other > \"$t\"");
    assert!(!o.status.success(), "{}", out(&o));
    let text = err(&o);
    assert!(text.contains(TEMP_NAME), "{text}");
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    let left = merge_temps(&dir);
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(read(&left[0]), "other\n");
}

#[test]
fn update_removes_its_temp_file_after_a_merge() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    ready_to_merge(&dir);
    let tmp = temp_of(&dir);
    let o = update_after(&dir, &tmp, &dir, "true");
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), format!("{new}{STE}"));
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Merged "), "{said}");
    assert_eq!(entries(&tmp), Vec::<PathBuf>::new());
    assert_eq!(merge_temps(&dir), Vec::<PathBuf>::new());
}

/// Only a rules page needs a merge, and `PATH` has no `git`.
#[test]
fn update_removes_its_temp_file_when_git_cannot_start() {
    let dir = after_init();
    let page = "roles/builder.md";
    let old = format!("# a line of before\n{}", read(&home(&dir, page)));
    put_copy(&dir, page, &old);
    let mine = format!("{old}# mine\n");
    fs::write(home(&dir, page), &mine).expect("write a page");
    let tmp = temp_of(&dir);
    let o = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(["init", "--update"])
        .current_dir(&dir)
        .env("PATH", dir.join("no-tools"))
        .env("TMPDIR", &tmp)
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella");
    assert!(!o.status.success(), "{}", out(&o));
    let text = err(&o);
    assert!(text.contains("cannot start git"), "{text}");
    assert!(text.contains(page), "{text}");
    assert_eq!(read(&home(&dir, page)), mine);
    assert_eq!(entries(&tmp), Vec::<PathBuf>::new());
    assert_eq!(merge_temps(&dir), Vec::<PathBuf>::new());
}

/// A `git` that first does what a worker can do. It adds a line to each file
/// in the temp folder. Then it writes its words into a file and starts the
/// `git` of the computer. The test puts the path of that `git` at `REAL`.
const WORKER_GIT: &str = r#"#!/bin/sh
find "$TMPDIR" -type f ! -name 'xcrun_db*' -exec sh -c 'echo "worker: 1" >> "$1"' _ {} \;
printf '%s\n' "$@" >> "$CU_WORDS"
exec 'REAL' "$@"
"#;

/// A Codex worker can write in the temp folder, but not in the folder of the
/// factory. The update merges the sheet, a rules page and a settings file.
#[test]
fn a_worker_in_the_temp_folder_cannot_change_a_merged_file() {
    let dir = after_init();
    let sheet = format!("{}{STE}", read(&home(&dir, "graph.yaml")));
    ready_to_merge(&dir);
    let pages = ["roles/builder.md", "roles/builder.claude.json"];
    let defaults = pages.map(|rel| read(&home(&dir, rel)));
    for (rel, new) in pages.iter().zip(&defaults) {
        let old = format!("# a line of before\n{new}");
        put_copy(&dir, rel, &old);
        let mine = format!("{old}# mine\n");
        fs::write(home(&dir, rel), mine).expect("write a page");
    }
    let path = env::var_os("PATH").expect("a PATH");
    let real = env::split_paths(&path)
        .map(|p| p.join("git"))
        .find(|p| p.is_file())
        .expect("a git");
    let tools = dir.join("tools");
    fs::create_dir_all(&tools).expect("make a folder");
    let script = WORKER_GIT.replace("REAL", &real.display().to_string());
    common::put_tool(&tools, "git", &script);
    let folders = [tools].into_iter().chain(env::split_paths(&path));
    let words = dir.join("words");
    let o = Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(["init", "--update"])
        .current_dir(&dir)
        .env("PATH", env::join_paths(folders).expect("a new PATH"))
        .env("CU_WORDS", &words)
        .env("TMPDIR", temp_of(&dir))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("HOME", dir.join("home"))
        .output()
        .expect("start codeumbrella");
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), sheet);
    for (rel, new) in pages.iter().zip(&defaults) {
        assert_eq!(read(&home(&dir, rel)), format!("{new}# mine\n"), "{rel}");
    }
    // A worker can write in `runs`, so no file of the merge is there.
    let (factory, runs) = (home(&dir, ""), home(&dir, "runs"));
    let text = read(&words);
    let is_file = |w: &&str| !w.starts_with('-') && *w != "merge-file";
    let files: Vec<PathBuf> = text.lines().filter(is_file).map(|w| dir.join(w)).collect();
    assert!(!files.is_empty(), "git got no file: {text}");
    for file in files {
        let good = file.starts_with(&factory) && !file.starts_with(&runs);
        assert!(good, "a worker can write {}", file.display());
    }
    assert_eq!(merge_temps(&dir), Vec::<PathBuf>::new());
}

#[test]
fn merge_file_opens_its_temp_file_with_create_new() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let main = read(&root.join("src/main.rs"));
    let start = main.find("fn merge_file(").expect("fn merge_file");
    let rest = &main[start..];
    let end = rest.find("\n}\n").expect("the end of merge_file");
    let body = &rest[..end];
    assert!(body.contains("create_new(true)"), "{body}");
    assert!(!body.contains("fs::write("), "{body}");
}
