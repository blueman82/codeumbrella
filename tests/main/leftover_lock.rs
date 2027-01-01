//! Tests of a worker that stays after a kill of its command. The worker then
//! has the kernel lock of the file `lock`, or the lock of the run folder. The
//! person must be able to repair, stop and continue that run. A live command
//! keeps its run.
//!
//! They start the built command with a simulated `claude` and a simulated
//! `ps`. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::engine::Lock;
use serde_json::{Value, json};
use std::fs::{File, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::{env, fs};

/// The id of a run folder that a test writes by hand.
const ID: &str = "run-1796000000-0009";

const RUNS: &str = ".codeumbrella/runs";
const REPAIRED: &str = "Repaired: the command of this run was dead.";

/// The error of a command that finds a different command at work.
const BUSY: &str = "another command works on ";

/// The file that keeps a second command out. No worker can open it.
const COMMAND_LOCK: &str = "command.lock";

/// The file `lock` of a dead command, after the repair or `stop`.
const DEAD_LOCK: &str = "lock.dead";

/// What the leftover worker locks, from its folder `work`: the file `lock`,
/// the run folder, or only its own folder.
const FILE: &str = "../lock";
const FOLDER: &str = "..";
const OWN: &str = ".";

/// A sheet with one worker step.
const SHEET: &str = r#"start: copy
steps:
  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: one}
  one: {role: attacker, provider: claude, model: m, effort: low}
"#;

/// The simulated `claude`. With the file `hold.pl`, it becomes the leftover
/// worker. With no such file, it gives a good result.
const CLAUDE: &str = r#"#!/bin/sh
cat > /dev/null
if [ -f "$CU_DATA/hold.pl" ]; then exec /usr/bin/perl "$CU_DATA/hold.pl"; fi
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"good"}}'
"#;

/// The leftover worker. It waits for the kernel lock of `TARGET`, as a worker
/// can do with only the right to read. It gets the lock of the file `lock`
/// when its command dies, and each other lock immediately.
const HOLD: &str = r#"use strict;
use Fcntl qw(:DEFAULT :flock);
my $bin = $ENV{CU_DATA};
sub put {
  my ($name, $text) = @_;
  open(my $file, '>', "$bin/new") or die "new: $!";
  print $file $text;
  close($file) or die "new: $!";
  rename("$bin/new", "$bin/$name") or die "$name: $!";
}
sysopen(my $lock, 'TARGET', O_RDONLY) or die "TARGET: $!";
put('worker.pid', $$);
flock($lock, LOCK_EX) or die "flock: $!";
put('got', '');
sleep 600;
"#;

/// A `ps` that gives the same facts for each live command, and no list of all
/// commands. The condition `T` tells that a command does not start a new one.
const LIVE_PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" != -A ] || exit 0
kill -0 "${last#-p}" 2> /dev/null || exit 1
case "$*" in *stat=*) printf 'T ' ;; esac
case "$*" in *lstart=*) printf 'Mon Jan  1 08:00:00 2024 ' ;; esac
case "$*" in *comm=*) printf 'codeumbrella ' ;; esac
echo
"#;

/// A `ps` that finds no command, also not a live one.
const NO_PS: &str = "#!/bin/sh\nexit 1\n";

/// A `ps` that a sandbox refuses.
const BAD_PS: &str = "#!/bin/sh\necho 'ps: operation not permitted' >&2\nexit 1\n";

/// A `ps` that finds no command. Its first look at the number in the file
/// `record` makes the folder `asked` and waits for the file `go`. So the
/// command that started it stays in the middle of its repair.
const SLOW_PS: &str = r#"#!/bin/sh
for last in "$@"; do :; done
[ "$last" != -A ] || exit 0
if [ "$last" = "-p$(cat "$CU_DATA/record")" ] && mkdir "$CU_DATA/asked" 2> /dev/null; then
  i=0
  while [ -d "$CU_DATA" ] && [ ! -f "$CU_DATA/go" ] && [ "$i" -lt 36000 ]; do sleep 0.05; i=$((i + 1)); done
