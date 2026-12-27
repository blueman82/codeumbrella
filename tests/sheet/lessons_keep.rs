//! Tests of the lessons that stay until a merged PR repairs them. They run
//! the commands of the default sheet with a simulated `gh`. No worker and
//! no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::learner::merge_commands;

use codeumbrella::graph::{Graph, Kind};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};
use std::{env, fs, thread};

/// The run of the step tests.
const ID: &str = "run-1795000000-0005";

/// A second run of the same project.
const SECOND_ID: &str = "run-1795000000-0006";

/// The project file of the lessons.
const TODAY: &str = ".codeumbrella/lessons.md";

/// The lock of the project file. It has the run id and the command number.
const LOCK: &str = ".codeumbrella/lessons.lock";

/// The file of the lessons at the step `copy`.
const BEFORE: &str = ".codeumbrella/runs/run-1795000000-0005/lessons.before.md";

/// The file of the paper `lessons`.
const PAPER: &str = ".codeumbrella/runs/run-1795000000-0005/papers/lessons/lessons.md";

const FIRST_ENTRY: &str = "- The first entry. (19 November 2026)";
const SECOND_ENTRY: &str = "- The second entry. (20 November 2026)";
const THIRD_ENTRY: &str = "- The third entry. (21 November 2026)";
const FIRST_DONE: &str = "- ~~The first entry.~~ (19 November 2026) Done: run-1795000000-0001";

/// A done entry of a run. The simulated `gh` has a merged PR for its repair.
const MERGED: &str = concat!(
    "- ~~Merged one.~~ (run-1794000000, 19 November 2026)",
    " Done: run-1795000000-0001"
);

/// A done entry of a person, with a merged PR.
const MERGED_PERSON: &str = "- ~~Merged two.~~ (19 November 2026) Done: run-1795000000-0002";

/// A done entry whose PR is not merged.
const OPEN: &str = "- ~~Open one.~~ (19 November 2026) Done: run-1795000000-0003";

/// A done entry for which the simulated `gh` gives an error.
const BROKEN: &str = "- ~~Broken one.~~ (19 November 2026) Done: run-1795000000-0009";

/// The simulated `gh` of the step tests. `BIN` is its folder.
const GH: &str = r#"echo "$*" >> "BIN/gh.txt"
case "$*" in
*"pr list --head codeumbrella/run-1795000000-0001 --state merged"*) echo 11 ;;
*"pr list --head codeumbrella/run-1795000000-0002 --state merged"*) echo 12 ;;
*"pr list --head codeumbrella/run-1795000000-0009 "*) echo "no network" >&2; exit 1 ;;
esac"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn default_sheet() -> Graph {
    let path = root().join("graph.example.yaml");
    Graph::load(&path, &root().join("roles")).unwrap()
}

/// A new empty folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("keep")
}

/// Writes a simulated tool into the folder `bin` of `dir`.
fn tool(dir: &Path, name: &str, script: &str) {
    let bin = dir.join("bin");
    let script = script.replace("BIN", &bin.display().to_string());
    let path = bin.join(name);
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&path, mode).unwrap();
}

/// A folder with the run folder, the paper folder and a simulated `gh`.
fn place() -> common::TempDir {
    let dir = folder();
    let paper = dir.join(PAPER);
    fs::create_dir_all(paper.parent().unwrap()).unwrap();
    fs::create_dir_all(dir.join("bin")).unwrap();
    tool(&dir, "gh", GH);
    common::merge_record(&dir.join(".codeumbrella/runs").join(ID));
    dir
}

fn put(dir: &Path, rel: &str, content: &str) {
    fs::write(dir.join(rel), content).unwrap();
}

