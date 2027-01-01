//! Tests of the monitoring stack in `monitoring/`. They read the
//! compose file, the Prometheus file, the Grafana files, the two
//! launchd files and the role files. These are settings files, not
//! documents.
//!
//! Some tests build a database with `scripts/metrics-exporter` from a
//! fixture with two projects. They run each SQL query of the
//! dashboards and of their templates on it, read-only, with
//! `python3 -I`. No worker and no network.
//!
//! A test that needs `python3` prints one line and ends good if it
//! cannot run. But with the value `CI` in the environment, it fails.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::{env, fs};

/// The first run of alpha. The project beta has a run with this id too.
const RUN_A: &str = "run-1764583200-0001";

/// A second run of the same task in alpha.
const RUN_B: &str = "run-1764590400-0002";

/// A run of a different task in alpha. It stops at `no_locked_files`.
const RUN_C: &str = "run-1764594000-0003";

/// The day of each time of the fixture.
const DAY: &str = "2025-12-01T";

/// The marker of the run in a dashboard query.
const MARKER: &str = "${run}";

/// The datasource type of the `SQLite` plugin.
const SQLITE: &str = "frser-sqlite-datasource";

/// The plugin with its pinned version, as `GF_INSTALL_PLUGINS` gives it.
const PLUGIN: &str = "frser-sqlite-datasource 4.0.6";

/// The compose file.
const COMPOSE: &str = "monitoring/docker-compose.yml";

/// The folder of the dashboard files.
const DASHBOARDS: &str = "monitoring/grafana/dashboards";

/// The datasource file of Grafana.
const SOURCES: &str = "monitoring/grafana/provisioning/datasources/datasources.yml";

/// The dashboard provider file of Grafana.
const PROVIDERS: &str = "monitoring/grafana/provisioning/dashboards/dashboards.yml";

/// The launchd file of the exporter.
const EXPORTER_PLIST: &str = "monitoring/codeumbrella.metrics-exporter.plist";

/// The launchd file of the stack.
const STACK_PLIST: &str = "monitoring/codeumbrella.monitoring.plist";

/// The two launchd files.
const PLISTS: [&str; 2] = [EXPORTER_PLIST, STACK_PLIST];

/// The seven rows of the dashboards.
const ROWS: [&str; 7] = [
    "Health",
    "Waits and stops",
    "Cost",
    "Quality",
    "Walls",
    "Kills and clock",
    "Run browser",
];

/// The metric of the end time of the last pass of the exporter.
const LAST_PASS: &str = "codeumbrella_last_pass_timestamp_seconds";

/// The metrics of the row Health.
const HEALTH: [&str; 6] = [
    "codeumbrella_disk_free_bytes",
    "codeumbrella_queue_depth",
    LAST_PASS,
    "codeumbrella_questions_waiting",
    "codeumbrella_bad_lines",
    "codeumbrella_projects_registered",
];

/// The Health metrics with a `project` label. A query sums them.
const LABELED: [&str; 2] = ["codeumbrella_queue_depth", "codeumbrella_questions_waiting"];

/// The age of the last pass, also after the exporter stops.
const AGE: &str = "time()-max_over_time(codeumbrella_last_pass_timestamp_seconds[1d])";

/// The Grafana settings that keep data in this computer.
const OFF: [&str; 5] = [
    "GF_ANALYTICS_REPORTING_ENABLED",
    "GF_ANALYTICS_CHECK_FOR_UPDATES",
    "GF_ANALYTICS_CHECK_FOR_PLUGIN_UPDATES",
    "GF_NEWS_NEWS_FEED_ENABLED",
    "GF_UNIFIED_ALERTING_ENABLED",
];

/// The Grafana setting that loads no pictures from the internet.
const GRAVATAR: &str = "GF_SECURITY_DISABLE_GRAVATAR";

/// The title of the panel of the first checker that fails.
const FIRST_CHECKER: &str = "First checker in the list that gives a bad result";

/// The title of the table of the kills.
const KILLS: &str = "Kills";

/// The title of the panel of the kills by cause class.
const KILLS_BY_CAUSE: &str = "Kills by cause class";

/// The columns of a cost panel.
const COST_COLUMNS: [&str; 4] = [
    "cost_dollars",
    "cost_tokens",
    "claude_dollars",
    "codex_tokens",
];

/// The words in the description of a cost panel of the log lines.
const WORKERS_ONLY: &str = "workers only";

/// The summary of a yes of the person, as `src/engine.rs` writes it.
const SAID_YES: &str = "The person said yes. Go on.";

/// The summary of a no of the person, as `src/engine.rs` writes it.
const SAID_NO: &str = "The person said no. Stop.";

/// The summary of a question that `skip_if` skips.
const SKIPPED: &str = "All skip_if commands are good.";

/// The host sides of a volume that give the home folder or the root.
const HOMES: [&str; 4] = ["", "~", "$HOME", "${HOME}"];

/// The folders of the password file and of the database.
const PRIVATE: [&str; 2] = ["~/.config/codeumbrella", "~/.local/share/codeumbrella"];

/// The most characters of a title in a table.
const TITLE_CHARS: usize = 200;

/// The summary of each log line of run A of alpha.
const SUMMARY: &str = "<b>step summary</b>";

/// The summary of each log line of run B.
const OTHER_SUMMARY: &str = "codex summary";

/// The cause of the first decision of the inspector in run A.
const CAUSE: &str = "inspector cause one";

/// The task of run C.
const OTHER_TASK: &str = "Purpose: Other task.\n";

/// The task of the run of beta.
const BETA_TASK: &str = "Purpose: beta-task text.\n";

/// The summary of each log line of the run of beta.
const BETA_SUMMARY: &str = "beta-summary text";

/// The cause of the decision of the run of beta.
const BETA_CAUSE: &str = "beta-cause text";

/// The proof of the decision of the run of beta.
const BETA_PROOF: &str = "beta-proof text";

/// The line of the decision of the run of beta.
const BETA_LINE: &str = "For the person: beta-line text";

/// The texts of beta that no panel shows with `--hide-text beta`.
const HIDDEN: [&str; 5] = [BETA_TASK, BETA_SUMMARY, BETA_CAUSE, BETA_PROOF, BETA_LINE];

/// The result of a decision `Start again:`, as `src/engine.rs` writes it.
const AGAIN: &str = "start again";

/// The result of a decision for the person, also a stop by a wall.
const PERSON: &str = "for the person";

/// The line of a decision that a wall stops.
const WALL_LINE: &str = "For the person: a wall holds. Start again: y";

/// The dollars of each Claude line of the runs A and B.
const DOLLARS: f64 = 1.25;

/// The tool of a log line. `Free` is a Claude line with no cost.
/// `Person` is an answer of the person. `Nobody` is a line of a
/// command, or a question that `skip_if` skips.
#[derive(Clone, Copy)]
enum Who {
    Claude,
    Free,
    Codex,
    Person,
    Nobody,
}

/// One log line: the time on `DAY`, the step, the result and the tool.
type Line = (&'static str, &'static str, bool, Who);

/// The log of run A of alpha. The second build uses Codex.
const LOG_A: [Line; 6] = [
    ("10:02:00Z", "test_before", true, Who::Claude),
    ("10:04:00Z", "plan", true, Who::Claude),
    ("10:20:00Z", "look_at_tests", true, Who::Person),
    ("10:30:00Z", "build", false, Who::Claude),
    ("10:45:00Z", "build", true, Who::Codex),
    ("11:10:00Z", "approval", false, Who::Person),
];

/// The log of run B. The second build uses Claude. `skip_if` skips
/// the second question at `look_at_tests`: it is no answer.
const LOG_B: [Line; 7] = [
    ("12:02:00Z", "test_before", true, Who::Codex),
    ("12:04:00Z", "plan", true, Who::Codex),
    ("12:10:00Z", "look_at_tests", true, Who::Person),
    ("12:15:00Z", "build", false, Who::Codex),
    ("12:17:00Z", "look_at_tests", true, Who::Nobody),
    ("12:20:00Z", "build", true, Who::Claude),
    ("12:25:00Z", "approval", true, Who::Person),
];

/// The log of run C. The fan writes the lines of its parts in the
/// sequence of its list, all with the same time. `check_safety` is
/// the first part with a bad result.
const LOG_C: [Line; 12] = [
    ("13:00:30Z", "test_before", true, Who::Free),
    ("13:01:00Z", "plan", true, Who::Free),
    ("13:05:00Z", "look_at_tests", false, Who::Person),
    ("13:08:00Z", "check_no", false, Who::Free),
    ("13:10:00Z", "check_tests", true, Who::Free),
    ("13:10:00Z", "check_safety", false, Who::Free),
    ("13:10:00Z", "check_review", false, Who::Free),
    ("13:25:00Z", "save_lessons", true, Who::Nobody),
    ("13:26:00Z", "save_lessons", true, Who::Nobody),
    ("13:27:00Z", "tidy_lessons", true, Who::Nobody),
    ("13:28:00Z", "tidy_lessons", false, Who::Nobody),
    ("13:40:00Z", "no_locked_files", false, Who::Nobody),
];

/// The log of the run of beta: two command lines.
const LOG_BETA: [Line; 2] = [
    ("10:01:00Z", "copy", true, Who::Nobody),
    ("10:02:00Z", "size_check", true, Who::Nobody),
];

