//! Tests of the two repairs of `scripts/set-version` after a merge of master:
//! the numbers and the changelog. Actual git, no worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LOG: &str = "CHANGELOG.md";
const HISTORY: &str = "docs/decisions.md";
const PAGE: &str = "docs/rules/page.md";
const CHECK: &str = "tests/a.rs";
const SITE: &str = "https://github.com/blueman82/codeumbrella";
const DAY: &str = "## [0.7.4] - 2026-12-02\n\n";

/// A history. Two entries with the same number have the same last line.
fn history(entries: &[(u32, &str)]) -> String {
    let mut text = "# Decisions\n\n## D1. One\n\nThe first text.\n".to_owned();
    for (number, name) in entries {
        let new = format!("\n## D{number}. {name}\n\n- {name}.\n\nRule: the mark D{number}\n");
        text.push_str(&new);
    }
    text
}

/// A `CHANGELOG.md` with `new` below the heading of `Unreleased`. `last` is
/// the last version in its address, and `links` has the new addresses.
fn changelog(new: &str, last: &str, links: &str) -> String {
    let top = "# Changelog\n\n## [Unreleased]\n\n";
    let first = "## [0.7.0] - 2026-12-01\n\n### Added\n\n- One.\n\n";
    let next = format!("[Unreleased]: {SITE}/compare/{last}...master\n\n");
    let end = format!("[0.7.0]: {SITE}/releases/tag/v0.7.0\n");
    format!("{top}{new}{first}{next}{links}{end}")
}

fn log(new: &str) -> String {
    changelog(new, "v0.7.0", "")
}

fn part(name: &str, line: &str) -> String {
    format!("### {name}\n\n- {line}\n\n")
}

