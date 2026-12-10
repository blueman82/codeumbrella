//! Tests of the copy of the database of `scripts/metrics-exporter`.
//! The exporter writes its data into a work file. After each pass,
//! it puts a complete copy in the position of the database file with
//! one rename. A lock keeps two exporters from one copy at the same
//! time. The tests start the script with `python3 -I` in the temp
//! folder. They use no worker and no network.
//!
//! A test fails if `python3` cannot run and the environment has the
//! value `CI`.

use serde_json::{Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{env, thread};

static COUNT: AtomicU32 = AtomicU32::new(0);

/// The first run of the project alpha.
const RUN_A: &str = "run-1764583200-0001";

/// A run that a test adds after the first pass.
const RUN_B: &str = "run-1764590400-0002";

/// The file name of the database that Grafana reads.
const DB: &str = "metrics.db";

/// The work file of the exporter.
const WORK: &str = "metrics.db.work";

/// The second name of the database file of the pass before.
const PREV: &str = "metrics.db.prev";

/// The copy before its rename.
const COPY: &str = "metrics.db.new";

/// The lock file of the copy.
const LOCK: &str = "metrics.db.lock";

/// The start of each error line of the exporter.
const HEAD: &str = "metrics-exporter: ";

/// Prints the rows of the SQL `sys.argv[2]` in the database
/// `sys.argv[1]` as one JSON list. It opens the file read-only.
const QUERY: &str = r"
import json, pathlib, sqlite3, sys
uri = pathlib.Path(sys.argv[1]).resolve().as_uri() + '?mode=ro'
con = sqlite3.connect(uri, uri=True)
print(json.dumps([list(r) for r in con.execute(sys.argv[2])]))
";

/// Prints the lines of the dump of the database `sys.argv[1]` as one
/// JSON list. It opens the file read-only.
const DUMP: &str = r"
import json, pathlib, sqlite3, sys
uri = pathlib.Path(sys.argv[1]).resolve().as_uri() + '?mode=ro'
con = sqlite3.connect(uri, uri=True)
print(json.dumps(list(con.iterdump())))
";

/// Runs the SQL `sys.argv[2]` on the database `sys.argv[1]`, and
/// writes.
const EXEC: &str = r"
import sqlite3, sys
con = sqlite3.connect(sys.argv[1])
con.executescript(sys.argv[2])
con.commit()
";

/// Reads the script and makes the module `m` from it.
const LOAD: &str = r#"
import importlib.machinery, importlib.util, json, sys
loader = importlib.machinery.SourceFileLoader("exporter", sys.argv[1])
spec = importlib.util.spec_from_loader("exporter", loader)
m = importlib.util.module_from_spec(spec)
loader.exec_module(m)
"#;

/// Gives the function `free()`. It tries the lock of the database
/// `sys.argv[2]` with `LOCK_NB` and frees it again. It tells if the
/// lock was free.
const FREE: &str = r"
import fcntl, os
def free():
    fd = os.open(sys.argv[2] + '.lock', os.O_RDWR | os.O_CREAT, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        fcntl.flock(fd, fcntl.LOCK_UN)
        return True
    except OSError:
        return False
    finally:
        os.close(fd)
";

/// Runs the loop of `main` for two passes. `serve` starts no server,
/// and it looks at the files before the server starts. The second
/// sleep stops the loop, and each sleep tries the lock. Prints the
/// count of the sleeps and if the second name is there. Also prints
/// the result of each try of the lock. Then it prints the facts at the
/// start of the server.
const LOOP_UNIT: &str = r"
import os, pathlib, sqlite3
class Halt(BaseException):
    pass
db = sys.argv[2]
sleeps = []
frees = []
served = []
def nap(secs):
    sleeps.append(secs)
    frees.append(free())
    if len(sleeps) == 2:
        raise Halt()
def start(page, port):
    work = os.path.exists(db + '.work')
    uri = pathlib.Path(db).resolve().as_uri() + '?mode=ro'
    con = sqlite3.connect(uri, uri=True)
    ok = con.execute('PRAGMA integrity_check').fetchall()
    con.close()
    served.append([work, ok])
m.serve = start
m.time.sleep = nap
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
there = os.path.exists(db + '.prev')
print(json.dumps([len(sleeps), there, frees, served]))
";

/// Runs `main` with `--once`. Then it puts a test function in the
/// position of `os.replace`, and runs `main` with `--once` again. At
/// each call for the database path, the test function looks at the
/// files. Prints the two exit codes and the
/// facts of each such call.
const REPLACE_UNIT: &str = r"
import os, pathlib, sqlite3
db = sys.argv[2]
first = m.main(['--once', '--no-notify', '--db', db])
node = os.stat(db).st_ino
with open(db, 'rb') as f:
    before = f.read()
real = os.replace
calls = []
def same(a, b):
    return os.path.abspath(os.fspath(a)) == os.path.abspath(b)
def wrap(src, dst, *rest, **named):
    if same(dst, db):
        uri = pathlib.Path(src).resolve().as_uri() + '?mode=ro'
        con = sqlite3.connect(uri, uri=True)
        ok = con.execute('PRAGMA integrity_check').fetchall()
        con.close()
        with open(db, 'rb') as f:
            kept = f.read() == before
        here = os.stat(db).st_ino == node
        calls.append([same(src, db + '.new'), ok, here, kept])
    return real(src, dst, *rest, **named)
os.replace = wrap
second = m.main(['--once', '--no-notify', '--db', db])
print(json.dumps([first, second, calls]))
";

/// Runs `main` with `--once` and a pass that gives a `KeyError`.
/// Prints the exit code and if the work file and the database file
/// are there.
const ERROR_UNIT: &str = r"
import os
def fake(con, args, last):
    raise KeyError('pass')
m.one_pass = fake
db = sys.argv[2]
code = m.main(['--once', '--no-notify', '--db', db])
there = [os.path.exists(db + '.work'), os.path.exists(db)]
print(json.dumps([code] + there))
";

/// Runs `main` with `--once`. Then it puts a folder with a file at
/// the second name, and runs the loop for two passes. Each sleep tries
/// the lock. Prints the exit code of the first start and the count of
/// the sleeps. Also prints the result of each try of the lock.
const BAD_LOOP_UNIT: &str = r"
import os
class Halt(BaseException):
    pass
sleeps = []
frees = []
def nap(secs):
    sleeps.append(secs)
    frees.append(free())
    if len(sleeps) == 2:
        raise Halt()
db = sys.argv[2]
first = m.main(['--once', '--no-notify', '--db', db])
os.makedirs(db + '.prev/keep')
m.serve = lambda page, port: None
m.time.sleep = nap
try:
    m.main(['--no-notify', '--db', db, '--port', '9999'])
except Halt:
    pass
print(json.dumps([first, len(sleeps), frees]))
";

/// Holds the lock of the database `sys.argv[1]` with `flock`. It
/// removes the work file, and starts the command `sys.argv[2:]`. After
/// 3 seconds, it frees the lock. Prints if the command waited with no
/// work file, no copy and no rename. Then it prints the exit code of
/// the command, and if the rename came after the lock.
const HOLD: &str = r"
import fcntl, json, os, subprocess, sys, time
db = sys.argv[1]
lock = os.open(db + '.lock', os.O_RDWR | os.O_CREAT, 0o600)
fcntl.flock(lock, fcntl.LOCK_EX)
node = os.stat(db).st_ino
os.remove(db + '.work')
out = subprocess.DEVNULL
child = subprocess.Popen(sys.argv[2:], stdout=out)
time.sleep(3)
waits = child.poll() is None
same = os.stat(db).st_ino == node
no_work = not os.path.exists(db + '.work')
no_copy = not os.path.exists(db + '.new')
fcntl.flock(lock, fcntl.LOCK_UN)
code = child.wait(timeout=120)
moved = os.stat(db).st_ino != node
print(json.dumps([waits, same, no_work, no_copy, code, moved]))
";

// ---------------------------------------------------------------------
// Helpers

/// A temp folder that goes away at the end of the test.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A new empty folder in the temp folder, with its full path. It
/// removes a folder of the same name from before.
fn folder() -> Temp {
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let name = format!("cu-exporter-copy-{}-{n}", std::process::id());
    let dir = env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    Temp(fs::canonicalize(&dir).unwrap())
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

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

/// The path of the file `name` in the database folder of `dir`.
fn data(dir: &Path, name: &str) -> PathBuf {
    dir.join("data").join(name)
}

/// A text of 960 bytes that is no database.
fn bad_db() -> String {
    "not a database\n".repeat(64)
}

/// Makes a `Done` run `id` of the project alpha in `dir`.
fn add_run(dir: &Path, id: &str) {
    let project = dir.join("projects/alpha");
    let run = project.join(".codeumbrella/runs").join(id);
    let state = json!({
        "task": format!("Purpose: Copy {id}.\n"),
        "tool": "claude", "status": "Done", "at": "merge",
        "note": "", "since": "", "starts": 1
    });
    write(&run.join("state.json"), &state.to_string());
    write(&run.join("log.jsonl"), "");
}

/// The exporter with `python3 -I`, `--once` and `--no-notify`. `HOME`
/// and the XDG folders are in `dir`. The database is `dir/data/metrics.db`.
fn exporter(dir: &Path) -> Command {
    let script = root().join("scripts/metrics-exporter");
    let mut cmd = Command::new("python3");
    cmd.arg("-I").arg(script);
    cmd.env("HOME", dir.join("home"));
    cmd.env("XDG_CONFIG_HOME", dir.join("config"));
    cmd.env("XDG_DATA_HOME", dir.join("xdg"));
    cmd.args(["--once", "--no-notify", "--db"]);
    cmd.arg(data(dir, DB));
    cmd
}

/// One pass for the project alpha of `dir`. It ends good.
fn pass(dir: &Path) -> Output {
    let mut cmd = exporter(dir);
    cmd.arg("--project").arg(dir.join("projects/alpha"));
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    out
}

/// Waits for a new second. The exporter keys a sample by the full
/// second, so the next pass writes a new sample.
fn next_second() {
    thread::sleep(Duration::from_millis(1100));
}

/// The rows of `sql` in the database `file`, read-only.
fn rows(file: &Path, sql: &str) -> Value {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", QUERY]).arg(file).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{sql}: {}", stderr(&out));
    serde_json::from_str(stdout(&out).trim()).unwrap()
}

/// Each line of the dump of the database `file`, read-only.
fn dump(file: &Path) -> Value {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", DUMP]).arg(file);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    serde_json::from_str(stdout(&out).trim()).unwrap()
}

/// Runs `sql` on the database `file`, and writes.
fn exec(file: &Path, sql: &str) {
    let mut py = Command::new("python3");
    py.args(["-I", "-c", EXEC]).arg(file).arg(sql);
    let out = py.output().unwrap();
    assert!(out.status.success(), "{sql}: {}", stderr(&out));
}

/// Runs `LOAD` and then `body` in `dir`, with the database path of
/// `dir`. Gives the JSON that it prints and its standard error.
fn unit(dir: &Path, body: &str) -> (Value, String) {
    let code = format!("{LOAD}{body}");
    let script = root().join("scripts/metrics-exporter");
    let mut py = Command::new("python3");
    // With -B, Python writes no cache file next to the script.
    py.args(["-I", "-B", "-c"]).arg(&code).arg(script);
    py.arg(data(dir, DB)).current_dir(dir);
    py.env("HOME", dir.join("home"));
    py.env("XDG_CONFIG_HOME", dir.join("config"));
    py.env("XDG_DATA_HOME", dir.join("xdg"));
    let out = py.output().unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let found: Value = serde_json::from_str(stdout(&out).trim()).unwrap();
    (found, stderr(&out))
}

/// The sorted names of the files in the database folder of `dir`.
fn names(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir.join("data")).unwrap() {
        let name = entry.unwrap().file_name();
        found.push(name.to_string_lossy().into_owned());
    }
    found.sort();
    found
}

/// The permission bits of `path`.
fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// The inode number of `path`. It follows no link.
fn inode(path: &Path) -> u64 {
    fs::symlink_metadata(path).unwrap().ino()
}

/// Each byte of the open file `file`, from its start.
fn bytes_of(file: &mut File) -> Vec<u8> {
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut found = Vec::new();
    file.read_to_end(&mut found).unwrap();
    found
}

/// The lines of `err` that name `path`. Python on a Mac can add a
/// line about its cache, so a test counts only these lines.
fn lines_with(err: &str, path: &Path) -> Vec<String> {
    let shown = path.display().to_string();
    let found = err.lines().filter(|l| l.contains(&shown));
    found.map(str::to_owned).collect()
}

/// The result of `PRAGMA integrity_check` on the database `file`.
fn check(file: &Path) -> Value {
    rows(file, "PRAGMA integrity_check")
}

// ---------------------------------------------------------------------
// The copy after a pass

#[test]
fn a_pass_gives_a_complete_copy_with_the_data_of_that_pass() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    pass(&dir.0);
    let db = data(&dir.0, DB);
    let work = data(&dir.0, WORK);
    assert_eq!(names(&dir.0), [DB, LOCK, WORK]);
    assert_eq!(mode(&data(&dir.0, LOCK)), 0o600);
    assert_eq!(check(&db), json!([["ok"]]));
    let sql = "SELECT run_id FROM runs ORDER BY 1";
    assert_eq!(rows(&db, sql), json!([[RUN_A]]));
    assert_eq!(dump(&db), dump(&work));
    assert_eq!(mode(&db), 0o600);
    assert_eq!(mode(&work), 0o600);
    // A second pass with a new run and a new sample.
    add_run(&dir.0, RUN_B);
    next_second();
    pass(&dir.0);
    assert_eq!(names(&dir.0), [DB, LOCK, PREV, WORK]);
    assert_eq!(check(&db), json!([["ok"]]));
    assert_eq!(rows(&db, sql), json!([[RUN_A], [RUN_B]]));
    let count = "SELECT count(*) FROM sleep_samples";
    assert_eq!(rows(&db, count), json!([[2]]));
    assert_eq!(dump(&db), dump(&work));
    assert_eq!(mode(&db), 0o600);
}