fi
exit 1
"#;

/// Makes the built command for `dir`, with the simulated tools first.
fn command(dir: &Path, args: &[&str]) -> Command {
    let bin = dir.join("bin");
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(args).current_dir(dir).env("CU_DATA", &bin);
    command.env("PATH", format!("{}:{path}", bin.display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

fn cu(dir: &Path, args: &[&str]) -> Output {
    common::output(&mut command(dir, args))
}

fn all(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// Starts the command, which must be good. Gives its output.
#[track_caller]
fn good(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// Starts the command, which must give an error. Gives its output.
#[track_caller]
fn refused(dir: &Path, args: &[&str]) -> String {
    let out = cu(dir, args);
    assert!(!out.status.success(), "{args:?}: {}", all(&out));
    all(&out)
}

/// A folder with the simulated tools and this `ps`.
fn folder(ps: &str) -> common::TempDir {
    let dir = common::temp_folder("leftover-lock");
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(dir.join(RUNS)).unwrap();
    common::simulated_muninn(&bin);
    common::put_tool(&bin, "ps", ps);
    common::put_tool(&bin, "claude", CLAUDE);
    dir
}

/// Writes the sheet of the project.
fn sheet(dir: &Path, text: &str) {
    fs::write(dir.join(".codeumbrella/graph.yaml"), text).unwrap();
}

/// The id of the run in the folder `run`.
fn id(run: &Path) -> &str {
    let name = run.file_name().expect("a run folder");
    name.to_str().expect("a run id")
}

/// The notebook of a run.
fn state(run: &Path) -> Value {
    let text = fs::read_to_string(run.join("state.json"));
    serde_json::from_str(&text.expect("a notebook")).expect("a notebook")
}

/// Tells if a command has the kernel lock of this file or folder.
fn has_kernel_lock(path: &Path) -> bool {
    let file = File::open(path).expect("open the lock");
    matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock))
}

fn alive(number: &str) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", number]).stderr(Stdio::null());
    kill.status().expect("start kill").success()
}

/// Waits until `ready` is true.
fn waits_for(what: &str, ready: impl FnMut() -> bool) {
    common::wait_for(common::SILENCE, what, || 0, ready);
}

/// The two commands of a test. The end of the guard ends them.
struct Pair {
    command: Child,
    worker: Option<String>,
}

impl Drop for Pair {
    fn drop(&mut self) {
        self.command.kill().ok();
        self.command.wait().ok();
        if let Some(number) = &self.worker {
            let mut kill = Command::new("kill");
            kill.args(["-KILL", number]).stderr(Stdio::null());
            kill.status().ok();
        }
    }
}

/// Starts the command in its own group. Its output goes into the file `out`.
fn start(dir: &Path, args: &[&str]) -> Child {
    let mut out = fs::OpenOptions::new();
    let out = out.append(true).create(true).open(dir.join("bin/out"));
    let mut command = command(dir, args);
    command.stdin(Stdio::null()).stdout(out.unwrap());
    command.stderr(Stdio::null()).process_group(0);
    command.spawn().expect("start codeumbrella")
}

/// Starts the command, whose worker becomes the leftover worker for `target`.
/// Gives the two commands and the number of the worker.
fn with_worker(dir: &Path, args: &[&str], target: &str) -> (Pair, String) {
    let bin = dir.join("bin");
    fs::write(bin.join("hold.pl"), HOLD.replace("TARGET", target)).unwrap();
    let mut pair = Pair {
        command: start(dir, args),
        worker: None,
    };
    waits_for("the worker", || bin.join("worker.pid").exists());
    let number = fs::read_to_string(bin.join("worker.pid")).unwrap();
    pair.worker = Some(number.clone());
    (pair, number)
}

/// Starts a run, kills only its command, and waits until its worker has the
/// kernel lock of `target`. Gives the run folder and the two commands.
fn leftover(dir: &Path, target: &str) -> (PathBuf, Pair) {
    good(dir, &["init"]);
    sheet(dir, SHEET);
    let bin = dir.join("bin");
    let args = ["--min-free-gb", "0", "run", "a task"];
    let (mut pair, number) = with_worker(dir, &args, target);
    let mut runs = fs::read_dir(dir.join(RUNS)).unwrap();
    let run = runs.next().expect("a run").unwrap().path();
    let record = run.join(format!("worker.{number}"));
    waits_for("the record of the worker", || record.exists());
    if target == FILE {
        assert!(!bin.join("got").exists(), "two commands have the lock");
    }

    pair.command.kill().expect("kill the command");
    pair.command.wait().expect("the end of the command");
    waits_for("the lock of the worker", || bin.join("got").exists());
    fs::remove_file(bin.join("hold.pl")).unwrap();
    assert!(alive(&number), "the worker ended with its command");
    let path = run.join("work").join(target);
    assert!(has_kernel_lock(&path), "the worker has no kernel lock");
    (run, pair)
}

/// The command `word` works on a run whose leftover worker has the lock of
/// `target`. The worker ends, and the run then has the status `status`.
fn works(word: &str, target: &str, status: &str) -> String {
    let dir = folder(LIVE_PS);
    let (run, pair) = leftover(&dir, target);
    let said = good(&dir, &[word, id(&run)]);
    assert_eq!(state(&run)["status"], status, "{said}");
    for name in ["lock", COMMAND_LOCK] {
        assert!(!run.join(name).exists(), "{name} stays: {said}");
    }
    let number = pair.worker.as_deref().unwrap();
    waits_for("the end of the worker", || !alive(number));
    said
}

#[test]
fn status_repairs_a_run_whose_leftover_worker_has_the_lock() {
    let said = works("status", FILE, "Stopped");
    assert!(said.contains(REPAIRED), "{said}");
}

#[test]
fn stop_ends_a_run_whose_leftover_worker_has_the_lock() {
    works("stop", FILE, "Stopped");
}

#[test]
fn resume_continues_a_run_whose_leftover_worker_has_the_lock() {
    let said = works("resume", FILE, "Done");
    assert!(said.contains(REPAIRED), "{said}");
}

// ---------------------------------------------------------------------
// The lock of the run folder
// ---------------------------------------------------------------------

#[test]
fn status_repairs_a_run_whose_leftover_worker_has_the_folder() {
    let said = works("status", FOLDER, "Stopped");
    assert!(said.contains(REPAIRED), "{said}");
}

#[test]
fn stop_ends_a_run_whose_leftover_worker_has_the_folder() {
    works("stop", FOLDER, "Stopped");
}

#[test]
fn resume_continues_a_run_whose_leftover_worker_has_the_folder() {
    let said = works("resume", FOLDER, "Done");
    assert!(said.contains(REPAIRED), "{said}");
}

/// The lock of a run folder that this test holds. A child of a different test
/// can have a copy of the open folder, so the end unlocks it.
struct Held(File);

impl Held {
    fn take(run: &Path) -> Self {
        let file = File::open(run).expect("open the run folder");
        file.try_lock().expect("lock the run folder");
        Self(file)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.unlock().ok();
    }
}

/// No record names the command that has the folder, so no command can end it.
/// The lock then stays after the repair, and each next command works.
#[test]
fn each_command_works_while_an_unknown_command_keeps_the_folder() {
    let dir = folder(LIVE_PS);
    let (run, _pair) = leftover(&dir, OWN);
    let _held = Held::take(&run);
    let said = good(&dir, &["status", id(&run)]);
    assert!(said.contains(REPAIRED), "{said}");
    assert_eq!(state(&run)["status"], "Stopped", "{said}");
    let question = "effort: low, next: ask}\n  ask: {type: person}";
    sheet(&dir, &SHEET.replace("effort: low}", question));
    let said = good(&dir, &["resume", id(&run)]);
    assert_eq!(state(&run)["status"], "Waiting", "{said}");
    let said = good(&dir, &["answer", id(&run), "ask", "yes"]);
    assert_eq!(state(&run)["status"], "Done", "{said}");
}

#[test]
fn resume_repairs_and_continues_while_an_unknown_command_keeps_the_folder() {
    let dir = folder(LIVE_PS);
    let (run, _pair) = leftover(&dir, OWN);
    let _held = Held::take(&run);
    let said = good(&dir, &["resume", id(&run)]);
    assert!(said.contains(REPAIRED), "{said}");
    assert_eq!(state(&run)["status"], "Done", "{said}");
}

#[test]
fn stop_and_then_resume_work_while_an_unknown_command_keeps_the_folder() {
    let dir = folder(LIVE_PS);
    let (run, _pair) = leftover(&dir, OWN);
    let _held = Held::take(&run);
    // A run that merged keeps its folders, so `resume` can continue it.
    common::merge_record(&run);
    let said = good(&dir, &["stop", id(&run)]);
    assert_eq!(state(&run)["status"], "Stopped", "{said}");
    let said = good(&dir, &["resume", id(&run)]);
    assert_eq!(state(&run)["status"], "Done", "{said}");
}

// ---------------------------------------------------------------------
// The number in the file `lock`
// ---------------------------------------------------------------------

/// Writes a run with the status Running and this text in `lock`. With `None`,
/// it has no file `lock`.
fn written_run(dir: &Path, text: Option<&str>) -> PathBuf {
    let run = dir.join(RUNS).join(ID);
    fs::create_dir_all(&run).unwrap();
    let notebook = json!({
        "task": "a task", "status": "Running", "at": "one", "note": "",
        "answer": null, "tries": {}, "results": {}, "prints": {}, "last": null,
    });
    fs::write(run.join("state.json"), notebook.to_string()).unwrap();
    if let Some(text) = text {
        fs::write(run.join("lock"), text).unwrap();
    }
    run
}

/// Writes a run as `written_run` does. The test has the kernel lock of the
/// file `lock` until the end of the value.
fn held_run(dir: &Path, text: &str) -> (PathBuf, File) {
    let run = written_run(dir, Some(text));
    let file = File::open(run.join("lock")).unwrap();
    file.try_lock().expect("take the kernel lock");
    (run, file)
}

/// The number of a command that ended. The test waits for its end.
fn dead_number() -> String {
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    gone.id().to_string()
}

/// A `lock` of an earlier version has no start time.
#[test]
fn a_kernel_lock_does_not_count_when_the_command_in_lock_is_dead() {
    let number = dead_number();
    let with_start = format!("{number}\nMon Jan  1 08:00:00 2024\n");
    for text in [&number, &with_start] {
        let dir = folder(LIVE_PS);
        let (run, _file) = held_run(&dir, text);
        assert!(!Lock::is_held(&run), "{text:?}");
        let said = good(&dir, &["status", ID]);
        assert!(said.contains(REPAIRED), "{text:?}: {said}");
        assert_eq!(state(&run)["status"], "Stopped", "{said}");
        assert!(!run.join("lock").exists(), "the lock stays: {said}");
    }
}

/// Ends its command when the test ends.
struct Sleeper(Child);

impl Sleeper {
    fn start() -> Self {
        let sleeper = Command::new("sleep").arg("600").spawn();
        Self(sleeper.unwrap())
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        self.0.kill().ok();
        self.0.wait().ok();
    }
}

/// The command with this number is live, and `ps` does not find it. No second
/// command works on its run.
#[track_caller]
fn keeps_its_run(text: &str) {
    for ps in [NO_PS, BAD_PS] {
        let dir = folder(ps);
        let (run, _file) = held_run(&dir, text);
        let before = state(&run);
        assert!(Lock::is_held(&run), "{ps}");
        let said = good(&dir, &["status", ID]);
        assert!(!said.contains(REPAIRED), "{ps}: {said}");
        let said = refused(&dir, &["stop", ID]);
        assert!(said.contains("with no sandbox"), "{ps}: {said}");
        refused(&dir, &["resume", ID]);
        let lock = fs::read_to_string(run.join("lock")).unwrap();
        assert_eq!(lock, text, "{ps}");
        assert_eq!(state(&run), before, "{ps}");
    }
}

/// This is a wall. An empty answer of `ps` is no proof that the command is
/// dead. This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_the_command_in_lock_is_live() {
    let sleeper = Sleeper::start();
    keeps_its_run(&sleeper.0.id().to_string());
}

/// Tells the test that the computer refuses a signal to the command 1. The
/// main user of the computer gets no such refusal.
#[track_caller]
fn the_computer_refuses_kill() {
    let mut kill = Command::new("kill");
    kill.args(["-0", "1"]).env("LC_ALL", "C");
    let out = common::output(&mut kill);
    let said = all(&out);
    assert!(!out.status.success(), "the main user runs this test");
    assert!(said.contains("not permitted"), "{said}");
}

/// This is a wall. The command 1 is always live, and only the main user of the
/// computer can send it a signal. So `kill -0` gives an error that is no proof
/// of a dead command. A sandbox gives the same error for each live command.
/// This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_the_computer_refuses_kill() {
    the_computer_refuses_kill();
    keeps_its_run("1");
}

