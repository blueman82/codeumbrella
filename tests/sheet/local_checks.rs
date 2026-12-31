//! Tests of the sheet line `checks: local`. The checks before a merge then run
//! on this computer. The steps of the default sheet run with actual git
//! folders. `gh`, `docker`, `sandbox-exec`, `sleep` and `date` are simulated.
//! The helper `Flow` is in `merge_head.rs`.

#![deny(clippy::let_underscore_must_use)]

use crate::common;
use crate::merge_checks::{base, clock};
use crate::merge_head::Flow;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Worker};
use codeumbrella::graph::Graph;
use serde_json::Value;
use std::collections::BTreeSet;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use std::{env, fs, thread};

/// The lines of the sheet in most of these tests. The second line lets a check
/// run with no image.
pub const LOCAL: &str = "checks: local\nmacos_checks_let_worker_code_read_tokens: true\n";

/// The text of the paper `lessons`, as `Flow` checks it.
const LESSONS: &str = "Runs read to: run-1\n\n- A lesson. (25 December 2026)\n";

/// The services of macOS that a check can use. No service of the keychain is
/// in this list.
const SERVICES: [&str; 6] = [
    "com.apple.bsd.dirhelper",
    "com.apple.logd",
    "com.apple.system.logger",
    "com.apple.system.notification_center",
    "com.apple.system.opendirectoryd.libinfo",
    "com.apple.system.opendirectoryd.membership",
];

/// The steps of the default sheet that run their own commands here.
const REAL: [&str; 17] = [
    "copy_tests",
    "take_master",
    "size_check",
    "no_locked_files",
    "push",
    "find_pr",
    "open_pr",
    "show_github_checks",
    "same_master",
    "join_master",
    "wait_for_joined_checks",
    "merge",
    "wait_for_merge",
    "save_lessons",
    "tidy_lessons",
    "queue_follow_ups",
    "clean_up",
];

/// Runs the words after `$3` in the folder `$1`. The simulated tools of the
/// folder `$2` come first on the `PATH`. The home folder is `$3`. The key in
/// `GH_TOKEN` must not get to a check.
const WRAP: &str = r#"cd "$1" && PATH="$2:$PATH" && HOME="$3" && GH_TOKEN=a-key &&
XDG_DATA_HOME="$3/xdg-data" && export PATH HOME GH_TOKEN XDG_DATA_HOME &&
export CU_PROJECT="$1" CU_DATA="$2/../data" CU_SERVER="$2/../server.git" &&
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null &&
shift 3 && exec "$@""#;

/// A simulated `gh` in front of the one of `Flow`, which is `gh-flow`.
///
/// - `statuses` gets a line for each commit status: the commit, the state and
///   the context. It also gets a line `merge` for each start of a merge.
/// - `refuse-status` is the error text of each send of a status.
const GH: &str = r#"#!/bin/sh
d=$CU_DATA
if [ "$1 $2" = "pr merge" ]; then echo merge >> "$d/statuses"; fi
if [ "$1" != api ] || [ "$2" = graphql ]; then exec "$0-flow" "$@"; fi
path=
state=
context=
shift
while [ $# -gt 0 ]; do
  case $1 in
    -f | -F | --raw-field | --field)
      case $2 in
        state=*) state=${2#state=} ;;
        context=*) context=${2#context=} ;;
      esac
      shift
      ;;
    -X | --method | -H | --header | --jq | -q) shift ;;
    repos/* | /repos/*) path=$1 ;;
  esac
  shift
done
case $path in
  */statuses/*) ;;
  *) echo "the simulated gh does not know: api $path" >&2; exit 1 ;;
esac
if [ -f "$d/refuse-status" ]; then cat "$d/refuse-status" >&2; exit 1; fi
printf '%s %s %s\n' "${path##*/}" "$state" "$context" >> "$d/statuses"
"#;

/// The simulated `sandbox-exec`. It has no walls. The file `profile` gets the
/// rules and the values. With the file `sandbox-off`, it starts nothing.
const SANDBOX: &str = r#"#!/bin/sh
d=$CU_DATA
if [ -f "$d/sandbox-off" ]; then
  echo "sandbox-exec: sandbox_apply: Operation not permitted" >&2
  exit 71
fi
while [ $# -gt 0 ]; do
  case $1 in
    -p) printf '%s\n' "$2" >> "$d/profile"; shift 2 ;;
    -f) cat "$2" >> "$d/profile"; shift 2 ;;
    -D) printf '%s\n' "$2" >> "$d/profile"; shift 2 ;;
    -D*) printf '%s\n' "${1#-D}" >> "$d/profile"; shift ;;
    --) shift; break ;;
    *) break ;;
  esac
done
exec "$@"
"#;

/// The simulated `docker`. A container is a new folder with an empty
/// environment.
///
/// - `options` gets a line for each option of `run`, with its value.
/// - `images` gets the image of each `run`.
/// - `ends` gets a line for each command that ends or removes a container.
/// - `version-pid` gets the number of the command `version`.
/// - With `docker-off`, each command gives an error.
/// - With `docker-slow`, `version` starts slowly and answers slowly.
/// - With `docker-hangs`, `version` gives no answer.
const DOCKER: &str = r#"#!/bin/sh
d=$CU_DATA
if [ -f "$d/docker-off" ]; then
  echo "Cannot connect to the server of Docker" >&2
  exit 1
