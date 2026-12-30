//! Tests of the block `busy` of the sheet: a step waits while the load of the
//! computer is too high. A simulated `sysctl` gives the load from a file, and
//! a simulated `claude` does the work. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::test_position::no_ps;

use anyhow::Result;
use codeumbrella::engine::{
    FIRST_PAUSE, Job, Outcome, READ_LIMIT, Run, Worker, load_pause, read_load,
};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};
use std::{env, fs, thread};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// A limit with a long maximum. No test waits until its end.
const BUSY: &str = "busy: {max_load: 7.5, max_wait_minutes: 10}\n";

/// A limit with a maximum of 3 seconds.
const SHORT: &str = "busy: {max_load: 7.5, max_wait_minutes: 0.05}\n";

/// A sheet with one command step. It works while the file `slow` is there.
const ONE: &str = "start: one
steps:
  one:
    type: command
    run:
      - [sh, -c, 'echo one >> ../started; i=0; while test -e ../slow && [ $i -lt 18000 ]; do sleep .1; i=$((i + 1)); done']
";

/// The start of a sheet with a work copy. The second command puts the file
/// `next` in the position of the load. So only the step `two` sees that load.
const COPY: &str = "start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
      - [sh, -c, 'if test -e ../next; then mv ../next ../bin/load; fi']
    next: two
";

/// The step `two` as a worker that uses the test position.
const WORKER: &str = "  two:
    role: planner
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
";

/// The step `two` as a fan. Only its first part uses the test position.
const FAN: &str = "  two:
    type: fan
    fan: [tests, other]
  tests:
    role: planner
    provider: claude
    model: m
    effort: low
    one_at_a_time: true
  other:
    role: planner
    provider: claude
    model: m
    effort: low
";

/// A sheet with one question for the person.
const PERSON: &str = "start: one
steps:
  one:
    type: person
";

/// A sheet with an inspector. Its step makes the load high and ends bad.
const INSPECTOR: &str = "inspector:
  role: inspector
  provider: claude
  model: m
  effort: low
  max_starts: 1
  max_dollars: 5
  no_start: []
start: one
steps:
  one:
    type: command
    run:
      - [sh, -c, 'mv ../next ../bin/load; exit 1']
";

/// The lines of one part of a fan with many parts.
const PART: &str = "{role: planner, provider: claude, model: m, effort: low, one_at_a_time: true}";

/// The count of the parts of that fan.
const PARTS: usize = 30;

/// The line on the error output at the start of a wait of the step `one`.
const TOLD: &str = "step one waits for the load of the computer: 12.5, \
limit 7.5. It starts in 10 minutes at the latest.";

/// The words of `status` in a wait for the load.
const LOAD_NOTE: &str = "waits for the load of the computer. At the start of \
the wait the load was 12.5, and the limit is 7.5. The step starts in 10 \
minutes at the latest.";

/// A simulated `sysctl`. It writes one line for each read, and gives the file
/// `load` next to it. With the file `hang`, it gives the load after 20 seconds.
/// Each number in the file `bad` is a read with a bad exit code. As on a German
/// computer, each number has a comma if `LC_ALL` is not `C`.
const SYSCTL: &str = r#"#!/bin/sh
here=$(dirname "$0")
[ "$*" = "-n vm.loadavg" ] || exit 1
echo x >> "$here/reads"
if test -e "$here/hang"; then sleep 20 > /dev/null 2>&1; fi
n=$(grep -c x "$here/reads")
if grep -qsx "$n" "$here/bad"; then exit 1; fi
if test "$LC_ALL" = C; then exec cat "$here/load"; fi
exec tr . , < "$here/load"
"#;

/// A simulated `claude`. It adds a line to the file `started`. Then it works
/// while the file `slow` is there.
const CLAUDE: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
echo $$ >> "$top/started"
i=0
while test -e "$top/slow" && [ $i -lt 18000 ]; do sleep .1; i=$((i + 1)); done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

/// A simulated `ps`. It tells that each number is a live `codeumbrella`
/// command. So `status` works in the sandbox of a worker too.
const LIVE_PS: &str = r#"#!/bin/sh
case "$*" in *stat=*) printf 'S ' ;; esac
case "$*" in
*comm=*) echo codeumbrella ;;
*) echo Mon Jan 1 00:00:00 2001 ;;
esac
"#;

/// The words of `run` with no check of the free space.
const RUN: [&str; 4] = ["--min-free-gb", "0", "run", "A.\nTest command: true"];

/// The time of a long wait in a test. The read of the load after 2.55 seconds
/// then ends the wait.
const LONG: Duration = Duration::from_millis(2400);

/// The seconds of a long wait that a time in seconds can show. The times of
/// the event file and of the log can lose the part of a second.
const SHOWN: f64 = 1.5;

