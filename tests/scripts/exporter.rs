//! Tests of `scripts/metrics-exporter`. They start the script with
//! `python3 -I` on fixture run folders in the temp folder. They read
//! the database with `python3 -I` and the module `sqlite3`.
//! No worker and no network.
//!
//! Each test prints one line and ends good if `python3` cannot run.
//! But with the value `CI` in the environment, such a test fails.
//! The test of the server also needs a local port.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

// The runs of the project alpha. O is an old run with no events.
const RUN_A: &str = "run-1764583200-0001";
const RUN_B: &str = "run-1764590400-0002";
const RUN_C: &str = "run-1764594000-0003";
const RUN_D: &str = "run-1764597600-0004";
const RUN_O: &str = "run-1764500000-0009";

// The runs of the project beta: two Running runs and a Waiting run.
const RUN_R: &str = "run-1764601200-0006";
const RUN_H: &str = "run-1764601300-0010";
const RUN_W: &str = "run-1764601400-0011";

// The runs of the project delta. L is a link to a folder outside.
const RUN_X: &str = "run-1764600000-0007";
const RUN_L: &str = "run-1764600000-0008";

/// The task of run A. Only this text has the word `Zebrafish`.
const TASK_A: &str = "Purpose: Zebrafish é.\n\nFiles: a.rs\nTest command: cargo test\n";

/// The task of the runs B and C.
const TASK_B: &str = "Purpose: Second task.\n";

/// The task of run D.
const TASK_D: &str = "Purpose: Third task.\nFiles: x\n";

/// The task of run O.
const TASK_O: &str = "Purpose: Old task.\n";

/// The task of the runs of beta.
const TASK_R: &str = "Purpose: Beta task.\n";

/// The four files of a run, in the order of `files`.
const FILES: [&str; 4] = ["state.json", "log.jsonl", "events.jsonl", "inspector.jsonl"];

/// The log of run A. `PLAN` becomes a line with worker numbers.
/// The third line is bad JSON.
const LOG_A: &str = r#"
{"time":"2025-12-01T10:01:00Z","step":"copy","ok":true,"seconds":1.0,"summary":"cloned"}
PLAN
{not json
{"time":"2025-12-01T10:20:00Z","step":"look_at_tests","ok":true,"summary":"The person said yes. "}
"#;

/// The events of run A: a wait, then three stops and their ends.
const EVENTS_A: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T10:05:00.123456789Z","event":"asked","step":"look_at_tests"}
{"seq":3,"time":"2025-12-01T10:20:00Z","event":"answered","step":"look_at_tests","ok":true}
{"seq":4,"time":"2025-12-01T10:30:00Z","event":"stopped","step":"build","why":"problem"}
{"seq":5,"time":"2025-12-01T10:40:00Z","event":"resumed","step":"build","by":"inspector"}
{"seq":6,"time":"2025-12-01T10:50:00Z","event":"stopped","step":"check","why":"person_stop"}
{"seq":7,"time":"2025-12-01T11:00:00Z","event":"resumed","step":"check","by":"chat"}
{"seq":8,"time":"2025-12-01T11:10:00Z","event":"stopped","step":"approval","why":"person_no"}
{"seq":9,"time":"2025-12-01T11:20:00Z","event":"closed","by":"clean"}
"#;

/// The events of run B: a stop with no end. Run C has the same task.
const EVENTS_B: &str = r#"
{"seq":1,"time":"2025-12-01T12:00:00Z","event":"started","tool":"claude","queue_file":"q.txt"}
{"seq":2,"time":"2025-12-01T12:10:00Z","event":"stopped","step":"build","why":"problem"}
"#;

/// The events of run C: a stop, and the task goes back to the queue.
const EVENTS_C: &str = r#"
{"seq":1,"time":"2025-12-01T13:00:00Z","event":"started","tool":"claude","queue_file":"q.txt"}
{"seq":2,"time":"2025-12-01T13:10:00Z","event":"stopped","step":"build","why":"problem"}
{"seq":3,"time":"2025-12-01T13:15:00Z","event":"requeued","queue_file":"q.txt"}
"#;

/// The events of run D: a stop that stays open.
const EVENTS_D: &str = r#"
{"seq":1,"time":"2025-12-01T14:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T14:10:00Z","event":"stopped","step":"build","why":"problem"}
"#;

/// The log of run D. `LONG` becomes a summary of 1500 characters.
const LOG_D: &str = r#"
{"time":"2025-12-01T14:05:00Z","step":"plan","ok":false,"summary":"LONG"}
"#;

/// The log of the old run O. The third line is an answer of the person.
const LOG_O: &str = r#"
{"time":"2025-11-30T11:00:00Z","step":"copy","ok":true,"summary":"cloned"}
{"time":"2025-11-30T11:10:00Z","step":"plan","ok":true,"summary":"planned"}
{"time":"2025-11-30T11:40:00Z","step":"look_at_tests","ok":true,"summary":"The person said yes."}
"#;

/// The events of run X of delta.
const EVENTS_X: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
"#;

/// A log outside the projects. Only a link points to it.
const LINKED_LOG: &str = r#"
{"time":"2025-12-01T10:00:00Z","step":"copy","ok":true,"summary":"Linkedsecret"}
"#;

/// The events of a kill. `REP` is the time of the repair, and `ALIVE`
/// is the last time of the file `alive`.
const KILL: &str = r#"
{"seq":1,"time":"REP","event":"stopped","step":"build","why":"kill"}
{"seq":2,"time":"REP","event":"repaired","step":"build","last_alive":"ALIVE"}
"#;

/// 2001-09-09T01:46:40Z. The kill windows of the tests end before
/// this time, so the boot time of a computer cannot fall in them.
const KILL_BASE: i64 = 1_000_000_000;

/// The events of a kill with no `repaired` event.
const KILL_LONE: &str = r#"
{"seq":1,"time":"REP","event":"stopped","step":"build","why":"kill"}
"#;

/// A simulated `osascript`. It writes each script line into
/// `scripts.txt` and each other argument into `notices.txt`.
const FAKE: &str = r#"#!/bin/sh
out="$(dirname "$0")"
while [ $# -gt 0 ]; do
  if [ "$1" = "-e" ]; then
    printf '%s\n' "$2" >> "$out/scripts.txt"
    shift 2
  else
    printf '%s\n' "$1" >> "$out/notices.txt"
    shift
  fi
done
"#;

/// The three script lines of each notice.
const SCRIPT_LINES: [&str; 3] = [
    "on run argv",
    r#"display notification (item 1 of argv) with title "codeumbrella""#,
    "end run",
];

/// A project folder name and a run id that try to break a script.
const BAD_NAME: &str = r#"inj" & (do shell script "id") & ""#;
const BAD_RUN: &str = r#"run-1764601200-0012" & (do shell script "id") & ""#;

/// A project folder name with a quote and a backslash.
const ODD_NAME: &str = r#"q"x\y"#;
const ODD_LABEL: &str = r#"codeumbrella_runs{project="q\"x\\y",status="Done"}"#;

/// Calls `record_tick` on the database in `sys.argv[2]`, and prints
/// the rows of `clock_steps` and `sleep_samples`.
const TICK_UNIT: &str = r"
import sqlite3
con = sqlite3.connect(sys.argv[2])
con.execute('DELETE FROM sleep_samples')
con.execute('DELETE FROM clock_steps')
con.commit()
t = 1764583800.0
back = [m.record_tick(con, t, 400.0, None, 5.0)]
back += [m.record_tick(con, t + 15, 400.5, 400.0, 6.0)]
back += [m.record_tick(con, t + 30, 100.0, 400.5, 7.0)]
con.close()
con = sqlite3.connect(sys.argv[2])
q = 'SELECT * FROM clock_steps ORDER BY time'
steps = [list(r) for r in con.execute(q)]
q = 'SELECT * FROM sleep_samples ORDER BY time'
slept = [list(r) for r in con.execute(q)]
print(json.dumps([back, steps, slept]))
";

/// The output of `TICK_UNIT`.
const TICK_ROWS: &str = r#"[[400.0, 400.5, 100.0],
[["2025-12-01T10:10:30Z", -300.5]],
[["2025-12-01T10:10:00Z", 5.0], ["2025-12-01T10:10:15Z", 6.0],
 ["2025-12-01T10:10:30Z", 7.0]]]"#;

/// Prints the clock offset and the sleep of this computer, as D80.
const CLOCKS: &str = r"
import json, time
offset = time.time() - time.clock_gettime(time.CLOCK_MONOTONIC)
up = time.clock_gettime(time.CLOCK_UPTIME_RAW)
slept = time.clock_gettime(time.CLOCK_MONOTONIC) - up
print(json.dumps([offset, slept]))
";

/// The events of a wait with no answer.
const OPEN_WAIT: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T10:05:00Z","event":"asked","step":"approval"}
"#;

/// Prints the rows of a query, one JSON array for each row.
const QUERY: &str = r"
import json, sqlite3, sys
con = sqlite3.connect(sys.argv[1])
for row in con.execute(sys.argv[2]):
    print(json.dumps(list(row)))
";

/// Runs SQL on a database.
const EXEC: &str = r"
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
con.executescript(sys.argv[2])
con.commit()
";

/// Prints the SHA-256 of the bytes on stdin.
const SHA: &str = r"
import hashlib, sys
print(hashlib.sha256(sys.stdin.buffer.read()).hexdigest())
";

/// Loads the script as the module `m`.
const LOAD: &str = r#"
import importlib.machinery, importlib.util, json, sys
loader = importlib.machinery.SourceFileLoader("exporter", sys.argv[1])
spec = importlib.util.spec_from_loader("exporter", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
"#;

/// Calls the two clock functions of the module `m`.
const UNIT: &str = r"
steps = [(450.0, 300.0), (1000.0, 50.0)]
found = [m.clock_step(100.0, 100.5), m.clock_step(100.0, 400.0)]
found += [m.clock_step(100.0, 98.0), m.wait_seconds(0.0, 900.0, steps)]
print(json.dumps(found))
";

/// Calls `kill_class` of the module `m` with fixed readings.
const KILL_UNIT: &str = r"
k = m.kill_class
e = [(150.0, 137), (160.0, 0), (170.0, 143), (300.0, 1)]
found = [k(100.0, 200.0, e, None), k(100.0, 200.0, e, 150.0)]
found += [k(100.0, 200.0, e, 250.0), k(100.0, 165.0, e, None)]
found += [k(100.0, 155.0, [(155.0, 2)], None), k(100.0, 200.0, [], None)]
found += [k(None, 200.0, e, None), k(100.0, 200.0, e, 100.0)]
found += [k(100.0, 200.0, e, 200.0), k(150.0, 155.0, e, None)]
f = [(150.0, 137)]
found += [k(150.7, 200.0, f, None), k(150.7, 200.0, [(149.0, 143)], None)]
print(json.dumps(found))
";

/// The classes that `KILL_UNIT` must print.
const KILL_CLASSES: &str = r#"["sigterm","reboot","sigterm","sigkill",
"error","unknown","unknown","sigterm","reboot","sigkill",
"sigkill","unknown"]"#;

/// Runs `main` with a `one_pass` that gives a `KeyError`, then a
/// `RecursionError`, then a stop. Then `main` with `--once` gets a
/// `RecursionError`. `serve` and `time.sleep` do nothing.
const LOOP_UNIT: &str = r"
class Halt(BaseException):
    pass
calls = []
served = []
def fake(con, args, last):
    calls.append(1)
    if len(calls) == 3:
        raise Halt()
    if len(calls) == 1:
        raise KeyError('first')
    raise RecursionError('later')
m.one_pass = fake
m.serve = lambda page, port: served.append(port)
m.time.sleep = lambda secs: None
db = sys.argv[2]
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
code = m.main(['--once', '--no-notify', '--db', db])
print(json.dumps([len(calls), served, code]))
";

/// A run id with seconds that Python cannot turn into a date.
const RUN_BIG: &str = "run-99999999999999999999-0005";

/// An event with a `seq` of infinity.
const SEQ_INF: &str = r#"
{"seq":1e999,"time":"2025-12-01T10:00:00Z","event":"started"}
"#;

const CHI_DONE: &str = r#"codeumbrella_runs{project="chi",status="Done"}"#;

/// The events of one wait. `ASK` and `ANS` are times.
const WAIT_EVENTS: &str = r#"
{"seq":1,"time":"ASK","event":"asked","step":"approval"}
{"seq":2,"time":"ANS","event":"answered","step":"approval","ok":true}
"#;

const ODD_SQL: &str = "SELECT run_id, CAST(round(seconds_raw) AS INTEGER),
 clock_suspect FROM waits ORDER BY run_id";

/// A wait below zero, a wait of 300 days and a wait of 400 days.
const ODD: &str = r#"[
["run-1733047200-0001",-600,1],
["run-1735689600-0002",25920000,0],
["run-1735689600-0003",34560000,1]]"#;

