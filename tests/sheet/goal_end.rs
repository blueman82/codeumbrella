//! Tests of what a goal tells at its last question and in its PR. They also
//! look at the commit that its last steps use. They run the commands of the
//! default sheet in a trial project with a simulated `gh`. No worker, no
//! network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::conductor::{GOAL, LINK, TASK, TRIAL, World, git, tells_the_next_step};

use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};

/// The names of the two tasks. The first one has the run `TASK`.
const A: &str = "run-1-01-a.txt";
const B: &str = "run-1-02-b.txt";

/// The run of the second task.
const OTHER: &str = "run-3";

/// The approved tests of the first task.
const TESTS: [&str; 4] = [
    "tests/a.rs",
    "tests/gone.rs",
    "tests/keep.rs",
    "tests/two words.rs",
];

/// The text of the goal, with two examples and a test command.
const TEXT: &str = "Make it.\nE1. It starts.\nE2. It ends.\nTest command: true";

/// A command that leaves a mark when it starts.
const MARK: &str = r#"#!/bin/sh
echo start >> "$CU_DATA/mark.txt"
"#;

fn write(copy: &Path, name: &str, text: &str) {
    let path = copy.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes the files of a task run `id` that is `Done`. Its merge commit is
/// `commit`. The list of its approved tests has the files `tests` of it.
fn complete(world: &World, id: &str, name: &str, commit: &str, tests: &[&str]) {
    let state = json!({"task": "A part.", "goal": GOAL, "status": "Done"});
    world.notebook(id, &state);
    let run = world.run(id);
    write(&run, "task.txt", "A part.\n");
    let start = json!({"event": "started", "queue_file": name});
    write(&run, "events.jsonl", &format!("{start}\n"));
    write(&run, "papers/spec/spec.md", "# A part\n\n1. Do it.\n");
    log(world, id, &[("check_use", "E1: agrees: good")]);
    merged(world, id, commit);
    let origin = world.base.join("origin.git");
    let mut list = String::new();
    for test in tests {
        let object = git(&origin, &["rev-parse", &format!("{commit}:{test}")]);
        list = format!("{list}100644 {object}\t{test}\n");
        let text = git(&origin, &["cat-file", "blob", &object]);
        write(
            &run,
            &format!("approved-text/{object}"),
            &format!("{text}\n"),
        );
    }
    write(&run, "approved-tests", &list);
}

/// Writes the record of the merge of a task run.
fn merged(world: &World, id: &str, commit: &str) {
    let head = "1".repeat(40);
    let text = format!("PR: {LINK}\nCommit: {head}\nBranch: {TRIAL}\nMerge commit: {commit}\n");
    write(&world.run(id), "merged", &text);
}

/// Writes the log of a task run. Each line has a step and its summary.
fn log(world: &World, id: &str, lines: &[(&str, &str)]) {
    let mut text = String::new();
    for (step, summary) in lines {
        let line = json!({"step": step, "ok": true, "summary": summary});
        text = format!("{text}{line}\n");
    }
    write(&world.run(id), "log.jsonl", &text);
}

fn spec(world: &World, id: &str, text: &str) {
    write(&world.run(id), "papers/spec/spec.md", text);
}

/// The notebook of the goal, with the text `task` and the result `said` of its
/// examples.
fn goal_state(task: &str, said: &str) -> Value {
    let checks = format!("Checks: 1 good, 0 bad\nCommit: 1\n{LINK}");
    let results = json!({
        "test_goal": {"ok": true, "summary": "All tests are good."},
        "try_goal": {"ok": true, "summary": said},
        "check_goal_pr": {"ok": true, "summary": checks},
    });
    json!({"task": task, "goal_tasks": {A: 1, B: 1}, "results": results})
}

const SAID: &str = "E1: agrees: it started\nE2: differs: no end";

/// A goal with two complete tasks. The first one adds four tests. The second
/// one does the change `change`.
fn goal_with(change: impl Fn(&Path)) -> World {
    let world = World::new();
    world.step("open_trial", GOAL).unwrap();
    let first = world.change(TRIAL, |copy| {
        for name in TESTS {
            write(copy, name, "one\ntwo\n");
        }
    });
    let second = world.change(TRIAL, |copy| {
        write(copy, "tests/b.rs", "b\n");
        change(copy);
    });
    complete(&world, TASK, A, &first, &TESTS);
    complete(&world, OTHER, B, &second, &["tests/b.rs"]);
    world.notebook(GOAL, &goal_state(TEXT, SAID));
    world
}

/// The count of the setups that made [`SETUP`].
static FULL_SETUPS: AtomicU32 = AtomicU32::new(0);

/// The folder of a goal whose second task changes no test of the first one.
/// Each test gets a copy of it.
static SETUP: LazyLock<common::Kept> = LazyLock::new(|| {
    FULL_SETUPS.fetch_add(1, Ordering::SeqCst);
    common::Kept::read(&goal_with(|_| ()).base)
});

/// Makes a copy of the shared setup.
pub(crate) fn goal() -> World {
    World::copy_of(&SETUP)
}

/// How many times this `process` made the shared setup.
pub(crate) fn full_setups() -> u32 {
    FULL_SETUPS.load(Ordering::SeqCst)
}

/// Does the steps up to the PR.
fn open_pr(world: &World) {
    for name in ["copy_trial", "open_goal_pr"] {
        world.step(name, GOAL).unwrap();
    }
}

/// Does the steps up to the last question. Gives its text.
fn question(world: &World) -> String {
    open_pr(world);
    world.step("show_goal", GOAL).unwrap()
}

/// The PR text of the goal.
fn body(world: &World) -> String {
    let path = world.run(GOAL).join("papers/pr/body.md");
    fs::read_to_string(path).unwrap()
}

/// The one line of `text` that has `word`.
fn line_with<'a>(text: &'a str, word: &str) -> &'a str {
    let mut found = text.lines().filter(|l| l.contains(word));
    let line = found.next();
    let line = line.unwrap_or_else(|| panic!("no {word}: {text}"));
    assert_eq!(found.next(), None, "two lines have {word}: {text}");
    line
}