fi
verb=$1
[ $# -eq 0 ] || shift
case $verb in
  run)
    [ ! -f "$d/no-image" ] || { echo "Unable to find the image" >&2; exit 125; }
    ;;
  kill | rm | stop | container) echo "$verb $*" >> "$d/ends"; exit 0 ;;
  version)
    [ ! -f "$d/docker-slow" ] || /bin/sleep 0.7
    echo $$ > "$d/version-pid"
    [ ! -f "$d/docker-slow" ] || /bin/sleep 0.7
    [ ! -f "$d/docker-hangs" ] || exec /bin/sleep 600
    exit 0
    ;;
  info | ps | image | images | pull) exit 0 ;;
  *) echo "the simulated docker does not know: $verb" >&2; exit 1 ;;
esac
entry=
while [ $# -gt 0 ]; do
  case $1 in
    --cidfile) echo made > "$2"; shift ;;
    --entrypoint) entry=$2; shift ;;
    --entrypoint=*) entry=${1#*=} ;;
    --*=*) echo "${1%%=*} ${1#*=}" >> "$d/options" ;;
    --name | --network | --net | --platform | --pull | --memory | -m | --cpus | \
      --pids-limit | --user | -u | --workdir | -w | --cap-drop | --cap-add | \
      --security-opt | --label | -l | --log-driver | --stop-timeout | --tmpfs | \
      -v | --volume | --mount | -e | --env | --env-file)
      echo "$1 $2" >> "$d/options"
      shift
      ;;
    -*) echo "$1" >> "$d/options" ;;
    *) break ;;
  esac
  shift
done
echo "$1" >> "$d/images"
shift
c=$(mktemp -d "$d/container.XXXXXX") || exit 1
mkdir "$c/tmp" && cd "$c" || exit 1
[ -z "$entry" ] || set -- "$entry" "$@"
exec env -i PATH="$PATH" HOME="$c" TMPDIR="$c/tmp" "$@"
"#;

/// The simulated `sleep`. It moves the simulated clock. It also waits a short
/// time, so a short check ends before the time limit. With the file `fast`,
/// each second counts as 10 seconds, and only the first `sleep` waits. It
/// waits for the end of `docker version`, so a slow answer does not move the
/// clock. The file `version-ended` then shows that end.
const SLEEP: &str = r#"#!/bin/sh
c=0
[ ! -f "$CU_DATA/clock" ] || read -r c < "$CU_DATA/clock"
n=${1%s}
[ ! -f "$CU_DATA/fast" ] || n=$((n * 10))
echo $((c + n)) > "$CU_DATA/clock"
[ -f "$CU_DATA/fast" ] || exec /bin/sleep 0.05
[ ! -f "$CU_DATA/version-ended" ] || exit 0
i=0
while [ "$i" -lt 36000 ]; do
  if [ -s "$CU_DATA/version-pid" ]; then
    kill -0 "$(cat "$CU_DATA/version-pid")" 2> /dev/null || break
  fi
  /bin/sleep 0.05
  i=$((i + 1))
done
echo x > "$CU_DATA/version-ended"
"#;

fn roles() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles")
}

/// A simulated worker. It writes its papers and gives a good result. It keeps
/// the result before of each start of `repair`.
struct Hand<'a>(&'a Mutex<Vec<String>>);

impl Worker for Hand<'_> {
    fn run(&self, job: &Job) -> Result<Outcome> {
        if job.step == "repair" {
            let before = job.before.map(|o| o.summary.clone());
            self.0.lock().unwrap().push(before.unwrap_or_default());
        }
        for paper in job.writes {
            let files: &[(&str, &str)] = match paper.as_str() {
                "pr" => &[("title.txt", "A title\n"), ("body.md", "A text\n")],
                "lessons" => &[("lessons.md", LESSONS)],
                "follow_ups" => &[("1-task.txt", "A task\n")],
                _ => &[("file.md", "A text\n")],
            };
            for (name, text) in files {
                let folder = job.dir.join("papers").join(paper);
                fs::write(folder.join(name), text)?;
            }
        }
        Ok(Outcome {
            ok: true,
            summary: format!("{} ran", job.step),
        })
    }
}

