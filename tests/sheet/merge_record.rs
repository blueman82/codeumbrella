//! Tests of the record of the merge: the file `merged` in the run folder.
//! The step `wait_for_merge` writes it. The three steps after it do their
//! work only with a good record. The helper `Flow` is in `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::merge_head::{Flow, LINK, MERGE_COMMIT, git};

use codeumbrella::engine::Status;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// The steps that do their work only with a good record.
const STEPS: [&str; 3] = ["save_lessons", "tidy_lessons", "queue_follow_ups"];

/// The lessons file of the project. Its entry is done, and its PR merged.
/// So `tidy_lessons` has work.
const SAVED: &str = concat!(
    "Runs read to: run-0\n\n",
    "- ~~Merged one.~~ (19 November 2026) Done: run-1795000000-0001\n"
);

/// The task that waits in the queue.
const WAITS: &str = "a task that waits\n";

/// The characters of a note that must have the full message. The status
/// shows 300, and an actual run id is longer than the id of the test.
const SHOWN: usize = 280;

/// The text of a good record for this commit.
fn text(commit: &str) -> String {
    let start = format!("PR: {LINK}\nCommit: {commit}\n");
    format!("{start}Branch: master\nMerge commit: {MERGE_COMMIT}\n")
}

/// Continues the run at a step, as `resume` does.
fn go_at(flow: &mut Flow, step: &str) {
    flow.run.state.at = Some(step.to_owned());
    flow.go();
}

/// A run after a good step `merge`, with no record. The project has a
/// lessons file and a queue with one task.
fn merged() -> Flow {
    let mut flow = Flow::at_approval();
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    let queue = flow.home().join("queue");
    fs::create_dir_all(&queue).unwrap();
    fs::write(queue.join("01-a.txt"), WAITS).unwrap();
    fs::write(flow.home().join("lessons.md"), SAVED).unwrap();
    flow
}

/// The text of the lessons file of the project.
fn lessons(flow: &Flow) -> String {
    fs::read_to_string(flow.home().join("lessons.md")).unwrap()
}

/// The names of the files in the queue.
fn queue(flow: &Flow) -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(flow.home().join("queue")).unwrap() {
        let name = entry.unwrap().file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort();
    names
}

/// Continues at `step`, and checks that the run stops there with no change
/// of the lessons and the queue. Gives the error text.
fn refused(flow: &mut Flow, step: &str) -> String {
    go_at(flow, step);
    flow.stopped_at(step);
    assert_eq!(lessons(flow), SAVED, "{step}");
    assert_eq!(queue(flow), ["01-a.txt"], "{step}");
    let task = flow.home().join("queue/01-a.txt");
    assert_eq!(fs::read_to_string(task).unwrap(), WAITS, "{step}");
    flow.error()
}

/// Writes the record of the run.
fn put_record(flow: &Flow, text: &str) {
    fs::write(flow.run.dir.join("merged"), text).unwrap();
}

/// Checks a stop at `step` with one merge, no record and no lesson.
fn no_record(flow: &Flow, step: &str) {
    flow.stopped_at(step);
    assert_eq!(flow.record(), None, "{step}");
    assert_eq!(flow.merge_calls(), 1, "{step}");
    flow.wrote_nothing();
}

/// Checks a run that ended with one merge, the record and the lessons.
fn complete(flow: &Flow) {
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), 1);
    assert_eq!(flow.merges(), [flow.pushed()]);
    assert_eq!(flow.record(), Some(text(&flow.pushed())));
}

// ---------------------------------------------------------------------
// The step `wait_for_merge` writes the record
// ---------------------------------------------------------------------

#[test]
fn a_good_merge_writes_the_four_facts_and_clean_up_keeps_them() {
    let mut flow = Flow::at_approval();
    assert_eq!(flow.record(), None);
    flow.yes();
    complete(&flow);
    let work = flow.run.dir.join("work");
    assert!(!work.exists(), "clean_up did not run");
}

#[test]
fn the_command_clean_keeps_the_record() {
    let mut flow = Flow::at_approval();
    flow.yes();
    complete(&flow);
    for name in ["work", "clean"] {
        fs::create_dir(flow.run.dir.join(name)).unwrap();
    }
    let home = flow.home();
    let temp = home.join("temp");
    fs::create_dir(&temp).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["clean", "run-1"]);
    command.current_dir(home.parent().unwrap());
    command.env("TMPDIR", &temp);
    command.env("XDG_CONFIG_HOME", temp.join("config"));
    command.env("HOME", temp.join("home"));
    command.env_remove("CLAUDE_CODE_TMPDIR");
    let out = command.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    for name in ["work", "clean"] {
        let path = flow.run.dir.join(name);
        assert!(!path.exists(), "{name} is there");
    }
    assert_eq!(flow.record(), Some(text(&flow.pushed())));
}