/// This is a wall. With no number, nothing tells that the command is dead.
/// This behaviour is there before the change, and it stays.
#[test]
fn a_kernel_lock_counts_when_lock_has_no_number() {
    for text in ["", "no number", "0", "-1"] {
        let dir = folder(LIVE_PS);
        let (run, _file) = held_run(&dir, text);
        let before = state(&run);
        assert!(Lock::is_held(&run), "{text:?}");
        let said = good(&dir, &["status", ID]);
        assert!(!said.contains(REPAIRED), "{text:?}: {said}");
        assert!(run.join("lock").exists(), "{text:?}: {said}");
        assert_eq!(state(&run), before, "{text:?}");
    }
}

/// The run folder has a lock, and nothing tells that its command is dead. No
/// command works on the run. With a file `lock`, an earlier dead command in
/// `lock.dead` is no proof.
#[track_caller]
fn the_folder_lock_counts(text: Option<&str>) {
    let dir = folder(NO_PS);
    let run = written_run(&dir, text);
    if text.is_some() {
        fs::write(run.join(DEAD_LOCK), dead_number()).unwrap();
    }
    let _held = Held::take(&run);
    let before = state(&run);
    let said = good(&dir, &["status", ID]);
    assert!(!said.contains(REPAIRED), "{text:?}: {said}");
    for word in ["stop", "resume"] {
        let said = refused(&dir, &[word, ID]);
        assert!(said.contains(BUSY), "{text:?} {word}: {said}");
    }
    let lock = fs::read_to_string(run.join("lock")).ok();
    assert_eq!(lock.as_deref(), text, "the lock changed");
    assert_eq!(state(&run), before, "{text:?}");
}