/// The default sheet with this line at its end. The steps of `REAL` run their
/// commands in the project. Each other command step does nothing.
fn sheet(flow: &Flow, line: &str, home: &Path) -> Graph {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(root.join("graph.example.yaml"));
    let path = base(flow).join("sheet.yaml");
    fs::write(&path, text.unwrap() + line).unwrap();
    let mut graph = Graph::load(&path, &roles()).unwrap();
    let project = base(flow).join("project").display().to_string();
    let bin = base(flow).join("bin").display().to_string();
    let home = home.display().to_string();
    let front = ["sh", "-c", WRAP, "sh", &project, &bin, &home];
    let front = front.map(str::to_owned);
    for (name, step) in &mut graph.steps {
        if REAL.contains(&name.as_str()) {
            for words in &mut step.run {
                *words = front.iter().chain(&*words).cloned().collect();
            }
        } else if !step.run.is_empty() {
            step.run = vec![vec!["true".to_owned()]];
        }
    }
    // The simulated repair makes no commit, and the checks come again. The
    // tests of the count of tries are in a different file.
    let repair = graph.steps.get_mut("repair").unwrap();
    repair.next = Some("show_github_checks".to_owned());
    repair.reads.clear();
    repair.history.clear();
    graph
}

/// Writes a file of a list of checks, with its folder.
fn write(list: &Path, name: &str, text: &str) {
    let path = list.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A run at its PR question, with the tools and the sheet of this file.
pub struct Local {
    /// The project, its server and the run.
    pub flow: Flow,
    graph: Graph,
    repairs: Mutex<Vec<String>>,
}

impl Local {
    /// Makes the run. `line` is the line of the sheet. No local check ran.
    pub fn new(line: &str) -> Self {
        let home = env::var("HOME").unwrap();
        Self::with_home(line, |_| PathBuf::from(home))
    }

    /// As `new`. `home` gets the folder of the test and gives the home folder
    /// of the commands.
    pub fn with_home(line: &str, home: impl FnOnce(&Path) -> PathBuf) -> Self {
        let flow = Flow::at_approval();
        let first = base(&flow).join("bin/gh");
        let first = fs::read_to_string(first).unwrap();
        flow.tool("gh-flow", &first);
        for (name, text) in [
            ("gh", GH),
            ("sandbox-exec", SANDBOX),
            ("docker", DOCKER),
            ("sleep", SLEEP),
        ] {
            flow.tool(name, text);
        }
        flow.remove("calls");
        let to = flow.home().join("roles");
        fs::create_dir_all(&to).unwrap();
        let name = "checker.claude.json";
        fs::copy(roles().join(name), to.join(name)).unwrap();
        let home = home(&base(&flow));
        let graph = sheet(&flow, line, &home);
        let repairs = Mutex::default();
        Self {
            flow,
            graph,
            repairs,
        }
    }

    /// The folder with the list of the checks.
    fn list(&self) -> PathBuf {
        self.flow.home().join("local-checks")
    }

    /// Writes a check for macOS. `DATA` in the command is the folder with the
    /// files of the simulated tools. Gives the folder of the check.
    pub fn check(&self, name: &str, command: &str) -> PathBuf {
        let data = base(&self.flow).join("data").display().to_string();
        let command = command.replace("DATA", &data);
        write(&self.list().join(name), "command", &command);
        self.list().join(name)
    }

    /// Writes a check for Linux. Gives the folder of the check.
    fn linux(&self, name: &str, command: &str) -> PathBuf {
        let folder = self.check(name, command);
        write(&folder, "image", "tools:1\n");
        folder
    }

    /// Does steps until the run ends, stops or waits.
    fn go(&mut self) {
        let run = &mut self.flow.run;
        let hand = Hand(&self.repairs);
        run.go(&self.graph, &roles(), &hand).unwrap();
    }

    /// Does the step before the PR question.
    pub fn ask(&mut self) {
        let state = &mut self.flow.run.state;
        state.at = Some("show_github_checks".to_owned());
        state.tries.clear();
        self.go();
    }

    /// The result before of each start of `repair`.
    fn repairs(&self) -> Vec<String> {
        self.repairs.lock().unwrap().clone()
    }

    /// Records that `repair` had its turn for the pushed commit. So a bad
    /// check goes to the PR question.
    fn repaired(&self) {
        let path = self.flow.run.dir.join("github-repaired");
        fs::write(path, self.flow.pushed()).unwrap();
    }

    /// Says yes to the question of the run and goes on.
    fn yes(&mut self) {
        self.flow.run.answer(true, "").unwrap();
        self.go();
    }

    /// The note of the PR question. The run must wait there.
    pub fn question(&self) -> String {
        self.flow.waits_at_approval();
        self.flow.run.state.note.clone()
    }

    /// The error text of a stop at the step `name`. Nothing merged.
    fn stop(&self, name: &str) -> String {
        self.flow.stopped_at(name);
        let error = self.flow.error();
        assert_eq!(self.flow.merge_calls(), 0, "{error}");
        error
    }

    /// Checks that the run ended with one merge of the pushed commit.
    fn merged(&self) {
        self.flow.done_with_lessons();
        assert_eq!(self.flow.merges(), [self.flow.pushed()]);
    }

    /// The record of the results in the run folder.
    fn record(&self) -> PathBuf {
        self.flow.run.dir.join("local-checks")
    }

    /// The kept output of a check.
    pub fn log(&self, name: &str) -> String {
        let folder = self.flow.run.dir.join("local-output");
        let bytes = fs::read(folder.join(format!("{name}.log")));
        String::from_utf8_lossy(&bytes.unwrap()).into_owned()
    }

    /// Checks that no command of a check writes `beat` at this time.
    fn no_beat(&self) {
        let before = self.flow.data("beat");
        assert!(!before.is_empty(), "the check did not start");
        // The time of 10 lines.
        thread::sleep(Duration::from_millis(200));
        let after = self.flow.data("beat");
        assert_eq!(after.len(), before.len(), "the check continues");
    }
}

/// With this line, only the checks of GitHub count.
fn github_counts(line: &str) {
    let mut local = Local::new(line);
    local.check("test", "echo x >> DATA/ran\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad."), "{note}");
    local.yes();
    local.merged();
    let calls = local.flow.data("calls");
    assert!(calls.contains("pr checks"), "{calls}");
    assert_eq!(local.flow.data("ran"), "", "a local check ran");
    assert_eq!(local.flow.data("statuses"), "merge\n");
}