/// The step writes a second file and gives it the name `merged` with `mv`.
/// With a broken `mv`, no part of a record is in the file `merged`.
#[test]
fn a_write_that_stops_in_the_middle_leaves_no_record() {
    let mut flow = Flow::at_approval();
    let broken = "#!/bin/sh\necho 'mv: no space' >&2\nexit 1\n";
    let tool = flow.tool("mv", broken);
    flow.yes();
    no_record(&flow, "wait_for_merge");
    // With a good `mv`, the next try makes the record.
    fs::remove_file(tool).unwrap();
    flow.go();
    complete(&flow);
}

#[test]
fn a_different_commit_or_target_stops_the_wait_with_no_record() {
    let other = "1".repeat(40);
    for (name, value) in [("end-head", other.as_str()), ("end-base", "release")] {
        let mut flow = Flow::at_approval();
        flow.put(name, value);
        flow.yes();
        no_record(&flow, "wait_for_merge");
        let error = flow.error();
        assert!(error.contains(value), "{name}: {error}");
    }
}

#[test]
fn the_step_waits_for_the_merge_commit() {
    let mut flow = Flow::at_approval();
    flow.put("no-commit", "2");
    flow.yes();
    complete(&flow);
}

#[test]
fn with_no_merge_commit_up_to_the_time_limit_the_run_stops() {
    let mut flow = Flow::at_approval();
    flow.put("no-commit", "100000");
    flow.yes();
    no_record(&flow, "wait_for_merge");
    let error = flow.error();
    assert!(error.contains("60 minutes"), "{error}");
}

// ---------------------------------------------------------------------
// The three steps after the merge
// ---------------------------------------------------------------------

#[test]
fn each_step_with_no_record_stops_and_tells_the_next_step() {
    for step in STEPS {
        let mut flow = merged();
        let error = refused(&mut flow, step);
        let shown: String = error.chars().take(SHOWN).collect();
        for part in [
            "merged",
            "Look at the PR on GitHub",
            "wait_for_merge",
            "state.json",
            "start a new run",
        ] {
            assert!(shown.contains(part), "{step}, {part}: {error}");
        }
    }
}

/// The person does what the note tells. The run then goes to its end.
#[test]
fn the_step_that_the_note_names_makes_the_record() {
    for step in STEPS {
        let mut flow = merged();
        refused(&mut flow, step);
        go_at(&mut flow, "wait_for_merge");
        let state = &flow.run.state;
        assert_eq!(state.status, Status::Done, "{step}: {}", state.note);
        assert_eq!(flow.record(), Some(text(&flow.pushed())), "{step}");
        let saved = lessons(&flow);
        assert!(saved.contains("- A lesson."), "{step}: {saved}");
        assert_eq!(queue(&flow).len(), 2, "{step}");
        assert_eq!(flow.merge_calls(), 1, "{step}");
    }
}

#[test]
fn each_step_with_a_bad_record_stops() {
    for step in STEPS {
        let mut flow = merged();
        let full = text(&flow.pushed());
        let lines: Vec<&str> = full.split_inclusive('\n').collect();
        let bad = [
            text(&"1".repeat(40)),
            String::new(),
            lines[..1].concat(),
            lines[..2].concat(),
            lines[..3].concat(),
            lines[1..].concat(),
            full[..full.len() - 5].to_owned(),
            full.trim_end().to_owned(),
            format!("{full}{full}"),
            full.replace(LINK, ""),
            full.replace("master", ""),
            full.replace(MERGE_COMMIT, ""),
            full.replace(MERGE_COMMIT, &"z".repeat(40)),
        ];
        for record in bad {
            put_record(&flow, &record);
            let error = refused(&mut flow, step);
            let told = error.contains("wait_for_merge");
            assert!(told, "{step}, {record:?}: {error}");
        }
    }
}

/// With no file `pushed`, `wait_for_merge` cannot make the record. So the
/// note does not name that step.
#[test]
fn with_no_file_pushed_the_note_names_no_step() {
    for step in STEPS {
        let mut flow = merged();
        put_record(&flow, &text(&flow.pushed()));
        fs::remove_file(flow.run.dir.join("pushed")).unwrap();
        let error = refused(&mut flow, step);
        for part in ["pushed", "Look at the PR on GitHub", "start a new run"] {
            assert!(error.contains(part), "{step}, {part}: {error}");
        }
        assert!(!error.contains("wait_for_merge"), "{step}: {error}");
    }
}

#[test]
fn each_step_with_a_good_record_does_its_work() {
    for step in STEPS {
        let mut flow = merged();
        put_record(&flow, &text(&flow.pushed()));
        go_at(&mut flow, step);
        let state = &flow.run.state;
        assert_eq!(state.status, Status::Done, "{step}: {}", state.note);
        let saved = lessons(&flow);
        let added = saved.contains("- A lesson.");
        assert_eq!(added, step == "save_lessons", "{step}: {saved}");
        let kept = saved.contains("Merged one.");
        assert_eq!(kept, step == "queue_follow_ups", "{step}: {saved}");
        assert_eq!(queue(&flow).len(), 2, "{step}");
    }
}

