//! Tests of the folder `approved-rules` of a run folder. The steps `copy`,
//! `copy_goal` and `take_master` write it from a commit with the approval of
//! the person. Actual git folders, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, TASK, TRIAL, World, git};

use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

/// The id of the run of a [`Project`].
const ID: &str = "run-9";

/// The branch of that run.
const BRANCH: &str = "codeumbrella/run-9";

/// The start of the line for a rules file that is not in the folder.
const SKIPPED: &str = "Not in approved-rules: ";

/// The value of `BAD_CALL` for a write error. The run folder refuses each new
/// file from the first `git ls-tree` on.
const CLOSE: &str = "close";

/// The simulated `git`. It gives an error for a call with the word in
/// `BAD_CALL`. Each other call goes to the actual `git`.
const GIT: &str = r#"#!/bin/sh
words=" $* "
case $BAD_CALL in
"") ;;
close)
  case $words in
  *" ls-tree "*) chmod 555 "$CU_RUN" ;;
  esac
  ;;
*)
  case $words in
  *" $BAD_CALL "*) echo "a simulated error" >&2; exit 1 ;;
  esac
  ;;
esac
PATH=${PATH#*:}
export PATH
exec git "$@"
"#;

/// Writes files into a folder. Each row has a path and a text.
fn put(dir: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// Makes a commit with each file of a git folder.
fn commit(dir: &Path) {
    git(dir, &["add", "--all", "--force"]);
    git(dir, &["commit", "--quiet", "-m", "a commit"]);
}

fn head(dir: &Path) -> String {
    git(dir, &["rev-parse", "HEAD"])
}

/// The rows as [`rules`] gives them.
fn pairs(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |&(name, text): &(&str, &str)| (name.to_owned(), text.to_owned());
    let mut all: Vec<(String, String)> = files.iter().map(own).collect();
    all.sort();
    all
}

/// The path and the text of each file in `approved-rules` of a run folder,
/// sorted. Each file must be a plain file.
fn rules(run: &Path) -> Vec<(String, String)> {
    let top = run.join("approved-rules");
    let mut found = Vec::new();
    let mut todo = vec![top.clone()];
    while let Some(next) = todo.pop() {
        let list = fs::read_dir(&next);
        let list = list.unwrap_or_else(|e| panic!("{}: {e}", next.display()));
        for entry in list {
            let path = entry.unwrap().path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                todo.push(path);
                continue;
            }
            assert!(kind.is_file(), "no plain file: {}", path.display());
            let text = fs::read_to_string(&path).unwrap();
            let name = path.strip_prefix(&top).unwrap();
            found.push((name.display().to_string(), text));
        }
    }
    found.sort();
    found
}

/// The sorted paths of the lines for files that are not in the folder.
fn skipped(said: &str) -> Vec<&str> {
    let lines = said.lines().filter_map(|l| l.strip_prefix(SKIPPED));
    let mut paths: Vec<&str> = lines.collect();
    paths.sort_unstable();
    paths
}

/// A project with an `origin` and an empty run folder.
struct Project {
    base: common::TempDir,
    dir: PathBuf,
}

impl Project {
    /// The function `make` writes files for the first commit.
    fn new(make: impl Fn(&Path)) -> Self {
        let base = common::temp_folder("approved");
        let dir = base.join("project");
        fs::create_dir_all(base.join("bin")).unwrap();
        common::put_tool(&base.join("bin"), "git", GIT);
        let branch = "--initial-branch=master";
        git(&base, &["init", "--quiet", "--bare", branch, "origin.git"]);
        git(&base, &["init", "--quiet", branch, "project"]);
        git(&dir, &["config", "user.name", "t"]);
        git(&dir, &["config", "user.email", "t@t"]);
        put(&dir, &[("base.txt", "base\n")]);
        make(&dir);
        commit(&dir);
        let origin = base.join("origin.git").display().to_string();
        git(&dir, &["remote", "add", "origin", &origin]);
        git(&dir, &["push", "--quiet", "origin", "master"]);
        let project = Self { base, dir };
        let run = project.run();
        fs::create_dir_all(&run).unwrap();
        put(&run, &[("state.json", r#"{"task":"a task"}"#)]);
        project
    }

    /// A project with these files.
    fn with(files: &[(&str, &str)]) -> Self {
        Self::new(|dir| put(dir, files))
    }

    fn run(&self) -> PathBuf {
        self.dir.join(".codeumbrella/runs").join(ID)
    }

    fn work(&self) -> PathBuf {
        self.run().join("work")
    }

    /// Makes the run a task run of the goal [`GOAL`]. The trial branch is at
    /// the commit of `master`.
    fn put_into_goal(&self) {
        let origin = self.base.join("origin.git").display().to_string();
        let goal = self.dir.join(".codeumbrella/runs").join(GOAL);
        let clean = goal.join("clean");
        let to = clean.display().to_string();
        git(&self.dir, &["clone", "--quiet", &origin, &to]);
        let trial = format!("refs/remotes/origin/{TRIAL}");
        git(&clean, &["update-ref", &trial, "HEAD"]);
        let state = json!({"task": "a task", "goal": GOAL}).to_string();
        put(&self.run(), &[("state.json", state.as_str())]);
    }

    /// Runs a step of the default sheet, up to its first bad command. Gives
    /// the output of the last command. A `git` call with the word `bad_call`
    /// gives an error. [`CLOSE`] gives a write error.
    fn start(&self, name: &str, bad_call: &str) -> Output {
        let graph = common::default_sheet();
        let bin = self.base.join("bin");
        let path = env::var("PATH").unwrap();
        let mut last = None;
        for words in &graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", ID));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(&self.dir);
            command.env("PATH", format!("{}:{path}", bin.display()));
            command.env("BAD_CALL", bad_call);
            command.env("CU_RUN", self.run());
            command.env("GIT_CONFIG_GLOBAL", "/dev/null");
            command.env("GIT_CONFIG_SYSTEM", "/dev/null");
            let out = common::output(&mut command);
            let good = out.status.success();
            last = Some(out);
            if !good {
                break;
            }
        }
        last.expect("a step with a command")
    }

    /// Runs a step that must be good. Gives its text.
    fn good(&self, name: &str) -> String {
        let out = self.start(name, "");
        assert!(out.status.success(), "{name}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Does the step `copy` and starts the branch of the run.
    fn copy(&self) {
        self.good("copy");
        git(&self.work(), &["checkout", "--quiet", "-b", BRANCH]);
    }

    /// Puts a commit on `master` of `origin`, as a different run does. The
    /// files `gone` go away.
    fn push(&self, files: &[(&str, &str)], gone: &[&str]) {
        let other = common::temp_folder("other");
        let origin = self.base.join("origin.git").display().to_string();
        git(&other, &["clone", "--quiet", &origin, "copy"]);
        let copy = other.join("copy");
        put(&copy, files);
        for name in gone {
            fs::remove_file(copy.join(name)).unwrap();
        }
        commit(&copy);
        git(&copy, &["push", "--quiet", "origin", "HEAD:master"]);
    }
}

// ---------------------------------------------------------------------
// The files of the folder
// ---------------------------------------------------------------------

#[test]
fn copy_writes_each_rules_file_of_the_base_commit_in_its_folder() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("CLAUDE.md", "root for one tool\n"),
        ("api/AGENTS.md", "api\n"),
        ("api/v 1/é/AGENTS.md", "deep\n"),
        ("web/CLAUDE.md", "web\n"),
    ];
    let project = Project::new(|dir| {
        put(dir, &files);
        // These names are different names.
        put(dir, &[("docs/AGENTS.md.txt", "no\n")]);
        put(dir, &[("docs/AGENTSxmd", "no\n")]);
    });
    // A file with no commit is not approved.
    put(&project.dir, &[("new/AGENTS.md", "no commit\n")]);
    project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&files));
}

/// The pages of an approved commit. Two of them have a text that removes a
/// `CLAUDE.md`. A page with such a text stays.
const PAGES: [(&str, &str); 7] = [
    (".claude/rules/one.md", "in a locked folder\n"),
    ("docs/MY-AGENTS.md", "a page\n"),
    ("docs/rules/safety.md", "safety\n"),
    ("import.md", "@AGENTS.md\n"),
    ("same.md", "root\n"),
    ("web/README.md", "web\n"),
    ("web/v 1/é.md", "deep\n"),
];

/// A rules file can name each page of the project. So the folder has each
/// file with a name that ends in `.md`, and no other file.
#[test]
fn copy_writes_each_page_of_the_base_commit() {
    let mut files = PAGES.to_vec();
    files.push(("AGENTS.md", "root\n"));
    let project = Project::new(|dir| {
        put(dir, &files);
        put(dir, &[("docs/page.md.txt", "no\n")]);
        put(dir, &[("docs/pagexmd", "no\n")]);
        put(dir, &[("src/main.rs", "no\n")]);
    });
    // A page with no commit is not approved.
    put(&project.dir, &[("docs/new.md", "no commit\n")]);
    project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&files));
}