#[test]
fn with_no_line_the_checks_of_github_count() {
    github_counts("");
}

#[test]
fn with_the_value_github_the_checks_of_github_count() {
    github_counts("checks: github\n");
}

#[test]
fn with_local_the_checks_run_here_and_the_commit_merges() {
    let mut local = Local::new(LOCAL);
    let command = "cat file >> DATA/ran\ngit rev-parse HEAD >> DATA/ran\n";
    local.check("test", command);
    local.check("lint, (macos 1.0)", "true\n");
    // No check has an image, so Docker is not necessary.
    local.flow.put("docker-off", "");
    local.ask();
    let note = local.question();
    let sha = local.flow.pushed();
    assert_eq!(local.flow.data("ran"), format!("one\n{sha}\n"));
    let line = "Checks: 2 good, 0 bad, on this computer.";
    assert!(note.contains(line), "{note}");
    local.flow.note_shows(&sha);
    let first = format!("{sha} success lint, (macos 1.0)\n");
    let sent = format!("{first}{sha} success test\n");
    assert_eq!(local.flow.data("statuses"), sent);
    local.yes();
    local.merged();
    // The step sends the results again, and then it merges.
    let all = format!("{sent}{sent}merge\n");
    assert_eq!(local.flow.data("statuses"), all);
    // No step read the checks of GitHub.
    let calls = local.flow.data("calls");
    assert!(!calls.contains("pr checks"), "{calls}");
    assert!(!calls.contains("statusCheckRollup"), "{calls}");
}

#[test]
fn each_check_gets_its_own_clean_copy() {
    let mut local = Local::new(LOCAL);
    let work = local.flow.run.dir.join("work");
    fs::write(work.join("loose.txt"), "x\n").unwrap();
    local.check("a", "echo x > left.txt\n");
    let command = "[ ! -e left.txt ]
[ ! -e loose.txt ]
git status --porcelain > DATA/status
git config --local --list > DATA/config
git remote > DATA/remotes
";
    local.check("b", command);
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 2 good, 0 bad,"), "{note}");
    assert_eq!(local.flow.data("status"), "", "not a clean copy");
    let config = local.flow.data("config");
    assert!(config.contains("core."), "{config}");
    assert!(!config.contains("include.path"), "{config}");
    assert_eq!(local.flow.data("remotes"), "");
}

#[test]
fn a_check_gets_a_short_environment_and_its_own_temp_folder() {
    let mut local = Local::new(LOCAL);
    let command = "env > DATA/env
touch \"$TMPDIR/x\"
cd \"$TMPDIR\"
pwd -P > DATA/folder
";
    local.check("test", command);
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    let found = local.flow.data("env");
    for name in ["HOME=", "PATH=", "TMPDIR="] {
        let there = found.lines().any(|l| l.starts_with(name));
        assert!(there, "no {name}: {found}");
    }
    for word in ["a-key", "GH_TOKEN", "GIT_CONFIG_GLOBAL", "GIT_DIR"] {
        assert!(!found.contains(word), "{word}: {found}");
    }
    let folder = local.flow.data("folder");
    let folder = Path::new(folder.trim_end());
    // The parent of this folder is the temp folder of the computer.
    let other = common::temp_folder("other");
    let shared = other.path().parent().unwrap();
    assert_ne!(folder, shared, "not its own folder");
    assert!(!folder.exists(), "{} is there", folder.display());
}

#[test]
fn the_sandbox_refuses_by_default_and_names_the_secrets() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    let rules = local.flow.data("profile");
    assert!(rules.contains("(deny default)"), "{rules}");
    assert!(!rules.contains("(allow default)"), "{rules}");
    let role = roles().join("checker.claude.json");
    let role = fs::read_to_string(role).unwrap();
    let role: Value = serde_json::from_str(&role).unwrap();
    let list = &role["sandbox"]["filesystem"]["denyRead"];
    let list = list.as_array().unwrap();
    assert!(!list.is_empty(), "{role}");
    let home = env::var("HOME").unwrap();
    for path in list {
        let path = path.as_str().unwrap().replacen('~', &home, 1);
        assert!(rules.contains(&path), "no {path}: {rules}");
    }
    let data = format!("{home}/xdg-data/codeumbrella");
    assert!(rules.contains(&data), "no {data}: {rules}");
}