/// The events of run A: two waits, stops, a kill and a close.
const EVENTS_A: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T10:05:00.5Z","event":"asked","step":"look_at_tests"}
{"seq":3,"time":"2025-12-01T10:20:00Z","event":"answered","step":"look_at_tests","ok":true}
{"seq":4,"time":"2025-12-01T10:30:00Z","event":"stopped","step":"build","why":"problem"}
{"seq":5,"time":"2025-12-01T10:40:00Z","event":"resumed","step":"build","by":"inspector"}
{"seq":6,"time":"2025-12-01T10:50:00Z","event":"stopped","step":"build","why":"kill"}
{"seq":7,"time":"2025-12-01T10:50:00Z","event":"repaired","step":"build","last_alive":"2025-12-01T10:49:58Z"}
{"seq":8,"time":"2025-12-01T11:02:00Z","event":"resumed","step":"build","by":"chat"}
{"seq":9,"time":"2025-12-01T11:05:00Z","event":"asked","step":"approval"}
{"seq":10,"time":"2025-12-01T11:10:00Z","event":"answered","step":"approval","ok":false}
{"seq":11,"time":"2025-12-01T11:10:00Z","event":"stopped","step":"approval","why":"person_no"}
{"seq":12,"time":"2025-12-01T11:25:00Z","event":"closed","by":"clean"}
"#;

/// The exit line of the chat for the kill of run A: `SIGKILL`.
const EXIT_LINE: &str = "exit 137 2025-12-01T10:49:59Z\n";

/// The events of run B.
const EVENTS_B: &str = r#"
{"seq":1,"time":"2025-12-01T12:00:00Z","event":"started","tool":"codex","queue_file":"q.txt"}
{"seq":2,"time":"2025-12-01T12:30:00Z","event":"done"}
"#;

/// The events of run C: a stop that stays open.
const EVENTS_C: &str = r#"
{"seq":1,"time":"2025-12-01T13:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T13:40:00Z","event":"stopped","step":"no_locked_files","why":"problem"}
"#;

/// A clock step of 120 seconds, and three sleep samples. Run A
/// starts at 10:00 and ends at 11:25, so it slept 250 - 100 = 150.
const CLOCK_ROWS: &str = "
INSERT OR REPLACE INTO clock_steps VALUES ('2025-12-01T10:15:00Z', 120.0);
INSERT OR REPLACE INTO sleep_samples VALUES ('2025-12-01T09:59:00Z', 100.0);
INSERT OR REPLACE INTO sleep_samples VALUES ('2025-12-01T10:30:00Z', 250.0);
INSERT OR REPLACE INTO sleep_samples VALUES ('2025-12-01T12:45:00Z', 900.0);
";

/// Runs the SQL on stdin on the database `sys.argv[1]`, and writes.
const ADD_ROWS: &str = r"
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
con.executescript(sys.stdin.read())
con.commit()
";

/// The cell types of a table that show a text as plain text.
const PLAIN_CELLS: [&str; 9] = [
    "auto",
    "color-text",
    "color-background",
    "color-background-solid",
    "gauge",
    "basic",
    "gradient-gauge",
    "lcd-gauge",
    "sparkline",
];

/// Runs each SQL text of the JSON list on stdin on the database
/// `sys.argv[1]`, read-only. Prints the error or null, the column
/// names and the rows of each query.
const RUN_ALL: &str = r"
import json, pathlib, sqlite3, sys
uri = pathlib.Path(sys.argv[1]).resolve().as_uri() + '?mode=ro'
con = sqlite3.connect(uri, uri=True)
found = []
for sql in json.load(sys.stdin):
    try:
        cur = con.execute(sql)
        cols = [d[0] for d in cur.description or []]
        rows = [list(r) for r in cur.fetchall()]
        found.append([None, cols, rows])
    except Exception as e:
        found.append([str(e), [], []])
print(json.dumps(found, default=str))
";

/// Prints the launchd file `sys.argv[1]` as JSON.
const PLIST: &str = r"
import json, plistlib, sys
with open(sys.argv[1], 'rb') as f:
    print(json.dumps(plistlib.load(f), default=str))
";

// ---------------------------------------------------------------------
// Helpers

/// The fixture and the database that the exporter built from it.
struct Fixture {
    /// The temp folder of the fixture.
    _dir: common::TempDir,
    /// The database.
    db: PathBuf,
    /// The value of the template `run` for run A of alpha.
    run_a: String,
    /// The value of the template `run` for the run of beta.
    beta_a: String,
    /// The standard output of the exporter.
    metrics: String,
}

