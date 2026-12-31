//! Tests of the step `join_master` for a run and a master that each have a
//! decision with the same number. The git folders are actual ones. Most tests
//! use the version script of this project. No network, and no actual worker.

#![deny(clippy::let_underscore_must_use)]

use crate::conductor::{World, git};
use crate::merge_head::{Flow, HISTORY, HISTORY_FILE, RUN_ENTRY, good, pair, parents};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const LOG: &str = "CHANGELOG.md";
const LOCKED: &str = ".github/a.yml";
const SCRIPT: &str = ".codeumbrella/set-version";
const RUN: &str = "run-3";
const BRANCH: &str = "codeumbrella/run-3";
const TOP: &str = "## [Unreleased]\n\n";

/// A page that the two sides change. The brackets are a part of its name.
const PAGE: &str = "docs/a page [1].md";

/// The lines of that page before the two sides.
const LINES: &str = "- One. (D1)\n- Two. (D1)\n- Three. (D1)\n";

/// The text of the first decision before the two sides.
const FIRST: &str = "The first text.";

/// A page with a size limit, and its limit in bytes.
const RULES_PAGE: &str = "docs/rules/page.md";
const LIMIT: usize = 61440;

/// The version files of the trial project, with version 40.7.1.
const FILES: [&str; 4] = [
    "Cargo.toml",
    "Cargo.lock",
    ".claude-plugin/plugin.json",
    ".codex-plugin/plugin.json",
];
const TOML: &str = "name = \"codeumbrella\"\nversion = \"40.7.1\"\n";
const JSON: &str = "{\n  \"version\": \"40.7.1\"\n}\n";

/// The changelog of master, with a mark of master. The version script has no
/// line of master to move.
const START: &str = "# Changelog

## [Unreleased]

## [40.7.1] - 2026-12-02

### Fixed

- Before. (D2)

## [40.7.0] - 2026-12-01

### Added

- One.

[Unreleased]: https://github.com/blueman82/codeumbrella/compare/v40.7.0...master

[40.7.0]: https://github.com/blueman82/codeumbrella/releases/tag/v40.7.0
";

/// A decision: its number and its name.
type Entry<'a> = (u32, &'a str);

const MASTER: [Entry; 2] = [(2, "Master"), (3, "Also")];
const OWN: [Entry; 1] = [(2, "The run")];

/// The script of this project, and then a change `MORE` in the joined copy.
/// The usual result there gives the decision of the run the number D4.
const CHANGED: &str = r#"set -e
sh 'ROOT/scripts/set-version' "$@"
cd "$1"
[ -z "${2-}" ] && [ -f run.txt ] || exit 0
h=docs/decisions.md
p='docs/a page [1].md'
edit() { sed "$2" "$1" > .git/edit && cat .git/edit > "$1"; }
nul() { tr @ '\000' < "$1" > .git/edit && cat .git/edit > "$1"; }
MORE
git add --all
git commit --quiet --no-verify --allow-empty -m Changed
"#;

/// Changes of the history that `join_master` must refuse, in this sequence:
///
/// - a number that is not the next free number, in all files
/// - one mark of the run that keeps its number
/// - a mark of the run and a mark of master that change their numbers
/// - two decisions of master that change their numbers
/// - a new line, a removed line, and a text after a NUL byte
/// - a different sequence of the decisions of master
/// - a new decision, and a decision of the run that goes away
/// - a different sequence of the lines in the decision of the run
const HISTORY_CHANGES: [&str; 11] = [
    r#"for f in "$h" "$p" run.txt CHANGELOG.md; do edit "$f" s/D4/D9/; done"#,
    r#"edit "$h" 's/the mark D4/the mark D2/'"#,
    r#"edit "$h" 's/mark D2/mark X/; s/mark D4/mark D2/; s/mark X/mark D4/'"#,
    r#"edit "$h" 's/D2. Master/D3. Master/; s/D3. Also/D2. Also/'"#,
    r#"echo "A new line." >> "$h""#,
    r#"edit "$h" '/^- The run/d'"#,
    r#"edit "$h" 's/^The end.$/The end.@more/'; nul "$h""#,
    r#"sed -n '/D2. Master/,/mark D2/p' "$h" > .git/part
edit "$h" '/D2. Master/,/mark D2/d'
cat .git/part >> "$h""#,
    r#"printf '\n## D5. New\n\n- New.\n' >> "$h""#,
    r#"edit "$h" '/^## D4/,$d'"#,
    r#"edit "$h" '/^- The run/d'; echo "- The run." >> "$h""#,
];

