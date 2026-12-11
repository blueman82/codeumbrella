//! Tests of the line of the heartbeat for a clock before 1970.
//! A child test gives the heartbeat a simulated clock. No AI, no network.

use codeumbrella::engine::Heartbeat;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fs, thread};

static FOLDERS: AtomicU32 = AtomicU32::new(0);
static PHASE: AtomicU32 = AtomicU32::new(GOOD);
static READS: AtomicU32 = AtomicU32::new(0);

/// The clock is correct: it gives `GOOD_SECONDS`.
const GOOD: u32 = 0;
/// The clock is 50 seconds before 1970.
const BAD: u32 = 1;
/// The clock is one microsecond before 1970.
const NEAR: u32 = 2;
/// The clock is at the start of 1970.
const EPOCH: u32 = 3;

const GOOD_SECONDS: u64 = 1_000_000;
const DIR: &str = "CU_CLOCK_DIR";
const PHASES: &str = "CU_CLOCK_PHASES";

/// The simulated clock. It counts each read.
fn clock() -> SystemTime {
    READS.fetch_add(1, Ordering::SeqCst);
    let far = Duration::from_secs(50);
    let near = Duration::from_micros(1);
    match PHASE.load(Ordering::SeqCst) {
        BAD => UNIX_EPOCH.checked_sub(far).unwrap(),
        NEAR => UNIX_EPOCH.checked_sub(near).unwrap(),
        EPOCH => UNIX_EPOCH,
        _ => UNIX_EPOCH + Duration::from_secs(GOOD_SECONDS),
    }
}

/// Waits until the heartbeat read the clock 5 more times.
fn wait_for_reads() {
    let goal = READS.load(Ordering::SeqCst) + 5;
    let end = Instant::now() + Duration::from_secs(10);
    while READS.load(Ordering::SeqCst) < goal {
        assert!(Instant::now() < end, "no read of the clock");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Starts a heartbeat only in a child of `beat`.
/// `print_line` writes to the real stderr, so the child shows it.
#[test]
fn clock_child() {
    let Some(dir) = env::var_os(DIR) else {
        return;
    };
    let list = env::var(PHASES).unwrap();
    let mut phases = list.split(',').map(|p| p.parse::<u32>().unwrap());
    PHASE.store(phases.next().unwrap(), Ordering::SeqCst);
    let every = Duration::from_millis(10);
    let beat = Heartbeat::start_with_clock(Path::new(&dir), every, clock);
    wait_for_reads();
    for next in phases {
        PHASE.store(next, Ordering::SeqCst);
        wait_for_reads();
    }
    drop(beat);
}

/// Runs a heartbeat on `dir` in a child process, one phase after the other.
fn beat(dir: &Path, phases: &[u32]) -> Output {
    let list: Vec<String> = phases.iter().map(u32::to_string).collect();
    let me = env::current_exe().unwrap();
    let mut command = Command::new(me);
    command.args(["clock_child", "--exact", "--nocapture"]);
    command.env(DIR, dir).env(PHASES, list.join(","));
    let o = command.output().expect("start the child test");
    let err = String::from_utf8_lossy(&o.stderr);
    let at = dir.display();
    assert!(o.status.success(), "phases {phases:?}, folder {at}: {err}");
    o
}

/// Removes its folder at the end of a test.
struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A new empty folder, with the full path that the computer gives back.
fn folder() -> (Folder, PathBuf) {
    let n = FOLDERS.fetch_add(1, Ordering::SeqCst);
    let pid = std::process::id();
    let dir = env::temp_dir().join(format!("cu-clock-{pid}-{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let full = fs::canonicalize(&dir).unwrap();
    (Folder(full.clone()), full)
}

/// The lines of stderr that start with `start`.
fn lines(o: &Output, start: &str) -> Vec<String> {
    let text = String::from_utf8_lossy(&o.stderr);
    let found = text.lines().filter(|l| l.starts_with(start));
    found.map(str::to_owned).collect()
}

/// The full line for a clock before 1970 and the run folder `dir`.
fn clock_line(dir: &Path) -> String {
    let start = "the clock of the computer is before 1970";
    let middle = "so the heartbeat writes 0 into";
    let alive = dir.join("alive");
    let path = alive.display();
    format!("{start}, {middle} {path}. Set the clock")
}

/// Checks that stderr has the full clock line one time.
fn told_once(o: &Output, dir: &Path) {
    let err = String::from_utf8_lossy(&o.stderr);
    let found = lines(o, "the clock");
    assert_eq!(found, vec![clock_line(dir)], "{err}");
}

/// Checks that stderr has the full write error line one time.
/// The folder `dir` is not there, so the computer gives the error text.
fn told_write_error(o: &Output, dir: &Path) {
    let alive = dir.join("alive");
    let error = fs::write(&alive, "").unwrap_err();
    let path = alive.display();
    let line = format!("cannot write the heartbeat into {path}: {error}");
    let found = lines(o, "cannot write the heartbeat");
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(found, vec![line], "{err}");
}

/// Checks that the child wrote nothing to stderr.
fn told_nothing(o: &Output) {
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.stderr.is_empty(), "{err}");
}

/// The text of the file `alive` in `dir`.
fn alive(dir: &Path) -> String {
    fs::read_to_string(dir.join("alive")).unwrap()
}

#[test]
fn a_clock_before_1970_prints_one_line_and_writes_0() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[BAD]);
    told_once(&o, &dir);
    assert_eq!(alive(&dir), "0");
}

#[test]
fn a_clock_a_moment_before_1970_prints_the_line() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[NEAR]);
    told_once(&o, &dir);
    assert_eq!(alive(&dir), "0");
}

#[test]
fn the_start_of_1970_prints_no_line() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[EPOCH]);
    told_nothing(&o);
    assert_eq!(alive(&dir), "0");
}

#[test]
fn a_correct_clock_prints_no_line() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[GOOD]);
    told_nothing(&o);
    assert_eq!(alive(&dir), GOOD_SECONDS.to_string());
}

#[test]
fn a_clock_that_goes_before_1970_later_prints_the_line() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[GOOD, BAD]);
    told_once(&o, &dir);
    assert_eq!(alive(&dir), "0");
}

#[test]
fn a_clock_that_becomes_correct_gives_the_correct_time() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[BAD, GOOD]);
    told_once(&o, &dir);
    assert_eq!(alive(&dir), GOOD_SECONDS.to_string());
}

#[test]
fn a_second_time_before_1970_prints_no_second_line() {
    let (_keep, dir) = folder();
    let o = beat(&dir, &[BAD, GOOD, BAD]);
    told_once(&o, &dir);
}

#[test]
fn the_clock_line_does_not_stop_the_write_error_line() {
    let (_keep, root) = folder();
    let dir = root.join("gone");
    let o = beat(&dir, &[BAD]);
    told_once(&o, &dir);
    told_write_error(&o, &dir);
    assert!(!dir.exists(), "the heartbeat made the folder");
}

#[test]
fn the_write_error_line_does_not_stop_the_clock_line() {
    let (_keep, root) = folder();
    let dir = root.join("gone");
    let o = beat(&dir, &[GOOD, BAD]);
    told_once(&o, &dir);
    told_write_error(&o, &dir);
}