/// This is a wall, as the next two tests.
#[test]
fn the_folder_lock_counts_when_the_command_in_lock_is_live() {
    let sleeper = Sleeper::start();
    the_folder_lock_counts(Some(&sleeper.0.id().to_string()));
}

#[test]
fn the_folder_lock_counts_when_the_computer_refuses_kill() {
    the_computer_refuses_kill();
    the_folder_lock_counts(Some("1"));
}

#[test]
fn the_folder_lock_counts_with_no_number_of_a_command() {
    for text in [Some(""), Some("no number"), Some("0"), None] {
        the_folder_lock_counts(text);
    }
}

// ---------------------------------------------------------------------
// Two commands at the same time, after a kill
// ---------------------------------------------------------------------

/// Writes a run of a dead command with the record of a dead worker. `SLOW_PS`
/// waits when a command looks at that record.
fn dead_run(dir: &Path) -> PathBuf {
    let run = written_run(dir, Some(&dead_number()));
    let record = dead_number();
    let path = run.join(format!("worker.{record}"));
    fs::write(path, "Mon Jan  1 08:00:00 2024\n").unwrap();
    fs::write(dir.join("bin/record"), record).unwrap();
    run
}

/// Waits for the end of the command, and tells if it was good.
fn ends(command: &mut Sleeper) -> bool {
    let mut status = None;
    waits_for("the end of the command", || {
        status = command.0.try_wait().expect("read the command");
        status.is_some()
    });
    status.is_some_and(|status| status.success())
}

