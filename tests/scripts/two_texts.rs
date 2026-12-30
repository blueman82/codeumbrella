//! Tests of `scripts/set-version` for two texts of one entry of
//! `CHANGELOG.md`. They use the actual git and the file `.gitattributes` of
//! this project. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const RUN: &str = "codeumbrella/run-1";
const MASTER: &str = "refs/remotes/origin/master";
const TOP: &str = "## [Unreleased]\n\n";

/// The word that starts only the look for two texts.
const LOOK: &str = "two-texts";

/// The first line of the error, without the commit of the merge.
const ERROR: &str = "set-version: two different changes of one entry in CHANGELOG.md, merge ";

/// The text of a worker for the two texts.
const DECIDED: &str = "One text with the facts of the two sides.";

/// The text of a worker for a second entry with two texts.
const OTHER: &str = "A different text for the second entry.";

/// The version files.
const FILES: [&str; 4] = [
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
    "Cargo.lock",
    "Cargo.toml",
];

/// Two merges of this project: the text of the base, of the run and of
/// master.
const EXAMPLES: [[&str; 3]; 2] = [
    [
        "A wrong test command of the builder, such as a wrong target name, no longer sends a good repair to a new plan.",
        "An incorrect test command of the builder does not send a good repair to a new plan. An example is an incorrect target name.",
        "A bad test command of the builder does not send a good repair to a new plan. An example is an incorrect target name.",
    ],
    [
        "A list and the box for the cause of a no are not on top of each other on the phone.",
        "On the phone, the box for the cause of a no is not on top of a list.",
        "On the phone, a list and the box for the cause of a no do not overlap.",
    ],
];

/// The changelog with this entry between two others. Version 40.7.1 has one
/// more entry, below `Unreleased`.
fn first_log(entry: &str) -> String {
    let site = "https://github.com/blueman82/codeumbrella";
    let new = format!("{TOP}### Fixed\n\n- Kept.\n\n");
    let old = "## [40.7.0] - 2026-12-01\n\n### Fixed\n\n";
    let entries = format!("- First entry.\n- {entry}\n- Last entry.\n\n");
    let next = format!("[Unreleased]: {site}/compare/v40.7.0...master\n\n");
    let end = format!("[40.7.0]: {site}/releases/tag/v40.7.0\n");
    format!("# Changelog\n\n{new}{old}{entries}{next}{end}")
}

/// The line of an entry.
fn line(entry: &str) -> String {
    format!("- {entry}\n")
}

/// Starts a command in `dir` with no git settings of the computer.
fn start(name: &str, args: &[&str], dir: &Path) -> Output {
    let mut command = Command::new(name);
    command.args(args).current_dir(dir);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    common::output(&mut command)
}

fn error_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The work copy of a run. `MASTER` is the master of GitHub.
struct Project {
    top: common::TempDir,
    work: PathBuf,
}

impl Project {
    /// The run and master are at the same commit, with version 40.7.1.
    fn new(entry: &str) -> Self {
        let top = common::temp_folder("two-texts");
        let work = top.join("work");
        let project = Self { top, work };
        let own = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";
        let plugin = "{\n  \"version\": \"40.7.1\"\n}\n";
        for name in FILES {
            let is_plugin = name.ends_with("json");
            project.put(name, if is_plugin { plugin } else { own });
        }
        let rules = Path::new(ROOT).join(".gitattributes");
        project.put(".gitattributes", &fs::read_to_string(rules).unwrap());
        project.put(LOG, &first_log(entry));
        project.git(&["init", "--quiet", "-b", RUN]);
        project.git(&["config", "user.name", "t"]);
        project.git(&["config", "user.email", "t@t"]);
        project.commit();
        project.git(&["update-ref", MASTER, "HEAD"]);
        project
    }

