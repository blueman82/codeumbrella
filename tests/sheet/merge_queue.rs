//! Tests of `merge` and `wait_for_merge` with a merge queue of GitHub. The
//! queue, the clock and `gh` are simulated, so no test waits. The helper
//! `Flow` is in `merge_head.rs`, with the files of the simulated queue.

#![deny(clippy::let_underscore_must_use)]

use crate::merge_head::Flow;

use std::fs;

/// The reason that the simulated GitHub gives for a removal.
const REASON: &str = "a necessary check of the queue is bad";

/// The words of the note when GitHub gives no reason.
const NO_REASON: &str = "GitHub gave no reason";

/// The words of the note that tell the removal.
const REMOVED: &str = "GitHub removed the PR from the merge queue with no merge";

/// The words of the note that tell the method of a new try.
const METHOD: &str = "write merge as the value of at in state.json, then use resume";

/// The time limit of `wait_for_merge` in seconds.
const LIMIT: u64 = 3600;

/// The characters of a note that must have the facts for the person. The
/// status shows 300, and an actual run id is longer than the id of the test.
const SHOWN: usize = 280;

/// A simulated `mv` that cannot change a name.
const NO_MV: &str = "#!/bin/sh\necho 'mv: no space' >&2\nexit 1\n";

/// The seconds of the simulated clock.
fn clock(flow: &Flow) -> u64 {
    flow.data("clock").trim().parse().unwrap_or(0)
}

/// A run at the PR question of a project with a merge queue. The PR goes out
/// of the queue at the time `leaves`, with a merge or a removal.
fn queued(fate: &str, leaves: u64) -> Flow {
    let flow = Flow::at_approval();
    flow.put("queue", "on");
    flow.put("fate", fate);
    flow.put("leaves", &leaves.to_string());
    flow
}

/// A run at the PR question. A person put the PR into the queue on GitHub at
/// the time 0. The PR goes out at the time 90.
fn put_by_a_person(fate: &str) -> Flow {
    let flow = queued(fate, 90);
    flow.put("in-queue", "0");
    flow.put("asked", &flow.pushed());
    flow
}

/// Continues the run at a step. The person writes `at` in `state.json`.
fn go_at(flow: &mut Flow, step: &str) {
    flow.run.state.at = Some(step.to_owned());
    flow.go();
}

/// Checks a stop at `wait_for_merge` with this count of merge commands. The
/// run has no record and no lesson. Gives the error text.
fn stopped(flow: &Flow, merges: usize) -> String {
    flow.stopped_at("wait_for_merge");
    flow.wrote_nothing();
    assert_eq!(flow.record(), None);
    assert_eq!(flow.merge_calls(), merges, "{}", flow.error());
    flow.error()
}

/// Checks a run that ended after this count of merge commands. Each one was
/// for the approved commit.
fn complete(flow: &Flow, merges: usize) {
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), merges);
    assert_eq!(flow.merges(), vec![flow.pushed(); merges]);
    assert!(flow.record().is_some(), "no record of the merge");
}

/// A run that stopped after a removal with the reason `REASON`.
fn removed() -> Flow {
    let mut flow = queued("remove", 90);
    flow.put("reason", REASON);
    flow.yes();
    let error = stopped(&flow, 1);
    assert!(error.contains(REASON), "{error}");
    flow
}

/// The queue gets the PR again, and it goes out 60 seconds after this time.
fn next_end(flow: &Flow, fate: &str) {
    flow.put("fate", fate);
    flow.put("leaves", &(clock(flow) + 60).to_string());
}

/// The text of the file `merge-queue` of the run. Empty with no such file.
fn fact(flow: &Flow) -> String {
    let path = flow.run.dir.join("merge-queue");
    fs::read_to_string(path).unwrap_or_default()
}

/// The lines of the fact that start with this text.
fn lines_with(flow: &Flow, start: &str) -> Vec<String> {
    let text = fact(flow);
    let lines = text.lines().filter(|l| l.starts_with(start));
    lines.map(str::to_owned).collect()
}

/// The lines of the fact that start with `Entered: `.
fn entries(flow: &Flow) -> Vec<String> {
    lines_with(flow, "Entered: ")
}

/// The lines of the fact that start with `Stopped: `.
fn stops(flow: &Flow) -> Vec<String> {
    lines_with(flow, "Stopped: ")
}

/// Writes a file `merge-queue` that names a different commit. Gives its text.
fn other_fact(flow: &Flow) -> String {
    let other = "1".repeat(40);
    let entry = "Entered: 2027-01-15T08:00:00Z";
    let text = format!("Commit: {other}\nBefore: none\n{entry}\n");
    fs::write(flow.run.dir.join("merge-queue"), &text).unwrap();
    text
}