/// A new empty folder in the temp folder, with its full path.
fn folder() -> common::TempDir {
    common::temp_folder("dashboards")
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// True if `python3` with `sqlite3` and `plistlib` cannot run here.
/// With the value `CI` in the environment, the test fails.
#[allow(clippy::print_stderr)]
fn skip() -> bool {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", "import sqlite3, plistlib"]);
    let ok = py.output().is_ok_and(|o| o.status.success());
    let ci = env::var_os("CI").is_some();
    assert!(ok || !ci, "python3 cannot run, and CI is set");
    if !ok {
        eprintln!("skipped: python3 cannot run here");
    }
    !ok
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The text of a value. A text stays as it is.
fn flat_value(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The full time of `time` on the day of the fixture.
fn at(time: &str) -> String {
    format!("{DAY}{time}")
}

/// The task of the runs A and B. Its first line has 300 characters.
fn task() -> String {
    let head = "abcdefghij".repeat(30);
    format!("{head}\nFiles: a.rs\nTest command: cargo test\n")
}

/// The first 200 characters of the task of run A.
fn title_head() -> String {
    task().chars().take(TITLE_CHARS).collect()
}

/// The text of a `state.json`. `cost` holds the dollars, `tokens_in`
/// and `tokens_out`. The dollars are the sum of the log lines and the
/// inspector decisions of the run, as `inspect()` adds them.
fn state(task: &str, tool: &str, status: &str, cost: (f64, u32, u32)) -> String {
    let (dollars, tokens_in, tokens_out) = cost;
    let total = serde_json::json!({
        "workers": 3, "seconds": 120.5, "dollars": dollars,
        "tokens_in": tokens_in, "tokens_out": tokens_out, "no_cost": 0
    });
    let value = serde_json::json!({
        "task": task, "tool": tool, "status": status,
        "at": "approval", "note": "", "since": "",
        "starts": 1, "total": total
    });
    value.to_string()
}

/// A log line. A Claude line has dollars, turns, a model and tokens.
/// A Codex line has tokens and no dollars, turns or model.
fn log_line(time: &str, step: &str, ok: bool, summary: &str, who: Who) -> String {
    let mut line = serde_json::json!({
        "time": time, "step": step, "ok": ok,
        "seconds": 240.5, "summary": summary
    });
    let (dollars, tokens) = match who {
        Who::Claude => (Some(DOLLARS), 1000),
        Who::Free => (Some(0.0), 0),
        Who::Codex => (None, 1000),
        Who::Person | Who::Nobody => return line.to_string(),
    };
    let map = line.as_object_mut().unwrap();
    map.insert("worker_seconds".to_owned(), Value::from(230.5));
    map.insert("tokens_in".to_owned(), Value::from(tokens));
    map.insert("tokens_out".to_owned(), Value::from(tokens / 5));
    if let Some(dollars) = dollars {
        map.insert("dollars".to_owned(), Value::from(dollars));
        map.insert("turns".to_owned(), Value::from(12));
        map.insert("model".to_owned(), Value::from("opus"));
    }
    line.to_string()
}

/// The text of a `log.jsonl` with the lines `lines`. An answer of the
/// person and a skipped question get their own summary.
fn log(lines: &[Line], summary: &str) -> String {
    let mut text = String::new();
    for &(time, step, ok, who) in lines {
        let said = match who {
            Who::Person if ok => SAID_YES,
            Who::Person => SAID_NO,
            Who::Nobody if step == "look_at_tests" => SKIPPED,
            _ => summary,
        };
        text.push_str(&log_line(&at(time), step, ok, said, who));
        text.push('\n');
    }
    text
}

/// A line of `inspector.jsonl` for the step `build`, as `src/engine.rs`
/// writes it. A stop by a wall has the result `for the person`.
fn decision(time: &str, result: &str, wall: &str) -> Value {
    let line = if result == AGAIN {
        "Start again: x"
    } else {
        WALL_LINE
    };
    serde_json::json!({
        "time": at(time), "step": "build",
        "result": result, "cause": "c", "proof": "p",
        "line": line, "wall": wall, "seconds": 30.5,
        "dollars": 0.5, "starts": 1
    })
}

/// The text of a JSONL file with the lines `list`.
fn lines(list: &[Value]) -> String {
    let mut text = String::new();
    for d in list {
        text.push_str(&d.to_string());
        text.push('\n');
    }
    text
}

/// The decisions of run A. The next build line after the first
/// decision is bad. After the second, it is good. A wall stops the
/// third.
fn record_a() -> String {
    let mut one = decision("10:29:00Z", AGAIN, "none");
    one["cause"] = Value::from(CAUSE);
    let two = decision("10:31:00Z", AGAIN, "none");
    let three = decision("10:46:00Z", PERSON, "max_starts");
    lines(&[one, two, three])
}

/// The decision of run C: a stop for a changed paper.
fn record_c() -> String {
    lines(&[decision("13:39:00Z", PERSON, "changed_paper")])
}

/// The decision of the run of beta, with no cost.
fn record_beta() -> String {
    let mut one = decision("10:03:00Z", PERSON, "no_start");
    one["cause"] = Value::from(BETA_CAUSE);
    one["proof"] = Value::from(BETA_PROOF);
    one["line"] = Value::from(BETA_LINE);
    one["dollars"] = Value::from(0.0);
    lines(&[one])
}

/// The fixture: the project alpha has the runs A, B and C. The
/// project beta has one run with the id of run A. The dollars of each
/// `state.json` are the sum of its log lines and its inspector
/// decisions. Gives the folders of alpha and beta.
fn fixture(dir: &Path) -> (PathBuf, PathBuf) {
    let alpha = dir.join("projects/alpha");
    let runs = alpha.join(".codeumbrella/runs");
    let first = runs.join(RUN_A);
    // $3.75 of log lines and three decisions of $0.50.
    let stopped = state(&task(), "claude", "Stopped", (5.25, 4000, 800));
    write(&first.join("state.json"), &stopped);
    write(&first.join("log.jsonl"), &log(&LOG_A, SUMMARY));
    write(&first.join("events.jsonl"), EVENTS_A.trim_start());
    write(&first.join("inspector.jsonl"), &record_a());
    let out = alpha.join(".codeumbrella/out-1.txt");
    write(&out, EXIT_LINE);
    let codex = runs.join(RUN_B);
    let done = state(&task(), "codex", "Done", (1.25, 4000, 800));
    write(&codex.join("state.json"), &done);
    write(&codex.join("log.jsonl"), &log(&LOG_B, OTHER_SUMMARY));
    write(&codex.join("events.jsonl"), EVENTS_B.trim_start());
    let other = runs.join(RUN_C);
    // No cost in the log lines and one decision of $0.50.
    let halted = state(OTHER_TASK, "claude", "Stopped", (0.5, 0, 0));
    write(&other.join("state.json"), &halted);
    write(&other.join("log.jsonl"), &log(&LOG_C, "c summary"));
    write(&other.join("events.jsonl"), EVENTS_C.trim_start());
    write(&other.join("inspector.jsonl"), &record_c());
    let beta = dir.join("projects/beta");
    let same = beta.join(".codeumbrella/runs").join(RUN_A);
    let running = state(BETA_TASK, "claude", "Running", (0.0, 0, 0));
    write(&same.join("state.json"), &running);
    write(&same.join("log.jsonl"), &log(&LOG_BETA, BETA_SUMMARY));
    write(&same.join("inspector.jsonl"), &record_beta());
    (alpha, beta)
}

/// The fixture in a new temp folder, and the database that the
/// exporter built from it. `extra` goes to the exporter.
fn database(extra: &[&str]) -> Fixture {
    let dir = folder();
    let (alpha, beta) = fixture(&dir);
    let db = dir.join("metrics.db");
    let mut cmd = Command::new("python3");
    cmd.arg("-I");
    cmd.arg(root().join("scripts/metrics-exporter"));
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("data"));
    cmd.args(["--once", "--no-notify", "--db"]).arg(&db);
    for project in [&alpha, &beta] {
        cmd.arg("--project").arg(project);
    }
    cmd.args(extra);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let run_a = format!("{}/{RUN_A}", alpha.display());
    let beta_a = format!("{}/{RUN_A}", beta.display());
    let metrics = stdout(&out);
    Fixture {
        _dir: dir,
        db,
        run_a,
        beta_a,
        metrics,
    }
}

/// Runs each query in `sql` on the database, read-only. Gives one
/// array for each query: the error or null, the columns and the rows.
fn run_all(db: &Path, sql: &[String]) -> Vec<Value> {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", RUN_ALL]).arg(db);
    py.stdin(Stdio::piped()).stdout(Stdio::piped());
    py.stderr(Stdio::piped());
    let mut child = py.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let list = serde_json::to_string(sql).unwrap();
    input.write_all(list.as_bytes()).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let found: Value = serde_json::from_str(&stdout(&out)).unwrap();
    found.as_array().unwrap().clone()
}

/// Runs each SQL query of the dashboards on `db`, with `run` for the
/// marker. Gives the answers.
fn all_answers(db: &Path, run: &str) -> Vec<Value> {
    let mut filled = Vec::new();
    for sql in queries() {
        filled.push(sql.replace(MARKER, run));
    }
    run_all(db, &filled)
}

/// Each cell of the SQL queries with the marker, for the run `run`.
fn browser_cells(db: &Path, run: &str) -> Vec<Value> {
    let mut marked = Vec::new();
    for sql in queries() {
        if sql.contains(MARKER) {
            marked.push(sql.replace(MARKER, run));
        }
    }
    cells(&run_all(db, &marked))
}

/// The SQL queries of the targets of `panel`, with `run` for the marker.
fn panel_sql(panel: &Value, run: &str) -> Vec<String> {
    let mut texts = Vec::new();
    values_at(&panel["targets"], "queryText", &mut texts);
    let mut found = Vec::new();
    for text in texts {
        let text = text.as_str().unwrap_or_default();
        found.push(text.replace(MARKER, run));
    }
    found
}

/// The answers of the SQL queries of the panels with the title `title`.
fn panel_answers(fix: &Fixture, title: &str) -> Vec<Value> {
    let mut sql = Vec::new();
    for panel in panels() {
        if panel["title"] == title {
            sql.extend(panel_sql(&panel, &fix.run_a));
        }
    }
    assert!(!sql.is_empty(), "no SQL panel {title}");
    run_all(&fix.db, &sql)
}

/// Each cell of each row of each answer.
fn cells(found: &[Value]) -> Vec<Value> {
    let mut all = Vec::new();
    for answer in found {
        for row in answer[2].as_array().unwrap() {
            all.extend(row.as_array().unwrap().iter().cloned());
        }
    }
    all
}

/// Each cell in the column `name` of each answer.
fn column(found: &[Value], name: &str) -> Vec<Value> {
    let mut all = Vec::new();
    for answer in found {
        let cols = answer[1].as_array().unwrap();
        let Some(at) = cols.iter().position(|c| c == name) else {
            continue;
        };
        for row in answer[2].as_array().unwrap() {
            all.push(row[at].clone());
        }
    }
    all
}

/// The pairs of the columns `first` and `second`, in each answer that
/// has both columns.
fn pairs(found: &[Value], first: &str, second: &str) -> Vec<(Value, Value)> {
    let mut all = Vec::new();
    for answer in found {
        let cols = answer[1].as_array().unwrap();
        let one = cols.iter().position(|c| c == first);
        let two = cols.iter().position(|c| c == second);
        let (Some(one), Some(two)) = (one, two) else {
            continue;
        };
        for row in answer[2].as_array().unwrap() {
            all.push((row[one].clone(), row[two].clone()));
        }
    }
    all
}

/// The cells of the columns `names`, row by row, in each answer that
/// has all of them.
fn rows_with(found: &[Value], names: &[&str]) -> Vec<Vec<Value>> {
    let mut all = Vec::new();
    for answer in found {
        let cols = answer[1].as_array().unwrap();
        let at: Option<Vec<usize>> = names
            .iter()
            .map(|n| cols.iter().position(|c| c == *n))
            .collect();
        let Some(at) = at else {
            continue;
        };
        for row in answer[2].as_array().unwrap() {
            all.push(at.iter().map(|i| row[*i].clone()).collect());
        }
    }
    all
}

/// True if `value` is a number within 0.01 of `want`.
fn near(value: &Value, want: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - want).abs() <= 0.01)
}

/// The sum of the column `name` in each answer that has it.
fn sums(found: &[Value], name: &str) -> Vec<f64> {
    let mut all = Vec::new();
    for answer in found {
        let cols = answer[1].as_array().unwrap();
        let Some(at) = cols.iter().position(|c| c == name) else {
            continue;
        };
        let mut sum = 0.0;
        for row in answer[2].as_array().unwrap() {
            sum += row[at].as_f64().unwrap_or_default();
        }
        all.push(sum);
    }
    all
}

/// The sums of `cost_dollars` and `cost_tokens` in each answer that
/// also has the column `key`.
fn cost_sums(found: &[Value], key: &str) -> Vec<(f64, f64)> {
    let names = [key, "cost_dollars", "cost_tokens"];
    let mut all = Vec::new();
    for answer in found {
        let one = rows_with(std::slice::from_ref(answer), &names);
        let mut dollars = 0.0;
        let mut tokens = 0.0;
        for row in &one {
            dollars += row[1].as_f64().unwrap_or_default();
            tokens += row[2].as_f64().unwrap_or_default();
        }
        if !one.is_empty() {
            all.push((dollars, tokens));
        }
    }
    all
}

/// True if a row of `found` has the cells `want`, in this sequence.
/// A number cell matches a number within 0.01.
fn has_row(found: &[Vec<Value>], want: &[Value]) -> bool {
    found.iter().any(|row| {
        row.iter().zip(want).all(|(cell, item)| match item {
            Value::Number(n) => near(cell, n.as_f64().unwrap()),
            other => cell == other,
        })
    })
}

/// True if no row has the text `first` and a count above 0.
fn no_count(found: &[Vec<Value>], first: &str) -> bool {
    !found.iter().any(|row| {
        let count = row[1].as_f64().unwrap_or_default();
        row[0] == first && count > 0.5
    })
}

/// Runs the SQL text `sql` on the database `db`, and writes.
fn add_rows(db: &Path, sql: &str) {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", ADD_ROWS]).arg(db);
    py.stdin(Stdio::piped()).stdout(Stdio::piped());
    py.stderr(Stdio::piped());
    let mut child = py.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(sql.as_bytes()).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

/// The database of the fixture, with the rows of `CLOCK_ROWS`.
fn clock_database() -> Fixture {
    let fix = database(&[]);
    add_rows(&fix.db, CLOCK_ROWS);
    fix
}

/// The SQL text that adds one line of the step `step` to run A of
/// the project `project`. `dollars` is a number or `NULL`.
fn step_row(project: &str, line: usize, step: &str, dollars: &str) -> String {
    let cols = "project, run_id, line, time, step, ok, seconds, \
                dollars, model, tokens_in, tokens_out, summary";
    let time = at("09:00:00Z");
    let values = format!(
        "'{project}', '{RUN_A}', {line}, '{time}', '{step}', 1, 1.0, \
         {dollars}, 'opus', 0, 0, 's'"
    );
    format!("INSERT INTO steps ({cols}) VALUES ({values});\n")
}

/// Each panel with the columns of the answer of each of its SQL
/// queries, for run A of alpha.
fn panel_columns(fix: &Fixture) -> Vec<(Value, Vec<String>)> {
    let mut owners = Vec::new();
    let mut sql = Vec::new();
    for panel in panels() {
        for text in panel_sql(&panel, &fix.run_a) {
            owners.push(panel.clone());
            sql.push(text);
        }
    }
    let found = run_all(&fix.db, &sql);
    let mut all = Vec::new();
    for (panel, answer) in owners.into_iter().zip(found) {
        let list = answer[1].as_array().cloned();
        let list = list.unwrap_or_default();
        let cols: Vec<String> = list.iter().map(flat_value).collect();
        all.push((panel, cols));
    }
    all
}

/// The type of a cell option: a text, or an object with `type`.
/// No type is the type `auto`.
fn kind_of(value: &Value) -> String {
    let kind = value.get("type").unwrap_or(value);
    kind.as_str().unwrap_or("auto").to_owned()
}

/// Each cell type in `value`, at each depth. It reads `cellOptions`,
/// `custom.displayMode` and the overrides of both.
fn cell_kinds(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(kind) = map.get("cellOptions") {
                found.push(kind_of(kind));
            }
            let custom = map.get("custom");
            if let Some(mode) = custom.and_then(|c| c.get("displayMode")) {
                found.push(kind_of(mode));
            }
            let id = map.get("id").and_then(Value::as_str);
            let id = id.unwrap_or_default();
            let cell = id.starts_with("custom.cellOptions");
            if cell || id == "custom.displayMode" {
                let item = map.get("value").cloned().unwrap_or_default();
                found.push(kind_of(&item));
            }
            for item in map.values() {
                cell_kinds(item, found);
            }
        }
        Value::Array(list) => {
            for item in list {
                cell_kinds(item, found);
            }
        }
        _ => {}
    }
}