/// The second line of the last question has the three counts.
fn counts(shown: &str, steps: u32, not_run: u32, changed: u32) {
    let line = format!("Manual steps: {steps}. Not run: {not_run}. Changed tests: {changed}.");
    assert_eq!(shown.lines().nth(1), Some(line.as_str()), "{shown}");
}

// ---------------------------------------------------------------------
// The manual steps and the lines `Not run:`
// ---------------------------------------------------------------------

/// Example E1 of the spec.
#[test]
fn the_question_and_the_pr_show_each_manual_step_with_its_task() {
    let world = goal();
    let text = "# A part\n\n## For the person\n\n- The person: set the key.\n\
                - The chat: install it.\n\n## Examples for a user\n\n- E1. It starts.\n";
    spec(&world, TASK, text);
    let text = "# A part\n\n## For the person\n\n- The person: look at the page.\n";
    spec(&world, OTHER, text);
    let shown = question(&world);
    counts(&shown, 3, 0, 0);
    for text in [shown, body(&world)] {
        let steps = [
            (A, "The person: set the key."),
            (A, "The chat: install it."),
            (B, "The person: look at the page."),
        ];
        for (task, step) in steps {
            let line = line_with(&text, step);
            assert!(line.contains(task), "no {task}: {line}");
        }
        assert!(!text.contains("- E1. It starts."), "{text}");
    }
}

#[test]
fn a_goal_with_no_manual_step_tells_it() {
    let world = goal();
    let shown = question(&world);
    counts(&shown, 0, 0, 0);
    for text in [shown, body(&world)] {
        for word in ["No task has a manual step.", "No line `Not run:`."] {
            assert!(text.contains(word), "no {word}: {text}");
        }
    }
}

/// A spec that is not there, or a link, can hide a manual step.
#[test]
fn a_task_with_no_readable_spec_is_named() {
    for is_link in [false, true] {
        let world = goal();
        let path = world.run(OTHER).join("papers/spec/spec.md");
        fs::remove_file(&path).unwrap();
        if is_link {
            let other = world.base.join("secret.md");
            fs::write(&other, "## For the person\n\n- a secret\n").unwrap();
            symlink(other, path).unwrap();
        }
        let shown = question(&world);
        let line = "Manual steps: not known for 1 of 2 tasks. Not run: 0. Changed tests: 0.";
        assert_eq!(shown.lines().nth(1), Some(line), "{shown}");
        for text in [shown, body(&world)] {
            let line = line_with(&text, "manual steps are not known");
            assert!(line.contains(B), "{line}");
            assert!(!text.contains("a secret"), "{text}");
        }
    }
}

const NO_STEPS: &str = "No task has a manual step.";

/// Each of these headings starts the manual steps of a spec.
const HEADINGS: &[&str] = &[
    "## For the person",
    "##  For the person",
    "##\tFor the person",
    "## \t For the person, after the merge",
    "###   For the person",
    "###\tFor the person (manual)",
    "## For the person, after the merge",
    "## For the person ##",
    "## For the person (manual)",
    "### For the person",
    "### For the person, after the merge",
    " ## For the person",
    "  ## For the person",
    "   ## For the person",
    "   ### For the person (manual) ###",
];

/// Puts one step below `heading` into the spec of the first task.
fn one_step(world: &World, heading: &str) {
    let text = format!("# A part\n\n{heading}\n\n- The person: set the key.\n");
    spec(world, TASK, &text);
}

/// Does the last step again. The second line of its text is `line`.
fn counts_are(world: &World, line: &str) {
    let shown = world.step("show_goal", GOAL).unwrap();
    assert_eq!(shown.lines().nth(1), Some(line), "{shown}");
}

#[test]
fn each_heading_for_the_person_starts_the_manual_steps() {
    let world = goal();
    open_pr(&world);
    for heading in HEADINGS {
        one_step(&world, heading);
        world.step("open_goal_pr", GOAL).unwrap();
        let shown = world.step("show_goal", GOAL).unwrap();
        let line = shown.lines().nth(1).unwrap();
        let is_one = line.starts_with("Manual steps: 1. ");
        assert!(is_one, "{heading:?}: {line}");
        for text in [&shown, &body(&world)] {
            assert!(!text.contains(NO_STEPS), "{heading:?}: {text}");
            let line = line_with(text, "The person: set the key.");
            assert!(line.contains(A), "{heading:?}: {line}");
        }
    }
}

/// A heading has a level of 2 or 3, and it starts with the words. A line in a
/// code block is no heading.
#[test]
fn a_text_that_is_no_such_heading_starts_no_manual_steps() {
    let world = goal();
    open_pr(&world);
    let shapes = [
        "    ## For the person",
        "##For the person",
        "# For the person",
        "#### For the person",
        "## Not for the person",
        "The part ## For the person",
        "```\n### For the person (manual)\n```",
        "~~~\n ## For the person, after the merge\n~~~",
    ];
    for shape in shapes {
        one_step(&world, shape);
        let shown = world.step("show_goal", GOAL).unwrap();
        let line = shown.lines().nth(1).unwrap();
        let is_none = line.starts_with("Manual steps: 0. ");
        assert!(is_none, "{shape:?}: {line}");
        assert!(shown.contains(NO_STEPS), "{shape:?}: {shown}");
    }
}

