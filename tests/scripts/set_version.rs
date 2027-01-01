//! Tests of the number that `scripts/set-version` sets. The parts with new
//! lines in `CHANGELOG.md` select it. Real git, no worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;

const LOG: &str = "CHANGELOG.md";

/// The time that the script gets when `CHANGELOG.md` is a FIFO.
const LIMIT: Duration = Duration::from_secs(20);

/// The text of `Cargo.toml` and `Cargo.lock`. `V` is the version.
const OWN: &str = "name = \"codeumbrella\"\nversion = \"V\"\n";

const PLUGIN: &str = "{\n  \"version\": \"V\"\n}\n";

/// The version files.
const FILES: [(&str, &str); 4] = [
    ("Cargo.toml", OWN),
    ("Cargo.lock", OWN),
    (".claude-plugin/plugin.json", PLUGIN),
    (".codex-plugin/plugin.json", PLUGIN),
];

/// The end of each `CHANGELOG.md`: one earlier version and an address.
const END: &str = "## [3.7.0] - 2026-12-01

### Added

- The first thing.

[Unreleased]: https://example.com/a
";

/// A `CHANGELOG.md` with the text `new` below `Unreleased`.
fn log(new: &str) -> String {
    format!("# Changelog\n\n## [Unreleased]\n\n{new}{END}")
}

/// The part `name` with one line.
fn part(name: &str, line: &str) -> String {
    format!("### {name}\n\n- {line}\n\n")
}

fn shown(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Gives a command a name for its commits, and no git settings of the
/// computer.
fn own_git(command: &mut Command) -> &mut Command {
    for who in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{who}_NAME"), "t");
        command.env(format!("GIT_{who}_EMAIL"), "t@t");
    }
    for level in ["GLOBAL", "SYSTEM"] {
        command.env(format!("GIT_CONFIG_{level}"), "/dev/null");
    }
    command
}

/// Runs `git` in `dir`. Gives the output text.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    command.args(args).current_dir(dir);
    let out = own_git(&mut command).output().unwrap();
    assert!(out.status.success(), "git {args:?}: {}", shown(&out));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A bare `origin` and the work copy of a run, in one temp folder.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// Master of `origin` has `version` and the changelog `text`.
    fn new(version: &str, text: &str) -> Self {
        let top = common::temp_folder("set-version");
        let origin = top.join("origin.git").display().to_string();
        let start = ["init", "--bare", "--initial-branch=master", &origin];
        git(&top, &start);
        git(&top, &["clone", "--quiet", &origin, "work"]);
        let work = top.join("work");
        let project = Self { top, work };
        project.master_gets(version, text);
        let branch = ["checkout", "--quiet", "-b", "codeumbrella/run-1"];
        git(&project.work, &branch);
        project
    }

    /// Writes a file of the work copy.
    fn put(&self, name: &str, text: &str) {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }

    /// Writes `version` into the version files.
    fn set(&self, version: &str) {
        for (name, text) in FILES {
            self.put(name, &text.replace('V', version));
        }
    }

    fn commit(&self, message: &str) {
        git(&self.work, &["add", "-A"]);
        git(&self.work, &["commit", "--quiet", "-m", message]);
    }

    /// Puts the commit of the work copy on master of `origin`.
    fn push(&self) {
        let push = ["push", "--quiet", "origin", "HEAD:refs/heads/master"];
        git(&self.work, &push);
    }

    /// Master gets one more commit, with `version` and the changelog `text`.
    fn master_gets(&self, version: &str, text: &str) {
        self.set(version);
        self.put(LOG, text);
        self.commit("master");
        self.push();
    }

    /// Commits the changelog `text`, as the builder does.
    fn change(&self, text: &str) {
        self.put(LOG, text);
        self.commit("change");
    }

    /// The command that starts the script on the work copy, with the locale of
    /// many computers.
    fn script(&self) -> Command {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut command = Command::new("sh");
        command.arg(root.join("scripts/set-version"));
        command.arg(&self.work).current_dir(&self.top);
        command.env("LC_ALL", "en_US.UTF-8");
        own_git(&mut command);
        command
    }

    /// Starts the script on the work copy.
    fn start(&self) -> Output {
        common::output(&mut self.script())
    }

    /// Starts the script. Gives the version that each version file has in
    /// the last commit.
    fn version_after(&self) -> String {
        let out = self.start();
        assert!(out.status.success(), "{}", shown(&out));
        let toml = git(&self.work, &["show", "HEAD:Cargo.toml"]);
        let found = toml.split('"').nth(3).unwrap().to_owned();
        for (name, text) in FILES {
            let have = git(&self.work, &["show", &format!("HEAD:{name}")]);
            assert_eq!(have, text.replace('V', &found).trim(), "{name}");
        }
        found
    }

    /// The commit and the open changes of the work copy.
    fn look(&self) -> [String; 2] {
        let asks = [["rev-parse", "HEAD"], ["status", "--porcelain"]];
        asks.map(|ask| git(&self.work, &ask))
    }

    /// The script must stop with `words` in its error and change nothing.
    fn stops_with(&self, words: &str) {
        self.stops(&mut self.script(), words);
    }

    /// Does the work of `stops_with` for a `command` of the test.
    fn stops(&self, command: &mut Command, words: &str) {
        let before = self.look();
        let out = common::output(command);
        assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(words), "{error}");
        assert_eq!(self.look(), before, "the work copy changed");
    }
}