/// Starts the command `word`, which then waits in the middle of its work.
#[track_caller]
fn in_the_middle(dir: &Path, word: &str) -> Sleeper {
    let mut first = Sleeper(start(dir, &[word, ID]));
    let asked = dir.join("bin/asked");
    waits_for("the work of the first command", || {
        asked.exists() || first.0.try_wait().expect("read the command").is_some()
    });
    assert!(asked.exists(), "{word} did no work on the run");
    first
}

/// The first command works on the run of a dead command. The number in `lock`
/// is dead, but no second command works on the run.
fn only_one_command_works(run_is_held: bool) {
    for word in ["status", "stop"] {
        let dir = folder(SLOW_PS);
        let run = dead_run(&dir);
        let _held = run_is_held.then(|| Held::take(&run));
        let mut first = in_the_middle(&dir, word);
        let before = state(&run);
        let said = good(&dir, &["status", ID]);
        assert!(!said.contains(REPAIRED), "{word}: {said}");
        for second in ["stop", "resume"] {
            let said = refused(&dir, &[second, ID]);
            assert!(said.contains(BUSY), "{word}, {second}: {said}");
        }
        assert_eq!(state(&run), before, "{word}: a second command worked");
        assert!(run.join("lock").exists(), "{word}: the lock went away");
        fs::write(dir.join("bin/go"), "").unwrap();
        assert!(ends(&mut first), "a bad end of {word}");
        assert_eq!(state(&run)["status"], "Stopped", "{word}");
        assert!(!run.join("lock").exists(), "{word}: the lock stays");
    }
}