/// The level of the part, the next heading, and `true` if it ends the part.
const ENDS: [(&str, &str, bool); 12] = [
    ("##", "## Next", true),
    ("##", "##  Next", true),
    ("##", "##\tNext", true),
    ("##", "###\tNext", false),
    ("##", "   ## Next", true),
    ("##", "# Next", true),
    ("##", "### Next", false),
    ("###", "### Next", true),
    ("###", " ### Next", true),
    ("###", "## Next", true),
    ("###", "# Next", true),
    ("###", "#### Next", false),
];

#[test]
fn the_manual_steps_end_at_the_next_heading_of_that_level_or_above() {
    let world = goal();
    open_pr(&world);
    for (level, next, does_end) in ENDS {
        let text = format!("{level} For the person\n\n- a step\n\n{next}\n\n- text after it\n");
        spec(&world, TASK, &text);
        let shown = world.step("show_goal", GOAL).unwrap();
        assert!(shown.contains("- a step"), "{level} {next}: {shown}");
        let is_there = shown.contains("- text after it");
        assert_eq!(is_there, !does_end, "{level} {next}: {shown}");
    }
}

#[test]
fn two_parts_for_the_person_in_one_spec_count() {
    let world = goal();
    let text = "## For the person\n\n- one thing\n\n## For the person, after the merge\n\n\
                - a second thing\n\n## Examples\n\n- not a step\n";
    spec(&world, TASK, text);
    let shown = question(&world);
    counts(&shown, 2, 0, 0);
    for step in ["- one thing", "- a second thing"] {
        assert!(shown.contains(step), "no {step}: {shown}");
    }
}

/// A part of level 3 can be in a part of level 2. Its end is not the end of the
/// part of level 2, so no later step goes away.
#[test]
fn a_part_in_a_part_for_the_person_hides_no_later_step() {
    let world = goal();
    let text = "## For the person, after the merge\n\n- one thing\n\n\
                ### For the person\n\n- a second thing\n\n\
                ### Next\n\n- a third thing\n\n## Examples\n\n- not a step\n";
    spec(&world, TASK, text);
    let shown = question(&world);
    for text in [shown, body(&world)] {
        for step in ["- one thing", "- a second thing", "- a third thing"] {
            let line = line_with(&text, step);
            assert!(line.contains(A), "no {A}: {line}");
        }
        has_none(&text, &["- not a step"]);
    }
}

/// A part of level 2 can come after a part of level 3. Then a later heading of
/// level 3 is in the part of level 2, and it does not end that part.
#[test]
fn a_part_after_a_part_of_a_lower_level_hides_no_later_step() {
    let world = goal();
    let text = "### For the person\n\n- one thing\n\n\
                ## For the person\n\n- a second thing\n\n\
                ### Next\n\n- a third thing\n\n## Examples\n\n- not a step\n";
    spec(&world, TASK, text);
    let shown = question(&world);
    for text in [shown, body(&world)] {
        for step in ["- one thing", "- a second thing", "- a third thing"] {
            let line = line_with(&text, step);
            assert!(line.contains(A), "no {A}: {line}");
        }
        has_none(&text, &["- not a step"]);
    }
}

/// A count of 0 for a fact that is not known hides that fact.
#[test]
fn the_counts_tell_each_fact_that_is_not_known() {
    let world = goal_with(|copy| write(copy, "tests/a.rs", "one\n"));
    open_pr(&world);
    // A code block with no end can hide the part.
    spec(&world, OTHER, "```\n\n- a line\n");
    let line = "Manual steps: not known for 1 of 2 tasks. Not run: 0. Changed tests: 1.";
    counts_are(&world, line);
    one_step(&world, "## For the person");
    let other = world.run(OTHER);
    fs::remove_file(other.join("approved-tests")).unwrap();
    let line = "Manual steps: 1, and not known for 1 of 2 tasks. Not run: 0. \
                Changed tests: 1, and not known for 1 of 2 tasks.";
    counts_are(&world, line);
    let task = world.run(TASK);
    fs::remove_file(task.join("papers/spec/spec.md")).unwrap();
    fs::remove_file(task.join("approved-tests")).unwrap();
    let line = "Manual steps: not known for 2 of 2 tasks. Not run: 0. \
                Changed tests: not known for 2 of 2 tasks.";
    counts_are(&world, line);
}

/// Only the last result of a step counts. A repair of only the PR text keeps
/// the result of a checker. The supervisor writes a text before that result.
#[test]
fn the_question_and_the_pr_show_each_line_not_run_of_a_task() {
    let world = goal();
    let kept = "Kept from the check before: Not run: E3: no screen";
    let lines = [
        ("check_use", "Not run: E1: a stale cause"),
        ("check_tests", "Good.\nNot run: full check, make all"),
        ("build", "Good.\nNot run: full check, make all"),
        ("check_use", "E1: agrees: good\nNot run: E2: no browser"),
    ];
    log(&world, TASK, &lines);
    log(&world, OTHER, &[("check_use", kept)]);
    let shown = question(&world);
    counts(&shown, 0, 3, 0);
    for text in [shown, body(&world)] {
        let causes = [
            (A, "Not run: E2: no browser"),
            (A, "Not run: full check, make all"),
            (B, "Not run: E3: no screen"),
        ];
        for (task, cause) in causes {
            let line = line_with(&text, cause);
            assert!(line.contains(task), "no {task}: {line}");
        }
        assert!(!text.contains("a stale cause"), "{text}");
    }
}

/// The two workers of the goal can also give such a line.
#[test]
fn a_line_not_run_of_the_goal_itself_is_shown() {
    let world = goal();
    let mut state = goal_state(TEXT, "E1: agrees: good\nNot run: E2: no tool");
    let said = "Good.\nNot run: full check, make goal";
    state["results"]["test_goal"]["summary"] = json!(said);
    world.notebook(GOAL, &state);
    let shown = question(&world);
    for text in [shown, body(&world)] {
        for word in ["Not run: full check, make goal", "Not run: E2: no tool"] {
            assert!(text.contains(word), "no {word}: {text}");
        }
    }
}

