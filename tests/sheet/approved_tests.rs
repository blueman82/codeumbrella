//! Tests of the push of the approved tests and of the checked commit. Also
//! of the look for passwords and keys before a push. The commands of the
//! default sheet run with actual git folders. The tests of
//! the merge use the helper `Flow` of `merge_head.rs`. No worker and no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{self, GOAL, TRIAL};
use crate::merge_head::Flow;

use codeumbrella::graph::Graph;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// The run folder, from the project folder.
const RUN: &str = ".codeumbrella/runs/run-1";

/// The full name of the run branch.
const HEADS: &str = "refs/heads/codeumbrella/run-1";

/// The approved test of most tests of this file.
const TEST: &str = "tests/x.rs";

/// A file of the project that names each test.
const MAIN: &str = "tests/main.rs";

/// The text of that file before the run.
const BASE: &str = "mod a;\nmod m;\nmod z;\n";

/// Files that name each test, for different tools. Each row has the file, its
/// text, a lesson test and the new line for that lesson test.
const LISTS: [[&str; 4]; 3] = [
    [MAIN, BASE, "tests/lesson_b.rs", "mod lesson_b;\n"],
    [
        "spec/all.test.js",
        "import './a.js';\nimport './m.js';\nimport './z.js';\n",
        "spec/lesson_b.js",
        "import './lesson_b.js';\n",
    ],
    [
        "check/CMakeLists.txt",
        "add_test(a a.c)\nadd_test(m m.c)\nadd_test(z z.c)\n",
        "check/lesson_b.c",
        "add_test(lesson_b lesson_b.c)\n",
    ],
];

/// The text of a lesson test, with the names of two test functions.
const LESSON: &str = "fn it_keeps_a() {}\ntest('it keeps b', f)\n";

/// Runs `git` in a folder with no settings of the computer. Gives its text.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// Writes a file and the folders above it.
fn put(base: &Path, rel: &str, body: &str) {
    let path = base.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// Commits each change of a git folder. Gives the commit.
fn commit(dir: &Path, subject: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "--quiet", "-m", subject]);
    git(dir, &["rev-parse", "HEAD"])
}

/// The count of the setups that made [`SETUP`].
static FULL_SETUPS: AtomicU32 = AtomicU32::new(0);

/// The folder of a new [`World`]. Each test gets a copy of it.
static SETUP: LazyLock<common::Kept> = LazyLock::new(|| {
    FULL_SETUPS.fetch_add(1, Ordering::SeqCst);
    let world = World::empty();
    world.make();
    common::Kept::read(&world.base)
});

/// A server copy, a project with that `origin`, and the folder of `run-1`
/// with its work copy and its papers.
pub struct World {
    /// The folder of the server and the project.
    pub base: common::TempDir,
    graph: Graph,
}

impl World {
    /// Makes a copy of the shared setup. The paper `tests` has only
    /// `README.md`, and no step ran.
    pub fn new() -> Self {
        let world = Self::empty();
        SETUP.write(&world.base);
        // The files of the copy have new times, so git reads them again.
        git(&world.work(), &["status", "--porcelain"]);
        world
    }

    /// How many times this `process` made the shared setup.
    pub fn full_setups() -> u32 {
        FULL_SETUPS.load(Ordering::SeqCst)
    }

    /// The world of a new empty folder.
    fn empty() -> Self {
        Self {
            base: common::temp_folder("approved"),
            graph: common::default_sheet(),
        }
    }

    /// Makes the first folders.
    fn make(&self) {
        let (server, project) = (self.server(), self.project());
        fs::create_dir_all(&server).unwrap();
        fs::create_dir_all(&project).unwrap();
        let branch = "--initial-branch=master";
        git(&server, &["init", "--quiet", "--bare", branch]);
        git(&project, &["init", "--quiet", branch]);
        put(&project, "README.md", "mine\n");
        put(&project, MAIN, BASE);
        commit(&project, "first");
        let url = server.display().to_string();
        git(&project, &["remote", "add", "origin", &url]);
        git(&project, &["push", "--quiet", "origin", "master"]);
        put(&self.run(), "papers/pr/title.txt", "A title\n");
        put(&self.run(), "papers/pr/body.md", "A text\n");
        self.paper("README.md", "how to run the tests\n");
        let work = self.work();
        let to = work.display().to_string();
        let words = ["clone", "--quiet", "--no-hardlinks", ".", &to];
        git(&project, &words);
        git(&work, &["config", "user.name", "t"]);
        git(&work, &["config", "user.email", "t@t"]);
    }

    /// A world after a yes for these approved tests.
    fn with(tests: &[(&str, &str)]) -> Self {
        let world = Self::new();
        for (rel, body) in tests {
            world.paper(rel, body);
        }
        world.yes();
        world
    }

    /// Runs the two steps that come after a yes for the tests.
    fn yes(&self) {
        self.good("mark");
        self.good("copy_tests");
    }

    /// The learner adds a lesson test, and `tests.txt` has its path.
    fn lesson(&self, list: &str, test: &str, line: &str) {
        self.lesson_as(test, list, test, line);
    }

    /// The learner adds the lesson test `test`, and `tests.txt` has `name`.
    /// Its line comes after the first line of the file `list`.
    fn lesson_as(&self, name: &str, list: &str, test: &str, line: &str) {
        let paper = self.run().join("papers/lessons");
        put(&paper, "tests.txt", &format!("{name}\n"));
        let work = self.work();
        put(&work, test, LESSON);
        let old = fs::read_to_string(work.join(list)).unwrap();
        let (first, rest) = old.split_once('\n').unwrap();
        put(&work, list, &format!("{first}\n{line}{rest}"));
        commit(&work, "a lesson test");
    }

