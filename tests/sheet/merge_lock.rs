//! Tests of the lock of the merge. Only one run of a project examines the
//! base, merges and waits for GitHub at a time. The clock, `sleep` and `gh`
//! are simulated, so no test waits. The helper `Flow` is in `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::approved_tests::git;
use crate::common;
use crate::merge_checks::{base, clock, lock, lock_text, merged, ready, stopped, waits};
use crate::merge_head::Flow;

use std::path::Path;
use std::process::Command;
use std::sync::Barrier;
use std::time::{Duration, SystemTime};
use std::{env, fs, thread};

/// The longest wait for the lock of a working run, in seconds.
const LONGEST: u64 = 7200;

/// The time in which a step must stop at a lock that no run uses.
const SOON: u64 = 120;

/// The time after a limit in which the step must stop.
const SLACK: u64 = 120;

/// The lock text of the other run.
const OTHER: &str = "run-2\n";

/// A simulated `sleep`. At the time 300, the other run ends and its lock goes
/// away. The file `then` gets the calls of `gh` up to that time.
const SLEEP: &str = r#"#!/bin/sh
d=$CU_DATA
c=$(cat "$d/clock" 2>/dev/null || echo 0)
c=$((c + ${1%s}))
echo "$c" > "$d/clock"
if [ "$c" -ge 300 ] && [ -f "$d/held" ]; then
  cat "$d/calls" > "$d/then"
  rm "$d/held" "$CU_PROJECT/.codeumbrella/merge.lock"
fi
"#;

/// A simulated `sleep` for two runs at the same time. Each run has its own
/// clock. The steps of the clock are large, so a wait ends after some looks.
const OWN_SLEEP: &str = r#"#!/bin/sh
c=$(cat "$CU_DATA/clock-$WHO" 2>/dev/null || echo 0)
echo $((c + 1000)) > "$CU_DATA/clock-$WHO"
"#;

/// The simulated `date` for the clock of `OWN_SLEEP`.
const OWN_DATE: &str = r#"#!/bin/sh
[ "$*" = "+%s" ] || exec /bin/date "$@"
c=$(cat "$CU_DATA/clock-$WHO" 2>/dev/null || echo 0)
echo $((1800000000 + c))
"#;

