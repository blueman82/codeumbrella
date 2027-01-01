//! Tests of the check of `title.txt` in the shared command `check_headings`.
//! They run the commands of the default sheet with a simulated `gh`. No
//! worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, World, git};

use codeumbrella::graph::Graph;
use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

/// The id of the run.
const ID: &str = "run-1";

/// The three steps that the example of the task names.
const STEPS: [&str; 3] = ["size_check", "find_pr", "open_pr"];

/// Each step that runs the shared command.
const USERS: [&str; 6] = [
    "size_check",
    "find_pr",
    "open_pr",
    "show_github_checks",
    "wait_for_joined_checks",
    "check_goal_pr",
];

/// The words that stop the checks on GitHub.
const SKIPS: [&str; 5] = [
    "[skip ci]",
    "[ci skip]",
    "[no ci]",
    "[skip actions]",
    "[actions skip]",
];

/// The words that close an issue.
const CLOSES: [&str; 9] = [
    "close", "closes", "closed", "fix", "fixes", "fixed", "resolve", "resolves", "resolved",
];

/// The shapes of an issue.
const ISSUES: [&str; 6] = [
    "#5",
    "GH-5",
    "gh-5",
    "my-org/my_app.js#5",
    "https://github.com/o/r/issues/5",
    "http://www.github.com/o/r/pull/5",
];

/// Titles that go to GitHub.
const USUAL: [&str; 16] = [
    "Add the count (#3)",
    "Fix the count",
    "Fix the count (#3)",
    "prefix #5",
    "unresolved #5",
    "Closest #5",
    "Add fixtures/data#5",
    "Close the issue #5",
    "Fixes 5 faults",
    "Fix # 5",
    "Fix #count",
    "Fix gh-pages",
    "Fix https://example.com/issues/5",
    "Stop the count (skip ci)",
    "Stop the count skip ci",
    "Stop the count [skip cirrus] [no cinema]",
];

/// The first line of a goal, and the title of its PR.
const GOALS: [(&str, &str); 9] = [
    ("Fix #5 for all [Skip CI]", "Fix # 5 for all (Skip CI)"),
    ("Closes: gh-7, fixes o/r#8", "Closes: gh- 7, fixes o/r# 8"),
    ("Fixes\t#6 [actions\t skip]", "Fixes\t# 6 (actions\t skip)"),
    (
        "Stop it [ci skip] and [SKIP  actions]",
        "Stop it (ci skip) and (SKIP  actions)",
    ),
    (
        "Resolve https://github.com/o/r/issues/9 [no ci]",
        "Resolve https: //github.com/o/r/issues/9 (no ci)",
    ),
    (
        "Closed HTTP://GitHub.com/o/r/issues/7",
        "Closed HTTP: //GitHub.com/o/r/issues/7",
    ),
    (
        "Fix http://www.github.com/o/r/pull/9, fix https://www.github.com/o/r/pull/8",
        "Fix http: //www.github.com/o/r/pull/9, fix https: //www.github.com/o/r/pull/8",
    ),
    // A change of the link before its removal keeps a part of it.
    (
        "See https://github.com/copilot/share/1f and https://claude.ai/share/1f-2#5",
        "See [chat link removed] and [chat link removed]",
    ),
    (
        "Fix the list [fast] of https://example.com/a",
        "Fix the list [fast] of https://example.com/a",
    ),
];

/// The title of a goal has this count of characters at the maximum.
const LONGEST: usize = 200;

/// The end of each error of a refused title.
const NEXT: &str = "Change these words. After a stop, write write_pr as the value of at in state.json, and then use resume.";

/// The longest text that a note has before this error.
const START: &str = "Step open_pr reached its maximum of 2 tries. Its last result: Error: ";

/// The count of characters of a note that `status` shows.
const NOTE: usize = 300;

/// The error shows this count of characters of the refused words.
const SHOWN: usize = 50;

/// The simulated `gh`. It keeps its words. A look for an open PR finds none.
const GH: &str = r#"#!/bin/sh
printf 'ARG %s\n' "$@" >> "$CU_DATA/gh.log"
case "$1 $2" in
"pr list") echo 0 ;;
*) echo https://github.com/o/r/pull/7 ;;
esac
"#;