fn get(dir: &Path, rel: &str) -> String {
    let read = fs::read_to_string(dir.join(rel));
    read.unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

/// The `PATH` with the folder `bin` of `dir` first.
fn path_with_bin(dir: &Path) -> String {
    let bin = dir.join("bin");
    format!("{}:{}", bin.display(), env::var("PATH").unwrap())
}

/// Runs the commands of one step of the default sheet in `dir` for the run
/// `id`, as the supervisor does. A bad command gives its error text.
fn attempt(dir: &Path, id: &str, name: &str) -> Result<(), String> {
    let graph = default_sheet();
    for words in &graph.step(name).unwrap().run {
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", id)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir);
        command.env("PATH", path_with_bin(dir));
        let out = command.output().unwrap();
        if !out.status.success() {
            let error = String::from_utf8_lossy(&out.stderr);
            return Err(error.into_owned());
        }
    }
    Ok(())
}

/// Runs one step for the run `ID`. `false` means a bad result.
fn step(dir: &Path, name: &str) -> bool {
    attempt(dir, ID, name).is_ok()
}

/// A lessons file: the line of the read runs, then the entries.
fn file(read: &str, entries: &[&str]) -> String {
    let list = entries.join("\n");
    format!("Runs read to: {read}\n\n{list}\n")
}

/// How many lines of the text are this line.
fn count(content: &str, line: &str) -> usize {
    content.lines().filter(|l| *l == line).count()
}

/// The lines `Runs read to:` of a text.
fn read_lines(content: &str) -> Vec<&str> {
    let lines = content.lines();
    lines.filter(|l| l.starts_with("Runs read to:")).collect()
}

// ---------------------------------------------------------------------
// The sheet
// ---------------------------------------------------------------------

#[test]
fn tidy_lessons_is_a_command_step_between_save_lessons_and_clean_up() {
    let graph = default_sheet();
    let save = graph.step("save_lessons").unwrap();
    assert_eq!(save.kind, Kind::Command);
    assert_eq!(save.next.as_deref(), Some("tidy_lessons"));
    let tidy = graph.step("tidy_lessons").unwrap();
    assert_eq!(tidy.kind, Kind::Command);
    assert_eq!(tidy.next.as_deref(), Some("queue_follow_ups"));
    assert!(tidy.on_bad.is_none(), "{:?}", tidy.on_bad);
    assert!(tidy.max_tries.is_none(), "{:?}", tidy.max_tries);
    assert!(tidy.reads.is_empty() && tidy.writes.is_empty());
    assert!(tidy.role.is_none() && tidy.fan.is_empty());
}

#[test]
fn save_lessons_uses_the_union_merge_of_git() {
    let graph = default_sheet();
    let save = graph.step("save_lessons").unwrap();
    let words: Vec<String> = save.run.iter().map(|c| c.join(" ")).collect();
    let all = words.join("\n");
    assert!(all.contains("merge-file"), "{all}");
    assert!(all.contains("--union"), "{all}");
}

#[test]
fn only_the_three_lessons_steps_name_the_lessons_file_of_the_project() {
    let graph = default_sheet();
    let want = ["copy", "save_lessons", "tidy_lessons"];
    for (name, step) in &graph.steps {
        let mut words = step.run.iter().flatten();
        let names = words.any(|w| w.contains(TODAY));
        assert_eq!(names, want.contains(&name.as_str()), "{name}");
    }
}

#[test]
fn the_gh_command_of_tidy_lessons_reads_the_clean_copy() {
    let graph = default_sheet();
    let tidy = graph.step("tidy_lessons").unwrap();
    let mut found = 0;
    for words in &tidy.run {
        if words.iter().any(|w| w.contains("gh pr list")) {
            found += 1;
            assert_eq!(words[0], "env");
            assert_eq!(words[1], "GIT_DIR=.codeumbrella/runs/{run}/clean/.git");
        }
    }
    assert!(found > 0, "no command with gh: {:?}", tidy.run);
}

// ---------------------------------------------------------------------
// The step `copy`
// ---------------------------------------------------------------------

/// Runs `git` in a folder, with a name and an email.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.args(["-c", "commit.gpgsign=false"]);
    let out = command.args(args).output().unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {error}");
}

/// A git project with one commit and the run folder of `ID`.
fn repo() -> common::TempDir {
    let dir = place();
    put(&dir, "keep.txt", "x");
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "keep.txt"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    dir
}

#[test]
fn copy_keeps_the_lessons_file_of_that_moment() {
    let dir = repo();
    let today = file("run-1795000000-0001", &[FIRST_ENTRY]);
    put(&dir, TODAY, &today);
    assert!(step(&dir, "copy"));
    assert_eq!(get(&dir, BEFORE), today);
    assert_eq!(get(&dir, TODAY), today);
}

#[test]
fn copy_makes_an_empty_file_with_no_lessons_file() {
    let dir = repo();
    assert!(step(&dir, "copy"));
    assert_eq!(get(&dir, BEFORE), "");
}

// ---------------------------------------------------------------------
// The step `save_lessons`
// ---------------------------------------------------------------------

#[test]
fn save_lessons_keeps_the_new_entries_of_two_runs() {
    let dir = place();
    let before = file("run-1795000000-0001", &[FIRST_ENTRY]);
    let today = file("run-1795000000-0003", &[FIRST_ENTRY, SECOND_ENTRY]);
    let paper = file("run-1795000000-0002", &[FIRST_ENTRY, THIRD_ENTRY]);
    put(&dir, BEFORE, &before);
    put(&dir, TODAY, &today);
    put(&dir, PAPER, &paper);
    assert!(step(&dir, "save_lessons"));
    let got = get(&dir, TODAY);
    for entry in [FIRST_ENTRY, SECOND_ENTRY, THIRD_ENTRY] {
        assert_eq!(count(&got, entry), 1, "{entry}: {got}");
    }
    let newest = "Runs read to: run-1795000000-0003";
    assert_eq!(read_lines(&got), [newest], "{got}");
    assert_eq!(got.lines().next(), Some(newest), "{got}");
    assert!(!got.contains("<<<<<<<"), "{got}");
    // A change of a paper stops the run at the next step.
    assert_eq!(get(&dir, PAPER), paper);
}

#[test]
fn save_lessons_keeps_the_newest_line_of_the_read_runs() {
    let pairs = [
        ("run-1794999999-9999", "run-1795000000-0001"),
        ("run-1795000000", "run-1795000000-0002"),
        ("run-1795000000-0009", "run-1795000000-0010"),
    ];
    for (older, newer) in pairs {
        for (today, paper) in [(older, newer), (newer, older)] {
            let dir = place();
            put(&dir, BEFORE, &file("run-1", &[FIRST_ENTRY]));
            put(&dir, TODAY, &file(today, &[FIRST_ENTRY]));
            put(&dir, PAPER, &file(paper, &[FIRST_ENTRY]));
            assert!(step(&dir, "save_lessons"));
            let got = get(&dir, TODAY);
            let want = format!("Runs read to: {newer}");
            assert_eq!(read_lines(&got), [want.as_str()], "{got}");
            assert_eq!(got.lines().next(), Some(want.as_str()), "{got}");
            assert_eq!(count(&got, FIRST_ENTRY), 1, "{got}");
        }
    }
}