/// This is a wall. The text of a worker is data for the shell, for the
/// terminal and for GitHub.
#[test]
fn the_text_of_a_worker_starts_no_command_and_hides_no_text() {
    let world = goal();
    let text = "## For the person\n\n- The person: `$(touch mark)` $(touch mark)\n\
                - <!-- a comment\n- ```\n- \u{1b}[31mred\u{202e} text\u{7}\n- %s \\n \\c end\n";
    spec(&world, TASK, text);
    let shown = question(&world);
    assert!(!world.project.join("mark").exists(), "a command started");
    counts(&shown, 5, 0, 0);
    for text in [&shown, &body(&world)] {
        for code in ["\u{1b}", "\u{202e}", "\u{7}"] {
            assert!(!text.contains(code), "{code:?}: {text:?}");
        }
        for word in ["$(touch mark)", "<!-- a comment", r"%s \n \c end"] {
            assert!(text.contains(word), "no {word}: {text}");
        }
    }
    // The step after the PR refuses an HTML comment that is not in code.
    let step = world.graph.step("check_goal_pr").unwrap();
    let out = world.start(&step.run[1], GOAL);
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
}

// ---------------------------------------------------------------------
// Each task is in the trial branch
// ---------------------------------------------------------------------

/// Moves the trial branch on `origin` back by one commit. Gives its new commit.
fn move_back(world: &World) -> String {
    let origin = world.base.join("origin.git");
    let first = git(&origin, &["rev-parse", &format!("{TRIAL}^")]);
    let name = format!("refs/heads/{TRIAL}");
    git(&origin, &["update-ref", &name, &first]);
    first
}

/// The stop names the second task and not the first one. It tells the next
/// step.
fn names_the_second_task(error: &str) {
    assert!(error.contains(B), "no {B}: {error}");
    assert!(!error.contains(A), "{A} is good: {error}");
    let next = format!("codeumbrella resume {GOAL}");
    assert!(error.contains(&next), "no {next}: {error}");
}

/// Example E2 of the spec.
#[test]
fn a_task_that_is_not_in_the_trial_branch_stops_the_goal_before_the_tests() {
    let world = goal();
    let commit = world.tip(TRIAL);
    let first = move_back(&world);
    world.commit("master", "new.txt", "new\n");
    let error = world.step("copy_trial", GOAL).unwrap_err();
    names_the_second_task(&error);
    tells_the_next_step(&error);
    assert!(error.contains(&commit), "no {commit}: {error}");
    assert_eq!(world.tip(TRIAL), first, "the stop changed the branch");
    let tested = world.run(GOAL).join("trial-commit");
    assert!(!tested.exists(), "there is a commit for the tests");
    // The person does the repair of the error, and the goal goes on.
    let origin = world.base.join("origin.git");
    let name = format!("refs/heads/{TRIAL}");
    git(&origin, &["update-ref", &name, &commit]);
    question(&world);
}

#[test]
fn a_task_with_no_record_or_no_run_stops_the_goal_before_the_tests() {
    let world = goal();
    let run = world.run(OTHER);
    let record = fs::read_to_string(run.join("merged")).unwrap();
    for text in ["", "Merge commit: \n", "Merge commit: master\n"] {
        fs::write(run.join("merged"), text).unwrap();
        names_the_second_task(&world.step("copy_trial", GOAL).unwrap_err());
    }
    fs::remove_file(run.join("merged")).unwrap();
    names_the_second_task(&world.step("copy_trial", GOAL).unwrap_err());
    fs::write(run.join("merged"), record).unwrap();
    world.step("copy_trial", GOAL).unwrap();
    fs::remove_dir_all(&run).unwrap();
    names_the_second_task(&world.step("copy_trial", GOAL).unwrap_err());
}

/// A run that is not `Done` can have a record of an earlier merge.
#[test]
fn a_task_run_that_is_not_done_stops_the_goal_before_the_tests() {
    let world = goal();
    let state = json!({"task": "A part.", "goal": GOAL, "status": "Stopped"});
    world.notebook(OTHER, &state);
    names_the_second_task(&world.step("copy_trial", GOAL).unwrap_err());
}

/// The record can change its state between two steps. So the PR and the
/// question each look again.
#[test]
fn a_task_that_is_not_in_the_trial_branch_stops_the_pr_and_the_question() {
    let world = goal();
    let commit = world.tip(TRIAL);
    let side = world.commit("side", "side.txt", "side\n");
    world.step("copy_trial", GOAL).unwrap();
    merged(&world, OTHER, &side);
    names_the_second_task(&world.step("open_goal_pr", GOAL).unwrap_err());
    assert!(!world.gh().contains("pr create"), "{}", world.gh());
    merged(&world, OTHER, &commit);
    world.step("open_goal_pr", GOAL).unwrap();
    merged(&world, OTHER, &side);
    names_the_second_task(&world.step("show_goal", GOAL).unwrap_err());
    merged(&world, OTHER, &commit);
    world.step("show_goal", GOAL).unwrap();
}

/// A run that gave its task back does not count. A run folder with no
/// `task.txt` also does not count, and it can be the newest one.
#[test]
fn only_the_run_that_has_the_task_counts() {
    let world = goal();
    let start = json!({"event": "started", "queue_file": A});
    let back = json!({"event": "requeued"});
    for (id, status) in [("run-0", "Stopped"), ("run-4", "Running")] {
        let state = json!({"task": "A part.", "goal": GOAL, "status": status});
        world.notebook(id, &state);
        write(
            &world.run(id),
            "events.jsonl",
            &format!("{start}\n{back}\n"),
        );
        let text = "## For the person\n\n- The person: a step of no task.\n";
        spec(&world, id, text);
    }
    let shown = question(&world);
    counts(&shown, 0, 0, 0);
    assert!(!shown.contains("a step of no task"), "{shown}");
}

