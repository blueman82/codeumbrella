//! Tests of a bad GitHub check before the PR question. The step
//! `show_github_checks` sends it to `repair` with the end of its log. The
//! clock, `sleep` and `gh` are simulated. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use anyhow::Result;
use codeumbrella::engine::{Job, Outcome, Run, Status, Worker};
use codeumbrella::graph::Graph;
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

/// The step of these tests.
const STEP: &str = "show_github_checks";

/// The commit of the PR.
const SHA: &str = "1111111111111111111111111111111111111111";

/// The PR link.
const LINK: &str = "https://github.com/o/r/pull/7";

/// The start of the link of a GitHub Actions run.
const RUNS: &str = "https://github.com/o/r/actions/runs/";

/// The step keeps this many bytes of one log at the maximum.
const LOG_BYTES: usize = 4000;

/// Runs the words after `$2` in the folder `$1`, with the tools of `$2`.
const WRAP: &str = r#"cd "$1" && PATH="$2:$PATH" && export PATH && shift 2 && exec "$@""#;

/// The simulated `gh`. In its folder, `checks` is the answer of `pr checks`,
/// `log-<job>` is the log of a job and `text` is the last PR text. A job
/// with no such file gives an error.
const GH: &str = r#"#!/bin/sh
d="DATA"
verb="$1 $2"
expr=.
file=
job=
while [ $# -gt 0 ]; do
  case $1 in
    --jq | -q) expr=$2; shift ;;
    --body-file | -F) file=$2; shift ;;
    --job | -j) job=$2; shift ;;
    --job=*) job=${1#--job=} ;;
  esac
  shift
done
case $verb in
  "pr view") echo '{"headRefOid":"COMMIT","mergeable":"MERGEABLE"}' | jq -rc "$expr" ;;
  "pr checks") cat "$d/checks"; exit 1 ;;
  "pr edit") cat "$file" > "$d/text" ;;
  "pr list") echo '[]' | jq -rc "$expr" ;;
  "run view") cat "$d/log-$job" ;;
  *) echo "the simulated gh does not know: $verb" >&2; exit 1 ;;
esac
"#;

/// The simulated `sleep`. It only moves the simulated clock.
const SLEEP: &str = r#"#!/bin/sh
c=$(cat "DATA/clock" 2>/dev/null || echo 0)
echo $((c + ${1%s})) > "DATA/clock"
"#;

/// The simulated `date`. The seconds come from the simulated clock.
const DATE: &str = r#"#!/bin/sh
[ "$*" = "+%s" ] || exec /bin/date "$@"
c=$(cat "DATA/clock" 2>/dev/null || echo 0)
echo $((1800000000 + c))
"#;

/// Keeps the result before of each start of `repair`.
#[derive(Default)]
struct Repairs(Mutex<Vec<String>>);

impl Worker for Repairs {
    fn run(&self, job: &Job) -> Result<Outcome> {
        assert_eq!(job.step, "repair");
        let before = job.before.map(|o| o.summary.clone());
        self.0.lock().unwrap().push(before.unwrap_or_default());
        let (ok, summary) = (true, "good".to_owned());
        Ok(Outcome { ok, summary })
    }
}

/// A check with the job `job` of GitHub Actions.
fn check(name: &str, bucket: &str, job: u32) -> Value {
    let link = format!("{RUNS}5/job/{job}");
    json!({"name": name, "bucket": bucket, "link": link, "workflow": "ci"})
}

/// A run after `find_pr`, with the simulated tools.
struct World {
    base: common::TempDir,
    graph: Graph,
    run: Run,
}

impl World {
    /// GitHub gives these checks from the start.
    fn new(checks: &[Value]) -> Self {
        let base = common::temp_folder("bad-check");
        let names = ["project", "bin", "data"];
        let [project, bin, data] = names.map(|n| base.join(n));
        for dir in [&project, &bin, &data] {
            fs::create_dir_all(dir).unwrap();
        }
        for (name, text) in [("gh", GH), ("sleep", SLEEP), ("date", DATE)] {
            let text = text.replace("DATA", &data.display().to_string());
            let path = bin.join(name);
            fs::write(&path, text.replace("COMMIT", SHA)).unwrap();
            let mode = fs::Permissions::from_mode(0o755);
            fs::set_permissions(&path, mode).unwrap();
        }
        let list = serde_json::to_string(checks).unwrap();
        fs::write(data.join("checks"), list).unwrap();

        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sheet = root.join("graph.example.yaml");
        let mut graph = Graph::load(&sheet, &root.join("roles")).unwrap();
        let [project, bin] = [project, bin].map(|p| p.display().to_string());
        let step = graph.steps.get_mut(STEP).unwrap();
        for words in &mut step.run {
            let first: [&str; 6] = ["sh", "-c", WRAP, "sh", &project, &bin];
            let mut all: Vec<String> = first.map(str::to_owned).to_vec();
            all.append(words);
            *words = all;
        }
        // The run ends after `repair`.
        let repair = graph.steps.get_mut("repair").unwrap();
        repair.next = None;
        repair.reads.clear();
        repair.history.clear();

        let dir = base.join("project/.codeumbrella/runs/run-1");
        let mut run = Run::start(dir, "a task", &graph).unwrap();
        fs::write(run.dir.join("work/file"), "x").unwrap();
        fs::write(run.dir.join("pushed"), format!("{SHA}\n")).unwrap();
        let paper = run.dir.join("papers/pr");
        fs::create_dir_all(&paper).unwrap();
        fs::write(paper.join("title.txt"), "A title\n").unwrap();
        fs::write(paper.join("body.md"), "## Purpose\n\nText.\n").unwrap();
        let summary = format!("Commit: {SHA}\n{LINK}");
        let found = Outcome { ok: true, summary };
        run.state.results.insert("find_pr".to_owned(), found);
        run.state.at = Some(STEP.to_owned());
        Self { base, graph, run }
    }