/// Runs `save_lessons` with these entries in the three files. Gives the
/// project file at the end.
fn save(before: &[&str], today: &[&str], paper: &[&str]) -> String {
    let dir = place();
    let read = "run-1795000000-0001";
    put(&dir, BEFORE, &file(read, before));
    put(&dir, TODAY, &file(read, today));
    put(&dir, PAPER, &file(read, paper));
    assert!(step(&dir, "save_lessons"));
    get(&dir, TODAY)
}

#[test]
fn save_lessons_gets_the_mark_and_keeps_the_entry_of_another_run() {
    let got = save(
        &[FIRST_ENTRY, SECOND_ENTRY],
        &[FIRST_ENTRY, SECOND_ENTRY, THIRD_ENTRY],
        &[FIRST_DONE, SECOND_ENTRY],
    );
    assert_eq!(count(&got, FIRST_DONE), 1, "{got}");
    assert_eq!(count(&got, FIRST_ENTRY), 0, "{got}");
    assert_eq!(count(&got, SECOND_ENTRY), 1, "{got}");
    assert_eq!(count(&got, THIRD_ENTRY), 1, "{got}");
}

#[test]
fn save_lessons_marks_an_entry_that_another_run_added() {
    // The same text as `SECOND_ENTRY`, with other brackets. It stays.
    let other = "- The second entry. (22 November 2026)";
    let done = concat!(
        "- ~~The second entry.~~ (20 November 2026)",
        " Done: run-1795000000-0002"
    );
    let got = save(
        &[FIRST_ENTRY],
        &[FIRST_ENTRY, SECOND_ENTRY, other],
        &[FIRST_ENTRY, done, THIRD_ENTRY],
    );
    assert_eq!(count(&got, SECOND_ENTRY), 0, "{got}");
    assert_eq!(count(&got, done), 1, "{got}");
    assert_eq!(count(&got, other), 1, "{got}");
    assert_eq!(count(&got, FIRST_ENTRY), 1, "{got}");
    assert_eq!(count(&got, THIRD_ENTRY), 1, "{got}");
}

#[test]
fn save_lessons_leaves_no_unmarked_line_next_to_a_new_entry() {
    let got = save(&[FIRST_ENTRY], &[FIRST_ENTRY, SECOND_ENTRY], &[FIRST_DONE]);
    assert_eq!(count(&got, FIRST_DONE), 1, "{got}");
    assert_eq!(count(&got, FIRST_ENTRY), 0, "{got}");
    assert_eq!(count(&got, SECOND_ENTRY), 1, "{got}");
}

#[test]
fn save_lessons_keeps_one_line_of_an_entry_at_two_places() {
    let got = save(
        &[FIRST_ENTRY],
        &[SECOND_ENTRY, FIRST_ENTRY, THIRD_ENTRY],
        &[FIRST_ENTRY, SECOND_ENTRY],
    );
    for entry in [FIRST_ENTRY, SECOND_ENTRY, THIRD_ENTRY] {
        assert_eq!(count(&got, entry), 1, "{entry}: {got}");
    }
}

/// An entry with characters that a script can change by error.
const SLASHES: &str = r"- Zeta  keeps \n, \\, \1, %s, & and $HOME. (19 November 2026)";

/// `SLASHES` with the mark of a done entry.
const SLASHES_DONE: &str = concat!(
    r"- ~~Zeta  keeps \n, \\, \1, %s, & and $HOME.~~",
    " (19 November 2026) Done: run-1795000000-0001"
);

/// A lessons file with headings, other lines and entries in no sequence.
const RICH: [&str; 14] = [
    "Runs read to: run-1795000000-0001",
    "",
    "# Lessons",
    "",
    SLASHES,
    "- Alpha. (18 November 2026)",
    "",
    "## For the factory",
    "",
    "A note\twith a tab and two spaces at the end.  ",
    "  - An indented line.",
    "  - An indented line.",
    "",
    "- Mu. (17 November 2026)",
];

#[test]
fn save_lessons_keeps_the_headings_the_sequence_and_each_character() {
    let before = format!("{}\n", RICH.join("\n"));
    let paper = before
        .replace(SLASHES, SLASHES_DONE)
        .replace("run-1795000000-0001\n\n#", "run-1795000000-0002\n\n#")
        + "- Beta. (21 November 2026)\n";
    // First no other run changes the project file. Then a second run adds a
    // line far from the changes of the paper.
    let head = "## For the factory\n\n";
    let added = format!("{head}- Other run. (22 November 2026)\n");
    for (old, new) in [(head, head), (head, added.as_str())] {
        let dir = place();
        put(&dir, BEFORE, &before);
        put(&dir, TODAY, &before.replace(old, new));
        put(&dir, PAPER, &paper);
        assert!(step(&dir, "save_lessons"));
        assert_eq!(get(&dir, TODAY), paper.replace(old, new));
    }
}