    /// A different run merges this text of a file into master.
    fn other_run(&self, rel: &str, body: &str) {
        let other = self.base.join("other");
        let from = self.server().display().to_string();
        let to = other.display().to_string();
        git(&self.project(), &["clone", "--quiet", &from, &to]);
        put(&other, rel, body);
        commit(&other, "a different run");
        git(&other, &["push", "--quiet", "origin", "HEAD:master"]);
    }

    /// The text of a file in the last commit of the work copy.
    fn text(&self, rel: &str) -> String {
        git(&self.work(), &["show", &format!("HEAD:{rel}")])
    }

    fn server(&self) -> PathBuf {
        self.base.join("server.git")
    }

    fn project(&self) -> PathBuf {
        self.base.join("project")
    }

    fn run(&self) -> PathBuf {
        self.project().join(RUN)
    }

    fn work(&self) -> PathBuf {
        self.run().join("work")
    }

    /// Writes a file of the paper `tests`.
    fn paper(&self, rel: &str, body: &str) {
        put(&self.run().join("papers/tests"), rel, body);
    }

    /// Runs the commands of a step as the supervisor does, up to the first
    /// bad one. Gives the output of the last command.
    fn output(&self, name: &str) -> Output {
        let mut last = None;
        for words in &self.graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", "run-1"));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(self.project());
            command.env("GIT_CONFIG_GLOBAL", "/dev/null");
            command.env("GIT_CONFIG_SYSTEM", "/dev/null");
            let out = command.output().unwrap();
            let good = out.status.success();
            last = Some(out);
            if !good {
                break;
            }
        }
        last.expect("a step with a command")
    }

    /// Runs the commands of a step. An error text starts with the name of the
    /// step.
    fn step(&self, name: &str) -> Result<(), String> {
        let out = self.output(name);
        if out.status.success() {
            return Ok(());
        }
        let error = String::from_utf8_lossy(&out.stderr);
        Err(format!("{name}: {error}"))
    }

    /// Runs a step that must be good.
    fn good(&self, name: &str) {
        assert_eq!(self.step(name), Ok(()));
    }

    /// The list of the approved tests that `copy_tests` wrote.
    fn list(&self) -> String {
        let path = self.run().join("approved-tests");
        fs::read_to_string(path).expect("no list of the approved tests")
    }

    /// Runs the steps from the first check to the push.
    fn send(&self) -> Result<(), String> {
        for name in ["size_check", "no_locked_files", "push"] {
            self.step(name)?;
        }
        Ok(())
    }

    /// The commit of the run branch on the server. Empty with no branch.
    fn tip(&self) -> String {
        let format = "--format=%(objectname)";
        git(&self.server(), &["for-each-ref", format, HEADS])
    }

    /// `push` must refuse the branch. Gives the error text.
    fn refused(&self) -> String {
        let error = self.send().expect_err("a good push");
        self.nothing_sent(&error);
        error
    }

    /// Checks that `push` gave this error and that nothing went to GitHub.
    fn nothing_sent(&self, error: &str) {
        assert!(error.starts_with("push: "), "{error}");
        assert!(error.contains("resume"), "{error}");
        assert_eq!(self.tip(), "", "{error}");
        assert!(!self.run().join("pushed").exists(), "{error}");
    }

    /// The run branch of the work copy must go to GitHub.
    fn sent(&self) {
        assert_eq!(self.send(), Ok(()));
        let head = git(&self.work(), &["rev-parse", HEADS]);
        assert_eq!(self.tip(), head);
        let pushed = fs::read_to_string(self.run().join("pushed"));
        assert_eq!(pushed.unwrap().trim(), head);
    }
}

// ---------------------------------------------------------------------
// The approved tests
// ---------------------------------------------------------------------

/// This test is good before the work too. It is a guard of today.
#[test]
fn unchanged_approved_tests_go_to_github() {
    let w = World::with(&[(TEST, "one\n")]);
    // The builder changes other files, also the `README.md` of the project.
    put(&w.work(), "src.txt", "code\n");
    put(&w.work(), "tests/more.rs", "a test of the builder\n");
    put(&w.work(), "README.md", "changed\n");
    commit(&w.work(), "build");
    w.sent();
}

#[test]
fn a_changed_approved_test_does_not_go_to_github() {
    for kind in ["text", "mode", "gone", "link"] {
        let w = World::with(&[(TEST, "one\n"), ("tests/y.rs", "y\n")]);
        let path = w.work().join(TEST);
        match kind {
            "text" => fs::write(&path, "two\n").unwrap(),
            "mode" => {
                let open = fs::Permissions::from_mode(0o755);
                fs::set_permissions(&path, open).unwrap();
            }
            _ => fs::remove_file(&path).unwrap(),
        }
        if kind == "link" {
            symlink("y.rs", &path).unwrap();
        }
        commit(&w.work(), "change a test");
        let error = w.refused();
        assert!(error.contains(TEST), "{kind}: {error}");
        assert!(!error.contains("tests/y.rs"), "{kind}: {error}");
    }
}

#[test]
fn a_branch_with_the_approved_test_again_goes_to_github() {
    let w = World::with(&[(TEST, "one\n")]);
    put(&w.work(), TEST, "two\n");
    commit(&w.work(), "change a test");
    w.refused();
    put(&w.work(), TEST, "one\n");
    commit(&w.work(), "copy the paper file again");
    w.sent();
}