/// A control character is for example a line end or a tab. Such a path gives
/// no file. The printed line has a `?` for each such character.
#[test]
fn a_path_with_a_control_character_gives_a_line_and_no_file() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("b/AGENTS.md", "b\n"),
        ("e\"f\\g/AGENTS.md", "usual\n"),
    ];
    let project = Project::new(|dir| {
        put(dir, &files);
        put(dir, &[("a\nb/AGENTS.md", "no\n")]);
        put(dir, &[("c\td/CLAUDE.md", "no\n")]);
        put(dir, &[("g\nh.md", "no\n")]);
    });
    let said = project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&files));
    let want = ["a?b/AGENTS.md", "c?d/CLAUDE.md", "g?h.md"];
    assert_eq!(skipped(&said), want, "{said}");
}

/// The projects with no rules file at one position or at each position. The
/// last one has only a page.
const ROWS: [&[(&str, &str)]; 6] = [
    &[],
    &[("AGENTS.md", "root\n")],
    &[("CLAUDE.md", "root\n")],
    &[("api/AGENTS.md", "api\n")],
    &[("api/CLAUDE.md", "api\n")],
    &[("docs/page.md", "a page\n")],
];

/// Each step that looks for these files gives a good result.
#[test]
fn a_project_with_no_rules_file_goes_on_with_no_error() {
    for files in ROWS {
        let project = Project::with(files);
        project.copy();
        assert_eq!(rules(&project.run()), pairs(files), "copy");
        let work = project.work();
        put(&work, &[("built.txt", "built\n")]);
        commit(&work);
        project.good("take_master");
        assert_eq!(rules(&project.run()), pairs(files), "take_master");
        project.good("size_check");
    }
}