    /// The run and master give the entry two texts, and the run merges master.
    fn two_sides([base, one, two]: [&str; 3]) -> Self {
        let project = Self::new(base);
        project.edit([base, one]);
        project.on_master(&[[base, two]]);
        project.merge();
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

    /// Master gets these changes of the changelog, with no new version.
    fn on_master(&self, changes: &[[&str; 2]]) {
        self.git(&["checkout", "--quiet", "--detach", MASTER]);
        for change in changes {
            self.edit(*change);
        }
        self.to_master();
    }

    fn to_master(&self) {
        self.git(&["update-ref", MASTER, "HEAD"]);
        self.git(&["checkout", "--quiet", RUN]);
    }

    /// Merges master as a run does. A version file with a `conflict` gets the
    /// text of master.
    fn merge(&self) {
        let style = "merge.conflictStyle=diff3";
        let args = ["-c", style, "merge", "--no-edit", MASTER];
        let out = start("git", &args, &self.work);
        if out.status.success() {
            return;
        }
        let open = self.git(&["diff", "--name-only", "--diff-filter=U"]);
        assert!(!open.is_empty(), "{out:?}");
        for name in open.lines() {
            assert!(FILES.contains(&name), "{name}: {out:?}");
            self.git(&["checkout", "--theirs", "--", name]);
        }
        self.commit();
    }

    /// The commit and the open changes of the work copy.
    fn state(&self) -> [String; 2] {
        let look = [["rev-parse", "HEAD"], ["status", "--porcelain"]];
        look.map(|ask| self.git(&ask))
    }

    fn script(&self, more: &[&str]) -> Output {
        let script = Path::new(ROOT).join("scripts/set-version");
        let mut words = vec![script.to_str().unwrap(), self.work.to_str().unwrap()];
        words.extend_from_slice(more);
        start("sh", &words, &self.top)
    }

    /// Starts the script with these words. It must give this exit code and
    /// change nothing. Gives its error.
    fn gives(&self, code: i32, more: &[&str]) -> String {
        let before = self.state();
        let out = self.script(more);
        assert_eq!(out.status.code(), Some(code), "{more:?}: {out:?}");
        assert_eq!(self.state(), before, "{more:?}: {out:?}");
        error_of(&out)
    }

    /// Starts the script as the step `set_version` does. Gives its output.
    fn good(&self) -> String {
        let out = self.script(&[]);
        assert!(out.status.success(), "{out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Writes this changelog and commits it, as a builder does.
    fn corrects(&self, text: &str) {
        self.put(LOG, text);
        self.commit();
    }

    /// The changelog has this entry this number of times.
    fn has(&self, entry: &str, count: usize) {
        let text = self.log();
        let found = text.matches(&line(entry)).count();
        assert_eq!(found, count, "{entry}: {text}");
    }
}

/// One text at the position of the text of master.
fn one_text(merged: &str, [_, one, two]: [&str; 3]) -> String {
    let text = merged.replace(&line(one), "");
    text.replace(&line(two), &line(DECIDED))
}

// ---------------------------------------------------------------------
// The look
// ---------------------------------------------------------------------

#[test]
fn the_error_has_the_entry_and_the_two_texts() {
    for example in EXAMPLES {
        let project = Project::two_sides(example);
        let merge = project.git(&["rev-parse", "HEAD"]);
        let usual = project.gives(1, &[]);
        let look = project.gives(3, &[LOOK]);
        for error in [usual, look] {
            assert!(error.contains(&format!("{ERROR}{merge}")), "{error}");
            for text in example {
                assert!(error.contains(text), "no {text}: {error}");
            }
            for other in ["First entry.", "Last entry.", "Kept."] {
                assert!(!error.contains(other), "{other}: {error}");
            }
        }
    }
}

/// The run has 40.8.0 and master has 40.7.2, each with a different entry.
#[test]
fn two_sides_with_different_versions_also_show_only_the_two_texts() {
    let example = EXAMPLES[1];
    let [base, one, two] = example;
    let project = Project::new(base);
    project.edit([base, one]);
    let added = format!("{TOP}### Added\n\n- Run entry.\n\n");
    project.edit([TOP, &added]);
    project.good();
    project.git(&["checkout", "--quiet", "--detach", MASTER]);
    project.edit([base, two]);
    project.edit(["- Kept.\n", "- Kept.\n- Other entry.\n"]);
    project.good();
    project.to_master();
    project.merge();
    let error = project.gives(3, &[LOOK]);
    for text in example {
        assert!(error.contains(text), "no {text}: {error}");
    }
    for other in ["Run entry.", "Other entry."] {
        assert!(!error.contains(other), "{other}: {error}");
    }
    let commit = project.git(&["rev-parse", "HEAD"]);
    project.corrects(&one_text(&project.log(), example));
    project.gives(0, &[LOOK, &commit]);
    project.good();
    for entry in [DECIDED, "Run entry.", "Other entry.", "Kept."] {
        project.has(entry, 1);
    }
}

/// The version script has work here, but the look does not do it.
#[test]
fn the_look_with_no_two_texts_is_good_and_changes_nothing() {
    let project = Project::new("Middle entry.");
    project.gives(0, &[LOOK]);
    project.edit(["- Kept.\n", "- Run entry.\n- Kept.\n"]);
    project.on_master(&[["- First entry.\n", "- First entry, corrected.\n"]]);
    project.merge();
    project.gives(0, &[LOOK]);
}

/// Master removed the entry that the run corrected. Only a person can know
/// if the entry stays.
#[test]
fn an_entry_that_one_side_removed_is_not_for_a_worker() {
    let [base, one, _] = EXAMPLES[1];
    let project = Project::new(base);
    project.edit([base, one]);
    let more = ["- Kept.\n", "- Kept.\n- Other entry.\n"];
    project.on_master(&[[&line(base), ""], more]);
    project.merge();
    project.gives(0, &[LOOK]);
    let error = project.gives(1, &[]);
    assert!(error.contains(ERROR), "{error}");
}

#[test]
fn a_different_error_of_the_look_has_the_exit_code_1() {
    let project = Project::two_sides(EXAMPLES[0]);
    fs::remove_file(project.work.join(LOG)).unwrap();
    symlink("Cargo.toml", project.work.join(LOG)).unwrap();
    let error = project.gives(1, &[LOOK]);
    assert!(error.contains("CHANGELOG.md is a link"), "{error}");
}

#[test]
fn the_error_of_a_bad_commit_names_that_commit() {
    let project = Project::two_sides(EXAMPLES[0]);
    let error = project.gives(1, &[LOOK, "no-such-commit"]);
    assert!(error.contains("the commit no-such-commit"), "{error}");
}

// ---------------------------------------------------------------------
// The correction
// ---------------------------------------------------------------------

#[test]
fn after_the_correction_the_version_script_is_good() {
    for example in EXAMPLES {
        let project = Project::two_sides(example);
        let commit = project.git(&["rev-parse", "HEAD"]);
        project.corrects(&one_text(&project.log(), example));
        project.gives(0, &[LOOK, &commit]);
        project.good();
        for entry in [DECIDED, "First entry.", "Last entry.", "Kept."] {
            project.has(entry, 1);
        }
        for text in example {
            project.has(text, 0);
        }
        // The new text stays below the version of the entry.
        let text = project.log();
        let (_, old) = text.split_once("## [40.7.0]").unwrap();
        assert!(old.contains(DECIDED), "{text}");
    }
}

#[test]
fn a_correction_can_keep_one_of_the_two_texts() {
    let example = EXAMPLES[0];
    for gone in [example[1], example[2]] {
        let project = Project::two_sides(example);
        let commit = project.git(&["rev-parse", "HEAD"]);
        project.corrects(&project.log().replace(&line(gone), ""));
        project.gives(0, &[LOOK, &commit]);
    }
}

/// The script compares each bad correction with the commit before all
/// corrections.
#[test]
fn a_correction_that_changes_a_different_entry_is_bad() {
    let example = EXAMPLES[0];
    let [_, one, two] = example;
    let project = Project::two_sides(example);
    let commit = project.git(&["rev-parse", "HEAD"]);
    let merged = project.log();
    let good = one_text(&merged, example);
    let more = ["- Kept.\n", "- Kept.\n- New entry.\n"];
    let bad = [
        merged.replace(&line(one), "").replace(&line(two), ""),
        merged.replace(more[0], more[1]),
        merged.replace("- First entry.\n", ""),
        good.replace("- First entry.\n", ""),
        good.replace("Last entry.", "Last entry, changed."),
        good.replace(more[0], more[1]),
    ];
    for text in &bad {
        project.corrects(text);
        let error = project.gives(3, &[LOOK, &commit]);
        for side in [one, two] {
            assert!(error.contains(side), "no {side}: {error}\n{text}");
        }
    }
    project.corrects(&good);
    project.gives(0, &[LOOK, &commit]);
}

// ---------------------------------------------------------------------
// Several entries with two texts
// ---------------------------------------------------------------------

/// Each example is one entry. The run and master give each entry two texts in
/// one merge.
fn several(examples: &[[&str; 3]]) -> Project {
    let bases: Vec<&str> = examples.iter().map(|example| example[0]).collect();
    let project = Project::new(&bases.join("\n- "));
    let mut changes = Vec::new();
    for [base, one, two] in examples {
        project.edit([*base, *one]);
        changes.push([*base, *two]);
    }
    project.on_master(&changes);
    project.merge();
    project
}

/// The error has each entry and its two texts.
fn shows_all(error: &str, examples: &[[&str; 3]]) {
    for text in examples.iter().flatten() {
        assert!(error.contains(*text), "no {text}: {error}");
    }
}

/// A correction of only one entry is bad. One text for the two entries is
/// also bad.
#[test]
fn each_entry_with_two_texts_needs_its_correction() {
    let project = several(&EXAMPLES);
    let commit = project.git(&["rev-parse", "HEAD"]);
    let merged = project.log();
    for error in [project.gives(1, &[]), project.gives(3, &[LOOK])] {
        shows_all(&error, &EXAMPLES);
    }
    let [_, one, two] = EXAMPLES[1];
    let first = one_text(&merged, EXAMPLES[0]);
    let second = one_text(&merged, EXAMPLES[1]);
    let rest = first.replace(&line(one), "");
    let bad = [first, second, rest.replace(&line(two), "")];
    for text in &bad {
        project.corrects(text);
        let error = project.gives(3, &[LOOK, &commit]);
        shows_all(&error, &EXAMPLES);
    }
    project.corrects(&rest.replace(&line(two), &line(OTHER)));
    project.gives(0, &[LOOK, &commit]);
    project.good();
    for entry in [DECIDED, OTHER, "First entry.", "Last entry."] {
        project.has(entry, 1);
    }
    for text in EXAMPLES.iter().flatten() {
        project.has(text, 0);
    }
}

/// The first new entry of each side has many words of the two earlier
/// entries. It is the text of only one of them.
#[test]
fn a_new_entry_is_the_text_of_only_one_earlier_entry() {
    let similar = [
        [
            "The page shows a red button and a list.",
            "The page shows a red button, a list and a box.",
            "The page shows a red button and a long list.",
        ],
        [
            "The page shows a blue button and a list.",
            "The page has one blue button.",
            "One page has the blue button.",
        ],
    ];
    let error = several(&similar).gives(3, &[LOOK]);
    shows_all(&error, &similar);
}

/// The two sides give the first entry the same text. Only the second entry
/// has two texts.
#[test]
fn the_same_text_on_the_two_sides_is_not_an_error() {
    let [[base, same, _], second] = EXAMPLES;
    let project = several(&[[base, same, same], second]);
    let error = project.gives(3, &[LOOK]);
    shows_all(&error, &[second]);
    for text in [base, same] {
        assert!(!error.contains(text), "{text}: {error}");
    }
    let commit = project.git(&["rev-parse", "HEAD"]);
    project.corrects(&one_text(&project.log(), second));
    project.gives(0, &[LOOK, &commit]);
    project.good();
    for entry in [DECIDED, same] {
        project.has(entry, 1);
    }
}

/// Master removed the second entry, and the run corrected it. After a commit
/// of a worker, a usual start does not show that entry to the person.
#[test]
fn a_merge_with_an_entry_for_the_person_is_not_for_a_worker() {
    let [[base, one, two], [old, new, _]] = EXAMPLES;
    let project = Project::new(&format!("{base}\n- {old}"));
    project.edit([base, one]);
    project.edit([old, new]);
    project.on_master(&[[base, two], [&line(old), ""]]);
    project.merge();
    project.gives(0, &[LOOK]);
    let error = project.gives(1, &[]);
    assert!(error.contains(ERROR), "{error}");
}

/// The first merge brings two texts of one entry. The second merge brings two
/// texts of a different entry.
#[test]
fn the_look_shows_the_two_texts_of_each_merge() {
    let [[base, one, two], [old, run, master]] = EXAMPLES;
    let project = Project::new(&format!("{base}\n- Between.\n- {old}"));
    project.edit([base, one]);
    project.edit([old, run]);
    project.on_master(&[[base, two]]);
    project.merge();
    project.on_master(&[[old, master]]);
    project.merge();
    shows_all(&project.gives(3, &[LOOK]), &EXAMPLES);
    let commit = project.git(&["rev-parse", "HEAD"]);
    let first = one_text(&project.log(), EXAMPLES[0]);
    project.corrects(&first);
    shows_all(&project.gives(3, &[LOOK, &commit]), &EXAMPLES);
    let rest = first.replace(&line(run), "");
    project.corrects(&rest.replace(&line(master), &line(OTHER)));
    project.gives(0, &[LOOK, &commit]);
    project.good();
}

// ---------------------------------------------------------------------
// The count of the merges
// ---------------------------------------------------------------------

/// The changelog has no address lines, so its last entry ends at the end of
/// the file. The first merge has no last entry, and the second one has it.
#[test]
fn the_last_entry_of_a_merge_counts_only_for_that_merge() {
    let project = Project::new("Middle entry.");
    let text = project.log();
    let (text, _) = text.split_once("[Unreleased]: ").unwrap();
    project.corrects(text);
    project.git(&["update-ref", MASTER, "HEAD"]);
    project.edit(["- Last entry.\n", ""]);
    project.on_master(&[["- Kept.\n", "- Other 1.\n- Kept.\n"]]);
    project.merge();
    project.has("Last entry.", 0);
    let back = "- Middle entry.\n- Last entry.\n";
    project.edit(["- Middle entry.\n", back]);
    project.on_master(&[["- Kept.\n", "- Other 2.\n- Kept.\n"]]);
    project.merge();
    let said = project.good();
    assert!(!said.contains("removed again"), "{said}");
    for entry in ["Last entry.", "Middle entry.", "Other 1.", "Other 2."] {
        project.has(entry, 1);
    }
}
