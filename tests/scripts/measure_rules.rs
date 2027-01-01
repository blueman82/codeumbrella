//! Tests of `scripts/measure-rules` and of its tasks. `codeumbrella`,
//! `sandbox-exec` and `muninn` are simulated, and git is real. No worker,
//! no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread;
use std::time::Instant;

/// The simulated `codeumbrella`. The folder `data` gives it the result of
/// each run, and it writes there what it sees.
const FACTORY: &str = r#"#!/bin/sh
d=$(dirname "$0")/../data
# Makes a folder that the script cannot remove, if the file `lock` tells it.
lock() {
  [ "$(cat "$d/lock" 2> /dev/null)" = "$1" ] || return 0
  mkdir ../kept
  touch ../kept/file
  chmod 555 ../kept
}
echo "$1 $(pwd -P)" >> "$d/calls"
echo "$1 $XDG_CONFIG_HOME" >> "$d/config"
case $1 in
  init)
    i=$(grep -c '^init ' "$d/calls")
    lock "init $i"
    [ "$(cat "$d/bad-init" 2> /dev/null)" != "$i" ] || exit 1
    mkdir -p .codeumbrella/roles || exit 1
    echo '*' > .codeumbrella/.gitignore
    echo start > .codeumbrella/graph.yaml
    exit ;;
  stop)
    echo "$2" > "$d/stopped"
    exit ;;
esac
if [ -f "$d/error" ]; then cat "$d/error" >&2; exit 1; fi
n=$(grep -c '^run ' "$d/calls")
id=run-$n
s=$d/seen.$n
mkdir "$s"
ls -A > "$s/names"
cp -R .codeumbrella/graph.yaml .codeumbrella/roles "$s"
printf '%s' "$2" > "$s/task"
muninn search words > "$s/muninn" 2>&1
command -v muninn > "$s/tool"
git remote get-url origin > "$s/url"
git ls-remote --symref origin HEAD > "$s/head"
date -u +%Y-%m-%dT%H:%M:%SZ > "$s/time"
if [ -f "$d/edit" ]; then
  while read -r file; do echo '# late' >> "$file"; done < "$d/edit"
fi
[ ! -f "$d/slow" ] || sleep 1
r=.codeumbrella/runs/$id
mkdir -p "$r"
b=codeumbrella/$id
git clone --quiet . "$r/work" || exit 1
git -C "$r/work" checkout --quiet -b "$b" || exit 1
cp "$d/work.$n" "$r/work/result.txt"
git -C "$r/work" add -A
# A worker commits with no name of its own.
git -C "$r/work" -c user.useConfigOnly=true commit --quiet -m work || exit 1
# The same git calls as in the step `no_locked_files`.
git init --quiet "$r/clean"
git -C "$r/clean" config include.path ../../../../../.git/config
git -C "$r/clean" fetch --quiet origin || exit 1
git -C "$r/clean" remote set-head origin --auto > "$s/set-head" || exit 1
git -C "$r/clean" fetch --quiet ../work "+refs/heads/$b:refs/heads/$b"
if [ -f "$d/after.$n" ]; then
  cp "$d/after.$n" "$r/work/result.txt"
  git -C "$r/work" commit --quiet -a -m after || exit 1
fi
cp "$d/state.$n" "$r/state.json"
lock "run $n"
# The hidden check then cannot make its temp folder.
if [ "$(cat "$d/block" 2> /dev/null)" = "$n" ]; then mkdir ../temp; fi
if [ "$(cat "$d/signal" 2> /dev/null)" = "$n" ]; then
  # As with Ctrl-C, the signal goes to the full group of the script.
  kill "-$(cat "$d/signal-name")" "-$PPID"
  echo yes > "$d/alive"
  i=0
  while [ ! -f "$d/stopped" ] && [ "$i" -lt 100 ]; do
    sleep .1
    i=$((i + 1))
  done
fi
exit 0
"#;

/// The simulated `sandbox-exec`. It writes its words, then it starts the
/// command with no sandbox. The rules of the test start get their own file.
const BOX: &str = r#"#!/bin/sh
d=$(dirname "$0")/../data
if [ -f "$d/no-box" ]; then echo 'not permitted' >&2; exit 71; fi
while [ $# -gt 0 ]; do
  case $1 in
    -D) echo "$2" >> "$d/box"; shift 2 ;;
    -p) rules=$2; shift 2 ;;
    *) break ;;
  esac
done
case $* in */usr/bin/true) file=rules.start ;; *) file=rules ;; esac
printf '%s\n' "$rules" > "$d/$file"
echo "run $*" >> "$d/box"
exec "$@"
"#;

/// A file with the name `sandbox-exec` that the script must not start. It
/// writes a file into the home folder.
const TRAP: &str = "#!/bin/sh\necho started >> \"$HOME/trap\"\n";

/// The simulated `muninn` of the person, with a hit.
const MUNINN: &str = "#!/bin/sh\necho 'the answer of an earlier run'\n";

/// The hidden check of each task of a test.
const CHECK: &str = "#!/bin/sh\ngrep -q 'work done' result.txt\n";

/// The line of the sheet that lets code of a worker run on macOS.
const TOKENS: &str = "macos_checks_let_worker_code_read_tokens: true\n";

/// The start of the line about a scratch folder that stays by an error.
const STAYS: &str = "Cannot remove the scratch folder: ";

/// Starts the script with a fault at the write of one result line. Its first
/// word has the fault and the number of the line. With `part`, the disk takes
/// 20 bytes of the line. With `full`, the write gives an error.
const DRIVER: &str = r#"import errno, os, runpy, sys

fault, number = sys.argv[1].split()
lines = []
write = os.write


def bad_write(file, data):
    if bytes(data[:2]) != b'{"':
        return write(file, data)
    lines.append(data)
    if len(lines) != int(number):
        return write(file, data)
    if fault == "part":
        return write(file, data[:20])
    raise OSError(errno.ENOSPC, "No space left on device")


os.write = bad_write
sys.argv = sys.argv[2:]
runpy.run_path(sys.argv[0], run_name="__main__")
"#;

/// The project of the person, with the tasks and the simulated commands.
struct Place {
    top: common::TempDir,
}

impl Drop for Place {
    /// Opens the folder that the simulated `codeumbrella` locked. Then the
    /// guard of the test folder can remove it.
    fn drop(&mut self) {
        if self.top.join("data/lock").exists() {
            let mut chmod = Command::new("chmod");
            chmod.args(["-R", "u+w"]).arg(self.scratch());
            chmod.status().ok();
        }
    }
}

impl Place {
    /// Makes the project with the default sheet, the line [`TOKENS`] and one
    /// folder for each name of `tasks`.
    fn new(tasks: &[&str]) -> Self {
        let top = common::temp_folder("measure");
        for name in ["bin", "mac", "data", "home", "temp", "scripts"] {
            fs::create_dir(top.join(name)).unwrap();
        }
        let own = top.join("project/.codeumbrella");
        fs::create_dir_all(&own).unwrap();
        let sheet = fs::read_to_string(root().join("graph.example.yaml"));
        let sheet = format!("{TOKENS}{}", sheet.unwrap());
        fs::write(own.join("graph.yaml"), sheet).unwrap();
        copy_folder(&root().join("roles"), &own.join("roles"));
        let mac = common::put_tool(&top.join("mac"), "sandbox-exec", BOX);
        put_script(&top.join("scripts/measure-rules"), &mac);
        for name in tasks {
            let task = top.join("scripts/measure-tasks").join(name);
            fs::create_dir_all(task.join("project")).unwrap();
            fs::write(task.join("project/start.txt"), "start\n").unwrap();
            fs::write(task.join("task.txt"), task_text(name)).unwrap();
            fs::write(task.join("check"), CHECK).unwrap();
        }
        let bin = top.join("bin");
        common::put_tool(&bin, "codeumbrella", FACTORY);
        // On a Mac, `sandbox-exec` is also on the `PATH`.
        common::put_tool(&bin, "sandbox-exec", BOX);
        common::put_tool(&bin, "muninn", MUNINN);
        // Git of the person starts a new project with a different branch.
        let git = "[init]\n\tdefaultBranch = main\n";
        fs::write(top.join("data/gitconfig"), git).unwrap();
        Self { top }
    }

    /// The folder of all scratch folders, in the home folder.
    fn scratch(&self) -> PathBuf {
        self.top.join("home/.cache/codeumbrella/measure")
    }

    /// Writes a file for the simulated commands.
    fn data(&self, name: &str, text: &str) {
        fs::write(self.top.join("data").join(name), text).unwrap();
    }

    /// Reads a file of the simulated commands. A missing file is empty.
    fn seen(&self, name: &str) -> String {
        let path = self.top.join("data").join(name);
        fs::read_to_string(path).unwrap_or_default()
    }

    /// Sets the end of the run with the number `n`. It has `n` workers with
    /// no cost.
    fn run_gives(&self, n: u32, status: &str, work: &str, dollars: f64) {
        let total = json!({
            "workers": 7, "seconds": 90.5, "dollars": dollars,
            "tokens_in": 1, "tokens_out": 1, "no_cost": n
        });
        let note = format!("The note of {status}.");
        let state = json!({"status": status, "note": note, "total": total});
        self.data(&format!("state.{n}"), &state.to_string());
        self.data(&format!("work.{n}"), work);
    }