// ---------------------------------------------------------------------
// The number for each part
// ---------------------------------------------------------------------

#[test]
fn a_repair_adds_one_to_the_last_number() {
    for name in ["Fixed", "Security"] {
        let project = Project::new("3.7.3", &log(""));
        project.change(&log(&part(name, "A repair.")));
        assert_eq!(project.version_after(), "3.7.4", "{name}");
    }
}

#[test]
fn a_new_or_changed_thing_adds_one_to_the_middle_number() {
    for name in ["Added", "Changed", "Deprecated", "Removed"] {
        let project = Project::new("3.7.3", &log(""));
        project.change(&log(&part(name, "A new thing.")));
        assert_eq!(project.version_after(), "3.8.0", "{name}");
    }
}

#[test]
fn no_line_adds_one_to_the_last_number() {
    let project = Project::new("3.7.3", &log(""));
    assert_eq!(project.version_after(), "3.7.4", "no part");
    project.change(&log("### Added\n\n### Changed\n \n### Fixed\n\n"));
    assert_eq!(project.version_after(), "3.7.4", "parts with no line");
}

#[test]
fn a_repair_next_to_a_new_thing_changes_the_middle_number() {
    let added = part("Added", "A new thing.");
    let fixed = part("Fixed", "A repair.");
    for new in [format!("{added}{fixed}"), format!("{fixed}{added}")] {
        let project = Project::new("3.7.3", &log(""));
        project.change(&log(&new));
        assert_eq!(project.version_after(), "3.8.0", "{new}");
    }
}

#[test]
fn the_first_number_stays() {
    for (old, name, new) in [
        ("3.9.9", "Fixed", "3.9.10"),
        ("3.9.9", "Added", "3.10.0"),
        ("7.4.2", "Security", "7.4.3"),
        ("7.4.2", "Removed", "7.5.0"),
    ] {
        let project = Project::new(old, &log(""));
        project.change(&log(&part(name, "A thing.")));
        assert_eq!(project.version_after(), new, "{old} {name}");
    }
}

#[test]
fn a_second_start_keeps_the_middle_number() {
    let project = Project::new("3.7.3", &log(""));
    project.change(&log(&part("Added", "A new thing.")));
    assert_eq!(project.version_after(), "3.8.0");
    let before = project.look();
    assert_eq!(project.version_after(), "3.8.0");
    assert_eq!(project.look(), before, "a second commit");
}