#[test]
fn a_claude_md_that_only_imports_agents_md_is_not_there() {
    // `true`: the file stays, because it has more than the import.
    let texts = [
        ("@AGENTS.md", false),
        ("@AGENTS.md\n", false),
        ("\n  @AGENTS.md\t\r\n\n", false),
        ("# Rules\n@AGENTS.md\n", true),
        ("@AGENTS.md\nOne more rule.\n", true),
        ("@AGENTS.md @docs/rules.md\n", true),
        ("@docs/rules.md\n", true),
        ("@AGENTSxmd\n", true),
    ];
    let mut files = vec![("AGENTS.md".to_owned(), "root\n".to_owned())];
    let mut want = files.clone();
    files.push(("CLAUDE.md".to_owned(), "@AGENTS.md\n".to_owned()));
    for (at, (text, stays)) in texts.into_iter().enumerate() {
        let rule = (format!("f{at}/AGENTS.md"), "a rule\n".to_owned());
        let other = (format!("f{at}/CLAUDE.md"), text.to_owned());
        want.push(rule.clone());
        files.push(rule);
        if stays {
            want.push(other.clone());
        }
        files.push(other);
    }
    let project = Project::new(|dir| {
        for (name, text) in &files {
            put(dir, &[(name.as_str(), text.as_str())]);
        }
    });
    project.good("copy");
    want.sort();
    assert_eq!(rules(&project.run()), want);
}