/// The start of a text that the status shows.
fn shown(text: &str) -> String {
    text.chars().take(SHOWN).collect()
}

/// Checks the start of the note. It has the removal, then the method of a new
/// try, then this reason.
fn tells(error: &str, reason: &str) {
    let start = shown(error);
    let found = [REMOVED, METHOD, reason].map(|part| start.find(part));
    assert!(found.iter().all(Option::is_some), "{found:?}: {error}");
    assert!(found.is_sorted(), "{found:?}: {error}");
}

// ---------------------------------------------------------------------
// The PR goes into the queue and merges
// ---------------------------------------------------------------------

#[test]
fn a_pr_that_merges_through_the_queue_ends_the_run() {
    let mut flow = queued("merge", 90);
    flow.yes();
    complete(&flow, 1);
    assert!(clock(&flow) >= 90, "{}", clock(&flow));
}

/// GitHub shows the end of the queue entry before it shows the merge.
#[test]
fn a_pr_that_left_the_queue_because_it_merged_ends_the_run() {
    let mut flow = queued("merge", 90);
    flow.put("lag", "1");
    flow.yes();
    complete(&flow, 1);
}

/// GitHub waits for the checks of the PR before the PR goes into the queue.
#[test]
fn the_run_waits_for_the_entry_and_keeps_it_after_a_restart() {
    let mut flow = queued("merge", 100_000);
    flow.put("enters", "30");
    flow.yes();
    let error = stopped(&flow, 1);
    assert!(error.contains("60 minutes"), "{error}");
    let text = fact(&flow);
    let first = text.lines().next().unwrap_or_default();
    assert_eq!(first, format!("Commit: {}", flow.pushed()), "{text}");
    let want = ["Entered: 2027-01-15T08:00:30Z"];
    assert_eq!(entries(&flow), want, "{text}");
    flow.go();
    stopped(&flow, 1);
    assert_eq!(entries(&flow), want, "{}", fact(&flow));
}

/// The queue entry has a commit of the queue. Only the head of the PR shows
/// that the approved commit is in the queue.
#[test]
fn an_entry_with_a_different_pr_head_is_no_fact() {
    let mut flow = queued("merge", 90);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("api-head", &"1".repeat(40));
    go_at(&mut flow, "wait_for_merge");
    complete(&flow, 1);
    let none: [String; 0] = [];
    assert_eq!(entries(&flow), none, "{}", fact(&flow));
}

// ---------------------------------------------------------------------
// GitHub removes the PR from the queue
// ---------------------------------------------------------------------

#[test]
fn a_removal_stops_the_run_with_the_reason_and_the_next_step() {
    let flow = removed();
    // The next read after the removal finds it.
    let time = clock(&flow);
    assert!((90..=120).contains(&time), "{time}");
    let error = flow.error();
    tells(&error, REASON);
    assert!(!error.contains(NO_REASON), "{error}");
}

/// An earlier removal has a reason, but it is not of this run.
#[test]
fn a_removal_with_no_reason_says_so() {
    for name in ["null", "empty", "no-event"] {
        let mut flow = queued("remove", 90);
        flow.put("events", "1 0");
        flow.put("reason-1", "an earlier cause");
        match name {
            "empty" => flow.put("reason", ""),
            "no-event" => flow.put("no-event", "on"),
            _ => {}
        }
        flow.yes();
        let error = stopped(&flow, 1);
        tells(&error, NO_REASON);
        assert!(!error.contains("an earlier cause"), "{name}: {error}");
        let id = if name == "no-event" { "none" } else { "RE_2" };
        assert_eq!(stops(&flow), [format!("Stopped: {id}")], "{name}");
        assert!(clock(&flow) < LIMIT, "{name}: {}", clock(&flow));
    }
}

#[test]
fn an_earlier_removal_does_not_stop_the_run() {
    let mut flow = queued("merge", 90);
    flow.put("enters", "30");
    flow.put("events", "1 0");
    flow.put("reason-1", "an earlier cause");
    flow.yes();
    complete(&flow, 1);
}

/// The PR goes out before the first read of the queue after the merge.
#[test]
fn a_removal_before_the_first_read_stops_the_run() {
    let mut flow = queued("remove", 0);
    flow.put("reason", REASON);
    flow.yes();
    let error = stopped(&flow, 1);
    assert!(error.contains(REASON), "{error}");
    assert!(clock(&flow) <= 30, "{}", clock(&flow));
}