#[test]
fn save_lessons_with_no_file_of_before_keeps_the_two_sides() {
    let dir = place();
    put(&dir, TODAY, &file("run-1795000000-0001", &[FIRST_ENTRY]));
    put(&dir, PAPER, &file("run-1795000000-0002", &[SECOND_ENTRY]));
    assert!(step(&dir, "save_lessons"));
    let got = get(&dir, TODAY);
    assert_eq!(count(&got, FIRST_ENTRY), 1, "{got}");
    assert_eq!(count(&got, SECOND_ENTRY), 1, "{got}");
    let newest = "Runs read to: run-1795000000-0002";
    assert_eq!(read_lines(&got), [newest], "{got}");
}

#[test]
fn save_lessons_with_no_lessons_file_gives_the_paper() {
    let dir = place();
    let paper = file("run-1795000000-0002", &[FIRST_ENTRY]);
    put(&dir, BEFORE, "");
    put(&dir, PAPER, &paper);
    assert!(step(&dir, "save_lessons"));
    assert_eq!(get(&dir, TODAY), paper);
}

#[test]
fn save_lessons_with_no_paper_is_bad_and_changes_nothing() {
    let dir = place();
    let today = file("run-1795000000-0001", &[FIRST_ENTRY]);
    put(&dir, BEFORE, &today);
    put(&dir, TODAY, &today);
    assert!(!step(&dir, "save_lessons"));
    assert_eq!(get(&dir, TODAY), today);
}

/// Each file and link below `dir`, with its content or its target.
fn snapshot(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let kind = fs::symlink_metadata(&path).unwrap().file_type();
        if kind.is_dir() {
            found.extend(snapshot(&path));
        } else if kind.is_symlink() {
            let target = fs::read_link(&path).unwrap();
            found.push((path, format!("link to {}", target.display())));
        } else {
            let content = fs::read_to_string(&path).unwrap();
            found.push((path, content));
        }
    }
    found.sort();
    found
}

/// A folder with a project file and a file of before. The file
/// `outside.md` is not a part of the paper.
fn place_with_outside_file() -> common::TempDir {
    let dir = place();
    let today = file("run-1795000000-0001", &[FIRST_ENTRY]);
    put(&dir, BEFORE, &today);
    put(&dir, TODAY, &today);
    let outside = file("run-1795000000-0002", &[SECOND_ENTRY]);
    put(&dir, "outside.md", &outside);
    dir
}

/// `save_lessons` gives a bad result and changes no file.
fn assert_refused(dir: &Path) {
    let before = snapshot(dir);
    assert!(!step(dir, "save_lessons"), "the paper must be refused");
    assert_eq!(snapshot(dir), before);
}

#[test]
fn save_lessons_refuses_a_paper_that_is_a_symbolic_link() {
    let dir = place_with_outside_file();
    symlink(dir.join("outside.md"), dir.join(PAPER)).unwrap();
    assert_refused(&dir);
}

#[test]
fn save_lessons_refuses_a_paper_with_a_second_hard_link() {
    let dir = place_with_outside_file();
    fs::hard_link(dir.join("outside.md"), dir.join(PAPER)).unwrap();
    assert_refused(&dir);
}

#[test]
fn save_lessons_refuses_a_paper_folder_that_is_a_symbolic_link() {
    let dir = place_with_outside_file();
    let paper = dir.join(PAPER);
    let paper_dir = paper.parent().unwrap();
    let other = dir.join("other");
    fs::rename(paper_dir, &other).unwrap();
    fs::copy(dir.join("outside.md"), other.join("lessons.md")).unwrap();
    symlink(&other, paper_dir).unwrap();
    assert_refused(&dir);
}

// ---------------------------------------------------------------------
// The step `tidy_lessons`
// ---------------------------------------------------------------------

#[test]
fn tidy_lessons_removes_only_the_done_entries_with_a_merged_pr() {
    let dir = place();
    let odd = r"- Text with \n, %s, $HOME and `*` stays.   (19 November 2026)";
    let all = [FIRST_ENTRY, MERGED, odd, OPEN, "", MERGED_PERSON];
    let mut today = file("run-1795000000-0004", &all);
    today.push_str("\n## For the factory\n- Last entry. (19 November 2026)\n");
    put(&dir, TODAY, &today);
    assert!(step(&dir, "tidy_lessons"));
    let gone = [format!("{MERGED}\n"), format!("{MERGED_PERSON}\n")];
    let mut want = today.clone();
    for line in &gone {
        want = want.replacen(line.as_str(), "", 1);
    }
    assert_eq!(get(&dir, TODAY), want);
    let calls = get(&dir, "bin/gh.txt");
    let head = "pr list --head codeumbrella/run-1795000000-0003 --state merged";
    assert!(calls.contains(head), "{calls}");
}

#[test]
fn tidy_lessons_keeps_an_entry_with_only_one_of_the_two_marks() {
    let dir = place();
    let kept = [
        "- No strikethrough. (19 November 2026) Done: run-1795000000-0001",
        "- ~~No done mark.~~ (19 November 2026)",
        "- ~~One part.~~ The rest. (19 November 2026) Done: run-1795000000-0001",
        "- A text with ~~marks~~ in it. (19 November 2026) Done: run-1795000000-0001",
    ];
    let today = file("run-1795000000-0004", &kept);
    put(&dir, TODAY, &today);
    assert!(step(&dir, "tidy_lessons"));
    assert_eq!(get(&dir, TODAY), today);
}