/// The plain files of the project with links.
const PLAIN: [(&str, &str); 5] = [
    ("a/CLAUDE.md", "a\n"),
    ("b/AGENTS.md", "b\n"),
    ("docs/rules.md", "shared\n"),
    ("same/AGENTS.md", "same\n"),
    ("same/CLAUDE.md", "same\n"),
];

/// The links of that project. Each row has a path and the text of the link.
const LINKS: [(&str, &str); 8] = [
    ("a/AGENTS.md", "CLAUDE.md"),
    ("b/CLAUDE.md", "AGENTS.md"),
    ("c/AGENTS.md", "../docs/rules.md"),
    ("d/AGENTS.md", "none.md"),
    ("d/no.md", "/etc/hosts"),
    ("docs/link.md", "rules.md"),
    ("e/CLAUDE.md", "/etc/hosts"),
    ("f/AGENTS.md", "../docs"),
];

/// Two rules files of a folder with the same text give one file. Two pages
/// with the same text stay. A link gives the text of its file, if the commit
/// has that file.
#[test]
fn a_link_gives_its_text_and_the_same_text_comes_one_time() {
    let project = Project::new(|dir| {
        put(dir, &PLAIN);
        for (name, to) in LINKS {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            symlink(to, path).unwrap();
        }
    });
    let said = project.good("copy");
    let want = [
        ("a/AGENTS.md", "a\n"),
        ("b/AGENTS.md", "b\n"),
        ("c/AGENTS.md", "shared\n"),
        ("docs/link.md", "shared\n"),
        ("docs/rules.md", "shared\n"),
        ("same/AGENTS.md", "same\n"),
    ];
    assert_eq!(rules(&project.run()), pairs(&want));
    let names = ["d/AGENTS.md", "d/no.md", "e/CLAUDE.md", "f/AGENTS.md"];
    assert_eq!(skipped(&said), names, "{said}");
}

// ---------------------------------------------------------------------
// The commit of the files
// ---------------------------------------------------------------------

#[test]
fn a_change_of_a_worker_does_not_change_the_approved_files() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("api/CLAUDE.md", "api\n"),
        ("docs/rules.md", "a rule\n"),
    ];
    let project = Project::with(&files);
    project.copy();
    let work = project.work();
    let mine = [
        ("AGENTS.md", "of the worker\n"),
        ("api/CLAUDE.md", "of the worker\n"),
        ("docs/new.md", "of the worker\n"),
        ("docs/rules.md", "of the worker\n"),
        ("new/AGENTS.md", "of the worker\n"),
    ];
    put(&work, &mine);
    commit(&work);
    project.good("take_master");
    assert_eq!(rules(&project.run()), pairs(&files));
}

/// A worker can write each ref of `work`. After `git replace`, git gives a
/// different text there for a file or a folder of the approved commit.
#[test]
fn a_git_replace_of_a_worker_does_not_change_the_approved_files() {
    let files = [("AGENTS.md", "root\n")];
    // The first name is the file. The second one is the root folder.
    for name in ["HEAD:AGENTS.md", "HEAD:"] {
        let project = Project::with(&files);
        project.copy();
        let work = project.work();
        let approved = git(&work, &["rev-parse", name]);
        put(&work, &[("AGENTS.md", "of the worker\n")]);
        commit(&work);
        let mine = git(&work, &["rev-parse", name]);
        git(&work, &["replace", &approved, &mine]);
        // The replacement operates for the approved commit in `work`.
        let text = git(&work, &["show", "HEAD~:AGENTS.md"]);
        assert_eq!(text, "of the worker", "{name}");
        project.good("take_master");
        assert_eq!(rules(&project.run()), pairs(&files), "{name}");
    }
}

/// The new commit changes one page and removes one page.
#[test]
fn take_master_writes_the_files_of_the_new_default_branch() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("docs/first.md", "first\n"),
        ("docs/rules.md", "a rule\n"),
        ("web/CLAUDE.md", "web\n"),
    ];
    let project = Project::with(&files);
    project.copy();
    let new = [
        ("AGENTS.md", "root 2\n"),
        ("api/AGENTS.md", "api\n"),
        ("docs/rules.md", "a rule 2\n"),
    ];
    project.push(&new, &["docs/first.md", "web/CLAUDE.md"]);
    project.good("take_master");
    assert_eq!(rules(&project.run()), pairs(&new));
}

