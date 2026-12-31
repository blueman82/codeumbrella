//! Tests of the push of the approved tests and of the checked commit. The
//! commands of the default sheet run with actual git folders. The tests of
//! the merge use the helper `Flow` of `merge_head.rs`. No worker and no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_head::Flow;

use codeumbrella::graph::Graph;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;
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

    /// Runs the commands of a step as the supervisor does. An error text
    /// starts with the name of the step.
    fn step(&self, name: &str) -> Result<(), String> {
        for words in &self.graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", "run-1"));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(self.project());
            command.env("GIT_CONFIG_GLOBAL", "/dev/null");
            command.env("GIT_CONFIG_SYSTEM", "/dev/null");
            let out = command.output().unwrap();
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                return Err(format!("{name}: {error}"));
            }
        }
        Ok(())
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