#[test]
fn tidy_lessons_keeps_a_last_line_with_no_line_end() {
    let dir = place();
    let today = format!("Runs read to: run-1\n\n{MERGED}\n{FIRST_ENTRY}");
    put(&dir, TODAY, &today);
    assert!(step(&dir, "tidy_lessons"));
    let want = format!("Runs read to: run-1\n\n{FIRST_ENTRY}");
    assert_eq!(get(&dir, TODAY).trim_end(), want);
}

#[test]
fn tidy_lessons_removes_nothing_if_gh_gives_an_error() {
    for list in [[MERGED, BROKEN], [BROKEN, MERGED]] {
        let dir = place();
        let today = file("run-1795000000-0004", &list);
        put(&dir, TODAY, &today);
        assert!(step(&dir, "tidy_lessons"), "the run must continue");
        assert_eq!(get(&dir, TODAY), today);
    }
}

#[test]
fn tidy_lessons_sends_only_a_run_id_to_gh() {
    let dir = place();
    let bad = [
        "- ~~One.~~ (19 November 2026) Done: run-1;touch pwned",
        "- ~~Two.~~ (19 November 2026) Done: $(touch pwned)",
        "- ~~Three.~~ (19 November 2026) Done: `touch pwned`",
        "- ~~Four.~~ (19 November 2026) Done: run-1795000000-0001 --repo a/b",
        "- ~~Five.~~ (19 November 2026) Done: master",
    ];
    let today = file("run-1795000000-0004", &bad);
    put(&dir, TODAY, &today);
    assert!(step(&dir, "tidy_lessons"));
    assert_eq!(get(&dir, TODAY), today);
    assert!(!dir.join("pwned").exists(), "a command of an entry ran");
    assert!(!dir.join("bin/gh.txt").exists(), "gh got a bad id");
}

#[test]
fn tidy_lessons_with_no_lessons_file_is_good_and_makes_none() {
    let dir = place();
    assert!(step(&dir, "tidy_lessons"));
    assert!(!dir.join(TODAY).exists(), "a new lessons file");
}

// ---------------------------------------------------------------------
// A sudden stop in a step
// ---------------------------------------------------------------------

/// The tools that can stop a step. Each one is also in the folder `/bin`.
const STOPPERS: [&str; 7] = ["cat", "cp", "ln", "mkdir", "mv", "rm", "rmdir"];

/// The maximum of tool starts that a test counts in one step.
const MOST: usize = 60;

/// A simulated tool that counts its starts. The file `number` tells at which
/// start it stops the step. It then sends a signal that no code catches.
/// With `before` in `when`, it does not do its own work first. After that,
/// no tool does work.
const STOPPING: &str = r#"d="BIN/stop"
if [ -e "$d/dead" ]; then kill -9 "$PPID"; exit 1; fi
n=$(($(/bin/cat "$d/count") + 1))
echo "$n" > "$d/count"
[ "$n" = "$(/bin/cat "$d/number")" ] || exec /bin/TOOL "$@"
: > "$d/dead"
[ "$(/bin/cat "$d/when")" = before ] || /bin/TOOL "$@"
kill -9 "$PPID"
exit 1"#;

/// Puts the tools of `STOPPERS` into the folder `bin` of `dir`. The next step
/// stops at the tool start with the number `at`. `when` is `before` or
/// `after`.
pub fn stop_at(dir: &Path, at: usize, when: &str) {
    let data = dir.join("bin/stop");
    fs::create_dir_all(&data).unwrap();
    fs::write(data.join("count"), "0").unwrap();
    fs::write(data.join("number"), at.to_string()).unwrap();
    fs::write(data.join("when"), when).unwrap();
    for name in STOPPERS {
        tool(dir, name, &STOPPING.replace("TOOL", name));
    }
}

/// Removes the tools of `stop_at`. Tells if they stopped a step.
pub fn stopped(dir: &Path) -> bool {
    for name in STOPPERS {
        fs::remove_file(dir.join("bin").join(name)).unwrap();
    }
    dir.join("bin/stop/dead").exists()
}

/// A project with two runs. The lessons file has three entries. The paper of
/// the run `ID` adds `SECOND_ENTRY`, and the other paper adds `THIRD_ENTRY`.
fn two_runs() -> common::TempDir {
    let dir = place();
    let read = "run-1795000000-0001";
    let start = file(read, &[MERGED, FIRST_ENTRY, OPEN]);
    put(&dir, TODAY, &start);
    for (id, entry) in [(ID, SECOND_ENTRY), (SECOND_ID, THIRD_ENTRY)] {
        let run = format!(".codeumbrella/runs/{id}");
        let paper = format!("{run}/papers/lessons");
        fs::create_dir_all(dir.join(&paper)).unwrap();
        common::merge_record(&dir.join(&run));
        put(&dir, &format!("{run}/lessons.before.md"), &start);
        let entries = [MERGED, FIRST_ENTRY, OPEN, entry];
        let text = file(read, &entries);
        put(&dir, &format!("{paper}/lessons.md"), &text);
    }
    dir
}