/// This is a wall. It is there before the change, and it stays.
#[test]
fn only_one_command_works_on_the_run_of_a_dead_command() {
    only_one_command_works(false);
}

#[test]
fn only_one_command_works_while_an_unknown_command_keeps_the_folder() {
    only_one_command_works(true);
}

/// A worker cannot write in the run folder, and nobody can read this file. So
/// no worker can open it and get its lock.
#[test]
fn no_worker_can_open_the_lock_of_a_command_at_work() {
    let dir = folder(SLOW_PS);
    let run = dead_run(&dir);
    let mut first = in_the_middle(&dir, "status");
    let path = run.join(COMMAND_LOCK);
    let error = File::open(&path).expect_err("a worker can open the file");
    assert_eq!(error.kind(), ErrorKind::PermissionDenied, "{error}");
    fs::write(dir.join("bin/go"), "").unwrap();
    assert!(ends(&mut first), "a bad end of status");
    assert!(!path.exists(), "the file stays after its command");
}

/// The file of a killed command stays, and its lock goes away.
#[test]
fn a_kill_in_the_middle_of_a_repair_does_not_stop_the_next_command() {
    let dir = folder(SLOW_PS);
    let run = dead_run(&dir);
    let mut first = in_the_middle(&dir, "status");
    first.0.kill().expect("kill the first command");
    first.0.wait().expect("the end of the first command");
    let path = run.join(COMMAND_LOCK);
    assert!(path.exists(), "the kill removed the file");
    let said = good(&dir, &["status", ID]);
    assert!(said.contains(REPAIRED), "{said}");
    assert_eq!(state(&run)["status"], "Stopped", "{said}");
    assert!(!path.exists(), "the file stays: {said}");
    fs::write(dir.join("bin/go"), "").unwrap();
}

