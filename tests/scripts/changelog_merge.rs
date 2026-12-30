//! Tests of a merge of two branches that each add a line to `CHANGELOG.md`.
//! They use the actual git, the file `.gitattributes` of this project and
//! `scripts/set-version`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const RUN: &str = "codeumbrella/run-1";
const MASTER: &str = "refs/remotes/origin/master";
const SITE: &str = "https://github.com/blueman82/codeumbrella";
const TOP: &str = "## [Unreleased]\n\n";

/// The version files, in the sequence of git.
const FILES: [&str; 4] = [
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
    "Cargo.lock",
    "Cargo.toml",
];

/// The start of the line about removed entries that came back.
const AGAIN: &str = "set-version: removed again from CHANGELOG.md: ";

/// The start of the error about two changes of one entry. The commit id of the
/// merge comes after it.
const TWO: &str = "set-version: two different changes of one entry in CHANGELOG.md, merge ";

/// The changes of the run: a text of the changelog, and the new text.
const ABOVE: [&str; 2] = ["- Before.", "- Run.\n- Before."];
const BELOW: [&str; 2] = ["- Kept.\n", "- Kept.\n- Run.\n"];
const ADDED: [&str; 2] = [TOP, "## [Unreleased]\n\n### Added\n\n- Run.\n\n"];
const SECURITY: [&str; 2] = ["- Kept.\n", "- Kept.\n\n### Security\n\n- Run.\n"];
const TOP_FIXED: [&str; 2] = [TOP, "## [Unreleased]\n\n### Fixed\n\n- Run.\n\n"];
const TOP_SECURITY: [&str; 2] = [TOP, "## [Unreleased]\n\n### Security\n\n- Run.\n\n"];

/// The entries of version 40.7.0. No run changes them in most tests.
const FIRST: [&str; 3] = [
    "40.7.0 Added: One.",
    "40.7.0 Fixed: Two.",
    "40.7.0 Fixed: Three.",
];

/// The entries that came with version 40.7.1.
const MOVED: [&str; 2] = ["40.7.1 Fixed: Before.", "40.7.1 Fixed: Kept."];

/// The first `CHANGELOG.md`. `new` is the text below `Unreleased`.
fn first_log(new: &str) -> String {
    let added = "## [40.7.0] - 2026-12-01\n\n### Added\n\n- One.\n\n";
    let fixed = "### Fixed\n\n- Two.\n- Three.\n\n";
    let next = format!("[Unreleased]: {SITE}/compare/v40.7.0...master\n\n");
    let end = format!("[40.7.0]: {SITE}/releases/tag/v40.7.0\n");
    format!("# Changelog\n\n{TOP}{new}{added}{fixed}{next}{end}")
}

/// The numbers of a version. `Unreleased` is above each version.
fn numbers(version: &str) -> Vec<u32> {
    let all = version.split('.');
    all.map(|n| n.parse().unwrap_or(u32::MAX)).collect()
}