/// True if `sql` has the name `word` as a whole word.
fn names_word(sql: &str, word: &str) -> bool {
    let part = |c: char| !(c.is_ascii_alphanumeric() || c == '_');
    sql.split(part).any(|w| w.eq_ignore_ascii_case(word))
}

fn json_file(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap();
    let msg = format!("{} is no JSON", path.display());
    serde_json::from_str(&text).expect(&msg)
}

fn yaml_file(rel: &str) -> Value {
    let text = fs::read_to_string(root().join(rel)).unwrap();
    let msg = format!("{rel} is no YAML");
    yaml_serde::from_str(&text).expect(&msg)
}

/// The JSON of each dashboard file.
fn dashboards() -> Vec<Value> {
    let dir = root().join(DASHBOARDS);
    let mut found = Vec::new();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            found.push(json_file(&path));
        }
    }
    assert!(!found.is_empty(), "no dashboard file");
    found
}

/// Each value under the key `key` in `value`, at each depth.
fn values_at(value: &Value, key: &str, found: &mut Vec<Value>) {
    match value {
        Value::Object(map) => {
            for (name, item) in map {
                if name == key {
                    found.push(item.clone());
                }
                values_at(item, key, found);
            }
        }
        Value::Array(list) => {
            for item in list {
                values_at(item, key, found);
            }
        }
        _ => {}
    }
}

/// Each value under the key `key` in all the dashboards.
fn all_at(key: &str) -> Vec<Value> {
    let mut found = Vec::new();
    for board in dashboards() {
        values_at(&board, key, &mut found);
    }
    found
}

/// The `query` of each template of the `SQLite` datasource in all the
/// dashboards. The plugin reads such a `query` as a text.
fn template_queries() -> Vec<String> {
    let mut found = Vec::new();
    for templating in all_at("templating") {
        let list = templating["list"].as_array().cloned();
        for item in list.unwrap_or_default() {
            if item["datasource"]["type"] != SQLITE {
                continue;
            }
            let text = item["query"].as_str();
            let text = text.expect("a template query is a text");
            found.push(text.to_owned());
        }
    }
    found
}

/// Each SQL query of the dashboards, also the query of each template.
fn queries() -> Vec<String> {
    let mut found = template_queries();
    for key in ["queryText", "rawQueryText"] {
        for item in all_at(key) {
            let text = item.as_str().expect("a query is a text");
            found.push(text.to_owned());
        }
    }
    assert!(!found.is_empty(), "no SQL query");
    found.sort();
    found.dedup();
    found
}

/// Each panel of `value`, also each panel in a row.
fn panels_of(value: &Value, found: &mut Vec<Value>) {
    let Some(list) = value.get("panels").and_then(Value::as_array) else {
        return;
    };
    for panel in list {
        found.push(panel.clone());
        panels_of(panel, found);
    }
}

/// Each panel of all the dashboards.
fn panels() -> Vec<Value> {
    let mut found = Vec::new();
    for board in dashboards() {
        panels_of(&board, &mut found);
    }
    found
}

/// True if `panel` has a threshold step with the value 200.
fn has_limit(panel: &Value) -> bool {
    let mut found = Vec::new();
    values_at(panel, "thresholds", &mut found);
    let mut values = Vec::new();
    for thresholds in found {
        values_at(&thresholds, "value", &mut values);
    }
    values.iter().any(|v| near(v, 200.0))
}

/// True if `sql` has a Grafana marker, such as `$name` or `${name}`.
fn has_marker(sql: &str) -> bool {
    let chars: Vec<char> = sql.chars().collect();
    chars.windows(2).any(|pair| {
        let next = pair[1];
        let name = next.is_ascii_alphabetic() || next == '_';
        pair[0] == '$' && (name || next == '{')
    })
}

/// Each name that starts with `codeumbrella_` in `expr`.
fn metric_names(expr: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (at, _) in expr.match_indices("codeumbrella_") {
        let tail = &expr[at..];
        let part = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
        found.push(tail.chars().take_while(part).collect());
    }
    found
}

/// The datasources of the provisioning file.
fn datasources() -> Vec<Value> {
    let file = yaml_file(SOURCES);
    let list = file["datasources"].as_array();
    list.cloned().unwrap_or_default()
}

/// The `uid` of each datasource.
fn source_uids() -> Vec<String> {
    let mut found = Vec::new();
    for source in datasources() {
        let uid = source["uid"].as_str().unwrap_or_default();
        assert!(!uid.is_empty(), "a datasource has no uid");
        found.push(uid.to_owned());
    }
    found
}

/// The datasource of the type `kind`.
fn source_of(kind: &str) -> Value {
    let sources = datasources();
    let found = sources.into_iter().find(|s| s["type"] == kind);
    found.expect("no datasource of this type")
}

fn compose() -> Value {
    yaml_file(COMPOSE)
}

/// The service `name` of the compose file.
fn service(name: &str) -> Value {
    let file = compose();
    let found = file["services"][name].clone();
    assert!(found.is_object(), "no service {name}");
    found
}

/// The volumes of a service: the host side, the side in the
/// container and the mode of each.
fn volumes(server: &Value) -> Vec<(String, String, String)> {
    let mut found = Vec::new();
    let list = server["volumes"].as_array().cloned();
    for item in list.unwrap_or_default() {
        let text = item.as_str().expect("a volume is a text");
        let mut parts = text.rsplitn(3, ':');
        let mode = parts.next().unwrap_or_default().to_owned();
        let inside = parts.next().unwrap_or_default().to_owned();
        let host = parts.next().unwrap_or_default().to_owned();
        found.push((host, inside, mode));
    }
    found
}

/// True if `tag` is a version with three numbers, such as `v3.5.0`.
fn exact(tag: &str) -> bool {
    let bare = tag.strip_prefix('v').unwrap_or(tag);
    let parts: Vec<&str> = bare.split('.').collect();
    let digits = |p: &&str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    parts.len() == 3 && parts.iter().all(digits)
}

/// The launchd file `rel` as JSON.
fn plist(rel: &str) -> Value {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", PLIST]).arg(root().join(rel));
    let out = py.output().unwrap();
    assert!(out.status.success(), "{rel}: {}", stderr(&out));
    serde_json::from_str(&stdout(&out)).unwrap()
}

/// The words of the list `ProgramArguments` of a launchd file.
fn words(list: &Value) -> Vec<String> {
    let mut found = Vec::new();
    let args = list["ProgramArguments"].as_array().cloned();
    for arg in args.unwrap_or_default() {
        let text = arg.as_str().unwrap_or_default();
        for word in text.split_whitespace() {
            found.push(word.to_owned());
        }
    }
    found
}

/// Checks that the Claude settings `file` deny the folders `PRIVATE`.
fn claude_denies(file: &Value, name: &str) {
    let deny = file["permissions"]["deny"].to_string();
    for folder in PRIVATE {
        let rule = format!("\"Read({folder}/**)\"");
        assert!(deny.contains(&rule), "{name}: {rule}");
    }
    let sandbox = &file["sandbox"]["filesystem"]["denyRead"];
    if sandbox.is_array() {
        let list = sandbox.to_string();
        for folder in PRIVATE {
            let item = format!("\"{folder}\"");
            assert!(list.contains(&item), "{name}: {item}");
        }
    }
}

// ---------------------------------------------------------------------
// The SQL queries of the dashboards

#[test]
fn each_sql_query_of_the_dashboards_runs_with_no_error() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let mut filled = Vec::new();
    for sql in queries() {
        let text = sql.replace(MARKER, &fix.run_a);
        assert!(!has_marker(&text), "a Grafana marker: {sql}");
        filled.push(text);
    }
    let found = run_all(&fix.db, &filled);
    assert_eq!(found.len(), filled.len());
    for (sql, answer) in filled.iter().zip(&found) {
        assert!(answer[0].is_null(), "{sql}\n{}", answer[0]);
    }
}

/// Asks Hollis for the numbers, and compares each chart with its own question.
const HOLLIS: &str = r"
import json, os, sqlite3, sys
root, db = sys.argv[1:]
sys.path.insert(0, root + '/monitoring/hollis')
import facts
facts.DATABASE, facts.EXPORTER, facts.CONFIG = db, 'http://127.0.0.1:9/', '/nothing'
# The folder of `alpha` is gone, but the database has its titles.
facts.projects = lambda hidden: []
facts.HIDDEN['known'] = set()
charts = {x['title']: x for x in facts.numbers(['alpha'])}
c = sqlite3.connect(db)
panels, group = [], ''
for p in json.load(open(root + '/monitoring/grafana/dashboards/codeumbrella.json'))['panels']:
    group = p['title'] if p['type'] == 'row' else group
    if p['type'] != 'row' and group != 'Run browser':
        panels.append(p)