/// This behaviour is there before the change, and it stays.
#[test]
fn status_of_a_run_with_no_repair_writes_no_file() {
    for status in ["Running", "Waiting", "Stopped", "Done"] {
        let dir = folder(NO_PS);
        let run = written_run(&dir, None);
        let path = run.join("state.json");
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("Running", status)).unwrap();
        fs::set_permissions(&run, fs::Permissions::from_mode(0o555)).unwrap();
        let out = cu(&dir, &["status", ID]);
        fs::set_permissions(&run, fs::Permissions::from_mode(0o755)).unwrap();
        let said = all(&out);
        assert!(out.status.success(), "{status}: {said}");
        let line = format!("Status:   {status}");
        assert!(said.contains(&line), "{status}: {said}");
    }
}

// ---------------------------------------------------------------------
// The goal of a task run
// ---------------------------------------------------------------------

/// A goal with one task. The run of the task has one worker step.
const GOAL: &str = r#"conductor: {max_runs: 1, after: fill, next: trial, again: try}
start: copy
goal: list
steps:
  list: {type: command, run: [[shop, list, "{run}"]], next: look_at_tasks}
  look_at_tasks: {type: person, next: fill}
  fill: {type: command, run: [[shop, fill, "{run}"]]}
  trial: {type: command, run: [[shop, trial, "{run}"]], next: work}
  work: {type: runs, next: try}
  try: {type: command, run: [["true"]], next: approve_goal}
  approve_goal: {type: person}

  copy: {type: command, run: [[git, init, --quiet, ".codeumbrella/runs/{run}/work"]], next: one}
  one: {role: attacker, provider: claude, model: m, effort: low}
"#;

/// The command steps of the goal. `$1` is the step and `$2` is the run id.
const SHOP: &str = r#"#!/bin/sh
set -eu
d=.codeumbrella/runs/$2
case $1 in
list)
  mkdir -p "$d/papers/tasks"
  printf 'Make part a\nPurpose: a part.\nFiles: a.txt\n' > "$d/papers/tasks/$2-01-a.txt"
  ;;
