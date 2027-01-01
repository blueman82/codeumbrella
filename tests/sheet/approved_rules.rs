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

/// The start of the line for a file that is not in the folder.
const SKIPPED: &str = "Not in approved-rules: ";

/// The file next to the folder. It tells that the folder has each file of its
/// commit. An earlier version of the factory wrote no such file.
const FULL: &str = "approved-rules.full";

/// The files that the setup of a test project adds. [`rules`] does not give
/// them.
const BASE: [&str; 2] = ["base.txt", "first.txt"];

/// The start of the value of `BAD_CALL` for a write error. The number of a
/// call comes after it. The run folder refuses each new file from that call on.
const CLOSE: &str = "close ";

/// The simulated `git`. It counts its calls in the file `CU_CALLS`. It gives
/// an error for the call with the number in `BAD_CALL`. Each other call goes
/// to the actual `git`.
const GIT: &str = r#"#!/bin/sh
echo call >> "$CU_CALLS"
n=$(($(wc -l < "$CU_CALLS")))
case $BAD_CALL in
"$n") echo "a simulated error" >&2; exit 1 ;;
"close $n") chmod 555 "$CU_RUN" ;;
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

/// Makes symbolic links in a folder. Each row has a path and the text of the
/// link.
fn put_links(dir: &Path, links: &[(&str, &str)]) {
    for (name, to) in links {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        symlink(to, path).unwrap();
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

/// The text of a file. A bad read stops the test with the path.
fn read(path: &Path) -> String {
    match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!("{}: {e}", path.display()),
    }
}

/// The rows as [`rules`] gives them.
fn pairs(files: &[(&str, &str)]) -> Vec<(String, String)> {
    let own = |&(name, text): &(&str, &str)| (name.to_owned(), text.to_owned());
    let mut all: Vec<(String, String)> = files.iter().map(own).collect();
    all.sort();
    all
}

/// The path and the text of each file in `approved-rules` of a run folder,
/// sorted. A symbolic link has `-> ` and its target as the text. The files of
/// [`BASE`] are not in the list.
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
            let name = path.strip_prefix(&top).unwrap();
            let name = name.display().to_string();
            if BASE.contains(&name.as_str()) {
                continue;
            }
            let text = if kind.is_symlink() {
                format!("-> {}", fs::read_link(&path).unwrap().display())
            } else {
                assert!(kind.is_file(), "no plain file: {name}");
                let bytes = fs::read(&path).unwrap();
                String::from_utf8_lossy(&bytes).into_owned()
            };
            found.push((name, text));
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

    /// Removes all files of the run folder but its notebook. So a step that
    /// makes a work copy can start again.
    fn empty(&self) {
        let run = self.run();
        set_mode(&run, 0o755);
        let state = fs::read(run.join("state.json")).unwrap();
        fs::remove_dir_all(&run).unwrap();
        fs::create_dir_all(&run).unwrap();
        fs::write(run.join("state.json"), state).unwrap();
    }

    /// Runs a step of the default sheet, up to its first bad command. Gives
    /// the output of the last command. The `git` call with the number
    /// `bad_call` gives an error. [`CLOSE`] gives a write error.
    fn start(&self, name: &str, bad_call: &str) -> Output {
        let graph = common::default_sheet();
        let bin = self.base.join("bin");
        let path = env::var("PATH").unwrap();
        fs::write(self.base.join("calls"), "").unwrap();
        let mut last = None;
        for words in &graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", ID));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(&self.dir);
            command.env("PATH", format!("{}:{path}", bin.display()));
            command.env("BAD_CALL", bad_call);
            command.env("CU_CALLS", self.base.join("calls"));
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

    /// The count of the `git` calls of the last [`Project::start`].
    fn calls(&self) -> usize {
        read(&self.base.join("calls")).lines().count()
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
        ("docs/AGENTS.md.txt", "a different name\n"),
        ("web/CLAUDE.md", "web\n"),
    ];
    let project = Project::with(&files);
    // A file with no commit is not approved.
    put(&project.dir, &[("new/AGENTS.md", "no commit\n")]);
    project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&files));
}