/// A kill can leave an event file with no line end, or with a part of a line.
/// That must not change the first line of the next file.
#[test]
fn an_event_file_with_no_line_end_hides_no_task_run() {
    let start = |name: &str| json!({"event": "started", "queue_file": name});
    for end in ["", "\n{\"event\":\"wa"] {
        let world = goal();
        for (id, name) in [(TASK, A), (OTHER, B)] {
            let text = format!("{}{end}", start(name));
            write(&world.run(id), "events.jsonl", &text);
        }
        // This run gave the first task back. It comes between the two runs.
        let state = json!({"task": "A part.", "goal": GOAL, "status": "Stopped"});
        world.notebook("run-25", &state);
        let back = world.run("run-25");
        write(&back, "task.txt", "A part.\n");
        let last = json!({"event": "requeued"});
        write(&back, "events.jsonl", &format!("{}\n{last}", start(A)));
        let shown = question(&world);
        counts(&shown, 0, 0, 0);
    }
}

// ---------------------------------------------------------------------
// The text of the PR
// ---------------------------------------------------------------------

const TESTED: &str = "The full test ran on this commit with a good result.";
const NO_TEST: &str = "The goal has no test command, so no full test ran.";
const NO_RESULT: &str = "The notebook has no good result of the full test.";

/// The start of the old sentence. It came with no proof, so it goes away.
const OLD: &str = "The tests and the examples of the goal ran";

/// The PR text has no text of `words`.
fn has_none(text: &str, words: &[&str]) {
    for word in words {
        assert!(!text.contains(word), "{word}: {text}");
    }
}

#[test]
fn the_pr_names_each_task_with_its_merge_commit() {
    let world = goal();
    let second = world.tip(TRIAL);
    // So the tested commit is a merge, and not the commit of the last task.
    world.commit("master", "new.txt", "new\n");
    open_pr(&world);
    let text = body(&world);
    let origin = world.base.join("origin.git");
    let first = git(&origin, &["rev-parse", &format!("{second}^")]);
    for (task, commit) in [(A, &first), (B, &second)] {
        let line = line_with(&text, commit);
        assert!(line.contains(task), "no {task}: {line}");
    }
    let tip = world.tip(TRIAL);
    assert!(text.contains(&tip), "no {tip}: {text}");
}

/// Example E3 of the spec.
#[test]
fn the_pr_tells_only_the_tests_and_the_examples_that_ran() {
    let world = goal();
    open_pr(&world);
    let text = body(&world);
    for word in [TESTED, "Examples: 1 of 2 good."] {
        assert!(text.contains(word), "no {word}: {text}");
    }
    has_none(&text, &[NO_TEST, NO_RESULT, OLD]);
    // This goal has no test command and no example.
    let state = goal_state("Make it.", "The goal has no example.");
    world.notebook(GOAL, &state);
    open_pr(&world);
    let text = body(&world);
    for word in [NO_TEST, "The goal has no example."] {
        assert!(text.contains(word), "no {word}: {text}");
    }
    has_none(&text, &[TESTED, NO_RESULT, OLD, "Examples:"]);
}

/// With no good result in the notebook, the PR text tells that.
#[test]
fn the_pr_tells_no_good_result_with_no_record() {
    let world = goal();
    let mut state = goal_state(TEXT, SAID);
    state["results"] = json!({});
    world.notebook(GOAL, &state);
    open_pr(&world);
    let text = body(&world);
    for word in [NO_RESULT, "Examples: 0 of 2 good."] {
        assert!(text.contains(word), "no {word}: {text}");
    }
    has_none(&text, &[TESTED, NO_TEST, OLD]);
    let mut state = goal_state(TEXT, SAID);
    state["results"]["test_goal"]["ok"] = json!(false);
    world.notebook(GOAL, &state);
    open_pr(&world);
    let text = body(&world);
    assert!(text.contains(NO_RESULT), "no {NO_RESULT}: {text}");
    has_none(&text, &[TESTED, NO_TEST, OLD]);
}

/// Links to a chat with an AI. A reader of the PR cannot open them.
const CHATS: &[&str] = &[
    "https://claude.ai/code/session_01AbC",
    "https://claude.ai/chat/1f-2",
    "https://claude.ai/share/1f-2?a=b#c",
    "http://www.claude.ai/code/session_02",
    "HTTPS://Claude.AI/code/session_03",
    "claude.ai/code/session_04",
    "https://chatgpt.com/c/1f-2",
    "https://chatgpt.com/share/1f-2",
    "https://chatgpt.com/codex/tasks/task_1",
    "https://chat.openai.com/share/1f-2",
    "https://chat.openai.com/c/1f-2",
    "https://chatgpt.com/g/g-p-1f/c/2f",
    "https://chatgpt.com/gg/1f",
    "https://chatgpt.com/s/t_1f",
    "https://chat.openai.com/g/g-1f/c/2f",
    "https://gemini.google.com/app/1f",
    "https://gemini.google.com/share/1f",
    "https://g.co/gemini/share/1f",
    "https://aistudio.google.com/app/prompts/1f",
    "https://aistudio.google.com/prompts/1f",
    "https://jules.google.com/session/1",
    "https://copilot.microsoft.com/chats/1f",
    "https://github.com/copilot/share/1f",
    "https://grok.com/share/1f",
    "https://x.com/i/grok?conversation=1",
    "https://www.perplexity.ai/search/a-1f",
    "https://www.meta.ai/c/1f",
    "https://poe.com/s/1f",
    "https://chat.deepseek.com/a/chat/s/1f",
    "https://chat.mistral.ai/chat/1f",
    "https://chat.qwen.ai/c/1f",
    "https://www.kimi.com/chat/1f",
    "https://huggingface.co/chat/conversation/1f",
    "https://app.devin.ai/sessions/1f",
    "https://ampcode.com/threads/T-1f",
    "https://cursor.com/agents?id=bc-1f",
];