/// Git reads each name as plain text and not as a pattern.
#[test]
fn a_test_with_an_unusual_name_is_compared_too() {
    let names = ["tests/with space.js", "tests/[id].js", "tests/a\"b.js"];
    for name in names {
        let w = World::with(&[(name, "one\n")]);
        // The pattern `[id]` finds this file.
        put(&w.work(), "tests/i.js", "of the builder\n");
        commit(&w.work(), "build");
        w.sent();
        let w = World::with(&[(name, "one\n")]);
        put(&w.work(), name, "two\n");
        commit(&w.work(), "change a test");
        let error = w.refused();
        assert!(error.contains(name), "{name}: {error}");
    }
}

/// The last yes counts. A test that is not in the paper at that time is not
/// an approved test.
#[test]
fn only_the_tests_of_the_last_yes_count() {
    let w = World::with(&[(TEST, "one\n"), ("tests/old.rs", "o\n")]);
    w.paper(TEST, "two\n");
    let old = w.run().join("papers/tests/tests/old.rs");
    fs::remove_file(old).unwrap();
    w.yes();
    fs::remove_file(w.work().join("tests/old.rs")).unwrap();
    commit(&w.work(), "build");
    w.sent();
    // The version of the first yes is not good.
    let w = World::with(&[(TEST, "one\n")]);
    w.paper(TEST, "two\n");
    w.yes();
    put(&w.work(), TEST, "one\n");
    commit(&w.work(), "put the first version back");
    let error = w.refused();
    assert!(error.contains(TEST), "{error}");
}

/// The list is there and empty, so `push` does not refuse the branch.
#[test]
fn a_paper_with_no_test_file_goes_to_github() {
    let w = World::with(&[]);
    assert_eq!(w.list().trim(), "");
    put(&w.work(), "docs.md", "a text\n");
    commit(&w.work(), "build");
    w.sent();
}

#[test]
fn with_no_list_of_the_approved_tests_nothing_goes_to_github() {
    let w = World::with(&[(TEST, "one\n")]);
    fs::remove_file(w.run().join("approved-tests")).unwrap();
    let error = w.refused();
    assert!(error.contains("approved-tests"), "{error}");
}

/// A worker can set these flags in the index of the work copy. Then git does
/// not see the new version of the paper test.
#[test]
fn a_flag_in_the_index_does_not_keep_the_version_of_before() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let w = World::with(&[(TEST, "one\n")]);
        git(&w.work(), &["update-index", flag, TEST]);
        w.paper(TEST, "two\n");
        if w.step("copy_tests").is_ok() {
            let args = ["show", "HEAD:tests/x.rs"];
            assert_eq!(git(&w.work(), &args), "two", "{flag}");
        } else {
            // The list of the first yes must not count.
            w.refused();
        }
    }
}

/// Git can change the line ends when it adds a file. The list has the object
/// that git made, and such a change is not a difference.
#[test]
fn a_test_with_crlf_line_ends_goes_to_github() {
    for (rule, stored) in [("text", "one\ntwo"), ("text=auto", "one\r\ntwo")] {
        let w = World::new();
        if rule == "text=auto" {
            // With this rule, git keeps the CRLF of a file that had it.
            put(&w.work(), TEST, "old\r\n");
            commit(&w.work(), "a file with CRLF");
        }
        put(&w.work(), ".gitattributes", &format!("*.rs {rule}\n"));
        commit(&w.work(), "a rule for the line ends");
        w.paper(TEST, "one\r\ntwo\r\n");
        w.yes();
        assert_eq!(git(&w.work(), &["show", "HEAD:tests/x.rs"]), stored);
        let object = git(&w.work(), &["rev-parse", "HEAD:tests/x.rs"]);
        let list = w.list();
        assert!(list.contains(&object), "{rule}: {list}");
        w.sent();
    }
}

// ---------------------------------------------------------------------
// The permitted new lines
// ---------------------------------------------------------------------

/// The learner puts the line of its test into an approved file. No part of
/// the step knows the language or the folder of the project.
#[test]
fn the_line_of_a_lesson_test_goes_to_github() {
    for [list, body, test, line] in LISTS {
        let w = World::with(&[(list, body)]);
        assert!(w.list().contains(list), "{list}: {}", w.list());
        w.lesson(list, test, line);
        assert!(w.text(list).contains(line.trim()), "{list}");
        w.sent();
    }
}

/// The learner writes the name of the test function into `tests.txt`. The
/// line in the approved file has only the name of the new file.
#[test]
fn the_line_of_a_lesson_test_with_a_function_name_goes_to_github() {
    let names = ["it_keeps_a", "it keeps b", "lesson_b::it_keeps_a"];
    for [list, body, test, line] in LISTS {
        for name in names {
            let w = World::with(&[(list, body)]);
            assert!(w.list().contains(list), "{list}: {}", w.list());
            w.lesson_as(name, list, test, line);
            let want = w.text(list);
            assert!(want.contains(line.trim()), "{list}: {want}");
            w.sent();
            // The copy after a second yes keeps that line too.
            w.yes();
            assert_eq!(w.text(list), want, "{list}: {name}");
            w.sent();
        }
    }
}