/// The builder of `fix_merge` reads the rules of the new default branch. An
/// open merge at the start of the step changes no file.
#[test]
fn a_merge_that_stops_has_the_files_of_the_new_default_branch() {
    let project = Project::with(&[("AGENTS.md", "root\n")]);
    project.copy();
    let work = project.work();
    put(&work, &[("base.txt", "mine\n")]);
    commit(&work);
    let second = [("AGENTS.md", "root 2\n")];
    project.push(&second, &[]);
    project.push(&[("base.txt", "theirs\n")], &[]);
    let out = project.start("take_master", "");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(rules(&project.run()), pairs(&second));
    project.push(&[("AGENTS.md", "root 3\n")], &[]);
    let out = project.start("take_master", "");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(rules(&project.run()), pairs(&second));
}

#[test]
fn copy_goal_writes_the_files_for_the_workers_of_a_goal() {
    let world = World::new();
    world.step("copy_goal", GOAL).unwrap();
    assert_eq!(rules(&world.run(GOAL)), pairs(&[]));
    let world = World::new();
    world.commit("master", "AGENTS.md", "root\n");
    world.commit("master", "api/CLAUDE.md", "api\n");
    world.commit("master", "docs/rules.md", "a rule\n");
    git(&world.project, &["pull", "--quiet", "origin", "master"]);
    world.step("copy_goal", GOAL).unwrap();
    let want = [
        ("AGENTS.md", "root\n"),
        ("api/CLAUDE.md", "api\n"),
        ("docs/rules.md", "a rule\n"),
    ];
    assert_eq!(rules(&world.run(GOAL)), pairs(&want));
}

// ---------------------------------------------------------------------
// A task run of a goal
// ---------------------------------------------------------------------

/// The rules files and the page with the approval of the person.
const APPROVED: [(&str, &str); 4] = [
    ("AGENTS.md", "root\n"),
    ("api/CLAUDE.md", "api\n"),
    ("docs/rules/safety.md", "safety\n"),
    ("web/AGENTS.md", "web\n"),
];

/// The rules files and the pages that an earlier task of the goal wrote. The
/// person did not see them.
const EARLIER: [(&str, &str); 5] = [
    ("AGENTS.md", "of task 1\n"),
    ("docs/CLAUDE.md", "of task 1\n"),
    ("docs/rules/new.md", "of task 1\n"),
    ("docs/rules/safety.md", "of task 1\n"),
    ("new/AGENTS.md", "of task 1\n"),
];

/// The default branches. Each row has the name and the approved files.
const GOALS: [(&str, &[(&str, &str)]); 3] = [
    ("master", &APPROVED),
    ("team/trunk", &APPROVED),
    ("master", &[]),
];

/// Removes the files `gone` from a folder and writes the files `new`.
fn swap(dir: &Path, gone: &[(&str, &str)], new: &[(&str, &str)]) {
    for (name, _) in gone {
        fs::remove_file(dir.join(name)).unwrap();
    }
    put(dir, new);
}

/// Gives the branch `master` of `origin` a different name.
fn rename(world: &World, name: &str) {
    let origin = world.base.join("origin.git");
    git(&origin, &["branch", "-m", "master", name]);
}

/// A goal with the approved `files` on its default branch `name`. An earlier
/// task then removed them from the trial branch and wrote [`EARLIER`]. The
/// run of the next task has only its notebook.
fn after_a_task(name: &str, files: &[(&str, &str)]) -> World {
    let world = World::new();
    if name != "master" {
        rename(&world, name);
    }
    if !files.is_empty() {
        world.change(name, |copy| put(copy, files));
    }
    world.step("open_trial", GOAL).unwrap();
    world.change(TRIAL, |copy| swap(copy, files, &EARLIER));
    let clean = world.run(GOAL).join("clean");
    git(&clean, &["fetch", "--quiet", "origin"]);
    let state = json!({"task": "A part.", "goal": GOAL});
    world.notebook(TASK, &state);
    world
}