/// The start of some of these links, in small letters.
const CHAT_STARTS: &[&str] = &[
    "claude.ai/c",
    "claude.ai/share",
    "chatgpt.com/c",
    "chatgpt.com/g",
    "chatgpt.com/s",
    "chat.openai.com",
    "gemini.google.com/app/",
    "gemini.google.com/share",
];

/// These links stay. A manual step can have an address of the same host. The
/// name of a usual host can also end with the name of a chat host. A path can
/// have such a name too. The start page of a chat has no text after it.
const USUAL: &[&str] = &[
    "https://claude.ai/install.sh",
    "https://chatgpt.com/pricing",
    "https://github.com/o/r/pull/7",
    "https://github.com/settings/copilot",
    "https://gemini.google.com/app",
    "https://aistudio.google.com/app/apikey",
    "https://docs.perplexity.ai/guides/start",
    "notclaude.ai/a/b.json",
    "my-poe.com/a/b.json",
    "tests/poe.com/a/b.json",
    "https://huggingface.co/chat/",
    "https://x.com/i/grok",
    "https://cursor.com/agents",
];

/// The text right before and right after a link. The link ends there.
const AROUND: &[(&str, &str)] = &[
    ("", " "),
    ("(", ")"),
    ("[", "]"),
    ("{", "}"),
    ("", "("),
    ("", "["),
    ("", "{"),
    ("<", ">"),
    ("", "<"),
    ("\"", "\""),
    ("'", "'"),
    ("`", "`"),
];

/// This is a wall: no PR text has a link to a chat with an AI. The text around
/// the link stays, and the question of the person has the full text.
#[test]
fn the_goal_pr_has_no_link_to_a_chat_with_an_ai() {
    let world = goal();
    let mut text = "## For the person\n".to_owned();
    for (n, link) in CHATS.iter().enumerate() {
        text = format!("{text}\n- look ({link}) end {n}.");
    }
    for link in USUAL {
        text = format!("{text}\n- read {link}");
    }
    spec(&world, TASK, &format!("{text}\n"));
    let session = CHATS[0];
    let said = format!("Not run: E1: the chat is {session}");
    log(&world, OTHER, &[("check_use", said.as_str())]);
    let task = format!("Do it, see {session}\n{TEXT}");
    world.notebook(GOAL, &goal_state(&task, SAID));
    let shown = question(&world);
    let path = world.run(GOAL).join("papers/pr/title.txt");
    let title = fs::read_to_string(path).unwrap();
    let text = body(&world);
    for all in [&title, &text] {
        has_none(&all.to_lowercase(), CHAT_STARTS);
    }
    let start = "Do it, see [chat link removed]";
    assert!(title.starts_with(start), "{title}");
    for n in 0..CHATS.len() {
        let line = line_with(&text, &format!("end {n}."));
        let is_there = line.contains("look ([chat link removed]) end");
        assert!(is_there, "{line}");
    }
    for link in USUAL {
        let line = format!("- read {link}");
        let is_there = text.lines().any(|l| l.ends_with(&line));
        assert!(is_there, "no {link}: {text}");
    }
    assert!(shown.contains(session), "no {session}: {shown}");
}

/// The link ends at a space, a bracket, a quote mark or a backtick.
#[test]
fn the_text_around_a_link_to_a_chat_stays() {
    let world = goal();
    let link = CHATS[0];
    let mut text = "## For the person\n".to_owned();
    for (n, (before, after)) in AROUND.iter().enumerate() {
        text = format!("{text}\n- go{n} {before}{link}{after}tail");
    }
    spec(&world, TASK, &format!("{text}\n"));
    open_pr(&world);
    let text = body(&world);
    for (n, (before, after)) in AROUND.iter().enumerate() {
        let found = line_with(&text, &format!("- go{n} "));
        let told = format!("- go{n} {before}[chat link removed]{after}tail");
        assert!(found.ends_with(&told), "no {told}: {found}");
    }
}

/// One line can have more than one link. Each of them goes away, and the text
/// between them stays.
#[test]
fn each_link_to_a_chat_in_one_line_goes_away() {
    let world = goal();
    let (one, two) = (CHATS[0], CHATS[6]);
    let all = format!("{one} and {two} and ({one}) {one} {two} end");
    let text = format!("## For the person\n\n- see {all}\n");
    spec(&world, TASK, &text);
    let said = format!("Not run: E1: {all}");
    log(&world, OTHER, &[("check_use", said.as_str())]);
    let task = format!("See {all}\n{TEXT}");
    world.notebook(GOAL, &goal_state(&task, SAID));
    open_pr(&world);
    let path = world.run(GOAL).join("papers/pr/title.txt");
    let title = fs::read_to_string(path).unwrap();
    let body = body(&world);
    let cut = "[chat link removed]";
    let told = format!("{cut} and {cut} and ({cut}) {cut} {cut} end");
    for (text, start) in [(&title, "See "), (&body, "- see "), (&body, "E1: ")] {
        let line = format!("{start}{told}");
        assert!(text.contains(&line), "no {line}: {text}");
        has_none(&text.to_lowercase(), CHAT_STARTS);
    }
}

/// The cut of a long line must not leave a part of such a link.
#[test]
fn a_link_to_a_chat_at_the_cut_of_a_long_line_goes_away() {
    let world = goal();
    let long = "x".repeat(262);
    let link = CHATS[0];
    let text = format!("## For the person\n\n- {long} {link}\n");
    spec(&world, TASK, &text);
    open_pr(&world);
    let text = body(&world);
    assert!(text.contains(&long), "{text}");
    has_none(&text, &["https://claude."]);
}