/// Only a file that the branch adds can give the name for such a line. An
/// approved test and a file of master also have the function `it_keeps_a`.
#[test]
fn a_function_name_permits_no_line_of_a_different_file() {
    let changes = [
        ("a file with no such test", "fn b() {}\n", "mod builder;\n"),
        ("a longer name", "fn it_keeps_a_b() {}\n", "mod builder;\n"),
        ("an approved test", "", "mod x;\n"),
        ("a file of master", "", "mod far;\n"),
    ];
    for (kind, body, line) in changes {
        let w = World::with(&[(MAIN, BASE), (TEST, LESSON)]);
        w.other_run("tests/far.rs", LESSON);
        w.good("take_master");
        let lesson = "tests/lesson_b.rs";
        w.lesson_as("it_keeps_a", MAIN, lesson, "mod lesson_b;\n");
        let good = fs::read_to_string(w.work().join(MAIN)).unwrap();
        put(&w.work(), "tests/builder.rs", body);
        put(&w.work(), MAIN, &format!("{good}{line}"));
        commit(&w.work(), kind);
        let error = w.refused();
        assert!(error.contains(MAIN), "{kind}: {error}");
        assert!(!error.contains(TEST), "{kind}: {error}");
        // With only the line of the lesson test, the push is good.
        put(&w.work(), MAIN, &good);
        commit(&w.work(), "remove the line");
        w.sent();
    }
}

/// The same change also has the good line of a lesson test.
#[test]
fn a_different_change_of_that_file_does_not_go_to_github() {
    let changes = [
        ("a changed line", "mod y;\n"),
        ("a line that is gone", ""),
        ("a line with no name", "#[cfg(no)]\nmod z;\n"),
        ("a test of the builder", "mod builder;\nmod z;\n"),
        ("a longer name", "mod lesson_bc;\nmod z;\n"),
    ];
    for (kind, new) in changes {
        let w = World::with(&[(MAIN, BASE), (TEST, "one\n")]);
        w.lesson(MAIN, "tests/lesson_b.rs", "mod lesson_b;\n");
        let text = fs::read_to_string(w.work().join(MAIN)).unwrap();
        put(&w.work(), MAIN, &text.replace("mod z;\n", new));
        commit(&w.work(), kind);
        let error = w.refused();
        assert!(error.contains(MAIN), "{kind}: {error}");
        assert!(!error.contains(TEST), "{kind}: {error}");
    }
}

/// The paper does not have the line of the lesson test. The copy after a
/// second yes must not remove that line.
#[test]
fn a_second_yes_keeps_the_line_of_a_lesson_test() {
    for [list, body, test, line] in LISTS {
        for last in ["", "a new last line\n"] {
            let w = World::with(&[(list, body)]);
            w.lesson(list, test, line);
            // The planner can also correct the same file.
            w.paper(list, &format!("{body}{last}"));
            w.yes();
            let (first, rest) = body.split_once('\n').unwrap();
            let want = format!("{first}\n{line}{rest}{last}");
            assert_eq!(w.text(list), want.trim(), "{list}");
            w.sent();
        }
    }
}

/// One of the two new lines does not name a test.
#[test]
fn the_lines_of_a_different_run_stay_and_go_to_github() {
    let mine = format!("{BASE}mod mine;\n");
    let w = World::with(&[(MAIN, &mine)]);
    let new = "#[path = \"far/away.rs\"]\nmod other;\n";
    w.other_run(MAIN, &format!("{new}{BASE}"));
    w.good("take_master");
    let want = format!("{new}{mine}");
    assert_eq!(w.text(MAIN), want.trim());
    w.sent();
    w.yes();
    assert_eq!(w.text(MAIN), want.trim());
    w.sent();
}

// ---------------------------------------------------------------------
// The checked commit
// ---------------------------------------------------------------------

#[test]
fn a_commit_after_the_checks_does_not_go_to_github() {
    let w = World::with(&[(TEST, "one\n")]);
    w.good("size_check");
    let checked = git(&w.work(), &["rev-parse", HEADS]);
    put(&w.work(), "late.txt", "x\n");
    let late = commit(&w.work(), "late");
    w.good("no_locked_files");
    let error = w.step("push").expect_err("a good push");
    w.nothing_sent(&error);
    for sha in [checked, late] {
        assert!(error.contains(&sha), "{sha}: {error}");
    }
    // The checks see the new commit, and then it goes to GitHub.
    w.sent();
}

#[test]
fn with_no_record_of_the_checks_nothing_goes_to_github() {
    for text in [None, Some(""), Some("master\n")] {
        let w = World::with(&[(TEST, "one\n")]);
        w.good("size_check");
        let record = w.run().join("tested");
        fs::remove_file(&record).unwrap();
        if let Some(text) = text {
            fs::write(&record, text).unwrap();
        }
        w.good("no_locked_files");
        let error = w.step("push").expect_err("a good push");
        w.nothing_sent(&error);
        assert!(error.contains("tested"), "{text:?}: {error}");
    }
}

/// A bad check must not keep the record of an earlier good check.
#[test]
fn a_bad_size_check_leaves_no_record() {
    let w = World::with(&[(TEST, "one\n")]);
    w.good("size_check");
    let record = w.run().join("tested");
    assert!(record.is_file(), "no record");
    put(&w.work(), "AGENTS.md", &"a\n".repeat(231));
    commit(&w.work(), "a large file");
    let error = w.step("size_check").expect_err("a good check");
    assert!(error.contains("AGENTS.md"), "{error}");
    assert!(!record.exists(), "a record after a bad check");
}

#[test]
fn the_record_and_the_pushed_commit_are_the_same_at_the_question() {
    let flow = Flow::at_approval();
    let record = fs::read_to_string(flow.run.dir.join("tested"));
    assert_eq!(record.unwrap().trim(), flow.pushed());
}