/// The full error for the refused words `words`.
fn error_of(words: &str) -> String {
    let harm = if words.starts_with('[') {
        "stop the GitHub checks"
    } else {
        "close an issue"
    };
    format!("refused, title.txt has \"{words}\". At the merge, this can {harm}. {NEXT}")
}

/// A project folder with the paper `pr`, a work copy with the run branch, and
/// the simulated `gh` in the folder `bin`. The paper has no title.
struct Project {
    dir: common::TempDir,
    graph: Graph,
}

impl Project {
    fn new() -> Self {
        let dir = common::temp_folder("title");
        let run = dir.join(".codeumbrella/runs").join(ID);
        let (bin, work) = (dir.join("bin"), run.join("work"));
        for folder in [&bin, &work, &run.join("papers/pr")] {
            fs::create_dir_all(folder).unwrap();
        }
        common::put_tool(&bin, "gh", GH);
        let branch = format!("codeumbrella/{ID}");
        git(&work, &["init", "--quiet"]);
        git(&work, &["checkout", "--quiet", "-b", &branch]);
        git(&work, &["commit", "--quiet", "--allow-empty", "-m", "a"]);
        let graph = common::default_sheet();
        let project = Self { dir, graph };
        project.body("A text.\n");
        project
    }

    /// The path of a file of the paper `pr`.
    fn paper(&self, name: &str) -> PathBuf {
        let run = self.dir.join(".codeumbrella/runs").join(ID);
        run.join("papers/pr").join(name)
    }

    fn title(&self, title: impl AsRef<[u8]>) {
        fs::write(self.paper("title.txt"), title).unwrap();
    }

    fn body(&self, body: &str) {
        fs::write(self.paper("body.md"), body).unwrap();
    }

    /// Runs the commands of a step, in sequence. The first bad command ends
    /// the step and gives its error text. Its exit code must be 1.
    fn step(&self, name: &str) -> Result<(), String> {
        let path = env::var("PATH").unwrap_or_default();
        let path = format!("{}:{path}", self.dir.join("bin").display());
        for words in &self.graph.step(name).unwrap().run {
            let words = words.iter().map(|w| w.replace("{run}", ID));
            let words: Vec<String> = words.collect();
            let mut command = Command::new(&words[0]);
            command.args(&words[1..]).current_dir(&self.dir);
            command.env("PATH", &path).env("CU_DATA", &*self.dir);
            let out = command.output().unwrap();
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                assert_eq!(out.status.code(), Some(1), "{name}: {error}");
                return Err(error.trim_end().to_owned());
            }
        }
        Ok(())
    }

    /// The error of the step `name`.
    fn error(&self, name: &str) -> String {
        let Err(error) = self.step(name) else {
            panic!("{name} accepts the paper");
        };
        error
    }

    /// Checks that `size_check` refuses `title` with the full error for
    /// `words`. A note has space for all of that error.
    fn refuses(&self, title: &str, words: &str) {
        self.title(title);
        let Err(error) = self.step("size_check") else {
            panic!("size_check accepts {title:?}");
        };
        assert_eq!(error, error_of(words), "{title:?}");
        let count = START.chars().count() + error.chars().count();
        assert!(count <= NOTE, "{count} characters: {error}");
    }

    /// How many times `gh` got the word `word`.
    fn sent(&self, word: &str) -> usize {
        let log = self.dir.join("gh.log");
        let log = fs::read_to_string(log).unwrap_or_default();
        let line = format!("ARG {word}");
        log.lines().filter(|l| *l == line).count()
    }
}

/// The example of the task. `gh` makes and changes no PR.
#[test]
fn the_three_steps_refuse_such_a_title() {
    let project = Project::new();
    let titles = [
        ("Stop the count [skip ci]\n", "[skip ci]"),
        ("Repair the count, fixes #5\n", "fixes #5"),
    ];
    for (title, words) in titles {
        project.title(title);
        for step in STEPS {
            assert_eq!(project.error(step), error_of(words), "{step}");
        }
    }
    for word in ["create", "edit"] {
        assert_eq!(project.sent(word), 0, "gh got {word}");
    }
}

/// No step has its own copy of the check.
#[test]
fn each_step_that_sends_the_paper_uses_the_same_check() {
    let graph = common::default_sheet();
    let shared = &graph.step("size_check").unwrap().run[0];
    for name in USERS {
        let run = &graph.step(name).unwrap().run;
        assert!(run.contains(shared), "{name}: {run:?}");
    }
}