/// Does the step `copy` for the task and starts the branch of its run. Gives
/// the work copy.
fn copy_task(world: &World) -> PathBuf {
    world.step("copy", TASK).unwrap();
    let work = world.run(TASK).join("work");
    let own = format!("codeumbrella/{TASK}");
    git(&work, &["checkout", "--quiet", "-B", &own]);
    work
}

/// Runs the one command of the step `take_master` for the task.
fn take_master(world: &World) -> Output {
    let step = world.graph.step("take_master").unwrap();
    assert_eq!(step.run.len(), 1, "{:?}", step.run);
    world.start(&step.run[0], TASK)
}

/// This is a wall. An earlier task of the goal cannot change the rules that
/// the workers of a later task read.
#[test]
fn copy_gives_a_task_of_a_goal_only_approved_rules() {
    for (name, files) in GOALS {
        let world = after_a_task(name, files);
        let work = copy_task(&world);
        let what = format!("{name}, {} files", files.len());
        assert_eq!(rules(&world.run(TASK)), pairs(files), "{what}");
        // The work copy has the work of the earlier task.
        for file in ["AGENTS.md", "docs/rules/safety.md"] {
            let text = fs::read_to_string(work.join(file)).unwrap();
            assert_eq!(text, "of task 1\n", "{what}, {file}");
        }
    }
}

/// This is a wall. The step merges the trial branch, but it takes no rules
/// file and no page from there.
#[test]
fn take_master_gives_a_task_of_a_goal_only_approved_rules() {
    for (name, files) in GOALS {
        let world = after_a_task(name, files);
        let work = copy_task(&world);
        // A different task of the goal merges during this run.
        let tip = world.commit(TRIAL, "late/AGENTS.md", "late\n");
        world.step("take_master", TASK).unwrap();
        let what = format!("{name}, {} files", files.len());
        assert_eq!(rules(&world.run(TASK)), pairs(files), "{what}");
        assert!(work.join("late/AGENTS.md").exists(), "{what}: no merge");
        let path = world.run(TASK).join("default-commit.txt");
        let commit = fs::read_to_string(path).unwrap();
        assert_eq!(commit.trim(), tip, "{what}");
    }
}

/// During the goal, the person gives approval for a PR with new rules. The
/// code of that PR does not come into the work copy of the task.
#[test]
fn take_master_gives_a_task_of_a_goal_the_new_approved_rules() {
    let world = after_a_task("master", &APPROVED);
    let work = copy_task(&world);
    let new = [
        ("AGENTS.md", "root 2\n"),
        ("db/CLAUDE.md", "db\n"),
        ("docs/rules/safety.md", "safety 2\n"),
    ];
    world.change("master", |copy| swap(copy, &APPROVED, &new));
    world.step("take_master", TASK).unwrap();
    assert_eq!(rules(&world.run(TASK)), pairs(&new));
    assert!(!work.join("db").exists(), "a merge of the default branch");
}

/// The builder of `fix_merge` also reads only approved rules.
#[test]
fn a_merge_of_a_goal_that_stops_has_the_approved_rules() {
    let world = after_a_task("master", &APPROVED);
    let work = copy_task(&world);
    put(&work, &[("first.txt", "mine\n")]);
    commit(&work);
    world.commit(TRIAL, "first.txt", "theirs\n");
    world.commit("master", "AGENTS.md", "root 2\n");
    let out = take_master(&world);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let mut want = APPROVED;
    want[0].1 = "root 2\n";
    assert_eq!(rules(&world.run(TASK)), pairs(&want));
}