/// The step cuts the title at 200 characters. With a cut before the removal of
/// the link, the title ends with `https://claude.ai/co`.
#[test]
fn a_link_to_a_chat_at_the_cut_of_a_long_title_goes_away() {
    let world = goal();
    let long = "x".repeat(179);
    let link = CHATS[0];
    let task = format!("{long} {link}\n{TEXT}");
    world.notebook(GOAL, &goal_state(&task, SAID));
    open_pr(&world);
    let path = world.run(GOAL).join("papers/pr/title.txt");
    let title = fs::read_to_string(path).unwrap();
    for text in [title, body(&world)] {
        assert!(text.contains(&long), "{text}");
        has_none(&text, &["https://claude."]);
    }
}

/// The names of the tasks and of their tests can also have such a link.
#[test]
fn a_link_to_a_chat_in_the_name_of_a_task_or_a_test_goes_away() {
    let world = goal();
    let name = "a claude.ai/chat/1f b.txt";
    let start = json!({"event": "started", "queue_file": name});
    write(&world.run(TASK), "events.jsonl", &format!("{start}\n"));
    let mut state = goal_state(TEXT, SAID);
    state["goal_tasks"] = json!({name: 1, B: 1});
    world.notebook(GOAL, &state);
    let path = "tests/b chatgpt.com/c/1f.rs";
    let list = world.run(TASK).join("approved-tests");
    let object = "2".repeat(40);
    fs::write(list, format!("100644 {object}\t{path}\n")).unwrap();
    world.commit(TRIAL, path, "one\n");
    let shown = question(&world);
    counts(&shown, 0, 0, 1);
    line_with(&shown, path);
    let text = body(&world);
    has_none(&text, CHAT_STARTS);
    let cut = "[chat link removed]";
    let record = fs::read_to_string(world.run(TASK).join("merged")).unwrap();
    let commit = record.trim().rsplit(' ').next().unwrap();
    let merge = format!("    a {cut} b.txt: {commit}");
    assert!(text.contains(&merge), "no {merge}: {text}");
    let change = format!("    a {cut} b.txt: tests/b {cut} changed");
    assert!(text.contains(&change), "no {change}: {text}");
}

/// The PR shows 50 lines. A long line that it does not show has no cut.
#[test]
fn the_count_of_the_cut_lines_has_only_the_lines_that_the_pr_shows() {
    let world = goal();
    let long = "x".repeat(400);
    let steps = "- short\n".repeat(49);
    let text = format!("## For the person\n\n- {long}\n{steps}- {long}\n");
    spec(&world, TASK, &text);
    open_pr(&world);
    let text = body(&world);
    line_with(&text, "This list cuts 1 of its lines at 300 characters.");
    line_with(&text, "This list leaves out 1 of its lines.");
}

/// The PR cuts a long line. The question has the full line.
#[test]
fn a_cut_line_of_the_pr_tells_where_its_full_text_is() {
    let world = goal();
    open_pr(&world);
    has_none(&body(&world), &["This list cuts"]);
    let long = "é".repeat(400);
    let text = format!("## For the person\n\n- one {long}\n- two\n");
    spec(&world, TASK, &text);
    let said = format!("Not run: E1: {long}");
    log(&world, OTHER, &[("check_use", said.as_str())]);
    let shown = question(&world);
    let text = body(&world);
    has_none(&text, &[long.as_str()]);
    let told = format!(
        "This list cuts 1 of its lines at 300 characters. \
         The result of show_goal in .codeumbrella/runs/{GOAL}/log.jsonl has the full list."
    );
    assert_eq!(text.matches(&told).count(), 2, "{text}");
    assert_eq!(shown.matches(&long).count(), 2, "{shown}");
}

// ---------------------------------------------------------------------
// The approved tests of an earlier task
// ---------------------------------------------------------------------

/// Example E4 of the spec.
#[test]
fn the_question_names_each_test_that_a_later_task_changed_or_removed() {
    let world = goal_with(|copy| {
        write(copy, "tests/a.rs", "one\nnew\nmore\n");
        write(copy, "tests/two words.rs", "one\n");
        fs::remove_file(copy.join("tests/gone.rs")).unwrap();
    });
    let shown = question(&world);
    counts(&shown, 0, 0, 3);
    for text in [shown, body(&world)] {
        let changes = [
            ("tests/a.rs", "changed", "+2 -1"),
            ("tests/two words.rs", "changed", "+0 -1"),
            ("tests/gone.rs", "removed", ""),
        ];
        for (test, word, lines) in changes {
            let line = line_with(&text, test);
            for word in [A, B, word, lines] {
                assert!(line.contains(word), "no {word}: {line}");
            }
        }
        for test in ["tests/keep.rs", "tests/b.rs"] {
            assert!(!text.contains(test), "{test}: {text}");
        }
    }
}

#[test]
fn a_goal_with_no_changed_test_tells_it() {
    let world = goal();
    let shown = question(&world);
    let line = "No approved test of a task changed after its merge.";
    assert!(shown.contains(line), "no {line}: {shown}");
}

/// The run of the task itself can add a permitted line to its approved test.
/// That is no change of a later task.
#[test]
fn a_test_that_changed_before_its_own_merge_is_not_named() {
    let world = goal();
    let list = world.run(TASK).join("approved-tests");
    let object = "2".repeat(40);
    fs::write(list, format!("100644 {object}\ttests/a.rs\n")).unwrap();
    counts(&question(&world), 0, 0, 0);
}

