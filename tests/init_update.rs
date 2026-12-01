//! Tests of `codeumbrella init` and `codeumbrella init --update`.
//! They start the real command in a new temp folder. No Claude, no Codex, no network.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::{env, fs};

static COUNT: AtomicU32 = AtomicU32::new(0);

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
fn project() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let dir = env::temp_dir().join(format!("cu-init-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("make temp folder");
    dir
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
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

fn after_init() -> PathBuf {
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
fn update_keeps_a_binary_file_as_before_with_all_its_bytes() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    let mut ours = vec![0xFFu8, 0u8, b'\n'];
    ours.extend_from_slice(old.as_bytes());
    fs::write(home(&dir, "graph.yaml"), &ours).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    let kept = fs::read(home(&dir, "graph.yaml.before")).unwrap();
    assert_eq!(kept, ours);
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Kept as .before "), "{said}");
    copies_are_the_defaults(&dir);
}

#[test]
fn update_with_a_copy_keeps_a_file_that_is_not_utf8() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let old = without_line(&new, AT);
    put_copy(&dir, "graph.yaml", &old);
    // No NUL byte, so `git merge-file` can merge this text.
    let mut ours = b"\xFF\n".to_vec();
    ours.extend_from_slice(old.as_bytes());
    fs::write(home(&dir, "graph.yaml"), &ours).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    let kept = fs::read(home(&dir, "graph.yaml.before")).unwrap();
    assert_eq!(kept, ours);
    let said = line_for(&out(&o), "graph.yaml");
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
        .output()
        .expect("start codeumbrella");
    assert!(!o.status.success(), "{}", out(&o));
    let text = err(&o);
    assert!(text.contains("git"), "{text}");
    assert!(text.contains("graph.yaml"), "{text}");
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
fn update_keeps_the_file_as_before_when_both_changed_the_same_lines() {
    let dir = after_init();
    let new = read(&home(&dir, "graph.yaml"));
    let gap = without_line(&new, AT);
    let old = with_line(&gap, AT, "# an old default line\n");
    let ours = with_line(&gap, AT, "# a line of the project\n");
    put_copy(&dir, "graph.yaml", &old);
    fs::write(home(&dir, "graph.yaml"), &ours).unwrap();
    let o = cu(&dir, &["init", "--update"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(read(&home(&dir, "graph.yaml")), new);
    assert_eq!(read(&home(&dir, "graph.yaml.before")), ours);
    let said = line_for(&out(&o), "graph.yaml");
    assert!(said.starts_with("Kept as .before "), "{said}");
    copies_are_the_defaults(&dir);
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
    let run = home(&dir, "runs/run-1/papers/spec");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("spec.md"), "keep").unwrap();
    fs::write(home(&dir, "runs/run-1/state.json"), "{}").unwrap();
    fs::write(home(&dir, "graph.yaml"), "x").unwrap();
    assert!(cu(&dir, &["init", "--update"]).status.success());
    assert_eq!(read(&run.join("spec.md")), "keep");
    assert_eq!(read(&home(&dir, "runs/run-1/state.json")), "{}");
    let names: Vec<_> = fs::read_dir(home(&dir, "runs/run-1"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.iter().all(|n| !n.ends_with(".before")), "{names:?}");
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

#[test]
fn docs_tell_about_the_update_flag() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for f in ["AGENTS.md", "README.md", "graph.example.yaml"] {
        let t = read(&root.join(f));
        assert!(t.contains("init --update"), "{f} lacks `init --update`");
        assert!(t.contains(".before"), "{f} lacks `.before`");
    }
}

#[test]
fn docs_tell_the_merge_of_the_update() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for f in ["AGENTS.md", "README.md"] {
        let t = read(&root.join(f));
        for word in ["`Merged`", "`Kept as .before`", "`Updated`", COPIES] {
            assert!(t.contains(word), "{f} lacks {word}");
        }
    }
    let agents = read(&root.join("AGENTS.md"));
    let dated = agents
        .lines()
        .any(|l| l.contains("init --update") && l.contains("30 November 2026"));
    assert!(dated, "AGENTS.md: no dated line about `init --update`");
}

#[test]
fn docs_lose_the_sentences_of_the_old_update() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let agents = read(&root.join("AGENTS.md"));
    let gone = [
        "keep a copy of each as `.before`",
        "replaces the sheet. The person then adds the `ste` line again",
        "copies each changed factory file to `<name>.before`, then",
    ];
    for old in gone {
        assert!(!agents.contains(old), "AGENTS.md still has: {old}");
    }
    let readme = read(&root.join("README.md"));
    let gone = [
        "Move your changes back by hand.",
        "replaces the sheet, so add the line again.",
    ];
    for old in gone {
        assert!(!readme.contains(old), "README.md still has: {old}");
    }
    let kept = ["`Kept as .before`", "`.gitignore`"];
    let all = |l: &str| kept.iter().all(|n| l.contains(n));
    assert!(readme.lines().any(all), "README.md lost: {kept:?}");
}

/// The `sh` text that puts a link to `$1` at the name in `$t`.
const LINK: &str = "ln -s \"$1\" \"$t\"";

/// The `sh` text that starts the command with the number of the shell.
const RUN: &str = "exec \"$0\" init --update";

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
    let list = fs::read_dir(folder).expect("read the temp folder");
    list.flatten().map(|e| e.path()).collect()
}

/// Runs `init --update` with `tmp` as its temp folder. Before that, `sh`
/// runs `plant` with the name of the temp file of the update in `$t`.
/// `exec` keeps the number of the shell, so `$$` gives that name.
fn update_after(dir: &Path, tmp: &Path, target: &Path, plant: &str) -> Output {
    let script = format!("t=\"$TMPDIR/codeumbrella-default-$$\"; {plant} && {RUN}");
    Command::new("sh")
        .arg("-c")
        .arg(script)
        .arg(env!("CARGO_BIN_EXE_codeumbrella"))
        .arg(target)
        .current_dir(dir)
        .env("TMPDIR", tmp)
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
    assert!(text.contains("codeumbrella-default-"), "{text}");
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    let left = entries(&tmp);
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
    assert!(text.contains("codeumbrella-default-"), "{text}");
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
    assert!(text.contains("codeumbrella-default-"), "{text}");
    assert_eq!(read(&home(&dir, "graph.yaml")), mine);
    let left = entries(&tmp);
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
}

#[test]
fn agents_tells_the_safe_temp_file_of_the_update() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let agents = read(&root.join("AGENTS.md"));
    let start = agents.find("## Safety rules").expect("a part Safety rules");
    let part = &agents[start..];
    let end = part.find("\n## Rust rules").expect("a part after it");
    let text = &part[..end];
    let rule = ["init --update", "create_new", "link"];
    assert!(has_line(text, &rule), "AGENTS.md: no line with the rule");
    let cause = ["symbolic link", "30 November 2026", "PR 88"];
    assert!(has_line(text, &cause), "AGENTS.md: no line with the cause");
}

/// True if one line of the text has each of the words.
fn has_line(text: &str, words: &[&str]) -> bool {
    text.lines().any(|l| words.iter().all(|w| l.contains(w)))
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