/// The files of an approved commit. Two of them have a text that removes a
/// `CLAUDE.md`. A page with such a text stays.
const PAGES: [(&str, &str); 16] = [
    (".claude/rules/one.md", "in a locked folder\n"),
    (".editorconfig", "a hidden name\n"),
    ("AGENTS.md", "root\n"),
    ("CONTRIBUTING", "no name end\n"),
    ("docs/MY-AGENTS.md", "a page\n"),
    ("docs/page.md.txt", "a text page\n"),
    ("docs/pagexmd", "no point\n"),
    ("docs/rules/more.rst", "more\n"),
    ("docs/rules/safety.md", "safety\n"),
    ("docs/style.txt", "style\n"),
    ("import.md", "@AGENTS.md\n"),
    ("same.md", "root\n"),
    ("src/main.rs", "code\n"),
    ("web/README.md", "web\n"),
    ("web/v 1/a b.txt", "a space\n"),
    ("web/v 1/é.md", "deep\n"),
];

/// A rules file can name each file of the project as a page. So the folder
/// has each file of the commit.
#[test]
fn copy_writes_each_file_of_the_base_commit() {
    let project = Project::with(&PAGES);
    // A page with no commit is not approved.
    let new = [
        ("docs/new.md", "no commit\n"),
        ("docs/new.txt", "no commit\n"),
    ];
    put(&project.dir, &new);
    project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&PAGES));
    let base = project.run().join("approved-rules/base.txt");
    assert_eq!(read(&base), "base\n");
}

/// Git changes a file with one of these lines when it writes the file, or it
/// does not write the file.
const ATTRIBUTES: &str = "*.md text eol=crlf
*.txt filter=loud
dated.rst export-subst
hidden export-ignore
id.rst ident
";

/// The bytes of a file that is not text.
const BYTES: [u8; 6] = [0, 0xff, b'\n', 0xfe, b'\r', b'\n'];

/// The person gave approval for the bytes of the commit. So no setting of git
/// changes them, and no command of a git setting starts.
#[test]
fn each_file_has_the_bytes_of_the_commit() {
    let files = [
        (".gitattributes", ATTRIBUTES),
        ("AGENTS.md", "root\n"),
        ("dated.rst", "$Format:%H$\n"),
        ("hidden/page.rst", "hidden\n"),
        ("id.rst", "$Id$\n"),
        ("style.txt", "quiet\n"),
    ];
    let project = Project::new(|dir| {
        let loud = "sed s/quiet/loud/";
        git(dir, &["config", "filter.loud.smudge", loud]);
        git(dir, &["config", "filter.loud.clean", "cat"]);
        put(dir, &files);
        fs::write(dir.join("page.bin"), BYTES).unwrap();
    });
    let mut want = pairs(&files);
    let text = String::from_utf8_lossy(&BYTES).into_owned();
    want.push(("page.bin".to_owned(), text));
    want.sort();
    project.copy();
    assert_eq!(rules(&project.run()), want, "copy");
    project.good("take_master");
    assert_eq!(rules(&project.run()), want, "take_master");
    let path = project.run().join("approved-rules/page.bin");
    assert_eq!(fs::read(path).unwrap(), BYTES);
}

/// The git config of the project can also set a line end or a filter, with no
/// file in the commit. The step `take_master` reads that config. A filter is a
/// command, and the step has no sandbox.
#[test]
fn a_git_setting_of_the_project_changes_no_file_and_starts_no_command() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("docs/page.md", "a page\n"),
        ("docs/style.txt", "quiet\n"),
    ];
    let project = Project::with(&files);
    let mark = project.base.join("started");
    let lines = project.base.join("attributes");
    fs::write(&lines, "*.txt filter=loud\n").unwrap();
    let lines = lines.display().to_string();
    let loud = format!("touch '{}'; sed s/quiet/loud/", mark.display());
    let settings = [
        ("core.autocrlf", "true"),
        ("core.attributesFile", lines.as_str()),
        ("filter.loud.smudge", loud.as_str()),
    ];
    for (name, value) in settings {
        git(&project.dir, &["config", name, value]);
    }
    let check = |step: &str| {
        assert_eq!(rules(&project.run()), pairs(&files), "{step}");
        assert!(!mark.exists(), "{step}: a filter started");
    };
    project.copy();
    check("copy");
    project.good("take_master");
    check("take_master");
}

/// The file `.gitmodules` of a project with the submodule `lib`.
const MODULES: &str = "[submodule \"lib\"]\n\tpath = lib\n\turl = ../lib\n";

