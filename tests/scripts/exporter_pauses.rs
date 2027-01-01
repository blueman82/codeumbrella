//! Tests of the waits for the computer in `scripts/metrics-exporter`: the
//! table `pauses`, the two metrics and the idle time. The tests start the
//! script with `python3 -I` in the temp folder. No worker, no network.
//!
//! A test fails if `python3` cannot run and the value `CI` is set.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The run of each test.
const RUN: &str = "run-1764583200-0001";

/// The waits of a stopped run. The first wait ends at the maximum. The second
/// wait comes from an earlier version, so it has no cause. A stop ends the
/// last wait.
const EVENTS: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T10:00:10Z","event":"waits","step":"build","why":"load","load":12.5,"limit":7.5}
{"seq":3,"time":"2025-12-01T10:02:10Z","event":"took_position","step":"build","why":"load","at_maximum":true}
{"seq":4,"time":"2025-12-01T10:10:00Z","event":"waits","step":"check_tests"}
{"seq":5,"time":"2025-12-01T10:11:30Z","event":"took_position","step":"check_tests"}
{"seq":6,"time":"2025-12-01T10:20:00Z","event":"waits","step":"check_tests","why":"position"}
{"seq":7,"time":"2025-12-01T10:20:30Z","event":"stopped","step":"check","why":"person_stop"}
"#;

/// The rows of the table `pauses` for `EVENTS`.
const ROWS: &str = r#"[
["build","load","2025-12-01T10:00:10Z","2025-12-01T10:02:10Z",120.0,1],
["check_tests","position","2025-12-01T10:10:00Z","2025-12-01T10:11:30Z",90.0,0],
["check_tests","position","2025-12-01T10:20:00Z","2025-12-01T10:20:30Z",30.0,0]]"#;

/// Each row is one wait from 10:00 with an end event on the next day at 10:00.
/// The row has the event, its `last_alive`, the end and the seconds. The end
/// is not before the start of the wait.
const ENDS: &str = r#"[
["repaired","2025-12-01T10:01:00Z","2025-12-01T10:01:00Z",60.0],
["repaired","2025-12-01T09:59:00Z","2025-12-01T10:00:00Z",0.0],
["repaired",null,"2025-12-02T10:00:00Z",86400.0],
["resumed",null,"2025-12-02T10:00:00Z",86400.0],
["closed",null,"2025-12-02T10:00:00Z",86400.0],
["done",null,"2025-12-02T10:00:00Z",86400.0]]"#;

/// Two parts of a fan that wait at the same time. The second ends first.
const PARTS: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"waits","step":"one","why":"load"}
{"seq":2,"time":"2025-12-01T10:00:00Z","event":"waits","step":"two","why":"load"}
{"seq":3,"time":"2025-12-01T10:01:00Z","event":"took_position","step":"two","why":"load"}
{"seq":4,"time":"2025-12-01T10:03:00Z","event":"took_position","step":"one","why":"load"}
{"seq":5,"time":"2025-12-01T10:05:00Z","event":"done"}
"#;

/// A simulated `osascript`. It writes each argument into `notices.txt`.
const NOTICE: &str = r#"#!/bin/sh
printf '%s\n' "$@" >> "$(dirname "$0")/notices.txt"
"#;

/// Prints the rows of a query, one JSON array for each row.
const QUERY: &str = r"
import json, sqlite3, sys
con = sqlite3.connect(sys.argv[1])
for row in con.execute(sys.argv[2]):
    print(json.dumps(list(row)))
";

/// Writes a clock step of 100 seconds. Its time is in the first wait of
/// `EVENTS`.
const CLOCK: &str = r"
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
row = ('2025-12-01T10:01:00Z', 100.0)
con.execute('INSERT INTO clock_steps VALUES (?, ?)', row)
con.commit()
";

/// True if `python3` with `sqlite3` cannot run here. With the value `CI` in
/// the environment, the test fails.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", "import sqlite3"]);
    let ok = py.output().is_ok_and(|o| o.status.success());
    let ci = env::var_os("CI").is_some();
    assert!(ok || !ci, "python3 with sqlite3 cannot run, and CI is set");
    if !ok {
        eprintln!("skipped: python3 cannot run here");
    }
    !ok
}