/// The answer about the queue is for a different commit. So the removal in it
/// is no fact for the approved commit.
#[test]
fn a_removal_with_a_different_pr_head_is_no_fact() {
    let mut flow = queued("remove", 90);
    flow.put("reason", REASON);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("clock", "100");
    flow.put("api-head", &"1".repeat(40));
    go_at(&mut flow, "wait_for_merge");
    let error = stopped(&flow, 1);
    assert!(error.contains("60 minutes"), "{error}");
    assert!(!error.contains(REASON), "{error}");
    let none: [String; 0] = [];
    assert_eq!(stops(&flow), none, "{}", fact(&flow));
    // The next answer is for the approved commit.
    flow.remove("api-head");
    flow.go();
    tells(&stopped(&flow, 1), REASON);
}

/// The reason is data. The step runs no part of it, and a long reason does
/// not hide the next step.
#[test]
fn the_reason_is_data() {
    let mut flow = queued("remove", 90);
    let ran = flow.home().join("ran");
    let path = ran.display();
    let line = format!("a|b $(touch {path}) `touch {path}` \"c\" 'd'");
    let long = "é ".repeat(200);
    flow.put("reason", &format!("{line}\nsecond line {long}end"));
    flow.yes();
    let error = stopped(&flow, 1);
    assert!(!ran.exists(), "the step ran a part of the reason");
    for part in [line.as_str(), "second line", "end"] {
        assert!(error.contains(part), "{part}: {error}");
    }
    tells(&error, "a|b");
}

/// The reason has ESC, a tab, BEL, DEL and the character U+009B, which also
/// starts a terminal code.
#[test]
fn each_control_character_of_the_reason_becomes_a_space() {
    let mut flow = queued("remove", 90);
    flow.put("reason", "a\u{1b}[31mb\u{9b}2Jc\td\u{7}e\u{7f}f");
    flow.yes();
    let error = stopped(&flow, 1);
    assert!(error.contains("a [31mb 2Jc d e f"), "{error:?}");
}

// ---------------------------------------------------------------------
// After the stop
// ---------------------------------------------------------------------

#[test]
fn a_usual_resume_stops_again_with_the_same_cause_and_no_merge() {
    let mut flow = removed();
    let first = flow.error();
    assert_eq!(stops(&flow), ["Stopped: RE_1"], "{}", fact(&flow));
    for _ in 0..2 {
        flow.go();
        assert_eq!(stopped(&flow, 1), first);
        assert_eq!(stops(&flow), ["Stopped: RE_1"], "{}", fact(&flow));
    }
}

#[test]
fn after_the_word_of_the_person_the_run_tries_one_more_time() {
    let mut flow = removed();
    next_end(&flow, "merge");
    go_at(&mut flow, "merge");
    complete(&flow, 2);
}

/// The yes at `approval` stays the last answer, for the same commit.
#[test]
fn the_new_try_starts_no_second_pr_question() {
    let mut flow = removed();
    let sha = flow.pushed();
    next_end(&flow, "merge");
    go_at(&mut flow, "merge");
    complete(&flow, 2);
    assert_eq!(flow.pushed(), sha);
    // These are the steps after the last answer at `approval`.
    let steps = flow.after_yes();
    let names: Vec<&str> = steps.iter().map(|(name, _)| name.as_str()).collect();
    let want = [
        "same_master",
        "merge",
        "wait_for_merge",
        "merge",
        "wait_for_merge",
    ];
    assert!(names.starts_with(&want), "{names:?}");
}

#[test]
fn a_second_removal_gives_its_own_reason_and_needs_a_new_word() {
    let mut flow = removed();
    next_end(&flow, "remove");
    flow.put("reason", "a second cause");
    go_at(&mut flow, "merge");
    for _ in 0..2 {
        let error = stopped(&flow, 2);
        assert!(error.contains("a second cause"), "{error}");
        assert!(!error.contains(REASON), "{error}");
        flow.go();
    }
    next_end(&flow, "merge");
    go_at(&mut flow, "merge");
    complete(&flow, 3);
}

#[test]
fn the_new_try_keeps_the_approved_target() {
    let mut flow = removed();
    next_end(&flow, "merge");
    flow.put("base", "release");
    go_at(&mut flow, "merge");
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.contains("release"), "{error}");
    assert_eq!(flow.merge_calls(), 1);
    flow.wrote_nothing();
}