/// Changes of the page that `join_master` must refuse, in this sequence:
///
/// - a number that the decision does not have
/// - a new number in a mark of master
/// - a different word, a removed line and a different sequence
/// - a different mode of the file
const PAGE_CHANGES: [&str; 6] = [
    r#"edit "$p" s/D4/D5/"#,
    r#"edit "$p" 's/Master. (D2)/Master. (D4)/'"#,
    r#"edit "$p" s/Run/Ran/"#,
    r#"edit "$p" /One/d"#,
    r#"sort -r "$p" > .git/edit; cat .git/edit > "$p""#,
    r#"chmod +x "$p""#,
];

/// Changes of the other files, each with the file that the error names. Three
/// of them change a text that only looks like the mark `D2`. The last one
/// changes a mark of master.
const OTHER_CHANGES: [(&str, &str); 8] = [
    (": > empty.txt", "empty.txt"),
    ("git rm --quiet run.txt", "run.txt"),
    ("edit run.txt s/D21/D41/", "run.txt"),
    ("edit run.txt s/AD2/AD4/", "run.txt"),
    ("edit run.txt s/D2_b/D4_b/", "run.txt"),
    ("edit .github/a.yml s/D2/D4/", LOCKED),
    ("edit CHANGELOG.md s/D4/D9/", LOG),
    ("edit CHANGELOG.md /Before/s/D2/D4/", LOG),
];

/// The history with these decisions after the first one.
fn history(first: &str, entries: &[Entry]) -> String {
    let mut text = format!("# Decisions\n\n## D1. One\n\n{first}\n\nThe end.\n");
    for (number, name) in entries {
        let new = format!("\n## D{number}. {name}\n\n- {name}.\n\nRule: the mark D{number}\n");
        text.push_str(&new);
    }
    text
}

/// The first text of the history after the change of the run. The texts `AD2`
/// and `D2_b` are not the mark `D2`, so they stay.
fn first_text(number: u32) -> String {
    format!("The first text, see D{number}, not AD2 or D2_b.")
}

/// The changelog with the line of the run. The text `AD2` stays.
fn log(number: u32) -> String {
    let own = format!("{TOP}### Fixed\n\n- Run. (D{number}), not AD2.\n\n");
    START.replacen(TOP, &own, 1)
}

/// The file `run.txt` of the run. Only its first number is a full mark.
fn work(number: u32) -> String {
    format!("The work of D{number}, not D21, AD2 or D2_b.\n")
}