/// A part name is text of a worker, so the line does not have it.
#[test]
fn the_script_prints_one_line_with_the_numbers_and_the_cause() {
    let none = "3.7.3 -> 3.7.4: no new line";
    let repair = "3.7.3 -> 3.7.4: new lines only in Fixed or Security";
    let other = concat!(
        "3.7.3 -> 3.8.0: a new line in a part ",
        "that is not Fixed or Security"
    );
    for (new, words) in [
        ("A text with no part.\n\n".to_owned(), none),
        (part("Fixed", "A repair."), repair),
        (part("Security", "A repair."), repair),
        (part("Added", "A new thing."), other),
        (part("New \u{1b}[31mthings", "A new thing."), other),
    ] {
        let project = Project::new("3.7.3", &log(""));
        project.change(&log(&new));
        for start in ["first", "second"] {
            let out = project.start();
            assert!(out.status.success(), "{}", shown(&out));
            let line = String::from_utf8_lossy(&out.stdout);
            let want = format!("set-version: {words}\n");
            assert_eq!(line, want, "the {start} start");
        }
    }
}

// ---------------------------------------------------------------------
// The text of the part `Unreleased`
// ---------------------------------------------------------------------

#[test]
fn the_heading_can_have_no_link_and_other_line_ends() {
    let text = log(&part("Added", "A new thing."));
    let plain = text.replace("## [Unreleased]", "## Unreleased");
    let other = text.replace('\n', "\r\n");
    for text in [plain, other] {
        let project = Project::new("3.7.3", &log(""));
        project.change(&text);
        assert_eq!(project.version_after(), "3.8.0", "{text:?}");
    }
}

#[test]
fn a_line_in_a_part_with_a_different_name_changes_the_middle_number() {
    let project = Project::new("3.7.3", &log(""));
    project.change(&log(&part("New things", "A new thing.")));
    assert_eq!(project.version_after(), "3.8.0");
}

#[test]
fn a_text_before_the_first_part_does_not_count() {
    let project = Project::new("3.7.3", &log(""));
    project.change(&log("A text with no part.\n\n"));
    assert_eq!(project.version_after(), "3.7.4");
}

/// With no version below `Unreleased`, the addresses are in its last part.
#[test]
fn the_addresses_at_the_end_do_not_count() {
    let address = "[Unreleased]: https://example.com/a\n";
    let project = Project::new("3.7.3", &log(""));
    project.change(&format!("## [Unreleased]\n\n### Added\n\n{address}"));
    assert_eq!(project.version_after(), "3.7.4");
}

// ---------------------------------------------------------------------
// The lines of an earlier version
// ---------------------------------------------------------------------

/// Version 3.7.3 is on master, and its line is not below its version.
#[test]
fn lines_of_an_earlier_version_do_not_count() {
    let earlier = part("Added", "An earlier thing.");
    let project = Project::new("3.7.2", &log(""));
    project.master_gets("3.7.3", &log(&earlier));
    assert_eq!(project.version_after(), "3.7.4", "no new line");
    let spaces = earlier.replace("thing.", "thing. \r");
    project.change(&log(&spaces));
    assert_eq!(project.version_after(), "3.7.4", "a new line end");
    let fixed = part("Fixed", "A repair.");
    project.change(&log(&format!("{earlier}{fixed}")));
    assert_eq!(project.version_after(), "3.7.4", "a new repair");
    let changed = part("Changed", "A new thing.");
    project.change(&log(&format!("{earlier}{changed}")));
    assert_eq!(project.version_after(), "3.8.0", "a new thing");
}

#[test]
fn a_moved_line_does_not_count() {
    let earlier = part("Added", "An earlier thing.");
    let project = Project::new("3.7.2", &log(""));
    project.master_gets("3.7.3", &log(&earlier));
    let fixed = part("Fixed", "A repair.");
    let below = format!("{fixed}## [3.7.3] - 2026-12-02\n\n{earlier}");
    project.change(&log(&below));
    assert_eq!(project.version_after(), "3.7.4");
}

/// A PR by hand can merge with no new version. The next version is the first
/// one that has its line.
#[test]
fn a_line_with_no_version_of_its_own_counts() {
    let added = part("Added", "A new thing.");
    let project = Project::new("3.7.3", &log(""));
    project.master_gets("3.7.3", &log(&added));
    assert_eq!(project.version_after(), "3.8.0", "no new line");
    let fixed = part("Fixed", "A repair.");
    project.change(&log(&format!("{added}{fixed}")));
    assert_eq!(project.version_after(), "3.8.0", "a new repair");
}