#[test]
fn the_new_try_keeps_the_approved_commit() {
    let mut flow = removed();
    next_end(&flow, "merge");
    flow.put("head", &"0".repeat(40));
    go_at(&mut flow, "merge");
    flow.stopped_at("same_master");
    assert_eq!(flow.merge_calls(), 1);
    flow.wrote_nothing();
}

/// A person can put the PR into the queue on GitHub after the stop.
#[test]
fn a_pr_that_is_in_the_queue_again_only_waits() {
    let mut flow = removed();
    next_end(&flow, "merge");
    flow.put("in-queue", &clock(&flow).to_string());
    flow.go();
    complete(&flow, 1);
}

// ---------------------------------------------------------------------
// A restart starts no second merge
// ---------------------------------------------------------------------

#[test]
fn a_restart_with_the_pr_in_the_queue_starts_no_second_merge() {
    for step in ["merge", "wait_for_merge"] {
        let mut flow = queued("merge", 90);
        assert!(flow.alone("merge"), "{}", flow.run.state.note);
        go_at(&mut flow, step);
        complete(&flow, 1);
    }
}

#[test]
fn a_pr_that_a_person_put_into_the_queue_gets_no_merge() {
    let mut flow = put_by_a_person("merge");
    flow.yes();
    complete(&flow, 0);
}

/// The file of an entry has the last removal from before it and the entry
/// time. An entry with a different PR head gives no such time.
#[test]
fn merge_writes_the_entry_of_the_approved_commit() {
    let mut flow = put_by_a_person("merge");
    flow.put("events", "1 0");
    flow.put("reason-1", "an earlier cause");
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    let text = fact(&flow);
    let start = format!("Commit: {}\nBefore: RE_1\n", flow.pushed());
    assert!(text.starts_with(&start), "{text}");
    let want = ["Entered: 2027-01-15T08:00:00Z"];
    assert_eq!(entries(&flow), want, "{text}");
    go_at(&mut flow, "wait_for_merge");
    complete(&flow, 0);

    let mut other = put_by_a_person("merge");
    other.put("api-head", &"1".repeat(40));
    other.alone("merge");
    let none: [String; 0] = [];
    assert_eq!(entries(&other), none, "{}", fact(&other));
}

/// The PR went out of the queue, and GitHub gives no removal. Only the line
/// `Entered:` shows that the PR was in the queue.
#[test]
fn a_restart_at_merge_after_an_entry_with_no_event_starts_no_merge() {
    let mut flow = put_by_a_person("remove");
    flow.put("no-event", "on");
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("clock", "100");
    go_at(&mut flow, "merge");
    let error = stopped(&flow, 0);
    tells(&error, NO_REASON);
}

#[test]
fn an_error_of_a_merge_that_github_put_into_the_queue_merges_one_time() {
    let mut flow = queued("merge", 90);
    flow.put("late-error", "HTTP 502: Bad Gateway");
    flow.yes();
    flow.stopped_at("merge");
    assert_eq!(flow.merge_calls(), 1);
    flow.go();
    complete(&flow, 1);
}

/// A kill stopped the run at `merge`. GitHub removed the PR before the
/// restart, so no read of the run saw the PR in the queue.
#[test]
fn a_restart_at_merge_after_a_removal_starts_no_second_merge() {
    let mut flow = queued("remove", 90);
    flow.put("reason", REASON);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("clock", "100");
    go_at(&mut flow, "merge");
    let error = stopped(&flow, 1);
    assert!(error.contains(REASON), "{error}");
    // The note told the person the next step. It works from here too.
    next_end(&flow, "merge");
    go_at(&mut flow, "merge");
    complete(&flow, 2);
}

/// The file tells of an entry, but not of the approved commit. So the run
/// did not start this merge before.
#[test]
fn a_fact_of_a_different_commit_does_not_stop_the_merge() {
    let mut flow = queued("merge", 90);
    other_fact(&flow);
    flow.yes();
    complete(&flow, 1);
    let first = format!("Commit: {}\n", flow.pushed());
    assert!(fact(&flow).starts_with(&first), "{}", fact(&flow));
}

/// With such a file, the wait does not read the queue.
#[test]
fn a_fact_of_a_different_commit_keeps_the_usual_wait() {
    let mut flow = queued("remove", 90);
    flow.put("reason", REASON);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    let text = other_fact(&flow);
    go_at(&mut flow, "wait_for_merge");
    let error = stopped(&flow, 1);
    assert!(error.contains("60 minutes"), "{error}");
    assert!(!error.contains(REASON), "{error}");
    assert_eq!(fact(&flow), text);
}