    /// Sets a good end of the run with the number `n`.
    fn good_run(&self, n: u32) {
        self.run_gives(n, "Done", "work done\n", 1.0);
    }

    /// The command that starts the script in the project.
    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.top.join("scripts/measure-rules"));
        command.args(args);
        self.set_place(&mut command);
        command
    }

    /// Sets the folder and the environment of a command of a test.
    fn set_place(&self, command: &mut Command) {
        command.current_dir(self.top.join("project"));
        let path = std::env::var("PATH").unwrap();
        let path = format!("{}:{path}", self.top.join("bin").display());
        command.env("PATH", path);
        command.env("HOME", self.top.join("home"));
        command.env("TMPDIR", self.top.join("temp"));
        command.env("XDG_CONFIG_HOME", self.top.join("home/.config"));
        command.env("XDG_DATA_HOME", self.top.join("home/share"));
        let git = self.top.join("data/gitconfig");
        command.env("GIT_CONFIG_GLOBAL", git);
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        // The time of this zone is not the time in UTC.
        command.env("TZ", "Asia/Tokyo");
    }

    fn start(&self, args: &[&str]) -> Output {
        common::output(&mut self.command(args))
    }

    /// Starts the script with the name `base`. The write of the result line
    /// with this number gets the fault `part` or `full` of [`DRIVER`].
    fn start_with_bad_write(&self, fault: &str, number: u32) -> Output {
        let driver = self.top.join("data/driver.py");
        fs::write(&driver, DRIVER).unwrap();
        let script = self.top.join("scripts/measure-rules");
        let mut command = Command::new("/usr/bin/python3");
        command.arg(driver).arg(format!("{fault} {number}"));
        command.arg(script).arg("base");
        self.set_place(&mut command);
        common::output(&mut command)
    }

    /// Starts the script. It must have a good end. Gives its output.
    fn good(&self, args: &[&str]) -> String {
        let out = self.start(args);
        assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    /// Starts the script. It must stop with `code` and with `words` in its
    /// error, and it must start no run.
    fn refuses(&self, args: &[&str], code: i32, words: &str) {
        self.error_of(&mut self.command(args), code, words);
    }

    /// Does the work of `refuses` with a changed command. Gives the error.
    fn error_of(&self, command: &mut Command, code: i32, words: &str) -> String {
        let before = self.runs();
        let out = common::output(command);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(code), "{words}: {text}");
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(error.contains(words), "no {words} in: {error}");
        assert!(!error.contains("Traceback"), "{words}: {error}");
        assert_eq!(self.runs(), before, "{words}: a run started");
        error
    }

    /// The scratch project of each run, in the sequence of the runs.
    fn runs(&self) -> Vec<PathBuf> {
        let calls = self.seen("calls");
        let runs = calls.lines().filter_map(|l| l.strip_prefix("run "));
        runs.map(PathBuf::from).collect()
    }

    /// The file with the result `name`.
    fn file(&self, name: &str) -> PathBuf {
        let folder = self.top.join("project/.codeumbrella/measures");
        folder.join(format!("{name}.jsonl"))
    }

    /// The lines of the result `name`.
    fn lines(&self, name: &str) -> Vec<Value> {
        let text = fs::read_to_string(self.file(name)).unwrap();
        assert!(text.ends_with('\n'), "a part of a line: {text}");
        let lines = text.lines().map(serde_json::from_str);
        lines.collect::<Result<_, _>>().unwrap()
    }

    /// Writes the result `name` by hand.
    fn earlier(&self, name: &str, lines: &[String]) {
        self.write_result(name, &(lines.join("\n") + "\n"));
    }

    /// Writes the bytes of the result `name` by hand.
    fn write_result(&self, name: &str, text: &str) {
        let file = self.file(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn sheet(&self) -> PathBuf {
        self.top.join("project/.codeumbrella/graph.yaml")
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Copies the script to `to`. The copy starts the file `sandbox` and not the
/// sandbox of macOS, because no sandbox can start in a sandbox.
fn put_script(to: &Path, sandbox: &Path) {
    fs::copy(root().join("scripts/measure-rules"), to).unwrap();
    let text = fs::read_to_string(to).unwrap();
    let own = sandbox.display().to_string();
    let text = text.replace("/usr/bin/sandbox-exec", &own);
    fs::write(to, text).unwrap();
}

fn task_text(name: &str) -> String {
    format!("Do {name}; keep `x` and $(y).\nTest command: true\n")
}

fn copy_folder(from: &Path, to: &Path) {
    let done = Command::new("cp").arg("-R").args([from, to]).status();
    assert!(done.unwrap().success(), "cp {}", from.display());
}

fn shown(out: &Output) -> String {
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    format!("{stdout}{stderr}")
}

/// The time of the computer in UTC, as a result file has it.
fn utc_now() -> String {
    let mut date = Command::new("date");
    let out = common::output(date.args(["-u", "+%Y-%m-%dT%H:%M:%SZ"]));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// One line of a result. `who` has the task, its sum and its result.
fn row(who: [&str; 3], dollars: f64, no_cost: u32, seconds: f64) -> String {
    let [task, sum, result] = who;
    let line = json!({
        "task": task, "sum": sum, "result": result, "status": "Done",
        "cause": "", "dollars": dollars, "no_cost": no_cost,
        "worker_seconds": 5.0, "seconds": seconds, "workers": 3,
        "started": "2026-01-02T03:04:05Z"
    });
    line.to_string()
}

/// The output line about a last line of the result `name` that is not
/// complete.
fn notice(name: &str, line: u32) -> String {
    let path = format!(".codeumbrella/measures/{name}.jsonl");
    format!("{path}: line {line} is not complete, so it does not count.")
}

// ---------------------------------------------------------------------
// The result, the cost and the time
// ---------------------------------------------------------------------

#[test]
fn each_task_gets_a_line_with_its_result_its_cost_and_its_time() {
    let place = Place::new(&["c-third", "a-first", "b-second"]);
    place.run_gives(1, "Done", "work done\n", 1.25);
    place.run_gives(2, "Done", "nothing\n", 2.5);
    place.run_gives(3, "Stopped", "work done\n", 2.0);
    place.data("slow", "");
    let begin = Instant::now();
    let text = place.good(&["opus-build"]);
    let limit = begin.elapsed().as_secs_f64();
    let wanted = [
        ("a-first", "good", "Done", 1.25, 1),
        ("b-second", "bad", "Done", 2.5, 2),
        ("c-third", "stopped", "Stopped", 2.0, 3),
    ];
    let lines = place.lines("opus-build");
    assert_eq!(lines.len(), wanted.len(), "{lines:?}");
    let mut sum = 0.0;
    for (line, (task, result, status, dollars, no_cost)) in lines.iter().zip(wanted) {
        assert_eq!(line["task"], json!(task), "{line}");
        assert_eq!(line["result"], json!(result), "{line}");
        assert_eq!(line["status"], json!(status), "{line}");
        assert_eq!(line["dollars"], json!(dollars), "{line}");
        assert_eq!(line["no_cost"], json!(no_cost), "{line}");
        assert_eq!(line["worker_seconds"], json!(90.5), "{line}");
        assert_eq!(line["workers"], json!(7), "{line}");
        let seconds = line["seconds"].as_f64().unwrap();
        assert!(seconds >= 1.0, "not the time of the run: {line}");
        sum += seconds;
    }
    assert!(sum <= limit, "{sum} seconds in a command of {limit}");
    assert_eq!(lines[2]["cause"], json!("The note of Stopped."));
    let begin = "Task b-second, 2 of 3";
    assert!(text.lines().any(|l| l == begin), "{text}");
    let total = "Total: 1 of 3 good, 5.75 dollars, ";
    assert!(text.lines().any(|l| l.starts_with(total)), "{text}");
    let cost = "Cost of opus-build not complete, workers with no cost: 6";
    assert!(text.lines().any(|l| l == cost), "{text}");
}

#[test]
fn each_line_has_the_start_time_of_its_task_in_utc() {
    let place = Place::new(&["a-first", "b-second"]);
    place.good_run(1);
    place.good_run(2);
    // Each simulated run has a time of one second.
    place.data("slow", "");
    let begin = utc_now();
    place.good(&["base"]);
    let lines = place.lines("base");
    let times = lines.iter().map(|l| l["started"].as_str().unwrap());
    let times: Vec<_> = times.collect();
    assert!(begin.as_str() <= times[0], "{begin}: {times:?}");
    assert!(times[0] < times[1], "one time for two tasks: {times:?}");
    for (n, time) in (1..).zip(&times) {
        let shape = time.replace(|c: char| c.is_ascii_digit(), "0");
        assert_eq!(shape, "0000-00-00T00:00:00Z", "{time}");
        let seen = place.seen(&format!("seen.{n}/time"));
        assert!(*time <= seen.trim(), "{time} is after {seen}");
    }
}

#[test]
fn a_task_that_is_not_good_keeps_its_scratch_project() {
    let place = Place::new(&["a-first", "b-second", "c-third"]);
    place.good_run(1);
    place.run_gives(2, "Done", "nothing\n", 1.0);
    place.run_gives(3, "Waiting", "work done\n", 1.0);
    let text = place.good(&["base"]);
    let runs = place.runs();
    assert_eq!(runs.len(), 3, "{runs:?}");
    assert!(!runs[0].exists(), "a good project stays");
    for (n, path) in (2..).zip(&runs[1..]) {
        assert!(path.is_dir(), "{} is gone", path.display());
        let shown = path.display().to_string();
        assert!(text.contains(&shown), "no {shown} in: {text}");
        let origin = place.seen(&format!("seen.{n}/url"));
        assert!(Path::new(origin.trim()).is_dir(), "{origin} is gone");
    }
    // The full scratch folder of the good task is gone.
    let kept = fs::read_dir(place.scratch()).unwrap().count();
    assert_eq!(kept, 2, "the scratch folders that stay");
    assert!(text.contains("The note of Waiting."), "{text}");
    assert_eq!(place.lines("base")[2]["result"], json!("stopped"));
}

// ---------------------------------------------------------------------
// The scratch project
// ---------------------------------------------------------------------

#[test]
fn the_scratch_project_has_only_the_start_files_and_a_local_origin() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.good(&["base"]);
    let names = place.seen("seen.1/names");
    let mut names: Vec<_> = names.lines().collect();
    names.sort_unstable();
    assert_eq!(names, [".codeumbrella", ".git", "start.txt"]);
    let task = place.seen("seen.1/task");
    assert_eq!(task.trim_end(), task_text("a-first").trim_end());
    // With the git settings of this test, a new project starts with `main`.
    let head = place.seen("seen.1/head");
    let master = "ref: refs/heads/master\tHEAD";
    assert!(head.lines().any(|l| l == master), "no master: {head}");
}

/// A Codex worker can write in the temp folder. So no part of the scratch
/// folder is there, and the list of projects of the person stays the same.
#[test]
fn no_part_of_the_scratch_folder_is_in_the_temp_folder() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.good(&["base"]);
    let scratch = place.scratch();
    let runs = place.runs();
    assert!(runs[0].starts_with(&scratch), "{runs:?}");
    for name in ["seen.1/url", "seen.1/tool"] {
        let path = place.seen(name);
        assert!(Path::new(path.trim()).starts_with(&scratch), "{path}");
    }
    let config = place.seen("config");
    assert!(config.lines().count() >= 2, "no `init` or `run`: {config}");
    for line in config.lines() {
        let (_, path) = line.split_once(' ').unwrap();
        assert!(Path::new(path).starts_with(&scratch), "{config}");
    }
}

#[test]
fn a_scratch_folder_that_a_worker_can_write_starts_no_run() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let top = place.top.display().to_string();
    let link = place.top.join("link");
    symlink(place.top.path(), &link).unwrap();
    let link = link.display().to_string();
    let home = place.top.join("home").display().to_string();
    let bad = [
        ("TMPDIR", top.as_str()),
        ("TMPDIR", link.as_str()),
        ("TMPDIR", home.as_str()),
        ("HOME", ""),
        ("HOME", "home"),
    ];
    for (name, value) in bad {
        let mut command = place.command(&["base"]);
        let out = common::output(command.env(name, value));
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{name}={value}: {text}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains(name), "{name}={value}: {error}");
        assert!(!error.contains("Traceback"), "{name}={value}: {error}");
        assert_eq!(place.seen("calls"), "", "{name}={value}: a run");
        assert!(!place.file("base").exists(), "{name}={value}: a result");
    }
}