/// A commit by hand can change `Cargo.toml` and keep the version. That commit
/// did not set the version, so the lines before it can be new.
#[test]
fn a_change_of_cargo_toml_with_the_same_version_is_not_the_base() {
    let project = Project::new("3.7.2", &log(""));
    let toml = OWN.replace('V', "3.7.3");
    project.set("3.7.3");
    project.put("Cargo.toml", &format!("{toml}edition = \"2024\"\n"));
    project.commit("Version 3.7.3");
    project.push();
    let added = part("Added", "A new thing.");
    project.put(LOG, &log(&added));
    project.commit("a line by hand");
    project.push();
    project.put("Cargo.toml", &toml);
    project.commit("a different change of Cargo.toml");
    project.push();
    assert_eq!(project.version_after(), "3.8.0", "no new line");
    let fixed = part("Fixed", "A repair.");
    project.change(&log(&format!("{added}{fixed}")));
    assert_eq!(project.version_after(), "3.8.0", "a new repair");
}

#[test]
fn a_new_line_with_the_text_of_an_earlier_version_counts() {
    let project = Project::new("3.7.3", &log(""));
    project.change(&log(&part("Added", "The first thing.")));
    assert_eq!(project.version_after(), "3.8.0");
}

/// The branch sets its version, and a repair then adds the line. Only the
/// merge commit on master has the two.
#[test]
fn a_merge_commit_has_the_lines_of_its_version() {
    let project = Project::new("3.7.2", &log(""));
    project.set("3.7.3");
    project.commit("Version 3.7.3");
    project.change(&log(&part("Added", "An earlier thing.")));
    let detach = ["checkout", "--quiet", "--detach", "origin/master"];
    git(&project.work, &detach);
    let merge = ["merge", "--no-ff", "-m", "merge", "codeumbrella/run-1"];
    git(&project.work, &merge);
    project.push();
    let branch = ["checkout", "--quiet", "-b", "codeumbrella/run-2"];
    git(&project.work, &branch);
    assert_eq!(project.version_after(), "3.7.4");
}

#[test]
fn master_with_no_changelog_or_no_part_has_no_earlier_line() {
    let text = log(&part("Added", "A new thing."));
    let project = Project::new("3.7.3", "# Changelog\n");
    project.change(&text);
    assert_eq!(project.version_after(), "3.8.0", "no part");
    let project = Project::new("3.7.2", &log(""));
    fs::remove_file(project.work.join(LOG)).unwrap();
    project.set("3.7.3");
    project.commit("no changelog");
    project.push();
    project.change(&text);
    assert_eq!(project.version_after(), "3.8.0", "no file");
}

/// A worker can write `.git` of the work copy. Git then reads a different
/// text for the file on master, if the script does not refuse that.
#[test]
fn a_replace_ref_of_a_worker_changes_nothing() {
    let project = Project::new("3.7.2", &log(""));
    let earlier = part("Added", "An earlier thing.");
    project.master_gets("3.7.3", &log(&earlier));
    let path = format!("origin/master:{LOG}");
    let master = git(&project.work, &["rev-parse", &path]);
    let copy = project.top.join("copy.md");
    fs::write(&copy, log("")).unwrap();
    let copy = copy.display().to_string();
    let worker = git(&project.work, &["hash-object", "-w", &copy]);
    git(&project.work, &["replace", &master, &worker]);
    let read = git(&project.work, &["show", &path]);
    assert!(!read.contains("An earlier thing."), "{read}");
    assert_eq!(project.version_after(), "3.7.4");
}

/// A worker can write `.git/info/grafts` of the work copy. With this one, git
/// reads the last commit of master as the first commit.
#[test]
fn a_graft_of_a_worker_changes_nothing() {
    let project = Project::new("3.7.3", &log(""));
    let added = part("Added", "A new thing.");
    project.master_gets("3.7.3", &log(&added));
    let master = git(&project.work, &["rev-parse", "origin/master"]);
    let info = project.work.join(".git/info");
    fs::create_dir_all(&info).unwrap();
    fs::write(info.join("grafts"), format!("{master}\n")).unwrap();
    let count = ["rev-list", "--count", "origin/master"];
    let count = git(&project.work, &count);
    assert_eq!(count, "1", "git does not read the graft");
    assert_eq!(project.version_after(), "3.8.0");
}