/// Checks that the lessons file has each of these entries one time, and no
/// other entry.
fn has_only(dir: &Path, entries: &[&str]) {
    let got = get(dir, TODAY);
    for entry in entries {
        assert_eq!(count(&got, entry), 1, "{entry}: {got}");
    }
    let all = got.lines().filter(|l| l.starts_with("- ")).count();
    assert_eq!(all, entries.len(), "{got}");
}

/// Stops the step `name` at each start of a tool, and then starts it again.
/// `end` has the entries of the file after the second try.
fn stop_and_start_again(name: &str, end: &[&str]) {
    for when in ["before", "after"] {
        let mut stops = 0;
        for at in 1..=MOST {
            let dir = two_runs();
            let start = get(&dir, TODAY);
            stop_at(&dir, at, when);
            let first = attempt(&dir, ID, name);
            if !stopped(&dir) {
                assert_eq!(first, Ok(()), "{name}, {when} {at}");
                break;
            }
            stops += 1;
            // The file is the full one of before or the full new one.
            if get(&dir, TODAY) != start {
                has_only(&dir, end);
            }
            let second = attempt(&dir, ID, name);
            assert_eq!(second, Ok(()), "{name}, {when} {at}");
            has_only(&dir, end);
            assert!(!dir.join(LOCK).exists(), "{name}, {when} {at}: a lock");
        }
        assert!((1..MOST).contains(&stops), "{name}, {when}: {stops} stops");
    }
}

#[test]
fn a_stop_in_save_lessons_and_a_second_start_keep_each_lesson() {
    let end = [MERGED, FIRST_ENTRY, OPEN, SECOND_ENTRY];
    stop_and_start_again("save_lessons", &end);
}

#[test]
fn a_stop_in_tidy_lessons_and_a_second_start_keep_each_lesson() {
    stop_and_start_again("tidy_lessons", &[FIRST_ENTRY, OPEN]);
}

// ---------------------------------------------------------------------
// Two steps at the same time
// ---------------------------------------------------------------------

/// A simulated `cp` or `mv`. It waits before the run `RUN` puts a new file in
/// the position of the lessons file. It goes on when the file `go` is there,
/// or after 60 seconds.
const PAUSE: &str = r#"case "$*" in
*"RUN"*" .codeumbrella/lessons.md")
  : > "BIN/paused"
  i=0
  while [ ! -e "BIN/go" ] && [ "$i" -lt 1200 ]; do
    /bin/sleep 0.05
    i=$((i + 1))
  done
  ;;
esac
exec /bin/TOOL "$@""#;

/// A simulated `sleep` that is short. The file `slept` shows its start.
const SHORT_SLEEP: &str = r#": > "BIN/slept"
exec /bin/sleep 0.05"#;

/// Waits until `done` gives `true`, 60 seconds at the maximum.
fn wait_for(done: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    false
}

/// Starts the step `first` of the run `ID`. Immediately before its write, the
/// step `second` of the other run starts. That one must wait for the write.
fn at_the_same_time(dir: &Path, first: &str, second: &str) {
    for name in ["cp", "mv"] {
        let script = PAUSE.replace("RUN", ID).replace("TOOL", name);
        tool(dir, name, &script);
    }
    tool(dir, "sleep", SHORT_SLEEP);
    let there = |name: &str| dir.join("bin").join(name).exists();
    thread::scope(|scope| {
        let one = scope.spawn(|| attempt(dir, ID, first));
        let paused = wait_for(|| there("paused") || one.is_finished());
        let two = scope.spawn(|| attempt(dir, SECOND_ID, second));
        let seen = wait_for(|| there("slept") || two.is_finished());
        let waits = !two.is_finished();
        put(dir, "bin/go", "");
        assert_eq!(one.join().unwrap(), Ok(()), "{first}");
        assert_eq!(two.join().unwrap(), Ok(()), "{second}");
        assert!(paused && seen, "{first}, {second}: a wait had no end");
        assert!(waits, "{second} did not wait for {first}");
    });
    assert!(there("paused"), "{first} did not write the file");
    assert!(!dir.join(LOCK).exists(), "{first}, {second}: a lock");
}

#[test]
fn two_runs_that_save_at_the_same_time_keep_the_lessons_of_each_other() {
    let dir = two_runs();
    at_the_same_time(&dir, "save_lessons", "save_lessons");
    let end = [MERGED, FIRST_ENTRY, OPEN, SECOND_ENTRY, THIRD_ENTRY];
    has_only(&dir, &end);
}

#[test]
fn save_lessons_and_tidy_lessons_at_the_same_time_keep_each_change() {
    let dir = two_runs();
    at_the_same_time(&dir, "save_lessons", "tidy_lessons");
    has_only(&dir, &[FIRST_ENTRY, OPEN, SECOND_ENTRY]);
    let dir = two_runs();
    at_the_same_time(&dir, "tidy_lessons", "save_lessons");
    has_only(&dir, &[FIRST_ENTRY, OPEN, THIRD_ENTRY]);
}