#[test]
fn a_run_gets_no_answer_of_an_earlier_run() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.good(&["base"]);
    let page = place.seen("seen.1/muninn");
    let page: Value = serde_json::from_str(&page).expect(&page);
    for list in ["hits", "tool_output_hits", "knowledge"] {
        assert_eq!(page[list], json!([]), "{list}: {page}");
    }
    assert_eq!(page["has_more"], json!(false), "{page}");
}

/// A worker can make a folder with no write right.
#[test]
fn a_scratch_folder_that_stays_does_not_make_the_result_bad() {
    let place = Place::new(&["a-first", "b-second"]);
    place.good_run(1);
    place.good_run(2);
    place.data("lock", "run 1");
    let text = place.good(&["base"]);
    let runs = place.runs();
    assert_eq!(runs.len(), 2, "{text}");
    let top = runs[0].parent().unwrap();
    assert!(top.is_dir(), "the test locked no folder: {text}");
    let found = text.lines().filter(|l| l.starts_with(STAYS));
    let found: Vec<_> = found.collect();
    let wanted = format!("{STAYS}{}", top.display());
    assert_eq!(found, [wanted], "{text}");
    for line in place.lines("base") {
        assert_eq!(line["result"], json!("good"), "{line}");
    }
    let total = "Total: 2 of 2 good, 2.00 dollars, ";
    assert!(text.lines().any(|l| l.starts_with(total)), "{text}");
}

#[test]
fn a_scratch_folder_that_stays_after_an_error_has_its_path_in_the_output() {
    let place = Place::new(&["a-first"]);
    place.data("bad-init", "1");
    place.data("lock", "init 1");
    let out = place.start(&["base"]);
    let text = shown(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    let calls = place.seen("calls");
    let project = calls.trim_end().strip_prefix("init ").unwrap();
    let top = Path::new(project).parent().unwrap();
    assert!(top.is_dir(), "the test locked no folder: {text}");
    let wanted = format!("{STAYS}{}", top.display());
    assert!(text.lines().any(|l| l == wanted), "{text}");
    // The first error stays the error of the command.
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("`codeumbrella init` failed"), "{error}");
}

// ---------------------------------------------------------------------
// The rules and the models under test
// ---------------------------------------------------------------------

#[test]
fn the_run_has_the_rules_of_the_project_and_ends_before_github() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let roles = place.top.join("project/.codeumbrella/roles");
    fs::write(roles.join("builder.md"), "own rule\n").unwrap();
    let before = fs::read_to_string(place.sheet()).unwrap();
    let model = "global_override: {enabled: false, provider: claude, model: sonnet,";
    assert!(before.contains(model), "the default sheet changed");
    let own = model.replace("false", "true");
    let own = own.replace("sonnet", "own-model");
    let mut before = before.replace(model, &own);
    // A comment after the name of a step keeps the line a step line.
    for step in ["look_at_tests", "no_locked_files"] {
        let line = format!("\n  {step}:\n");
        assert!(before.contains(&line), "{step}: the default sheet changed");
        before = before.replace(&line, &format!("\n  {step}:  # note\n"));
    }
    fs::write(place.sheet(), &before).unwrap();
    place.good(&["base"]);
    assert_eq!(fs::read_to_string(place.sheet()).unwrap(), before);
    assert_eq!(place.seen("seen.1/roles/builder.md"), "own rule\n");

    let seen = place.top.join("data/seen.1");
    let found = Graph::load(&seen.join("graph.yaml"), &seen.join("roles"));
    let found = found.expect("the sheet of the scratch project is not good");
    let path = found.path(&found.start);
    assert!(path.contains(&"check"), "no check of the work: {path:?}");
    assert_eq!(path.last(), Some(&"no_locked_files"), "{path:?}");
    // All other parts of the sheet are the same.
    let mut wanted = Graph::load(&place.sheet(), &roles).unwrap();
    let tests = wanted.steps.get_mut("look_at_tests").unwrap();
    tests.skip_if = vec![vec!["true".to_owned()]];
    let end = wanted.steps.get_mut("no_locked_files").unwrap();
    end.next = None;
    assert_eq!(format!("{found:?}"), format!("{wanted:?}"));
}

#[test]
fn a_change_of_the_rules_during_the_command_does_not_count() {
    let place = Place::new(&["a-first", "b-second"]);
    place.good_run(1);
    place.good_run(2);
    let own = place.top.join("project/.codeumbrella");
    let files = ["graph.yaml", "roles/builder.md"];
    let paths = files.map(|f| format!("{}\n", own.join(f).display()));
    place.data("edit", &paths.concat());
    place.good(&["base"]);
    for file in files {
        let now = fs::read_to_string(own.join(file)).unwrap();
        assert!(now.contains("# late"), "{file}: the test changed nothing");
        let first = place.seen(&format!("seen.1/{file}"));
        let second = place.seen(&format!("seen.2/{file}"));
        assert!(!first.is_empty(), "{file}: no file in the first run");
        assert!(first == second, "{file}: two texts in one result");
    }
}

/// Code of a worker can read tokens in the macOS sandbox. So the sheet must
/// have the line for it, as for a check before a merge.
#[test]
fn a_sheet_with_no_line_about_tokens_starts_no_run() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let sheet = fs::read_to_string(place.sheet()).unwrap();
    let name = TOKENS.split(':').next().unwrap();
    let bad = [
        String::new(),
        format!("{name}: false\n"),
        format!("# {TOKENS}"),
        format!("  {TOKENS}"),
    ];
    for line in bad {
        let text = sheet.replacen(TOKENS, &line, 1);
        fs::write(place.sheet(), text).unwrap();
        place.refuses(&["base"], 1, name);
        assert!(!place.file("base").exists(), "{line}: a result");
    }
    let line = format!("{name}: true  # own words\n");
    let text = sheet.replacen(TOKENS, &line, 1);
    fs::write(place.sheet(), text).unwrap();
    place.good(&["base"]);
}