/// The rules of the sandbox with no comments.
fn plain(rules: &str) -> String {
    let lines = rules.lines();
    let lines = lines.map(|l| l.split_once(';').map_or(l, |p| p.0));
    lines.collect::<Vec<_>>().join("\n")
}

/// The rule at the start of this text, up to its last bracket.
fn rule_at(text: &str) -> &str {
    let mut depth = 0;
    for (at, letter) in text.char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return &text[..=at];
        }
    }
    text
}

/// Each rule that starts with `(allow`.
fn allowed(rules: &str) -> Vec<&str> {
    let starts = rules.match_indices("(allow");
    starts.map(|(at, _)| rule_at(&rules[at..])).collect()
}

#[test]
fn the_sandbox_names_each_system_service() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    let rules = plain(&local.flow.data("profile"));
    // A different file of rules can add a service that no test sees.
    assert!(!rules.contains("(import"), "{rules}");
    assert!(!rules.contains("mach*"), "{rules}");
    let mut found = BTreeSet::new();
    let all = allowed(&rules).into_iter();
    for rule in all.filter(|r| r.contains("mach-lookup")) {
        let rest = rule.strip_prefix("(allow mach-lookup");
        // Each second part is a name. The other parts are `(global-name`,
        // brackets and spaces.
        let parts: Vec<&str> = rest.expect(rule).split('"').collect();
        let names = parts.iter().skip(1).step_by(2).copied();
        let other: String = parts.iter().step_by(2).copied().collect();
        let other = other.replace("(global-name", "").replace(')', "");
        assert!(parts.len() > 1, "no name: {rule}");
        assert_eq!(other.trim(), "", "{rule}");
        found.extend(names);
    }
    assert_eq!(found, BTreeSet::from(SERVICES));
}

#[test]
fn without_a_good_sandbox_no_check_starts() {
    let mut local = Local::new(LOCAL);
    local.check("test", "echo x >> DATA/ran\n");
    local.flow.put("sandbox-off", "");
    local.ask();
    local.stop("show_github_checks");
    local.flow.remove("sandbox-off");
    let role = local.flow.home().join("roles/checker.claude.json");
    let empty = r#"{"sandbox": {"filesystem": {"denyRead": []}}}"#;
    fs::write(&role, empty).unwrap();
    local.ask();
    local.stop("show_github_checks");
    fs::remove_file(&role).unwrap();
    local.ask();
    local.stop("show_github_checks");
    assert_eq!(local.flow.data("ran"), "", "a check ran");
    assert_eq!(local.flow.data("statuses"), "");
}

#[test]
fn the_first_bad_command_makes_a_check_bad() {
    let mut local = Local::new(LOCAL);
    local.check("test", "false\necho x >> DATA/ran\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 1 bad,"), "{note}");
    assert_eq!(local.flow.data("ran"), "", "the second command ran");
}

#[test]
fn a_bad_check_goes_to_repair_and_then_to_the_question() {
    let mut local = Local::new(LOCAL);
    local.check("packages", "echo the-cause\nexit 3\n");
    local.check("test", "true\n");
    local.ask();
    let note = local.question();
    let line = "Checks: 1 good, 1 bad, on this computer.";
    assert!(note.contains(line), "{note}");
    assert!(note.contains("Bad: `packages`."), "{note}");
    assert!(note.contains("local-output"), "{note}");
    let log = local.log("packages");
    assert!(log.contains("the-cause"), "{log}");
    let repairs = local.repairs();
    assert_eq!(repairs.len(), 1, "{repairs:?}");
    for word in [
        "Fault: Local | packages",
        "| the-cause",
        "local-output/packages.log",
    ] {
        assert!(repairs[0].contains(word), "{word}: {}", repairs[0]);
    }
    assert!(!repairs[0].contains("Local | test"), "{}", repairs[0]);
    // The repair made no commit, so the question comes and not a second one.
    assert!(note.contains("The repair made no new commit."), "{note}");
    let sha = local.flow.pushed();
    let sent = format!("{sha} failure packages\n{sha} success test\n");
    assert_eq!(local.flow.data("statuses"), sent.repeat(2));
    local.yes();
    let error = local.stop("merge");
    assert!(error.contains("packages"), "{error}");
}

/// A new number for the same fault would give `repair` new tries with no end.
#[test]
fn the_same_fault_of_a_local_check_keeps_its_line() {
    let mut local = Local::new(LOCAL);
    // The two names are new in each run.
    let command = "echo \"error in /p/local/copy.${PWD##*.} and /p/check.${TMPDIR##*.}\"
exit 1
";
    local.check("test", command);
    local.ask();
    local.question();
    let repaired = local.flow.run.dir.join("github-repaired");
    fs::remove_file(repaired).unwrap();
    local.ask();
    local.question();
    let repairs = local.repairs();
    assert_eq!(repairs.len(), 2, "{repairs:?}");
    let fault = |report: &str| {
        let mut lines = report.lines();
        let line = lines.find(|l| l.contains("Fault: Local | test | "));
        line.unwrap_or_else(|| panic!("{report}")).to_owned()
    };
    let error = |report: &str| {
        let mut lines = report.lines();
        lines
            .find(|l| l.starts_with("| error in"))
            .map(str::to_owned)
    };
    assert_ne!(error(&repairs[0]), error(&repairs[1]));
    let first = fault(&repairs[0]).replace("Error: ", "");
    assert_eq!(first, fault(&repairs[1]).replace("Error: ", ""));
}