/// A reader that opened the file before the write keeps the full text of
/// before. A second hard link shows this: a move does not change its text.
#[test]
fn the_write_is_one_move_and_keeps_the_mode_of_the_file() {
    for name in ["save_lessons", "tidy_lessons"] {
        let dir = two_runs();
        let start = get(&dir, TODAY);
        let path = dir.join(TODAY);
        let mode = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&path, mode).unwrap();
        fs::hard_link(&path, dir.join("reader")).unwrap();
        assert_eq!(attempt(&dir, ID, name), Ok(()), "{name}");
        assert_ne!(get(&dir, TODAY), start, "{name}");
        assert_eq!(get(&dir, "reader"), start, "{name}");
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{name}: {mode:o}");
        assert!(!dir.join(LOCK).exists(), "{name}: a lock");
    }
}

/// A move replaces a link and does not change its target. So the steps refuse
/// a lessons file that is a link. The error text gives the next step, and the
/// step is good after it.
#[test]
fn a_lessons_file_that_is_a_link_is_refused() {
    for name in ["save_lessons", "tidy_lessons"] {
        let dir = two_runs();
        let start = get(&dir, TODAY);
        let target = dir.join("target.md");
        fs::rename(dir.join(TODAY), &target).unwrap();
        symlink(&target, dir.join(TODAY)).unwrap();
        let error = attempt(&dir, ID, name).unwrap_err();
        for word in [TODAY, "link", "resume"] {
            assert!(error.contains(word), "{name}: {word}: {error}");
        }
        let length = error.trim().chars().count();
        assert!(length <= LONGEST, "{name}: {length}: {error}");
        assert!(dir.join(TODAY).is_symlink(), "{name}: no link");
        assert_eq!(get(&dir, "target.md"), start, "{name}");
        assert!(!dir.join(LOCK).exists(), "{name}: a lock");
        // The next step: a plain file in the position of the link.
        fs::remove_file(dir.join(TODAY)).unwrap();
        fs::rename(&target, dir.join(TODAY)).unwrap();
        assert_eq!(attempt(&dir, ID, name), Ok(()), "{name}");
    }
}

// ---------------------------------------------------------------------
// A lock that stays
// ---------------------------------------------------------------------

/// The maximum of characters of an error for the lock or for a link. So
/// `status` shows all of it.
const LONGEST: usize = 270;

/// A simulated `sleep`. It only moves the simulated clock.
const CLOCK_SLEEP: &str = r#"c=$(cat "BIN/clock")
echo $((c + ${1%s})) > "BIN/clock""#;

/// A simulated `date`. The seconds come from the simulated clock.
const CLOCK_DATE: &str = r#"[ "$*" = "+%s" ] || exec /bin/date "$@"
c=$(cat "BIN/clock")
echo $((1800000000 + c))"#;

/// Runs a step that must stop at the lock after about 60 seconds on the
/// simulated clock. The lessons file stays. Gives the error text.
fn lock_error(dir: &Path, id: &str, name: &str) -> String {
    tool(dir, "sleep", CLOCK_SLEEP);
    tool(dir, "date", CLOCK_DATE);
    put(dir, "bin/clock", "0");
    let start = get(dir, TODAY);
    let result = attempt(dir, id, name);
    for clock in ["sleep", "date"] {
        fs::remove_file(dir.join("bin").join(clock)).unwrap();
    }
    let Err(error) = result else {
        panic!("{name} of {id} did not stop at the lock");
    };
    let time: u64 = get(dir, "bin/clock").trim().parse().unwrap();
    assert!((50..=90).contains(&time), "{time} seconds: {error}");
    assert_eq!(get(dir, TODAY), start, "{error}");
    assert!(dir.join(LOCK).exists(), "no lock: {error}");
    for word in [LOCK, "resume"] {
        assert!(error.contains(word), "{word}: {error}");
    }
    let length = error.trim().chars().count();
    assert!(length <= LONGEST, "{length}: {error}");
    error
}

/// A project in which the run `ID` stopped in `save_lessons` with the lock.
fn stopped_with_the_lock() -> common::TempDir {
    for at in 1..=MOST {
        let dir = two_runs();
        stop_at(&dir, at, "before");
        attempt(&dir, ID, "save_lessons").ok();
        let stop = stopped(&dir);
        if dir.join(LOCK).exists() {
            return dir;
        }
        assert!(stop, "the step had an end and no stop with {LOCK}");
    }
    panic!("no stop with {LOCK}");
}

/// The person does one of the two next steps of the error text. Then the
/// other run goes on, and no lesson is gone.
#[test]
fn a_lock_of_a_stopped_run_tells_the_next_step() {
    for name in ["save_lessons", "tidy_lessons"] {
        for next in ["resume", "remove"] {
            let dir = stopped_with_the_lock();
            let error = lock_error(&dir, SECOND_ID, name);
            let status = format!("codeumbrella status {ID}");
            assert!(error.contains(&status), "{error}");
            if next == "remove" {
                fs::remove_file(dir.join(LOCK)).unwrap();
            }
            let result = attempt(&dir, ID, "save_lessons");
            assert_eq!(result, Ok(()), "{name}, {next}");
            let result = attempt(&dir, SECOND_ID, name);
            assert_eq!(result, Ok(()), "{name}, {next}");
            if name == "tidy_lessons" {
                has_only(&dir, &[FIRST_ENTRY, OPEN, SECOND_ENTRY]);
            } else {
                let end = [MERGED, FIRST_ENTRY, OPEN, SECOND_ENTRY, THIRD_ENTRY];
                has_only(&dir, &end);
            }
        }
    }
}