/// The standard output of a command with a good result.
fn good(out: &Output) -> String {
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The time `ago` seconds before this moment, as the factory writes it.
fn before(ago: i64) -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let secs = i64::try_from(secs.as_secs()).unwrap() - ago;
    let at = time::OffsetDateTime::from_unix_timestamp(secs).unwrap();
    let rfc = &time::format_description::well_known::Rfc3339;
    at.format(rfc).unwrap()
}

/// The project `rho` with one run in `dir`.
fn project(dir: &Path, status: &str, since: &str, events: &str) -> PathBuf {
    add_run(dir, RUN, status, since, events)
}

/// Adds the run `id` to the project `rho` in `dir`. Gives the project.
fn add_run(dir: &Path, id: &str, status: &str, since: &str, events: &str) -> PathBuf {
    let rho = dir.join("rho");
    let run = rho.join(".codeumbrella/runs").join(id);
    fs::create_dir_all(&run).unwrap();
    let state = json!({
        "task": "Purpose: Wait.\n", "tool": "claude", "status": status,
        "at": "build", "note": "", "since": since, "starts": 1
    });
    fs::write(run.join("state.json"), state.to_string()).unwrap();
    fs::write(run.join("events.jsonl"), events.trim_start()).unwrap();
    fs::write(run.join("alive"), "").unwrap();
    rho
}

/// One pass of the exporter with notices on. Gives the metrics.
fn pass(dir: &Path, project: &Path) -> String {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    common::put_tool(&bin, "osascript", NOTICE);
    let path = env::var("PATH").unwrap_or_default();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(root.join("scripts/metrics-exporter"));
    cmd.env("PATH", format!("{}:{path}", bin.display()));
    // With this locale, `sysctl` writes a comma in each number.
    cmd.env("LC_ALL", "de_DE.UTF-8");
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("data"));
    cmd.args(["--once", "--print-metrics", "--min-free-gb", "0"]);
    cmd.arg("--db").arg(dir.join("metrics.db"));
    cmd.arg("--project").arg(project);
    good(&cmd.output().unwrap())
}

/// The rows of `sql` in the database of `dir`.
fn rows(dir: &Path, sql: &str) -> Vec<Value> {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", QUERY]);
    py.arg(dir.join("metrics.db")).arg(sql);
    let text = good(&py.output().unwrap());
    let rows = text.lines().map(|l| serde_json::from_str(l).unwrap());
    rows.collect()
}

/// The value of the metric line that starts with `key` and a space.
fn value(text: &str, key: &str) -> f64 {
    let head = format!("{key} ");
    let line = text.lines().find_map(|l| l.strip_prefix(&head));
    let line = line.unwrap_or_else(|| panic!("no line {key}:\n{text}"));
    line.trim().parse().unwrap()
}

/// The metric of the waiting runs of `rho`. Its only label is the project.
fn paused(text: &str) -> f64 {
    value(text, r#"codeumbrella_runs_paused{project="rho"}"#)
}

/// The lines of the notices that the simulated `osascript` got.
fn notices(dir: &Path) -> String {
    fs::read_to_string(dir.join("bin/notices.txt")).unwrap_or_default()
}

#[test]
fn each_wait_for_the_computer_is_one_row_with_its_cause() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses");
    let text = pass(&dir, &project(&dir, "Stopped", "", EVENTS));
    let sql = "SELECT step, why, started, ended, seconds, at_maximum
        FROM pauses ORDER BY seq";
    let want: Value = serde_json::from_str(ROWS).unwrap();
    assert_eq!(Value::Array(rows(&dir, sql)), want);
    // The table `waits` has only the questions for the person.
    assert_eq!(rows(&dir, "SELECT count(*) FROM waits"), [json!([0])]);
    assert!(paused(&text).abs() < 0.001, "{text}");
}