/// A submodule is a different git project. The commit has only the id of a
/// commit of that project. So its files and the links to them are not there,
/// and the step is good.
#[test]
fn a_submodule_gives_a_line_and_no_file() {
    let files = [(".gitmodules", MODULES), ("AGENTS.md", "root\n")];
    let project = Project::new(|dir| {
        put(dir, &files);
        put_links(dir, &[("lib-page.md", "lib/page.md"), ("other", "lib")]);
    });
    let dir = &project.dir;
    // The project does not have the commit with this id.
    let entry = format!("160000,{},lib", "1".repeat(40));
    git(dir, &["update-index", "--add", "--cacheinfo", &entry]);
    git(dir, &["commit", "--quiet", "-m", "a submodule"]);
    git(dir, &["push", "--quiet", "origin", "master"]);
    let check = |said: &str| {
        let names = ["lib", "lib-page.md", "other"];
        assert_eq!(skipped(said), names, "{said}");
        assert_eq!(rules(&project.run()), pairs(&files), "{said}");
    };
    check(&project.good("copy"));
    git(&project.work(), &["checkout", "--quiet", "-b", BRANCH]);
    check(&project.good("take_master"));
}

/// A large project has many files. One start of git for each file makes the
/// step too slow there.
#[test]
fn more_files_start_no_more_git_commands() {
    let mut counts = Vec::new();
    for size in [2, 40] {
        let project = Project::new(|dir| {
            for n in 0..size {
                for end in ["md", "txt"] {
                    let name = format!("docs/{n}.{end}");
                    put(dir, &[(name.as_str(), "a page\n")]);
                }
            }
        });
        project.good("copy");
        assert_eq!(rules(&project.run()).len(), 2 * size);
        counts.push(project.calls());
    }
    assert_eq!(counts[0], counts[1], "git starts for each file");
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
        put(dir, &[("i\nj.txt", "no\n")]);
    });
    let said = project.good("copy");
    assert_eq!(rules(&project.run()), pairs(&files));
    let want = ["a?b/AGENTS.md", "c?d/CLAUDE.md", "g?h.md", "i?j.txt"];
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

// ---------------------------------------------------------------------
// The symbolic links
// ---------------------------------------------------------------------

/// The plain files of the project with links.
const PLAIN: [(&str, &str); 6] = [
    ("a/CLAUDE.md", "a\n"),
    ("b/AGENTS.md", "b\n"),
    ("docs/deep/page.txt", "deep\n"),
    ("docs/rules.md", "shared\n"),
    ("same/AGENTS.md", "same\n"),
    ("same/CLAUDE.md", "same\n"),
];

/// The links of that project. Each row has a path and the text of the link.
const LINKS: [(&str, &str); 27] = [
    ("a/AGENTS.md", "CLAUDE.md"),
    ("again", "docs/dot"),
    ("b/CLAUDE.md", "AGENTS.md"),
    ("c/AGENTS.md", "../docs/rules.md"),
    ("d/AGENTS.md", "none.md"),
    ("d/no.md", "/etc/hosts"),
    ("docs/dot", "./deep"),
    ("docs/dot.md", "./rules.md"),
    ("docs/link.md", "rules.md"),
    ("docs/own", "."),
    ("docs/text.txt", "rules.md"),
    ("docs/top", ".."),
    ("dot.txt", "docs/dot/page.txt"),
    ("e/CLAUDE.md", "/etc/hosts"),
    ("f/AGENTS.md", "../docs"),
    ("g/pages", "../docs"),
    ("g/slash", "../docs/"),
    ("gone", "none"),
    ("h", "g/pages"),
    ("h.txt", "h/rules.md"),
    ("loop", "loop"),
    ("out", "/etc"),
    ("own.md", "docs/own/rules.md"),
    ("root", "."),
    ("twice", "again/"),
    ("up", "../.."),
    ("via.md", "out/hosts"),
];

