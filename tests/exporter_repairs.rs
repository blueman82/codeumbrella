//! Tests of eight repairs of `scripts/metrics-exporter`. The repairs are
//! the find of the samples, a pass after a sleep and a metric name. They
//! are also the skip on a CI machine and the time limit of the server.
//! The last three are a read error, the ending of a stop and the lock of
//! `scan`. The tests start the script with `python3 -I` in the temp
//! folder. They use no worker and no network.
//!
//! A test fails if `python3` cannot run and the value `CI` is set. The
//! server test also fails if no local port opens and `CI` is set.

use serde_json::{Value, json};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// A `Running` run of the sleep tests.
const RUN_R: &str = "run-1764601200-0006";

/// The stopped run of the project lone.
const RUN_P: &str = "run-1764583200-0001";

/// The stopped run of the project twin, with the same task.
const RUN_S: &str = "run-1764583300-0003";

/// A run of twin with the same task. It starts after the requeue.
const RUN_Q: &str = "run-1764590400-0002";

/// The task of each fixture run.
const TASK: &str = "Purpose: Repair task.\n";

/// The four files of a run, in the order of `files`.
const FILES: [&str; 4] = ["state.json", "log.jsonl", "events.jsonl", "inspector.jsonl"];

/// A stop, then a clean of the run, and then a requeue of its task.
const EVENTS_P: &str = r#"
{"seq":1,"time":"2025-12-01T10:00:00Z","event":"started","tool":"claude"}
{"seq":2,"time":"2025-12-01T10:10:00Z","event":"stopped","step":"build","why":"problem"}
{"seq":3,"time":"2025-12-01T10:20:00Z","event":"closed","by":"clean"}
{"seq":4,"time":"2025-12-01T10:30:00Z","event":"requeued","queue_file":"q.txt"}
"#;

/// The start of run Q.
const EVENTS_Q: &str = r#"
{"seq":1,"time":"2025-12-01T11:00:00Z","event":"started","tool":"claude"}
"#;

/// The stops of the runs P and S.
const STOP_ROWS: &str = r#"[
["run-1764583200-0001","2025-12-01T10:30:00Z","requeued",null],
["run-1764583300-0003","2025-12-01T11:00:00Z","superseded",null]]"#;

/// A log with one good line.
const LOG: &str = r#"
{"time":"2025-12-01T10:01:00Z","step":"copy","ok":true,"summary":"cloned"}
"#;