/// The start of the samples of `odd_samples`: 2024-12-01T10:00:00Z.
const NEG: i64 = 1_733_047_200;

/// 2025-01-01T00:00:00Z.
const YEAR: i64 = 1_735_689_600;

const DAY: i64 = 86_400;

const TASK_SQL: &str = "SELECT status, tool, step, title, task, task_chars,
 task_lines, task_sha256, has_files, has_test_cmd, started FROM runs";

const NUMBERS_SQL: &str = "SELECT CAST(dollars * 100 AS INTEGER), tokens_in,
 tokens_out, CAST(worker_seconds * 10 AS INTEGER), workers, no_cost,
 starts FROM runs";

const STEPS_SQL: &str = "SELECT line, step, ok, CAST(seconds AS INTEGER),
 CAST(worker_seconds AS INTEGER), CAST(dollars * 100 AS INTEGER), turns,
 model, tokens_in, tokens_out, summary FROM steps";

const EVENTS_SQL: &str = r#"SELECT seq, time, event, step, why, "by", ok,
 queue_file, estimated FROM events"#;

const INSPECTOR_SQL: &str = "SELECT n, step, result, wall,
 CAST(seconds * 10 AS INTEGER), CAST(dollars * 10 AS INTEGER), starts
 FROM inspector";

const WAITS_SQL: &str = "SELECT step, asked, answered,
 CAST(round(seconds_raw) AS INTEGER), CAST(round(seconds) AS INTEGER),
 estimated, clock_suspect FROM waits";

const STOPS_SQL: &str = r#"SELECT run_id, step, stopped, why, ended, how,
 "by", cause_class, loss_seconds FROM stops ORDER BY stopped"#;

const KILLS_SQL: &str = "SELECT run_id, why, how, cause_class,
 CAST(round(loss_seconds) AS INTEGER) FROM stops ORDER BY run_id";

const PROJECTS_SQL: &str = "SELECT name, hide_text, present FROM projects
 ORDER BY name";

const HIDDEN_SQL: &str = "SELECT title, task, task_chars, task_sha256
 FROM runs";

const BIG_SQL: &str = "SELECT length(title), task IS NULL, task_chars
 FROM runs";

const STEPS_A: &str = r#"[
[1,"copy",1,1,null,null,null,null,null,null,"cloned"],
[2,"plan",1,240,230,125,12,"opus",1000,200,"<b>plan</b>"],
[4,"look_at_tests",1,null,null,null,null,null,null,null,
 "The person said yes. "]]"#;

const EVENTS_A_ROWS: &str = r#"[
[1,"2025-12-01T10:00:00Z","started",null,null,null,null,null,0],
[2,"2025-12-01T10:05:00.123456789Z","asked","look_at_tests",
 null,null,null,null,0],
[3,"2025-12-01T10:20:00Z","answered","look_at_tests",
 null,null,1,null,0],
[4,"2025-12-01T10:30:00Z","stopped","build","problem",null,null,null,0],
[5,"2025-12-01T10:40:00Z","resumed","build",null,"inspector",null,null,0],
[6,"2025-12-01T10:50:00Z","stopped","check","person_stop",
 null,null,null,0],
[7,"2025-12-01T11:00:00Z","resumed","check",null,"chat",null,null,0],
[8,"2025-12-01T11:10:00Z","stopped","approval","person_no",
 null,null,null,0],
[9,"2025-12-01T11:20:00Z","closed",null,null,"clean",null,null,0]]"#;

const EVENT_B: &str = r#"
[1,"2025-12-01T12:00:00Z","started",null,null,null,null,"q.txt",0]"#;

const INSPECTOR_A: &str = r#"[
[1,"build","Start again: x","none",305,5,1],
[2,"approval","Stop: y",null,null,null,null]]"#;

const WAIT_A: &str = r#"["look_at_tests",
"2025-12-01T10:05:00.123456789Z","2025-12-01T10:20:00Z",900,900,0,1]"#;

const WAIT_A_FIXED: &str = r#"["look_at_tests",
"2025-12-01T10:05:00.123456789Z","2025-12-01T10:20:00Z",900,600,0,0]"#;

const WAIT_A_GAP: &str = r#"["look_at_tests",
"2025-12-01T10:05:00.123456789Z","2025-12-01T10:20:00Z",900,600,0,1]"#;

const WAIT_O: &str = r#"["look_at_tests",
"2025-11-30T11:10:00Z","2025-11-30T11:40:00Z",1800,1800,1,1]"#;

const STOPS: &str = r#"[
["run-1764583200-0001","build","2025-12-01T10:30:00Z","problem",
 "2025-12-01T10:40:00Z","resumed","inspector","error",null],
["run-1764583200-0001","check","2025-12-01T10:50:00Z","person_stop",
 "2025-12-01T11:00:00Z","resumed","chat","person_stop",null],
["run-1764583200-0001","approval","2025-12-01T11:10:00Z","person_no",
 "2025-12-01T11:20:00Z","closed","clean","person_stop",null],
["run-1764590400-0002","build","2025-12-01T12:10:00Z","problem",
 "2025-12-01T13:00:00Z","superseded",null,"error",null],
["run-1764594000-0003","build","2025-12-01T13:10:00Z","problem",
 "2025-12-01T13:15:00Z","requeued",null,"error",null],
["run-1764597600-0004","build","2025-12-01T14:10:00Z","problem",
 null,"open",null,"error",null]]"#;

const KILLS: &str = r#"[
["run-1796400001-0001","kill","open","sigkill",100],
["run-1796400002-0002","kill","open","sigterm",30],
["run-1796400003-0003","kill","open","error",30],
["run-1796400004-0004","kill","open","unknown",30],
["run-1796400006-0006","kill","open","unknown",null]]"#;

const PROJECTS: &str = r#"[
["alpha",0,1],["beta",0,1],["delta",0,1],["gone",0,0]]"#;