#[test]
fn a_merge_needs_the_record_of_the_pushed_commit() {
    for text in [None, Some(String::new()), Some("1".repeat(40))] {
        let mut flow = Flow::at_approval();
        let record = flow.run.dir.join("tested");
        fs::remove_file(&record).unwrap();
        if let Some(text) = &text {
            fs::write(&record, text).unwrap();
        }
        flow.yes();
        flow.stopped_at("merge");
        let error = flow.error();
        assert!(error.contains("tested"), "{text:?}: {error}");
        assert_eq!(flow.merge_calls(), 0, "{text:?}");
        flow.wrote_nothing();
    }
}

/// A worker can give a commit of the work copy false parents. The merge base
/// then has none of the lines of master, so each of those lines counts as new.
#[test]
fn a_false_merge_base_of_a_worker_does_not_change_the_record() {
    for file in ["info/grafts", "shallow"] {
        let w = World::with(&[(MAIN, BASE)]);
        let work = w.work();
        // Each commit has its own message, so no two are the same commit.
        let made = |name: &str, tree: &str, parents: &[&str]| {
            let mut words = vec!["commit-tree", "-m", name, tree];
            for parent in parents {
                words.extend(["-p", parent]);
            }
            git(&work, &words)
        };
        // Master has `BASE` in `base`. Its parent `old` has no file.
        let empty = git(&work, &["mktree"]);
        let full = git(&work, &["rev-parse", "origin/master^{tree}"]);
        let old = made("old", &empty, &[]);
        let base = made("base", &full, &[&old]);
        let yes = made("yes", &full, &[&base]);
        let other = made("other", &full, &[&base]);
        let first = made("first", &full, &[&yes, &old]);
        let tip = made("tip", &full, &[&other, &old]);
        fs::write(w.run().join("first-yes.txt"), &first).unwrap();
        fs::write(w.run().join("default-commit.txt"), &tip).unwrap();
        // A line of master a second time, which `push` refuses.
        put(&work, MAIN, &format!("{BASE}mod a;\n"));
        commit(&work, "a second line");
        // In the two files, a line with one commit takes its parents away.
        let text = format!("{yes}\n{other}\n");
        fs::write(work.join(".git").join(file), text).unwrap();
        w.good("size_check");
        let record = fs::read_to_string(w.run().join("compared-tests"));
        let last = record.unwrap().lines().last().unwrap().to_owned();
        assert_eq!(last, format!("changed approved tests: {MAIN}"), "{file}");
    }
}

// ---------------------------------------------------------------------
// The look for passwords and keys
// ---------------------------------------------------------------------

/// The command of the person, from the project folder.
const COMMAND: &str = ".codeumbrella/find-keys";

/// The value that the simulated command finds. It is no actual password.
const VALUE: &str = "FAKE-VALUE-31415";

/// A simulated command of the person. It keeps its words in a file, and the
/// folder of its start in a second file. It finds the change of a merge commit
/// only if its words make `git log` show that change. It always writes the
/// value to stderr, which no step can show or keep.
const FINDER: &str = r#"#!/bin/sh
echo "$1 $2" >> "$0.seen"
pwd -P >> "$0.place"
echo "a look for FAKE-VALUE-31415" >&2
git -C "$1" log -p $2 > /dev/null || exit 1
git -C "$1" log -p -U0 --no-color --format= $2 | awk '
  /^\+\+\+ b\// { file = substr($0, 7); next }
  /^@@ / { split($3, part, ","); line = substr(part[1], 2); next }
  /^\+/ {
    if ($0 ~ /FAKE-VALUE/) { print line, "test-rule", file; bad = 1 }
    line++
  }
  END { exit (bad ? 3 : 0) }'
"#;

/// A version script that writes the value into a version file.
const VERSION_SCRIPT: &str = r#"cd "$1" || exit 1
echo FAKE-VALUE-31415 > version.txt
git add version.txt
git diff --cached --quiet ||
  git -c user.name=t -c user.email=t@t commit --quiet -m Version
"#;

/// Writes the command of the person into a project.
fn put_command(project: &Path, text: &str) {
    put(project, COMMAND, text);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(project.join(COMMAND), mode).unwrap();
}

/// The two outputs of a command. They must not have the value.
fn shown(out: &Output) -> String {
    let one = String::from_utf8_lossy(&out.stdout);
    let two = String::from_utf8_lossy(&out.stderr);
    let text = format!("{one}{two}");
    assert!(!text.contains(VALUE), "the value is in: {text}");
    text
}

