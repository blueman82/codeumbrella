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

/// A goal whose second task changes no test of the first one.
fn goal() -> World {
    goal_with(|_| ())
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
        for text in [shown, body(&world)] {
            let line = line_with(&text, "manual steps are not known");
            assert!(line.contains(B), "{line}");
            assert!(!text.contains("a secret"), "{text}");
        }
    }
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