#[test]
fn a_sheet_with_an_unknown_layout_starts_no_run() {
    for step in ["look_at_tests", "no_locked_files"] {
        let place = Place::new(&["a-first"]);
        let text = fs::read_to_string(place.sheet()).unwrap();
        let line = format!("\n  {step}:\n");
        assert!(text.contains(&line), "{step}: the default sheet changed");
        let text = text.replace(&line, "\n  other_name:\n");
        fs::write(place.sheet(), text).unwrap();
        place.refuses(&["base"], 1, step);
        assert!(!place.file("base").exists(), "{step}: a result");
    }
}

// ---------------------------------------------------------------------
// The hidden check
// ---------------------------------------------------------------------

#[test]
fn the_hidden_check_runs_in_the_sandbox_and_only_after_a_run_that_is_done() {
    let place = Place::new(&["a-first", "b-second"]);
    place.good_run(1);
    place.run_gives(2, "Stopped", "work done\n", 1.0);
    place.good(&["base"]);
    let calls = place.seen("box");
    let is_check = |l: &&str| l.starts_with("run ") && l.ends_with("/check");
    let checks: Vec<_> = calls.lines().filter(is_check).collect();
    assert_eq!(checks.len(), 1, "{calls}");
    assert!(checks[0].contains("a-first/check"), "{calls}");
    assert!(checks[0].starts_with("run /usr/bin/env -i "), "{calls}");
    let scratch = place.scratch().display().to_string();
    for name in ["COPY", "TEMP"] {
        let start = format!("{name}={scratch}/");
        assert!(calls.lines().any(|l| l.starts_with(&start)), "{calls}");
    }
}

/// The last step of the run examines the commit in `clean`. A worker can
/// write in `work`, so a subsequent commit there does not count.
#[test]
fn the_hidden_check_gets_the_commit_of_the_clean_folder() {
    let place = Place::new(&["a-first", "b-second"]);
    place.good_run(1);
    place.data("after.1", "nothing\n");
    place.run_gives(2, "Done", "nothing\n", 1.0);
    place.data("after.2", "work done\n");
    place.good(&["base"]);
    let lines = place.lines("base");
    assert_eq!(lines[0]["result"], json!("good"), "{lines:?}");
    assert_eq!(lines[1]["result"], json!("bad"), "{lines:?}");
}

/// The parts of the sandbox rules, each with one space between its words.
fn rule_parts(rules: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0, 0);
    for (at, sign) in rules.char_indices() {
        match sign {
            '(' => {
                if depth == 0 {
                    start = at;
                }
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let words = rules[start..=at].split_whitespace();
                    parts.push(words.collect::<Vec<_>>().join(" "));
                }
            }
            _ => {}
        }
    }
    parts
}

/// The parts of `set_rules` in the default sheet. The two network parts and
/// the part with the secret paths are not there.
fn sheet_parts() -> Vec<String> {
    let sheet = fs::read_to_string(root().join("graph.example.yaml"));
    let sheet = sheet.unwrap();
    let (_, rules) = sheet.split_once("rules='(version 1)").unwrap();
    let (rules, _) = rules.split_once("'\"(deny file-read*").unwrap();
    let mut parts = rule_parts(rules);
    parts.retain(|p| !p.starts_with("(allow network"));
    parts.insert(0, "(version 1)".to_owned());
    parts
}

/// One more part can open the keychain or a different service of macOS.
#[test]
fn the_sandbox_has_only_the_rules_of_a_local_check() {
    let place = Place::new(&["a-first"]);
    let wanted = sheet_parts();
    let services = wanted.iter().filter(|p| p.contains("mach-lookup"));
    assert_eq!(services.count(), 1, "{wanted:?}");
    // A value that is not a full path gives no secret path.
    for (n, name, data) in [(1, "base", "/x/share"), (2, "two", "share")] {
        place.good_run(n);
        let mut command = place.command(&[name]);
        let out = common::output(command.env("XDG_DATA_HOME", data));
        assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
        let rules = place.seen("rules");
        assert!(!rules.contains(';'), "a comment: {rules}");
        let mut parts = rule_parts(&rules);
        let secrets = parts.pop().unwrap();
        assert_eq!(parts, wanted, "{rules}");
        let full = secrets.matches("(subpath \"/").count();
        assert_eq!(full, secrets.matches("(subpath").count(), "{secrets}");
        assert_eq!(place.seen("rules.start"), rules, "the test start");
    }
}

/// Code of a worker must get no token from the environment of the command.
#[test]
fn the_hidden_check_gets_only_a_short_environment() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let file = place.top.join("data/env").display().to_string();
    let check = place.top.join("scripts/measure-tasks/a-first/check");
    fs::write(check, format!("#!/bin/sh\nenv > '{file}'\n")).unwrap();
    let mut command = place.command(&["base"]);
    for name in ["GITHUB_TOKEN", "GH_TOKEN", "OTHER", "LC_OTHER"] {
        command.env(name, "a-secret");
    }
    command.env("LANG", "C").env("LC_ALL", "C");
    let out = common::output(&mut command);
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let found = place.seen("env");
    let pairs = found.lines().filter_map(|l| l.split_once('='));
    let mut pairs: BTreeMap<_, _> = pairs.collect();
    // The shell adds these names itself.
    for name in ["PWD", "OLDPWD", "SHLVL", "_"] {
        pairs.remove(name);
    }
    let temp = pairs.get("TMPDIR").copied().unwrap_or_default();
    assert!(Path::new(temp).starts_with(place.scratch()), "{found}");
    let names: Vec<_> = pairs.into_keys().collect();
    assert_eq!(names, ["HOME", "LANG", "LC_ALL", "PATH", "TMPDIR"]);
}

#[test]
fn the_hidden_check_writes_only_in_its_two_folders_and_reads_no_secret() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    // One secret path is a link, so the path behind it is a secret too.
    let home = place.top.join("home");
    fs::create_dir(home.join("keys")).unwrap();
    symlink("keys", home.join(".ssh")).unwrap();
    place.good(&["base"]);
    let rules = place.seen("rules");
    let parts = rule_parts(&rules);
    assert!(parts.iter().any(|p| p == "(deny default)"), "{rules}");
    assert!(!rules.contains("(allow network"), "{rules}");
    let can_write = |p: &&String| {
        let all = ["file-write", "file*", "(allow default"];
        p.starts_with("(allow") && all.iter().any(|w| p.contains(w))
    };
    let mut writes: Vec<_> = parts.iter().filter(can_write).collect();
    writes.sort_unstable();
    let wanted = [
        "(allow file-write* file-ioctl (literal \"/dev/null\") \
         (literal \"/dev/zero\") (literal \"/dev/dtracehelper\") \
         (subpath \"/dev/fd\"))",
        "(allow file-write* file-link (subpath (param \"COPY\")) \
         (subpath (param \"TEMP\")))",
    ];
    assert_eq!(writes, wanted, "{rules}");
    // The last part that agrees counts.
    let last = parts.last().unwrap();
    let start = "(deny file-read* file-map-executable file-clone file-link ";
    assert!(last.starts_with(start), "{last}");
    let home = home.display().to_string();
    let secrets = [
        ".ssh",
        "keys",
        ".config/gh",
        "Library/Keychains",
        "Library/Application Support/Claude",
        "share/codeumbrella",
    ];
    for secret in secrets {
        let path = format!("(subpath \"{home}/{secret}\")");
        assert!(last.contains(&path), "no {path} in: {last}");
    }
}

#[test]
fn with_no_good_list_of_secret_paths_no_run_starts() {
    let name = "checker.claude.json";
    let bad = [
        "",
        "{}",
        r#"{"sandbox": {"filesystem": {}}}"#,
        r#"{"sandbox": {"filesystem": {"denyRead": []}}}"#,
        r#"{"sandbox": {"filesystem": {"denyRead": [7]}}}"#,
        r#"{"sandbox": {"filesystem": {"denyRead": [".ssh"]}}}"#,
        r#"{"sandbox": {"filesystem": {"denyRead": ["~/a*"]}}}"#,
        r#"{"sandbox": {"filesystem": {"denyRead": ["~/a\"b"]}}}"#,
    ];
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let file = place.top.join("project/.codeumbrella/roles").join(name);
    for text in bad {
        fs::write(&file, text).unwrap();
        place.refuses(&["base"], 1, name);
        assert!(!place.file("base").exists(), "{text}: a result");
    }
    fs::remove_file(&file).unwrap();
    place.refuses(&["base"], 1, name);
    assert!(!place.file("base").exists(), "no file: a result");
}

#[test]
fn with_no_sandbox_no_run_starts() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.data("no-box", "");
    place.refuses(&["base"], 1, "sandbox-exec");
    assert!(!place.file("base").exists(), "a result with no run");
}

/// The `PATH` has a `sandbox-exec`, but the script uses only the full path.
#[test]
fn with_no_sandbox_file_at_its_full_path_no_run_starts() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let mac = place.top.join("mac/sandbox-exec");
    fs::remove_file(&mac).unwrap();
    place.refuses(&["base"], 1, &mac.display().to_string());
    assert!(!place.file("base").exists(), "a result with no run");
}