// ---------------------------------------------------------------------
// The errors
// ---------------------------------------------------------------------

#[test]
fn a_shallow_clone_stops_the_script_with_the_next_step() {
    let mut project = Project::new("3.7.2", &log(""));
    project.master_gets("3.7.3", &log(""));
    let origin = format!("file://{}", project.top.join("origin.git").display());
    let clone = ["clone", "--quiet", "--depth", "1", &origin, "shallow"];
    git(&project.top, &clone);
    project.work = project.top.join("shallow");
    project.stops_with("is a shallow clone");
    project.stops_with("git fetch --unshallow");
}

/// Master has one earlier line, and the work copy has one new repair. An
/// error that the script does not see gives an incorrect number.
fn with_a_repair() -> Project {
    let earlier = part("Added", "An earlier thing.");
    let project = Project::new("3.7.2", &log(""));
    project.master_gets("3.7.3", &log(&earlier));
    let fixed = part("Fixed", "A repair.");
    project.change(&log(&format!("{earlier}{fixed}")));
    project
}

/// The script reads the file, the commit before and its version.
#[test]
fn a_git_object_that_is_not_there_stops_the_script() {
    for name in [
        "origin/master:CHANGELOG.md",
        "origin/master~1",
        "origin/master~1:Cargo.toml",
    ] {
        let project = with_a_repair();
        let id = git(&project.work, &["rev-parse", name]);
        let (folder, file) = id.split_at(2);
        let objects = project.work.join(".git/objects");
        let object = objects.join(folder).join(file);
        let gone = fs::remove_file(&object);
        gone.unwrap_or_else(|e| panic!("{name}: {e}"));
        project.stops_with("set-version: git cannot read");
    }
}

#[test]
fn an_error_of_awk_stops_the_script() {
    let project = with_a_repair();
    let tools = project.top.join("tools");
    fs::create_dir(&tools).unwrap();
    common::put_tool(&tools, "awk", "#!/bin/sh\nexit 2\n");
    let path = std::env::var("PATH").unwrap();
    let mut command = project.script();
    command.env("PATH", format!("{}:{path}", tools.display()));
    let words = "set-version: awk cannot compare CHANGELOG.md";
    project.stops(&mut command, words);
}

/// A read of a FIFO waits with no end, so this test has a time limit.
#[test]
fn a_fifo_as_changelog_stops_the_script_with_no_wait() {
    let project = Project::new("3.7.3", &log(""));
    let path = project.work.join(LOG);
    fs::remove_file(&path).unwrap();
    let made = Command::new("mkfifo").arg(&path).status().unwrap();
    assert!(made.success(), "mkfifo: {made}");
    let before = git(&project.work, &["rev-parse", "HEAD"]);
    let out = common::output_in(&mut project.script(), LIMIT);
    let out = out.expect("the script waits for the FIFO");
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    let error = String::from_utf8_lossy(&out.stderr);
    let words = "set-version: CHANGELOG.md is not a file";
    assert!(error.contains(words), "{error}");
    let after = git(&project.work, &["rev-parse", "HEAD"]);
    assert_eq!(after, before, "a new commit");
    for (name, text) in FILES {
        let have = fs::read_to_string(project.work.join(name)).unwrap();
        assert_eq!(have, text.replace('V', "3.7.3"), "{name}");
    }
}

#[test]
fn a_linked_changelog_stops_the_script() {
    let project = Project::new("3.7.3", &log(""));
    let path = project.work.join(LOG);
    let good = project.top.join("good.md");
    fs::write(&good, log("")).unwrap();
    for target in [good, project.top.join("not-there.md")] {
        fs::remove_file(&path).unwrap();
        symlink(&target, &path).unwrap();
        project.stops_with("set-version: CHANGELOG.md is a link");
    }
}

#[test]
fn a_changelog_that_is_no_file_stops_the_script() {
    let project = Project::new("3.7.3", &log(""));
    let path = project.work.join(LOG);
    fs::remove_file(&path).unwrap();
    project.stops_with("set-version: CHANGELOG.md is not a file");
    fs::create_dir(&path).unwrap();
    project.stops_with("set-version: CHANGELOG.md is not a file");
}