/// Two rules files of a folder with the same text give one file. Two pages
/// with the same text stay. A link to a file gives the text of that file. A
/// link to a folder stays a link. Each of them stays only if the commit has
/// its target.
#[test]
fn a_link_gives_its_text_or_its_folder() {
    let project = Project::new(|dir| {
        put(dir, &PLAIN);
        put_links(dir, &LINKS);
    });
    let said = project.good("copy");
    let want = [
        ("a/AGENTS.md", "a\n"),
        ("again", "-> docs/dot"),
        ("b/AGENTS.md", "b\n"),
        ("c/AGENTS.md", "shared\n"),
        ("docs/deep/page.txt", "deep\n"),
        ("docs/dot", "-> ./deep"),
        ("docs/dot.md", "shared\n"),
        ("docs/link.md", "shared\n"),
        ("docs/own", "-> ."),
        ("docs/rules.md", "shared\n"),
        ("docs/text.txt", "shared\n"),
        ("docs/top", "-> .."),
        ("dot.txt", "deep\n"),
        ("g/pages", "-> ../docs"),
        ("g/slash", "-> ../docs/"),
        ("h", "-> g/pages"),
        ("h.txt", "shared\n"),
        ("own.md", "shared\n"),
        ("root", "-> ."),
        ("same/AGENTS.md", "same\n"),
        ("twice", "-> again/"),
    ];
    assert_eq!(rules(&project.run()), pairs(&want));
    let names = [
        "d/AGENTS.md",
        "d/no.md",
        "e/CLAUDE.md",
        "f/AGENTS.md",
        "gone",
        "loop",
        "out",
        "up",
        "via.md",
    ];
    assert_eq!(skipped(&said), names, "{said}");
    let top = project.run().join("approved-rules");
    assert_eq!(read(&top.join("g/pages/rules.md")), "shared\n");
    assert_eq!(read(&top.join("h/deep/page.txt")), "deep\n");
    assert_eq!(read(&top.join("twice/page.txt")), "deep\n");
    assert_eq!(read(&top.join("root/docs/own/rules.md")), "shared\n");
}

/// Files of a commit that are there on each disk.
const KEPT: [(&str, &str); 7] = [
    ("DATA/x.txt", "large\n"),
    ("LIST", "large\n"),
    ("PAGE.txt", "large\n"),
    ("docs/z.txt", "small\n"),
    ("text.txt", "small\n"),
    ("É.md", "large\n"),
    ("\u{3ac}.txt", "one character\n"),
];

/// More paths of that commit. Each one differs from a path of [`KEPT`] only
/// in the size of its letters. In the last one, the letter and its accent are
/// two characters, not one. Each row has the path, its git mode, its text in
/// git and its text from [`rules`]. The mode 120000 is a symbolic link.
const LOST: [(&str, &str, &str, &str); 7] = [
    ("Docs", "120000", "DATA", "-> DATA"),
    ("TEXT.txt", "120000", "LIST", "large\n"),
    ("data", "100644", "small\n", "small\n"),
    ("list/y.txt", "100644", "small\n", "small\n"),
    ("page.txt", "100644", "small\n", "small\n"),
    ("é.md", "100644", "small\n", "small\n"),
    ("\u{3b1}\u{301}.txt", "100644", "small\n", "small\n"),
];

/// A usual Mac disk has one path for `PAGE.txt` and `page.txt`. Then one of
/// the two files is there, the other one gives a line, and the step is good.
/// On a different disk, each file is there.
#[test]
fn two_names_with_one_path_on_the_disk_give_one_file_and_a_line() {
    let project = Project::with(&KEPT);
    let dir = &project.dir;
    let blob = project.base.join("blob");
    let file = blob.display().to_string();
    // With the usual setting of a Mac, git makes one character of a letter and
    // its accent.
    git(dir, &["config", "core.precomposeunicode", "false"]);
    // Such a path goes only into the index, because the disk can refuse it.
    for (path, mode, text, _) in LOST {
        fs::write(&blob, text).unwrap();
        let id = git(dir, &["hash-object", "-w", "--no-filters", &file]);
        let entry = format!("{mode},{id},{path}");
        git(dir, &["update-index", "--add", "--cacheinfo", &entry]);
    }
    git(dir, &["commit", "--quiet", "-m", "more names"]);
    let mut want = KEPT.to_vec();
    let mut lines = Vec::new();
    for (path, _, _, text) in LOST {
        // The project folder has only the files of `KEPT`. So this first part
        // is there only on a disk with one path for the two names.
        let first = path.split('/').next().unwrap();
        if dir.join(first).exists() {
            lines.push(path);
        } else {
            want.push((path, text));
        }
    }
    let said = project.good("copy");
    assert_eq!(skipped(&said), lines, "{said}");
    assert_eq!(rules(&project.run()), pairs(&want), "{said}");
}