/// The start of the second check is before the year 1. Only a damaged log or
/// a very wrong clock gives such a time.
#[test]
fn a_local_check_with_a_time_in_the_year_1_gives_no_row() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-year-1");
    let rho = project(&dir, "Done", "", "");
    let line = |seconds: i32, time: &str| {
        let summary = "Checks: 1 good, 0 bad, on this computer.";
        json!({"step": "show_github_checks", "summary": summary,
            "seconds": seconds, "time": time})
    };
    let good = line(8, "2026-01-01T10:00:00Z");
    let bad = line(5, "0001-01-01T00:00:00Z");
    let log = rho.join(".codeumbrella/runs").join(RUN).join("log.jsonl");
    fs::write(log, format!("{good}\n{bad}\n")).unwrap();
    pass(&dir, &rho);
    let sql = "SELECT seconds FROM test_runs";
    assert_eq!(rows(&dir, sql), [json!([8.0])]);
}

/// The first wait has 120 seconds on the clock. The clock step takes off 100.
#[test]
fn a_clock_step_in_a_wait_is_not_in_its_seconds() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-clock");
    let rho = project(&dir, "Stopped", "", EVENTS);
    pass(&dir, &rho);
    let mut py = Command::new("python3");
    py.args(["-I", "-c", CLOCK]).arg(dir.join("metrics.db"));
    good(&py.output().unwrap());
    pass(&dir, &rho);
    let sql = "SELECT seconds FROM pauses ORDER BY seq";
    let want = [json!([20.0]), json!([90.0]), json!([30.0])];
    assert_eq!(rows(&dir, sql), want);
}

#[test]
fn two_parts_of_a_fan_wait_at_the_same_time() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-fan");
    let rho = project(&dir, "Done", "", PARTS);
    let sql = "SELECT step, seconds FROM pauses ORDER BY step";
    let want = [json!(["one", 180.0]), json!(["two", 60.0])];
    // A second pass writes the same rows again.
    for _ in 0..2 {
        pass(&dir, &rho);
        assert_eq!(rows(&dir, sql), want);
    }
}

/// After a kill, the wait ends at the last sign of life of the run. It does
/// not end at the repair on the next day. The end event names the fan, and the
/// wait names its part.
#[test]
fn each_end_event_ends_the_wait_at_its_time() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-ends");
    let cases: Vec<[Value; 4]> = serde_json::from_str(ENDS).unwrap();
    let (mut rho, mut want) = (PathBuf::new(), Vec::new());
    for (n, [event, alive, ended, seconds]) in cases.into_iter().enumerate() {
        let first = json!({
            "seq": 1, "time": "2025-12-01T10:00:00Z", "event": "waits",
            "step": "check_tests", "why": "load"
        });
        let end = json!({
            "seq": 2, "time": "2025-12-02T10:00:00Z", "event": event,
            "step": "check", "last_alive": alive
        });
        let id = format!("run-1764583200-{n:04}");
        let events = format!("{first}\n{end}\n");
        rho = add_run(&dir, &id, "Stopped", "", &events);
        want.push(json!([event, ended, seconds]));
    }
    pass(&dir, &rho);
    let sql = "SELECT e.event, p.ended, p.seconds FROM pauses p
        JOIN events e ON e.run_id = p.run_id AND e.seq = 2
        ORDER BY p.run_id";
    assert_eq!(rows(&dir, sql), want);
}

#[test]
fn an_open_wait_of_a_stopped_run_has_no_end_and_no_seconds() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-no-end");
    let wait = json!({
        "seq": 1, "time": "2025-12-01T10:00:00Z", "event": "waits",
        "step": "build", "why": "load"
    });
    let rho = project(&dir, "Stopped", "", &format!("{wait}\n"));
    let text = pass(&dir, &rho);
    let found = rows(&dir, "SELECT ended, seconds FROM pauses");
    assert_eq!(found, [json!([null, null])]);
    assert!(paused(&text).abs() < 0.001, "{text}");
}