/// The address of `Unreleased` in `END` is not the part.
#[test]
fn a_changelog_with_no_part_unreleased_stops_the_script() {
    let project = Project::new("3.7.3", &log(""));
    for text in [END, "", "Unreleased\n", "### Unreleased\n"] {
        project.change(text);
        let words = "set-version: CHANGELOG.md has no part Unreleased";
        project.stops_with(words);
    }
}

// ---------------------------------------------------------------------
// The file is only text
// ---------------------------------------------------------------------

#[test]
fn the_script_runs_no_text_of_the_changelog() {
    let project = Project::new("3.7.2", &log(""));
    let marker = project.top.join("marker");
    let bad = format!("touch {}", marker.display());
    let line = format!("$({bad}) `{bad}` '; {bad}; ' \"; {bad}; \" %s \\n &");
    let text = log(&part("Added", &line));
    project.change(&text);
    assert_eq!(project.version_after(), "3.8.0", "a new line");
    // The same line on master is a line of an earlier version.
    project.master_gets("3.7.3", &text);
    assert_eq!(project.version_after(), "3.7.4", "an earlier line");
    assert!(!marker.exists(), "a text of the changelog ran");
}

#[test]
fn a_changelog_with_bytes_that_are_not_utf_8_works() {
    let project = Project::new("3.7.3", &log(""));
    let mut bytes = b"## [Unreleased]\n\n### Added\n\n- A thing ".to_vec();
    bytes.extend([0xff, 0xfe, b'\n']);
    fs::write(project.work.join(LOG), bytes).unwrap();
    project.commit("change");
    assert_eq!(project.version_after(), "3.8.0");
}

// ---------------------------------------------------------------------
// The look for two texts of one entry
// ---------------------------------------------------------------------

/// The run and master give one entry two texts, and the merge is open. The
/// lines of the two sides are in `CHANGELOG.md`.
fn open_merge() -> Project {
    let fixed = |line: &str| log(&part("Fixed", line));
    let project = Project::new("3.7.3", &fixed("The box is on the list."));
    project.put(".gitattributes", "CHANGELOG.md merge=union\n");
    project.commit("rules");
    project.push();
    project.change(&fixed("The box is not on the list."));
    git(
        &project.work,
        &["checkout", "--quiet", "--detach", "origin/master"],
    );
    project.change(&fixed("The box and the list do not overlap."));
    project.push();
    git(
        &project.work,
        &["checkout", "--quiet", "codeumbrella/run-1"],
    );
    let merge = ["merge", "--quiet", "--no-commit", "origin/master"];
    git(&project.work, &merge);
    project
}

/// Starts the script with these words. It must give this exit code.
fn gives(project: &Project, words: &[&str], code: i32) {
    let out = common::output(project.script().args(words));
    assert_eq!(out.status.code(), Some(code), "{words:?}: {}", shown(&out));
}

#[test]
fn a_merge_commit_that_keeps_one_text_needs_no_correction() {
    let project = open_merge();
    let text = fs::read_to_string(project.work.join(LOG)).unwrap();
    project.change(&text.replace("- The box is not on the list.\n", ""));
    gives(&project, &["two-texts"], 0);
}

#[test]
fn a_correction_needs_a_commit_and_a_commit_with_two_texts() {
    let project = open_merge();
    project.commit("merge");
    let commit = git(&project.work, &["rev-parse", "HEAD"]);
    gives(&project, &["two-texts"], 3);
    let merged = fs::read_to_string(project.work.join(LOG)).unwrap();
    let good = merged.replace("- The box is not on the list.\n", "");
    // The change has no commit.
    project.put(LOG, &good);
    gives(&project, &["two-texts", &commit], 3);
    project.commit("correction");
    gives(&project, &["two-texts", &commit], 0);
    // The commit before the merge has no two texts.
    let before = git(&project.work, &["rev-parse", &format!("{commit}^1")]);
    gives(&project, &["two-texts", &before], 3);
}

#[test]
fn the_error_of_a_bad_commit_names_that_commit() {
    let project = open_merge();
    project.commit("merge");
    let words = ["two-texts", "no-such-commit"];
    let out = common::output(project.script().args(words));
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    let text = shown(&out);
    assert!(text.contains("the commit no-such-commit"), "{text}");
}