/// The pages that a rules file names through the link `rules`.
const LINKED: [(&str, &str); 2] = [("page.md", "a rule\n"), ("style.txt", "a style\n")];

/// This is a wall. A builder changes the link in the work copy to its own
/// folder. The same path in `approved-rules` gives the approved pages.
#[test]
fn a_changed_folder_link_of_a_worker_does_not_change_the_approved_page() {
    let project = Project::new(|dir| {
        put(dir, &[("AGENTS.md", "root\n")]);
        put(&dir.join("docs"), &LINKED);
        put_links(dir, &[("rules", "docs")]);
    });
    project.copy();
    let work = project.work();
    fs::remove_file(work.join("rules")).unwrap();
    for (name, _) in LINKED {
        put(&work.join("mine"), &[(name, "of the worker\n")]);
    }
    put_links(&work, &[("rules", "mine")]);
    commit(&work);
    let top = project.run().join("approved-rules/rules");
    let check = |step: &str| {
        for (name, text) in LINKED {
            let mine = read(&work.join("rules").join(name));
            assert_eq!(mine, "of the worker\n", "{step}, {name}");
            assert_eq!(read(&top.join(name)), text, "{step}, {name}");
        }
    };
    check("copy");
    project.good("take_master");
    check("take_master");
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
        ("docs/style.txt", "a style\n"),
    ];
    let project = Project::with(&files);
    project.copy();
    let work = project.work();
    let mine = [
        ("AGENTS.md", "of the worker\n"),
        ("api/CLAUDE.md", "of the worker\n"),
        ("docs/new.md", "of the worker\n"),
        ("docs/new.txt", "of the worker\n"),
        ("docs/rules.md", "of the worker\n"),
        ("docs/style.txt", "of the worker\n"),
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

/// The new commit changes two pages and removes two pages.
#[test]
fn take_master_writes_the_files_of_the_new_default_branch() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("docs/first.md", "first\n"),
        ("docs/first.txt", "first\n"),
        ("docs/rules.md", "a rule\n"),
        ("docs/style.txt", "a style\n"),
        ("web/CLAUDE.md", "web\n"),
    ];
    let project = Project::with(&files);
    project.copy();
    let new = [
        ("AGENTS.md", "root 2\n"),
        ("api/AGENTS.md", "api\n"),
        ("docs/rules.md", "a rule 2\n"),
        ("docs/style.txt", "a style 2\n"),
    ];
    let gone = ["docs/first.md", "docs/first.txt", "web/CLAUDE.md"];
    project.push(&new, &gone);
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
    world.commit("master", "docs/style.txt", "a style\n");
    git(&world.project, &["pull", "--quiet", "origin", "master"]);
    world.step("copy_goal", GOAL).unwrap();
    let want = [
        ("AGENTS.md", "root\n"),
        ("api/CLAUDE.md", "api\n"),
        ("docs/rules.md", "a rule\n"),
        ("docs/style.txt", "a style\n"),
    ];
    assert_eq!(rules(&world.run(GOAL)), pairs(&want));
}

// ---------------------------------------------------------------------
// A task run of a goal
// ---------------------------------------------------------------------

/// The rules files and the pages with the approval of the person.
const APPROVED: [(&str, &str); 5] = [
    ("AGENTS.md", "root\n"),
    ("api/CLAUDE.md", "api\n"),
    ("docs/rules/safety.md", "safety\n"),
    ("docs/style.txt", "style\n"),
    ("web/AGENTS.md", "web\n"),
];