assert [p['title'] for p in panels] == list(charts), list(charts)
for p in panels:
    sql, got = p['targets'][0].get('queryText'), charts[p['title']]
    if not sql:
        assert got['rows'] == [], got  # no exporter, no number
        continue
    want = c.execute(sql).fetchall()
    assert len(got['rows']) == len(want), p['title']
    for a, b in zip(got['rows'], want):
        for name, x, y in zip(got['columns'], a, b):
            assert x == (os.path.basename(y) if name == 'project' else y) or name == 'title', (p['title'], x, y)
tasks = {r[0]: r[1] for r in charts['Cost of each task over all its runs']['rows']}
assert tasks['alpha'] == 'Hidden task' != tasks['beta'], tasks
assert any('COST' in l for l in facts.told(list(charts.values())))
# The page adds up the rows of a chart, so it does not get the row of the total.
rows = [['t', 'all of the computer', 3.0], ['t', 'no known task', 2.0], ['t', 'beta/run', 1.0]]
got = facts.parts([dict(columns=['time', 'task_run', 'cores'], rows=rows)])
assert got[0]['rows'] == rows[1:], got
facts.DATABASE = db + '.none'
assert all(x['rows'] == [] for x in facts.numbers())
";

#[test]
fn hollis_tells_the_same_numbers_as_the_dashboards() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let out = Command::new("python3")
        .args(["-I", "-B", "-c", HOLLIS])
        .arg(root())
        .arg(&fix.db)
        .output()
        .expect("python3");
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn the_run_browser_shows_the_task_steps_events_and_decisions_of_a_run() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let all = browser_cells(&fix.db, &fix.run_a);
    assert!(all.contains(&Value::String(task())), "no full task");
    for want in [SUMMARY, CAUSE, "repaired"] {
        let item = Value::String(want.to_owned());
        assert!(all.contains(&item), "no {want}");
    }
    for other in [OTHER_SUMMARY, BETA_SUMMARY] {
        let item = Value::String(other.to_owned());
        assert!(!all.contains(&item), "a step of {other}");
    }
    // The run of beta has the same run id as run A of alpha.
    let all = browser_cells(&fix.db, &fix.beta_a);
    for want in [BETA_SUMMARY, BETA_CAUSE] {
        let item = Value::String(want.to_owned());
        assert!(all.contains(&item), "no {want}");
    }
    let item = Value::String(SUMMARY.to_owned());
    assert!(!all.contains(&item), "a step of alpha");
}

#[test]
fn the_template_value_run_names_the_project_and_the_run() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let mut sql = Vec::new();
    for templating in all_at("templating") {
        let list = templating["list"].as_array().cloned();
        for item in list.unwrap_or_default() {
            if item["name"] == "run" {
                let text = item["query"].as_str();
                sql.push(text.unwrap_or_default().to_owned());
            }
        }
    }
    assert_eq!(sql.len(), 1, "{sql:?}");
    let all = cells(&run_all(&fix.db, &sql));
    for want in [&fix.run_a, &fix.beta_a] {
        let item = Value::String(want.clone());
        assert!(all.contains(&item), "{want}: {all:?}");
    }
}

#[test]
fn no_panel_shows_the_text_of_a_hidden_project() {
    if skip() {
        return;
    }
    let fix = database(&["--hide-text", "beta"]);
    let mut all = Vec::new();
    for run in [&fix.run_a, &fix.beta_a] {
        all.extend(cells(&all_answers(&fix.db, run)));
    }
    for cell in &all {
        let text = cell.as_str().unwrap_or_default();
        for hidden in HIDDEN {
            assert!(!text.contains(hidden), "{hidden}");
        }
    }
    let shown = Value::String(SUMMARY.to_owned());
    assert!(all.contains(&shown), "no summary of alpha");
}

#[test]
fn a_table_shows_a_title_of_200_characters_at_most_and_wraps_it() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let titles = column(&answers, "title");
    let head = Value::String(title_head());
    assert!(titles.contains(&head), "{titles:?}");
    for title in &titles {
        let text = title.as_str().unwrap_or_default();
        assert!(text.chars().count() <= TITLE_CHARS, "{text}");
    }
    let wrap = all_at("wrapText");
    assert!(wrap.contains(&Value::Bool(true)), "no wrapped column");
}

#[test]
fn the_cost_of_a_task_counts_each_of_its_runs() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let found = pairs(&answers, "title", "runs");
    let want = (Value::String(title_head()), Value::from(2));
    assert!(found.contains(&want), "{found:?}");
    // The runs A and B: $5.25 and $1.25, 4800 tokens each.
    let names = ["title", "runs", "task_dollars", "task_tokens"];
    let found = rows_with(&answers, &names);
    let head = Value::String(title_head());
    let want = [head, Value::from(2), Value::from(6.5)];
    assert!(has_row(&found, &want), "{found:?}");
    let hit = found.iter().any(|r| near(&r[3], 9600.0));
    assert!(hit, "{found:?}");
}

#[test]
fn a_panel_shows_the_wait_of_each_question_type() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let names = ["step", "wait_seconds"];
    let found = rows_with(&all_answers(&fix.db, &fix.run_a), &names);
    // A wait can lose the part of a second of its times.
    let close = |v: &Value, want: f64| v.as_f64().is_some_and(|v| (v - want).abs() < 1.0);
    for (step, secs) in [("look_at_tests", 899.5), ("approval", 300.0)] {
        let hit = found.iter().any(|r| r[0] == step && close(&r[1], secs));
        assert!(hit, "{step}: {found:?}");
    }
}

#[test]
fn a_panel_shows_the_time_to_close_a_stop_and_who_closed_it() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let names = ["how", "by", "close_seconds"];
    let found = rows_with(&all_answers(&fix.db, &fix.run_a), &names);
    let want = [
        ("resumed", "inspector", 600.0),
        ("resumed", "chat", 720.0),
        ("closed", "clean", 900.0),
    ];
    for (how, by, secs) in want {
        let hit = found
            .iter()
            .any(|r| r[0] == how && r[1] == by && near(&r[2], secs));
        assert!(hit, "{how} {by}: {found:?}");
    }
}

#[test]
fn the_fix_rate_counts_each_start_again_with_a_good_next_line() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let names = ["fixed", "decisions"];
    let found = rows_with(&all_answers(&fix.db, &fix.run_a), &names);
    let hit = found.iter().any(|r| near(&r[0], 1.0) && near(&r[1], 2.0));
    assert!(hit, "{found:?}");
}

#[test]
fn a_panel_shows_the_kills_by_cause_class_and_a_table_of_the_kills() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    // Run A also has a stop of the class `error` (a bad build) and
    // one of the class `person_stop` (a no at `approval`).
    let others = ["error", "person_stop"];
    let answers = panel_answers(&fix, KILLS_BY_CAUSE);
    let found = rows_with(&answers, &["cause_class", "kills"]);
    let hit = found.iter().any(|r| r[0] == "sigkill" && near(&r[1], 1.0));
    assert!(hit, "{found:?}");
    for class in others {
        assert!(no_count(&found, class), "{class}: {found:?}");
    }
    let answers = panel_answers(&fix, KILLS);
    let names = ["run_id", "step", "stopped", "cause_class", "loss_seconds"];
    let found = rows_with(&answers, &names);
    let want = vec![
        Value::from(RUN_A),
        Value::from("build"),
        Value::String(at("10:50:00Z")),
        Value::from("sigkill"),
        Value::from(2),
    ];
    assert!(has_row(&found, &want), "{found:?}");
    for row in &found {
        let class = row[3].as_str().unwrap_or_default();
        assert!(!others.contains(&class), "{found:?}");
    }
}

#[test]
fn the_claude_dollars_and_the_codex_tokens_are_in_different_panels() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let both = ["claude_dollars", "codex_tokens"];
    let mixed = answers.iter().any(|a| {
        let cols = a[1].as_array().unwrap();
        both.iter().all(|n| cols.iter().any(|c| c == *n))
    });
    assert!(!mixed, "one query has both columns");
    // The tool of each line: four Claude lines of $1.25, and four
    // Codex lines of 1200 tokens.
    for (name, want) in [("claude_dollars", 5.0), ("codex_tokens", 4800.0)] {
        let found = sums(&answers, name);
        assert!(!found.is_empty(), "no column {name}");
        for sum in &found {
            assert!((sum - want).abs() < 0.01, "{name}: {sum}");
        }
    }
}

#[test]
fn the_health_row_counts_runs_stops_tries_and_open_stops() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let found = rows_with(&answers, &["status", "runs"]);
    for (status, runs) in [("Stopped", 2), ("Done", 1), ("Running", 1)] {
        let want = [Value::from(status), Value::from(runs)];
        assert!(has_row(&found, &want), "{status}: {found:?}");
    }
    let found = rows_with(&answers, &["step", "stops"]);
    let want = [("build", 2), ("approval", 1), ("no_locked_files", 1)];
    for (step, stops) in want {
        let row = [Value::from(step), Value::from(stops)];
        assert!(has_row(&found, &row), "{step}: {found:?}");
    }
    // Run A and run B each have two build lines. The largest count in
    // one run is 2. `build` has `max_tries: 6` in the sheet.
    let found = rows_with(&answers, &["step", "tries", "max_tries"]);
    let want = [Value::from("build"), Value::from(2), Value::from(6)];
    assert!(has_row(&found, &want), "{found:?}");
    // Only the stop of run C stays open.
    let open = sums(&answers, "open_stops");
    assert!(!open.is_empty(), "no column open_stops");
    for sum in &open {
        assert!((sum - 1.0).abs() < 0.01, "open_stops: {sum}");
    }
}