#[test]
fn a_run_with_two_open_waits_counts_one_time() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-two");
    let since = before(600);
    let one = json!({
        "seq": 1, "time": since, "event": "waits", "step": "one", "why": "load"
    });
    let two = json!({
        "seq": 2, "time": since, "event": "waits", "step": "two", "why": "load"
    });
    let events = format!("{one}\n{two}\n");
    let text = pass(&dir, &project(&dir, "Running", &since, &events));
    assert!((paused(&text) - 1.0).abs() < 0.001, "{text}");
    let sql = "SELECT step, ended FROM pauses ORDER BY step";
    let want = [json!(["one", null]), json!(["two", null])];
    assert_eq!(rows(&dir, sql), want);
}

/// The run gave its last sign of life one hour ago. So it is dead, and its
/// wait of two hours has the time up to that sign.
#[test]
fn a_dead_run_with_an_open_wait_does_not_wait() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-dead");
    let since = before(7200);
    let wait = json!({
        "seq": 1, "time": since, "event": "waits", "step": "build",
        "why": "load"
    });
    let rho = project(&dir, "Running", &since, &format!("{wait}\n"));
    let alive = rho.join(".codeumbrella/runs").join(RUN).join("alive");
    let alive = fs::File::options().write(true).open(alive).unwrap();
    let hour = Duration::from_hours(1);
    alive.set_modified(SystemTime::now() - hour).unwrap();
    let text = pass(&dir, &rho);
    assert!(paused(&text).abs() < 0.001, "{text}");
    let told = notices(&dir);
    let dead = told.lines().filter(|l| l.contains("the run is dead"));
    assert_eq!(dead.count(), 1, "{told}");
    let found = rows(&dir, "SELECT ended, seconds FROM pauses");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0][0].is_null(), "{found:?}");
    let seconds = found[0][1].as_f64().expect("no seconds");
    assert!((3590.0..3700.0).contains(&seconds), "{seconds}");
}

#[test]
fn a_run_that_waits_is_not_idle_and_not_hung() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-open");
    let since = before(7200);
    let wait = json!({
        "seq": 1, "time": since, "event": "waits", "step": "build",
        "why": "load", "load": 12.5, "limit": 7.5
    });
    let rho = project(&dir, "Running", &since, &format!("{wait}\n"));
    let text = pass(&dir, &rho);
    let idle = value(&text, r#"codeumbrella_run_idle_seconds{project="rho"}"#);
    assert!(idle.abs() < 0.001, "{idle}");
    assert!((paused(&text) - 1.0).abs() < 0.001, "{text}");
    assert!(!notices(&dir).contains("hung"), "{}", notices(&dir));
    let found = rows(&dir, "SELECT ended, seconds FROM pauses");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0][0].is_null(), "{found:?}");
    let seconds = found[0][1].as_f64().expect("no seconds");
    assert!((7200.0..7600.0).contains(&seconds), "{seconds}");
}

/// In a fan, `since` stays the start of the fan. So the end of the wait tells
/// when the work started.
#[test]
fn the_idle_time_starts_after_the_wait() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-end");
    let since = before(7200);
    let wait = json!({
        "seq": 1, "time": since, "event": "waits", "step": "tests", "why": "load"
    });
    let end = json!({
        "seq": 2, "time": before(60), "event": "took_position",
        "step": "tests", "why": "load"
    });
    let rho = project(&dir, "Running", &since, &format!("{wait}\n{end}\n"));
    let text = pass(&dir, &rho);
    let idle = value(&text, r#"codeumbrella_run_idle_seconds{project="rho"}"#);
    assert!((59.0..600.0).contains(&idle), "{idle}");
    assert!(paused(&text).abs() < 0.001, "{text}");
    assert!(!notices(&dir).contains("hung"), "{}", notices(&dir));
}

#[test]
fn a_metric_gives_the_load_of_the_computer() {
    if skip() {
        return;
    }
    let dir = common::temp_folder("pauses-load");
    let text = pass(&dir, &project(&dir, "Done", "", ""));
    let kind = "# TYPE codeumbrella_load gauge";
    assert!(text.lines().any(|l| l == kind), "{text}");
    let load = value(&text, "codeumbrella_load");
    assert!(load.is_finite() && load >= 0.0, "{load}");
}