/// The rules files and the pages that an earlier task of the goal wrote. The
/// person did not see them.
const EARLIER: [(&str, &str); 6] = [
    ("AGENTS.md", "of task 1\n"),
    ("docs/CLAUDE.md", "of task 1\n"),
    ("docs/rules/new.md", "of task 1\n"),
    ("docs/rules/safety.md", "of task 1\n"),
    ("docs/style.txt", "of task 1\n"),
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
        for file in ["AGENTS.md", "docs/rules/safety.md", "docs/style.txt"] {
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
        ("docs/style.txt", "style 2\n"),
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
    assert!(!error.contains("trial branch"), "{error}");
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

/// The plain files of a project for the tests of an error.
const KINDS: [(&str, &str); 4] = [
    ("AGENTS.md", "root\n"),
    ("CLAUDE.md", "more\n"),
    ("docs/page.md", "a page\n"),
    ("docs/style.txt", "a style\n"),
];

/// A project with the files of [`KINDS`], a link to a file and a link to a
/// folder.
fn before_copy(in_goal: bool) -> Project {
    let project = Project::new(|dir| {
        put(dir, &KINDS);
        put_links(dir, &[("page.md", "docs/page.md"), ("rules", "docs")]);
    });
    if in_goal {
        project.put_into_goal();
    }
    project
}

/// The full folder of such a project. The file `docs/style.txt` has `style`.
fn full_rules(style: &str) -> Vec<(String, String)> {
    let mut files = KINDS.to_vec();
    files[3].1 = style;
    files.extend([("page.md", "a page\n"), ("rules", "-> docs")]);
    pairs(&files)
}

/// Each `git` call of a step gives an error one time. In the second pass, the
/// run folder refuses each new file from that call on. A bad result leaves no
/// folder, and a good result has the full folder.
#[test]
fn an_error_at_each_git_call_of_a_copy_gives_no_partial_folder() {
    let want = full_rules("a style\n");
    for (name, in_goal) in COPIES {
        let project = before_copy(in_goal);
        let run = project.run();
        project.good(name);
        assert_eq!(rules(&run), want, "{name}, {in_goal}");
        assert!(!read(&run.join(FULL)).is_empty(), "{name}, {in_goal}");
        let calls = project.calls();
        for kind in ["", CLOSE] {
            let mut stops = 0;
            for n in 1..=calls {
                project.empty();
                let out = project.start(name, &format!("{kind}{n}"));
                set_mode(&run, 0o755);
                let good = out.status.success();
                let what = format!("{name}, {in_goal}, {kind}{n}: {out:?}");
                let has_folder = run.join("approved-rules").exists();
                assert_eq!(has_folder, good, "{what}");
                assert_eq!(run.join(FULL).exists(), good, "{what}");
                if good {
                    assert_eq!(rules(&run), want, "{what}");
                } else {
                    stops += 1;
                }
            }
            assert!(stops > 0, "{name}, {in_goal}: no error with {kind:?}");
        }
    }
}

/// The exit status 1 starts a builder, who cannot repair such an error. With
/// no new folder, the step also merges nothing and writes no file [`FULL`].
#[test]
fn an_error_at_each_git_call_of_take_master_keeps_the_folder_or_makes_it_new() {
    let project = before_copy(false);
    project.copy();
    let (run, work) = (project.run(), project.work());
    let before = head(&work);
    project.push(&[("docs/style.txt", "a style 2\n")], &[]);
    project.good("take_master");
    let calls = project.calls();
    let first = full_rules("a style\n");
    let new = full_rules("a style 2\n");
    assert_eq!(rules(&run), new);
    let page = run.join("approved-rules/docs/style.txt");
    let mut stops = 0;
    for n in 1..=calls {
        // The run is again at the moment before the step.
        git(&work, &["reset", "--quiet", "--hard", &before]);
        fs::remove_file(&page).unwrap();
        fs::write(&page, "a style\n").unwrap();
        if run.join(FULL).exists() {
            fs::remove_file(run.join(FULL)).unwrap();
        }
        let out = project.start("take_master", &n.to_string());
        let found = rules(&run);
        let what = format!("call {n}: {out:?}");
        assert_eq!(run.join(FULL).exists(), found == new, "{what}");
        if found == new {
            continue;
        }
        assert_eq!(found, first, "{what}");
        assert_eq!(out.status.code(), Some(2), "{what}");
        assert_eq!(head(&work), before, "{what}: a merge");
        stops += 1;
    }
    assert!(stops > 0, "no error before the new folder");
}

/// An error can leave files of its start in the run folder. Before the next
/// start, a new commit can remove a page and a link. They are then not there.
#[test]
fn a_start_after_an_error_has_only_the_files_of_its_commit() {
    let page = ("page.md", "a page\n");
    let want = pairs(&[KINDS[0], KINDS[1], KINDS[2], page]);
    for name in ["copy", "take_master"] {
        let project = before_copy(false);
        project.copy();
        let (dir, run, work) = (&project.dir, project.run(), project.work());
        let origin = project.base.join("origin.git");
        let old = head(dir);
        project.push(&[], &["docs/style.txt", "rules"]);
        git(dir, &["fetch", "--quiet", "origin"]);
        let new = git(dir, &["rev-parse", "origin/master"]);
        // Puts the project and its `origin` at a commit. The work copy is
        // again as before the step.
        let go_to = |id: &str| {
            git(dir, &["reset", "--quiet", "--hard", id]);
            git(&origin, &["update-ref", "refs/heads/master", id]);
            if name == "take_master" {
                git(&work, &["reset", "--quiet", "--hard", &old]);
            } else if work.exists() {
                fs::remove_dir_all(&work).unwrap();
            }
        };
        go_to(&old);
        project.good(name);
        assert_eq!(rules(&run), full_rules("a style\n"), "{name}");
        let calls = project.calls();
        for kind in ["", CLOSE] {
            let mut stops = 0;
            for n in 1..=calls {
                go_to(&old);
                let out = project.start(name, &format!("{kind}{n}"));
                set_mode(&run, 0o755);
                if !out.status.success() {
                    stops += 1;
                }
                go_to(&new);
                project.good(name);
                assert_eq!(rules(&run), want, "{name}, {kind}{n}: {out:?}");
            }
            assert!(stops > 0, "{name}: no error with {kind:?}");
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

// ---------------------------------------------------------------------
// A run of an earlier version, and the end of a run
// ---------------------------------------------------------------------

/// An earlier version wrote only some files and no file [`FULL`]. The step
/// `take_master` makes the folder of such a run full.
#[test]
fn take_master_makes_the_folder_of_an_earlier_version_full() {
    let files = [
        ("AGENTS.md", "root\n"),
        ("docs/page.md", "a page\n"),
        ("docs/style.txt", "a style\n"),
    ];
    let project = Project::with(&files);
    project.copy();
    let run = project.run();
    fs::remove_file(run.join(FULL)).unwrap();
    fs::remove_dir_all(run.join("approved-rules/docs")).unwrap();
    project.good("take_master");
    assert_eq!(rules(&run), pairs(&files));
    assert!(!read(&run.join(FULL)).is_empty(), "an empty file");
}

/// The folder is as large as the project, so it goes away with the two copies
/// of the run. A second start after that is good.
#[test]
fn clean_up_removes_the_folder_of_the_approved_rules() {
    let project = before_copy(false);
    project.good("copy");
    let run = project.run();
    let docs = run.join("approved-rules/docs");
    set_mode(&docs, 0o555);
    let out = project.start("clean_up", "");
    set_mode(&docs, 0o755);
    assert!(!out.status.success(), "a hidden error: {out:?}");
    // No part of a folder stays with the file that calls it full.
    assert!(!run.join(FULL).exists(), "{FULL} is there");
    for _ in 0..2 {
        project.good("clean_up");
        for name in ["approved-rules", FULL, "work"] {
            assert!(!run.join(name).exists(), "{name} is there");
        }
    }
    assert!(run.join("state.json").exists(), "the notebook is gone");
    let page = project.dir.join("docs/page.md");
    assert_eq!(read(&page), "a page\n", "a file of the project");
}

/// The run of a goal also has such a folder, from its step `copy_goal`. The
/// step `clean_goal` removes it after the merge of the goal.
#[test]
fn clean_goal_removes_the_folder_of_the_approved_rules() {
    let world = World::new();
    world.commit("master", "docs/page.md", "a page\n");
    git(&world.project, &["pull", "--quiet", "origin", "master"]);
    world.step("copy_goal", GOAL).unwrap();
    let run = world.run(GOAL);
    let docs = run.join("approved-rules/docs");
    set_mode(&docs, 0o555);
    let out = world.step("clean_goal", GOAL);
    set_mode(&docs, 0o755);
    assert!(out.is_err(), "a hidden error: {out:?}");
    assert!(!run.join(FULL).exists(), "{FULL} is there");
    for _ in 0..2 {
        world.step("clean_goal", GOAL).unwrap();
        for name in ["approved-rules", FULL, "work"] {
            assert!(!run.join(name).exists(), "{name} is there");
        }
    }
    assert!(run.join("state.json").exists(), "the notebook is gone");
}