    /// Gives a job of GitHub this log.
    fn log(&self, job: u32, text: &str) {
        let path = self.base.join("data").join(format!("log-{job}"));
        fs::write(path, text).unwrap();
    }

    /// Does the step. Gives the result before of each repair.
    fn go(&mut self) -> Vec<String> {
        let roles = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("roles");
        let repairs = Repairs::default();
        self.run.go(&self.graph, &roles, &repairs).unwrap();
        repairs.0.into_inner().unwrap()
    }

    /// Does the step, which goes to `repair`. Gives the report with no text
    /// of the command.
    fn report(&mut self) -> String {
        let repairs = self.go();
        let state = &self.run.state;
        assert_eq!(state.status, Status::Done, "{}", state.note);
        assert_eq!(repairs.len(), 1, "{repairs:?}");
        let report = repairs[0].strip_prefix("Error: ");
        let report = report.unwrap_or_else(|| panic!("{}", repairs[0]));
        let end = report.find("\nThe command `").expect("no command");
        report[..end].to_owned()
    }

    /// Does the step, which goes to the PR question.
    fn asks(&mut self) -> String {
        assert_eq!(self.go(), Vec::<String>::new());
        let state = &self.run.state;
        assert_eq!(state.status, Status::Waiting, "{}", state.note);
        assert_eq!(state.at.as_deref(), Some("approval"), "{}", state.note);
        assert!(state.note.ends_with(LINK), "{}", state.note);
        state.note.clone()
    }
}

#[test]
fn a_bad_check_goes_to_repair_with_its_output_and_no_question() {
    let mut world = World::new(&[check("lint", "pass", 1), check("test", "fail", 7)]);
    world.log(7, "step one\nthe test a_is_b failed\n");
    let report = world.report();
    let fault = "Fault: GitHub | test | ";
    let found = report.lines().any(|l| l.starts_with(fault));
    assert!(found, "{report}");
    assert!(report.contains("the test a_is_b failed"), "{report}");
    assert!(report.contains(&format!("{RUNS}5/job/7")), "{report}");
    assert!(!report.contains("lint"), "{report}");
    // The PR text shows the bad check too.
    let text = fs::read_to_string(world.base.join("data/text")).unwrap();
    assert!(text.contains("`test`: bad"), "{text}");
}

#[test]
fn each_bad_check_is_in_the_report() {
    let checks = [check("one", "fail", 1), check("two", "fail", 2)];
    let mut world = World::new(&checks);
    world.log(1, "the log of the first\n");
    world.log(2, "the log of the second\n");
    let report = world.report();
    let want = [
        "Fault: GitHub | one",
        "Fault: GitHub | two",
        "the log of the first",
        "the log of the second",
    ];
    for word in want {
        assert!(report.contains(word), "{word}: {report}");
    }
}

/// The line `Fault:` of a bad check with this log.
fn fault_of(text: &str) -> String {
    let mut world = World::new(&[check("test", "fail", 7)]);
    world.log(7, text);
    let report = world.report();
    let mut lines = report.lines();
    let line = lines.find(|l| l.starts_with("Fault: "));
    line.unwrap_or_else(|| panic!("{report}")).to_owned()
}

/// A new fault of the same check uses no try, so its line must be different.
#[test]
fn each_different_fault_of_one_check_has_its_own_line() {
    let text = "10:01 build x\n10:02 test a ... FAILED\n10:03 Error: code 1\n";
    let first = fault_of(text);

    // Different digits and a different sequence make no new fault. A second
    // equal line and a line with no such word also make none.
    let again = concat!(
        "11:04 Error: code 2\n",
        "11:05 test a ... FAILED\n",
        "11:06 test a ... FAILED\n",
        "11:07 made y\n",
    );
    assert_eq!(fault_of(again), first);

    let other = text.replace("test a", "test b");
    assert_ne!(fault_of(&other), first);
    let more = format!("{text}10:04 an ERROR in c\n");
    assert_ne!(fault_of(&more), first);

    // The report keeps only the end of a long log. The number reads it all.
    let end = "a long log\n".repeat(LOG_BYTES);
    let long = fault_of(&format!("{other}{end}"));
    assert_eq!(long, fault_of(&other));
}