/// This `PATH` starts with a dot, which is the folder where a command works.
/// The hidden check works in the clean copy, with a file of the worker. That
/// file must not run in the position of the sandbox.
#[test]
fn no_file_from_the_path_runs_as_the_sandbox() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let project = place.top.join("scripts/measure-tasks/a-first/project");
    let own = project.join("sandbox-exec");
    fs::write(&own, TRAP).unwrap();
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(&own, mode).unwrap();
    let bin = place.top.join("bin");
    common::put_tool(&bin, "sandbox-exec", TRAP);
    let mut command = place.command(&["base"]);
    let path = std::env::var("PATH").unwrap();
    command.env("PATH", format!(".:{}:{path}", bin.display()));
    let out = common::output(&mut command);
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let trap = place.top.join("home/trap");
    assert!(!trap.exists(), "a file from the PATH ran");
    assert_eq!(place.lines("base")[0]["result"], json!("good"));
    // The test start and the hidden check use the full path.
    let calls = place.seen("box");
    let starts = calls.lines().filter(|l| l.starts_with("run "));
    assert_eq!(starts.count(), 2, "{calls}");
}

// ---------------------------------------------------------------------
// The name, a second start and a stop
// ---------------------------------------------------------------------

#[test]
fn a_bad_name_starts_no_run() {
    let place = Place::new(&["a-first"]);
    let text = "a".repeat(65);
    let long = text.as_str();
    let names = ["", "..", "a/b", "/tmp/x", "-x", "a b", "$(x)", "é", long];
    for name in names {
        place.refuses(&[name], 2, "Usage:");
    }
    place.refuses(&[], 2, "Usage:");
    place.refuses(&["one", "two"], 2, "Usage:");
    place.refuses(&["--compare", "one"], 2, "Usage:");
    place.refuses(&["--compare", "../one", "two"], 2, "Usage:");
    let folder = place.top.join("project/.codeumbrella/measures");
    assert!(!folder.exists(), "a folder for a bad name");
    // The longest good name.
    place.good_run(1);
    place.good(&[&long[1..]]);
    assert_eq!(place.lines(&long[1..]).len(), 1);
}

#[test]
fn a_used_name_keeps_its_result() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.good(&["base"]);
    let before = fs::read(place.file("base")).unwrap();
    place.refuses(&["base"], 1, "base");
    assert_eq!(fs::read(place.file("base")).unwrap(), before);
}

#[test]
fn two_starts_with_one_name_make_one_result() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.data("slow", "");
    let mut codes = thread::scope(|scope| {
        let start = || place.start(&["same"]).status.code();
        let (one, two) = (scope.spawn(start), scope.spawn(start));
        [one.join().unwrap(), two.join().unwrap()]
    });
    codes.sort_unstable();
    assert_eq!(codes, [Some(0), Some(1)]);
    assert_eq!(place.runs().len(), 1, "{:?}", place.runs());
    assert_eq!(place.lines("same").len(), 1);
}

#[test]
fn a_stop_signal_ends_the_run_and_keeps_the_complete_lines() {
    for signal in ["INT", "TERM", "HUP"] {
        let place = Place::new(&["a-first", "b-second", "c-third"]);
        for n in 1..=3 {
            place.good_run(n);
        }
        place.data("signal", "2");
        place.data("signal-name", signal);
        let out = place.start(&["base"]);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{signal}: {text}");
        assert_eq!(place.seen("stopped"), "run-2\n", "{signal}: {text}");
        // With no session of its own, the run gets the signal too and ends.
        let alive = || !place.seen("alive").is_empty();
        let what = "a run that the signal does not end";
        common::wait_for(common::SILENCE, what, || 0, alive);
        let runs = place.runs();
        assert_eq!(runs.len(), 2, "{signal}: a run after it: {runs:?}");
        let path = runs[1].display().to_string();
        let calls = place.seen("calls");
        let stop = format!("stop {path}");
        assert!(calls.lines().any(|l| l == stop), "{signal}: {calls}");
        let lines = place.lines("base");
        assert_eq!(lines.len(), 1, "{signal}: {lines:?}");
        assert_eq!(lines[0]["task"], json!("a-first"));
        // The scratch folder stays, and the person sees its path.
        assert!(runs[1].is_dir(), "{signal}: {path} is gone");
        let origin = place.seen("seen.2/url");
        assert!(Path::new(origin.trim()).is_dir(), "{signal}: {origin}");
        assert!(text.contains(&path), "{signal}: no {path} in: {text}");
    }
}

// ---------------------------------------------------------------------
// Faults
// ---------------------------------------------------------------------

#[test]
fn a_run_with_no_notebook_stops_the_command_and_gives_its_error() {
    let place = Place::new(&["a-first", "b-second"]);
    place.data("error", "step build: add `model:`\n");
    let out = place.start(&["base"]);
    assert_eq!(out.status.code(), Some(1), "{}", shown(&out));
    let text = shown(&out);
    assert!(text.contains("step build: add `model:`"), "{text}");
    assert_eq!(place.runs().len(), 1, "a second run: {text}");
    // The name is free for a new start.
    assert!(!place.file("base").exists(), "an empty result stays");
}

#[test]
fn a_folder_with_no_sheet_starts_no_run() {
    let place = Place::new(&["a-first"]);
    fs::remove_file(place.sheet()).unwrap();
    place.refuses(&["base"], 1, "graph.yaml");
    // This error comes first, also with a home folder in the temp folder.
    let mut command = place.command(&["base"]);
    let out = common::output(command.env("TMPDIR", place.top.path()));
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(error.contains("graph.yaml"), "{error}");
}

#[test]
fn a_folder_with_no_roles_starts_no_run() {
    let place = Place::new(&["a-first"]);
    let roles = place.top.join("project/.codeumbrella/roles");
    fs::remove_dir_all(roles).unwrap();
    let mut command = place.command(&["base"]);
    let error = place.error_of(&mut command, 1, ".codeumbrella/roles");
    // The error names the folder, not one missing file in it.
    assert!(!error.contains("checker.claude.json"), "{error}");
    assert!(!place.file("base").exists(), "a result with no run");
}

#[test]
fn with_a_command_that_is_not_on_the_path_no_run_starts() {
    for name in ["codeumbrella", "git"] {
        let place = Place::new(&["a-first"]);
        place.good_run(1);
        // This `PATH` has only the folder of this test.
        let bin = place.top.join("bin");
        for tool in ["git", "python3"] {
            let text = format!("#!/bin/sh\nexec /usr/bin/{tool} \"$@\"\n");
            common::put_tool(&bin, tool, &text);
        }
        fs::remove_file(bin.join(name)).unwrap();
        let mut command = place.command(&["base"]);
        command.env("PATH", &bin);
        let error = place.error_of(&mut command, 1, name);
        assert!(error.contains("PATH"), "{name}: {error}");
        assert!(!place.file("base").exists(), "{name}: a result");
    }
}

#[test]
fn a_task_with_a_missing_file_starts_no_run() {
    for name in ["task.txt", "check", "project"] {
        let place = Place::new(&["a-first", "b-second"]);
        let task = place.top.join("scripts/measure-tasks/b-second");
        fs::rename(task.join(name), place.top.join("gone")).unwrap();
        place.refuses(&["base"], 1, &format!("b-second/{name}"));
        assert!(!place.file("base").exists(), "{name}: a result");
    }
}

#[test]
fn a_result_folder_with_no_write_starts_no_run() {
    let place = Place::new(&["a-first"]);
    let folder = place.top.join("project/.codeumbrella/measures");
    fs::write(folder, "a file\n").unwrap();
    place.refuses(&["base"], 1, "measures");
}

/// Checks the output of a start that an error ended after the run in the
/// scratch project `run`. An output line must start with each text of
/// `wanted`.
fn shows_the_work(out: &Output, run: &Path, wanted: &[&str]) {
    let text = shown(out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(!text.contains("Traceback"), "{text}");
    assert!(run.is_dir(), "{} is gone", run.display());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let path = format!("Scratch project: {}", run.display());
    assert!(stdout.lines().any(|l| l == path), "no {path} in: {text}");
    for &start in wanted {
        let found = stdout.lines().any(|l| l.starts_with(start));
        assert!(found, "no {start} in: {text}");
    }
}

/// A full disk takes a part of the line, or it gives an error.
#[test]
fn a_write_error_shows_the_paid_work_and_keeps_the_complete_lines() {
    for fault in ["part", "full"] {
        let place = Place::new(&["a-first", "b-second", "c-third"]);
        for n in 1..=5 {
            place.good_run(n);
        }
        place.earlier("old", &[row(["one", "1", "good"], 1.0, 0, 60.0)]);
        let out = place.start_with_bad_write(fault, 2);
        let runs = place.runs();
        assert_eq!(runs.len(), 2, "{fault}: {runs:?}");
        let wanted = [
            "Result of base",
            "a-first: good, 1.00 dollars, ",
            "b-second: good, 1.00 dollars, ",
            "Total: 2 of 2 good, 2.00 dollars, ",
            "Compared with old, equal tasks: 0",
        ];
        shows_the_work(&out, &runs[1], &wanted);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains("base.jsonl"), "{fault}: {error}");
        let kept = fs::read_to_string(place.file("base")).unwrap();
        let first = kept.lines().next().unwrap();
        let first: Value = serde_json::from_str(first).unwrap();
        assert_eq!(first["task"], json!("a-first"), "{fault}: {kept}");
        // The next start uses the complete line.
        let text = place.good(&["later"]);
        let part = notice("base", 2);
        let found = text.lines().any(|l| l == part);
        assert_eq!(found, fault == "part", "{fault}: {text}");
        let equal = "Compared with base, equal tasks: 1";
        assert!(text.lines().any(|l| l == equal), "{fault}: {text}");
    }
}