#[test]
fn a_pass_changes_the_database_file_only_by_a_rename() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    pass(&dir.0);
    let db = data(&dir.0, DB);
    let prev = data(&dir.0, PREV);
    // A reader keeps the file of the first pass open.
    let mut first = File::open(&db).unwrap();
    let first_bytes = bytes_of(&mut first);
    let first_node = first.metadata().unwrap().ino();
    next_second();
    pass(&dir.0);
    // The second name holds the file of the first pass, with no change.
    assert_eq!(inode(&prev), first_node);
    assert_eq!(first.metadata().unwrap().nlink(), 1);
    assert_eq!(bytes_of(&mut first), first_bytes);
    assert_ne!(inode(&db), first_node);
    let mut second = File::open(&db).unwrap();
    let second_bytes = bytes_of(&mut second);
    assert_ne!(second_bytes, first_bytes);
    let second_node = second.metadata().unwrap().ino();
    next_second();
    pass(&dir.0);
    // The second name of the first pass is gone.
    assert_eq!(first.metadata().unwrap().nlink(), 0);
    assert_eq!(inode(&prev), second_node);
    assert_eq!(bytes_of(&mut second), second_bytes);
    assert_ne!(inode(&db), second_node);
}

#[test]
fn a_copy_file_from_before_goes_away_and_its_link_target_stays() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    let outside = dir.0.join("outside.txt");
    write(&outside, "keep\n");
    let copy = data(&dir.0, COPY);
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    symlink(&outside, &copy).unwrap();
    pass(&dir.0);
    assert_eq!(names(&dir.0), [DB, LOCK, WORK]);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep\n");
    let db = data(&dir.0, DB);
    assert_eq!(mode(&db), 0o600);
    assert_eq!(check(&db), json!([["ok"]]));
    // A plain file with the mode 644 from before.
    write(&copy, "partial\n");
    let open = fs::Permissions::from_mode(0o644);
    fs::set_permissions(&copy, open).unwrap();
    next_second();
    pass(&dir.0);
    assert_eq!(names(&dir.0), [DB, LOCK, PREV, WORK]);
    assert_eq!(mode(&db), 0o600);
    assert_eq!(check(&db), json!([["ok"]]));
}