/// The maximum count of reads in a wait of 3 seconds. The pauses double, so
/// there are 10 reads. With pauses up to 0.5 seconds, there are 12.
const MOST_READS: usize = 11;

/// A simulated worker that ends immediately.
struct Quick;

impl Worker for Quick {
    fn run(&self, _job: &Job) -> Result<Outcome> {
        let summary = "done".to_owned();
        Ok(Outcome { ok: true, summary })
    }
}

/// A run that also ends when its test has a bad result.
struct Live(Option<Child>);

impl Live {
    /// Waits for the end of the run and gives its output.
    fn end(mut self) -> Output {
        common::finish(self.0.take().expect("no child"))
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            child.kill().ok();
            child.wait().ok();
        }
    }
}

/// The built command in `dir/project`. Its temp folder is `dir/tmp`, so the
/// project is not in the temp folder, and the lock is in `dir/config`.
fn cu(dir: &Path, args: &[&str]) -> Command {
    let old = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir.join("project"));
    command.env("PATH", format!("{}:{old}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("TMPDIR", dir.join("tmp"));
    command
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// The standard output of a command with a good result.
fn done(out: &Output) -> String {
    assert!(out.status.success(), "{}", stderr(out));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    let status = command.args(args).current_dir(dir).status().unwrap();
    assert!(status.success(), "git {args:?}");
}

/// The output of `sysctl` with the load `load` of the last minute.
fn text(load: &str) -> String {
    format!("{{ {load} 3.00 2.00 }}\n")
}

/// Changes the full output of `sysctl` in one step. So no read gets a part.
fn put(dir: &Path, output: &str) {
    let new = dir.join("bin/load.new");
    fs::write(&new, output).unwrap();
    fs::rename(&new, dir.join("bin/load")).unwrap();
}

/// A project with the sheet `sheet` on a computer with the load `load`.
fn project(sheet: &str, load: &str) -> common::TempDir {
    // The name has no word that a test looks for in an output.
    let dir = common::temp_folder("busy-wait");
    for name in ["bin", "tmp", "project"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::simulated_ps(&dir.join("bin"));
    common::put_tool(&dir.join("bin"), "claude", CLAUDE);
    common::put_tool(&dir.join("bin"), "sysctl", SYSCTL);
    put(&dir, &text(load));
    done(&cu(&dir, &["init"]).output().unwrap());
    let project = dir.join("project");
    fs::write(project.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    git(&project, &["init", "--quiet"]);
    git(&project, &["add", "-A"]);
    git(&project, &["commit", "--quiet", "-m", "x"]);
    dir
}

fn start(dir: &Path) -> Live {
    let mut command = cu(dir, &RUN);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    Live(Some(command.spawn().unwrap()))
}

/// The folder of the one run of the project.
fn run_dir(dir: &Path) -> PathBuf {
    let runs = fs::read_dir(dir.join("project/.codeumbrella/runs")).unwrap();
    let mut runs = runs.map(|run| run.unwrap().path());
    let run = runs.next().expect("no run");
    assert!(runs.next().is_none(), "more than one run");
    run
}

/// The text of `status` for the one run. It needs the `ps` of [`LIVE_PS`].
fn status(dir: &Path) -> String {
    let id = run_dir(dir);
    let id = id.file_name().unwrap().to_string_lossy();
    done(&cu(dir, &["status", &id]).output().unwrap())
}

/// Checks that the events of a run have the numbers 1 to n, each one time.
fn check_numbers(run: &Path) {
    let text = fs::read_to_string(run.join("events.jsonl")).unwrap();
    let json = |l: &str| serde_json::from_str::<Value>(l).unwrap();
    let number = |l: &str| json(l)["seq"].as_u64();
    let found: Vec<Option<u64>> = text.lines().map(number).collect();
    let want: Vec<Option<u64>> = (1..).take(found.len()).map(Some).collect();
    assert_eq!(found, want, "{text}");
}

/// The lines of the file `name` of each run, as JSON.
fn lines(dir: &Path, name: &str) -> Vec<Value> {
    let runs = dir.join("project/.codeumbrella/runs");
    let mut found = Vec::new();
    for run in fs::read_dir(runs).into_iter().flatten().flatten() {
        let text = fs::read_to_string(run.path().join(name)).unwrap_or_default();
        let each = text.lines().filter_map(|l| serde_json::from_str(l).ok());
        found.extend(each);
    }
    found
}

/// The first event `name` of the step `step` with the cause `why`.
fn event(dir: &Path, name: &str, step: &str, why: &str) -> Option<Value> {
    let mut all = lines(dir, "events.jsonl").into_iter();
    let is_it = |l: &Value| l["event"] == name && l["step"] == step && l["why"] == why;
    all.find(is_it)
}

/// Waits until `ready` is true.
fn wait(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// Waits until the step `step` waits with the cause `why`. Gives the event.
fn waiting(dir: &Path, step: &str, why: &str) -> Value {
    let what = format!("a wait of {step} for the {why}");
    let mut found = None;
    wait(&what, || {
        found = event(dir, "waits", step, why);
        found.is_some()
    });
    found.unwrap()
}

/// The type and the cause of each wait event of the step `step`.
fn waits(dir: &Path, step: &str) -> Vec<(String, String)> {
    let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
    let mut found = Vec::new();
    for line in lines(dir, "events.jsonl") {
        let name = word(&line["event"]);
        let is_wait = ["waits", "took_position"].contains(&name.as_str());
        if is_wait && line["step"] == step {
            found.push((name, word(&line["why"])));
        }
    }
    found
}

/// The pairs of [`waits`] for waits with these causes, one after the other.
fn pairs(causes: &[&str]) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for why in causes {
        for name in ["waits", "took_position"] {
            found.push((name.to_owned(), (*why).to_owned()));
        }
    }
    found
}

/// Waits until the sign has only these lines: one for each step and cause.
fn sign_has(dir: &Path, want: &[(&str, &str)]) {
    let sign = run_dir(dir).join("waits_for_position");
    wait(&format!("a sign with only {want:?}"), || {
        let text = fs::read_to_string(&sign).unwrap_or_default();
        let has = |(step, why): &(&str, &str)| {
            let is_it = |l: &&str| l.contains(step) && l.contains(why);
            text.lines().filter(is_it).count() == 1
        };
        text.lines().count() == want.len() && want.iter().all(has)
    });
}

/// The number before the first word `seconds` of a line.
fn seconds_in(line: &str) -> u32 {
    let (head, _) = line.split_once(" seconds").expect("no seconds");
    let number = head.split_whitespace().next_back();
    let number = number.and_then(|n| n.parse().ok());
    number.unwrap_or_else(|| panic!("no number: {line}"))
}

/// The count of the lines of the file `name`.
fn count(dir: &Path, name: &str) -> usize {
    let text = fs::read_to_string(dir.join(name)).unwrap_or_default();
    text.lines().count()
}

fn time_of(value: &Value) -> OffsetDateTime {
    let text = value.as_str().expect("no time");
    OffsetDateTime::parse(text, &Rfc3339).expect("a bad time")
}

/// The seconds from the event `from` to the start of the work of the log line
/// of `step`. The start is the time of the line minus its `seconds`.
fn start_after(dir: &Path, step: &str, from: &Value) -> f64 {
    let log = lines(dir, "log.jsonl");
    let line = log.iter().find(|l| l["step"] == step);
    let line = line.unwrap_or_else(|| panic!("no log line of {step}"));
    let seconds = line["seconds"].as_f64().expect("no seconds");
    (time_of(&line["time"]) - time_of(&from["time"])).as_seconds_f64() - seconds
}

/// Keeps the step of the wait `first` in its wait for a long time. Then `end`
/// ends the wait. The times `since` and `seconds` must start after the wait.
/// The file `slow` keeps the step at work while the test reads `since`.
fn check_times(dir: &Path, run: Live, first: &Value, end: impl FnOnce()) {
    let step = first["step"].as_str().expect("no step");
    thread::sleep(LONG);
    assert_eq!(count(dir, "started"), 0, "the step did not wait");
    end();
    wait("the start of the step", || count(dir, "started") == 1);
    let state = fs::read_to_string(run_dir(dir).join("state.json")).unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["at"], step, "{state}");
    let since = time_of(&state["since"]) - time_of(&first["time"]);
    let since = since.as_seconds_f64();
    assert!(since > SHOWN, "`since` is the start of the wait: {since}");
    fs::remove_file(dir.join("slow")).unwrap();
    done(&run.end());
    let after = start_after(dir, step, first);
    assert!(after > SHOWN, "the wait is in `seconds`: {after}");
}

/// The file of the test position of all projects.
fn position(dir: &Path) -> PathBuf {
    dir.join("config/codeumbrella/test.lock")
}

/// Takes the test position, as a different run does.
fn hold(dir: &Path) -> fs::File {
    let path = position(dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = fs::File::create(path).unwrap();
    file.lock().unwrap();
    file
}

/// Looks at the test position for one second. No look can find it in use.
fn stays_free(dir: &Path) {
    let path = position(dir);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    for _ in 0..20 {
        let file = fs::File::create(&path).unwrap();
        assert!(file.try_lock().is_ok(), "the run holds the position");
        drop(file);
        thread::sleep(Duration::from_millis(50));
    }
}

// ---------------------------------------------------------------------
// The limit

#[test]
fn with_no_limit_in_the_sheet_no_step_reads_the_load() {
    let dir = project(ONE, "99.00");
    done(&start(&dir).end());
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(count(&dir, "bin/reads"), 0, "a read of the load");
    assert_eq!(waits(&dir, "one"), pairs(&[]));
}

#[test]
fn a_step_in_no_wait_does_not_read_the_load() {
    let busy = "busy: {max_load: 7.5, max_wait_minutes: 10, no_wait: [one]}\n";
    let dir = project(&format!("{busy}{ONE}"), "99.00");
    done(&start(&dir).end());
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(count(&dir, "bin/reads"), 0, "a read of the load");
    assert_eq!(waits(&dir, "one"), pairs(&[]));
}

/// The step `copy` is in the list, and the step `two` is not.
#[test]
fn a_step_that_is_not_in_no_wait_waits() {
    let busy = "busy: {max_load: 7.5, max_wait_minutes: 10, no_wait: [copy]}\n";
    let dir = project(&format!("{busy}{COPY}{WORKER}"), "12.50");
    let run = start(&dir);
    waiting(&dir, "two", "load");
    assert_eq!(waits(&dir, "copy"), pairs(&[]));
    assert_eq!(count(&dir, "started"), 0, "the worker did not wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "started"), 1);
}

#[test]
fn a_step_waits_above_the_limit_and_starts_at_the_limit() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    let run = start(&dir);
    let first = waiting(&dir, "one", "load");
    assert_eq!(first["load"], json!(12.5), "{first}");
    assert_eq!(first["limit"], json!(7.5), "{first}");
    let left = first["minutes_left"].as_f64().expect("no minutes_left");
    assert!((left - 10.0).abs() < 0.01, "{first}");
    thread::sleep(Duration::from_secs(1));
    assert_eq!(count(&dir, "started"), 0, "the step did not wait");
    let sign = run_dir(&dir).join("waits_for_position");
    assert!(sign.exists(), "no sign of the wait");
    // The load is equal to the limit, so it is not too high.
    put(&dir, &text("7.50"));
    let out = run.end();
    let said = done(&out);
    assert!(said.contains("Done"), "{said}");
    let error = stderr(&out);
    let told = error.lines().filter(|l| *l == TOLD).count();
    assert_eq!(told, 1, "{error}");
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "one"), pairs(&["load"]));
    assert!(!sign.exists(), "the sign stays after the wait");
    let end = event(&dir, "took_position", "one", "load").unwrap();
    assert_ne!(end["at_maximum"], json!(true), "{end}");
}

/// The pause is two times as long each time, up to 5 seconds.
#[test]
fn the_pause_between_two_reads_doubles_to_5_seconds() {
    let left = Duration::from_hours(1);
    let mut pause = FIRST_PAUSE;
    let mut found = Vec::new();
    for _ in 0..11 {
        found.push(pause.as_millis());
        pause = load_pause(pause, left);
    }
    let want = [10, 20, 40, 80, 160, 320, 640, 1280, 2560, 5000, 5000];
    assert_eq!(found, want);
}

#[test]
fn the_pause_is_not_longer_than_the_remaining_time() {
    let long = Duration::from_secs(5);
    for left in [0, 7, 3000, 4999].map(Duration::from_millis) {
        assert_eq!(load_pause(long, left), left);
    }
}

/// With a German locale, `sysctl` gives `12,50` and not `12.50`.
#[test]
fn a_locale_with_a_comma_does_not_change_the_load() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    let mut command = cu(&dir, &RUN);
    command.env("LC_ALL", "de_DE.UTF-8");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let run = Live(Some(command.spawn().unwrap()));
    let first = waiting(&dir, "one", "load");
    assert_eq!(first["load"], json!(12.5), "{first}");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "started"), 1);
}