fn put(copy: &Path, name: &str, text: &str) {
    let path = copy.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn origin(world: &World) -> PathBuf {
    world.base.join("origin.git")
}

/// The project gets the version script of this project.
fn usual_script(world: &World) {
    let from = Path::new(ROOT).join("scripts/set-version");
    fs::copy(from, world.project.join(SCRIPT)).unwrap();
}

/// The project gets the same script with one more change.
fn changed_script(world: &World, more: &str) {
    let text = CHANGED.replace("ROOT", ROOT).replace("MORE", more);
    fs::write(world.project.join(SCRIPT), text).unwrap();
}

/// Master and the branch of the run. Each side adds its decisions and a line
/// of the page. The run also changes the text of the first decision. Its
/// other files have the number of its first new decision.
fn two_sides(master: &[Entry], run: &[Entry]) -> World {
    let world = World::new();
    usual_script(&world);
    let start = world.change("master", |copy| {
        let attributes = Path::new(ROOT).join(".gitattributes");
        fs::copy(attributes, copy.join(".gitattributes")).unwrap();
        for name in FILES {
            let text = if name.ends_with("json") { JSON } else { TOML };
            put(copy, name, text);
        }
        put(copy, LOG, START);
        put(copy, HISTORY_FILE, &history(FIRST, &[]));
        put(copy, PAGE, LINES);
        put(copy, LOCKED, "# The rule of D2.\n");
    });
    git(&origin(&world), &["branch", BRANCH, &start]);
    let number = run[0].0;
    world.change(BRANCH, |copy| {
        put(copy, HISTORY_FILE, &history(&first_text(number), run));
        put(copy, PAGE, &format!("- Run. (D{number})\n{LINES}"));
        put(copy, LOG, &log(number));
        put(copy, "run.txt", &work(number));
        let check = format!("// The rule of D{number}.\n");
        put(copy, "tests/a.rs", &check);
    });
    world.change("master", |copy| {
        put(copy, HISTORY_FILE, &history(FIRST, master));
        put(copy, PAGE, &format!("{LINES}- Master. (D2)\n"));
    });
    world
}

/// The text of a file on the run branch of the server.
fn text_in(world: &World, name: &str) -> String {
    git(&origin(world), &["show", &format!("{BRANCH}:{name}")])
}

/// The commit in the file `pushed` of the run folder.
fn pushed(world: &World) -> String {
    let text = fs::read_to_string(world.run(RUN).join("pushed"));
    text.unwrap().trim_end().to_owned()
}

/// Starts `join_master` for the run, after its push.
fn join(world: &World) -> Result<String, String> {
    world.notebook(RUN, &json!({"task": "A usual task."}));
    let run = world.run(RUN);
    let head = world.tip(BRANCH);
    fs::write(run.join("pushed"), format!("{head}\n")).unwrap();
    fs::write(run.join("approved-tests"), "").unwrap();
    world.step("join_master", RUN)
}

/// `join_master` with this change of the script is bad. Its error names the
/// file `name`, and the step pushes nothing.
fn refuses(world: &World, more: &str, name: &str) {
    changed_script(world, more);
    let head = world.tip(BRANCH);
    let error = join(world).expect_err(more);
    let start = "set-version changed files that are not version files: ";
    let files = error.split_once(start).map_or("", |(_, files)| files);
    assert!(files.lines().any(|l| l == name), "{more}: {error}");
    assert_eq!(world.tip(BRANCH), head, "the branch moved: {more}");
    assert_eq!(pushed(world), head, "{more}");
}

/// A good `join_master`. The history then has the decisions `want`, and the
/// first new decision of the run has the number `number`. The output ends
/// with `said`.
fn joins(master: &[Entry], run: &[Entry], want: &[Entry], number: u32, said: &str) {
    let world = two_sides(master, run);
    let head = world.tip(BRANCH);
    let tip = world.tip("master");
    let out = join(&world).unwrap();
    assert!(out.trim_end().ends_with(said), "{out}");
    let new = world.tip(BRANCH);
    assert_eq!(pushed(&world), new);
    let origin = origin(&world);
    let merge = git(&origin, &["rev-parse", &format!("{new}^")]);
    assert_eq!(parents(&origin, &merge), [head, tip]);

    let all = history(&first_text(number), want);
    assert_eq!(text_in(&world, HISTORY_FILE), all.trim_end());
    let page = format!("- Run. (D{number})\n{LINES}- Master. (D2)");
    assert_eq!(text_in(&world, PAGE), page);
    assert_eq!(text_in(&world, LOG), log(number).trim_end());
    assert_eq!(text_in(&world, "run.txt"), work(number).trim_end());
    // The script changes no file below `tests/`.
    let check = format!("// The rule of D{}.", run[0].0);
    assert_eq!(text_in(&world, "tests/a.rs"), check);
}

// ---------------------------------------------------------------------
// A good result
// ---------------------------------------------------------------------

#[test]
fn the_decision_of_the_run_gets_the_next_free_number() {
    let want = [(2, "Master"), (3, "Also"), (4, "The run")];
    let said = "New decision numbers: D2 -> D4.";
    joins(&MASTER, &OWN, &want, 4, said);
}

/// Master does not have the number D4, so that decision keeps it. Its name
/// has a mark of a different decision of the run.
#[test]
fn two_decisions_of_the_run_get_two_numbers() {
    let run = [(2, "Red"), (3, "Blue"), (4, "After D2")];
    let want = [
        (2, "Master"),
        (3, "Also"),
        (4, "After D5"),
        (5, "Red"),
        (6, "Blue"),
    ];
    let said = "New decision numbers: D2 -> D5, D3 -> D6.";
    joins(&MASTER, &run, &want, 5, said);
}

#[test]
fn a_number_that_master_has_two_times_stays_there() {
    let master = [(2, "Master"), (2, "Also")];
    let want = [(2, "Master"), (2, "Also"), (3, "The run")];
    let said = "New decision numbers: D2 -> D3.";
    joins(&master, &OWN, &want, 3, said);
}

/// The version files have a `conflict` here. The run has version 40.8.0, and
/// master has 40.7.2.
#[test]
fn a_different_version_number_and_the_same_decision_number_are_good() {
    let world = two_sides(&MASTER, &OWN);
    for (branch, number) in [(BRANCH, "40.8.0"), ("master", "40.7.2")] {
        world.change(branch, |copy| {
            for name in FILES {
                let text = fs::read_to_string(copy.join(name)).unwrap();
                put(copy, name, &text.replace("40.7.1", number));
            }
        });
    }
    join(&world).unwrap();
    let want = [(2, "Master"), (3, "Also"), (4, "The run")];
    let all = history(&first_text(4), &want);
    assert_eq!(text_in(&world, HISTORY_FILE), all.trim_end());
    // The run has only a `Fixed` line.
    let toml = text_in(&world, "Cargo.toml");
    assert!(toml.contains("version = \"40.7.3\""), "{toml}");
}

/// The new number D10 makes the page one byte larger than D9.
#[test]
fn the_size_limits_examine_the_text_with_the_new_number() {
    for (size, is_good) in [(LIMIT - 1, true), (LIMIT, false)] {
        let world = two_sides(&[(9, "Master")], &[(9, "The run")]);
        let start = "The mark D9.\n";
        let fill = "x".repeat(size - start.len() - 1);
        let text = format!("{start}{fill}\n");
        let head = world.commit(BRANCH, RULES_PAGE, &text);
        let result = join(&world);
        if is_good {
            result.unwrap();
            let page = text_in(&world, RULES_PAGE);
            assert!(page.starts_with("The mark D10.\n"), "not D10");
            // The helper `git` removes the last line end.
            assert_eq!(page.len() + 1, LIMIT);
        } else {
            let error = result.unwrap_err();
            let want = "2 lines, 61441 bytes. Limit: 61440 bytes.";
            let want = format!("{RULES_PAGE}: {want}");
            assert!(error.contains(&want), "{error}");
            assert_eq!(world.tip(BRANCH), head, "the branch moved");
        }
    }
}

// ---------------------------------------------------------------------
// The wall
// ---------------------------------------------------------------------

#[test]
fn join_master_refuses_each_other_change_of_the_history() {
    let world = two_sides(&MASTER, &OWN);
    for more in HISTORY_CHANGES {
        refuses(&world, more, HISTORY_FILE);
    }
}

#[test]
fn join_master_refuses_each_other_change_of_a_page() {
    let world = two_sides(&MASTER, &OWN);
    for more in PAGE_CHANGES {
        refuses(&world, more, PAGE);
    }
}

#[test]
fn join_master_refuses_each_other_change_of_the_other_files() {
    let world = two_sides(&MASTER, &OWN);
    for (more, name) in OTHER_CHANGES {
        refuses(&world, more, name);
    }
}

/// The same script with no other change is good. So the refused changes are
/// the cause of the bad results above.
#[test]
fn join_master_is_good_after_a_refused_change() {
    let world = two_sides(&MASTER, &OWN);
    refuses(&world, HISTORY_CHANGES[0], HISTORY_FILE);
    changed_script(&world, ":");
    join(&world).unwrap();
    let text = text_in(&world, HISTORY_FILE);
    assert!(text.contains("\n## D4. The run\n"), "{text}");
}

/// Master does not have the number D4. So a script cannot change it.
#[test]
fn a_decision_with_a_free_number_keeps_it() {
    let world = two_sides(&MASTER, &[(4, "The run")]);
    let more = HISTORY_CHANGES[0].replace("D9", "D5");
    refuses(&world, &more, HISTORY_FILE);
    usual_script(&world);
    let out = join(&world).unwrap();
    assert!(!out.contains("New decision numbers"), "{out}");
    // Git puts the decision of the run first, and the script changes nothing.
    let want = [(4, "The run"), (2, "Master"), (3, "Also")];
    let all = history(&first_text(4), &want);
    assert_eq!(text_in(&world, HISTORY_FILE), all.trim_end());
}

// ---------------------------------------------------------------------
// The full path after the yes
// ---------------------------------------------------------------------

/// A small script of a project. It changes the number and moves no decision.
const IN_PLACE: &str = r#"set -e
cd "$1"
[ -f built.txt ] || exit 0
sed 's/^## D2\. The run$/## D3. The run/' docs/decisions.md > .git/new
cat .git/new > docs/decisions.md
git diff --quiet || git commit --quiet -a -m Version
"#;

/// The decision of a different run.
const OTHER: &str = "\n## D2. The other run\n\nA text of the other run.\n";

/// The steps after a bad `same_master` to the end of the run.
const PATH: [&str; 9] = [
    "join_master",
    "check_joined",
    "wait_for_joined_checks",
    "merge",
    "wait_for_merge",
    "save_lessons",
    "tidy_lessons",
    "queue_follow_ups",
    "clean_up",
];

/// The reader of the merged code and the GitHub checks stay in the path.
#[test]
fn a_run_with_the_same_decision_number_merges_with_no_second_question() {
    let mut flow = Flow::at_approval();
    let checks = flow.count("check_tests");
    flow.set_version(IN_PLACE);
    flow.new_master(HISTORY_FILE, &format!("{HISTORY}{OTHER}"));
    flow.yes();
    let mut want = vec![pair("same_master", false)];
    want.extend(good(&PATH));
    assert_eq!(flow.after_yes(), want, "{}", flow.run.state.note);
    flow.done_with_lessons();
    assert_eq!(flow.count("check_tests"), checks);
    let new = flow.pushed();
    assert_eq!(flow.merges(), [new.as_str()]);
    // The reader gets the new number from the result before.
    let seen = flow.joined();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].on_server, new);
    let before = &seen[0].before;
    let said = "New decision numbers: D2 -> D3.";
    assert!(before.contains(said), "{before}");
    let name = format!("{new}:{HISTORY_FILE}");
    let text = git(&flow.server, &["show", &name]);
    let own = RUN_ENTRY.replace("D2", "D3");
    let all = format!("{HISTORY}{own}{OTHER}");
    assert_eq!(text, all.trim_end());
}