/// Starts a command in `dir` with no git settings of the computer.
fn start(name: &str, args: &[&str], dir: &Path) -> Output {
    let mut command = Command::new(name);
    command.args(args).current_dir(dir).env("CU_DATA", dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// The work copy of a run after the merge of master.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    fn new() -> Self {
        let top = common::temp_folder("after-join");
        let work = top.join("work");
        let project = Self { top, work };
        project.set("0.7.3", &log(""));
        project.git(&["init", "--quiet", "-b", "codeumbrella/run-1"]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.master();
        project
    }

    fn git(&self, args: &[&str]) -> String {
        let out = start("git", args, &self.work);
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).trim().to_owned()
    }

    fn put(&self, name: &str, text: &str) {
        let path = self.work.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Writes `version` into the version files, and the changelog `text`.
    fn set(&self, version: &str, text: &str) {
        let own = format!("name = \"codeumbrella\"\nversion = \"{version}\"\n");
        self.put("Cargo.toml", &own);
        self.put("Cargo.lock", &own);
        let plugin = format!("{{\n  \"version\": \"{version}\"\n}}\n");
        self.put(".claude-plugin/plugin.json", &plugin);
        self.put(".codex-plugin/plugin.json", &plugin);
        self.put(LOG, text);
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    /// Commits the files as the newest commit of `origin/master`. Gives it.
    fn master(&self) -> String {
        self.commit();
        self.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
        self.git(&["rev-parse", "HEAD"])
    }

    fn script(&self) -> Output {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/set-version");
        start("sh", &[script, self.work.to_str().unwrap()], &self.top)
    }

    /// All changes must be in a commit, and a second start must change nothing.
    fn good(&self) -> String {
        let out = self.script();
        assert!(out.status.success(), "{out:?}");
        let after = self.look();
        assert_eq!(after[1], "", "{out:?}");
        assert!(self.script().status.success(), "the second start");
        assert_eq!(self.look(), after, "a second commit");
        format!("{out:?}")
    }

    /// The commit and the open changes of the work copy.
    fn look(&self) -> [String; 2] {
        [["rev-parse", "HEAD"], ["status", "--porcelain"]].map(|ask| self.git(&ask))
    }

    /// The script stops with all `words` in its error, and changes nothing.
    fn stops(&self, words: &[&str]) {
        let before = self.look();
        let out = self.script();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        for word in words {
            assert!(error.contains(word), "no {word}: {error}");
        }
        assert_eq!(self.look(), before, "the work copy changed");
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.work.join(name)).unwrap()
    }
}

/// The run and master each have these entries and a mark on the page. As git
/// does it, the entries of the run come first. Only the run has a test.
fn merged(run: &[(u32, &str)], master: &[(u32, &str)]) -> Project {
    let project = Project::new();
    project.put(HISTORY, &history(master));
    project.put(PAGE, "- Master. (D1, D2)\n");
    project.master();
    project.put(HISTORY, &history(&[run, master].concat()));
    project.put(PAGE, "- Run. (D2)\n- Master. (D1, D2)\n");
    project.put(CHECK, "// The rule of D2.\n");
    project.commit();
    project
}

/// The step `push` refuses a changed test, so the output only names it.
#[test]
fn the_entry_and_the_marks_of_the_run_get_the_next_free_number() {
    let project = merged(&[(2, "The run")], &[(2, "Master"), (3, "Also")]);
    let said = project.good();
    let all = [(2, "Master"), (3, "Also"), (4, "The run")];
    assert_eq!(project.read(HISTORY), history(&all));
    assert_eq!(project.read(PAGE), "- Run. (D4)\n- Master. (D1, D2)\n");
    assert_eq!(project.read(CHECK), "// The rule of D2.\n");
    let message = project.git(&["show", "-s", "--format=%B"]);
    for word in [HISTORY, "D2", "D4", PAGE, CHECK] {
        assert!(said.contains(word), "no {word}: {said}");
        assert!(message.contains(word), "no {word}: {message}");
    }
}

/// D2 and D3 get the two free numbers. D4 is only of the run, and it stays.
#[test]
fn each_entry_of_the_run_gets_its_own_number() {
    let own = [(2, "Red"), (3, "Blue"), (4, "After D2")];
    let project = merged(&own, &[(2, "M"), (3, "N")]);
    project.good();
    let have = project.read(HISTORY);
    let all = |five, six, after| history(&[(2, "M"), (3, "N"), (4, after), (5, five), (6, six)]);
    let good = have == all("Red", "Blue", "After D5") || have == all("Blue", "Red", "After D6");
    assert!(good, "{have}");
}

/// The file keeps its mode and its other bytes. A binary file is no text.
#[test]
fn only_a_full_mark_in_a_text_file_gets_the_new_number() {
    let project = merged(&[(2, "The run")], &[(2, "Master")]);
    let tool = project.work.join("docs/a b");
    fs::write(&tool, b"\xff D2, D21, AD2, D2a and D2_b. D2\r\n").unwrap();
    fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
    project.put("image", "\0 D2\n");
    project.put(LOG, &log(&part("Fixed", "A repair. (D2)")));
    project.commit();
    project.good();
    assert_eq!(project.read(LOG), log(&part("Fixed", "A repair. (D3)")));
    let bytes = fs::read(&tool).unwrap();
    assert_eq!(bytes, b"\xff D3, D21, AD2, D2a and D2_b. D3\r\n");
    let mode = fs::metadata(&tool).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(project.read("image"), "\0 D2\n");
}

#[test]
fn two_entries_of_the_run_with_one_number_stop_the_script() {
    let own = [(2, "The run"), (2, "Also the run")];
    for project in [merged(&own, &[]), merged(&own, &[(2, "Master")])] {
        project.stops(&[HISTORY, "D2"]);
    }
}

/// The first number is so large that a count up to it has no end. An entry of
/// master with such a number also stops the script. The number 9999 is good.
#[test]
fn a_decision_number_above_9999_stops_the_script() {
    for big in ["D99999999999999999999", "D10000"] {
        let project = merged(&[(2, "The run")], &[(2, "Master")]);
        let text = project.read(HISTORY);
        let own = format!("## {big}. The run");
        project.put(HISTORY, &text.replace("## D2. The run", &own));
        project.commit();
        project.stops(&[HISTORY, big]);
        project.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
        project.stops(&[HISTORY, big]);
    }
    let project = merged(&[(9999, "The run")], &[(9999, "Master")]);
    project.stops(&[HISTORY, "D10000"]);
    let project = merged(&[(9998, "The run")], &[(9998, "Master")]);
    project.good();
    let all = [(9998, "Master"), (9999, "The run")];
    assert_eq!(project.read(HISTORY), history(&all));
}

#[test]
fn a_number_that_master_has_two_times_stays() {
    let all = [(2, "Master"), (2, "Also master")];
    let project = merged(&[], &all);
    let said = project.good();
    assert_eq!(project.read(HISTORY), history(&all));
    assert!(!said.contains(HISTORY), "{said}");
}

#[test]
fn a_link_stops_the_script_and_its_target_stays() {
    for name in [HISTORY, "docs"] {
        let project = merged(&[(2, "The run")], &[(2, "Master")]);
        let text = project.read(HISTORY);
        let path = project.work.join(name);
        let far = project.top.join("far");
        fs::rename(&path, &far).unwrap();
        symlink(&far, &path).unwrap();
        project.stops(&[name, "link"]);
        assert_eq!(project.read(HISTORY), text, "{name}");
    }
}

/// The links are in a commit of the run. Their target has a mark.
#[test]
fn a_link_gets_no_read_and_no_write() {
    let project = merged(&[(2, "The run")], &[(2, "Master")]);
    let far = project.top.join("page.md");
    fs::write(&far, "D2\n").unwrap();
    fs::remove_dir_all(project.work.join("docs/rules")).unwrap();
    symlink(&project.top, project.work.join("docs/rules")).unwrap();
    symlink(&far, project.work.join("docs/decisions.md.new")).unwrap();
    project.commit();
    project.good();
    assert_eq!(fs::read_to_string(&far).unwrap(), "D2\n");
    let all = [(2, "Master"), (3, "The run")];
    assert_eq!(project.read(HISTORY), history(&all));
}

/// With a wait at the FIFO, `common::output` stops the test.
#[test]
fn a_fifo_gets_no_read() {
    for name in [HISTORY, PAGE] {
        let project = merged(&[(2, "The run")], &[(2, "Master")]);
        fs::remove_file(project.work.join(name)).unwrap();
        let made = start("mkfifo", &[name], &project.work);
        assert!(made.status.success(), "{made:?}");
        let out = project.script();
        assert_eq!(out.status.success(), name == PAGE, "{name}: {out:?}");
        let last = project.git(&["show", "-s", "--format=%s"]);
        assert_eq!(last == "change", name == HISTORY, "{name}: {last}");
    }
}

#[test]
fn a_file_name_with_a_control_character_stops_the_script() {
    let project = merged(&[(2, "The run")], &[(2, "Master")]);
    project.put("a\nb", "D2\n");
    project.commit();
    project.stops(&[]);
}

/// The title and the hooks make the file `m` if a shell runs them.
#[test]
fn the_script_starts_no_text_of_a_title_and_no_hook() {
    let bad = "$(touch $CU_DATA/m) `touch $CU_DATA/m` '; touch $CU_DATA/m; ' & \\1 %s \\n";
    let project = merged(&[(2, bad)], &[(2, "Master")]);
    let hooks = project.work.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    for name in ["post-commit", "post-index-change"] {
        common::put_tool(&hooks, name, "#!/bin/sh\ntouch \"$CU_DATA/m\"\n");
    }
    let out = project.script();
    assert!(!project.top.join("m").exists(), "{out:?}");
    assert!(!format!("{out:?}").contains("touch"), "{out:?}");
    let all = [(2, "Master"), (3, bad)];
    assert_eq!(project.read(HISTORY), history(&all), "{out:?}");
}

/// Version 0.6.0 has no lower version. A PR by hand gave the last line.
#[test]
fn each_line_of_master_goes_below_its_own_version() {
    let project = Project::new();
    let added = part("Added", "A `&` \\1 $(x) %s \\n.\n  Its second line.");
    project.set("0.6.0", &log(&added));
    project.git(&["tag", "v0.6.0", &project.master()]);
    let fixed = part("Fixed", "A repair.");
    project.set("7.8.1", &log(&format!("{added}{fixed}")));
    let two = project.master();
    let hand = part("Security", "A wall by hand.");
    project.put(LOG, &log(&format!("{added}{fixed}{hand}")));
    project.master();
    project.good();
    let day = |commit: &str| project.git(&["show", "-s", "--format=%cs", commit]);
    let newest = format!("## [7.8.1] - {}\n\n", day(&two));
    let lowest = format!("## [0.6.0] - {}\n\n", day("v0.6.0"));
    let links = format!("[7.8.1]: {SITE}/commit/{two}\n\n");
    let text = changelog(&format!("{hand}{newest}{fixed}"), &two, &links);
    let want = text.replace("- One.\n\n", &format!("- One.\n\n{lowest}{added}"));
    let last = format!("\n[0.6.0]: {SITE}/releases/tag/v0.6.0\n");
    assert_eq!(project.read(LOG), want + &last);
}

/// Master has version 0.7.4. The run has a second copy of its address.
fn joined(master: &str, run: &str, want: &str) {
    let address = format!("[0.7.4]: {SITE}/releases/tag/v0.7.4\n\n");
    let text = |new: &str, count| changelog(new, "v0.7.4", &address.repeat(count));
    let project = Project::new();
    project.set("0.7.4", &text(master, 1));
    project.master();
    project.put(LOG, &text(run, 2));
    project.commit();
    project.good();
    assert_eq!(project.read(LOG), text(want, 1));
}

/// Git gives such a text with exit code 0. Each of the two lines `One.` stays.
#[test]
fn a_new_line_below_a_version_of_master_goes_to_unreleased() {
    let wall = part("Security", "A wall.");
    let master = format!("{DAY}{}", part("Added", "One."));
    let run = master.replace("One.", "One.\n- A new thing.") + &wall;
    let own = part("Added", "A new thing.");
    joined(&master, &run, &format!("{own}{wall}{master}"));
}

/// The run and master each moved a line below the version.
#[test]
fn a_version_with_two_headings_gets_one() {
    let wall = part("Security", "A wall of master.");
    let fixed = part("Fixed", "A repair of master.");
    let moved = part("Fixed", "A moved repair.");
    let run = part("Fixed", "A repair of master.\n- A repair of the run.");
    let own = part("Fixed", "A repair of the run.");
    let all = part("Fixed", "A moved repair.\n- A repair of master.");
    joined(
        &format!("{fixed}{wall}{DAY}{moved}"),
        &format!("{run}{wall}## [0.7.4] - 2026-12-01\n\n{moved}{DAY}{moved}"),
        &format!("{own}{DAY}{all}{wall}"),
    );
}

/// The second text of master has the fault below `Unreleased`.
#[test]
fn a_line_of_the_run_stays_only_where_it_corrects_master() {
    let fault = part("Fixed", "A fault.");
    let good = part("Fixed", "A correct text.\n- A second text.");
    let own = part("Fixed", "A repair.");
    let end = "## [0.7.2] - 2026-12-01\n\n### Fixed\n\n- Two.\n";
    let run = format!("{DAY}{good}{end}- A repair.\n\n");
    let want = format!("{own}{DAY}{good}{end}\n");
    for top in [DAY, ""] {
        joined(&format!("{top}{fault}{end}\n"), &run, &want);
    }
}