#[test]
fn a_write_error_at_the_first_line_shows_the_result_and_frees_the_name() {
    for fault in ["part", "full"] {
        let place = Place::new(&["a-first"]);
        place.run_gives(1, "Done", "nothing\n", 1.0);
        place.good_run(2);
        let out = place.start_with_bad_write(fault, 1);
        let wanted = [
            "Cause: The hidden check is bad.",
            "Result of base",
            "a-first: bad, 1.00 dollars, ",
            "Total: 0 of 1 good, 1.00 dollars, ",
        ];
        shows_the_work(&out, &place.runs()[0], &wanted);
        assert!(!place.file("base").exists(), "{fault}: a result");
        place.good(&["base"]);
    }
}

/// The command cannot make a folder of the hidden check, so the second task
/// has no result.
#[test]
fn an_error_after_a_run_shows_the_paid_work() {
    let place = Place::new(&["a-first", "b-second", "c-third"]);
    place.good_run(1);
    place.good_run(2);
    place.data("block", "2");
    let out = place.start(&["base"]);
    let runs = place.runs();
    assert_eq!(runs.len(), 2, "{runs:?}");
    let wanted = ["Result of base", "Total: 1 of 1 good, 1.00 dollars, "];
    shows_the_work(&out, &runs[1], &wanted);
    assert_eq!(place.lines("base").len(), 1);
}

#[test]
fn an_error_before_a_run_shows_only_the_result_of_the_complete_tasks() {
    for (number, complete) in [("1", false), ("2", true)] {
        let place = Place::new(&["a-first", "b-second"]);
        place.good_run(1);
        place.data("bad-init", number);
        let out = place.start(&["base"]);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{number}: {text}");
        let total = "Total: 1 of 1 good, 1.00 dollars, ";
        let found = text.lines().any(|l| l.starts_with(total));
        assert_eq!(found, complete, "{number}: {text}");
        let result = text.contains("Result of base");
        assert_eq!(result, complete, "{number}: {text}");
        assert!(!text.contains("Scratch project:"), "{number}: {text}");
        let kept = fs::read_dir(place.scratch()).unwrap().count();
        assert_eq!(kept, 0, "{number}: the scratch folders that stay");
    }
}

// ---------------------------------------------------------------------
// The difference between two results
// ---------------------------------------------------------------------

#[test]
fn the_difference_uses_only_the_equal_tasks() {
    let place = Place::new(&[]);
    let base = [
        row(["one", "1", "good"], 1.5, 1, 600.0),
        row(["two", "2", "bad"], 2.5, 0, 600.0),
        row(["three", "3", "good"], 9.0, 5, 60.0),
        row(["four", "4", "good"], 8.0, 5, 60.0),
    ];
    let new = [
        row(["one", "1", "good"], 3.25, 0, 750.0),
        row(["two", "2", "good"], 1.25, 2, 240.0),
        row(["three", "changed", "stopped"], 0.5, 0, 30.0),
    ];
    place.earlier("base", &base);
    place.earlier("new", &new);
    let wanted = "Result of new
one: good, 3.25 dollars, 12.5 minutes
two: good, 1.25 dollars, 4.0 minutes
three: stopped, 0.50 dollars, 0.5 minutes
Total: 2 of 3 good, 5.00 dollars, 17.0 minutes
Cost of new not complete, workers with no cost: 2
Compared with base, equal tasks: 2
Good: 1 before, 2 now, change +1
Dollars: 4.00 before, 4.50 now, change +0.50
Minutes: 20.0 before, 16.5 now, change -3.5
Cost of base not complete, workers with no cost: 1
";
    assert_eq!(place.good(&["--compare", "base", "new"]), wanted);
    assert_eq!(place.seen("calls"), "", "the command started a run");
}

#[test]
fn two_results_with_no_equal_task_give_no_change() {
    let place = Place::new(&[]);
    place.earlier("base", &[row(["one", "1", "good"], 1.0, 0, 60.0)]);
    place.earlier("new", &[row(["two", "2", "good"], 2.0, 0, 120.0)]);
    let wanted = "Result of new
two: good, 2.00 dollars, 2.0 minutes
Total: 1 of 1 good, 2.00 dollars, 2.0 minutes
Compared with base, equal tasks: 0
";
    assert_eq!(place.good(&["--compare", "base", "new"]), wanted);
}

/// Only the two result files are necessary, not a project or a tool.
#[test]
fn two_results_are_compared_with_no_sheet_and_no_tool() {
    let place = Place::new(&[]);
    let own = place.top.join("project/.codeumbrella");
    fs::remove_dir_all(own).unwrap();
    place.earlier("base", &[row(["one", "1", "bad"], 4.0, 0, 1200.0)]);
    place.earlier("new", &[row(["one", "1", "good"], 4.5, 0, 990.0)]);
    // This `PATH` has only Python, and the scratch folder is not good.
    let tools = place.top.join("tools");
    fs::create_dir(&tools).unwrap();
    let python = "#!/bin/sh\nexec /usr/bin/python3 \"$@\"\n";
    common::put_tool(&tools, "python3", python);
    let mut command = place.command(&["--compare", "base", "new"]);
    command.env("PATH", &tools);
    command.env("TMPDIR", place.top.path());
    let out = common::output(&mut command);
    assert_eq!(out.status.code(), Some(0), "{}", shown(&out));
    let wanted = "Result of new
one: good, 4.50 dollars, 16.5 minutes
Total: 1 of 1 good, 4.50 dollars, 16.5 minutes
Compared with base, equal tasks: 1
Good: 0 before, 1 now, change +1
Dollars: 4.00 before, 4.50 now, change +0.50
Minutes: 20.0 before, 16.5 now, change -3.5
";
    assert_eq!(String::from_utf8(out.stdout).unwrap(), wanted);
}

#[test]
fn each_key_of_a_result_line_must_have_a_value() {
    let place = Place::new(&[]);
    let line = row(["one", "1", "good"], 1.0, 0, 60.0);
    place.earlier("new", std::slice::from_ref(&line));
    let line: Value = serde_json::from_str(&line).unwrap();
    let keys: Vec<_> = line.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 11, "{keys:?}");
    for key in keys {
        let mut odd = line.clone();
        odd[key] = Value::Null;
        let null = format!("null-{key}");
        place.earlier(&null, &[odd.to_string()]);
        place.refuses(&["--compare", &null, "new"], 1, &null);
        odd.as_object_mut().unwrap().remove(key);
        let gone = format!("no-{key}");
        place.earlier(&gone, &[odd.to_string()]);
        place.refuses(&["--compare", &gone, "new"], 1, &gone);
    }
}

#[test]
fn a_result_that_is_missing_or_not_readable_gives_an_error() {
    let place = Place::new(&["a-first"]);
    let line = row(["one", "1", "good"], 1.0, 0, 60.0);
    place.earlier("new", std::slice::from_ref(&line));
    place.refuses(&["--compare", "gone", "new"], 1, "gone");
    let bad = [
        line.replace('}', ""),
        "[]".to_owned(),
        line.replace("60.0", "\"x\""),
        line.replace("60.0", "NaN"),
        line.replace("\"good\"", "\"other\""),
        String::new(),
    ];
    for text in bad {
        place.earlier("odd", std::slice::from_ref(&text));
        place.refuses(&["--compare", "odd", "new"], 1, "odd.jsonl");
        // The same error comes before the first run costs money.
        place.refuses(&["later"], 1, "odd.jsonl");
        assert!(!place.file("later").exists(), "a result: {text}");
    }
    fs::write(place.file("odd"), [0xff, 0xfe, b'\n']).unwrap();
    place.refuses(&["--compare", "odd", "new"], 1, "odd.jsonl");
}

/// A full disk can keep a line with no end. The complete lines count.
#[test]
fn a_last_line_that_is_not_complete_does_not_stop_a_compare() {
    let place = Place::new(&[]);
    let one = row(["one", "1", "good"], 1.0, 0, 60.0);
    let two = row(["two", "2", "good"], 2.0, 0, 120.0);
    place.earlier("new", &[one.clone(), two.clone()]);
    let told = notice("base", 2);
    let change = "Good: 1 before, 1 now, change +0
Dollars: 1.00 before, 1.00 now, change +0.00
Minutes: 1.0 before, 1.0 now, change +0.0
";
    let of_new = "Result of new
one: good, 1.00 dollars, 1.0 minutes
two: good, 2.00 dollars, 2.0 minutes
Total: 2 of 2 good, 3.00 dollars, 3.0 minutes
Compared with base, equal tasks: 1
";
    let of_base = "Result of base
one: good, 1.00 dollars, 1.0 minutes
Total: 1 of 1 good, 1.00 dollars, 1.0 minutes
Compared with new, equal tasks: 1
";
    for size in [1, two.len() / 2, two.len() - 1] {
        place.write_result("base", &format!("{one}\n{}", &two[..size]));
        let text = place.good(&["--compare", "base", "new"]);
        let wanted = format!("{told}\n{of_new}{change}");
        assert_eq!(text, wanted, "{size} bytes of the line");
        let text = place.good(&["--compare", "new", "base"]);
        let wanted = format!("{told}\n{of_base}{change}");
        assert_eq!(text, wanted, "{size} bytes of the line");
    }
}

