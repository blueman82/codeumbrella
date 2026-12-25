//! Tests of the step `wait_for_merge`. It reads the PR until GitHub reports
//! the merge. The clock, `sleep` and `gh` are simulated, so no test waits.
//! The helper `Flow` is in `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::merge_head::Flow;

/// The time limit of the step in seconds.
const LIMIT: u64 = 3600;

/// The time after the limit in which the step must stop.
const SLACK: u64 = 120;

/// The seconds of the simulated clock.
fn clock(flow: &Flow) -> u64 {
    flow.data("clock").trim().parse().unwrap_or(0)
}

/// How many times the step read the open PR after the merge.
fn views(flow: &Flow) -> usize {
    flow.data("views").lines().count()
}

/// Checks a run that stopped at `wait_for_merge` with one merge. It wrote
/// no lesson and no follow-up task. Gives the error text.
fn stopped(flow: &Flow) -> String {
    flow.stopped_at("wait_for_merge");
    flow.wrote_nothing();
    assert_eq!(flow.merge_calls(), 1);
    let steps = flow.after_yes();
    let last = steps.last().cloned();
    assert_eq!(last, Some(("wait_for_merge".to_owned(), false)));
    flow.error()
}

#[test]
fn the_step_waits_while_the_queue_has_the_pr() {
    let mut flow = Flow::at_approval();
    flow.put("left", "2");
    flow.yes();
    // The PR was `OPEN` two times. The third read gave `MERGED`.
    assert_eq!(views(&flow), 3);
    assert!(clock(&flow) > 0, "the step did not wait");
    flow.done_with_lessons();
    assert_eq!(flow.merges(), [flow.pushed()]);
}

#[test]
fn a_closed_pr_stops_the_run() {
    let mut flow = Flow::at_approval();
    flow.put("left", "1");
    flow.put("end", "CLOSED");
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("CLOSED"), "{error}");
    assert_eq!(views(&flow), 2);
}

#[test]
fn a_merge_of_a_different_commit_stops_the_run() {
    let mut flow = Flow::at_approval();
    let other = "1".repeat(40);
    flow.put("end-head", &other);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(&other), "{error}");
    assert!(error.contains(&flow.pushed()), "{error}");
}

#[test]
fn a_changed_head_of_an_open_pr_stops_the_run() {
    let mut flow = Flow::at_approval();
    let other = flow.stranger("stranger.txt", "x\n");
    flow.put("left", "5");
    flow.put("swap-open", &other);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(&other), "{error}");
    assert!(error.contains(&flow.pushed()), "{error}");
    // One changed head is sufficient.
    assert_eq!(views(&flow), 1);
}

#[test]
fn an_error_of_gh_is_not_a_merge_and_the_step_tries_again() {
    let mut flow = Flow::at_approval();
    flow.put("errors", "3");
    flow.yes();
    assert_eq!(views(&flow), 4);
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), 1);
}

#[test]
fn output_that_the_step_does_not_know_is_not_a_merge() {
    for name in ["odd", "empty"] {
        let mut flow = Flow::at_approval();
        flow.put(name, "2");
        flow.yes();
        // Two reads gave no known status. The third read gave `MERGED`.
        assert_eq!(views(&flow), 3, "{name}: {}", flow.run.state.note);
        flow.done_with_lessons();
        assert_eq!(flow.merge_calls(), 1, "{name}");
    }
}

#[test]
fn unknown_output_up_to_the_time_limit_stops_the_run() {
    for name in ["odd", "empty"] {
        let mut flow = Flow::at_approval();
        flow.put(name, "100000");
        flow.yes();
        let error = stopped(&flow);
        assert!(error.contains("60 minutes"), "{name}: {error}");
    }
}

#[test]
fn a_merge_before_the_time_limit_is_good() {
    let mut flow = Flow::at_approval();
    flow.put("at", "3400");
    flow.yes();
    flow.done_with_lessons();
    let time = clock(&flow);
    assert!((3400..=LIMIT).contains(&time), "{time}");
}

#[test]
fn at_the_time_limit_the_run_stops_and_a_new_try_only_waits() {
    let mut flow = Flow::at_approval();
    flow.put("end", "OPEN");
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("60 minutes"), "{error}");
    assert!(error.contains("OPEN"), "{error}");
    let time = clock(&flow);
    let good = LIMIT - SLACK..=LIMIT + SLACK;
    assert!(good.contains(&time), "{time}");
    // The next try gets its own 60 minutes, and it starts no merge.
    flow.go();
    stopped(&flow);
    let more = clock(&flow) - time;
    assert!(good.contains(&more), "{more}");
    // GitHub merges the PR, and the next try ends the run.
    flow.remove("end");
    flow.go();
    flow.done_with_lessons();
    assert_eq!(flow.merge_calls(), 1);
    assert_eq!(flow.merges(), [flow.pushed()]);
}

/// The status text shows 300 characters of a note. So the errors of `gh` do
/// not hide the cause of the stop.
#[test]
fn errors_of_gh_up_to_the_time_limit_stop_the_run_with_a_clear_note() {
    let mut flow = Flow::at_approval();
    flow.put("errors", "100000");
    flow.yes();
    let error = stopped(&flow);
    let shown: String = error.chars().take(300).collect();
    assert!(shown.contains("60 minutes"), "{error}");
    assert!(shown.contains("HTTP 502"), "{error}");
    assert_eq!(error.matches("HTTP 502").count(), 1, "{error}");
}

#[test]
fn with_no_file_pushed_the_step_stops_and_reads_no_pr() {
    let mut flow = Flow::at_approval();
    flow.put("end", "OPEN");
    flow.yes();
    stopped(&flow);
    let before = views(&flow);
    std::fs::remove_file(flow.run.dir.join("pushed")).unwrap();
    flow.go();
    let error = stopped(&flow);
    assert!(error.contains("pushed"), "{error}");
    assert_eq!(views(&flow), before);
}

/// `echo` of `sh` changes such text into control characters, or cuts it.
#[test]
fn a_backslash_in_the_reason_of_the_queue_stays_as_it_is() {
    let reason = r"bad check \033[31m a\nb \c the end";
    let mut flow = Flow::at_approval();
    flow.put("queue", "on");
    flow.put("fate", "remove");
    flow.put("leaves", "90");
    flow.put("reason", reason);
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains(reason), "{error:?}");
}