#[test]
fn status_tells_the_wait_for_the_load() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    let run = start(&dir);
    waiting(&dir, "one", "load");
    let said = status(&dir);
    let note = said.lines().find(|l| l.contains(LOAD_NOTE));
    let note = note.unwrap_or_else(|| panic!("no line of the wait: {said}"));
    assert!(note.starts_with("Note:"), "{said}");
    assert!(!said.contains("test position"), "{said}");
    put(&dir, &text("1.00"));
    done(&run.end());
}

/// The minutes of `status` count from the moment of the command. The maximum
/// is 63 seconds, so the text changes after 3 seconds.
#[test]
fn the_minutes_of_status_become_less_during_the_wait() {
    let busy = "busy: {max_load: 7.5, max_wait_minutes: 1.05}\n";
    let two = "starts in 2 minutes at the latest.";
    let one = "starts in 1 minute at the latest.";
    let dir = project(&format!("{busy}{ONE}"), "12.50");
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    let begin = Instant::now();
    let run = start(&dir);
    waiting(&dir, "one", "load");
    let first = status(&dir);
    // On a very slow computer, the first text can correctly have `1 minute`.
    if begin.elapsed() < Duration::from_secs(2) {
        assert!(first.contains(two), "{first}");
    }
    wait("the text with 1 minute", || status(&dir).contains(one));
    put(&dir, &text("1.00"));
    let out = run.end();
    done(&out);
    let error = stderr(&out);
    assert!(error.contains(two), "{error}");
}

