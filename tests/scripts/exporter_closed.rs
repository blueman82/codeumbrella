//! Tests of the end of a stop after `codeumbrella clean`, in the table `stops`
//! of `scripts/metrics-exporter`. A cleaned run can go on after a `resume`.
//! The last test is about the table `waits`. The tests start the script in the
//! temp folder. No worker and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

/// The id of the run of each test.
const ID: &str = "run-1764583200-0001";

/// Prints each row of the query `$2` as one JSON array.
const QUERY: &str = r"
import json, sqlite3, sys
con = sqlite3.connect(sys.argv[1])
print(json.dumps([list(row) for row in con.execute(sys.argv[2])]))
";

/// The end of each stop.
const STOPS: &str = r#"SELECT ended, how, "by" FROM stops ORDER BY stopped"#;

/// The count of the waits for the person.
const WAITS: &str = "SELECT count(*) FROM waits";

/// The time of the event `n`. The first event has the number 1.
fn at(n: usize) -> String {
    format!("2025-12-01T10:{n}0:00Z")
}

/// The file `events.jsonl`. Each event has a name and its `by`, or an empty
/// text for no `by`.
fn lines(events: &[(&str, &str)]) -> String {
    let mut text = String::new();
    for (k, (name, by)) in events.iter().enumerate() {
        let n = k + 1;
        let mut event = json!({"seq": n, "time": at(n), "event": name});
        if *name == "stopped" {
            event["step"] = json!("build");
            event["why"] = json!("problem");
        }
        if ["asked", "answered"].contains(name) {
            event["step"] = json!("approval");
        }
        if !by.is_empty() {
            event["by"] = json!(by);
        }
        text.push_str(&event.to_string());
        text.push('\n');
    }
    text
}

/// Starts a command that must end good.
fn good(command: &mut Command) -> Output {
    let out = command.output().expect("start python3");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    out
}

/// Starts the exporter for one run with these events. It gives `ended`, `how`
/// and `by` of each stop.
fn stops(events: &[(&str, &str)]) -> Value {
    rows(events, STOPS)
}

/// Starts the exporter for one run with these events. It gives the rows of
/// the query `sql`.
fn rows(events: &[(&str, &str)], sql: &str) -> Value {
    let dir = common::temp_folder("exporter-closed");
    let project = dir.join("project");
    let run = project.join(".codeumbrella/runs").join(ID);
    fs::create_dir_all(&run).unwrap();
    let state = json!({
        "task": "Purpose: A task.\n", "tool": "claude", "status": "Stopped",
        "at": "build", "note": "", "since": "", "starts": 1,
    });
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    fs::write(run.join("events.jsonl"), lines(events)).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let db = dir.join("metrics.db");
    let mut exporter = Command::new("python3");
    exporter.args(["-I", "-B"]);
    exporter.arg(root.join("scripts/metrics-exporter"));
    exporter.args(["--once", "--no-notify", "--db"]).arg(&db);
    exporter.arg("--project").arg(&project);
    exporter.env("HOME", dir.join("home"));
    exporter.env("XDG_CONFIG_HOME", dir.join("config"));
    exporter.env("XDG_DATA_HOME", dir.join("data"));
    good(&mut exporter);
    let mut query = Command::new("python3");
    query.args(["-I", "-c", QUERY]).arg(&db).arg(sql);
    let out = good(&mut query);
    serde_json::from_slice(&out.stdout).expect("JSON")
}

#[test]
fn a_resume_after_a_clean_ends_the_stop() {
    for by in ["person", "chat", "inspector", "goal"] {
        let events = [("stopped", ""), ("closed", "clean"), ("resumed", by)];
        let want = json!([[at(3), "resumed", by]]);
        assert_eq!(stops(&events), want, "{by}");
    }
}

/// The first event that starts the task again ends the stop.
#[test]
fn the_first_start_after_a_clean_ends_the_stop() {
    let resumed = ("resumed", "person");
    let requeued = ("requeued", "");
    let start = [("stopped", ""), ("closed", "clean")];
    let events = [start[0], start[1], resumed, requeued];
    assert_eq!(stops(&events), json!([[at(3), "resumed", "person"]]));
    let events = [start[0], start[1], requeued, resumed];
    assert_eq!(stops(&events), json!([[at(3), "requeued", null]]));
}

#[test]
fn each_stop_of_a_cleaned_run_gets_its_own_end() {
    let stopped = ("stopped", "");
    let closed = ("closed", "clean");
    let resumed = ("resumed", "person");
    let events = [stopped, closed, resumed, stopped, closed];
    let first = json!([at(3), "resumed", "person"]);
    let second = json!([at(5), "closed", "clean"]);
    assert_eq!(stops(&events), json!([first, second]));
}

/// This test is good before the work too. It is a guard of today.
#[test]
fn a_cleaned_run_that_did_not_go_on_stays_closed_by_clean() {
    let events = [("stopped", ""), ("closed", "clean")];
    assert_eq!(stops(&events), json!([[at(2), "closed", "clean"]]));
}

/// An event with no `by` is an answer that the run waited for.
#[test]
fn an_answer_of_the_machine_checks_is_no_wait_for_the_person() {
    for (by, count) in [("", 1), ("goal", 0), ("machine_checks", 0)] {
        let events = [("asked", ""), ("answered", by)];
        assert_eq!(rows(&events, WAITS), json!([[count]]), "{by}");
    }
}