#[test]
fn the_health_row_reads_the_metrics_of_the_exporter() {
    let mut names = Vec::new();
    let mut age = false;
    for expr in all_at("expr") {
        let expr = expr.as_str().unwrap_or_default();
        let compact: String = expr.split_whitespace().collect();
        age |= compact.contains(AGE);
        let found = metric_names(expr);
        for name in LABELED {
            if found.iter().any(|n| n == name) {
                let sum = format!("sum({name}");
                assert!(compact.contains(&sum), "{expr}");
            }
        }
        names.extend(found);
    }
    for name in HEALTH {
        assert!(names.iter().any(|n| n == name), "no {name}");
    }
    assert!(age, "no {AGE}");
}

#[test]
fn the_cost_row_sums_each_project_step_role_and_model() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    // Four Claude lines of $1.25. Eight worker lines of 1200 tokens.
    // The role panel also has the inspector: 4 decisions of $0.50.
    let want = [
        ("project", 5.0, Some(9600.0)),
        ("step", 5.0, Some(9600.0)),
        ("role", 7.0, Some(9600.0)),
        ("model", 5.0, None),
    ];
    for (key, dollars, tokens) in want {
        let found = cost_sums(&answers, key);
        assert!(!found.is_empty(), "no cost panel for {key}");
        for (sum, count) in &found {
            assert!((sum - dollars).abs() < 0.01, "{key}: {sum}");
            if let Some(tokens) = tokens {
                assert!((count - tokens).abs() < 0.5, "{key}: {count}");
            }
        }
    }
    let names = ["step", "cost_dollars", "cost_tokens"];
    let found = rows_with(&answers, &names);
    let want = [Value::from("build"), Value::from(2.5), Value::from(4800)];
    assert!(has_row(&found, &want), "{found:?}");
    let names = ["role", "cost_dollars"];
    let found = rows_with(&answers, &names);
    let want = [Value::from("inspector"), Value::from(2.0)];
    assert!(has_row(&found, &want), "{found:?}");
}

#[test]
fn the_cost_row_shows_the_dollars_of_runs_that_did_not_merge() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    // Run A ($5.25), run C ($0.50) and the run of beta ($0) are not
    // Done.
    let answers = all_answers(&fix.db, &fix.run_a);
    let found = sums(&answers, "unmerged_dollars");
    assert!(!found.is_empty(), "no column unmerged_dollars");
    for sum in &found {
        assert!((sum - 5.75).abs() < 0.01, "unmerged_dollars: {sum}");
    }
}

#[test]
fn the_dollars_of_a_run_are_its_log_lines_and_its_inspector() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let sql = "SELECT r.dollars, \
        (SELECT coalesce(sum(s.dollars), 0) FROM steps s \
         WHERE s.project = r.project AND s.run_id = r.run_id), \
        (SELECT coalesce(sum(i.dollars), 0) FROM inspector i \
         WHERE i.project = r.project AND i.run_id = r.run_id) \
        FROM runs r";
    let found = run_all(&fix.db, &[sql.to_owned()]);
    let rows = found[0][2].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 4, "{found:?}");
    let mut total = 0.0;
    for row in &rows {
        let run = row[0].as_f64().unwrap_or_default();
        let lines = row[1].as_f64().unwrap_or_default();
        let inspector = row[2].as_f64().unwrap_or_default();
        assert!((run - lines - inspector).abs() <= 0.01, "{row}");
        total += run;
    }
    // $5.00 of log lines and $2.00 of the inspector.
    assert!((total - 7.0).abs() <= 0.01, "{total}");
}

#[test]
fn each_cost_panel_of_the_log_lines_says_workers_only() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let mut seen = 0;
    for (panel, cols) in panel_columns(&fix) {
        let cost = COST_COLUMNS.iter().any(|c| cols.iter().any(|n| n == *c));
        // The role panel also has the row `inspector`.
        if !cost || cols.iter().any(|n| n == "role") {
            continue;
        }
        let text = panel["description"].as_str().unwrap_or_default();
        let title = &panel["title"];
        assert!(text.contains(WORKERS_ONLY), "{title}");
        seen += 1;
    }
    // The panels for each project, step and model, Claude and Codex.
    assert!(seen >= 5, "{seen} cost panels");
}

#[test]
fn the_role_and_max_tries_of_each_step_follow_the_sheet() {
    if skip() {
        return;
    }
    let graph = common::default_sheet();
    let fix = database(&[]);
    let tail = format!("/{RUN_A}");
    let alpha = fix.run_a.strip_suffix(&tail).unwrap().to_owned();
    // One line for each step of the sheet. A worker step costs $1.
    let mut sql = String::from("DELETE FROM steps; DELETE FROM inspector;\n");
    let mut want: BTreeMap<String, f64> = BTreeMap::new();
    for (n, (name, step)) in graph.steps.iter().enumerate() {
        let dollars = match &step.role {
            Some(role) => {
                *want.entry(role.clone()).or_default() += 1.0;
                "1.0"
            }
            None => "NULL",
        };
        sql.push_str(&step_row(&alpha, n + 1, name, dollars));
    }
    // A step that is not in the sheet has the role `other`.
    let last = graph.steps.len() + 1;
    sql.push_str(&step_row(&alpha, last, "not_in_sheet", "1.0"));
    want.insert("other".to_owned(), 1.0);
    add_rows(&fix.db, &sql);
    let answers = all_answers(&fix.db, &fix.run_a);
    let found = rows_with(&answers, &["role", "cost_dollars"]);
    let mut got: BTreeMap<String, f64> = BTreeMap::new();
    for row in &found {
        let dollars = row[1].as_f64().unwrap_or_default();
        *got.entry(flat_value(&row[0])).or_default() += dollars;
    }
    got.retain(|_, sum| sum.abs() > 0.01);
    let keys: Vec<&String> = got.keys().collect();
    let wanted: Vec<&String> = want.keys().collect();
    assert_eq!(keys, wanted, "{got:?}");
    for (role, sum) in &want {
        assert!((got[role] - sum).abs() <= 0.01, "{role}: {got:?}");
    }
    let found = rows_with(&answers, &["step", "max_tries"]);
    for (name, step) in &graph.steps {
        let row = found.iter().find(|r| r[0] == name.as_str());
        if let Some(limit) = step.max_tries {
            let row = row.unwrap_or_else(|| panic!("no row {name}"));
            assert!(near(&row[1], f64::from(limit)), "{name}: {row:?}");
        } else {
            let none = row.is_none_or(|r| r[1].is_null());
            assert!(none, "{name} has no max_tries: {row:?}");
        }
    }
}

#[test]
fn each_table_that_shows_a_run_id_also_shows_its_project() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let mut seen = 0;
    for (panel, cols) in panel_columns(&fix) {
        let table = panel["type"] == "table";
        if !table || !cols.iter().any(|n| n == "run_id") {
            continue;
        }
        let title = &panel["title"];
        assert!(cols.iter().any(|n| n == "project"), "{title}");
        seen += 1;
    }
    assert!(seen > 0, "no table with run_id");
}

#[test]
fn the_limit_of_200_dollars_is_on_a_panel_of_the_most_costly_runs() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let mut sql = Vec::new();
    for panel in panels() {
        if has_limit(&panel) {
            sql.extend(panel_sql(&panel, &fix.run_a));
        }
    }
    assert!(!sql.is_empty(), "no SQL panel with a limit of 200");
    let found = column(&run_all(&fix.db, &sql), "run_dollars");
    // Run A costs most: $5.25.
    let first = found.first().is_some_and(|v| near(v, 5.25));
    assert!(first, "{found:?}");
}

#[test]
fn the_quality_row_counts_first_passes_and_the_no_of_the_person() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let names = ["step", "first_good", "first_runs"];
    let found = rows_with(&answers, &names);
    let want = [("build", 0, 2), ("plan", 3, 3), ("look_at_tests", 2, 3)];
    for (step, good, runs) in want {
        let want = [Value::from(step), Value::from(good), Value::from(runs)];
        assert!(has_row(&found, &want), "{step}: {found:?}");
    }
    // Only a line with a summary that starts with `The person said `
    // is an answer. The skipped question of run B is no answer.
    let names = ["step", "noes", "answers"];
    let found = rows_with(&answers, &names);
    let want = [("look_at_tests", 1, 3), ("approval", 1, 2)];
    for (step, noes, all) in want {
        let row = [Value::from(step), Value::from(noes), Value::from(all)];
        assert!(has_row(&found, &row), "{step}: {found:?}");
    }
}

#[test]
fn the_quality_row_finds_the_first_checker_that_fails() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = panel_answers(&fix, FIRST_CHECKER);
    let found = rows_with(&answers, &["checker", "fails"]);
    let want = [Value::from("check_safety"), Value::from(1)];
    assert!(has_row(&found, &want), "{found:?}");
    // `check_review` is bad too, but it comes later in the list.
    // `check_tests` is good. `check_no` is not a part of the fan.
    for step in ["check_review", "check_tests", "check_no"] {
        assert!(no_count(&found, step), "{step}: {found:?}");
    }
}

#[test]
fn the_lesson_panels_count_the_runs_that_saved_and_tidied_lessons() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    // Run C has two good lines of `save_lessons`, but it is one run.
    let want = [
        ("Runs that saved lessons", "runs_saved"),
        ("Runs that tidied lessons", "runs_tidied"),
    ];
    for (title, name) in want {
        let found = sums(&panel_answers(&fix, title), name);
        assert!(!found.is_empty(), "{title}: no column {name}");
        for sum in &found {
            assert!((sum - 1.0).abs() < 0.01, "{title}: {sum}");
        }
    }
}

#[test]
fn the_quality_row_shows_both_tools_from_the_worker_lines() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    let names = ["tool", "good_lines", "all_lines"];
    let found = rows_with(&answers, &names);
    for (tool, good, all) in [("claude", 6, 10), ("codex", 3, 4)] {
        let want = [Value::from(tool), Value::from(good), Value::from(all)];
        assert!(has_row(&found, &want), "{tool}: {found:?}");
    }
}