#[test]
fn each_word_that_stops_the_checks_is_refused() {
    let project = Project::new();
    for words in SKIPS {
        for words in [words.to_owned(), words.to_uppercase()] {
            project.refuses(&format!("Stop the count {words}\n"), &words);
        }
    }
}

#[test]
fn each_closing_word_before_each_shape_of_an_issue_is_refused() {
    let project = Project::new();
    for word in CLOSES {
        for (form, sign) in [(word.to_owned(), " "), (word.to_uppercase(), ": ")] {
            for issue in ISSUES {
                let words = format!("{form}{sign}{issue}");
                project.refuses(&format!("Repair the count, {words}\n"), &words);
            }
        }
    }
}

#[test]
fn the_position_and_the_spaces_hide_no_refused_words() {
    let project = Project::new();
    let titles = [
        ("Fixes #5", "Fixes #5"),
        ("(fixes #5)", "fixes #5"),
        ("Count,closes #12.", "closes #12"),
        ("Repair the bug-fix #5", "fix #5"),
        ("caf\u{e9}fix #5", "fix #5"),
        ("Fix the count, resolves #5", "resolves #5"),
        ("Prefix #4, fixed GH-6", "fixed GH-6"),
        ("Repair it, fix:#5", "fix:#5"),
        ("Repair it, fix : #5", "fix : #5"),
        ("Repair it, fix\t#5", "fix #5"),
        ("Repair it, fix   #5", "fix #5"),
        ("Repair it, fixes#5", "fixes#5"),
        ("Stop [skip  ci]", "[skip ci]"),
        // With the two types, the error names the words in brackets.
        ("Fixes #5 [no ci]", "[no ci]"),
    ];
    for (title, words) in titles {
        project.refuses(title, words);
    }
}

/// The refused words end at the last digit, or at the space after a link.
#[test]
fn the_error_names_no_text_after_the_issue() {
    let project = Project::new();
    let all = [
        "fixes https://github.com/o/r/issues/5",
        "fix a-b/c.d#12",
        "fixed GH-123",
        "closes #120",
    ];
    for words in all {
        for end in [" now", "\tnow", "\nnow"] {
            project.refuses(&format!("Repair it, {words}{end}\n"), words);
        }
    }
}

#[test]
fn words_on_two_lines_count_as_one_line() {
    let project = Project::new();
    let titles = [
        ("Repair the count, fixes\n#5\n", "fixes #5"),
        ("Repair the count, fixes\r\n\r\n#5\r\n", "fixes #5"),
        ("Stop the count [skip\nci]\n", "[skip ci]"),
        ("Repair the count\nfixes #5\n", "fixes #5"),
        ("Repair the count\n\n[no ci]", "[no ci]"),
    ];
    for (title, words) in titles {
        project.refuses(title, words);
    }
}

/// The shell removes each NUL byte before `gh` gets the title. So the check
/// must read the title in the same manner.
#[test]
fn a_byte_that_is_no_text_hides_no_refused_words() {
    let project = Project::new();
    let titles: [(&[u8], &str); 4] = [
        (b"Repair it, fixes\0 #5\n", "fixes #5"),
        (b"Repair it, fi\0xes #\x005\n", "fixes #5"),
        (b"Stop it [skip\0 ci]\n", "[skip ci]"),
        (b"\xff\xfe it, fixes #5\n", "fixes #5"),
    ];
    for (title, words) in titles {
        project.title(title);
        let error = project.error("size_check");
        assert!(error.ends_with(&error_of(words)), "{title:?}: {error}");
    }
}

#[test]
fn a_usual_title_goes_to_github() {
    let project = Project::new();
    for title in USUAL {
        project.title(format!("{title}\n"));
        assert_eq!(project.step("size_check"), Ok(()), "{title:?}");
    }
    let title = "Fix the count (#3)";
    project.title(format!("{title}\n"));
    for step in ["find_pr", "open_pr"] {
        assert_eq!(project.step(step), Ok(()), "{step}");
    }
    assert_eq!(project.sent(title), 2);
}

