//! Tests of a second start of `scripts/metrics-exporter` beside the
//! loop, and of a pass that keeps a transaction open. Also tests of the
//! lock that holds a pass and its copy. The tests start the script with
//! `python3 -I` in the temp folder.
//!
//! A test fails if `python3` cannot run and the environment has the
//! value `CI`.

use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

/// Reads the script and makes the module `m` from it. The alarm ends a
/// copy that waits with no end.
const LOAD: &str = r#"
import importlib.machinery, importlib.util, json, os, signal, sys
signal.alarm(120)
loader = importlib.machinery.SourceFileLoader("exporter", sys.argv[1])
spec = importlib.util.spec_from_loader("exporter", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
db = sys.argv[2]
class Halt(BaseException):
    pass
m.serve = lambda page, port: None
real = m.time.sleep
"#;

/// Runs the loop. In its first sleep, a second start runs with
/// `--once`. In its second sleep, the database file goes away before
/// such a start. Prints the exit codes of these starts, and if the work
/// file stays the same file.
const SECOND_UNIT: &str = r"
once = ['--once', '--no-notify', '--db', db]
sleeps, codes, nodes = [], [], []
def nap(secs):
    if secs != m.TICK_SECONDS:
        return real(secs)
    sleeps.append(secs)
    nodes.append(os.stat(db + '.work').st_ino)
    real(1.1)
    if len(sleeps) == 3:
        raise Halt()
    if len(sleeps) == 2:
        os.remove(db)
    codes.append(m.main(once))
    real(1.1)
m.time.sleep = nap
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
print(json.dumps([codes, len(set(nodes))]))
";

/// The second exporter of `ROWS_UNIT`. It runs `main` with `--once`. At
/// its first lock, it asks for the lock with no wait. It prints `free`
/// if it gets the lock. It prints `waits` if a different process holds
/// the lock, and then it waits for the lock.
const KID_UNIT: &str = r"
import fcntl
real_flock, told = fcntl.flock, []
def flock(fd, op):
    if op == fcntl.LOCK_EX and not told:
        told.append(op)
        try:
            real_flock(fd, op | fcntl.LOCK_NB)
        except BlockingIOError:
            print('waits', flush=True)
        else:
            print('free', flush=True)
            return None
    return real_flock(fd, op)
fcntl.flock = flock
sys.exit(m.main(['--once', '--no-notify', '--db', db]))
";

/// Runs `main` with `--once`, and then the loop for two passes. Each
/// pass writes one row of its own. Before its copy, a second exporter
/// starts as a new process with the code of `sys.argv[3]`. The pass goes
/// on only after that process tells what it found at the lock. Prints
/// these words and the exit codes. Also prints the rows in the database
/// file at the end.
const ROWS_UNIT: &str = r"
import sqlite3, subprocess
once = ['--once', '--no-notify', '--db', db]
second = [sys.executable, '-I', '-B', '-c', sys.argv[3], sys.argv[1], db]
kids, told, codes = [], [], []
real_pass = m.one_pass
def one_pass(con, args, last):
    out = real_pass(con, args, last)
    key = 'pass-%d' % (len(kids) + 1)
    with con:
        con.execute('INSERT INTO notices VALUES (?, ?)', (key, 't'))
    kid = subprocess.Popen(second, stdout=subprocess.PIPE, text=True)
    kids.append(kid)
    told.append(kid.stdout.readline().strip())
    return out
m.one_pass = one_pass
m.main(once)
codes.append(kids[-1].wait(60))
sleeps = []
def nap(secs):
    if secs != m.TICK_SECONDS:
        return real(secs)
    sleeps.append(secs)
    codes.append(kids[-1].wait(60))
    if len(sleeps) == 2:
        raise Halt()
    real(1.1)
m.time.sleep = nap
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
con = sqlite3.connect(db)
sql = 'SELECT key FROM notices ORDER BY key'
print(json.dumps([told, codes, [r[0] for r in con.execute(sql)]]))
";

/// Runs `main` with `--once` and `--print-metrics`, and then the loop
/// for two passes. Prints the sequence of the events of each of the two
/// runs. The events are the lock, the release and the pass. They are also
/// the rename of the copy, the output, the server and the sleep.
const ORDER_UNIT: &str = r"
import contextlib
log = []
real_lock, real_pass, real_move = m.copy_lock, m.one_pass, os.replace
@contextlib.contextmanager
def seen(path):
    with real_lock(path):
        log.append('lock')
        yield
        log.append('release')
def one_pass(con, args, last):
    log.append('pass')
    return real_pass(con, args, last)
def move(src, dst):
    if dst == db:
        log.append('copy')
    return real_move(src, dst)
class Out:
    def write(self, text):
        log.append('print')
    def flush(self):
        pass
m.copy_lock, m.one_pass, os.replace = seen, one_pass, move
keep = sys.stdout
sys.stdout = Out()
m.main(['--once', '--print-metrics', '--no-notify', '--db', db])
sys.stdout = keep
first = log[:]
log.clear()
sleeps = []
def nap(secs):
    if secs != m.TICK_SECONDS:
        return real(secs)
    log.append('sleep')
    sleeps.append(secs)
    if len(sleeps) == 2:
        raise Halt()
    real(1.1)
m.time.sleep = nap
m.serve = lambda page, port: log.append('serve')
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
print(json.dumps([first, log]))
";

/// After each start, a folder takes the position of the lock file, so
/// the next lock gives an error. Runs `main` with `--once`, and then the
/// loop. The second sleep of the loop removes the folder. Prints the
/// exit code, the count of passes and the database file after `--once`.
/// Then the count and the file at each sleep, and the database path.
const NO_LOCK_UNIT: &str = r"
real_start, real_pass = m.start_work, m.one_pass
passes, seen = [], []
def start(path):
    con = real_start(path)
    os.remove(path + '.lock')
    os.mkdir(path + '.lock')
    return con
def one_pass(con, args, last):
    passes.append(1)
    return real_pass(con, args, last)
m.start_work, m.one_pass = start, one_pass
code = m.main(['--once', '--no-notify', '--db', db])
first = [code, len(passes), os.path.exists(db)]
os.rmdir(db + '.lock')
def nap(secs):
    if secs != m.TICK_SECONDS:
        return real(secs)
    seen.append([len(passes), os.path.exists(db)])
    if len(seen) == 3:
        raise Halt()
    if len(seen) == 2:
        os.rmdir(db + '.lock')
    real(1.1)
m.time.sleep = nap
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
print(json.dumps([first, seen, db]))
";

/// The events of a start with `--once` and `--print-metrics`.
const ONCE_EVENTS: &str = "lock release lock pass copy release print";

/// The events of the loop for two passes.
const LOOP_EVENTS: &str = "lock release lock pass copy release serve \
     sleep lock pass copy release sleep";

/// Runs `main` with `--once` and a pass that writes a row and then
/// gives an error, with no commit. The error is the one of the argument
/// `sys.argv[3]`. Prints the exit code.
const OPEN_UNIT: &str = r"
def fake(con, args, last):
    con.execute('INSERT INTO notices VALUES (1, 2)')
    if sys.argv[3] == 'after':
        raise m.PassError(1.0)
    raise KeyError('pass')
m.one_pass = fake
print(json.dumps(m.main(['--once', '--no-notify', '--db', db])))
";

/// Tells if `python3` with `sqlite3` cannot run here. With the value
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

/// Runs `LOAD` and then `body` in a new temp folder. Gives the JSON
/// that it prints and its standard error.
fn unit(name: &str, body: &str, arg: &str) -> (Value, String) {
    let id = std::process::id();
    let dir = env::temp_dir().join(format!("cu-exporter-two-{id}-{name}"));
    // A folder of an earlier process with this id can be there.
    if let Err(e) = fs::remove_dir_all(&dir) {
        assert_eq!(e.kind(), ErrorKind::NotFound, "{dir:?}: {e}");
    }
    fs::create_dir_all(&dir).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut py = Command::new("python3");
    // With -B, Python writes no cache file next to the script.
    py.args(["-I", "-B", "-c"]).arg(format!("{LOAD}{body}"));
    py.arg(root.join("scripts/metrics-exporter"));
    py.arg(dir.join("data/metrics.db")).arg(arg);
    py.env("HOME", dir.join("home"));
    py.env("XDG_CONFIG_HOME", dir.join("config"));
    py.env("XDG_DATA_HOME", dir.join("xdg"));
    let out = py.output().unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{:?}: {err}", out.status);
    (serde_json::from_slice(&out.stdout).unwrap(), err)
}

#[test]
fn a_second_start_keeps_the_work_file_of_the_loop() {
    if skip() {
        return;
    }
    let (found, err) = unit("second", SECOND_UNIT, "");
    assert_eq!(found, json!([[0, 0], 1]), "{err}");
    assert!(!err.contains("metrics-exporter: pass in"), "{err}");
    assert!(!err.contains("metrics-exporter: copy into"), "{err}");
}

#[test]
fn a_second_start_before_the_copy_keeps_the_rows_of_the_pass() {
    if skip() {
        return;
    }
    let kid = format!("{LOAD}{KID_UNIT}");
    let (found, err) = unit("rows", ROWS_UNIT, &kid);
    let told = ["waits", "waits", "waits"];
    let keys = ["pass-1", "pass-2", "pass-3"];
    assert_eq!(found, json!([told, [0, 0, 0], keys]), "{err}");
    assert!(!err.contains("metrics-exporter: pass in"), "{err}");
    assert!(!err.contains("metrics-exporter: copy into"), "{err}");
}

#[test]
fn one_lock_holds_each_pass_and_its_copy() {
    if skip() {
        return;
    }
    let (found, err) = unit("order", ORDER_UNIT, "");
    let once: Vec<&str> = ONCE_EVENTS.split_whitespace().collect();
    let looped: Vec<&str> = LOOP_EVENTS.split_whitespace().collect();
    let got = &found[0];
    assert_eq!(*got, json!(once), "expected {once:?}, found {got}: {err}");
    let got = &found[1];
    assert_eq!(
        *got,
        json!(looped),
        "expected {looped:?}, found {got}: {err}"
    );
}

#[test]
fn a_lock_error_runs_no_pass_and_the_loop_goes_on() {
    if skip() {
        return;
    }
    let (found, err) = unit("nolock", NO_LOCK_UNIT, "");
    assert_eq!(found[0], json!([1, 0, false]), "{err}");
    let seen = json!([[0, false], [0, false], [1, true]]);
    assert_eq!(found[1], seen, "{err}");
    let path = &found[2];
    let Some(db) = path.as_str() else {
        panic!("the database path is not text, found {path}: {err}");
    };
    let head = format!("metrics-exporter: lock of {db}: ");
    let lines = err.lines().filter(|l| l.starts_with(&head));
    let lines: Vec<&str> = lines.collect();
    assert_eq!(lines.len(), 3, "{err}");
    for line in lines {
        assert!(line.contains("Is a directory"), "{err}");
    }
    assert!(!err.contains("metrics-exporter: copy into"), "{err}");
    assert!(!err.contains("Traceback"), "{err}");
}

#[test]
fn a_bad_pass_keeps_no_open_transaction() {
    if skip() {
        return;
    }
    for arg in ["before", "after"] {
        let (found, err) = unit(arg, OPEN_UNIT, arg);
        assert_eq!(found, json!(1), "{err}");
    }
}