#[test]
fn the_walls_row_counts_locked_files_changed_papers_and_walls() {
    if skip() {
        return;
    }
    let fix = database(&[]);
    let answers = all_answers(&fix.db, &fix.run_a);
    for name in ["locked_stops", "changed_paper_stops"] {
        let found = sums(&answers, name);
        assert!(!found.is_empty(), "no column {name}");
        for sum in &found {
            assert!((sum - 1.0).abs() < 0.01, "{name}: {sum}");
        }
    }
    let found = rows_with(&answers, &["wall", "wall_decisions"]);
    let want = [
        ("none", 2),
        ("max_starts", 1),
        ("changed_paper", 1),
        ("no_start", 1),
    ];
    for (wall, count) in want {
        let row = [Value::from(wall), Value::from(count)];
        assert!(has_row(&found, &row), "{wall}: {found:?}");
    }
}

#[test]
fn the_clock_row_shows_the_clock_steps_and_the_sleep_of_a_run() {
    if skip() {
        return;
    }
    let fix = clock_database();
    let answers = all_answers(&fix.db, &fix.run_a);
    let steps = column(&answers, "clock_seconds");
    assert!(steps.iter().any(|v| near(v, 120.0)), "{steps:?}");
    let found = rows_with(&answers, &["run_id", "sleep_seconds"]);
    let want = [Value::from(RUN_A), Value::from(150)];
    assert!(has_row(&found, &want), "{found:?}");
}

#[test]
fn worker_text_shows_as_plain_text_in_a_table() {
    let mut kinds = Vec::new();
    for board in dashboards() {
        cell_kinds(&board, &mut kinds);
    }
    for kind in &kinds {
        let plain = PLAIN_CELLS.contains(&kind.as_str());
        assert!(plain, "the cell type {kind} is not plain text");
    }
    let mut seen = 0;
    for panel in panels() {
        let mut texts = Vec::new();
        for key in ["queryText", "rawQueryText"] {
            values_at(&panel["targets"], key, &mut texts);
        }
        let worker = texts.iter().any(|t| {
            let sql = t.as_str().unwrap_or_default();
            names_word(sql, "summary") || names_word(sql, "cause")
        });
        if worker {
            let title = &panel["title"];
            assert_eq!(panel["type"], "table", "{title}");
            seen += 1;
        }
    }
    assert!(seen > 0, "no panel shows summary or cause");
}

#[test]
fn each_prometheus_query_names_a_metric_of_the_exporter() {
    if skip() {
        return;
    }
    let fix = database(&["--print-metrics"]);
    let mut seen = 0;
    for expr in all_at("expr") {
        let expr = expr.as_str().expect("an expr is a text");
        for name in metric_names(expr) {
            let head = format!("# TYPE {name} gauge");
            assert!(fix.metrics.lines().any(|l| l == head), "{name}");
            seen += 1;
        }
    }
    assert!(seen > 0, "no metric of the exporter");
}

// ---------------------------------------------------------------------
// The dashboards

#[test]
fn the_dashboards_have_the_seven_rows() {
    let mut names = Vec::new();
    for panel in panels() {
        if panel["type"] == "row" {
            names.push(panel["title"].clone());
        }
    }
    for row in ROWS {
        assert!(names.iter().any(|n| n == row), "no row {row}");
    }
}

#[test]
fn each_dashboard_has_its_own_uid_and_a_title() {
    let mut uids = Vec::new();
    for board in dashboards() {
        let uid = board["uid"].as_str().unwrap_or_default();
        let title = board["title"].as_str().unwrap_or_default();
        assert!(!uid.is_empty(), "a dashboard has no uid");
        assert!(!title.is_empty(), "{uid} has no title");
        let uid = uid.to_owned();
        assert!(!uids.contains(&uid), "two dashboards {uid}");
        uids.push(uid);
    }
}

#[test]
fn each_panel_reads_one_of_the_two_datasources() {
    let known = source_uids();
    for item in all_at("datasource") {
        let uid = item["uid"].as_str().unwrap_or_default();
        assert!(known.iter().any(|k| k == uid), "{item}");
    }
    for panel in panels() {
        if panel["type"] == "row" {
            continue;
        }
        let title = &panel["title"];
        assert_ne!(panel["type"], "text", "{title}");
        assert!(panel["datasource"].is_object(), "{title}");
        let targets = panel["targets"].as_array();
        assert!(targets.is_some_and(|t| !t.is_empty()), "{title}");
    }
}

#[test]
fn each_target_reads_the_datasource_of_its_query() {
    let sqlite = flat_value(&source_of(SQLITE)["uid"]);
    let prometheus = flat_value(&source_of("prometheus")["uid"]);
    for panel in panels() {
        let list = panel["targets"].as_array().cloned();
        for target in list.unwrap_or_default() {
            let mut source = &target["datasource"];
            if !source.is_object() {
                source = &panel["datasource"];
            }
            let uid = flat_value(&source["uid"]);
            if target.get("queryText").is_some() {
                assert_eq!(uid, sqlite, "{target}");
            }
            if target.get("expr").is_some() {
                assert_eq!(uid, prometheus, "{target}");
            }
        }
    }
}

#[test]
fn each_sqlite_template_has_a_query_that_is_a_text() {
    let mut names = Vec::new();
    let mut seen = 0;
    for templating in all_at("templating") {
        let list = templating["list"].as_array().cloned();
        for item in list.unwrap_or_default() {
            names.push(item["name"].clone());
            if item["datasource"]["type"] != SQLITE {
                continue;
            }
            let text = item["query"].as_str().unwrap_or_default();
            assert!(!text.trim().is_empty(), "{item}");
            seen += 1;
        }
    }
    assert!(names.iter().any(|n| n == "run"), "{names:?}");
    assert!(seen > 0, "no template of the SQLite datasource");
}

#[test]
fn the_template_value_run_changes_only_its_query() {
    let sql = concat!(
        "SELECT project || '/' || run_id AS run\n",
        "FROM runs\n",
        "ORDER BY started DESC",
    );
    let want = serde_json::json!({
        "name": String::from("run"),
        "label": "Run",
        "type": "query",
        "datasource": {
            "type": SQLITE,
            "uid": "codeumbrella-sqlite"
        },
        "query": sql,
        "refresh": 1,
        "includeAll": false,
        "multi": false,
        "sort": 0
    });
    let mut found = Vec::new();
    for templating in all_at("templating") {
        let list = templating["list"].as_array().cloned();
        for item in list.unwrap_or_default() {
            if item["name"] == "run" {
                found.push(item);
            }
        }
    }
    assert_eq!(found, [want]);
}

// ---------------------------------------------------------------------
// The provisioning of Grafana

#[test]
fn grafana_reads_the_provisioning_files_as_version_1() {
    let file = yaml_file(PROVIDERS);
    assert_eq!(flat_value(&file["apiVersion"]), "1");
    let providers = file["providers"].as_array().cloned();
    let providers = providers.unwrap_or_default();
    assert_eq!(providers.len(), 1, "{providers:?}");
    assert_eq!(providers[0]["type"], "file");
    let sources = yaml_file(SOURCES);
    assert!(!sources["apiVersion"].is_null(), "no apiVersion");
}

#[test]
fn the_datasources_are_sqlite_and_prometheus_only() {
    let mut kinds = Vec::new();
    for source in datasources() {
        kinds.push(flat_value(&source["type"]));
    }
    kinds.sort();
    assert_eq!(kinds, [SQLITE, "prometheus"]);
    assert_eq!(source_uids().len(), 2);
    let server = source_of("prometheus");
    assert_eq!(server["url"], "http://prometheus:9090");
}

#[test]
fn grafana_reads_the_database_folder_read_only() {
    let sqlite = source_of(SQLITE);
    let path = flat_value(&sqlite["jsonData"]["path"]);
    let inside = path.strip_suffix("/metrics.db").unwrap_or_default();
    assert!(!inside.is_empty(), "{path}");
    let mounts = volumes(&service("grafana"));
    let found = mounts.iter().find(|m| m.1 == inside);
    let (host, _, mode) = found.expect("no volume of the database");
    assert_eq!(mode, "ro");
    assert!(host.ends_with("/codeumbrella"), "{host}");
}

#[test]
fn grafana_mounts_the_provisioning_and_the_dashboard_files() {
    let file = yaml_file(PROVIDERS);
    let options = &file["providers"][0]["options"];
    let path = flat_value(&options["path"]);
    let mounts = volumes(&service("grafana"));
    let boards = mounts.iter().find(|m| m.1 == path);
    let (host, _, mode) = boards.expect("no volume of the dashboards");
    assert_eq!(host, "./grafana/dashboards");
    assert_eq!(mode, "ro");
    let setup = mounts.iter().find(|m| m.0 == "./grafana/provisioning");
    let (_, inside, mode) = setup.expect("no volume of the provisioning");
    assert_eq!(inside, "/etc/grafana/provisioning");
    assert_eq!(mode, "ro");
}

#[test]
fn grafana_has_no_anonymous_access_and_reads_the_password_from_a_file() {
    let grafana = service("grafana");
    let envs = &grafana["environment"];
    assert!(envs.is_object(), "the environment is no map");
    let anonymous = flat_value(&envs["GF_AUTH_ANONYMOUS_ENABLED"]);
    assert_eq!(anonymous, "false");
    assert!(envs.get("GF_SECURITY_ADMIN_PASSWORD").is_none());
    let unsigned = "GF_PLUGINS_ALLOW_LOADING_UNSIGNED_PLUGINS";
    assert!(envs.get(unsigned).is_none(), "{unsigned}");
    let plugins = flat_value(&envs["GF_INSTALL_PLUGINS"]);
    assert!(plugins.contains(SQLITE), "{plugins}");
    let file = flat_value(&envs["GF_SECURITY_ADMIN_PASSWORD__FILE"]);
    let mounts = volumes(&grafana);
    let found = mounts.iter().find(|m| m.1 == file);
    let (host, _, mode) = found.expect("no volume of the password");
    assert_eq!(mode, "ro");
    assert!(!host.starts_with('.'), "{host}");
}