/// The twelve metric names.
const NAMES: [&str; 12] = [
    "codeumbrella_runs",
    "codeumbrella_open_stops",
    "codeumbrella_oldest_open_stop_seconds",
    "codeumbrella_questions_waiting",
    "codeumbrella_run_idle_seconds",
    "codeumbrella_queue_depth",
    "codeumbrella_disk_free_bytes",
    "codeumbrella_projects_registered",
    "codeumbrella_projects_missing",
    "codeumbrella_clock_offset_seconds",
    "codeumbrella_bad_lines",
    "codeumbrella_last_pass_timestamp_seconds",
];

/// The metric lines of the fixture with a known value.
const COUNTS: [(&str, f64); 13] = [
    (
        r#"codeumbrella_runs{project="alpha",status="Stopped"}"#,
        4.0,
    ),
    (r#"codeumbrella_runs{project="alpha",status="Done"}"#, 1.0),
    (r#"codeumbrella_runs{project="beta",status="Running"}"#, 2.0),
    (r#"codeumbrella_runs{project="beta",status="Waiting"}"#, 1.0),
    (r#"codeumbrella_open_stops{project="alpha"}"#, 1.0),
    (r#"codeumbrella_open_stops{project="beta"}"#, 0.0),
    (r#"codeumbrella_questions_waiting{project="alpha"}"#, 0.0),
    (r#"codeumbrella_questions_waiting{project="beta"}"#, 1.0),
    (r#"codeumbrella_queue_depth{project="alpha"}"#, 0.0),
    (r#"codeumbrella_queue_depth{project="beta"}"#, 2.0),
    ("codeumbrella_projects_registered", 4.0),
    ("codeumbrella_projects_missing", 1.0),
    ("codeumbrella_bad_lines", 1.0),
];

const IDLE: &str = r#"codeumbrella_run_idle_seconds{project="beta"}"#;

const IDLE_KEY: &str = "codeumbrella_run_idle_seconds";

const ONE_GAMMA: &str = r#"codeumbrella_runs{project="one/gamma",status="Done"}"#;

const TWO_GAMMA: &str = r#"codeumbrella_runs{project="two/gamma",status="Done"}"#;

/// The rows that a second pass must keep. `last_seen` can change.
const DUMPS: [&str; 7] = [
    "SELECT path, name, hide_text, present FROM projects",
    "SELECT * FROM runs",
    "SELECT * FROM steps",
    "SELECT * FROM events",
    "SELECT * FROM inspector",
    "SELECT * FROM waits",
    "SELECT * FROM stops",
];

/// A clock step of 300 seconds in the wait of run A.
const CLOCK_SQL: &str = "INSERT INTO clock_steps (time, seconds)
 VALUES ('2025-12-01T10:10:00Z', 300.0);";

// ---------------------------------------------------------------------
// Helpers

/// A new empty folder in the temp folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("exporter")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn script() -> PathBuf {
    root().join("scripts/metrics-exporter")
}

fn db(dir: &Path) -> PathBuf {
    dir.join("metrics.db")
}

/// True if `python3` with `sqlite3` cannot run here. With the value
/// `CI` in the environment, the test fails and does not skip.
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

fn mkdir(path: &Path) {
    fs::create_dir_all(path).unwrap();
}

fn write(path: &Path, text: &str) {
    mkdir(path.parent().unwrap());
    fs::write(path, text).unwrap();
}

fn link(target: &Path, at: &Path) {
    std::os::unix::fs::symlink(target, at).unwrap();
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn now_secs() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.unwrap().as_secs()).unwrap()
}

fn now_f64() -> f64 {
    let secs = u32::try_from(now_secs()).unwrap();
    f64::from(secs)
}

fn at(secs: i64) -> SystemTime {
    let secs = u64::try_from(secs).unwrap();
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// The RFC 3339 text of `secs` Unix seconds, in UTC.
fn stamp(secs: i64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp(secs).unwrap();
    let rfc = &time::format_description::well_known::Rfc3339;
    at.format(rfc).unwrap()
}

/// The SHA-256 of `text`, from the module `hashlib`.
fn sha(text: &str) -> String {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", SHA]).stdin(Stdio::piped());
    py.stdout(Stdio::piped());
    let mut child = py.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    stdout(&out).trim().to_owned()
}

/// The text of a `state.json`.
fn state(task: &str, status: &str, at: &str, since: &str) -> String {
    let total = serde_json::json!({
        "workers": 3, "seconds": 120.5, "dollars": 1.25,
        "tokens_in": 1000, "tokens_out": 200, "no_cost": 0
    });
    let value = serde_json::json!({
        "task": task, "tool": "claude", "status": status, "at": at,
        "note": "", "since": since, "starts": 1, "total": total
    });
    value.to_string()
}

/// The log line of a plan step with all the worker numbers.
fn plan_line() -> String {
    let line = serde_json::json!({
        "time": "2025-12-01T10:05:00Z", "step": "plan", "ok": true,
        "seconds": 240.0, "summary": "<b>plan</b>",
        "worker_seconds": 230.0, "dollars": 1.25, "turns": 12,
        "model": "opus", "tokens_in": 1000, "tokens_out": 200
    });
    line.to_string()
}

/// A line of `inspector.jsonl` with the new fields.
fn decision(step: &str, wall: &str) -> String {
    let line = serde_json::json!({
        "time": "2025-12-01T10:31:00Z", "step": step,
        "result": "Start again: x", "cause": "c", "proof": "p",
        "line": "l", "wall": wall, "seconds": 30.5,
        "dollars": 0.5, "starts": 1
    });
    line.to_string()
}

/// A line of `inspector.jsonl` from before the new fields.
fn old_decision() -> String {
    let line = serde_json::json!({
        "time": "2025-12-01T11:11:00Z", "step": "approval",
        "result": "Stop: y", "cause": "c", "proof": "p", "line": "l"
    });
    line.to_string()
}

/// The run folder `id` of `project`.
fn run_dir(project: &Path, id: &str) -> PathBuf {
    project.join(".codeumbrella/runs").join(id)
}

/// Writes the four files of a run. An empty text writes no file.
fn files(run: &Path, state: &str, log: &str, events: &str, record: &str) {
    let texts = [state, log, events, record];
    for (name, text) in FILES.into_iter().zip(texts) {
        if !text.is_empty() {
            write(&run.join(name), text.trim_start());
        }
    }
}

/// Sets the modification time of the file `path` to `secs`.
fn set_time(path: &Path, secs: i64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(at(secs)).unwrap();
}

/// Writes `alive` in `run`, with the modification time `secs`.
fn touch_alive(run: &Path, secs: i64) {
    let path = run.join("alive");
    write(&path, &secs.to_string());
    set_time(&path, secs);
}

/// A JSON line of 100,000 `[`. Python gives `RecursionError` for it.
fn deep() -> String {
    "[".repeat(100_000)
}

/// A `Running` run of `project` with a new `alive`. `since`, `log` and
/// `trace` are seconds before now. A zero gives no log line or no trace.
fn idle_run(project: &Path, since: i64, log: i64, trace: i64) {
    let now = now_secs();
    let text = state(TASK_R, "Running", "build", &stamp(now - since));
    let run = run_dir(project, RUN_R);
    let mut line = String::new();
    if log > 0 {
        let time = stamp(now - log);
        line = format!(r#"{{"time":"{time}","step":"build","ok":true}}"#);
    }
    files(&run, &text, &line, "", "");
    if trace > 0 {
        let path = run.join("build.1.trace.jsonl");
        write(&path, "{}\n");
        set_time(&path, now - trace);
    }
    touch_alive(&run, now);
}

/// Run A: a wait, three stops, a bad log line and two decisions.
fn run_a(project: &Path) {
    let text = state(TASK_A, "Stopped", "approval", "");
    let log = LOG_A.replace("PLAN", &plan_line());
    let first = decision("build", "none");
    let record = format!("{first}\n{}\n", old_decision());
    let run = run_dir(project, RUN_A);
    files(&run, &text, &log, EVENTS_A, &record);
}

/// Run D: an open stop, a long summary and two walls.
fn run_d(project: &Path) {
    let text = state(TASK_D, "Stopped", "build", "");
    let log = LOG_D.replace("LONG", &"y".repeat(1500));
    let starts = decision("build", "max_starts");
    let dollars = decision("build", "max_dollars");
    let record = format!("{starts}\n{dollars}\n");
    let run = run_dir(project, RUN_D);
    files(&run, &text, &log, EVENTS_D, &record);
}

/// The project alpha: the runs A, B, C and D with events, and run O.
fn alpha(project: &Path) {
    run_a(project);
    let text = state(TASK_B, "Stopped", "build", "");
    files(&run_dir(project, RUN_B), &text, "", EVENTS_B, "");
    files(&run_dir(project, RUN_C), &text, "", EVENTS_C, "");
    run_d(project);
    let old = state(TASK_O, "Done", "merge", "");
    files(&run_dir(project, RUN_O), &old, LOG_O, "", "");
}

/// A `Running` run of beta. `since` and `alive` are seconds before now.
fn running(project: &Path, id: &str, since: i64, alive: i64) {
    let now = now_secs();
    let text = state(TASK_R, "Running", "build", &stamp(now - since));
    let run = run_dir(project, id);
    files(&run, &text, "", "", "");
    touch_alive(&run, now - alive);
}

/// The project beta: a dead run, a hung run, a big task and a queue.
fn beta(project: &Path) {
    running(project, RUN_R, 60, 120);
    running(project, RUN_H, 7200, 0);
    let big = format!("{}\n{}", "x".repeat(1500), "y".repeat(70_000));
    let since = stamp(now_secs() - 60);
    let text = state(&big, "Waiting", "look_at_tests", &since);
    files(&run_dir(project, RUN_W), &text, "", "", "");
    let queue = project.join(".codeumbrella/queue");
    write(&queue.join("0001-a.txt"), "Purpose: a\n");
    write(&queue.join("0002-b.txt"), "Purpose: b\n");
    write(&queue.join(".hidden"), "x");
    mkdir(&queue.join("sub"));
}

/// The project delta. The `state.json` and the log of run X are links
/// to files outside. Run L is a link to a run folder outside.
fn delta(dir: &Path) {
    let project = dir.join("projects/delta");
    let outside = dir.join("outside");
    write(&outside.join("log.jsonl"), LINKED_LOG.trim_start());
    let text = state("Linkedsecret task\n", "Stopped", "build", "");
    files(&outside.join(RUN_L), &text, LINKED_LOG, "", "");
    let run = run_dir(&project, RUN_X);
    files(&run, "", "", EVENTS_X, "");
    link(&outside.join("log.jsonl"), &run.join("log.jsonl"));
    let linked = outside.join(RUN_L).join("state.json");
    link(&linked, &run.join("state.json"));
    let runs = project.join(".codeumbrella/runs");
    link(&outside.join(RUN_L), &runs.join(RUN_L));
}

/// The fixture. The list file names alpha, beta and a folder that is
/// gone. The tests give delta with `--project`.
fn fixture() -> common::TempDir {
    let dir = folder();
    let projects = dir.join("projects");
    alpha(&projects.join("alpha"));
    beta(&projects.join("beta"));
    delta(&dir);
    let mut list = String::new();
    for name in ["alpha", "beta", "gone"] {
        list += &projects.join(name).display().to_string();
        list.push('\n');
    }
    write(&dir.join("config/codeumbrella/projects"), &list);
    dir
}

/// The exporter with `python3 -I`. `HOME` and the XDG folders are in
/// `dir`, and `dir/bin` comes first on the `PATH`.
fn exporter(dir: &Path) -> Command {
    exporter_of(dir, &script())
}

/// As [`exporter`], for the script `script`.
fn exporter_of(dir: &Path, script: &Path) -> Command {
    let path = env::var("PATH").unwrap_or_default();
    let bin = dir.join("bin");
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(script);
    cmd.env("PATH", format!("{}:{path}", bin.display()));
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("data"));
    cmd
}

/// The exporter with `args` and the database in `dir`. It ends good.
fn pass(dir: &Path, args: &[&str]) -> Output {
    let mut cmd = exporter(dir);
    cmd.args(args).arg("--db").arg(db(dir));
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    out
}

/// One pass with `--once` and `--no-notify`, then `extra`.
fn once(dir: &Path, extra: &[&str]) -> Output {
    let mut args = vec!["--once", "--no-notify"];
    args.extend_from_slice(extra);
    pass(dir, &args)
}

/// One pass over the fixture, with delta from `--project`.
/// Gives the standard output.
fn all(dir: &Path, extra: &[&str]) -> String {
    let delta = dir.join("projects/delta");
    let mut args = vec!["--project", delta.to_str().unwrap()];
    args.extend_from_slice(extra);
    stdout(&once(dir, &args))
}

/// Puts the simulated `osascript` into `dir/bin`.
fn fake_osascript(dir: &Path) {
    let fake = dir.join("bin/osascript");
    write(&fake, FAKE);
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&fake, mode).unwrap();
}

/// One pass with notices on, and the disk limit `gb`. The run H of
/// beta gets a new `alive` first, so it stays a hung run.
fn notify(dir: &Path, gb: &str) {
    let beta = dir.join("projects/beta");
    touch_alive(&run_dir(&beta, RUN_H), now_secs());
    let delta = dir.join("projects/delta");
    let project = delta.to_str().unwrap();
    let args = ["--once", "--project", project, "--min-free-gb", gb];
    pass(dir, &args);
}

/// The rows of `sql` in the database `file`, one array for each row.
fn rows_at(file: &Path, sql: &str) -> Vec<Value> {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", QUERY]).arg(file).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{sql}: {}", stderr(&out));
    let mut found = Vec::new();
    for line in stdout(&out).lines() {
        found.push(json(line));
    }
    found
}

/// The rows of `sql` in the database of `dir`.
fn rows(dir: &Path, sql: &str) -> Vec<Value> {
    rows_at(&db(dir), sql)
}

/// The rows of `sql` for the run `run`, in the order of column 1.
fn many(dir: &Path, sql: &str, run: &str) -> Vec<Value> {
    let full = format!("{sql} WHERE run_id = '{run}' ORDER BY 1");
    rows(dir, &full)
}

/// The one row of `sql` for the run `run`.
fn one(dir: &Path, sql: &str, run: &str) -> Value {
    let found = many(dir, sql, run);
    assert_eq!(found.len(), 1, "{sql}: {found:?}");
    found.into_iter().next().unwrap()
}

/// The count of rows in `table`.
fn count(dir: &Path, table: &str) -> Value {
    let sql = format!("SELECT count(*) FROM {table}");
    rows(dir, &sql)[0][0].clone()
}

/// Runs `sql` on the database of `dir`.
fn exec(dir: &Path, sql: &str) {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", EXEC]).arg(db(dir)).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

/// The value of the metric line that starts with `key` and a space.
fn value(text: &str, key: &str) -> f64 {
    let head = format!("{key} ");
    let found = text.lines().find(|l| l.starts_with(&head));
    let msg = format!("no line {key}:\n{text}");
    let line = found.expect(&msg);
    line[head.len()..].trim().parse().unwrap()
}

/// The metric `key` has the value `want`.
fn is(text: &str, key: &str, want: f64) {
    let got = value(text, key);
    assert!((got - want).abs() < 0.001, "{key}: {got}\n{text}");
}

/// Each label of a metric line is `project` or `status`.
fn labels_ok(line: &str) {
    if let (Some(from), Some(to)) = (line.find('{'), line.find('}')) {
        for pair in line[from + 1..to].split(',') {
            let key = pair.split('=').next().unwrap();
            assert!(key == "project" || key == "status", "{line}");
        }
    }
}

/// The text of the database file.
fn db_text(dir: &Path) -> String {
    let bytes = fs::read(db(dir)).unwrap();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The rows of the tables in `DUMPS`, as sorted JSON texts.
fn dump(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for sql in DUMPS {
        for row in rows(dir, sql) {
            found.push(row.to_string());
        }
    }
    found.sort();
    found
}

/// Each path under `path`, with its size and its modification time.
/// It follows no link.
fn snapshot(path: &Path, found: &mut Vec<String>) {
    let meta = fs::symlink_metadata(path).unwrap();
    let when = meta.modified().unwrap();
    let line = format!("{} {} {when:?}", path.display(), meta.len());
    found.push(line);
    if meta.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            snapshot(&entry.unwrap().path(), found);
        }
    }
}

/// The snapshot of the projects and of the folder outside.
fn files_of(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    snapshot(&dir.join("projects"), &mut found);
    snapshot(&dir.join("outside"), &mut found);
    found.sort();
    found
}

/// SQL for the clock step, and for samples each 15 seconds that cover
/// the wait of run A.
fn samples() -> String {
    let mut sql = String::from(CLOCK_SQL);
    sql.push_str(&samples_without(&[]));
    sql
}

/// SQL for one row of `sleep_samples` at `secs`, with `slept` seconds.
fn sample(secs: i64, slept: i64) -> String {
    let at = stamp(secs);
    format!("INSERT INTO sleep_samples VALUES ('{at}', {slept}.0);\n")
}

/// SQL that removes each sample, and then puts the samples each 15
/// seconds over the wait of run A again. It skips each number in `skip`.
fn samples_without(skip: &[i64]) -> String {
    let mut sql = String::from("DELETE FROM sleep_samples;\n");
    let start: i64 = 1_764_583_470;
    for k in 0..66 {
        if !skip.contains(&k) {
            sql.push_str(&sample(start + 15 * k, 0));
        }
    }
    sql
}

/// Samples for the odd waits. The samples of the long waits are far
/// apart, but the sleep in `slept_seconds` fills each gap.
fn odd_samples() -> String {
    let mut sql = String::new();
    for k in 0..=120 {
        sql.push_str(&sample(NEG + 15 * k, 0));
    }
    sql.push_str(&sample(YEAR - 10, 0));
    for days in [300, 400] {
        sql.push_str(&sample(YEAR + days * DAY + 10, days * DAY));
    }
    sql
}

/// A run of `project` with one wait from `ask` to `ans`, in Unix
/// seconds.
fn wait_run(project: &Path, id: &str, ask: i64, ans: i64) {
    let events = WAIT_EVENTS.replace("ASK", &stamp(ask));
    let events = events.replace("ANS", &stamp(ans));
    let text = state("Purpose: Wait.\n", "Done", "merge", "");
    files(&run_dir(project, id), &text, "", &events, "");
}

/// Runs `LOAD` and then `body` in an empty folder, and gives the JSON
/// that it prints. The import must leave no file in the folder.
/// `extra` comes after the script in `sys.argv`.
fn unit(body: &str, extra: &[&Path]) -> Value {
    let dir = folder();
    let code = format!("{LOAD}{body}");
    let mut py = Command::new("python3");
    // With -B, Python writes no cache file next to the script.
    py.args(["-I", "-B", "-c"]).arg(&code).arg(script());
    py.args(extra);
    py.current_dir(&dir).env("HOME", dir.join("home"));
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let left = fs::read_dir(&dir).unwrap().count();
    assert_eq!(left, 0, "the import wrote a file");
    json(stdout(&out).trim())
}

/// The events and the state of a kill. `alive` and `rep` are times.
/// Each kill run has its own task, so no later run supersedes it.
fn kill_run(project: &Path, id: &str, alive: &str, rep: &str) {
    let events = KILL.replace("REP", rep).replace("ALIVE", alive);
    let task = format!("Purpose: Kill {id}.\n");
    let text = state(&task, "Stopped", "build", rep);
    files(&run_dir(project, id), &text, "", &events, "");
}

/// A free local port, or an empty text if no port can open here.
#[allow(clippy::print_stderr)]
fn free_port() -> String {
    match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l.local_addr().unwrap().port().to_string(),
        Err(e) => {
            eprintln!("skipped: no local port: {e}");
            String::new()
        }
    }
}

/// The reply to `GET path` on the local `port`. It tries until
/// the reply holds `want`, for 120 seconds or more.
fn fetch(port: &str, path: &str, want: &str) -> String {
    let addr = format!("127.0.0.1:{port}");
    let ask = format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n");
    let mut reply = String::new();
    for _ in 0..1200 {
        reply.clear();
        if let Ok(mut stream) = TcpStream::connect(&addr) {
            let limit = Some(Duration::from_secs(120));
            stream.set_read_timeout(limit).ok();
            stream.write_all(ask.as_bytes()).ok();
            stream.read_to_string(&mut reply).ok();
        }
        if reply.contains(want) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    reply
}

/// An address of this computer that is not the loopback, or `None`.
/// A UDP connect sends no packet. It only picks the address.
fn outer_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    let local = ip.is_loopback() || ip.is_unspecified();
    if local { None } else { Some(ip) }
}

/// True if a TCP connection to `ip` and `port` opens.
fn reaches(ip: IpAddr, port: u16) -> bool {
    let addr = SocketAddr::new(ip, port);
    let limit = Duration::from_secs(2);
    TcpStream::connect_timeout(&addr, limit).is_ok()
}

/// The times of `sleep_samples` in the database `file`. It waits for
/// two rows, for 120 seconds or more. A locked database gives no rows.
fn two_samples(file: &Path) -> Vec<String> {
    let sql = "SELECT time FROM sleep_samples ORDER BY time";
    let mut found = Vec::new();
    for _ in 0..500 {
        let mut py = Command::new("python3");
        py.args(["-I", "-c", QUERY]).arg(file).arg(sql);
        let out = py.output().unwrap();
        found.clear();
        for line in stdout(&out).lines() {
            let row: Value = json(line);
            let time = row[0].as_str().unwrap_or_default();
            found.push(time.to_owned());
        }
        if out.status.success() && found.len() >= 2 {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    found
}

/// The Unix seconds of an RFC 3339 time.
fn unix(text: &str) -> i64 {
    let rfc = &time::format_description::well_known::Rfc3339;
    let at = time::OffsetDateTime::parse(text, rfc).unwrap();
    at.unix_timestamp()
}

/// `scan` on `top`. It ends good. Gives the standard output.
fn scan(dir: &Path, top: &Path) -> String {
    let mut cmd = exporter(dir);
    cmd.arg("scan").arg(top);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    stdout(&out)
}

// ---------------------------------------------------------------------
// The rows

#[test]
fn a_pass_fills_the_task_columns_of_a_run() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let got = one(&dir, TASK_SQL, RUN_A);
    assert_eq!(got[0], "Stopped");
    assert_eq!(got[1], "claude");
    assert_eq!(got[2], "approval");
    assert_eq!(got[3], "Purpose: Zebrafish é.");
    assert_eq!(got[4], TASK_A);
    assert_eq!(got[5], TASK_A.chars().count());
    assert_eq!(got[6], TASK_A.lines().count());
    assert_eq!(got[7], sha(TASK_A));
    assert_eq!(got[8], 1);
    assert_eq!(got[9], 1);
    assert_eq!(got[10], "2025-12-01T10:00:00Z");
    let flags = "SELECT has_files, has_test_cmd FROM runs";
    assert_eq!(one(&dir, flags, RUN_D), json("[1,0]"));
}

#[test]
fn a_pass_keeps_the_numbers_and_the_start_of_a_run() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let got = one(&dir, NUMBERS_SQL, RUN_A);
    assert_eq!(got, json("[125,1000,200,1205,3,0,1]"));
    let sql = "SELECT started, status FROM runs";
    let old = one(&dir, sql, RUN_O);
    assert_eq!(old, json(r#"["2025-11-30T10:53:20Z","Done"]"#));
}

#[test]
fn a_pass_keeps_each_good_log_line_and_counts_a_bad_line() {
    if skip() {
        return;
    }
    let dir = fixture();
    let text = all(&dir, &["--print-metrics"]);
    let got = Value::Array(many(&dir, STEPS_SQL, RUN_A));
    assert_eq!(got, json(STEPS_A));
    let long = one(&dir, "SELECT length(summary) FROM steps", RUN_D);
    assert_eq!(long, json("[1000]"));
    is(&text, "codeumbrella_bad_lines", 1.0);
}

#[test]
fn a_bad_value_counts_as_a_bad_line_and_the_pass_goes_on() {
    if skip() {
        return;
    }
    let dir = folder();
    let chi = dir.join("projects/chi");
    let done = state(TASK_O, "Done", "merge", "");
    files(&run_dir(&chi, RUN_A), &done, LOG_O, "", "");
    // Run B has a deep fourth log line, and run C a deep `state.json`.
    let log = format!("{}{}\n", LOG_O.trim_start(), deep());
    files(&run_dir(&chi, RUN_B), &done, &log, "", "");
    files(&run_dir(&chi, RUN_C), &deep(), "", "", "");
    files(&run_dir(&chi, RUN_BIG), &done, "", "", "");
    let stopped = state(TASK_O, "Stopped", "build", "");
    files(&run_dir(&chi, RUN_D), &stopped, "", SEQ_INF, "");
    let args = ["--print-metrics", "--project", chi.to_str().unwrap()];
    let text = stdout(&once(&dir, &args));
    is(&text, "codeumbrella_bad_lines", 4.0);
    is(&text, CHI_DONE, 2.0);
    let lines = Value::Array(many(&dir, "SELECT line FROM steps", RUN_B));
    assert_eq!(lines, json("[[1],[2],[3]]"));
    let status = one(&dir, "SELECT status FROM runs", RUN_C);
    assert_eq!(status, json("[null]"));
    let big = many(&dir, "SELECT status FROM runs", RUN_BIG);
    assert!(big.is_empty(), "{big:?}");
    let good = one(&dir, "SELECT status FROM runs", RUN_A);
    assert_eq!(good, json(r#"["Done"]"#));
}

#[test]
fn an_error_of_a_pass_does_not_stop_the_exporter() {
    if skip() {
        return;
    }
    let dir = folder();
    let file = db(&dir);
    let got = unit(LOOP_UNIT, &[file.as_path()]);
    assert_eq!(got, json("[4, [9999], 1]"));
}

#[test]
fn a_pass_keeps_the_events_and_the_decisions() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let got = Value::Array(many(&dir, EVENTS_SQL, RUN_A));
    assert_eq!(got, json(EVENTS_A_ROWS));
    let first = many(&dir, EVENTS_SQL, RUN_B);
    assert_eq!(first[0], json(EVENT_B));
    let record = Value::Array(many(&dir, INSPECTOR_SQL, RUN_A));
    assert_eq!(record, json(INSPECTOR_A));
}

#[test]
fn a_different_event_after_a_clean_does_not_hide_the_resume() {
    if skip() {
        return;
    }
    let dir = folder();
    let project = dir.join("project");
    let events = r#"
{"seq":1,"time":"2025-12-01T10:10:00Z","event":"stopped","step":"build","why":"problem"}
{"seq":2,"time":"2025-12-01T10:20:00Z","event":"closed","by":"clean"}
{"seq":3,"time":"2025-12-01T10:25:00Z","event":"asked","step":"build"}
{"seq":4,"time":"2025-12-01T10:30:00Z","event":"resumed","by":"person"}
"#;
    let text = state(TASK_B, "Stopped", "build", "");
    files(&run_dir(&project, RUN_A), &text, "", events, "");
    once(&dir, &["--project", project.to_str().unwrap()]);
    let got = rows(&dir, r#"SELECT ended, how, "by" FROM stops"#);
    let want = r#"["2025-12-01T10:30:00Z","resumed","person"]"#;
    assert_eq!(got, [json(want)]);
}

// ---------------------------------------------------------------------
// Waits and the clock

#[test]
fn a_wait_comes_from_the_events_or_from_an_old_log() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    assert_eq!(one(&dir, WAITS_SQL, RUN_A), json(WAIT_A));
    assert_eq!(one(&dir, WAITS_SQL, RUN_O), json(WAIT_O));
}

#[test]
fn a_clock_step_in_a_wait_is_taken_off() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    exec(&dir, &samples());
    all(&dir, &[]);
    assert_eq!(one(&dir, WAITS_SQL, RUN_A), json(WAIT_A_FIXED));
    assert_eq!(one(&dir, WAITS_SQL, RUN_O), json(WAIT_O));
    assert_eq!(count(&dir, "clock_steps"), 1);
}

#[test]
fn the_clock_functions_take_fixed_readings() {
    if skip() {
        return;
    }
    assert_eq!(unit(UNIT, &[]), json("[null, 300.0, -2.0, 600.0]"));
}

#[test]
fn record_tick_writes_a_sample_and_a_clock_step() {
    if skip() {
        return;
    }
    let dir = folder();
    once(&dir, &[]);
    let file = db(&dir);
    let got = unit(TICK_UNIT, &[file.as_path()]);
    assert_eq!(got, json(TICK_ROWS));
}

#[test]
fn a_pass_reads_the_clocks_of_this_computer() {
    if skip() {
        return;
    }
    let dir = folder();
    let text = stdout(&once(&dir, &["--print-metrics"]));
    let mut py = Command::new("python3");
    py.args(["-I", "-c", CLOCKS]);
    let clocks = json(stdout(&py.output().unwrap()).trim());
    let offset = value(&text, "codeumbrella_clock_offset_seconds");
    let want = clocks[0].as_f64().unwrap();
    assert!((offset - want).abs() < 2.0, "{offset} {want}");
    let sql = "SELECT time, slept_seconds FROM sleep_samples";
    let got = rows(&dir, sql);
    assert_eq!(got.len(), 1, "{got:?}");
    let time = got[0][0].as_str().unwrap();
    assert_eq!(time.len(), 20, "{time}");
    let now = now_secs();
    let low = stamp(now - 600);
    let high = stamp(now + 600);
    assert!(low.as_str() <= time && time <= high.as_str(), "{time}");
    let slept = got[0][1].as_f64().unwrap();
    let mac = clocks[1].as_f64().unwrap();
    assert!((slept - mac).abs() < 5.0, "{slept} {mac}");
}

#[test]
fn a_wait_with_no_answer_has_no_seconds() {
    if skip() {
        return;
    }
    let dir = folder();
    let pi = dir.join("projects/pi");
    let text = state("Purpose: Wait.\n", "Waiting", "approval", "");
    files(&run_dir(&pi, RUN_A), &text, "", OPEN_WAIT, "");
    once(&dir, &["--project", pi.to_str().unwrap()]);
    let sql = "SELECT step, asked, answered, seconds_raw, seconds
 FROM waits";
    let want = r#"["approval","2025-12-01T10:05:00Z",null,null,null]"#;
    assert_eq!(one(&dir, sql, RUN_A), json(want));
}

#[test]
fn a_gap_of_more_than_60_seconds_in_the_samples_is_suspect() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    exec(&dir, CLOCK_SQL);
    // Without the samples 40 to 42, a gap is 60 seconds.
    exec(&dir, &samples_without(&[40, 41, 42]));
    all(&dir, &[]);
    assert_eq!(one(&dir, WAITS_SQL, RUN_A), json(WAIT_A_FIXED));
    // Without the samples 40 to 43, a gap is 75 seconds.
    exec(&dir, &samples_without(&[40, 41, 42, 43]));
    all(&dir, &[]);
    assert_eq!(one(&dir, WAITS_SQL, RUN_A), json(WAIT_A_GAP));
    // Without the samples 0 to 2, the samples start after `asked`.
    exec(&dir, &samples_without(&[0, 1, 2]));
    all(&dir, &[]);
    assert_eq!(one(&dir, WAITS_SQL, RUN_A), json(WAIT_A_GAP));
}

#[test]
fn a_negative_wait_and_a_wait_over_one_year_are_suspect() {
    if skip() {
        return;
    }
    let dir = folder();
    let omega = dir.join("projects/omega");
    wait_run(&omega, "run-1733047200-0001", NEG + 1200, NEG + 600);
    let far = YEAR + 300 * DAY;
    wait_run(&omega, "run-1735689600-0002", YEAR, far);
    let farther = YEAR + 400 * DAY;
    wait_run(&omega, "run-1735689600-0003", YEAR, farther);
    let args = ["--project", omega.to_str().unwrap()];
    once(&dir, &args);
    exec(&dir, &odd_samples());
    once(&dir, &args);
    let got = Value::Array(rows(&dir, ODD_SQL));
    assert_eq!(got, json(ODD));
}

// ---------------------------------------------------------------------
// Stops and kills

#[test]
fn each_stop_gets_its_ending_and_its_cause() {
    if skip() {
        return;
    }
    let dir = fixture();
    let text = all(&dir, &["--print-metrics"]);
    let got = Value::Array(rows(&dir, STOPS_SQL));
    assert_eq!(got, json(STOPS));
    let open = r#"codeumbrella_open_stops{project="alpha"}"#;
    is(&text, open, 1.0);
    let oldest = value(&text, "codeumbrella_oldest_open_stop_seconds");
    assert!(oldest > 86_400.0, "{oldest}");
}

#[test]
fn a_kill_gets_its_class_from_the_exit_lines() {
    if skip() {
        return;
    }
    let dir = folder();
    let kappa = dir.join("projects/kappa");
    let t = |ago: i64| stamp(KILL_BASE - ago);
    kill_run(&kappa, "run-1796400001-0001", &t(300), &t(200));
    kill_run(&kappa, "run-1796400002-0002", &t(180), &t(150));
    kill_run(&kappa, "run-1796400003-0003", &t(140), &t(110));
    kill_run(&kappa, "run-1796400004-0004", &t(100), &t(70));
    let lone = KILL_LONE.replace("REP", &t(60));
    let text = state("Purpose: Kill.\n", "Stopped", "build", "");
    let run = run_dir(&kappa, "run-1796400006-0006");
    files(&run, &text, "", &lone, "");
    let out = format!("Run: x\nexit 137 {}\nexit 143 {}\n", t(290), t(170));
    write(&kappa.join(".codeumbrella/out-1.txt"), &out);
    let out = format!("exit 1 {}\nexit 0 {}\n", t(130), t(90));
    write(&kappa.join(".codeumbrella/out-2.txt"), &out);
    // A file with a different name does not count.
    let other = format!("exit 137 {}\n", t(85));
    write(&kappa.join(".codeumbrella/other.txt"), &other);
    once(&dir, &["--project", kappa.to_str().unwrap()]);
    let got = Value::Array(rows(&dir, KILLS_SQL));
    assert_eq!(got, json(KILLS));
}

#[test]
fn the_kill_class_function_takes_fixed_readings() {
    if skip() {
        return;
    }
    assert_eq!(unit(KILL_UNIT, &[]), json(KILL_CLASSES));
}

#[test]
fn a_kill_in_the_second_of_the_last_tick_is_a_sigkill() {
    if skip() {
        return;
    }
    let dir = folder();
    let kappa = dir.join("projects/kappa");
    let tick = stamp(KILL_BASE - 100);
    // The exit line has full seconds, and `last_alive` has a fraction.
    let alive = tick.replace('Z', ".734Z");
    let id = "run-1796400001-0001";
    kill_run(&kappa, id, &alive, &stamp(KILL_BASE - 70));
    let out = format!("exit 137 {tick}\n");
    write(&kappa.join(".codeumbrella/out-1.txt"), &out);
    once(&dir, &["--project", kappa.to_str().unwrap()]);
    let got = Value::Array(rows(&dir, "SELECT cause_class FROM stops"));
    assert_eq!(got, json(r#"[["sigkill"]]"#));
}

// ---------------------------------------------------------------------
// Task text and files

#[test]
fn hide_text_keeps_the_task_text_of_a_project_out() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &["--hide-text", "alpha"]);
    let got = one(&dir, HIDDEN_SQL, RUN_A);
    assert!(got[0].is_null(), "{got}");
    assert!(got[1].is_null(), "{got}");
    assert_eq!(got[2], TASK_A.chars().count());
    assert_eq!(got[3], sha(TASK_A));
    let kept = one(&dir, "SELECT task FROM runs", RUN_R);
    assert_eq!(kept[0], TASK_R);
    let sql = "SELECT name, hide_text FROM projects WHERE name = 'alpha'";
    assert_eq!(rows(&dir, sql)[0], json(r#"["alpha",1]"#));
    assert!(!db_text(&dir).contains("Zebrafish"));
}

#[test]
fn a_big_task_keeps_its_numbers_and_a_short_title() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let got = one(&dir, BIG_SQL, RUN_W);
    assert_eq!(got, json("[1000,1,71501]"));
}

#[test]
fn a_task_of_65536_bytes_stays_and_one_byte_more_does_not() {
    if skip() {
        return;
    }
    let dir = folder();
    let sigma = dir.join("projects/sigma");
    // Each `é` has two bytes in UTF-8.
    let edge = "é".repeat(32_768);
    let over = format!("{edge}x");
    let text = state(&edge, "Done", "merge", "");
    files(&run_dir(&sigma, RUN_A), &text, "", "", "");
    let text = state(&over, "Done", "merge", "");
    files(&run_dir(&sigma, RUN_B), &text, "", "", "");
    once(&dir, &["--project", sigma.to_str().unwrap()]);
    let sql = "SELECT task, task_chars FROM runs";
    let kept = one(&dir, sql, RUN_A);
    assert_eq!(kept[0], edge.as_str());
    assert_eq!(kept[1], 32_768);
    let cut = one(&dir, sql, RUN_B);
    assert!(cut[0].is_null(), "a task over the limit");
    assert_eq!(cut[1], 32_769);
}

#[test]
fn a_missing_file_gives_null_and_a_link_is_not_read() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let sql = "SELECT status, task, started FROM runs";
    let got = one(&dir, sql, RUN_X);
    assert_eq!(got, json(r#"[null,null,"2025-12-01T10:00:00Z"]"#));
    let steps = many(&dir, "SELECT line FROM steps", RUN_X);
    assert!(steps.is_empty(), "{steps:?}");
    let linked = many(&dir, "SELECT status FROM runs", RUN_L);
    assert!(linked.is_empty(), "{linked:?}");
    assert!(!db_text(&dir).contains("Linkedsecret"));
}

#[test]
fn a_linked_runs_folder_is_not_read() {
    if skip() {
        return;
    }
    let dir = folder();
    let outside = dir.join("outside/.codeumbrella");
    let text = state("Linkedsecret task\n", "Stopped", "build", "");
    let run = outside.join("runs").join(RUN_L);
    files(&run, &text, LINKED_LOG, "", "");
    // In eps, `.codeumbrella/runs` is a link.
    let eps = dir.join("projects/eps");
    mkdir(&eps.join(".codeumbrella"));
    link(&outside.join("runs"), &eps.join(".codeumbrella/runs"));
    // In zeta, `.codeumbrella` is a link.
    let zeta = dir.join("projects/zeta");
    mkdir(&zeta);
    link(&outside, &zeta.join(".codeumbrella"));
    let eps_path = eps.to_str().unwrap();
    let zeta_path = zeta.to_str().unwrap();
    let args = ["--project", eps_path, "--project", zeta_path];
    once(&dir, &args);
    assert_eq!(count(&dir, "runs"), 0);
    assert_eq!(count(&dir, "steps"), 0);
    assert!(!db_text(&dir).contains("Linkedsecret"));
}

#[test]
fn the_project_option_does_not_change_the_list_file() {
    if skip() {
        return;
    }
    let dir = fixture();
    let list = dir.join("config/codeumbrella/projects");
    let before = fs::read_to_string(&list).unwrap();
    all(&dir, &[]);
    assert_eq!(fs::read_to_string(&list).unwrap(), before);
}

#[test]
fn the_projects_table_shows_a_folder_that_is_gone() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let got = Value::Array(rows(&dir, PROJECTS_SQL));
    assert_eq!(got, json(PROJECTS));
    let alpha = dir.join("projects/alpha").display().to_string();
    let sql = "SELECT path FROM projects WHERE name = 'alpha'";
    assert_eq!(rows(&dir, sql)[0][0], alpha);
    let run = one(&dir, "SELECT project FROM runs", RUN_A);
    assert_eq!(run[0], alpha);
}

#[test]
fn a_second_pass_and_a_new_database_change_nothing() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let first = dump(&dir);
    assert!(first.len() > 30, "{first:?}");
    all(&dir, &[]);
    assert_eq!(dump(&dir), first);
    fs::remove_file(db(&dir)).unwrap();
    all(&dir, &[]);
    assert_eq!(dump(&dir), first);
}

#[test]
fn a_pass_writes_no_file_in_a_project() {
    if skip() {
        return;
    }
    let dir = fixture();
    fake_osascript(&dir);
    let before = files_of(&dir);
    all(&dir, &["--print-metrics"]);
    let delta = dir.join("projects/delta");
    let project = delta.to_str().unwrap();
    let args = ["--once", "--project", project, "--min-free-gb", "9"];
    pass(&dir, &args);
    assert_eq!(files_of(&dir), before);
}

#[test]
fn the_database_has_mode_600_and_no_wal() {
    if skip() {
        return;
    }
    let dir = fixture();
    all(&dir, &[]);
    let meta = fs::metadata(db(&dir)).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o600);
    let mode = rows(&dir, "PRAGMA journal_mode");
    assert_eq!(Value::Array(mode), json(r#"[["delete"]]"#));
}

#[test]
fn the_database_and_the_list_have_default_paths() {
    if skip() {
        return;
    }
    let dir = folder();
    let project = dir.join("projects/alpha");
    let text = state(TASK_O, "Done", "merge", "");
    files(&run_dir(&project, RUN_O), &text, LOG_O, "", "");
    let list = format!("{}\n", project.display());
    write(&dir.join("home/.config/codeumbrella/projects"), &list);
    let mut cmd = exporter(&dir);
    cmd.args(["--once", "--no-notify"]);
    assert!(cmd.output().unwrap().status.success());
    let first = dir.join("data/codeumbrella/metrics.db");
    let got = rows_at(&first, "SELECT name FROM projects");
    assert!(got.is_empty(), "{got:?}");
    let mut cmd = exporter(&dir);
    cmd.env_remove("XDG_DATA_HOME");
    cmd.env_remove("XDG_CONFIG_HOME");
    cmd.args(["--once", "--no-notify"]);
    assert!(cmd.output().unwrap().status.success());
    let second = dir.join("home/.local/share/codeumbrella/metrics.db");
    let got = Value::Array(rows_at(&second, "SELECT name FROM projects"));
    assert_eq!(got, json(r#"[["alpha"]]"#));
}

#[test]
fn scan_adds_each_project_below_a_folder_one_time() {
    if skip() {
        return;
    }
    let dir = folder();
    let top = dir.join("top");
    mkdir(&top.join("a/.codeumbrella/runs"));
    mkdir(&top.join("b/.codeumbrella/runs"));
    mkdir(&top.join("c"));
    mkdir(&dir.join("far/.codeumbrella/runs"));
    link(&dir.join("far"), &top.join("link"));
    let list = dir.join("config/codeumbrella/projects");
    write(&list, "/old/project\n");
    let first = scan(&dir, &top);
    let again = scan(&dir, &top);
    // `scan` does no pass, so it makes no database.
    assert!(!dir.join("data").exists(), "scan made a database");
    let a = top.join("a").display().to_string();
    let b = top.join("b").display().to_string();
    assert!(first.contains(&format!("Added: {a}")), "{first}");
    assert!(!again.contains("Added:"), "{again}");
    let text = fs::read_to_string(&list).unwrap();
    let mut got: Vec<&str> = text.lines().collect();
    got.sort_unstable();
    let mut want = vec!["/old/project", a.as_str(), b.as_str()];
    want.sort_unstable();
    assert_eq!(got, want);
}

// ---------------------------------------------------------------------
// Metrics, notices and the server

#[test]
fn the_metrics_give_the_counts_of_each_project() {
    if skip() {
        return;
    }
    let dir = fixture();
    let text = all(&dir, &["--print-metrics"]);
    for (key, want) in COUNTS {
        is(&text, key, want);
    }
    // Run H has a new `alive`, but its `since` is 7200 seconds old.
    let idle = value(&text, IDLE);
    assert!((7000.0..7600.0).contains(&idle), "{idle}");
    let free = value(&text, "codeumbrella_disk_free_bytes");
    assert!(free > 0.0, "{free}");
    let last = value(&text, "codeumbrella_last_pass_timestamp_seconds");
    assert!((last - now_f64()).abs() < 600.0, "{last}");
}

#[test]
fn the_idle_time_comes_from_the_log_the_trace_and_since() {
    if skip() {
        return;
    }
    let dir = folder();
    let top = dir.join("projects");
    idle_run(&top.join("iota"), 3000, 2000, 1000);
    idle_run(&top.join("mu"), 3000, 1500, 0);
    idle_run(&top.join("nu"), 2500, 0, 0);
    let mut paths = Vec::new();
    for name in ["iota", "mu", "nu"] {
        paths.push(top.join(name).display().to_string());
    }
    let mut args = vec!["--print-metrics"];
    for path in &paths {
        args.extend_from_slice(&["--project", path.as_str()]);
    }
    let text = stdout(&once(&dir, &args));
    for (name, want) in [("iota", 1000.0), ("mu", 1500.0), ("nu", 2500.0)] {
        let key = format!(r#"{IDLE_KEY}{{project="{name}"}}"#);
        let got = value(&text, &key);
        assert!((got - want).abs() < 120.0, "{key}: {got}\n{text}");
    }
}

#[test]
fn no_metric_label_holds_task_text_or_a_run_id() {
    if skip() {
        return;
    }
    let dir = fixture();
    let text = all(&dir, &["--print-metrics"]);
    let mut names = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        names.push(line.split(['{', ' ']).next().unwrap());
        labels_ok(line);
    }
    for name in NAMES {
        assert!(names.contains(&name), "{name}:\n{text}");
    }
    for word in ["Zebrafish", "Purpose", "run-17", "Linkedsecret"] {
        assert!(!text.contains(word), "{word}:\n{text}");
    }
}

#[test]
fn two_projects_with_one_name_get_the_parent_in_the_label() {
    if skip() {
        return;
    }
    let dir = folder();
    let first = dir.join("one/gamma");
    let second = dir.join("two/gamma");
    let text = state(TASK_O, "Done", "merge", "");
    files(&run_dir(&first, RUN_O), &text, LOG_O, "", "");
    files(&run_dir(&second, RUN_O), &text, LOG_O, "", "");
    let one_path = first.to_str().unwrap();
    let two_path = second.to_str().unwrap();
    let args = ["--print-metrics", "--project", one_path];
    let mut args = args.to_vec();
    args.extend_from_slice(&["--project", two_path]);
    let metrics = stdout(&once(&dir, &args));
    is(&metrics, ONE_GAMMA, 1.0);
    is(&metrics, TWO_GAMMA, 1.0);
}

#[test]
fn each_notice_comes_one_time_for_its_key() {
    if skip() {
        return;
    }
    let dir = fixture();
    fake_osascript(&dir);
    let sent = dir.join("bin/notices.txt");
    all(&dir, &[]);
    assert!(!sent.exists(), "a notice with --no-notify");
    assert_eq!(count(&dir, "notices"), 0);
    // A dead run, a hung run and two walls. The disk check is off.
    notify(&dir, "0");
    notify(&dir, "0");
    let text = fs::read_to_string(&sent).unwrap();
    assert_eq!(text.lines().count(), 4, "{text}");
    // No disk has this much free space.
    notify(&dir, "1000000");
    notify(&dir, "1000000");
    let text = fs::read_to_string(&sent).unwrap();
    assert_eq!(text.lines().count(), 5, "{text}");
    assert_eq!(count(&dir, "notices"), 5);
    for word in ["Zebrafish", "Third task", "Beta task"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    let scripts = dir.join("bin/scripts.txt");
    let scripts = fs::read_to_string(scripts).unwrap();
    for line in scripts.lines() {
        assert!(SCRIPT_LINES.contains(&line), "{line}");
    }
    assert_eq!(scripts.lines().count(), 15, "{scripts}");
}

#[test]
fn a_notice_keeps_a_name_out_of_the_script() {
    if skip() {
        return;
    }
    let dir = folder();
    fake_osascript(&dir);
    let bad = dir.join("projects").join(BAD_NAME);
    // A dead run: `alive` is 120 seconds old.
    running(&bad, BAD_RUN, 60, 120);
    let project = bad.to_str().unwrap();
    let args = ["--once", "--project", project, "--min-free-gb", "0"];
    pass(&dir, &args);
    let scripts = fs::read_to_string(dir.join("bin/scripts.txt"));
    let scripts = scripts.unwrap();
    let lines: Vec<&str> = scripts.lines().collect();
    assert_eq!(lines, SCRIPT_LINES.to_vec(), "{scripts}");
    let text = fs::read_to_string(dir.join("bin/notices.txt"));
    let text = text.unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    assert!(text.contains(BAD_RUN), "{text}");
}

#[test]
fn a_running_run_with_no_alive_file_gets_no_dead_notice() {
    if skip() {
        return;
    }
    let dir = folder();
    fake_osascript(&dir);
    let rho = dir.join("projects/rho");
    let since = stamp(now_secs() - 60);
    let text = state(TASK_R, "Running", "build", &since);
    let run = run_dir(&rho, RUN_R);
    files(&run, &text, "", "", "");
    let project = rho.to_str().unwrap();
    let args = ["--once", "--project", project, "--min-free-gb", "0"];
    pass(&dir, &args);
    let sent = dir.join("bin/notices.txt");
    assert!(!sent.exists(), "a dead notice with no alive file");
    touch_alive(&run, now_secs() - 120);
    pass(&dir, &args);
    let text = fs::read_to_string(&sent).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
}

#[test]
fn a_label_value_escapes_a_quote_and_a_backslash() {
    if skip() {
        return;
    }
    let dir = folder();
    let odd = dir.join("projects").join(ODD_NAME);
    let text = state(TASK_O, "Done", "merge", "");
    files(&run_dir(&odd, RUN_O), &text, LOG_O, "", "");
    let project = odd.to_str().unwrap();
    let args = ["--print-metrics", "--project", project];
    let metrics = stdout(&once(&dir, &args));
    is(&metrics, ODD_LABEL, 1.0);
}

#[test]
#[allow(clippy::print_stderr)]
fn the_server_gives_the_metrics_on_the_local_port() {
    if skip() {
        return;
    }
    let port = free_port();
    if port.is_empty() {
        return;
    }
    let dir = folder();
    // This copy waits 3 seconds between two passes, not 15.
    let text = fs::read_to_string(script()).unwrap();
    let usual = "\nTICK_SECONDS = 15\n";
    assert_eq!(text.matches(usual).count(), 1, "the usual time is not 15");
    let copy = dir.join("scripts/quick-exporter");
    write(&copy, &text.replace(usual, "\nTICK_SECONDS = 3\n"));
    // The script reads this module from the folder of Hollis.
    let module = "monitoring/hollis/run_waits.py";
    write(
        &dir.join(module),
        &fs::read_to_string(root().join(module)).unwrap(),
    );
    let mut cmd = exporter_of(&dir, &copy);
    cmd.args(["--no-notify", "--port", &port]);
    cmd.arg("--db").arg(db(&dir));
    let mut child = cmd.spawn().unwrap();
    let metrics = fetch(&port, "/metrics", "codeumbrella_last_pass");
    let other = fetch(&port, "/other", " 404");
    let number: u16 = port.parse().unwrap();
    let outer = outer_ip().map(|ip| reaches(ip, number));
    let times = two_samples(&db(&dir));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(metrics.contains(" 200 "), "{metrics}");
    assert!(metrics.contains("codeumbrella_projects_registered"));
    assert!(other.contains(" 404"), "{other}");
    if outer.is_none() {
        eprintln!("skipped: no address but the loopback");
    }
    assert_ne!(outer, Some(true), "the port opens on all addresses");
    assert!(times.len() >= 2, "{times:?}");
    let gap = unix(&times[1]) - unix(&times[0]);
    assert!((2..=90).contains(&gap), "{times:?}");
}

#[test]
fn the_script_runs_by_itself_with_only_the_standard_library() {
    if skip() {
        return;
    }
    let dir = folder();
    let meta = fs::metadata(script()).unwrap();
    assert_ne!(meta.permissions().mode() & 0o111, 0, "no execute bit");
    let mut cmd = Command::new(script());
    cmd.args(["--once", "--no-notify", "--db"]).arg(db(&dir));
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("data"));
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    // With -S, Python loads no package from site-packages.
    let mut bare = Command::new("python3");
    bare.args(["-I", "-S"]).arg(script());
    bare.args(["--once", "--no-notify", "--db"]).arg(db(&dir));
    bare.env("HOME", dir.join("home"));
    bare.env("XDG_CONFIG_HOME", dir.join("config"));
    let out = bare.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

/// One pass with simulated tools. The `vm_stat` has pages of 4096 bytes. The
/// run `ONE` has a `trace` file and a `lock` that the exporter cannot read.
const FILE_NOT_READ: &str = r"
import json, os, sqlite3, subprocess, sys
root, home = sys.argv[1:]
db, project = home + '/metrics.db', home + '/p-rho'
ONE, TWO = 'run-1764583200-0001', 'run-1764583200-0002'
test = dict(type='tool_use', id='a', name='Bash', input=dict(command=': test_command; cargo test'))
done = dict(type='tool_result', tool_use_id='a', content='')
lines = [dict(type='assistant', message=dict(content=[test]), timestamp='2025-12-01T10:00:00Z'),
         dict(type='user', message=dict(content=[done]), timestamp='2025-12-01T10:01:00Z')]
text = ''.join(json.dumps(x) + '\n' for x in lines * 2)
for run, pid in ((ONE, 100), (TWO, 200)):
    folder = f'{project}/.codeumbrella/runs/{run}'
    os.makedirs(folder)
    files = {'state.json': json.dumps(dict(status='Running')), 'alive': '',
             'lock': f'{pid}\n', 'build.1.trace.jsonl': text}
    for name, body in files.items():
        with open(f'{folder}/{name}', 'w') as f:
            f.write(body)
for name in ('lock', 'build.1.trace.jsonl'):
    os.chmod(f'{project}/.codeumbrella/runs/{ONE}/{name}', 0)
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', PATH=home + ':' + os.environ['PATH'])
command = [sys.executable, '-I', root + '/scripts/metrics-exporter', '--once', '--no-notify',
           '--db', db, '--project', project]
out = subprocess.run(command, env=place, capture_output=True, encoding='utf-8')
assert out.returncode == 0, out.stderr
rows = lambda sql: sqlite3.connect(db).execute(sql).fetchall()
assert rows('SELECT memory_used FROM computer_samples') == [(930000 * 4096,)]
assert rows('SELECT run_id FROM task_cpu') == [(TWO,)]
got = rows('SELECT run_id, n FROM test_runs ORDER BY n')
assert got == [(TWO, 1), (TWO, 2)], got
for name in ('lock', 'build.1.trace.jsonl'):
    assert f'{ONE}/{name}: PermissionError' in out.stderr, out.stderr
";

#[test]
fn a_file_that_the_exporter_cannot_read_removes_only_its_own_rows() {
    let home = common::temp_folder("exporter-not-read");
    common::put_tool(&home, "ps", "#!/bin/sh\nprintf '100 1 50\\n200 1 50\\n'\n");
    common::put_tool(
        &home,
        "vm_stat",
        "#!/bin/sh\ncat <<'END'\nMach Virtual Memory Statistics: (page size of 4096 bytes)\n\
         Pages wired down: 200000.\nPages purgeable: 10000.\nAnonymous pages: 490000.\n\
         Pages occupied by compressor: 250000.\nEND\n",
    );
    common::put_tool(&home, "sysctl", "#!/bin/sh\nprintf '1\\nused = 0.00M\\n'\n");
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", FILE_NOT_READ])
        .arg(env!("CARGO_MANIFEST_DIR"))
        .arg(&*home)
        .output()
        .expect("start python3");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
}