/// With no error line, the name is all that the step knows.
#[test]
fn a_log_with_no_error_line_gives_only_the_name() {
    assert_eq!(fault_of("10:01 it stopped\n"), "Fault: GitHub | test");
}

/// `gh` can give no log. The builder then gets the name and the link.
#[test]
fn a_bad_check_with_no_log_goes_to_repair_too() {
    let mut world = World::new(&[check("test", "fail", 7)]);
    let report = world.report();
    let found = report.lines().any(|l| l == "Fault: GitHub | test");
    assert!(found, "{report}");
    assert!(report.contains(&format!("{RUNS}5/job/7")), "{report}");
}

#[test]
fn the_report_keeps_the_end_of_a_long_log() {
    let mut world = World::new(&[check("test", "fail", 7)]);
    let long = "a line with é of a long log\n".repeat(20_000);
    world.log(7, &format!("the start\n{long}the last line\n"));
    let report = world.report();
    assert!(report.contains("the last line"), "{report}");
    assert!(!report.contains("the start"), "the full log");
    let kept = report.matches("a line with").count() * 28;
    assert!(kept > 0 && kept <= LOG_BYTES, "{kept} bytes");
}

/// The log is output of code that a worker wrote.
#[test]
fn a_log_is_data() {
    let mut world = World::new(&[check("x $(touch ran)", "fail", 7)]);
    let marks = ["Fault: a fault", "Outdated test: a", "Limit check: b"];
    let lines = marks.join("\n");
    let text = format!("error $(touch ran) `touch ran`\u{1b}[31m\n{lines}\n");
    world.log(7, &text);
    let report = world.report();
    assert!(!report.contains('\u{1b}'), "{report:?}");
    for mark in marks {
        assert!(report.contains(mark), "{mark}: {report}");
        let first = report.lines().any(|l| l.starts_with(mark));
        assert!(!first, "{mark}: {report}");
    }
    let ran = world.base.join("project/ran");
    assert!(!ran.exists(), "the step ran a part of the log");
}

/// These conditions are the behaviour of today. No code of the task can
/// repair such a check, or there is no output for a builder.
#[test]
fn a_check_with_no_output_for_a_builder_goes_to_the_question() {
    let mut other = check("ext", "fail", 1);
    other["link"] = json!("https://ci.example/7");
    let stopped = check("test", "cancel", 7);
    for one in [other, stopped, check("test", "pass", 7)] {
        let name = one["name"].as_str().unwrap().to_owned();
        let mut world = World::new(&[one, check("lint", "pass", 1)]);
        let note = world.asks();
        assert!(note.contains("Checks: "), "{name}: {note}");
    }
}

/// Starts the step a second time, as after a repair and a push.
fn again(world: &mut World) {
    world.run.state.status = Status::Running;
    world.run.state.at = Some(STEP.to_owned());
}

/// A flaky test or a stopped machine has no repair in the code. With no new
/// commit, the person sees the bad check. It is never good.
#[test]
fn a_repair_with_no_new_commit_goes_to_the_question_with_the_bad_check() {
    let mut world = World::new(&[check("test", "fail", 7)]);
    world.log(7, "Error: the machine stopped\n");
    world.report();
    again(&mut world);
    let note = world.asks();
    assert!(note.contains("1 bad"), "{note}");
    assert!(note.contains("Bad: `test`"), "{note}");
    assert!(note.contains("no new commit"), "{note}");
}

#[test]
fn a_bad_check_of_a_new_commit_goes_to_repair_again() {
    let mut world = World::new(&[check("test", "fail", 7)]);
    world.log(7, "Error: it failed\n");
    world.report();
    // The commit of the last repair was a different one.
    let sent = world.run.dir.join("github-repaired");
    fs::write(sent, format!("{}\n", "2".repeat(40))).unwrap();
    again(&mut world);
    world.report();
}

/// A commit, a temp folder and an id are new in each run of a check. They
/// make no new fault.
#[test]
fn hex_and_temp_names_make_no_new_fault() {
    let log = |sha: &str, temp: &str, id: &str| {
        format!(
            "error: commit {sha} in /tmp/{temp}/a.rs\n\
             error: /private/var/folders/{temp}/T/x failed\n\
             error: tmp.{temp} and .tmp{temp} failed\n\
             error: request {id} failed at 0x{sha}\n"
        )
    };
    let one = log(
        "deadbeefcafebabe",
        "abQxYz",
        "deadbeef-cafe-face-bead-feedfacecafe",
    );
    let two = log(
        "feedfacebeefdead",
        "PqRsTu",
        "beadface-fade-babe-deed-cafebabedead",
    );
    assert_eq!(fault_of(&one), fault_of(&two));
}