/// An earlier version writes a sign with no line. It is a wait for the
/// position.
#[test]
fn status_tells_the_wait_for_the_position() {
    let dir = project(&format!("{COPY}{WORKER}"), "1.00");
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    let held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "two", "position");
    let sign = run_dir(&dir).join("waits_for_position");
    let first = status(&dir);
    fs::write(&sign, "").unwrap();
    for said in [first, status(&dir)] {
        assert!(said.contains("waits for the test position"), "{said}");
        assert!(!said.contains("load of the computer"), "{said}");
    }
    drop(held);
    done(&run.end());
    assert!(!sign.exists(), "the sign stays after the wait");
}

/// `stop` reads and ends the commands of the run with the `ps` of the system.
#[test]
fn stop_ends_a_run_that_waits_for_the_load() {
    if no_ps() {
        return;
    }
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    let run = start(&dir);
    waiting(&dir, "one", "load");
    let id = run_dir(&dir);
    let id = id.file_name().unwrap().to_string_lossy();
    let said = done(&cu(&dir, &["stop", &id]).output().unwrap());
    assert!(said.contains("Stopped"), "{said}");
    drop(run);
    assert_eq!(count(&dir, "started"), 0, "the step started");
}

/// Only the first number of the load counts.
#[test]
fn a_high_load_of_before_does_not_count() {
    let dir = project(&format!("{BUSY}{ONE}"), "1.00");
    put(&dir, "{ 1.00 99.00 99.00 }\n");
    done(&start(&dir).end());
    assert!(count(&dir, "bin/reads") > 0, "no read of the load");
    assert_eq!(waits(&dir, "one"), pairs(&[]));
}