#[test]
fn a_last_line_that_is_not_complete_does_not_stop_a_new_start() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let one = row(["one", "1", "good"], 1.0, 0, 60.0);
    let two = row(["two", "2", "good"], 2.0, 0, 120.0);
    let part = &one[..one.len() / 2];
    place.write_result("base", &format!("{one}\n{two}\n{part}"));
    let text = place.good(&["new"]);
    let at = |line: &str| text.lines().position(|l| l == line);
    let told = at(&notice("base", 3));
    let begin = at("Task a-first, 1 of 1");
    assert!(told.is_some() && told < begin, "{text}");
    let equal = "Compared with base, equal tasks: 0";
    assert!(at(equal).is_some(), "{text}");
}

#[test]
fn a_file_with_only_a_part_of_a_line_is_no_result() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let line = row(["one", "1", "good"], 1.0, 0, 60.0);
    place.earlier("base", std::slice::from_ref(&line));
    place.write_result("odd", &line[..line.len() / 2]);
    let told = notice("odd", 1);
    for names in [["odd", "base"], ["base", "odd"]] {
        let out = place.start(&["--compare", names[0], names[1]]);
        let text = shown(&out);
        assert_eq!(out.status.code(), Some(1), "{names:?}: {text}");
        assert!(text.lines().any(|l| l == told), "{names:?}: {text}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(error.contains("odd.jsonl"), "{names:?}: {error}");
        assert!(!error.contains("Traceback"), "{names:?}: {error}");
    }
    // A new start compares with the newest result that has a line.
    let text = place.good(&["new"]);
    assert!(text.lines().any(|l| l == told), "{text}");
    let equal = "Compared with base, equal tasks: 0";
    assert!(text.lines().any(|l| l == equal), "{text}");
}

/// The disk can become full right before the line end. The data is there.
#[test]
fn a_full_last_line_with_no_line_end_counts() {
    let place = Place::new(&[]);
    let one = row(["one", "1", "good"], 1.0, 0, 60.0);
    let two = row(["two", "2", "good"], 2.0, 0, 120.0);
    place.earlier("new", &[one.clone(), two.clone()]);
    place.write_result("base", &format!("{one}\n{two}"));
    let text = place.good(&["--compare", "base", "new"]);
    assert!(!text.contains("is not complete"), "{text}");
    let equal = "Compared with base, equal tasks: 2";
    assert!(text.lines().any(|l| l == equal), "{text}");
}

/// Only the last line can be a part from a full disk.
#[test]
fn a_bad_line_before_the_last_one_gives_an_error() {
    let place = Place::new(&["a-first"]);
    let one = row(["one", "1", "good"], 1.0, 0, 60.0);
    place.earlier("new", std::slice::from_ref(&one));
    let part = &one[..one.len() / 2];
    for last in [format!("{one}\n"), part.to_owned()] {
        place.write_result("odd", &format!("{part}\n{last}"));
        let words = "odd.jsonl: line 1 is not a result line";
        place.refuses(&["--compare", "odd", "new"], 1, words);
        place.refuses(&["later"], 1, words);
        assert!(!place.file("later").exists(), "a result: {last}");
    }
}

#[test]
fn a_new_result_is_compared_with_the_newest_earlier_one() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    let line = row(["one", "1", "good"], 1.0, 0, 60.0);
    let late = line.replace("2026-01-02", "2026-03-01");
    // The file with the newest result is not the newest file.
    place.earlier("a-late", &[late]);
    place.earlier("z-early", &[line]);
    let text = place.good(&["new"]);
    let wanted = "Compared with a-late, equal tasks: 0";
    assert!(text.lines().any(|l| l == wanted), "{text}");
    assert!(!text.contains("z-early"), "{text}");
}

/// A second command at work, or a kill, can leave a file with no bytes.
#[test]
fn a_result_file_with_no_bytes_does_not_stop_a_different_name() {
    let place = Place::new(&["a-first"]);
    place.good_run(1);
    place.earlier("active", &[]);
    fs::write(place.file("active"), "").unwrap();
    let text = place.good(&["new"]);
    assert!(!text.contains("Compared"), "{text}");
    assert_eq!(place.lines("new").len(), 1);
    assert!(place.file("active").exists(), "a file of a different start");
    place.refuses(&["active"], 1, "active.jsonl");
    place.refuses(&["--compare", "active", "new"], 1, "active.jsonl");
}

#[test]
fn a_changed_task_is_not_an_equal_task() {
    let place = Place::new(&["a-first"]);
    for n in 1..=6 {
        place.good_run(n);
    }
    let first = place.good(&["one"]);
    assert!(!first.contains("Compared"), "{first}");
    place.good(&["two"]);
    let task = place.top.join("scripts/measure-tasks/a-first");
    fs::write(task.join("check"), format!("{CHECK}# new\n")).unwrap();
    place.good(&["three"]);
    fs::write(task.join("project/start.txt"), "new\n").unwrap();
    place.good(&["four"]);
    fs::write(task.join("task.txt"), "Do more.\n").unwrap();
    place.good(&["five"]);
    let project = task.join("project");
    fs::rename(project.join("start.txt"), project.join("new.txt")).unwrap();
    place.good(&["six"]);
    for (names, count) in [
        (["one", "two"], 1),
        (["two", "three"], 0),
        (["three", "four"], 0),
        (["four", "five"], 0),
        (["five", "six"], 0),
    ] {
        let text = place.good(&["--compare", names[0], names[1]]);
        let wanted = format!("Compared with {}, equal tasks: {count}", names[0]);
        assert!(text.lines().any(|l| l == wanted), "{text}");
    }
}

// ---------------------------------------------------------------------
// The tasks of the project
// ---------------------------------------------------------------------

/// Starts `sh` with `args` in `dir`. Tells if the result is good.
fn sh(dir: &Path, args: &[&str]) -> bool {
    let mut command = Command::new("sh");
    command.args(args).current_dir(dir);
    command.env("PYTHONDONTWRITEBYTECODE", "1");
    common::output(&mut command).status.success()
}

/// The hidden check must find the fault, and a correct work must be good.
#[test]
fn each_hidden_check_is_bad_at_the_start_and_good_with_the_solution() {
    let folder = root().join("scripts/measure-tasks");
    for name in ["keep-copies", "new-option", "repair-total"] {
        let task = folder.join(name);
        let text = fs::read_to_string(task.join("task.txt")).unwrap();
        let line = text.lines().find_map(|l| l.strip_prefix("Test command: "));
        let own = line.expect("a line `Test command:`");
        let check = task.join("check").display().to_string();

        let top = common::temp_folder("measure-task");
        let copy = top.join("copy");
        copy_folder(&task.join("project"), &copy);
        assert!(sh(&copy, &["-c", own]), "{name}: {own} at the start");
        assert!(!sh(&copy, &[&check]), "{name}: good with no work");
        copy_folder(&task.join("solution/."), &copy);
        assert!(sh(&copy, &["-c", own]), "{name}: {own} at the end");
        assert!(sh(&copy, &[&check]), "{name}: bad with the solution");
    }
}

/// Tries the hidden check of the task `name`. It must accept the correct
/// work `text` of `file`, which is not the text of `solution`. It must refuse
/// that work with each line of `faults`. Such a line has a part of `text`,
/// an arrow and the incorrect part.
fn try_check(name: &str, file: &str, text: &str, faults: &str) {
    let task = root().join("scripts/measure-tasks").join(name);
    let check = task.join("check").display().to_string();
    let top = common::temp_folder("measure-work");
    let is_good = |n: usize, text: &str| {
        let copy = top.join(format!("copy-{n}"));
        copy_folder(&task.join("project"), &copy);
        assert!(copy.join(file).is_file(), "{name}: no {file}");
        fs::write(copy.join(file), text).unwrap();
        sh(&copy, &[&check])
    };
    assert!(is_good(0, text), "{name}: a correct work is bad");
    for (n, line) in (1..).zip(faults.lines()) {
        let (part, bad) = line.split_once(" => ").unwrap();
        assert_eq!(text.matches(part).count(), 1, "{name}: {part}");
        let text = text.replace(part, bad);
        assert!(!is_good(n, &text), "{name}: good with {line}");
    }
}

#[test]
fn the_check_of_repair_total_finds_each_fault() {
    let text = r#"import sys

total = 0
with open(sys.argv[1]) as lines:
    for line in lines:
        text = line.strip()
        if not text:
            continue
        total += int(text.split(",")[1])
print(total)
"#;
    let faults = r#"continue => break
int(text.split(",")[1]) => abs(int(text.split(",")[1]))
print(total) => print(total or "")
total += => total ="#;
    try_check("repair-total", "total.py", text, faults);
}

#[test]
fn the_check_of_new_option_finds_each_fault() {
    let text = r#"import sys
from collections import Counter

args = sys.argv[1:]
top = None
if args[0] == "--top":
    if not args[1].isdigit():
        print("not a number", file=sys.stderr)
        sys.exit(2)
    top = int(args[1])
    args = args[2:]
with open(args[0]) as file:
    words = file.read().split()
if top is None:
    print(len(words))
else:
    pairs = Counter(words).items()
    pairs = sorted(pairs, key=lambda p: (-p[1], p[0]))
    for word, count in pairs[:top]:
        print(word, count)
"#;
    let faults = r#"(-p[1], p[0]) => -p[1]
-p[1] => p[1]
pairs[:top] => pairs[:top or None]
print(word, count) => print(word)
sys.exit(2) => sys.exit(0)
print("not a number", file=sys.stderr) => pass
print(len(words)) => print(len(set(words)))"#;
    try_check("new-option", "words.py", text, faults);
}