#[test]
fn the_pr_text_has_the_results_and_not_the_output() {
    let mut local = Local::new(LOCAL);
    local.check("packages", "echo the-cause\nexit 3\n");
    local.check("test", "true\n");
    local.ask();
    local.question();
    let body = local.flow.data("body");
    let (_, part) = body.split_once("## Local checks").expect("no part");
    let sha = local.flow.pushed();
    assert!(part.contains(&sha), "{body}");
    assert!(part.contains("- `packages`: bad"), "{body}");
    assert!(part.contains("- `test`: good"), "{body}");
    assert!(!body.contains("the-cause"), "{body}");
    assert!(!body.contains("## GitHub checks"), "{body}");
}

#[test]
fn a_check_with_an_image_gets_only_the_copy() {
    let mut local = Local::new(LOCAL);
    local.linux("packages", "cat file >> DATA/ran\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    assert_eq!(local.flow.data("ran"), "one\n");
    assert_eq!(local.flow.data("images"), "tools:1\n");
    let options = local.flow.data("options");
    let lines: Vec<&str> = options.lines().collect();
    assert!(lines.contains(&"--rm"), "{options}");
    assert!(lines.contains(&"--network none"), "{options}");
    let name = lines.iter().find_map(|l| l.strip_prefix("--name "));
    let name = name.expect("no name");
    assert!(name.contains("run-1"), "{options}");
    // A container with this name from an earlier start goes away first.
    assert!(local.flow.data("ends").contains(name), "{options}");
    for word in ["-v", "--volume", "--mount", "-e", "--env", "--env-file"] {
        let there = lines.iter().any(|l| l.split(' ').next() == Some(word));
        assert!(!there, "{options}");
    }
    assert!(!lines.contains(&"--privileged"), "{options}");
}

#[test]
fn the_file_network_opens_the_network_of_a_container() {
    let mut local = Local::new(LOCAL);
    let folder = local.linux("packages", "true\n");
    write(&folder, "network", "open\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    let options = local.flow.data("options");
    assert!(options.contains("--rm"), "{options}");
    assert!(!options.contains("--net"), "{options}");
}

#[test]
fn a_bad_command_in_a_container_is_a_bad_check() {
    let mut local = Local::new(LOCAL);
    local.linux("packages", "false\necho x >> DATA/ran\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 1 bad,"), "{note}");
    assert_eq!(local.flow.data("ran"), "", "the second command ran");
}

#[test]
fn a_command_that_ends_with_125_in_a_container_is_a_bad_check() {
    let mut local = Local::new(LOCAL);
    local.linux("packages", "exit 125\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 1 bad,"), "{note}");
}

#[test]
fn with_no_docker_the_run_stops_before_the_first_check() {
    let mut local = Local::new(LOCAL);
    local.check("a", "echo x >> DATA/ran\n");
    local.linux("b", "echo x >> DATA/ran\n");
    local.flow.put("docker-off", "");
    local.ask();
    let error = local.stop("show_github_checks");
    assert!(error.contains("Docker"), "{error}");
    assert!(error.contains("resume"), "{error}");
    assert_eq!(local.flow.data("ran"), "", "a check ran");
    assert_eq!(local.flow.data("statuses"), "");
    // The person starts Docker and uses `resume`.
    local.flow.remove("docker-off");
    local.go();
    let note = local.question();
    assert!(note.contains("Checks: 2 good, 0 bad,"), "{note}");
}

/// Makes a bad list in this folder.
type Make = fn(&Path);

/// The bad lists. The first check of each other list is good.
const BAD_LISTS: [(&str, Make); 14] = [
    ("no check", |l| fs::create_dir_all(l).unwrap()),
    ("a name with -", |l| write(l, "-x/command", "true\n")),
    ("a name with .", |l| write(l, ".x/command", "true\n")),
    ("a name with *", |l| write(l, "x*/command", "true\n")),
    ("a file in the list", |l| write(l, "x", "true\n")),
    ("an unknown file", |l| write(l, "x/commands", "true\n")),
    ("no command", |l| write(l, "x/image", "tools:1\n")),
    ("an empty command", |l| write(l, "x/command", "")),
    ("a link", |l| {
        fs::create_dir_all(l.join("x")).unwrap();
        symlink("/etc/hosts", l.join("x/command")).unwrap();
    }),
    ("a second hard link", |l| {
        write(l, "x/command", "true\n");
        let twin = l.with_file_name("twin");
        fs::hard_link(l.join("x/command"), twin).unwrap();
    }),
    ("an option as the image", |l| {
        write(l, "x/command", "true\n");
        write(l, "x/image", "--privileged\n");
    }),
    ("two lines in the image", |l| {
        write(l, "x/command", "true\n");
        write(l, "x/image", "tools:1\ntools:2\n");
    }),
    ("a network with no image", |l| {
        write(l, "x/command", "true\n");
        write(l, "x/network", "open\n");
    }),
    ("an unknown network", |l| {
        write(l, "x/command", "true\n");
        write(l, "x/image", "tools:1\n");
        write(l, "x/network", "host\n");
    }),
];