/// The number of a command that ended.
fn ended_number() -> u32 {
    let mut child = Command::new("true").spawn().unwrap();
    let number = child.id();
    child.wait().unwrap();
    number
}

/// The number of this test is the number of a live command.
#[test]
fn a_step_removes_only_a_lock_of_an_ended_command_of_its_own_run() {
    let live = std::process::id();
    for name in ["save_lessons", "tidy_lessons"] {
        let ended = ended_number();
        let kept = [
            format!("{ID} {live}\n"),
            format!("{SECOND_ID} {ended}\n"),
            format!("{ID}\n"),
            format!("{ID} x\n"),
            String::new(),
        ];
        for lock in kept {
            let dir = two_runs();
            put(&dir, LOCK, &lock);
            lock_error(&dir, ID, name);
            assert_eq!(get(&dir, LOCK), lock, "{name}");
        }
        let dir = two_runs();
        put(&dir, LOCK, &format!("{ID} {}\n", ended_number()));
        assert_eq!(attempt(&dir, ID, name), Ok(()), "{name}");
        assert!(!dir.join(LOCK).exists(), "{name}: a lock");
    }
}

/// `git` gives an error in the middle of the step, with no sudden stop.
#[test]
fn a_bad_save_lessons_keeps_no_lock() {
    let dir = two_runs();
    let start = get(&dir, TODAY);
    tool(&dir, "git", "exit 255");
    assert!(attempt(&dir, ID, "save_lessons").is_err(), "a good result");
    fs::remove_file(dir.join("bin/git")).unwrap();
    assert_eq!(get(&dir, TODAY), start);
    assert!(!dir.join(LOCK).exists(), "a lock");
    assert_eq!(attempt(&dir, SECOND_ID, "save_lessons"), Ok(()));
}

// ---------------------------------------------------------------------
// Runs with the built command
// ---------------------------------------------------------------------

/// A sheet with the steps from `copy` to `tidy_lessons`.
const SHEET: &str = r"start: copy
steps:
  copy:
    type: command
    run: COPY
    next: learn
  learn:
    role: learner
    provider: claude
    model: m
    effort: low
    writes: [lessons]
    next: approval
  approval:
    type: person
    next: merge
  merge:
    type: command
    run: MERGE
    next: save_lessons
  save_lessons:
    type: command
    run: SAVE
    next: tidy_lessons
  tidy_lessons:
    type: command
    run: TIDY
";

/// A simulated `claude`. It writes the paper `lessons`.
const CLAUDE: &str = r#"cp "BIN/lessons.md" ../papers/lessons/lessons.md
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

/// The commands of a step of the default sheet, as a list for a sheet.
fn commands(name: &str) -> String {
    let graph = default_sheet();
    let step = graph.step(name).unwrap();
    serde_json::to_string(&step.run).unwrap()
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir);
    command.env("PATH", path_with_bin(dir));
    command.output().unwrap()
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// A run that ends after a yes. The paper has one done entry. `gh` is the
/// simulated tool. Gives the lessons file of the project at the end.
fn full_run(gh: &str) -> String {
    let dir = folder();
    fs::create_dir_all(dir.join("bin")).unwrap();
    let init = cu(&dir, &["init"]);
    assert!(init.status.success(), "{}", all(&init));
    git(&dir, &["init", "--quiet"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "--quiet", "-m", "first"]);
    tool(&dir, "claude", CLAUDE);
    tool(&dir, "gh", gh);
    let paper = file("run-1795000000-0004", &[MERGED, SECOND_ENTRY]);
    put(&dir, "bin/lessons.md", &paper);
    let sheet = SHEET.replace("COPY", &commands("copy"));
    let sheet = sheet.replace("MERGE", &merge_commands());
    let sheet = sheet.replace("SAVE", &commands("save_lessons"));
    let sheet = sheet.replace("TIDY", &commands("tidy_lessons"));
    put(&dir, ".codeumbrella/graph.yaml", &sheet);
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let printed = all(&run);
    assert!(printed.contains("Status:   Waiting"), "{printed}");
    let line = printed.lines().find(|l| l.starts_with("Run:      "));
    let id = &line.expect("a run")["Run:      ".len()..];
    let yes = cu(&dir, &["answer", id, "approval", "yes"]);
    let printed = all(&yes);
    assert!(printed.contains("Status:   Done"), "{printed}");
    get(&dir, TODAY)
}

#[test]
fn a_run_ends_with_no_done_entry_of_a_merged_pr() {
    let got = full_run(r#"case "$*" in *"pr list"*) echo 7 ;; esac"#);
    assert_eq!(count(&got, MERGED), 0, "{got}");
    assert_eq!(count(&got, SECOND_ENTRY), 1, "{got}");
}

#[test]
fn a_run_continues_and_keeps_the_entry_if_gh_cannot_list() {
    let got = full_run(r#"case "$*" in *"pr list"*) exit 1 ;; esac"#);
    assert_eq!(count(&got, MERGED), 1, "{got}");
    assert_eq!(count(&got, SECOND_ENTRY), 1, "{got}");
}

// ---------------------------------------------------------------------
// The rules pages and the documents
// ---------------------------------------------------------------------