#[test]
fn the_check_of_keep_copies_finds_each_fault() {
    let text = r#"to=$1
shift
for file in "$@"; do
  name=${file##*/}
  if [ -e "$to/$name" ]; then
    n=1
    while [ -e "$to/$name.$n" ]; do n=$((n + 1)); done
    mv -- "$to/$name" "$to/$name.$n"
  fi
  cp -- "$file" "$to/$name"
done
"#;
    let faults = r#"while [ -e "$to/$name.$n" ]; do n=$((n + 1)); done => :
mv -- "$to/$name" "$to/$name.$n" => :
mv -- "$to/$name" "$to/$name.$n" => cp -- "$file" "$to/$name.$n"; continue
mv -- "$to/$name" => mv -- $to/$name
cp -- "$file" => cp -- $file
cp -- "$file" => cp "$file"
"$@" => "$1""#;
    try_check("keep-copies", "copy.sh", text, faults);
}

#[test]
fn the_set_has_the_three_tasks_of_the_spec() {
    let folder = fs::read_dir(root().join("scripts/measure-tasks")).unwrap();
    let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.filter(|n| !n.starts_with('.')).collect();
    names.sort_unstable();
    assert_eq!(names, ["keep-copies", "new-option", "repair-total"]);
}

/// Tests with a small sheet and a record of each git call. They look at the
/// stopped tasks, the output of a run, the git settings, the signals and the
/// Python cache.
mod measure_yes {
    use super::{put_script, root};
    use crate::common;

    use std::fs;
    use std::path::Path;
    use std::process::{Command, Output};
    use std::thread;
    use std::time::{Duration, Instant};

    /// A simulated `codeumbrella`. The file `run` tells what a run does.
    const FACTORY: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
case $1 in
  init) mkdir -p .codeumbrella/roles; exit ;;
  stop) exit ;;
esac
echo 'a worker step'
echo 'a worker fault' >&2
# A signal with no run folder.
if [ "$(cat "$top/run")" = wait ]; then kill -TERM "$PPID"; exec sleep 100; fi
r=.codeumbrella/runs/run-1
mkdir -p "$r"
git init --quiet "$r/clean"
git -C "$r/clean" fetch --quiet "$PWD" master:codeumbrella/run-1
echo '{"status": "Done", "total": {"dollars": 1, "no_cost": 0, "workers": 1, "seconds": 1}}' > "$r/state.json"
"#;

    /// A simulated `sandbox-exec`, which starts the command with no sandbox.
    const BOX: &str = r#"#!/bin/sh
while [ "$1" = -D ] || [ "$1" = -p ]; do shift 2; done
exec "$@"
"#;

    /// Git, with a record of each call.
    const GIT: &str = r#"#!/bin/sh
top=$(dirname "$0")/..
echo "$*" >> "$top/git.calls"
exec "$(cat "$top/git.real")" "$@"
"#;

    /// A folder with the script, one task and the project of a person.
    fn place(run: &str, check: &str) -> common::TempDir {
        let top = common::temp_folder("measure-yes");
        let own = "project/.codeumbrella";
        let task = "measure-tasks/one";
        for folder in ["bin", "mac", "home", "temp", &format!("{task}/project")] {
            fs::create_dir_all(top.join(folder)).unwrap();
        }
        fs::create_dir_all(top.join(own).join("roles")).unwrap();
        let sheet = "macos_checks_let_worker_code_read_tokens: true\nsteps:\n  \
                     look_at_tests:\n  no_locked_files:\n";
        let role = r#"{"sandbox": {"filesystem": {"denyRead": ["~/.ssh"]}}}"#;
        let real = common::output(Command::new("sh").args(["-c", "command -v git"]));
        let real = String::from_utf8(real.stdout).unwrap();
        let files = [
            (format!("{own}/graph.yaml"), sheet),
            (format!("{own}/roles/checker.claude.json"), role),
            (format!("{task}/task.txt"), "Do it.\n"),
            (format!("{task}/check"), check),
            ("git.real".to_owned(), real.trim()),
            ("run".to_owned(), run),
        ];
        for (name, text) in files {
            fs::write(top.join(name), text).unwrap();
        }
        let tools = [
            ("bin", "codeumbrella", FACTORY),
            ("bin", "sandbox-exec", BOX),
            ("bin", "git", GIT),
            ("mac", "sandbox-exec", BOX),
        ];
        for (folder, name, text) in tools {
            common::put_tool(&top.join(folder), name, text);
        }
        put_script(&top.join("measure-rules"), &top.join("mac/sandbox-exec"));
        top
    }

    fn start(top: &Path, args: &[&str]) -> Output {
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(top.join("measure-rules"));
        command.args(args).current_dir(top.join("project"));
        command.env("PATH", format!("{}:{path}", top.join("bin").display()));
        command.env("HOME", top.join("home"));
        command.env("TMPDIR", top.join("temp"));
        common::output(&mut command)
    }

    #[test]
    fn a_stopped_task_does_not_count_in_dollars_and_minutes() {
        let top = place("done", "");
        let folder = top.join("project/.codeumbrella/measures");
        fs::create_dir_all(&folder).unwrap();
        let line = |task: &str, result: &str, dollars: u32| {
            format!(
                r#"{{"task": "{task}", "sum": "1", "result": "{result}", "status": "s", "cause": "", "dollars": {dollars}, "no_cost": 0, "worker_seconds": 1, "seconds": 60, "workers": 1, "started": "2026-01-02T03:04:05Z"}}"#
            ) + "\n"
        };
        let old = line("a", "good", 2) + &line("b", "stopped", 9) + &line("c", "bad", 3);
        let new = line("a", "bad", 4) + &line("b", "good", 8) + &line("c", "stopped", 1);
        fs::write(folder.join("old.jsonl"), old).unwrap();
        fs::write(folder.join("new.jsonl"), new).unwrap();
        let out = start(&top, &["--compare", "old", "new"]);
        let text = String::from_utf8(out.stdout).unwrap();
        let wanted = "Compared with old, equal tasks: 3
Good: 1 before, 1 now, change +0
Equal tasks stopped, not in Dollars and Minutes: 2
Dollars: 2.00 before, 4.00 now, change +2.00
Minutes: 1.0 before, 1.0 now, change +0.0
";
        assert!(text.ends_with(wanted), "{text}");
    }

    #[test]
    fn a_run_writes_to_the_output_of_the_command_and_git_signs_nothing() {
        let top = place(
            "done",
            "[ \"$(cd \"$HOME\" && pwd -P)\" = \"$(cd ../../../../.. && pwd -P)\" ]\n",
        );
        let out = start(&top, &["base"]);
        let text = String::from_utf8_lossy(&out.stdout);
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(text.contains("a worker step"), "{text}{error}");
        assert!(error.contains("a worker fault"), "{text}{error}");
        // The check is good only with the HOME of the person.
        assert!(text.contains("one: good"), "{text}{error}");
        let calls = fs::read_to_string(top.join("git.calls")).unwrap();
        let own = calls.lines().filter(|l| l.contains("--no-replace-objects"));
        let own: Vec<_> = own.collect();
        assert!(!own.is_empty(), "{calls}");
        let settings = [
            "core.hooksPath=/dev/null",
            "core.fsmonitor=false",
            "commit.gpgSign=false",
        ];
        for call in own {
            assert!(settings.iter().all(|s| call.contains(s)), "{call}");
        }
    }

    #[test]
    fn a_signal_with_no_run_folder_stops_the_run_at_once() {
        let top = place("wait", "");
        let begin = Instant::now();
        let out = start(&top, &["base"]);
        assert_eq!(out.status.code(), Some(1));
        // The script waits 60 seconds for a run that does not stop.
        assert!(begin.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn a_signal_stops_the_hidden_check_and_its_child_commands() {
        // The parent of the check is the script.
        let check = "(sleep 2; echo late > \"$TMPDIR/late\") &\nkill -TERM \"$PPID\"\nsleep 100\n";
        let top = place("done", check);
        let out = start(&top, &["base"]);
        assert_eq!(out.status.code(), Some(1));
        let text = String::from_utf8(out.stdout).unwrap();
        let project = text
            .lines()
            .find_map(|l| l.strip_prefix("Scratch project: "));
        let scratch = Path::new(project.unwrap()).parent().unwrap().to_owned();
        // Longer than the wait of the child command.
        thread::sleep(Duration::from_secs(3));
        assert!(scratch.join("temp").is_dir(), "{text}");
        assert!(!scratch.join("temp/late").exists(), "a child command stays");
    }

    #[test]
    fn each_task_project_ignores_the_python_cache() {
        let tasks = fs::read_dir(root().join("scripts/measure-tasks")).unwrap();
        for task in tasks.map(Result::unwrap) {
            // A folder with a dot first is a folder of a tool, not a task.
            if task.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let file = task.path().join("project/.gitignore");
            let text = fs::read_to_string(&file).unwrap();
            assert!(
                text.lines().any(|l| l == "__pycache__/"),
                "{}",
                file.display()
            );
        }
    }
}