/// Gives a run this status and a new heartbeat.
fn set_run(flow: &Flow, id: &str, status: &str) {
    let dir = flow.home().join("runs").join(id);
    fs::create_dir_all(&dir).unwrap();
    let state = format!(r#"{{"task": "t", "status": "{status}"}}"#);
    fs::write(dir.join("state.json"), state).unwrap();
    fs::write(dir.join("alive"), "").unwrap();
}

/// Makes the run folder of the other run, with this status.
fn other_run(flow: &Flow, status: &str) {
    set_run(flow, "run-2", status);
}

/// Makes the heartbeat of the other run one hour old.
fn old_heartbeat(flow: &Flow) {
    let path = flow.home().join("runs/run-2/alive");
    let file = fs::File::options().write(true).open(path).unwrap();
    let hour = Duration::from_secs(3600);
    file.set_modified(SystemTime::now() - hour).unwrap();
}

/// Checks the note of a stop at a lock, and that the lock stays.
fn told(flow: &Flow, error: &str, text: &str) {
    for word in [".codeumbrella/merge.lock", "resume"] {
        assert!(error.contains(word), "{word}: {error}");
    }
    assert_eq!(lock_text(flow).as_deref(), Some(text), "{error}");
}

/// Checks that this run had the lock when it started the merge.
fn had_the_lock(flow: &Flow) {
    let text = flow.data("lock-text");
    let first = text.split_whitespace().next();
    assert_eq!(first, Some("run-1"), "{text:?}");
}

// ---------------------------------------------------------------------
// The lock of this run
// ---------------------------------------------------------------------

#[test]
fn the_run_has_the_lock_from_the_merge_to_the_answer_of_github() {
    let mut flow = ready();
    flow.put("left", "2");
    flow.yes();
    merged(&flow);
    had_the_lock(&flow);
    assert_eq!(flow.data("unlocked"), "", "a read with no lock");
}

#[test]
fn a_lock_of_the_same_run_does_not_stop_it() {
    let mut flow = ready();
    fs::write(lock(&flow), "run-1\n").unwrap();
    flow.yes();
    merged(&flow);
    assert_eq!(clock(&flow), 0);
}

#[test]
fn the_lock_goes_away_when_the_end_is_known() {
    let other = "1".repeat(40);
    let ends = [
        ("title", "", "merge"),
        ("base", "release", "merge"),
        ("end", "CLOSED", "wait_for_merge"),
        ("end-head", other.as_str(), "wait_for_merge"),
        ("end-base", "release", "wait_for_merge"),
    ];
    for (name, text, step) in ends {
        let mut flow = ready();
        flow.put(name, text);
        flow.yes();
        flow.stopped_at(step);
        if step == "wait_for_merge" {
            had_the_lock(&flow);
        }
        assert_eq!(lock_text(&flow), None, "{name}: {}", flow.error());
    }
}

#[test]
fn the_lock_goes_away_after_a_removal_from_the_queue() {
    let mut flow = ready();
    flow.put("queue", "on");
    flow.put("fate", "remove");
    flow.put("leaves", "90");
    flow.yes();
    flow.stopped_at("wait_for_merge");
    had_the_lock(&flow);
    assert_eq!(lock_text(&flow), None, "{}", flow.error());
}

/// GitHub refused the merge, and the PR is not in a queue. So this run holds
/// no lock after the stop, and a later run does not stop.
#[test]
fn a_refused_merge_gives_the_lock_back() {
    for queue in [false, true] {
        let mut flow = ready();
        if queue {
            flow.put("queue", "on");
        }
        let text = "the base branch policy prohibits the merge";
        flow.put("refuse", text);
        flow.yes();
        flow.stopped_at("merge");
        let error = flow.error();
        assert!(error.contains(text), "{error}");
        had_the_lock(&flow);
        assert_eq!(lock_text(&flow), None, "queue {queue}: {error}");
        // The cause is gone, so the next try merges.
        flow.remove("refuse");
        flow.go();
        flow.done_with_lessons();
        assert_eq!(flow.merges(), [flow.pushed()]);
        assert_eq!(lock_text(&flow), None);
    }
}

/// GitHub can merge the PR after the stop. So a different run must not merge
/// at this time. First, the PR stays open after a good merge command. Second,
/// GitHub gives no answer after an error. Third, the PR is in the queue after
/// an error.
#[test]
fn the_lock_stays_while_the_end_is_not_known() {
    let text = "HTTP 502: Bad Gateway";
    let open = [("end", "OPEN"), ("left", "0")];
    let silent = [("refuse", text), ("break-later", text)];
    let queued = [("late-error", text), ("queue", "on")];
    let cases = [
        (open, "wait_for_merge", "end"),
        (silent, "merge", "refuse broken"),
        (queued, "merge", "late-error"),
    ];
    for (files, step, gone) in cases {
        let mut flow = ready();
        for (name, text) in files {
            flow.put(name, text);
        }
        flow.yes();
        flow.stopped_at(step);
        let text = lock_text(&flow).unwrap_or_default();
        let first = text.split_whitespace().next();
        assert_eq!(first, Some("run-1"), "{files:?}: {}", flow.error());
        // The same run goes on with its lock.
        for name in gone.split(' ') {
            flow.remove(name);
        }
        flow.go();
        flow.done_with_lessons();
        assert_eq!(flow.merges(), [flow.pushed()], "{files:?}");
        assert_eq!(lock_text(&flow), None, "{files:?}");
    }
}

// ---------------------------------------------------------------------
// Two runs at the same time
// ---------------------------------------------------------------------

/// The commands of the step `merge` for the run `id`.
fn merge_commands(id: &str) -> Vec<Vec<String>> {
    let graph = common::default_sheet();
    let step = graph.step("merge").unwrap();
    let mut all = Vec::new();
    for words in &step.run {
        let words = words.iter().map(|w| w.replace("{run}", id));
        all.push(words.collect());
    }
    all
}

/// Waits for the other run, and then runs the step `merge` of the run `id`.
/// Gives the result and the error text.
fn merge_now(dir: &Path, id: &str, gate: &Barrier) -> (bool, String) {
    let old = env::var("PATH").unwrap();
    let path = format!("{}:{old}", dir.join("bin").display());
    let commands = merge_commands(id);
    gate.wait();
    for words in commands {
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(dir.join("project"));
        command.env("PATH", &path).env("WHO", id);
        command.env("CU_PROJECT", dir.join("project"));
        command.env("CU_DATA", dir.join("data"));
        command.env("CU_SERVER", dir.join("server.git"));
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        let out = command.output().unwrap();
        if !out.status.success() {
            let error = String::from_utf8_lossy(&out.stderr);
            return (false, error.into_owned());
        }
    }
    (true, String::new())
}

/// The two runs start `merge` at the same moment. A good `merge` keeps the
/// lock, so the other run must come to the end of its wait.
#[test]
fn only_one_of_two_runs_at_the_same_time_gets_the_lock() {
    let flow = ready();
    flow.tool("sleep", OWN_SLEEP);
    flow.tool("date", OWN_DATE);
    let ids = ["run-1", "run-2"];
    let runs = flow.home().join("runs");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(runs.join(ids[0]))
        .arg(runs.join(ids[1]))
        .status();
    assert!(copied.unwrap().success());
    let clean = runs.join("run-2/clean");
    let name = "refs/heads/codeumbrella/run-2";
    git(&clean, &["update-ref", name, &flow.pushed()]);
    let dir = base(&flow);
    for round in 0..5 {
        for id in ids {
            set_run(&flow, id, "Running");
        }
        let gate = Barrier::new(2);
        let (dir, gate) = (dir.as_path(), &gate);
        let results = thread::scope(|scope| {
            let started = ids.map(|id| scope.spawn(move || merge_now(dir, id, gate)));
            started.map(|run| run.join().unwrap())
        });
        let good = results.iter().filter(|(ok, _)| *ok).count();
        assert_eq!(good, 1, "round {round}: {results:?}");
        let first = usize::from(!results[0].0);
        let error = &results[1 - first].1;
        let status = format!("codeumbrella status {}", ids[first]);
        for word in [".codeumbrella/merge.lock", &status] {
            assert!(error.contains(word), "round {round}: {word}: {error}");
        }
        let text = lock_text(&flow).unwrap_or_default();
        let holder = text.split_whitespace().next();
        assert_eq!(holder, Some(ids[first]), "round {round}");
        assert_eq!(flow.merge_calls(), 1, "round {round}");
        // The next round starts with an open PR and no lock.
        fs::remove_file(lock(&flow)).unwrap();
        for name in ["calls", "merges", "asked"] {
            flow.remove(name);
        }
        for id in ids {
            fs::remove_file(dir.join("data").join(format!("clock-{id}"))).ok();
        }
    }
}

// ---------------------------------------------------------------------
// The lock of a different run
// ---------------------------------------------------------------------

#[test]
fn the_run_waits_for_a_working_run_and_then_merges() {
    let mut flow = ready();
    flow.tool("sleep", SLEEP);
    other_run(&flow, "Running");
    fs::write(lock(&flow), OTHER).unwrap();
    flow.put("held", "on");
    flow.yes();
    merged(&flow);
    assert!(clock(&flow) >= 300, "{}", clock(&flow));
    let then = flow.data("then");
    assert!(!then.is_empty(), "the other run did not end");
    assert!(!then.contains("pr merge"), "{then}");
}

#[test]
fn the_wait_for_a_working_run_has_a_limit() {
    let mut flow = ready();
    other_run(&flow, "Running");
    fs::write(lock(&flow), OTHER).unwrap();
    flow.yes();
    let error = stopped(&flow);
    told(&flow, &error, OTHER);
    assert!(error.contains("codeumbrella status run-2"), "{error}");
    let good = LONGEST - SLACK..=LONGEST + SLACK;
    assert!(good.contains(&clock(&flow)), "{}", clock(&flow));
}

/// The other run stopped, waits for an answer, or got a sudden stop.
#[test]
fn a_lock_of_a_run_that_does_not_work_stops_the_run() {
    for kind in ["Stopped", "Waiting", "Done", "no heartbeat", "no run"] {
        let mut flow = ready();
        match kind {
            "no run" => {}
            "no heartbeat" => {
                other_run(&flow, "Running");
                old_heartbeat(&flow);
            }
            status => other_run(&flow, status),
        }
        fs::write(lock(&flow), OTHER).unwrap();
        flow.yes();
        let error = stopped(&flow);
        told(&flow, &error, OTHER);
        let status = "codeumbrella status run-2";
        assert!(error.contains(status), "{kind}: {error}");
        assert!(clock(&flow) <= SOON, "{kind}: {}", clock(&flow));
        // The person looked, and removed the lock.
        fs::remove_file(lock(&flow)).unwrap();
        flow.go();
        merged(&flow);
    }
}

/// The text of a lock is data. The step runs no part of it.
#[test]
fn a_lock_with_no_run_id_stops_the_run() {
    let texts = ["", "\n", "../../x\n", "$(touch ran)\n", "run-2;x\n"];
    for text in texts {
        let mut flow = ready();
        fs::write(lock(&flow), text).unwrap();
        flow.yes();
        let error = stopped(&flow);
        told(&flow, &error, text);
        assert!(clock(&flow) <= SOON, "{text:?}: {}", clock(&flow));
        let ran = flow.home().with_file_name("ran");
        assert!(!ran.exists(), "the step ran a part of {text:?}");
    }
}

/// A person can start the run again at `wait_for_merge`.
#[test]
fn wait_for_merge_also_needs_the_lock() {
    let mut flow = ready();
    assert!(flow.alone("merge"), "{}", flow.run.state.note);
    other_run(&flow, "Stopped");
    fs::write(lock(&flow), OTHER).unwrap();
    flow.run.state.at = Some("wait_for_merge".to_owned());
    flow.go();
    flow.stopped_at("wait_for_merge");
    told(&flow, &flow.error(), OTHER);
    assert_eq!(flow.record(), None);
    fs::remove_file(lock(&flow)).unwrap();
    flow.go();
    merged(&flow);
}

// ---------------------------------------------------------------------
// The base under the lock
// ---------------------------------------------------------------------

/// Makes a new commit of master on the server. The branch does not move.
/// Gives the commit.
fn new_master(flow: &Flow) -> String {
    let from = base(flow).join("server.git").display().to_string();
    let copy = base(flow).join("newer");
    let to = copy.display().to_string();
    git(&base(flow), &["clone", "--quiet", &from, &to]);
    fs::write(copy.join("newer.txt"), "x\n").unwrap();
    git(&copy, &["add", "-A"]);
    git(&copy, &["commit", "--quiet", "-m", "newer"]);
    let words = ["push", "--quiet", "origin", "HEAD:refs/keep/newer"];
    git(&copy, &words);
    git(&copy, &["rev-parse", "HEAD"])
}

/// Checks that the pushed commit has this commit of master.
fn has_master(flow: &Flow, master: &str) {
    let server = base(flow).join("server.git");
    let words = ["merge-base", "--is-ancestor", master, &flow.pushed()];
    git(&server, &words);
}

/// Log lines, as `after_yes` gives them.
fn lines(list: &[(&str, bool)]) -> Vec<(String, bool)> {
    let one = |(name, ok): &(&str, bool)| ((*name).to_owned(), *ok);
    list.iter().map(one).collect()
}

/// A different run merges after a good `same_master` of this run. The step
/// `merge` has the exit code 3 and gives the lock back. Then the run takes
/// the new master, and it gets the lock again for its merge.
#[test]
fn a_new_master_after_same_master_gets_into_the_commit_before_the_merge() {
    for moment in ["master-at-view", "master-at-checks"] {
        let mut flow = ready();
        let first = flow.pushed();
        let master = new_master(&flow);
        flow.put(moment, &master);
        flow.yes();
        merged(&flow);
        had_the_lock(&flow);
        let want = lines(&[
            ("same_master", true),
            ("merge", false),
            ("same_master", false),
            ("join_master", true),
            ("check_joined", true),
            ("wait_for_joined_checks", true),
            ("merge", true),
        ]);
        assert_eq!(flow.after_yes()[..7], want, "{moment}");
        assert_ne!(flow.pushed(), first, "{moment}");
        has_master(&flow, &master);
        // A different run can merge while the checker works.
        let seen = flow.joined();
        assert_eq!(seen.len(), 1, "{moment}");
        assert!(!seen[0].locked, "{moment}: the lock was there");
    }
}

/// As the test before, but the version script gives an error. So the run
/// goes to all checkers and to the question.
#[test]
fn a_new_master_after_same_master_and_a_bad_join_merge_nothing() {
    for moment in ["master-at-view", "master-at-checks"] {
        let mut flow = ready();
        flow.set_version("exit 1\n");
        let first = flow.pushed();
        let master = new_master(&flow);
        flow.put(moment, &master);
        flow.yes();
        waits(&flow);
        assert_eq!(flow.merge_calls(), 0, "{moment}");
        assert_eq!(lock_text(&flow), None, "{moment}");
        let want = lines(&[
            ("same_master", true),
            ("merge", false),
            ("same_master", false),
            ("join_master", false),
        ]);
        assert_eq!(flow.after_yes()[..4], want, "{moment}");
        // The new commit has the new master, and the next yes merges it.
        assert_ne!(flow.pushed(), first, "{moment}");
        has_master(&flow, &master);
        flow.yes();
        merged(&flow);
    }
}

/// The new commit also waits for the lock of a working run.
#[test]
fn after_a_merge_of_master_the_run_also_waits_for_the_lock() {
    let mut flow = ready();
    flow.tool("sleep", SLEEP);
    other_run(&flow, "Running");
    fs::write(lock(&flow), OTHER).unwrap();
    flow.put("held", "on");
    let first = flow.pushed();
    flow.new_master("other.txt", "other\n");
    flow.yes();
    merged(&flow);
    had_the_lock(&flow);
    assert_ne!(flow.pushed(), first);
    assert_eq!(flow.count("check_joined"), 1);
    assert!(clock(&flow) >= 300, "{}", clock(&flow));
    let then = flow.data("then");
    assert!(!then.is_empty(), "the other run did not end");
    assert!(!then.contains("pr merge"), "{then}");
}

#[test]
fn a_base_that_the_step_cannot_read_merges_nothing() {
    let mut flow = ready();
    flow.put("cut-net", "on");
    flow.yes();
    let error = stopped(&flow);
    assert!(error.contains("no network"), "{error}");
    assert_eq!(lock_text(&flow), None, "{error}");
    flow.remove("no-fetch");
    flow.go();
    merged(&flow);
}