#[test]
fn grafana_pins_the_plugin_and_sends_no_data_out() {
    let grafana = service("grafana");
    let envs = &grafana["environment"];
    let plugins = flat_value(&envs["GF_INSTALL_PLUGINS"]);
    assert!(plugins.contains(PLUGIN), "{plugins}");
    for key in OFF {
        assert_eq!(flat_value(&envs[key]), "false", "{key}");
    }
    assert_eq!(flat_value(&envs[GRAVATAR]), "true", "{GRAVATAR}");
}

#[test]
fn grafana_has_no_other_way_past_the_login() {
    let grafana = service("grafana");
    let envs = grafana["environment"].as_object().cloned();
    for key in envs.unwrap_or_default().keys() {
        let key = key.as_str();
        let auth = key.starts_with("GF_AUTH_");
        let anonymous = key == "GF_AUTH_ANONYMOUS_ENABLED";
        assert!(!auth || anonymous, "{key}");
        assert_ne!(key, "GF_PATHS_CONFIG");
    }
    for key in ["command", "entrypoint", "env_file"] {
        assert!(grafana.get(key).is_none(), "grafana has {key}");
    }
    for (_, inside, _) in volumes(&grafana) {
        let ini = Path::new(&inside).extension().is_some_and(|e| e == "ini");
        assert!(!ini, "{inside}");
        assert_ne!(inside.trim_end_matches('/'), "/etc/grafana");
    }
}

// ---------------------------------------------------------------------
// The compose file and Prometheus

#[test]
fn the_compose_file_pins_an_exact_tag_for_each_image() {
    let text = fs::read_to_string(root().join(COMPOSE)).unwrap();
    assert!(!text.contains("latest"), "a tag latest");
    let file = compose();
    let services = file["services"].as_object().unwrap();
    let mut keys: Vec<&String> = services.keys().collect();
    keys.sort();
    assert_eq!(keys, ["grafana", "prometheus"]);
    for (name, server) in services {
        let image = server["image"].as_str().unwrap_or_default();
        let tag = image.rsplit_once(':').map_or("", |p| p.1);
        assert!(exact(tag), "{name}: {image}");
    }
}

#[test]
fn the_compose_file_publishes_only_on_the_local_address() {
    let want = [
        ("grafana", "127.0.0.1:3000:3000"),
        ("prometheus", "127.0.0.1:9090:9090"),
    ];
    for (name, published) in want {
        let server = service(name);
        let list = serde_json::json!([published]);
        assert_eq!(server["ports"], list, "{name}");
        assert!(server.get("network_mode").is_none(), "{name}");
    }
}

#[test]
fn each_service_restarts_and_has_no_more_power_than_it_needs() {
    let file = compose();
    let services = file["services"].as_object().cloned();
    for (name, server) in services.unwrap_or_default() {
        for key in ["privileged", "cap_add"] {
            assert!(server.get(key).is_none(), "{name} has {key}");
        }
        assert_eq!(server["restart"], "unless-stopped", "{name}");
        for (host, inside, mode) in volumes(&server) {
            assert_eq!(mode, "ro", "{name} {inside}");
            let socket = host.contains("docker.sock");
            assert!(!socket && !inside.contains("docker.sock"), "{host}");
            let bare = host.trim_end_matches('/');
            assert!(!HOMES.contains(&bare), "{name} {host}");
            assert!(!host.starts_with("/Users"), "{name} {host}");
        }
    }
}

#[test]
fn prometheus_keeps_the_admin_api_and_the_lifecycle_api_off() {
    let text = fs::read_to_string(root().join(COMPOSE)).unwrap();
    for flag in ["--web.enable-admin-api", "--web.enable-lifecycle"] {
        assert!(!text.contains(flag), "{flag}");
    }
}

#[test]
fn prometheus_keeps_its_data_for_30_days() {
    let server = service("prometheus");
    let args = server["command"].as_array().cloned();
    let want = Value::from("--storage.tsdb.retention.time=30d");
    assert!(args.unwrap_or_default().contains(&want));
}

#[test]
fn prometheus_reads_its_file_from_a_read_only_volume() {
    let server = service("prometheus");
    let args = server["command"].as_array().cloned();
    let mut config = String::new();
    for arg in args.unwrap_or_default() {
        let text = arg.as_str().unwrap_or_default();
        if let Some(path) = text.strip_prefix("--config.file=") {
            path.clone_into(&mut config);
        }
    }
    assert!(!config.is_empty(), "no --config.file");
    let mounts = volumes(&server);
    let found = mounts.iter().find(|m| m.1 == config);
    let (host, _, mode) = found.expect("no volume of the config file");
    assert_eq!(host, "./prometheus.yml");
    assert_eq!(mode, "ro");
}

#[test]
fn prometheus_scrapes_the_exporter_each_15_seconds() {
    let file = yaml_file("monitoring/prometheus.yml");
    let global = flat_value(&file["global"]["scrape_interval"]);
    let jobs = file["scrape_configs"].as_array().cloned();
    let mut found = 0;
    for job in jobs.unwrap_or_default() {
        let targets = job["static_configs"].to_string();
        if !targets.contains("\"host.docker.internal:9477\"") {
            continue;
        }
        let own = &job["scrape_interval"];
        let every = if own.is_null() {
            global.clone()
        } else {
            flat_value(own)
        };
        assert_eq!(every, "15s");
        found += 1;
    }
    assert_eq!(found, 1, "no job for the exporter");
}

// ---------------------------------------------------------------------
// The roles

#[test]
fn no_role_can_read_the_password_or_the_database() {
    let mut seen = 0;
    for entry in fs::read_dir(root().join("roles")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.to_string_lossy().into_owned();
        if name.ends_with(".claude.json") {
            claude_denies(&json_file(&path), &name);
            seen += 1;
        }
        if name.ends_with(".codex.txt") {
            let text = fs::read_to_string(&path).unwrap();
            for folder in PRIVATE {
                let home = folder.replace('~', "{home}");
                let lock = format!("\"{home}\"=\"deny\"");
                assert!(text.contains(&lock), "{name}: {lock}");
            }
            seen += 1;
        }
    }
    assert!(seen >= 24, "{seen} role files");
}

// ---------------------------------------------------------------------
// The launchd files

#[test]
fn each_launchd_file_restarts_its_command() {
    if skip() {
        return;
    }
    for rel in PLISTS {
        let list = plist(rel);
        assert_eq!(list["KeepAlive"], Value::Bool(true), "{rel}");
        assert_eq!(list["RunAtLoad"], Value::Bool(true), "{rel}");
        let stem = Path::new(rel).file_stem().unwrap();
        assert_eq!(list["Label"], stem.to_str().unwrap(), "{rel}");
        let logs = flat_value(&list["StandardErrorPath"]);
        assert!(logs.starts_with("{home}/Library/Logs/"), "{logs}");
    }
}

#[test]
fn each_launchd_file_names_the_folders_with_placeholders() {
    for rel in PLISTS {
        let text = fs::read_to_string(root().join(rel)).unwrap();
        for mark in ["{home}", "{project}"] {
            assert!(text.contains(mark), "{rel}: no {mark}");
        }
        assert!(!text.contains("/Users/"), "{rel}");
    }
}

#[test]
fn the_exporter_launchd_file_starts_the_exporter() {
    if skip() {
        return;
    }
    let found = words(&plist(EXPORTER_PLIST));
    let script = "{project}/scripts/metrics-exporter".to_owned();
    assert!(found.contains(&script), "{found:?}");
    assert!(!found.iter().any(|w| w == "--once"), "{found:?}");
}

#[test]
fn the_exporter_launchd_file_hides_the_text_of_the_named_projects() {
    if skip() {
        return;
    }
    let found = words(&plist(EXPORTER_PLIST));
    let pair = found
        .windows(2)
        .any(|w| w[0] == "--hide-text" && w[1] == "{hide_text}");
    assert!(pair, "{found:?}");
}

#[test]
fn the_stack_launchd_file_runs_compose_in_the_foreground() {
    if skip() {
        return;
    }
    let list = plist(STACK_PLIST);
    assert_eq!(list["WorkingDirectory"], "{project}/monitoring");
    let found = words(&list);
    assert!(found.join(" ").contains("compose up"), "{found:?}");
    for flag in ["-d", "--detach", "--wait"] {
        assert!(!found.iter().any(|w| w == flag), "{flag}");
    }
    let path = flat_value(&list["EnvironmentVariables"]["PATH"]);
    for dir in ["/usr/local/bin", "/opt/homebrew/bin"] {
        assert!(path.split(':').any(|p| p == dir), "{path}");
    }
}

#[test]
fn the_cost_query_of_each_role_lists_test_before_as_checker() {
    let text =
        fs::read_to_string(root().join("monitoring/grafana/dashboards/codeumbrella.json")).unwrap();
    assert!(text.contains("WHEN 'test_before' THEN 'checker'"));
}

#[test]
fn own_cores_counts_a_sample_with_no_row_of_the_task_as_0() {
    let fix = database(&[]);
    // The task of the step has a row in one of the two samples of the step.
    add_rows(
        &fix.db,
        "DELETE FROM computer_samples; DELETE FROM task_cpu; DELETE FROM steps;
         INSERT INTO steps (project, run_id, line, time, step, seconds)
           VALUES ('p', 'r', 1, '2025-12-01T10:05:00Z', 'build', 300);
         INSERT INTO computer_samples (time)
           VALUES ('2025-12-01T10:01:00Z'), ('2025-12-01T10:02:00Z');
         INSERT INTO task_cpu VALUES ('2025-12-01T10:01:00Z', 'p', 'r', 3.0);",
    );
    let answers = panel_answers(&fix, "Each step and the computer");
    assert!(near(&column(&answers, "own_cores")[0], 1.5), "{answers:?}");
}