#[test]
fn the_error_shows_the_start_of_long_words() {
    let project = Project::new();
    let (owner, repo) = ("o".repeat(39), "r".repeat(100));
    let link = format!("https://github.com/{owner}/{repo}/issues/5");
    let number = format!("#{}", "5".repeat(80));
    for issue in [link, number] {
        let words = format!("fixes {issue}");
        let shown: String = words.chars().take(SHOWN).collect();
        project.refuses(&format!("Repair it, {words}\n"), &shown);
    }
}

#[test]
fn the_check_reads_the_title_first_and_also_with_no_text() {
    let project = Project::new();
    project.title("Repair the count, fixes #5\n");
    project.body("## For the person\n");
    assert_eq!(project.error("size_check"), error_of("fixes #5"));
    fs::remove_file(project.paper("body.md")).unwrap();
    assert_eq!(project.error("size_check"), error_of("fixes #5"));
}

/// Without a plain title file, the command examines the text as before.
#[test]
fn a_title_that_is_a_link_or_not_there_is_not_read() {
    let project = Project::new();
    let other = project.dir.join("other.txt");
    fs::write(&other, "fixes #77\n").unwrap();
    for is_link in [false, true] {
        if is_link {
            symlink(&other, project.paper("title.txt")).unwrap();
        }
        project.body("A text.\n");
        assert_eq!(project.step("size_check"), Ok(()), "link: {is_link}");
        project.body("## For the person\n");
        let error = project.error("size_check");
        assert!(error.contains("\"## For the person\""), "{error}");
        assert!(!error.contains("77"), "{error}");
    }
}

/// A title that nobody examined must not go to GitHub.
#[test]
fn an_error_in_the_check_of_the_title_gives_a_bad_result() {
    let project = Project::new();
    project.title("Fix the count\n");
    fs::remove_file(project.paper("body.md")).unwrap();
    let want = "cannot look for refused words in .codeumbrella/runs/run-1/papers/pr/title.txt";
    let mode = |mode: u32| {
        let mode = fs::Permissions::from_mode(mode);
        fs::set_permissions(project.paper("title.txt"), mode).unwrap();
    };
    mode(0o000);
    let error = project.error("size_check");
    assert!(error.contains(want), "{error}");
    mode(0o644);
    for code in [1, 2, 3, 127] {
        // This `awk` is first on the PATH. It reads nothing and stops.
        let script = format!("#!/bin/sh\necho 'awk: error' >&2\nexit {code}\n");
        common::put_tool(&project.dir.join("bin"), "awk", &script);
        let error = project.error("size_check");
        assert!(error.contains(want), "exit code {code}: {error}");
    }
}

/// Opens the PR of a goal with the first line `task`. Gives its title. The two
/// checks of the paper in `check_goal_pr` must accept it.
fn goal_title(world: &World, task: &str) -> String {
    let state = json!({"task": format!("{task}\nE1. It works.")});
    world.notebook(GOAL, &state);
    world.step("open_goal_pr", GOAL).unwrap();
    let check = world.graph.step("check_goal_pr").unwrap();
    for words in &check.run[..2] {
        let out = world.start(words, GOAL);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{task:?}: {error}");
    }
    let path = world.run(GOAL).join("papers/pr/title.txt");
    fs::read_to_string(path).unwrap()
}

/// The person writes the title of a goal, and no worker corrects it. So the
/// step makes it safe, and the goal does not stop after all its tasks.
#[test]
fn the_title_of_a_goal_becomes_safe_and_the_check_accepts_it() {
    let world = World::tested();
    for (task, want) in GOALS {
        let title = goal_title(&world, task);
        assert_eq!(title, format!("{want}\n"), "{task:?}");
    }
}

/// The new spaces count for the cut. No part of a chat link at the cut stays.
#[test]
fn the_cut_of_a_long_title_of_a_goal_comes_last() {
    let world = World::tested();
    let long = "x".repeat(LONGEST);
    let title = goal_title(&world, &format!("Fix #5 {long}"));
    let want = format!("Fix # 5 {long}");
    let want: String = want.chars().take(LONGEST).collect();
    assert_eq!(title, format!("{want}\n"));

    let start = "x".repeat(175);
    let link = "https://github.com/copilot/share/1f";
    let title = goal_title(&world, &format!("{start} {link}"));
    assert_eq!(title, format!("{start} [chat link removed]\n"));
}