/// A log with one good line and one bad line.
const BAD_LOG: &str = r#"
{"time":"2025-12-01T10:01:00Z","step":"copy","ok":true,"summary":"cloned"}
{not json
"#;

/// A decision of the inspector at the wall `max_starts`.
const WALL: &str = r#"
{"time":"2025-12-01T10:31:00Z","step":"build","result":"Stop: x","wall":"max_starts"}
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

/// The metric of the idle time of the project rho.
const RHO_IDLE: &str = r#"codeumbrella_run_idle_seconds{project="rho"}"#;

/// The new name of the metric of the bad lines.
const BAD_LINES: &str = "codeumbrella_bad_lines";

/// The start of the stderr line of a gap above `MAX_GAP`.
const GAP_HEAD: &str = "metrics-exporter: a gap of ";

/// The rest of the stderr line of a gap, after the number.
const GAP_TAIL: &str = concat!(
    " seconds is above the limit of 60 seconds,",
    " so this pass sends no dead or hung notice"
);

/// The events of a kill. `REP` is the time of the repair, and `ALIVE`
/// is the last time of the file `alive`.
const KILL: &str = r#"
{"seq":1,"time":"REP","event":"stopped","step":"build","why":"kill"}
{"seq":2,"time":"REP","event":"repaired","step":"build","last_alive":"ALIVE"}
"#;

/// 2001-09-09T01:46:40Z. The kill window ends before this time, so the
/// boot time of a computer cannot fall in it.
const KILL_BASE: i64 = 1_000_000_000;

/// Gives the result of `boot_time` when each read and each command
/// fails.
const BOOT_UNIT: &str = r#"
def no_read(path):
    raise PermissionError(13, "Permission denied", path)

def no_run(*args, **kwargs):
    raise OSError("no sysctl")

m.read_plain = no_read
m.subprocess.run = no_run
print(json.dumps([m.boot_time()]))
"#;

/// Folder names with a control character, U+2028 or U+2029.
const ODD_NAMES: &str = "nl\nx|cr\rx|tab\tx|del\u{7f}x|nel\u{85}x|ls\u{2028}x|ps\u{2029}x";

/// The names of `ODD_NAMES` as Python `ascii()` shows them.
const ASCII_NAMES: [&str; 7] = [
    r"/nl\nx",
    r"/cr\rx",
    r"/tab\tx",
    r"/del\x7fx",
    r"/nel\x85x",
    concat!(r"/ls\u", "2028x"),
    concat!(r"/ps\u", "2029x"),
];

/// Calls `read_plain` on a regular file while `os.open` fails with
/// a different error than a missing file. It prints true for each
/// error that goes out with its number.
const OTHER_ERROR_UNIT: &str = r"
import errno, os

def failing(code):
    def opener(*args, **kwargs):
        raise OSError(code, os.strerror(code), args[0])
    return opener

real = os.open
got = []
for code in (errno.EIO, errno.EMFILE, errno.ENFILE):
    os.open = failing(code)
    try:
        m.read_plain(sys.argv[1])
        got.append(False)
    except OSError as error:
        got.append(error.errno == code)
    finally:
        os.open = real
print(json.dumps(got))
";

/// The test of `tests/exporter.rs` that the CI test starts.
const PROBE_TEST: &str = "a_pass_fills_the_task_columns_of_a_run";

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

/// Makes a FIFO at the path `sys.argv[1]`.
const MKFIFO: &str = "import os, sys; os.mkfifo(sys.argv[1])";

/// Loads the script as the module `m`.
const LOAD: &str = r#"
import importlib.machinery, importlib.util, json, sys
loader = importlib.machinery.SourceFileLoader("exporter", sys.argv[1])
spec = importlib.util.spec_from_loader("exporter", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
"#;

/// Compares `exporter_was_on` with the first version of it, here
/// `old`, on 1500 waits. Then it counts the reads of the samples in
/// three waits of a list of 200000 samples.
const BISECT_UNIT: &str = r"
import random

def old(asked, answered, samples, steps):
    before = [i for i, (t, _) in enumerate(samples) if t <= asked]
    after = [i for i, (t, _) in enumerate(samples) if t >= answered]
    if not before or not after:
        return False
    span = samples[before[-1]:after[0] + 1]
    for (t1, s1), (t2, s2) in zip(span, span[1:]):
        jumps = sum(s for t, s in steps if t1 < t <= t2)
        if t2 - t1 - (s2 - s1) - jumps > m.MAX_GAP:
            return False
    return True

class Probe(list):
    reads = 0
    def __getitem__(self, i):
        got = list.__getitem__(self, i)
        Probe.reads += len(got) if isinstance(i, slice) else 1
        return got
    def __iter__(self):
        Probe.reads += len(self)
        return list.__iter__(self)

def make(n, rng):
    found, t, slept = [], 1000.0, 0.0
    for _ in range(n):
        t += 70.0 if rng.random() < 0.02 else 15.0
        if rng.random() < 0.01:
            slept += 20.0
        found.append((t, slept))
    return found

rng = random.Random(7)
small = make(2000, rng)
steps = [(small[k][0] + 1.0, 30.0) for k in range(0, 2000, 97)]
times = [t for t, _ in small]
points = times + [t + 0.5 for t in times]
points += [times[0] - 100.0, times[-1] + 100.0]
bad, seen = [], set()
for _ in range(1500):
    a = rng.choice(points)
    b = a + rng.choice([-30.0, 0.0, 15.0, 40.0, 100.0, 300.0, 3000.0])
    if rng.random() < 0.1:
        b = rng.choice(points)
    want = old(a, b, small, steps)
    got = m.exporter_was_on(a, b, small, steps)
    seen.add(want)
    if got != want:
        bad.append([a, b, want, got])
rows = make(200000, rng)
big = Probe(rows)
mid = rows[100000][0]
cases = [(mid, mid + 150.0), (mid + 0.5, mid + 400.0)]
cases += [(rows[5][0], rows[40][0])]
same, most = [], 0
for a, b in cases:
    Probe.reads = 0
    got = m.exporter_was_on(a, b, big, steps)
    most = max(most, Probe.reads)
    same.append(got == old(a, b, rows, steps))
print(json.dumps([bad[:5], [True in seen, False in seen], same, most]))
";

// ---------------------------------------------------------------------
// Helpers

/// A new empty folder in the temp folder, with its full path.
fn folder() -> PathBuf {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-repairs-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::canonicalize(&dir).unwrap()
}

fn script() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.join("scripts/metrics-exporter")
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

fn set_mode(path: &Path, mode: u32) {
    let perms = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, perms).unwrap();
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn now_secs() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since.unwrap().as_secs()).unwrap()
}