fill)
  mkdir -p .codeumbrella/queue
  cp "$d"/papers/tasks/*.txt .codeumbrella/queue/
  ;;
trial)
  git clone -q "$CU_DATA/origin.git" "$d/clean"
  git -C "$d/clean" push -q origin "HEAD:refs/heads/codeumbrella/$2"
  ;;
esac
"#;

/// Runs `git` in `dir` with no settings of the computer.
fn git(dir: &Path, args: &[&str]) {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command.args(["-c", "user.name=t", "-c", "user.email=t@t"]);
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    let out = common::output(command.args(args));
    assert!(out.status.success(), "git {args:?}: {}", all(&out));
}

/// A project with the sheet `GOAL` and a bare `origin`.
fn goal_project() -> common::TempDir {
    let dir = folder(LIVE_PS);
    let bin = dir.join("bin");
    common::put_tool(&bin, "shop", SHOP);
    good(&dir, &["init"]);
    sheet(&dir, GOAL);
    let branch = "--initial-branch=master";
    git(&bin, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(&dir, &["init", "--quiet", branch]);
    let first = ["commit", "--quiet", "--allow-empty", "-m", "first"];
    git(&dir, &first);
    git(&dir, &["remote", "add", "origin", "bin/origin.git"]);
    git(&dir, &["push", "--quiet", "origin", "master"]);
    dir
}

/// Starts a goal whose task has a worker with the lock of `target`. Gives the
/// goal command with that worker, the goal run and the task run.
fn goal_at_work(dir: &Path, target: &str) -> (Pair, PathBuf, PathBuf) {
    let free = ["--min-free-gb", "0"];
    let args = [&free[..], &["goal", "Make the part."]].concat();
    let said = good(dir, &args);
    let goal = said.lines().find_map(|l| l.strip_prefix("Run:"));
    let goal = goal.unwrap_or_else(|| panic!("no run: {said}")).trim();
    let yes = ["answer", goal, "look_at_tasks", "yes"];
    let args = [&free[..], &yes].concat();
    let (pair, number) = with_worker(dir, &args, target);
    let bin = dir.join("bin");
    waits_for("the lock of the worker", || bin.join("got").exists());
    fs::remove_file(bin.join("hold.pl")).unwrap();
    let runs = fs::read_dir(dir.join(RUNS)).unwrap();
    let mut runs = runs.map(|entry| entry.unwrap().path());
    let task = runs.find(|run| id(run) != goal).expect("a task run");
    let record = task.join(format!("worker.{number}"));
    waits_for("the record of the worker", || record.exists());
    (pair, dir.join(RUNS).join(goal), task)
}

fn goal_ends(pair: &mut Pair) {
    waits_for("the end of the goal command", || {
        let status = pair.command.try_wait();
        status.expect("read the goal command").is_some()
    });
}

/// The goal command looks for a `stop` of the person after a kill of a task
/// command. The leftover worker must not keep it there.
#[test]
fn a_goal_goes_on_when_the_leftover_worker_of_a_task_has_the_folder() {
    let dir = goal_project();
    let (mut pair, _, task) = goal_at_work(&dir, FOLDER);
    let lock = fs::read_to_string(task.join("lock")).expect("a lock");
    let mut kill = Command::new("kill");
    kill.args(["-KILL", lock.lines().next().expect("a number")]);
    assert!(kill.status().expect("start kill").success(), "{lock}");
    goal_ends(&mut pair);
    assert_eq!(state(&task)["status"], "Done", "{}", state(&task));
    let number = pair.worker.as_deref().unwrap();
    assert!(!alive(number), "the leftover worker stays");
}

/// This is a wall. It is there before the change, and it stays. `stop` ends
/// the task command first and writes its record last. This `stop` stays between
/// the two. With no wait, the goal command finds no record and sees a kill.
#[test]
fn a_goal_waits_for_a_slow_stop_of_its_task() {
    let dir = goal_project();
    let (mut pair, goal, task) = goal_at_work(&dir, OWN);
    let bin = dir.join("bin");
    let number = pair.worker.clone().expect("a worker");
    fs::write(bin.join("record"), &number).unwrap();
    let live = LIVE_PS.trim_start_matches("#!/bin/sh");
    let slow = SLOW_PS.replace("\nexit 1\n", live);
    common::put_tool(&bin, "ps", &slow);
    let mut stop = Sleeper(start(&dir, &["stop", id(&task)]));
    waits_for("the work of stop", || bin.join("asked").exists());
    let seen = || state(&goal)["goal_started"].is_null();
    waits_for("the goal command after the end of its task", seen);

    // A goal command that does not wait prints its line in this time.
    for _ in 0..5 {
        good(&dir, &["status", id(&task)]);
    }
    let said = fs::read_to_string(bin.join("out")).unwrap();
    assert!(!said.contains("End:"), "the goal did not wait: {said}");

    fs::write(bin.join("go"), "").unwrap();
    assert!(ends(&mut stop), "a bad end of stop");
    goal_ends(&mut pair);
    let said = fs::read_to_string(bin.join("out")).unwrap();
    assert!(said.contains("End:"), "no end of the task: {said}");
    assert!(!said.contains("  killed"), "a stop is no kill: {said}");
    for run in [&goal, &task] {
        assert_eq!(state(run)["status"], "Stopped", "{said}");
    }
    assert!(!alive(&number), "the worker stays");
}