/// Starts a command in `dir` with no git settings of the computer.
fn start(name: &str, args: &[&str], dir: &Path) -> Output {
    let mut command = Command::new(name);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

/// The work copy of a run. `MASTER` is the master of GitHub.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// The run and master are at version 40.7.1, with two entries below
    /// `Unreleased`. The file `.gitattributes` is the one of this project.
    fn new() -> Self {
        let own = Path::new(ROOT).join(".gitattributes");
        Self::with(&fs::read_to_string(own).unwrap())
    }

    /// The run and master are at version 40.7.0, with no entry below
    /// `Unreleased`.
    fn empty() -> Self {
        let project = Self::new();
        project.git(&["reset", "--quiet", "--hard", "HEAD~1"]);
        project.git(&["update-ref", MASTER, "HEAD"]);
        project
    }

    fn with(attributes: &str) -> Self {
        let top = common::temp_folder("changelog-merge");
        let work = top.join("work");
        let project = Self { top, work };
        project.put(".gitattributes", attributes);
        project.version("40.7.0");
        project.put(LOG, &first_log(""));
        project.git(&["init", "--quiet", "-b", RUN]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.commit();
        project.version("40.7.1");
        let new = "### Fixed\n\n- Before.\n- Kept.\n\n";
        project.put(LOG, &first_log(new));
        project.commit();
        project.git(&["update-ref", MASTER, "HEAD"]);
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

    fn log(&self) -> String {
        fs::read_to_string(self.work.join(LOG)).unwrap()
    }

    /// Writes `version` into the version files.
    fn version(&self, version: &str) {
        let own = format!("name = \"codeumbrella\"\nversion = \"{version}\"\n");
        let plugin = format!("{{\n  \"version\": \"{version}\"\n}}\n");
        for name in FILES {
            let is_plugin = name.ends_with("json");
            self.put(name, if is_plugin { &plugin } else { &own });
        }
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "--quiet", "-m", "change"]);
    }

    /// Replaces a text of the changelog one time, and commits the change.
    fn edit(&self, [from, to]: [&str; 2]) {
        let text = self.log();
        assert!(text.contains(from), "no {from}: {text}");
        self.put(LOG, &text.replacen(from, to, 1));
        self.commit();
    }

    /// The commit and the open changes of the work copy.
    fn state(&self) -> [String; 2] {
        let look = [["rev-parse", "HEAD"], ["status", "--porcelain"]];
        look.map(|ask| self.git(&ask))
    }

    fn script(&self) -> Output {
        let script = Path::new(ROOT).join("scripts/set-version");
        let words = [script.to_str().unwrap(), self.work.to_str().unwrap()];
        start("sh", &words, &self.top)
    }

    /// Starts the version script. A second start must change nothing.
    fn good(&self) -> String {
        let out = self.script();
        assert!(out.status.success(), "{out:?}");
        let after = self.state();
        assert_eq!(after[1], "", "{out:?}");
        let second = self.script();
        assert!(second.status.success(), "{second:?}");
        assert_eq!(self.state(), after, "{second:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Starts the version script. It must stop and change nothing. Gives its
    /// error.
    fn stops(&self) -> String {
        let before = self.state();
        let out = self.script();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert_eq!(self.state(), before, "{out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    }

    /// A different run adds a line, sets its version and merges as one commit.
    fn other(&self, part: &str, line: &str) {
        self.git(&["checkout", "--quiet", "--detach", MASTER]);
        let new = format!("{TOP}### {part}\n\n- {line}\n\n");
        self.edit([TOP, &new]);
        self.good();
        self.git(&["reset", "--quiet", "--soft", MASTER]);
        self.commit();
        self.to_master();
    }

    /// A PR by hand changes the changelog of master, with no new version.
    fn by_hand(&self, change: [&str; 2]) {
        self.git(&["checkout", "--quiet", "--detach", MASTER]);
        self.edit(change);
        self.to_master();
    }

    fn to_master(&self) {
        self.git(&["update-ref", MASTER, "HEAD"]);
        self.git(&["checkout", "--quiet", RUN]);
    }

    /// Merges master into the run. `style` is `diff3` in the steps of a run.
    fn merge(&self, style: &str) -> Output {
        let style = format!("merge.conflictStyle={style}");
        let args = ["-c", style.as_str(), "merge", "--no-edit", MASTER];
        start("git", &args, &self.work)
    }

    /// The files with a `conflict`.
    fn open_files(&self) -> Vec<String> {
        let names = self.git(&["diff", "--name-only", "--diff-filter=U"]);
        names.lines().map(str::to_owned).collect()
    }

    /// Merges master. Only version files can have a `conflict`. They then get
    /// the text of master.
    fn join(&self, style: &str) {
        let out = self.merge(style);
        if out.status.success() {
            return;
        }
        let open = self.open_files();
        assert!(!open.is_empty(), "{out:?}");
        for name in &open {
            assert!(FILES.contains(&name.as_str()), "{name}: {out:?}");
            self.git(&["checkout", "--theirs", "--", name]);
        }
        self.commit();
    }

    /// The entries, each as `version part: text`. This also checks the
    /// headings, the addresses and the empty lines.
    fn rows(&self) -> Vec<String> {
        let text = self.log();
        let mut versions = vec![];
        let mut parts = vec![];
        let mut rows = vec![];
        let mut addresses = vec![];
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("## [") {
                versions.push(rest.split(']').next().unwrap());
            } else if let Some(name) = line.strip_prefix("### ") {
                parts.push(format!("{} {name}: ", versions.last().unwrap()));
            } else if let Some(entry) = line.strip_prefix("- ") {
                rows.push(format!("{}{entry}", parts.last().unwrap()));
            } else if let Some(address) = line.strip_prefix('[') {
                addresses.push(address.split_once("]: ").unwrap());
            }
        }
        // One heading and one address for each version, the newest first.
        let mut newest_first = versions.clone();
        newest_first.sort_by_key(|version| Reverse(numbers(version)));
        newest_first.dedup();
        assert_eq!(versions, newest_first, "{text}");
        let names: Vec<&str> = addresses.iter().map(|pair| pair.0).collect();
        assert_eq!(names, versions, "{text}");
        let last = addresses[1].1.rsplit('/').next().unwrap();
        let compare = format!("{SITE}/compare/{last}...master");
        assert_eq!(addresses[0].1, compare, "{text}");
        // One heading for each part, and no part with no entry.
        for part in &parts {
            let count = parts.iter().filter(|other| *other == part).count();
            assert_eq!(count, 1, "{part}: {text}");
            let has_entry = rows.iter().any(|row| row.starts_with(part));
            assert!(has_entry, "{part}: {text}");
        }
        let lines: Vec<&str> = text.lines().collect();
        for pair in lines.windows(2) {
            let is_empty = pair[0].is_empty();
            let is_head = pair[1].starts_with(['#', '[']);
            assert!(is_empty || !is_head, "{pair:?}: {text}");
            assert!(!is_empty || !pair[1].is_empty(), "{text}");
        }
        rows.sort_unstable();
        rows
    }

    /// The changelog has these entries, each one time, and no others.
    fn same(&self, want: &[&[&str]]) {
        let mut want = want.concat();
        want.sort_unstable();
        assert_eq!(self.rows(), want, "{}", self.log());
    }
}

/// The run makes `change`, and each of `others` merges before it. The run
/// starts the version script before its merge, or only after it. `diff3` is
/// the style of a run, and `merge` is the style of a goal.
///
/// Gives the last output of the script for each project.
fn joins(change: [&str; 2], others: &[[&str; 2]], want: &[&[&str]]) -> Vec<String> {
    joins_from(Project::new, change, others, want)
}

/// The same as `joins`, with a different first project.
fn joins_from(
    first: fn() -> Project,
    change: [&str; 2],
    others: &[[&str; 2]],
    want: &[&[&str]],
) -> Vec<String> {
    let mut said = vec![];
    for style in ["diff3", "merge"] {
        for early in [false, true] {
            let project = first();
            project.edit(change);
            if early {
                project.good();
            }
            for [part, line] in others {
                project.other(part, line);
            }
            project.join(style);
            said.push(project.good());
            project.same(want);
        }
    }
    said
}

/// The problem before the union merge. In the second project, the run and
/// master each have the new heading of version 40.7.1.
#[test]
fn two_new_lines_give_a_conflict_with_no_union_merge() {
    for early in [false, true] {
        let project = Project::with("docs/decisions.md merge=union\n");
        project.edit(ABOVE);
        if early {
            project.good();
        }
        project.other("Fixed", "Other.");
        let out = project.merge("diff3");
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert_eq!(project.open_files(), [LOG], "{out:?}");
    }
}

/// The run and master have the same new heading for the earlier version.
#[test]
fn two_new_lines_in_the_same_part_merge() {
    let new = ["Unreleased Fixed: Run.", "40.7.2 Fixed: Other."];
    for change in [ABOVE, BELOW] {
        let others = [["Fixed", "Other."]];
        for said in joins(change, &others, &[&FIRST, &MOVED, &new]) {
            assert!(!said.contains(AGAIN), "{said}");
        }
    }
}

/// In the project with no entry below `Unreleased`, the two new parts are at
/// the same position. Git gives a `conflict` there with no union merge.
#[test]
fn a_new_line_in_security_and_one_in_fixed_merge() {
    let new = ["Unreleased Security: Run.", "40.7.1 Fixed: Other."];
    let others = [["Fixed", "Other."]];
    joins_from(Project::empty, TOP_SECURITY, &others, &[&FIRST, &new]);
    let new = ["Unreleased Fixed: Run.", "40.7.1 Security: Other."];
    let others = [["Security", "Other."]];
    joins_from(Project::empty, TOP_FIXED, &others, &[&FIRST, &new]);
    // The two new parts are at different positions.
    let new = ["Unreleased Security: Run.", "40.7.2 Fixed: Other."];
    let others = [["Fixed", "Other."]];
    joins(SECURITY, &others, &[&FIRST, &MOVED, &new]);
    let new = ["Unreleased Fixed: Run.", "40.7.2 Security: Other."];
    let others = [["Security", "Other."]];
    joins(ABOVE, &others, &[&FIRST, &MOVED, &new]);
}

/// Master is one more version ahead, and then two more versions.
#[test]
fn master_with_more_new_versions_merges() {
    let new = [
        "Unreleased Fixed: Run.",
        "40.7.2 Fixed: Other 1.",
        "40.7.3 Security: Other 2.",
        "40.7.4 Fixed: Other 3.",
    ];
    let others = [
        ["Fixed", "Other 1."],
        ["Security", "Other 2."],
        ["Fixed", "Other 3."],
    ];
    for count in [2, 3] {
        let want: [&[&str]; 3] = [&FIRST, &MOVED, &new[..=count]];
        joins(ABOVE, &others[..count], &want);
    }
}

/// The run and master get the same number 40.8.0, so the version files have
/// no `conflict`. Master also has version 40.7.2, and the run does not.
#[test]
fn the_versions_stay_in_sequence_when_the_numbers_are_the_same() {
    let new = [
        "Unreleased Added: Run.",
        "40.7.2 Fixed: Other 1.",
        "40.8.0 Added: Other 2.",
    ];
    let others = [["Fixed", "Other 1."], ["Added", "Other 2."]];
    joins(ADDED, &others, &[&FIRST, &MOVED, &new]);
}

/// The versions get a new sequence here, and `Notes` is not a version.
#[test]
fn a_heading_with_a_different_name_stays_at_its_position() {
    let project = Project::new();
    let notes = "## Notes\n\nA text.\n\n[Unreleased]: ";
    project.edit(["[Unreleased]: ", notes]);
    project.git(&["update-ref", MASTER, "HEAD"]);
    project.edit(ADDED);
    project.good();
    project.other("Fixed", "Other 1.");
    project.other("Added", "Other 2.");
    project.join("diff3");
    project.good();
    let new = [
        "Unreleased Added: Run.",
        "40.7.2 Fixed: Other 1.",
        "40.8.0 Added: Other 2.",
    ];
    project.same(&[&FIRST, &MOVED, &new]);
    let text = project.log();
    let heads = text.lines().filter(|line| line.starts_with("## "));
    let names = heads.map(|line| line.split(" - ").next().unwrap());
    let want = [
        "## [Unreleased]",
        "## [40.8.0]",
        "## [40.7.2]",
        "## [40.7.1]",
        "## [40.7.0]",
        "## Notes",
    ];
    assert_eq!(names.collect::<Vec<_>>(), want, "{text}");
    assert_eq!(text.matches("\n\nA text.\n\n").count(), 1, "{text}");
}

/// The tag came after the script of the run, and before the script of the
/// other run.
#[test]
fn the_address_of_master_stays_for_the_same_version() {
    let project = Project::new();
    project.edit(ABOVE);
    project.good();
    project.git(&["tag", "v40.7.1", MASTER]);
    project.other("Fixed", "Other.");
    project.join("diff3");
    project.good();
    let new = ["Unreleased Fixed: Run.", "40.7.2 Fixed: Other."];
    project.same(&[&FIRST, &MOVED, &new]);
    let address = format!("\n[40.7.1]: {SITE}/releases/tag/v40.7.1\n");
    let text = project.log();
    assert!(text.contains(&address), "{text}");
}

/// The union merge keeps the text of the two sides, so the earlier text comes
/// back. The script removes it again and tells this.
#[test]
fn an_entry_that_the_run_changed_does_not_come_back() {
    let change = ["- Before.", "- Before, corrected."];
    let new = [
        "Unreleased Fixed: Before, corrected.",
        "40.7.1 Fixed: Kept.",
        "40.7.2 Fixed: Other.",
    ];
    for said in joins(change, &[["Fixed", "Other."]], &[&FIRST, &new]) {
        assert!(said.contains(&format!("{AGAIN}1\n")), "{said}");
    }
}

#[test]
fn an_entry_that_the_run_removed_does_not_come_back() {
    let new = ["40.7.1 Fixed: Kept.", "40.7.2 Fixed: Other."];
    let others = [["Fixed", "Other."]];
    for said in joins(["- Before.\n", ""], &others, &[&FIRST, &new]) {
        assert!(said.contains(&format!("{AGAIN}1\n")), "{said}");
    }
}

/// Git merges this with no overlap. The two lines of the run then are below
/// the new heading of version 40.7.1.
#[test]
fn a_new_line_goes_to_unreleased_also_after_a_changed_entry() {
    let change = ["- Kept.\n", "- Kept, corrected.\n- Run.\n"];
    let new = [
        "Unreleased Fixed: Kept, corrected.",
        "Unreleased Fixed: Run.",
        "40.7.1 Fixed: Before.",
        "40.7.2 Fixed: Other.",
    ];
    joins(change, &[["Fixed", "Other."]], &[&FIRST, &new]);
}

/// The two entries are neighbours below an earlier version. Each correction
/// stays there.
#[test]
fn corrections_of_the_run_and_of_master_stay_below_their_version() {
    for early in [false, true] {
        let project = Project::new();
        project.edit(["- Two.", "- Two, corrected."]);
        if early {
            project.good();
        }
        project.by_hand(["- Three.", "- Three, corrected."]);
        project.join("diff3");
        let said = project.good();
        assert!(said.contains(&format!("{AGAIN}2\n")), "{said}");
        let new = [
            "40.7.0 Added: One.",
            "40.7.0 Fixed: Two, corrected.",
            "40.7.0 Fixed: Three, corrected.",
        ];
        project.same(&[&MOVED, &new]);
    }
}

#[test]
fn an_entry_that_master_changed_does_not_come_back() {
    for early in [false, true] {
        let project = Project::new();
        project.edit(ABOVE);
        if early {
            project.good();
        }
        project.by_hand(["- Before.", "- Before, corrected."]);
        project.join("diff3");
        let said = project.good();
        assert!(said.contains(&format!("{AGAIN}1\n")), "{said}");
        let new = [
            "Unreleased Fixed: Run.",
            "Unreleased Fixed: Before, corrected.",
            "40.7.1 Fixed: Kept.",
        ];
        project.same(&[&FIRST, &new]);
    }
}

/// The run corrects an entry. Master corrects it with a different text, or
/// removes it. The script cannot select one side, so it stops. After a commit
/// that corrects the changelog, the script is good.
#[test]
fn two_different_changes_of_one_entry_stop_the_script() {
    let corrected = ["- Before.", "- Before, master."];
    let keep_run = ["- Before, master.\n", ""];
    let removed = ["- Before.\n", ""];
    let new_text = ["- Before, run.", "- Before, decided."];
    let cases = [
        (corrected, keep_run, "Before, run."),
        (removed, new_text, "Before, decided."),
    ];
    for early in [false, true] {
        for (change, repair, text) in cases {
            let project = Project::new();
            project.edit(["- Before.", "- Before, run."]);
            if early {
                project.good();
            }
            project.by_hand(change);
            project.join("diff3");
            let merge = project.git(&["rev-parse", "HEAD"]);
            let error = project.stops();
            let line = format!("{TWO}{merge}");
            assert!(error.lines().any(|have| have == line), "{error}");
            project.edit(repair);
            project.good();
            let row = format!("Unreleased Fixed: {text}");
            let new = [row.as_str(), "40.7.1 Fixed: Kept."];
            project.same(&[&FIRST, &new]);
        }
    }
}

/// The run also adds a line, so the texts of the two sides are different.
#[test]
fn the_same_correction_of_the_two_sides_is_there_one_time() {
    for early in [false, true] {
        let project = Project::new();
        project.edit(["- Before.", "- Run.\n- Before, corrected."]);
        if early {
            project.good();
        }
        project.by_hand(["- Before.", "- Before, corrected."]);
        project.join("diff3");
        project.good();
        let new = [
            "Unreleased Fixed: Run.",
            "Unreleased Fixed: Before, corrected.",
            "40.7.1 Fixed: Kept.",
        ];
        project.same(&[&FIRST, &new]);
    }
}

/// Only the reads of the merge need the changelog of the first parent.
#[test]
fn a_changelog_of_the_merge_that_git_cannot_read_stops_the_script() {
    let project = Project::new();
    project.edit(ABOVE);
    project.other("Fixed", "Other.");
    project.join("diff3");
    let name = format!("HEAD^1:{LOG}");
    let id = project.git(&["rev-parse", &name]);
    let (folder, file) = id.split_at(2);
    let objects = project.work.join(".git/objects");
    fs::remove_file(objects.join(folder).join(file)).unwrap();
    let error = project.stops();
    assert!(error.contains("set-version: git cannot read "), "{error}");
}

/// A worker can write `.git` of the work copy. With this replace ref, a usual
/// read of git shows that the run did not remove the entry.
#[test]
fn a_replace_ref_does_not_hide_a_removed_entry() {
    let project = Project::new();
    let name = format!("HEAD:{LOG}");
    let earlier = project.git(&["rev-parse", &name]);
    project.edit(["- Before.\n", ""]);
    let own = project.git(&["rev-parse", &name]);
    project.other("Fixed", "Other.");
    project.join("diff3");
    project.git(&["replace", &own, &earlier]);
    let said = project.good();
    assert!(said.contains(&format!("{AGAIN}1\n")), "{said}");
    let new = ["40.7.1 Fixed: Kept.", "40.7.2 Fixed: Other."];
    project.same(&[&FIRST, &new]);
}

/// The merge base and master have no changelog, and the run adds one.
#[test]
fn a_commit_with_no_changelog_counts_as_an_empty_file() {
    let project = Project::new();
    fs::remove_file(project.work.join(LOG)).unwrap();
    project.commit();
    project.git(&["update-ref", MASTER, "HEAD"]);
    project.put(LOG, &first_log("### Fixed\n\n- Run.\n\n"));
    project.commit();
    project.git(&["checkout", "--quiet", "--detach", MASTER]);
    project.put("other.txt", "work\n");
    project.commit();
    project.to_master();
    project.join("diff3");
    let said = project.good();
    assert!(!said.contains(AGAIN), "{said}");
    project.same(&[&FIRST, &["Unreleased Fixed: Run."]]);
}

/// The entry comes back in the first merge. The script starts only after the
/// second one. The commit message has the same line as the output.
#[test]
fn a_removed_entry_does_not_come_back_through_two_merges() {
    let project = Project::new();
    project.edit(["- Before.\n", ""]);
    for line in ["Other 1.", "Other 2."] {
        project.other("Fixed", line);
        project.join("diff3");
    }
    let said = project.good();
    let message = project.git(&["show", "-s", "--format=%B"]);
    let line = format!("{AGAIN}1");
    for text in [said, message] {
        assert!(text.lines().any(|have| have == line), "{text}");
    }
    let new = [
        "40.7.1 Fixed: Kept.",
        "40.7.2 Fixed: Other 1.",
        "40.7.3 Fixed: Other 2.",
    ];
    project.same(&[&FIRST, &new]);
}

/// The merge did not bring the entry back. The run did it after the merge.
#[test]
fn an_entry_that_the_run_puts_back_after_the_merge_stays() {
    let project = Project::new();
    project.edit(["- Kept.\n", ""]);
    project.other("Fixed", "Other.");
    project.join("diff3");
    project.edit(["- Before.\n", "- Before.\n- Kept.\n"]);
    let said = project.good();
    assert!(!said.contains(AGAIN), "{said}");
    project.same(&[&FIRST, &MOVED, &["40.7.2 Fixed: Other."]]);
}

/// The run has 40.8.0 and master has 40.7.2. The two new parts are at the
/// same position.
#[test]
fn different_numbers_give_a_conflict_only_in_the_version_files() {
    let project = Project::new();
    project.edit(ADDED);
    project.good();
    project.other("Security", "Other.");
    let out = project.merge("diff3");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(project.open_files(), FILES, "{out:?}");
}