/// The RFC 3339 text of `secs` Unix seconds, in UTC.
fn stamp(secs: i64) -> String {
    let at = time::OffsetDateTime::from_unix_timestamp(secs).unwrap();
    let rfc = &time::format_description::well_known::Rfc3339;
    at.format(rfc).unwrap()
}

/// Sets the modification time of the file `path` to `secs`.
fn set_time(path: &Path, secs: i64) {
    let secs = u64::try_from(secs).unwrap();
    let when = UNIX_EPOCH + Duration::from_secs(secs);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(when).unwrap();
}

/// Writes `alive` in `run`, with the modification time `secs`.
fn touch_alive(run: &Path, secs: i64) {
    let path = run.join("alive");
    write(&path, &secs.to_string());
    set_time(&path, secs);
}

/// The text of a `state.json` with the task `TASK`.
fn state(status: &str, since: &str) -> String {
    let value = json!({
        "task": TASK, "tool": "claude", "status": status, "at": "build",
        "note": "", "since": since, "starts": 1
    });
    value.to_string()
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

/// The exporter with `python3 -I`. `HOME` and the XDG folders are in
/// `dir`, and `dir/bin` comes first on the `PATH`.
fn exporter(dir: &Path) -> Command {
    let path = env::var("PATH").unwrap_or_default();
    let bin = dir.join("bin");
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(script());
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

/// One pass of `project` with notices on and the disk check off.
/// Gives the output, with the metrics on stdout.
fn notify_pass(dir: &Path, project: &str) -> Output {
    let mut args = vec!["--once", "--print-metrics", "--project"];
    args.extend_from_slice(&[project, "--min-free-gb", "0"]);
    pass(dir, &args)
}

/// The gap of each stderr line of a gap above `MAX_GAP`.
fn gaps(out: &Output) -> Vec<f64> {
    let err = stderr(out);
    let mut found = Vec::new();
    for line in err.lines() {
        let Some(rest) = line.strip_prefix(GAP_HEAD) else {
            continue;
        };
        let number = rest.strip_suffix(GAP_TAIL);
        let msg = format!("a bad gap line: {line}");
        found.push(number.expect(&msg).parse().expect(&msg));
    }
    found
}

/// Puts the simulated `osascript` into `dir/bin`.
fn fake_osascript(dir: &Path) {
    let fake = dir.join("bin/osascript");
    write(&fake, FAKE);
    set_mode(&fake, 0o755);
}

/// The lines of the notices that the simulated `osascript` got.
fn notices(dir: &Path) -> Vec<String> {
    let path = dir.join("bin/notices.txt");
    if !path.exists() {
        return Vec::new();
    }
    let text = fs::read_to_string(&path).unwrap();
    text.lines().map(str::to_owned).collect()
}

/// The rows of `sql` in the database of `dir`.
fn rows(dir: &Path, sql: &str) -> Vec<Value> {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", QUERY]).arg(db(dir)).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{sql}: {}", stderr(&out));
    stdout(&out).lines().map(parse).collect()
}

/// Runs `sql` on the database of `dir`.
fn exec(dir: &Path, sql: &str) {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", EXEC]).arg(db(dir)).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
}

/// Makes a FIFO at `path`.
fn fifo(path: &Path) {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", MKFIFO]).arg(path);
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

/// Runs `LOAD` and then `body` in an empty folder, and gives the JSON
/// that it prints.
fn unit(body: &str) -> Value {
    let dir = folder();
    let code = format!("{LOAD}{body}");
    let mut py = Command::new("python3");
    // With -B, Python writes no cache file next to the script.
    py.args(["-I", "-B", "-c"]).arg(&code).arg(script());
    py.current_dir(&dir);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    fs::remove_dir_all(&dir).unwrap();
    parse(stdout(&out).trim())
}

/// Puts one sample `ago` seconds before now in place of each sample.
fn one_sample(dir: &Path, ago: i64) {
    let at = stamp(now_secs() - ago);
    let del = "DELETE FROM sleep_samples;";
    let add = format!("INSERT INTO sleep_samples VALUES ('{at}', 0.0);");
    exec(dir, &format!("{del}\n{add}"));
}

/// Makes a `Running` run of the project rho. Its `alive` is 120 seconds
/// old, and its `since` is 7200 seconds old. Its inspector is at a wall.
/// So the run is dead and hung, and it has a wall notice.
fn sleepy(dir: &Path) -> String {
    let now = now_secs();
    let rho = dir.join("projects/rho");
    let run = run_dir(&rho, RUN_R);
    let text = state("Running", &stamp(now - 7200));
    files(&run, &text, "", "", WALL);
    touch_alive(&run, now - 120);
    rho.display().to_string()
}

/// The tables with the rows of a run.
const TABLES: [&str; 6] = ["runs", "steps", "events", "inspector", "waits", "stops"];

/// The rows of the run P in each table of a run, as JSON texts.
fn rows_of_p(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for table in TABLES {
        let sql = format!("SELECT * FROM {table} WHERE run_id = '{RUN_P}'");
        for row in rows(dir, &sql) {
            found.push(row.to_string());
        }
    }
    found
}

/// True for an executable file `exporter` or `exporter-<hex>`.
fn is_exporter_binary(path: &Path, meta: &fs::Metadata) -> bool {
    let name = path.file_name().unwrap().to_string_lossy();
    let hex = |h: &str| h.chars().all(|c| c.is_ascii_hexdigit());
    let named = match name.strip_prefix("exporter-") {
        Some(hash) => !hash.is_empty() && hex(hash),
        None => name == "exporter",
    };
    let run = (meta.permissions().mode() & 0o111) != 0;
    named && meta.is_file() && run
}

/// The newest test binary of `tests/exporter.rs`. The test looks in
/// each folder of the target folder, because Cargo can change the
/// place of a test binary.
fn exporter_tests() -> PathBuf {
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let mut todo = vec![tmp.parent().unwrap().to_path_buf()];
    let mut best: Option<(SystemTime, PathBuf)> = None;
    while let Some(dir) = todo.pop() {
        let Ok(list) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in list.flatten() {
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                if entry.file_name() != "incremental" {
                    todo.push(path);
                }
                continue;
            }
            if !is_exporter_binary(&path, &meta) {
                continue;
            }
            let when = meta.modified().unwrap();
            if best.as_ref().is_none_or(|(t, _)| when > *t) {
                best = Some((when, path));
            }
        }
    }
    let msg = "no test binary of tests/exporter.rs: run cargo test";
    best.expect(msg).1
}

/// Runs one test of `tests/exporter.rs` with no `python3` on the
/// `PATH`. `ci` is the value `CI`, or `None` for no such value.
/// Gives the exit state and the output.
fn no_python(ci: Option<&str>) -> (bool, String) {
    let empty = folder();
    let mut cmd = Command::new(exporter_tests());
    cmd.args([PROBE_TEST, "--exact", "--nocapture"]);
    cmd.env("PATH", &empty).env_remove("CI");
    if let Some(text) = ci {
        cmd.env("CI", text);
    }
    let out = cmd.output().unwrap();
    fs::remove_dir_all(&empty).unwrap();
    let text = format!("{}{}", stdout(&out), stderr(&out));
    (out.status.success(), text)
}

/// A free local port, or `None` if no port can open here. With the
/// value `CI` in the environment, the test fails and does not skip.
#[allow(clippy::print_stderr)]
fn free_port() -> Option<String> {
    match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => Some(l.local_addr().unwrap().port().to_string()),
        Err(e) => {
            let ci = env::var_os("CI").is_some();
            assert!(!ci, "no local port, and CI is set: {e}");
            eprintln!("skipped: no local port: {e}");
            None
        }
    }
}