#[test]
fn a_second_exporter_waits_for_the_lock() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    pass(&dir.0);
    next_second();
    let mut held = exporter(&dir.0);
    held.arg("--project").arg(dir.0.join("projects/alpha"));
    let mut py = Command::new("python3");
    py.args(["-I", "-c", HOLD]).arg(data(&dir.0, DB));
    py.arg(held.get_program()).args(held.get_args());
    let envs = held.get_envs().filter_map(|(k, v)| Some((k, v?)));
    py.envs(envs);
    let out = py.output().unwrap();
    let err = stderr(&out);
    assert!(out.status.success(), "{err}");
    let found: Value = serde_json::from_str(stdout(&out).trim()).unwrap();
    let want = json!([true, true, true, true, 0, true]);
    assert_eq!(found, want, "{err}");
    let db = data(&dir.0, DB);
    assert_eq!(check(&db), json!([["ok"]]));
    let sql = "SELECT run_id FROM runs";
    assert_eq!(rows(&db, sql), json!([[RUN_A]]));
    assert_eq!(names(&dir.0), [DB, LOCK, PREV, WORK]);
}

#[test]
fn the_loop_makes_a_copy_after_each_pass() {
    if skip() {
        return;
    }
    let dir = folder();
    let body = format!("{FREE}{LOOP_UNIT}");
    let (found, err) = unit(&dir.0, &body);
    let served = json!([[true, [["ok"]]]]);
    let want = json!([2, true, [true, true], served]);
    assert_eq!(found, want, "{err}");
    assert_eq!(check(&data(&dir.0, DB)), json!([["ok"]]));
}