// ---------------------------------------------------------------------
// The time of the step

#[test]
fn the_wait_is_not_in_the_time_of_a_command_step() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    fs::write(dir.join("slow"), "").unwrap();
    let run = start(&dir);
    let first = waiting(&dir, "one", "load");
    check_times(&dir, run, &first, || put(&dir, &text("1.00")));
}

#[test]
fn the_wait_for_the_load_is_not_in_the_time_of_a_worker_step() {
    let dir = project(&format!("{BUSY}{COPY}{WORKER}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    fs::write(dir.join("slow"), "").unwrap();
    let run = start(&dir);
    let first = waiting(&dir, "two", "load");
    check_times(&dir, run, &first, || put(&dir, &text("1.00")));
}

#[test]
fn the_wait_for_the_position_is_not_in_the_time_of_a_worker_step() {
    let dir = project(&format!("{COPY}{WORKER}"), "1.00");
    fs::write(dir.join("slow"), "").unwrap();
    let held = hold(&dir);
    let run = start(&dir);
    let first = waiting(&dir, "two", "position");
    check_times(&dir, run, &first, || drop(held));
}

#[test]
fn the_wait_is_not_in_the_time_of_a_fan_and_its_parts() {
    let dir = project(&format!("{BUSY}{COPY}{FAN}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    let run = start(&dir);
    waiting(&dir, "tests", "load");
    let last = waiting(&dir, "other", "load");
    thread::sleep(LONG);
    assert_eq!(count(&dir, "started"), 0, "a part did not wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    for step in ["tests", "other", "two"] {
        let after = start_after(&dir, step, &last);
        assert!(after > SHOWN, "{step}: the wait is in `seconds`: {after}");
    }
    check_numbers(&run_dir(&dir));
}

/// Only the part `tests` waits, and the part `other` works. So the time of
/// the fan has this wait, and the time of the part `tests` does not.
#[test]
fn the_wait_of_only_one_part_stays_in_the_time_of_the_fan() {
    let dir = project(&format!("{COPY}{FAN}"), "1.00");
    let held = hold(&dir);
    let run = start(&dir);
    let first = waiting(&dir, "tests", "position");
    wait("the other part", || count(&dir, "started") == 1);
    thread::sleep(LONG);
    drop(held);
    done(&run.end());
    let part = start_after(&dir, "tests", &first);
    assert!(part > SHOWN, "the wait is in `seconds`: {part}");
    let fan = start_after(&dir, "two", &first);
    assert!(fan < SHOWN, "the wait is not in `seconds`: {fan}");
}

// ---------------------------------------------------------------------
// The maximum

#[test]
fn at_the_maximum_the_step_starts_and_one_line_tells_it() {
    let dir = project(&format!("{SHORT}{ONE}"), "12.50");
    let out = start(&dir).end();
    done(&out);
    assert_eq!(count(&dir, "started"), 1);
    let error = stderr(&out);
    // The line at the start of the wait does not have the word `seconds`.
    let at_end = |l: &&str| l.contains("12.5") && l.contains("seconds");
    let told: Vec<&str> = error.lines().filter(at_end).collect();
    assert_eq!(told.len(), 1, "{error}");
    for word in ["step one", "7.5"] {
        assert!(told[0].contains(word), "no {word}: {error}");
    }
    let first = event(&dir, "waits", "one", "load").unwrap();
    let end = event(&dir, "took_position", "one", "load").unwrap();
    assert_eq!(end["at_maximum"], json!(true), "{end}");
    let waited = time_of(&end["time"]) - time_of(&first["time"]);
    let waited = waited.as_seconds_f64();
    assert!(waited >= SHOWN, "the wait was too short: {waited}");
    // The line has the full wait, and the two events can lose one second.
    let line = seconds_in(told[0]);
    assert!(line >= 3, "the wait has 3 seconds or more: {error}");
    assert!(f64::from(line) <= waited + 2.0, "{waited}: {error}");
    let reads = count(&dir, "bin/reads");
    assert!((2..=MOST_READS).contains(&reads), "{reads} reads");
}

/// The load stays high while the step waits for the position. The step used
/// its maximum before that, so it does not wait for the load again.
#[test]
fn the_maximum_counts_one_time_for_each_start_of_a_step() {
    let dir = project(&format!("{SHORT}{COPY}{WORKER}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    let held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "two", "position");
    assert_eq!(count(&dir, "started"), 0, "no wait for the position");
    drop(held);
    let out = run.end();
    done(&out);
    let error = stderr(&out);
    let at_end = |l: &&str| l.contains("step two") && l.contains("seconds");
    assert_eq!(error.lines().filter(at_end).count(), 1, "{error}");
    assert_eq!(waits(&dir, "two"), pairs(&["load", "position"]));
    assert_eq!(count(&dir, "started"), 1);
}

// ---------------------------------------------------------------------
// A load that the supervisor cannot read

#[test]
fn a_load_that_nobody_can_read_stops_no_run() {
    let dir = project(&format!("{BUSY}{ONE}"), "1.00");
    let outputs = ["", "{ }\n", "{ many 1.00 }\n", "{ nan 1.00 }\n"];
    for (n, output) in outputs.iter().enumerate() {
        put(&dir, output);
        let out = start(&dir).end();
        done(&out);
        assert!(stderr(&out).contains("load"), "{output}: {}", stderr(&out));
        assert_eq!(count(&dir, "started"), n + 1, "{output}");
    }
    // With no file, the simulated `sysctl` gives a bad exit code.
    fs::remove_file(dir.join("bin/load")).unwrap();
    let out = start(&dir).end();
    done(&out);
    assert!(stderr(&out).contains("load"), "{}", stderr(&out));
    assert_eq!(count(&dir, "started"), outputs.len() + 1);
    assert_eq!(waits(&dir, "one"), pairs(&[]));
}

/// The simulated `sysctl` gives a good load after 20 seconds. So a read with
/// no limit gives no error, and the test is bad.
#[test]
fn a_read_of_the_load_stops_at_its_limit() {
    assert_eq!(READ_LIMIT, Duration::from_secs(5));
    let dir = common::temp_folder("busy-read");
    let tool = common::put_tool(&dir, "sysctl", SYSCTL);
    fs::write(dir.join("load"), text("12.50")).unwrap();
    let load = read_load(&tool, READ_LIMIT).unwrap();
    assert!((load - 12.5).abs() < 0.001, "{load}");
    fs::write(dir.join("hang"), "").unwrap();
    let limit = Duration::from_millis(200);
    let begin = Instant::now();
    let result = read_load(&tool, limit);
    let elapsed = begin.elapsed();
    assert!(result.is_err(), "{result:?}");
    assert!(elapsed >= limit, "the read stopped too soon: {elapsed:?}");
}

/// The `PATH` of a command that the computer starts can have no `/usr/sbin`.
/// The load of each computer that works is above this limit.
#[test]
fn with_no_sysctl_in_the_path_the_step_reads_the_load() {
    let low = "busy: {max_load: 0.000001, max_wait_minutes: 0.001}\n";
    let dir = project(&format!("{low}{ONE}"), "1.00");
    fs::remove_file(dir.join("bin/sysctl")).unwrap();
    let mut command = cu(&dir, &RUN);
    let path = format!("{}:/usr/bin:/bin", dir.join("bin").display());
    command.env("PATH", path);
    done(&common::output(&mut command));
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "one"), pairs(&["load"]));
}

/// Four of the first six reads are bad, but not three one after the other.
#[test]
fn a_good_read_starts_the_count_of_the_bad_reads_again() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    fs::write(dir.join("bin/bad"), "2\n3\n5\n6\n").unwrap();
    let run = start(&dir);
    let ready = || count(&dir, "bin/reads") >= 7 || count(&dir, "started") > 0;
    wait("seven reads", ready);
    assert_eq!(count(&dir, "started"), 0, "a bad read ended the wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "one"), pairs(&["load"]));
}

/// The load stays high, so only the bad reads end the wait.
#[test]
fn three_bad_reads_one_after_the_other_end_the_wait() {
    let dir = project(&format!("{BUSY}{ONE}"), "12.50");
    fs::write(dir.join("bin/bad"), "2\n3\n4\n").unwrap();
    let out = start(&dir).end();
    done(&out);
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(count(&dir, "bin/reads"), 4, "the reads of the load");
    assert_eq!(waits(&dir, "one"), pairs(&["load"]));
    let end = event(&dir, "took_position", "one", "load").unwrap();
    assert_ne!(end["at_maximum"], json!(true), "{end}");
    // One line tells the start of the wait, and one line tells its end.
    let error = stderr(&out);
    let told = error.lines().filter(|l| l.contains("load")).count();
    assert_eq!(told, 2, "{error}");
    let sign = run_dir(&dir).join("waits_for_position");
    assert!(!sign.exists(), "the sign stays after the wait");
}

// ---------------------------------------------------------------------
// The load and the test position

#[test]
fn a_run_that_waits_for_the_load_does_not_hold_the_position() {
    let dir = project(&format!("{BUSY}{COPY}{WORKER}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    let run = start(&dir);
    waiting(&dir, "two", "load");
    stays_free(&dir);
    assert_eq!(count(&dir, "started"), 0, "the worker did not wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "two"), pairs(&["load"]));
}

/// The command of `skip_if` adds a line to the file `asked`. It is good, so
/// no worker starts.
#[test]
fn a_worker_step_waits_for_the_load_before_skip_if() {
    let skip = "    skip_if: [[sh, -c, 'echo x >> ../asked']]\n";
    let dir = project(&format!("{BUSY}{COPY}{WORKER}{skip}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    let run = start(&dir);
    waiting(&dir, "two", "load");
    thread::sleep(Duration::from_secs(1));
    assert_eq!(count(&dir, "asked"), 0, "`skip_if` did not wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "asked"), 1);
    assert_eq!(count(&dir, "started"), 0, "a worker started");
    assert_eq!(waits(&dir, "two"), pairs(&["load"]));
}

#[test]
fn after_a_wait_for_the_position_the_step_reads_the_load_again() {
    let dir = project(&format!("{BUSY}{COPY}{WORKER}"), "1.00");
    let held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "two", "position");
    put(&dir, &text("12.50"));
    drop(held);
    waiting(&dir, "two", "load");
    stays_free(&dir);
    assert_eq!(count(&dir, "started"), 0, "the worker did not wait");
    put(&dir, &text("1.00"));
    done(&run.end());
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "two"), pairs(&["position", "load"]));
}

/// The second wait for the load has less time than the first one.
#[test]
fn a_second_wait_has_the_remaining_minutes() {
    let dir = project(&format!("{BUSY}{COPY}{WORKER}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    let held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "two", "load");
    put(&dir, &text("1.00"));
    waiting(&dir, "two", "position");
    put(&dir, &text("12.50"));
    drop(held);
    wait("the second wait", || waits(&dir, "two").len() == 5);
    let events = lines(&dir, "events.jsonl");
    let loads = events.iter().filter(|l| l["event"] == "waits");
    let left: Vec<f64> = loads.filter_map(|l| l["minutes_left"].as_f64()).collect();
    assert_eq!(left.len(), 2, "{events:?}");
    assert!(left[1] < left[0], "{left:?}");
    put(&dir, &text("1.00"));
    done(&run.end());
    let causes = ["load", "position", "load"];
    assert_eq!(waits(&dir, "two"), pairs(&causes));
}

/// The lock file does not open after the start of the wait. The step then
/// works with no position, and its wait has an end event.
#[test]
fn an_error_of_the_lock_file_ends_the_wait() {
    let dir = project(&format!("{COPY}{WORKER}"), "1.00");
    let _held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "two", "position");
    let mode = fs::Permissions::from_mode(0o000);
    fs::set_permissions(position(&dir), mode).unwrap();
    let out = run.end();
    done(&out);
    let error = stderr(&out);
    assert!(error.contains("no test position"), "{error}");
    assert_eq!(count(&dir, "started"), 1);
    assert_eq!(waits(&dir, "two"), pairs(&["position"]));
    let sign = run_dir(&dir).join("waits_for_position");
    assert!(!sign.exists(), "the sign stays after the wait");
}

/// The part `other` ends its wait, and the part `tests` then waits for the
/// position. The end of the first wait must not remove the sign.
#[test]
fn the_sign_stays_while_one_part_of_a_fan_waits() {
    let dir = project(&format!("{BUSY}{COPY}{FAN}"), "1.00");
    fs::write(dir.join("next"), text("12.50")).unwrap();
    common::put_tool(&dir.join("bin"), "ps", LIVE_PS);
    let held = hold(&dir);
    let run = start(&dir);
    waiting(&dir, "tests", "load");
    waiting(&dir, "other", "load");
    sign_has(&dir, &[("tests", "load"), ("other", "load")]);
    // Two parts wait for the load, and `status` tells it one time.
    let said = status(&dir);
    assert_eq!(said.matches(LOAD_NOTE).count(), 1, "{said}");
    put(&dir, &text("1.00"));
    waiting(&dir, "tests", "position");
    wait("the other part", || count(&dir, "started") == 1);
    sign_has(&dir, &[("tests", "position")]);
    let sign = run_dir(&dir).join("waits_for_position");
    drop(held);
    done(&run.end());
    assert!(!sign.exists(), "the sign stays after the waits");
    assert_eq!(count(&dir, "started"), 2);
    assert_eq!(waits(&dir, "tests"), pairs(&["load", "position"]));
    assert_eq!(waits(&dir, "other"), pairs(&["load"]));
}

/// All the parts start their wait at the same time. No event gets the number
/// of a different event, and the sign has one line for each part.
#[test]
fn many_parts_write_the_events_and_the_sign_one_at_a_time() {
    let dir = common::temp_folder("busy-parts");
    let roles = dir.join("roles");
    fs::create_dir_all(&roles).unwrap();
    fs::write(roles.join("planner.md"), "rules").unwrap();
    let names = (10..10 + PARTS).map(|n| format!("part{n}"));
    let names: Vec<String> = names.collect();
    let list = names.join(", ");
    let mut sheet = format!("start: all\nsteps:\n  all: {{type: fan, fan: [{list}]}}\n");
    for name in &names {
        writeln!(sheet, "  {name}: {PART}").unwrap();
    }
    let path = dir.join("graph.yaml");
    fs::write(&path, sheet).unwrap();
    let graph = Graph::load(&path, &roles).unwrap();
    let mut run = Run::start(dir.join("run-1"), "a task", &graph).unwrap();
    let folder = run.dir.clone();
    fs::write(folder.join("work/file"), "x").unwrap();
    let held = hold(&dir);
    run.position = Some(position(&dir));
    let sign = folder.join("waits_for_position");
    thread::scope(|scope| {
        let end = scope.spawn(|| run.go(&graph, &roles, &Quick).unwrap());
        wait("the waits", || count(&folder, "events.jsonl") == PARTS);
        let text = fs::read_to_string(&sign).unwrap();
        for name in &names {
            let found = text.lines().filter(|l| l.contains(name.as_str())).count();
            assert_eq!(found, 1, "{name}: {text}");
        }
        drop(held);
        end.join().unwrap();
    });
    assert!(!sign.exists(), "the sign stays after the waits");
    // Each part has two events, and the end of the run has one.
    assert_eq!(count(&folder, "events.jsonl"), 2 * PARTS + 1);
    check_numbers(&folder);
}

// ---------------------------------------------------------------------
// The steps that do not wait

#[test]
fn a_question_for_the_person_does_not_wait_for_the_load() {
    let dir = project(&format!("{BUSY}{PERSON}"), "99.00");
    start(&dir).end();
    let state = fs::read_to_string(run_dir(&dir).join("state.json")).unwrap();
    let state: Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["status"], "Waiting", "{state}");
    assert_eq!(count(&dir, "bin/reads"), 0, "a read of the load");
}

#[test]
fn the_inspector_does_not_wait_for_the_load() {
    let dir = project(&format!("{BUSY}{INSPECTOR}"), "1.00");
    fs::write(dir.join("next"), text("99.00")).unwrap();
    start(&dir).end();
    let decisions = lines(&dir, "inspector.jsonl");
    assert_eq!(decisions.len(), 1, "{decisions:?}");
    let events = lines(&dir, "events.jsonl");
    assert!(!events.iter().any(|l| l["event"] == "waits"), "{events:?}");
    assert_eq!(count(&dir, "bin/reads"), 1, "the reads of the load");
}