/// The error of a command. The supervisor shows only stderr after an error, so
/// a text in stdout does not count.
fn error_of(out: &Output) -> String {
    shown(out);
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The folders of a run folder that can have the value: the work copy and the
/// two copies of `join_master`.
const COPIES: [&str; 3] = ["work", "clean/joined", "clean/versions"];

/// No file of a run folder has the value as plain text. The folders of
/// [`COPIES`] and the objects of git do not count.
fn no_value_below(run: &Path) {
    let value = VALUE.as_bytes();
    let mut todo = vec![run.to_path_buf()];
    while let Some(folder) = todo.pop() {
        for entry in fs::read_dir(&folder).unwrap() {
            let entry = entry.unwrap();
            let (path, name) = (entry.path(), entry.file_name());
            let kind = entry.file_type().unwrap();
            let copy = COPIES.iter().any(|c| path == run.join(c));
            if kind.is_dir() && !copy && name != "objects" {
                todo.push(path);
            } else if kind.is_file() {
                let bytes = fs::read(&path).unwrap();
                let found = bytes.windows(value.len()).any(|w| w == value);
                assert!(!found, "the value is in {}", path.display());
            }
        }
    }
}

/// The simulated command started in the project folder, and each look was in
/// the folder `clean`.
fn looked_only_in(project: &Path, clean: &Path) {
    let place = project.join(format!("{COMMAND}.place"));
    let place = fs::read_to_string(place).expect("no start of the command");
    let top = fs::canonicalize(project).unwrap();
    for line in place.lines() {
        assert_eq!(Path::new(line), top, "a start in a different folder");
    }
    let seen = project.join(format!("{COMMAND}.seen"));
    let seen = fs::read_to_string(seen).expect("the command did not start");
    let clean = fs::canonicalize(clean).unwrap();
    for line in seen.lines() {
        let folder = line.split(' ').next().unwrap();
        let folder = fs::canonicalize(project.join(folder));
        assert_eq!(folder.unwrap(), clean, "{line}");
    }
}

impl World {
    /// A world after a yes, in a project with the simulated command.
    fn with_finder() -> Self {
        let world = Self::with(&[(TEST, "one\n")]);
        put_command(&world.project(), FINDER);
        world
    }

    /// The builder commits this text of a file. Gives the commit.
    fn build(&self, rel: &str, body: &str) -> String {
        put(&self.work(), rel, body);
        commit(&self.work(), &format!("change {rel}"))
    }

    fn head(&self) -> String {
        git(&self.work(), &["rev-parse", "HEAD"])
    }

    /// Runs the steps before `push`, which are good, and then `push`.
    fn push(&self) -> Output {
        self.good("size_check");
        self.good("no_locked_files");
        self.output("push")
    }

    /// The run stops at `push`, and nothing goes to GitHub. No branch and no
    /// record changes. Gives the error.
    fn stops(&self, kind: &str) -> String {
        let (tip, head) = (self.tip(), self.head());
        let record = self.run().join("pushed");
        let pushed = fs::read_to_string(&record).ok();
        let out = self.push();
        let error = error_of(&out);
        assert!(!out.status.success(), "{kind}: a good push");
        for want in [COMMAND, "codeumbrella resume run-1"] {
            assert!(error.contains(want), "{kind}: no {want}: {error}");
        }
        assert_eq!(self.tip(), tip, "{kind}: {error}");
        assert_eq!(fs::read_to_string(&record).ok(), pushed, "{kind}");
        no_value_below(&self.run());
        let clean = self.run().join("clean");
        assert_eq!(self.head(), head, "{kind}");
        assert_eq!(git(&clean, &["rev-parse", HEADS]), head, "{kind}");
        let tested = fs::read_to_string(self.run().join("tested"));
        assert_eq!(tested.unwrap().trim(), head, "{kind}");
        error
    }
}

/// The project did not give a command, so the push is the one of before.
#[test]
fn with_no_command_the_push_is_as_before_and_tells_it() {
    let w = World::with(&[(TEST, "one\n")]);
    let head = w.build("src.txt", &format!("{VALUE}\n"));
    let out = w.push();
    assert!(out.status.success(), "{}", shown(&out));
    assert_eq!(w.tip(), head);
    // Only stdout gets into the log after a good step.
    let text = String::from_utf8_lossy(&out.stdout);
    let lines = text.lines().filter(|l| l.contains(COMMAND));
    assert_eq!(lines.count(), 1, "{text}");
}

/// The command gets a copy with no files of a worker. Its second word selects
/// only the commits of the run.
#[test]
fn work_with_no_key_goes_to_github_after_the_look() {
    let w = World::with_finder();
    w.build("src.txt", "one\n");
    let head = w.build("src.txt", "two\n");
    w.sent();
    assert_eq!(w.tip(), head);
    let seen = w.project().join(format!("{COMMAND}.seen"));
    let seen = fs::read_to_string(seen).expect("the command did not start");
    let mut words = seen.lines().next().unwrap().split(' ');
    let copy = w.project().join(words.next().unwrap());
    let clean = w.run().join("clean");
    assert_eq!(fs::canonicalize(copy).unwrap(), clean);
    looked_only_in(&w.project(), &clean);
    no_value_below(&w.run());
    let mut args = vec!["log", "--format=%H"];
    args.extend(words);
    args.push("-s");
    let sorted = |text: String| {
        let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    };
    let looked = sorted(git(&clean, &args));
    let own = git(&w.work(), &["rev-list", "origin/master..HEAD"]);
    assert_eq!(looked, sorted(own));
}

/// The key can be in the files of today, or only in an earlier commit. Before
/// a second push, the branch on GitHub stays at its commit.
#[test]
fn a_key_stops_the_run_before_the_push() {
    let kinds = ["today", "earlier", "removed file", "second push"];
    for kind in kinds {
        let w = World::with_finder();
        if kind == "second push" {
            w.build("other.txt", "one\n");
            w.sent();
        }
        w.build("src.txt", &format!("a\nb\nword = {VALUE}\n"));
        match kind {
            "earlier" => {
                w.build("src.txt", "a\nb\n");
            }
            "removed file" => {
                fs::remove_file(w.work().join("src.txt")).unwrap();
                commit(&w.work(), "remove the file");
            }
            _ => {}
        }
        let error = w.stops(kind);
        let result = error.find("src.txt:3 test-rule");
        let result = result.unwrap_or_else(|| panic!("{kind}: {error}"));
        // `status` shows only the start of an error.
        for next in ["resume", "requeue"] {
            let next = format!("codeumbrella {next} run-1");
            let first = error[..result].contains(&next);
            assert!(first, "{kind}: no {next} before the result: {error}");
        }
    }
}

/// The name of a rule has 64 characters at the maximum, and the name of a file
/// can have a space. A `b/` before the name stays, because the person writes
/// that name into the accepted results.
#[test]
fn the_error_shows_the_file_the_line_and_the_rule_of_each_result() {
    let w = World::with_finder();
    w.build("src.txt", "one\n");
    w.build("two words.txt", "one\n");
    let long = "r".repeat(64);
    let second = format!("2 {long} src.txt");
    let output = [
        "1 test-rule src.txt",
        "7 test-rule b/src.txt",
        &second,
        "3 test-rule two words.txt",
    ];
    let output = output.map(|l| format!("echo '{l}'\n")).concat();
    put_command(&w.project(), &format!("#!/bin/sh\n{output}exit 3\n"));
    let error = w.stops("four results");
    let results = [
        "src.txt:1 test-rule".to_owned(),
        "b/src.txt:7 test-rule".to_owned(),
        format!("src.txt:2 {long}"),
        "two words.txt:3 test-rule".to_owned(),
    ];
    for want in results {
        assert!(error.contains(&want), "no {want}: {error}");
    }
}

/// The person accepts an example value. Then `resume` starts `push` again, and
/// the same commit goes to GitHub.
#[test]
fn an_accepted_value_goes_to_github_after_resume() {
    let w = World::with_finder();
    let head = w.build("src.txt", &format!("{VALUE}\n"));
    w.stops("an example value");
    // The command of the person does not give an accepted value.
    put_command(&w.project(), "#!/bin/sh\nexit 0\n");
    let out = w.output("push");
    let text = shown(&out);
    assert!(out.status.success(), "{text}");
    assert_eq!(w.tip(), head);
    // This push had a look, so it does not tell that no look ran.
    assert!(!text.contains(COMMAND), "{text}");
}

/// The project folder has a local commit with the value, and the run starts
/// there. GitHub does not have that commit.
#[test]
fn a_key_in_a_local_commit_of_the_project_does_not_go_to_github() {
    let w = World::new();
    let (project, work) = (w.project(), w.work());
    put(&project, "local.txt", &format!("{VALUE}\n"));
    git(&project, &["add", "local.txt"]);
    git(&project, &["commit", "--quiet", "-m", "local"]);
    git(&work, &["pull", "--quiet", "--ff-only"]);
    w.paper(TEST, "one\n");
    w.yes();
    put_command(&project, FINDER);
    w.build("local.txt", "no value\n");
    let error = w.stops("a local commit");
    assert!(error.contains("local.txt:1 test-rule"), "{error}");
}

/// A push with no command sent the value. Then a person removed the branch on
/// GitHub, but the folder `clean` has its name from before.
#[test]
fn a_removed_branch_on_github_hides_no_commit_from_the_look() {
    let w = World::with(&[(TEST, "one\n")]);
    w.build("src.txt", &format!("{VALUE}\n"));
    w.build("src.txt", "no value\n");
    w.sent();
    git(&w.server(), &["update-ref", "-d", HEADS]);
    put_command(&w.project(), FINDER);
    w.build("more.txt", "more\n");
    let error = w.stops("a removed branch");
    assert!(error.contains("src.txt:1 test-rule"), "{error}");
}

/// Master on GitHub has the value, for example in a test. The look selects no
/// commit of master, also after its merge into the run branch.
#[test]
fn a_key_in_the_merged_master_is_no_result_of_the_run() {
    let w = World::with_finder();
    w.build("src.txt", "one\n");
    w.other_run("far.txt", &format!("{VALUE}\n"));
    w.good("take_master");
    w.sent();
    looked_only_in(&w.project(), &w.run().join("clean"));
}

/// The builder writes the key into the correction of a `conflict`, or into a
/// new file of the merge commit. No other commit changes that new file.
#[test]
fn a_key_that_only_a_merge_commit_adds_does_not_go_to_github() {
    for file in ["a.txt", "only.txt"] {
        let w = World::with_finder();
        w.build("a.txt", "mine\n");
        w.other_run("a.txt", "far\n");
        w.step("take_master").expect_err("a merge with no conflict");
        put(&w.work(), "a.txt", "mine\nfar\n");
        w.build(file, &format!("{VALUE}\n"));
        let error = w.stops(file);
        let want = format!("{file}:1 test-rule");
        assert!(error.contains(&want), "no {want}: {error}");
    }
}

/// Git shows no change of a merge commit with three parents. So the look
/// cannot tell that such a commit has no key.
#[test]
fn a_merge_of_three_parents_stops_the_run() {
    let w = World::with_finder();
    let work = w.work();
    let side = |name: &str| {
        let words = ["commit-tree", "-m", name, "HEAD^{tree}", "-p", "HEAD"];
        git(&work, &words)
    };
    let (one, two) = (side("one"), side("two"));
    put(&work, "src.txt", &format!("{VALUE}\n"));
    git(&work, &["add", "-A"]);
    let tree = git(&work, &["write-tree"]);
    let mut words = vec!["commit-tree", "-m", "all", &tree];
    words.extend(["-p", "HEAD", "-p", &one, "-p", &two]);
    let all = git(&work, &words);
    git(&work, &["reset", "--quiet", "--hard", &all]);
    w.stops("three parents");
}

/// The text of the command does not show, because it can have the value.
#[test]
fn a_fault_of_the_command_stops_the_run_and_shows_no_output() {
    let w = World::with_finder();
    w.build("src.txt", "one\n");
    let faults = [
        format!("echo {VALUE}; echo {VALUE} >&2; exit 1"),
        "exit 2".to_owned(),
        "exit 127".to_owned(),
        "kill -9 $$".to_owned(),
        // A result with no line, or with a line that is not a result.
        "exit 3".to_owned(),
        format!("echo {VALUE}; exit 3"),
        format!("echo 1 {VALUE} src.txt; exit 3"),
        format!("echo 1 test-rule {VALUE}; exit 3"),
        "echo x test-rule src.txt; exit 3".to_owned(),
        "echo 1 Test-rule src.txt; exit 3".to_owned(),
        format!("echo 1 {} src.txt; exit 3", "r".repeat(65)),
        "echo 1 test-rule gone.txt; exit 3".to_owned(),
        format!("echo 1 test-rule src.txt; echo {VALUE}; exit 3"),
        // A result with the exit code for no key.
        "echo 1 test-rule src.txt".to_owned(),
    ];
    for body in faults {
        put_command(&w.project(), &format!("#!/bin/sh\n{body}\n"));
        w.stops(&body);
    }
    put_command(&w.project(), "#!/bin/sh\nexit 113\n");
    let error = w.stops("exit 113");
    assert!(error.contains("113"), "no exit code: {error}");
}

#[test]
fn a_command_that_is_no_executable_plain_file_stops_the_run() {
    let kinds = ["link", "no target", "mode", "second link", "folder"];
    for kind in kinds {
        let w = World::with_finder();
        w.build("src.txt", "one\n");
        let path = w.project().join(COMMAND);
        let other = w.base.join("other-command");
        match kind {
            "link" => {
                fs::rename(&path, &other).unwrap();
                symlink(&other, &path).unwrap();
            }
            "no target" => {
                fs::remove_file(&path).unwrap();
                symlink(&other, &path).unwrap();
            }
            "mode" => {
                let mode = fs::Permissions::from_mode(0o644);
                fs::set_permissions(&path, mode).unwrap();
            }
            "second link" => fs::hard_link(&path, &other).unwrap(),
            _ => {
                fs::remove_file(&path).unwrap();
                fs::create_dir(&path).unwrap();
            }
        }
        w.stops(kind);
    }
}

/// The version script of the project writes the value after the yes. The new
/// master also has the value, and the look selects no commit of master.
#[test]
fn join_master_looks_before_its_push() {
    let fault = format!("#!/bin/sh\necho {VALUE} >&2\nexit 113\n");
    let kinds = [
        (FINDER, "version.txt:1 test-rule", "version.txt"),
        (fault.as_str(), "find-keys", "113"),
    ];
    for (text, want, second) in kinds {
        let mut flow = Flow::at_approval();
        let clean = flow.run.dir.join("clean");
        let home = flow.home();
        let project = home.parent().unwrap();
        put_command(project, text);
        flow.set_version(VERSION_SCRIPT);
        flow.new_master("new.txt", &format!("{VALUE}\n"));
        let (tip, pushed) = (flow.tip(), flow.pushed());
        let branch = git(&clean, &["rev-parse", HEADS]);
        assert!(!flow.alone("join_master"), "{want}: a good merge");
        let note = flow.run.state.note.clone();
        assert!(!note.contains(VALUE), "{note}");
        assert!(flow.error().contains(want), "{note}");
        assert!(flow.error().contains(second), "no {second}: {note}");
        assert!(!flow.error().contains("new.txt"), "{note}");
        assert_eq!(flow.tip(), tip, "{note}");
        assert_eq!(flow.pushed(), pushed, "{note}");
        let now = git(&clean, &["rev-parse", HEADS]);
        assert_eq!(now, branch, "the branch of `clean` moved: {note}");
        no_value_below(&flow.run.dir);

        // With the value only in master, the push is as before.
        put_command(project, FINDER);
        flow.set_version("exit 0\n");
        let good = flow.alone("join_master");
        assert!(good, "{}", flow.run.state.note);
        assert_ne!(flow.tip(), tip);
        assert_eq!(flow.tip(), flow.pushed());
        looked_only_in(project, &clean);
    }
}

/// The new master also has the value, and the look selects no commit of master.
#[test]
fn copy_trial_looks_before_its_push() {
    let world = conductor::World::new();
    let script = world.project.join(".codeumbrella/set-version");
    fs::write(&script, VERSION_SCRIPT).unwrap();
    world.step("open_trial", GOAL).unwrap();
    let part = world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "new.txt", &format!("{VALUE}\n"));
    let next = format!("codeumbrella resume {GOAL}");
    let fault = format!("#!/bin/sh\necho {VALUE} >&2\nexit 113\n");
    let unknown = format!("#!/bin/sh\necho {VALUE}\nexit 3\n");
    let kinds = [
        (FINDER, "version.txt:1 test-rule", "version.txt"),
        (fault.as_str(), "find-keys", "113"),
        (unknown.as_str(), "find-keys", "3"),
    ];
    for (command, want, second) in kinds {
        put_command(&world.project, command);
        let error = world.step("copy_trial", GOAL).unwrap_err();
        assert!(!error.contains(VALUE), "{error}");
        assert!(error.contains(want), "no {want}: {error}");
        assert!(error.contains(second), "no {second}: {error}");
        assert!(!error.contains("new.txt"), "{error}");
        // The next step comes before the result. A fault has no result.
        let result = error.find("version.txt:1").unwrap_or(error.len());
        let first = error[..result].contains(&next);
        assert!(first, "no {next} at the start: {error}");
        assert_eq!(world.tip(TRIAL), part, "{error}");
        let run = world.run(GOAL);
        assert!(!run.join("trial-commit").exists(), "{error}");
        no_value_below(&run);
    }

    put_command(&world.project, FINDER);
    fs::write(&script, "exit 0\n").unwrap();
    world.step("copy_trial", GOAL).unwrap();
    assert_ne!(world.tip(TRIAL), part);
    looked_only_in(&world.project, &world.run(GOAL).join("clean"));
}