#[test]
fn the_rename_puts_a_complete_copy_on_the_unchanged_file() {
    if skip() {
        return;
    }
    let dir = folder();
    let (found, err) = unit(&dir.0, REPLACE_UNIT);
    let call = json!([true, [["ok"]], true, true]);
    assert_eq!(found, json!([0, 0, [call]]), "{err}");
    assert_eq!(check(&data(&dir.0, DB)), json!([["ok"]]));
}

#[test]
fn a_pass_with_an_error_also_makes_the_copy() {
    if skip() {
        return;
    }
    let dir = folder();
    let (found, err) = unit(&dir.0, ERROR_UNIT);
    assert_eq!(found, json!([1, true, true]), "{err}");
    let sql = "SELECT count(*) FROM sqlite_master WHERE name = 'runs'";
    assert_eq!(rows(&data(&dir.0, DB), sql), json!([[1]]));
}

// ---------------------------------------------------------------------
// An error of the copy

#[test]
fn a_copy_error_keeps_the_database_file_and_ends_with_code_1() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    pass(&dir.0);
    let db = data(&dir.0, DB);
    let node = inode(&db);
    let before = fs::read(&db).unwrap();
    // A folder with a file in it cannot go away as a file.
    let keep = data(&dir.0, PREV).join("keep");
    fs::create_dir_all(&keep).unwrap();
    next_second();
    let mut cmd = exporter(&dir.0);
    cmd.arg("--project").arg(dir.0.join("projects/alpha"));
    let out = cmd.output().unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let named = lines_with(&err, &db);
    assert_eq!(named.len(), 1, "{err}");
    assert!(named[0].starts_with(HEAD), "{err}");
    assert!(!err.contains("Traceback"), "{err}");
    assert_eq!(inode(&db), node);
    assert_eq!(fs::read(&db).unwrap(), before);
}