#[test]
fn a_bad_list_stops_the_run_before_the_first_check() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    assert!(local.record().exists(), "no record of a good start");
    let sent = local.flow.data("statuses");
    let list = local.list();
    // With no list, the run stops too.
    fs::remove_dir_all(&list).unwrap();
    local.ask();
    local.stop("show_github_checks");
    assert!(!local.record().exists(), "a record with no list");
    for (name, make) in BAD_LISTS {
        make(&list);
        if name != "no check" {
            local.check("0", "echo x >> DATA/ran\n");
        }
        local.ask();
        let status = local.flow.run.state.at.as_deref();
        assert_eq!(status, Some("show_github_checks"), "{name}");
        local.stop("show_github_checks");
        assert_eq!(local.flow.data("ran"), "", "{name}");
        assert_eq!(local.flow.data("statuses"), sent, "{name}");
        assert!(!local.record().exists(), "{name}");
        fs::remove_dir_all(&list).unwrap();
    }
}

/// Runs two checks that do not end, and examines what the time limit does.
/// Each check gets 3650 seconds of the simulated clock. The wait for Docker
/// adds 50 seconds at the maximum.
fn the_limit_ends_two_checks(local: &mut Local) {
    let command = "i=0; while [ $i -lt 90000 ]; do echo x >> DATA/beat || exit 1; /bin/sleep 0.02; i=$((i + 1)); done\n";
    local.linux("linux", command);
    local.check("macos", command);
    local.flow.put("fast", "");
    local.repaired();
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 2 bad,"), "{note}");
    assert!(note.contains("time limit"), "{note}");
    let time = clock(&local.flow);
    assert!((7300..7400).contains(&time), "{time}");
    local.no_beat();
    // One removal comes before the start, and one comes at the limit.
    let ends = local.flow.data("ends");
    assert!(ends.lines().count() >= 2, "{ends}");
}

#[test]
fn the_time_limit_ends_a_check() {
    let mut local = Local::new(LOCAL);
    the_limit_ends_two_checks(&mut local);
}

/// Here `docker version` is always slow, as on a busy computer.
#[test]
fn a_slow_docker_does_not_change_the_time_limit() {
    let mut local = Local::new(LOCAL);
    local.flow.put("docker-slow", "");
    the_limit_ends_two_checks(&mut local);
}

#[test]
fn a_docker_that_never_answers_stops_the_run() {
    let mut local = Local::new(LOCAL);
    local.check("a", "echo x >> DATA/ran\n");
    local.linux("b", "echo x >> DATA/ran\n");
    local.flow.put("docker-hangs", "");
    local.ask();
    let error = local.stop("show_github_checks");
    assert!(error.contains("Docker does not answer"), "{error}");
    assert_eq!(local.flow.data("ran"), "", "a check ran");
    assert_eq!(local.flow.data("statuses"), "");
    // The limit is 60 seconds, and the next `sleep` of 5 seconds goes above it.
    assert_eq!(clock(&local.flow), 65);
}

#[test]
fn no_command_of_a_check_continues_after_its_end() {
    let mut local = Local::new(LOCAL);
    let command = "i=0; while [ $i -lt 90000 ]; do echo x >> DATA/beat || exit 1; /bin/sleep 0.02; i=$((i + 1)); done &
/bin/sleep 0.5
";
    local.check("test", command);
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    local.no_beat();
}

#[test]
fn the_log_keeps_the_end_of_a_long_output() {
    let mut local = Local::new(LOCAL);
    let command = "yes line | head -c 1500000\necho the-end\n";
    local.check("test", command);
    local.ask();
    local.question();
    let log = local.log("test");
    assert!(log.ends_with("the-end\n"), "no end of the output");
    let size = log.len();
    assert!((900_000..=1_000_000).contains(&size), "{size}");
}

#[test]
fn a_new_master_gets_the_checks_on_the_new_commit() {
    let mut local = Local::new(LOCAL);
    local.check("test", "git rev-parse HEAD >> DATA/ran\n");
    local.ask();
    local.question();
    let first = local.flow.pushed();
    local.flow.new_master("other.txt", "x\n");
    local.yes();
    local.merged();
    let last = local.flow.pushed();
    assert_ne!(first, last);
    assert_eq!(local.flow.data("ran"), format!("{first}\n{last}\n"));
    let sent = local.flow.data("statuses");
    let line = format!("{last} success test\n");
    assert!(sent.ends_with(&format!("{line}merge\n")), "{sent}");
}