/// The project can get a different default branch during a goal. The branch of
/// before can stay on `origin` or go away. The person does nothing.
#[test]
fn take_master_uses_a_new_default_branch_of_a_goal() {
    for stays in [true, false] {
        let world = after_a_task("master", &APPROVED);
        copy_task(&world);
        let origin = world.base.join("origin.git");
        git(&origin, &["branch", "main", "master"]);
        git(&origin, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        if !stays {
            git(&origin, &["branch", "-D", "master"]);
        }
        let new = [("AGENTS.md", "root 2\n")];
        world.change("main", |copy| swap(copy, &APPROVED, &new));
        world.step("take_master", TASK).unwrap();
        assert_eq!(rules(&world.run(TASK)), pairs(&new), "{stays}");
    }
}

/// This is a wall. With no readable notebook, the step does not know the goal.
/// It also then takes no rules file from the trial branch.
#[test]
fn a_bad_notebook_gives_no_rules_of_the_trial_branch() {
    let world = after_a_task("master", &APPROVED);
    copy_task(&world);
    let path = world.run(TASK).join("state.json");
    fs::write(path, "no JSON\n").unwrap();
    world.step("take_master", TASK).unwrap();
    assert_eq!(rules(&world.run(TASK)), pairs(&APPROVED));
}

/// The maximum length of the error line. `status` shows only the first 300
/// characters of a note.
const LINE: usize = 200;

/// This is a wall. If `origin` gives no default branch, the step does not use
/// the rules files of the trial branch. It stops the run.
#[test]
fn a_goal_with_no_default_branch_stops_before_the_merge() {
    let world = after_a_task("master", &APPROVED);
    let work = copy_task(&world);
    let before = head(&work);
    world.commit(TRIAL, "late.txt", "late\n");
    let origin = world.base.join("origin.git");
    git(&origin, &["symbolic-ref", "HEAD", "refs/heads/none"]);
    let out = take_master(&world);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    let error = String::from_utf8_lossy(&out.stderr);
    let line = error.lines().find(|l| l.contains("default branch"));
    let line = line.unwrap_or_else(|| panic!("no such line: {error}"));
    let next = format!("codeumbrella resume {TASK}");
    for word in ["origin", next.as_str()] {
        assert!(line.contains(word), "{word}: {line}");
    }
    assert!(line.chars().count() <= LINE, "{line}");
    assert_eq!(head(&work), before, "a merge");
    assert_eq!(rules(&world.run(TASK)), pairs(&APPROVED));
}

/// The branches that a clone of only `master` fetches.
const ONE_BRANCH: &str = "+refs/heads/master:refs/remotes/origin/master";

/// A run id with the usual length. [`TASK`] is shorter.
const FULL_ID: &str = "run-1700000000-0000";

/// Sets the branches that the project fetches from `origin`.
fn set_fetch(world: &World, branches: &str) {
    let args = ["config", "remote.origin.fetch", branches];
    git(&world.project, &args);
}

/// The project is a clone of one branch, and `origin` gets a new default
/// branch. The branch of before can stay or go away. The first start gives
/// the error. The test does what the error tells, and the second start is
/// good.
#[test]
fn the_next_step_of_the_error_works_in_a_clone_of_one_branch() {
    for stays in [true, false] {
        let world = after_a_task("master", &APPROVED);
        let work = copy_task(&world);
        let before = head(&work);
        set_fetch(&world, ONE_BRANCH);
        let origin = world.base.join("origin.git");
        git(&origin, &["branch", "main", "master"]);
        git(&origin, &["symbolic-ref", "HEAD", "refs/heads/main"]);
        if !stays {
            git(&origin, &["branch", "-D", "master"]);
        }
        let new = [("AGENTS.md", "root 2\n")];
        world.change("main", |copy| swap(copy, &APPROVED, &new));
        let out = take_master(&world);
        assert_eq!(out.status.code(), Some(2), "{stays}: {out:?}");
        assert_eq!(head(&work), before, "{stays}: a merge");
        assert_eq!(rules(&world.run(TASK)), pairs(&APPROVED), "{stays}");
        let error = String::from_utf8_lossy(&out.stderr);
        let line = error.lines().find(|l| l.contains("default branch"));
        let line = line.unwrap_or_else(|| panic!("no such line: {error}"));
        let full = line.replace(TASK, FULL_ID);
        assert!(full.chars().count() <= LINE, "{full}");
        // The error gives the value of the setting and then the command.
        let value = line.split_once("set remote.origin.fetch to ");
        let value = value.and_then(|(_, end)| end.split_once(". "));
        let (value, next) = value.unwrap_or_else(|| panic!("no value: {line}"));
        let resume = format!("codeumbrella resume {TASK}");
        assert!(next.contains(&resume), "{next}");
        set_fetch(&world, value);
        world.step("take_master", TASK).unwrap();
        assert_eq!(rules(&world.run(TASK)), pairs(&new), "{stays}");
    }
}

// ---------------------------------------------------------------------
// An error
// ---------------------------------------------------------------------

/// Each step that makes a new work copy. `true`: in a task run of a goal.
const COPIES: [(&str, bool); 3] = [("copy", false), ("copy", true), ("copy_goal", false)];

/// A rules file and a page. An error for one of them is an error of the step.
const KINDS: [&str; 2] = ["AGENTS.md", "docs/page.md"];

/// A project with one file, before a step of [`COPIES`].
fn before_copy(file: &str, in_goal: bool) -> Project {
    let project = Project::with(&[(file, "root\n")]);
    if in_goal {
        project.put_into_goal();
    }
    project
}

#[test]
fn a_git_error_at_each_copy_is_bad_and_makes_no_folder() {
    for (name, in_goal) in COPIES {
        for file in KINDS {
            // With no error, the same step is good.
            let project = before_copy(file, in_goal);
            project.good(name);
            let want = pairs(&[(file, "root\n")]);
            assert_eq!(rules(&project.run()), want, "{name}, {in_goal}");
            for call in ["ls-tree", "cat-file"] {
                let project = before_copy(file, in_goal);
                let out = project.start(name, call);
                let what = format!("{name}, {in_goal}, {file}, {call}");
                assert!(!out.status.success(), "{what}: {out:?}");
                let folder = project.run().join("approved-rules");
                assert!(!folder.exists(), "{what}: a folder with no full list");
            }
        }
    }
}

#[test]
fn a_write_error_at_each_copy_is_bad_and_makes_no_folder() {
    for (name, in_goal) in COPIES {
        let project = before_copy("AGENTS.md", in_goal);
        let run = project.run();
        // This file is there before, so only the new folder gets the error.
        put(&run, &[("lessons.before.md", "")]);
        let out = project.start(name, CLOSE);
        set_mode(&run, 0o755);
        assert!(!out.status.success(), "{name}, {in_goal}: {out:?}");
        let folder = run.join("approved-rules");
        assert!(!folder.exists(), "{name}, {in_goal}: a folder");
    }
}

/// The exit status 1 starts a builder, who cannot repair such an error.
#[test]
fn a_git_error_at_take_master_stops_the_run_before_the_merge() {
    for call in ["ls-tree", "cat-file"] {
        for file in KINDS {
            let files = [(file, "root\n")];
            let project = Project::with(&files);
            project.copy();
            let before = head(&project.work());
            project.push(&[(file, "root 2\n")], &[]);
            let out = project.start("take_master", call);
            let what = format!("{call}, {file}");
            assert_eq!(out.status.code(), Some(2), "{what}: {out:?}");
            assert_eq!(head(&project.work()), before, "{what}: a merge");
            assert_eq!(rules(&project.run()), pairs(&files), "{what}");
        }
    }
}

/// Lets the owner write in a folder, or not.
fn set_mode(folder: &Path, mode: u32) {
    let mode = fs::Permissions::from_mode(mode);
    fs::set_permissions(folder, mode).unwrap();
}

#[test]
fn a_write_error_at_take_master_stops_the_run_before_the_merge() {
    let files = [("AGENTS.md", "root\n")];
    let project = Project::with(&files);
    project.copy();
    // The first start makes each other file of the step.
    project.good("take_master");
    let before = head(&project.work());
    project.push(&[("AGENTS.md", "root 2\n")], &[]);
    set_mode(&project.run(), 0o555);
    let out = project.start("take_master", "");
    set_mode(&project.run(), 0o755);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
    assert_eq!(head(&project.work()), before, "a merge");
    assert_eq!(rules(&project.run()), pairs(&files));
}