#[test]
fn a_copy_error_in_the_loop_does_not_stop_the_exporter() {
    if skip() {
        return;
    }
    let dir = folder();
    let body = format!("{FREE}{BAD_LOOP_UNIT}");
    let (found, err) = unit(&dir.0, &body);
    let want = json!([0, 2, [true, true]]);
    assert_eq!(found, want, "{err}");
    let named = lines_with(&err, &data(&dir.0, DB));
    assert_eq!(named.len(), 2, "{err}");
    for line in &named {
        assert!(line.starts_with(HEAD), "{err}");
    }
    assert!(!err.contains("Traceback"), "{err}");
}

// ---------------------------------------------------------------------
// The start

#[test]
fn a_start_takes_its_work_file_from_the_database_file() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    pass(&dir.0);
    let db = data(&dir.0, DB);
    let work = data(&dir.0, WORK);
    let add = |key: &str| format!("INSERT INTO notices VALUES ('{key}', 't');");
    exec(&db, &add("kept"));
    exec(&work, &add("dropped"));
    next_second();
    pass(&dir.0);
    let sql = "SELECT key FROM notices ORDER BY key";
    assert_eq!(rows(&db, sql), json!([["kept"]]));
    assert_eq!(rows(&work, sql), json!([["kept"]]));
}

#[test]
fn a_start_with_no_database_file_drops_the_work_file_from_before() {
    if skip() {
        return;
    }
    let dir = folder();
    add_run(&dir.0, RUN_A);
    let work = data(&dir.0, WORK);
    write(&work, &bad_db());
    pass(&dir.0);
    let db = data(&dir.0, DB);
    let sql = "SELECT run_id FROM runs";
    assert_eq!(rows(&db, sql), json!([[RUN_A]]));
    assert_eq!(dump(&db), dump(&work));
}

#[test]
fn a_database_file_that_is_no_database_stops_the_start() {
    if skip() {
        return;
    }
    let dir = folder();
    let db = data(&dir.0, DB);
    write(&db, &bad_db());
    let out = exporter(&dir.0).output().unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let named = lines_with(&err, &db);
    assert_eq!(named.len(), 1, "{err}");
    assert!(named[0].starts_with(HEAD), "{err}");
    assert!(!err.contains("Traceback"), "{err}");
    assert_eq!(fs::read_to_string(&db).unwrap(), bad_db());
}