// ---------------------------------------------------------------------
// The step `merge` reads the PR first
// ---------------------------------------------------------------------

#[test]
fn a_run_that_continues_at_merge_after_the_merge_starts_no_second_merge() {
    let mut flow = Flow::at_approval();
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    go_at(&mut flow, "merge");
    complete(&flow);
}

#[test]
fn an_error_of_a_merge_that_github_did_is_good() {
    let mut flow = Flow::at_approval();
    flow.put("late-error", "HTTP 502: Bad Gateway");
    flow.yes();
    complete(&flow);
}

#[test]
fn a_pr_that_is_open_after_the_error_stops_and_then_merges_one_time() {
    let mut flow = Flow::at_approval();
    flow.put("late-error", "HTTP 502: Bad Gateway");
    flow.put("left", "1");
    flow.yes();
    no_record(&flow, "merge");
    // GitHub shows the merge at the next read.
    flow.go();
    complete(&flow);
}

#[test]
fn with_no_answer_of_github_after_the_error_the_run_stops() {
    let mut flow = Flow::at_approval();
    flow.put("late-error", "the merge has an error");
    flow.put("break-later", "HTTP 502: Bad Gateway");
    flow.yes();
    no_record(&flow, "merge");
    let error = flow.error();
    assert!(error.starts_with("Step merge: Error:"), "{error}");
    // GitHub answers again, and the next try starts no second merge.
    flow.remove("broken");
    flow.go();
    complete(&flow);
}

/// The PR merged with a commit or a target that the person did not approve.
/// The run stops at `merge` and does not go to `same_master`.
#[test]
fn a_different_commit_or_target_of_a_merged_pr_stops_the_merge_step() {
    let other = "1".repeat(40);
    for (name, value) in [("end-head", other.as_str()), ("end-base", "release")] {
        // The first read after the error of the merge finds it.
        let mut flow = Flow::at_approval();
        flow.put("late-error", "HTTP 502: Bad Gateway");
        flow.put(name, value);
        flow.yes();
        no_record(&flow, "merge");
        let error = flow.error();
        assert!(error.contains(value), "{name}: {error}");
        // The read before the merge finds it too.
        flow.go();
        no_record(&flow, "merge");
        let error = flow.error();
        assert!(error.starts_with("Step merge: Error:"), "{name}: {error}");
        assert!(error.contains(value), "{name}: {error}");
    }
}

/// A simulated `gh`. After the merge, the default branch of the server has the
/// commit in the file `squash`. All other work goes to the `gh` of `Flow`.
const GH: &str = r#"#!/bin/sh
out=$("$0-real" "$@")
code=$?
new=$(cat "$CU_DATA/squash")
if [ "$1 $2 $code" = "pr merge 0" ]; then
  git --git-dir="$CU_SERVER" update-ref refs/heads/master "$new"
fi
[ -z "$out" ] || printf '%s\n' "$out" | sed "s/SQUASHED/$new/g"
exit "$code"
"#;

/// The project folder of the test.
fn project(flow: &Flow) -> PathBuf {
    flow.home().parent().unwrap().to_path_buf()
}

/// A run after its step `merge`. The merge changes `file` on the server, and
/// git ignores the folder `.codeumbrella` of the project. Gives the merge
/// commit too.
fn merged_on_the_server() -> (Flow, String) {
    let mut flow = Flow::at_approval();
    fs::write(flow.home().join(".gitignore"), "*\n").unwrap();
    let sha = flow.later_masters(&["file"]).pop().unwrap();
    let gh = project(&flow).with_file_name("bin").join("gh");
    let gh = fs::read_to_string(gh).unwrap();
    flow.tool("gh-real", &gh);
    flow.tool("gh", &GH.replace("SQUASHED", MERGE_COMMIT));
    flow.tool("sleep", "#!/bin/sh\nexec /bin/sleep 0.05\n");
    flow.put("squash", &sha);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    (flow, sha)
}

/// With a second line `remote.origin.fetch`, a fetch can also move a local
/// branch. The update moves only the default branch.
#[test]
fn a_fetch_line_in_the_settings_moves_no_other_branch() {
    let (mut flow, sha) = merged_on_the_server();
    let dir = project(&flow);
    git(&dir, &["branch", "mine"]);
    let kept = git(&dir, &["rev-parse", "mine"]);
    let line = "+refs/heads/master:refs/heads/mine";
    git(&dir, &["config", "--add", "remote.origin.fetch", line]);
    assert!(flow.alone("wait_for_merge"), "{}", flow.run.state.note);
    assert_eq!(flow.run.state.note, "All steps are complete.");
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), sha);
    assert_eq!(git(&dir, &["rev-parse", "mine"]), kept);
}