/// The exporter server. It kills the exporter when it goes, also after
/// a failed `unwrap`.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The reply to `GET path` on the local `port`. It tries for 30
/// seconds, until the reply holds `want`.
fn fetch(port: &str, path: &str, want: &str) -> String {
    let addr = format!("127.0.0.1:{port}");
    let ask = format!("GET {path} HTTP/1.0\r\nHost: localhost\r\n\r\n");
    let mut reply = String::new();
    for _ in 0..120 {
        reply.clear();
        if let Ok(mut stream) = TcpStream::connect(&addr) {
            let limit = Some(Duration::from_secs(5));
            let _ = stream.set_read_timeout(limit);
            let _ = stream.write_all(ask.as_bytes());
            let _ = stream.read_to_string(&mut reply);
        }
        if reply.contains(want) {
            break;
        }
        thread::sleep(Duration::from_millis(250));
    }
    reply
}

// ---------------------------------------------------------------------
// 1. The find of the samples

#[test]
fn the_find_of_the_samples_reads_few_samples_and_keeps_the_result() {
    if skip() {
        return;
    }
    let got = unit(BISECT_UNIT);
    assert_eq!(got[0], parse("[]"), "results that differ: {got}");
    assert_eq!(got[1], parse("[true, true]"), "{got}");
    assert_eq!(got[2], parse("[true, true, true]"), "{got}");
    let reads = got[3].as_u64().unwrap();
    assert!(reads <= 200, "{reads} reads of the samples in one wait");
}