/// The run keeps its fact before the merge. With no such file, a restart
/// cannot know what the run did.
#[test]
fn with_no_write_of_the_fact_nothing_merges() {
    let mut flow = queued("merge", 90);
    let tool = flow.tool("mv", NO_MV);
    flow.yes();
    flow.stopped_at("merge");
    let error = flow.error();
    assert!(error.contains("merge-queue"), "{error}");
    assert_eq!(flow.merge_calls(), 0);
    fs::remove_file(tool).unwrap();
    flow.go();
    complete(&flow, 1);
}

/// The wait cannot write the line `Entered:`.
#[test]
fn with_no_write_of_the_entry_the_wait_stops() {
    let mut flow = queued("merge", 90);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    let tool = flow.tool("mv", NO_MV);
    go_at(&mut flow, "wait_for_merge");
    let error = stopped(&flow, 1);
    assert!(error.contains("merge-queue"), "{error}");
    assert!(clock(&flow) < 60, "{}", clock(&flow));
    fs::remove_file(tool).unwrap();
    flow.go();
    complete(&flow, 1);
}

/// The file has the line `Entered:`. The wait cannot write `Stopped:`.
#[test]
fn with_no_write_of_the_stop_the_error_names_the_file() {
    let mut flow = put_by_a_person("remove");
    flow.put("reason", REASON);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("clock", "100");
    let tool = flow.tool("mv", NO_MV);
    go_at(&mut flow, "wait_for_merge");
    let error = stopped(&flow, 0);
    assert!(error.contains("merge-queue"), "{error}");
    fs::remove_file(tool).unwrap();
    flow.go();
    let error = stopped(&flow, 0);
    tells(&error, REASON);
    assert_eq!(stops(&flow), ["Stopped: RE_1"], "{}", fact(&flow));
}

// ---------------------------------------------------------------------
// No answer of GitHub, and no queue
// ---------------------------------------------------------------------

#[test]
fn with_no_answer_about_the_queue_the_wait_reads_again() {
    for name in ["api-errors", "api-empty", "api-odd"] {
        let mut flow = queued("merge", 200);
        assert!(flow.alone("merge"), "{}", flow.run.state.note);
        flow.put(name, "3");
        go_at(&mut flow, "wait_for_merge");
        complete(&flow, 1);
    }
}

/// The PR is out of the queue. The next read of the PR gives an error, no
/// output or an unknown status. That is no proof of an open PR.
#[test]
fn with_no_answer_of_the_second_read_the_wait_reads_again() {
    for name in ["second-errors", "second-empty", "second-odd"] {
        let mut flow = queued("remove", 90);
        flow.put("reason", REASON);
        flow.put(name, "1");
        flow.yes();
        let error = stopped(&flow, 1);
        assert!(error.contains(REASON), "{name}: {error}");
        let time = clock(&flow);
        assert!((120..LIMIT).contains(&time), "{name}: {time}");
        // GitHub shows the merge only after that read.
        let mut merged = queued("merge", 90);
        merged.put("lag", "2");
        merged.put(name, "1");
        merged.yes();
        complete(&merged, 1);
    }
}

#[test]
fn with_no_answer_up_to_the_time_limit_the_run_stops() {
    let mut flow = queued("remove", 90);
    flow.put("reason", REASON);
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    flow.put("api-errors", "100000");
    go_at(&mut flow, "wait_for_merge");
    let error = stopped(&flow, 1);
    assert!(error.contains("60 minutes"), "{error}");
    assert!(error.contains("HTTP 502"), "{error}");
    assert!(clock(&flow) >= LIMIT, "{}", clock(&flow));
}

#[test]
fn with_no_answer_before_the_merge_nothing_merges() {
    for name in ["api-errors", "api-empty", "api-odd"] {
        let mut flow = queued("merge", 90);
        flow.put(name, "1");
        flow.yes();
        flow.stopped_at("merge");
        let error = flow.error();
        let start = error.starts_with("Step merge: Error:");
        assert!(start, "{name}: {error}");
        assert_eq!(flow.merge_calls(), 0, "{name}");
        flow.go();
        complete(&flow, 1);
    }
}

#[test]
fn a_project_with_no_queue_keeps_the_usual_path() {
    let mut flow = Flow::at_approval();
    flow.put("left", "2");
    flow.yes();
    complete(&flow, 1);
    let calls = flow.data("calls");
    let (before, after) = calls.split_once("pr merge").unwrap();
    // The run reads the setting before the merge, and no queue after it.
    assert!(before.contains("api graphql"), "{calls}");
    assert!(!after.contains("api graphql"), "{calls}");
    assert_eq!(fact(&flow), "");
}
