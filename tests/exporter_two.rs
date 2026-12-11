//! Tests of a second start of `scripts/metrics-exporter` beside the
//! loop, and of a pass that keeps a transaction open. The tests start
//! the script with `python3 -I` in the temp folder.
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
fn a_bad_pass_keeps_no_open_transaction() {
    if skip() {
        return;
    }
    for arg in ["before", "after"] {
        let (found, err) = unit(arg, OPEN_UNIT, arg);
        assert_eq!(found, json!(1), "{err}");
    }
}