// ---------------------------------------------------------------------
// 2. A pass after a sleep

#[test]
fn a_pass_after_a_gap_of_75_seconds_sends_no_dead_or_hung_notice() {
    if skip() {
        return;
    }
    let dir = folder();
    fake_osascript(&dir);
    once(&dir, &[]);
    let rho = sleepy(&dir);
    one_sample(&dir, 75);
    let out = notify_pass(&dir, &rho);
    is(&stdout(&out), RHO_IDLE, 0.0);
    let found = gaps(&out);
    assert_eq!(found.len(), 1, "{}", stderr(&out));
    assert!((74.0..=80.0).contains(&found[0]), "{found:?}");
    let sent = notices(&dir);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("max_starts"), "{sent:?}");
    let sql = "SELECT key FROM notices WHERE key NOT LIKE 'wall:%'";
    let kept = rows(&dir, sql);
    assert!(kept.is_empty(), "{kept:?}");
    // A sample keeps only full seconds. So the next pass waits for a
    // new second. Then it sends the two notices.
    thread::sleep(Duration::from_millis(1100));
    let out = notify_pass(&dir, &rho);
    assert!(gaps(&out).is_empty(), "{}", stderr(&out));
    let text = stdout(&out);
    let idle = value(&text, RHO_IDLE);
    assert!((7000.0..7600.0).contains(&idle), "{idle}");
    let sent = notices(&dir);
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert!(sent.iter().any(|l| l.contains("is dead")), "{sent:?}");
    assert!(sent.iter().any(|l| l.contains("is hung")), "{sent:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_gap_of_45_seconds_keeps_the_dead_and_hung_notices() {
    if skip() {
        return;
    }
    let dir = folder();
    fake_osascript(&dir);
    once(&dir, &[]);
    let rho = sleepy(&dir);
    one_sample(&dir, 45);
    let out = notify_pass(&dir, &rho);
    assert!(gaps(&out).is_empty(), "{}", stderr(&out));
    let idle = value(&stdout(&out), RHO_IDLE);
    assert!((7000.0..7600.0).contains(&idle), "{idle}");
    let sent = notices(&dir);
    assert_eq!(sent.len(), 3, "{sent:?}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_new_alive_time_gives_a_new_dead_notice() {
    if skip() {
        return;
    }
    let dir = folder();
    fake_osascript(&dir);
    let now = now_secs();
    let rho = dir.join("projects/rho");
    let run = run_dir(&rho, RUN_R);
    files(&run, &state("Running", &stamp(now - 60)), "", "", "");
    touch_alive(&run, now - 120);
    let project = rho.display().to_string();
    notify_pass(&dir, &project);
    notify_pass(&dir, &project);
    assert_eq!(notices(&dir).len(), 1);
    // A resume writes `alive` again, and the run dies again.
    touch_alive(&run, now - 90);
    notify_pass(&dir, &project);
    notify_pass(&dir, &project);
    assert_eq!(notices(&dir).len(), 2);
    let first = format!("dead:rho:{RUN_R}:{}", stamp(now - 120));
    let second = format!("dead:rho:{RUN_R}:{}", stamp(now - 90));
    let keys = rows(&dir, "SELECT key FROM notices ORDER BY key");
    assert_eq!(keys, [json!([first]), json!([second])]);
    fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------
// 3. The name of the metric of the bad lines

#[test]
fn the_metric_of_the_bad_lines_has_no_counter_ending() {
    if skip() {
        return;
    }
    let dir = folder();
    let chi = dir.join("projects/chi");
    files(&run_dir(&chi, RUN_P), &state("Done", ""), BAD_LOG, "", "");
    let project = chi.display().to_string();
    let args = ["--print-metrics", "--project", project.as_str()];
    let text = stdout(&once(&dir, &args));
    is(&text, BAD_LINES, 1.0);
    let kind = format!("# TYPE {BAD_LINES} gauge");
    assert!(text.lines().any(|l| l == kind), "{text}");
    let help = format!("# HELP {BAD_LINES} ");
    assert!(text.contains(&help), "{text}");
    assert!(!text.contains("bad_lines_total"), "{text}");
    fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------
// 4. The skip of `tests/exporter.rs` on a CI machine

#[test]
fn the_exporter_tests_fail_with_ci_when_python_cannot_run() {
    let (good, text) = no_python(None);
    assert!(good, "{text}");
    assert!(text.contains("1 passed"), "{text}");
    assert!(text.contains("skipped"), "{text}");
    for ci in ["true", ""] {
        let (good, text) = no_python(Some(ci));
        assert!(!good, "CI={ci}: {text}");
        assert!(text.contains("1 failed"), "CI={ci}: {text}");
        assert!(text.contains("CI"), "CI={ci}: {text}");
        assert!(text.contains("python3"), "CI={ci}: {text}");
    }
}

// ---------------------------------------------------------------------
// 5. The time limit of the server

#[test]
fn the_server_closes_a_silent_socket_and_then_answers() {
    if skip() {
        return;
    }
    let Some(port) = free_port() else {
        return;
    };
    let dir = folder();
    let mut cmd = exporter(&dir);
    cmd.args(["--no-notify", "--port", port.as_str()]);
    cmd.arg("--db").arg(db(&dir));
    let server = Server(cmd.spawn().unwrap());
    let first = fetch(&port, "/metrics", "codeumbrella_last_pass");
    let addr = format!("127.0.0.1:{port}");
    let mut silent = TcpStream::connect(&addr).unwrap();
    let limit = Some(Duration::from_secs(20));
    silent.set_read_timeout(limit).unwrap();
    let start = Instant::now();
    let mut buf = [0_u8; 64];
    let read = silent.read(&mut buf);
    let waited = start.elapsed();
    let after = fetch(&port, "/metrics", "codeumbrella_last_pass");
    drop(server);
    fs::remove_dir_all(&dir).unwrap();
    assert!(first.contains(" 200 "), "{first}");
    let kind = read.as_ref().err().map(io::Error::kind);
    let reset = kind == Some(ErrorKind::ConnectionReset);
    assert!(matches!(&read, Ok(0)) || reset, "{read:?}");
    let low = Duration::from_secs(4);
    let high = Duration::from_secs(15);
    assert!((low..high).contains(&waited), "{waited:?}");
    assert!(after.contains(" 200 "), "{after}");
}

// ---------------------------------------------------------------------
// 6. A read error

#[test]
fn a_read_error_keeps_the_rows_of_the_run_and_counts_a_bad_line() {
    if skip() {
        return;
    }
    let dir = folder();
    let tau = dir.join("projects/tau");
    let run = run_dir(&tau, RUN_P);
    files(&run, &state("Stopped", ""), LOG, EVENTS_P, WALL);
    let project = tau.display().to_string();
    let args = ["--print-metrics", "--project", project.as_str()];
    let text = stdout(&once(&dir, &args));
    is(&text, BAD_LINES, 0.0);
    let before = rows_of_p(&dir);
    // One run, one step, four events, one decision and one stop.
    assert_eq!(before.len(), 8, "{before:?}");
    for name in FILES {
        let path = run.join(name);
        set_mode(&path, 0o000);
        assert!(fs::read(&path).is_err(), "{name}: a read with mode 000");
        let out = once(&dir, &args);
        set_mode(&path, 0o644);
        is(&stdout(&out), BAD_LINES, 1.0);
        assert_eq!(rows_of_p(&dir), before, "{name}");
        let err = stderr(&out);
        let shown = path.display().to_string();
        let lines = err.lines().filter(|l| l.contains("PermissionError"));
        let named: Vec<&str> = lines.collect();
        assert_eq!(named.len(), 1, "{name}: {err}");
        assert!(named[0].contains(&shown), "{name}: {err}");
        assert!(!err.contains("Traceback"), "{name}: {err}");
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_folder_or_a_fifo_in_place_of_a_file_gives_null() {
    if skip() {
        return;
    }
    let dir = folder();
    let tau = dir.join("projects/tau");
    let run = run_dir(&tau, RUN_P);
    files(&run, "", "", EVENTS_P, "");
    mkdir(&run.join("state.json"));
    fifo(&run.join("log.jsonl"));
    let project = tau.display().to_string();
    let args = ["--print-metrics", "--project", project.as_str()];
    let text = stdout(&once(&dir, &args));
    is(&text, BAD_LINES, 0.0);
    let sql = format!("SELECT status, task FROM runs WHERE run_id = '{RUN_P}'");
    assert_eq!(rows(&dir, &sql), [parse("[null, null]")]);
    let steps = rows(&dir, "SELECT count(*) FROM steps");
    assert_eq!(steps, [parse("[0]")]);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_boot_time_survives_a_read_error() {
    if skip() {
        return;
    }
    assert_eq!(unit(BOOT_UNIT), parse("[null]"));
}

#[test]
fn read_plain_lets_each_other_os_error_go_out() {
    if skip() {
        return;
    }
    let got = unit(OTHER_ERROR_UNIT);
    assert_eq!(got, parse("[true, true, true]"));
}

#[test]
fn an_unreadable_exit_file_counts_as_no_file() {
    if skip() {
        return;
    }
    let dir = folder();
    let kappa = dir.join("projects/kappa");
    let t = |ago: i64| stamp(KILL_BASE - ago);
    let events = KILL.replace("REP", &t(70)).replace("ALIVE", &t(100));
    let run = run_dir(&kappa, RUN_P);
    files(&run, &state("Stopped", ""), "", &events, "");
    let locked = kappa.join(".codeumbrella/out-1.txt");
    write(&locked, &format!("exit 143 {}\n", t(90)));
    set_mode(&locked, 0o000);
    assert!(fs::read(&locked).is_err(), "a read with mode 000");
    let open = kappa.join(".codeumbrella/out-2.txt");
    write(&open, &format!("exit 137 {}\n", t(80)));
    let project = kappa.display().to_string();
    let args = ["--print-metrics", "--project", project.as_str()];
    let text = stdout(&once(&dir, &args));
    set_mode(&locked, 0o644);
    is(&text, BAD_LINES, 0.0);
    let sql = "SELECT run_id, cause_class FROM stops";
    let got = Value::Array(rows(&dir, sql));
    assert_eq!(got, json!([[RUN_P, "sigkill"]]));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_unreadable_list_of_projects_stops_the_pass_and_scan() {
    if skip() {
        return;
    }
    let dir = folder();
    let list = dir.join("config/codeumbrella/projects");
    write(&list, "/old/project\n");
    set_mode(&list, 0o000);
    assert!(fs::read(&list).is_err(), "a read with mode 000");
    let mut cmd = exporter(&dir);
    cmd.args(["--once", "--no-notify"]);
    cmd.arg("--db").arg(db(&dir));
    let out = cmd.output().unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("PermissionError"), "{err}");
    let top = dir.join("top");
    mkdir(&top.join("a/.codeumbrella/runs"));
    let mut cmd = exporter(&dir);
    cmd.arg("scan").arg(&top);
    let out = cmd.output().unwrap();
    set_mode(&list, 0o644);
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains(&list.display().to_string()), "{err}");
    assert!(!err.contains("Traceback"), "{err}");
    // Python on a Mac can add a line about its cache, so count only
    // the lines that name the list file.
    let shown = list.display().to_string();
    let named = err.lines().filter(|l| l.contains(&shown)).count();
    assert_eq!(named, 1, "{err}");
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text, "/old/project\n");
    fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------
// 7. The ending of a stop

#[test]
fn a_requeue_after_a_clean_ends_the_stop() {
    if skip() {
        return;
    }
    let dir = folder();
    let stopped = state("Stopped", "");
    let lone = dir.join("projects/lone");
    files(&run_dir(&lone, RUN_P), &stopped, "", EVENTS_P, "");
    let twin = dir.join("projects/twin");
    files(&run_dir(&twin, RUN_S), &stopped, "", EVENTS_P, "");
    let later = state("Running", "");
    files(&run_dir(&twin, RUN_Q), &later, "", EVENTS_Q, "");
    let lone_path = lone.display().to_string();
    let twin_path = twin.display().to_string();
    let mut args = vec!["--project", lone_path.as_str()];
    args.extend_from_slice(&["--project", twin_path.as_str()]);
    once(&dir, &args);
    let sql = r#"SELECT run_id, ended, how, "by" FROM stops ORDER BY run_id"#;
    let got = Value::Array(rows(&dir, sql));
    assert_eq!(got, parse(STOP_ROWS));
    fs::remove_dir_all(&dir).unwrap();
}

// ---------------------------------------------------------------------
// 8. The lock and the characters of `scan`

#[test]
fn scan_waits_for_the_lock_of_the_list() {
    if skip() {
        return;
    }
    let dir = folder();
    let top = dir.join("top");
    mkdir(&top.join("a/.codeumbrella/runs"));
    mkdir(&top.join("b/.codeumbrella/runs"));
    let a = top.join("a").display().to_string();
    let b = top.join("b").display().to_string();
    let list = dir.join("config/codeumbrella/projects");
    write(&list, "/old/project\n");
    let mut file = fs::OpenOptions::new().append(true).open(&list).unwrap();
    file.lock().unwrap();
    let mut cmd = exporter(&dir);
    cmd.arg("scan").arg(&top);
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    thread::sleep(Duration::from_secs(2));
    let waited = child.try_wait().unwrap().is_none();
    let mid = fs::read_to_string(&list).unwrap();
    // A different command adds a while `scan` waits for the lock.
    file.write_all(format!("{a}\n").as_bytes()).unwrap();
    file.unlock().unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(waited, "scan ended while the test had the lock");
    assert_eq!(mid, "/old/project\n");
    assert!(out.status.success(), "{}", stderr(&out));
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text, format!("/old/project\n{a}\n{b}\n"));
    let said = stdout(&out);
    assert!(said.contains(&format!("Added: {b}")), "{said}");
    assert!(!said.contains(&format!("Added: {a}")), "{said}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn scan_refuses_a_path_with_a_control_character() {
    if skip() {
        return;
    }
    let dir = folder();
    let top = dir.join("top");
    mkdir(&top.join("ok/.codeumbrella/runs"));
    for name in ODD_NAMES.split('|') {
        mkdir(&top.join(name).join(".codeumbrella/runs"));
    }
    let mut cmd = exporter(&dir);
    cmd.arg("scan").arg(&top);
    let out = cmd.output().unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(!err.contains("Traceback"), "{err}");
    // Python on a Mac can add a line about its cache, so count only
    // the lines that name a refused path.
    let base = top.display().to_string();
    let lines: Vec<&str> = err.lines().filter(|l| l.contains(&base)).collect();
    assert_eq!(lines.len(), 7, "{err}");
    for shown in ASCII_NAMES {
        let has = lines.iter().filter(|l| l.contains(shown)).count();
        assert_eq!(has, 1, "{shown}: {err}");
    }
    let good = top.join("ok").display().to_string();
    let list = dir.join("config/codeumbrella/projects");
    let text = fs::read_to_string(&list).unwrap();
    assert_eq!(text, format!("{good}\n"));
    let said = stdout(&out);
    assert!(said.contains(&format!("Added: {good}")), "{said}");
    fs::remove_dir_all(&dir).unwrap();
}