/// A push of a person and the default branch can also change a test.
#[test]
fn a_test_that_a_commit_of_no_task_changed_is_named() {
    let world = goal();
    world.commit(TRIAL, "tests/keep.rs", "one\n");
    let shown = question(&world);
    counts(&shown, 0, 0, 1);
    let line = line_with(&shown, "tests/keep.rs");
    for word in [A, "changed", "a commit of no task"] {
        assert!(line.contains(word), "no {word}: {line}");
    }
    assert!(!line.contains(B), "{line}");
}

/// With no list, a changed test can stay hidden. So the question tells it.
#[test]
fn a_task_with_no_list_of_approved_tests_is_named() {
    let world = goal();
    fs::remove_file(world.run(TASK).join("approved-tests")).unwrap();
    let shown = question(&world);
    let line = "Manual steps: 0. Not run: 0. Changed tests: not known for 1 of 2 tasks.";
    assert_eq!(shown.lines().nth(1), Some(line), "{shown}");
    let line = line_with(&shown, "approved tests are not known");
    assert!(line.contains(A), "{line}");
}

// ---------------------------------------------------------------------
// One commit for the tests, the examples, the PR and the question
// ---------------------------------------------------------------------

/// The checker of the full test can commit in the work copy. The user checker
/// clones the branch of that copy, so it then looks at different code.
#[test]
fn a_new_commit_in_the_work_copy_stops_the_goal_before_the_pr() {
    let world = goal();
    let work = world.run(GOAL).join("work");
    for is_detached in [false, true] {
        world.step("copy_trial", GOAL).unwrap();
        let tested = git(&work, &["rev-parse", "HEAD"]);
        fs::write(work.join("own.txt"), "own\n").unwrap();
        git(&work, &["add", "own.txt"]);
        git(&work, &["commit", "--quiet", "-m", "own"]);
        if is_detached {
            // `HEAD` is at the tested commit, and the branch is not.
            git(&work, &["checkout", "--quiet", "--detach", &tested]);
        }
        let error = world.step("open_goal_pr", GOAL).unwrap_err();
        assert!(error.contains(&tested), "no {tested}: {error}");
        tells_the_next_step(&error);
        assert!(!world.gh().contains("pr create"), "{}", world.gh());
    }
    // The next start of the goal makes the copy new.
    question(&world);
}

/// This is a wall. A worker can write the config of the work copy.
#[test]
fn the_config_of_the_work_copy_starts_no_command_at_the_end_of_a_goal() {
    let world = goal();
    world.step("copy_trial", GOAL).unwrap();
    let work = world.run(GOAL).join("work");
    let tool = common::put_tool(&world.base.join("bin"), "marks", MARK);
    let tool = tool.display().to_string();
    let hooks = work.join(".git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    common::put_tool(&hooks, "reference-transaction", MARK);
    for name in ["core.fsmonitor", "core.sshCommand", "alias.rev-parse"] {
        git(&work, &["config", name, &tool]);
    }
    for name in ["open_goal_pr", "show_goal"] {
        // The step can also refuse this config, and that is good too.
        world.step(name, GOAL).ok();
        let mark = world.base.join("bin/mark.txt");
        assert!(!mark.exists(), "{name}: a command of the config started");
    }
}

/// The checks of the PR can take an hour. The branch can move in that time.
#[test]
fn a_different_commit_stops_the_goal_before_the_question() {
    let world = goal();
    open_pr(&world);
    let run = world.run(GOAL);
    let tested = world.tip(TRIAL);
    for name in ["pushed", "tested", "trial-commit"] {
        let other = world.tip("master");
        fs::write(run.join(name), format!("{other}\n")).unwrap();
        let error = world.step("show_goal", GOAL).unwrap_err();
        tells_the_next_step(&error);
        fs::write(run.join(name), format!("{tested}\n")).unwrap();
    }
    world.step("show_goal", GOAL).unwrap();
    world.commit(TRIAL, "late.txt", "late\n");
    let error = world.step("show_goal", GOAL).unwrap_err();
    assert!(error.contains(&tested), "no {tested}: {error}");
    tells_the_next_step(&error);
}

#[test]
fn a_new_commit_in_the_work_copy_stops_the_goal_before_the_question() {
    let world = goal();
    open_pr(&world);
    let work = world.run(GOAL).join("work");
    let words = ["commit", "--quiet", "--allow-empty", "-m", "own"];
    git(&work, &words);
    tells_the_next_step(&world.step("show_goal", GOAL).unwrap_err());
}

// ---------------------------------------------------------------------
// The git name and email
// ---------------------------------------------------------------------

/// The settings of the computer have no name. Only the project has one.
#[test]
fn each_copy_uses_the_git_name_of_the_project() {
    let mut world = World::new();
    git(&world.project, &["config", "user.name", "Own Name"]);
    git(&world.project, &["config", "user.email", "own@example.com"]);
    world.has_name = false;
    world.step("open_trial", GOAL).unwrap();
    // The first run is a task run of the goal. The second one has no goal.
    world.notebook(TASK, &json!({"task": "A part.", "goal": GOAL}));
    world.notebook(OTHER, &json!({"task": "A usual task."}));
    for id in [TASK, OTHER] {
        world.step("copy", id).unwrap();
    }
    world.commit(TRIAL, "part.txt", "a part\n");
    world.commit("master", "new.txt", "new\n");
    world.step("copy_trial", GOAL).unwrap();
    for id in [TASK, OTHER, GOAL] {
        let work = world.run(id).join("work");
        let own = |key| git(&work, &["config", "--local", key]);
        assert_eq!(own("user.name"), "Own Name", "{id}");
        assert_eq!(own("user.email"), "own@example.com", "{id}");
    }
    // The merge of the default branch into the trial branch has that name.
    let origin = world.base.join("origin.git");
    let args = ["log", "-1", "--format=%an <%ae> %cn <%ce>", TRIAL];
    let own = "Own Name <own@example.com>";
    assert_eq!(git(&origin, &args), format!("{own} {own}"));
}