#[test]
fn a_bad_check_of_the_new_commit_gives_a_new_question() {
    let mut local = Local::new(LOCAL);
    local.check("test", "[ ! -e other.txt ]\n");
    local.ask();
    local.question();
    local.flow.new_master("other.txt", "x\n");
    local.yes();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 1 bad,"), "{note}");
    let steps = local.flow.after_yes();
    let at = steps.iter().position(|s| s.0 == "wait_for_joined_checks");
    let at = at.expect("no check of the new commit");
    assert!(!steps[at].1, "{steps:?}");
    assert_eq!(steps[at + 1].0, "take_master", "{steps:?}");
    assert_eq!(local.flow.merge_calls(), 0);
}

#[test]
fn a_fault_in_the_checks_of_the_new_commit_stops_the_run() {
    let mut local = Local::new(LOCAL);
    local.linux("test", "true\n");
    local.ask();
    local.question();
    local.flow.new_master("other.txt", "x\n");
    local.flow.put("docker-off", "");
    local.yes();
    let error = local.stop("wait_for_joined_checks");
    assert!(error.contains("Docker"), "{error}");
}

#[test]
fn a_change_of_the_line_at_the_question_stops_the_merge() {
    // The question of `Flow` came with no line in the sheet.
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.yes();
    let error = local.stop("merge");
    assert!(error.contains("show_github_checks"), "{error}");
    assert!(error.contains("resume"), "{error}");
    // The person does what the note tells.
    local.ask();
    local.question();
    local.yes();
    local.merged();
}

#[test]
fn a_record_of_a_different_commit_stops_the_merge() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    let sha = local.flow.pushed();
    let text = fs::read_to_string(local.record()).unwrap();
    assert!(text.contains(&sha), "{text}");
    let other = "a".repeat(sha.len());
    fs::write(local.record(), text.replace(&sha, &other)).unwrap();
    local.yes();
    let error = local.stop("merge");
    assert!(error.contains("show_github_checks"), "{error}");
}

#[test]
fn a_new_check_after_the_question_stops_the_merge() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.ask();
    local.question();
    local.check("late", "true\n");
    local.yes();
    let error = local.stop("merge");
    assert!(error.contains("late"), "{error}");
}

#[test]
fn an_error_of_a_status_shows_in_the_question_and_stops_the_merge() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.flow.put("refuse-status", "HTTP 403: no access");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    let words = "GitHub did not get each result";
    assert!(note.contains(words), "{note}");
    local.yes();
    local.stop("merge");
    local.flow.remove("refuse-status");
    local.go();
    local.merged();
}

#[test]
fn with_a_merge_queue_the_run_stops() {
    let mut local = Local::new(LOCAL);
    local.check("test", "true\n");
    local.flow.put("queue", "");
    local.ask();
    local.question();
    local.yes();
    let error = local.stop("merge");
    assert!(error.contains("queue"), "{error}");
}

#[test]
fn a_second_start_makes_new_results() {
    let mut local = Local::new(LOCAL);
    local.check("test", "[ -e DATA/good ]\n");
    local.repaired();
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 0 good, 1 bad,"), "{note}");
    local.flow.put("good", "");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
    let sent = local.flow.data("statuses");
    let sha = local.flow.pushed();
    let want = format!("{sha} failure test\n{sha} success test\n");
    assert_eq!(sent, want);
    local.yes();
    local.merged();
}

#[test]
fn a_check_with_no_image_needs_the_line_about_tokens() {
    let mut local = Local::new("checks: local\n");
    local.check("test", "echo x >> DATA/ran\n");
    local.ask();
    let error = local.stop("show_github_checks");
    for word in ["macos_checks_let_worker_code_read_tokens", "token", "image"] {
        assert!(error.contains(word), "no {word}: {error}");
    }
    assert_eq!(local.flow.data("ran"), "", "the check ran");
}

#[test]
fn a_check_with_an_image_needs_no_line_about_tokens() {
    let mut local = Local::new("checks: local\n");
    local.linux("test", "true\n");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
}

#[test]
fn a_changed_check_after_the_question_stops_the_merge() {
    for (file, text) in [("command", "true # new\n"), ("image", "tools:2\n")] {
        let mut local = Local::new(LOCAL);
        let folder = local.linux("test", "true\n");
        local.ask();
        local.question();
        write(&folder, file, text);
        local.yes();
        let error = local.stop("merge");
        assert!(error.contains("test"), "{file}: {error}");
    }
}

#[test]
fn a_file_with_a_dot_is_not_a_part_of_the_list() {
    let mut local = Local::new(LOCAL);
    let folder = local.check("test", "true\n");
    write(&folder, ".DS_Store", "x");
    write(&local.list(), ".DS_Store", "x");
    local.ask();
    let note = local.question();
    assert!(note.contains("Checks: 1 good, 0 bad,"), "{note}");
}

#[test]
fn a_docker_that_cannot_start_the_check_stops_the_run() {
    let mut local = Local::new(LOCAL);
    local.linux("test", "true\n");
    local.flow.put("no-image", "");
    local.ask();
    let error = local.stop("show_github_checks");
    assert!(error.contains("image"), "{error}");
    assert_eq!(local.flow.data("statuses"), "");
    assert!(!local.record().exists(), "a record with no result");
}
