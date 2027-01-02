//! The supervisor: it does the sheet one step at a time and keeps the notebook.

use crate::graph::{AskPerson, Busy, Checks, Graph, Kind, Provider, Step};
use crate::{claude, codex, log};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Read as _, Seek as _, Write as _};
use std::iter::successors;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{env, fmt::Write as _, fs, path::Component, path::Path, path::PathBuf, slice, thread};

/// The stop note for a worker folder that is empty or not there.
const EMPTY: &str = "the work folder is empty or not there. The sheet is from before version 0.1.2. Run `codeumbrella init --update` and start a new run";

/// The start of the line of the inspector for the result "start again".
const AGAIN: &str = "Start again:";

/// The start of the line of the inspector for the result "new task".
const NEW_TASK: &str = "New task:";

/// The start of the line of the inspector for the result "for the person".
const PERSON: &str = "For the person:";

/// The stop note for a paper that changed. `status` looks for this text.
pub const CHANGED: &str = "not as its writer left it";

/// The name of the heartbeat file in the run folder.
pub const ALIVE: &str = "alive";

/// The mode of a link in a tree of `git`.
const LINK: &str = "120000";

/// The mode of a submodule in a tree of `git`.
const SUBMODULE: &str = "160000";

/// The words before the result of the step before, in the note of a question.
pub const RESULT_BEFORE: &str = "Result before:";

/// The first line of a task has this many characters in a question note.
const TASK_CHARS: usize = 80;

/// The stop note keeps this many characters of the last summary of a step.
const LAST_CHARS: usize = 300;

/// A note shows this many characters of a marked command.
const COMMAND_CHARS: usize = 100;

/// Exit codes of a shell that could not start a command, or of a kill signal.
const SHELL_CODES: [i64; 3] = [126, 127, 137];

/// The mark at the start of each test command of the checker.
const MARK: &str = ": test_command; ";

/// Texts of a marked command that can hide the exit code of the tests.
const SIGNS: [&str; 10] = ["|", ";", "$?", "$(", "<(", ">(", "`", "$'", "\n", "\r"];

/// The sentences of a line with a fault in the command of the checker.
const FAULT: &str = "Next: run the step again. At a stop, run `codeumbrella resume` only after the person says yes. The fault is in the command of the checker, not in the tests. No change of the code repairs it. In the new try, the checker follows its rules page `roles/checker.md`.";

/// The sentence of a line with a fault in the tests.
const ERRORS: &str = "The `trace` of the step has the errors.";

/// The role that gets the hook and the check of its test run.
const BUILDER: &str = "builder";

/// The exit status of `test-cover` for a no. A different status is an error.
const SAYS_NO: i32 = 3;

/// The exit status of `test-cover` for a bad command that names no target.
const NO_TARGET: i32 = 4;

/// The start of the cause when `test-cover` did not work.
const BROKEN: &str = "The script `.codeumbrella/test-cover` did not work, so it cannot count the runs. Repair or remove it.";

/// The hook command of the builder. It is one fixed text for each task and
/// each run. It always ends with exit code 0, so a fault stops no worker.
pub(crate) const HOOK: &str = r#""$CODEUMBRELLA_BIN" hook 2>/dev/null; exit 0"#;

/// The environment value with the path of this command, for `HOOK`.
const HOOK_BIN: &str = "CODEUMBRELLA_BIN";

/// The environment value with the path of the `trace` file of the try. The
/// hook files have the same path with a different end.
const HOOK_TRACE: &str = "CODEUMBRELLA_TRACE";

/// The environment value with the end of the total time, in Unix seconds.
const HOOK_END: &str = "CODEUMBRELLA_END";

/// The environment value with the seconds of the last part of the total time.
const HOOK_LAST: &str = "CODEUMBRELLA_LAST";

/// The environment value with the version of this command, for each command of
/// the sheet.
const VERSION_VALUE: &str = "CODEUMBRELLA_VERSION";

/// The environment value with the path of the sheet, for each command of it.
const SHEET_VALUE: &str = "CODEUMBRELLA_SHEET";

/// The environment value with the path of the role folder, for each command of
/// the sheet.
const ROLES_VALUE: &str = "CODEUMBRELLA_ROLES";

/// The name of the shell tool of a worker, in a hook input and in a `trace`.
pub(crate) const SHELL_TOOL: &str = "Bash";

/// The hook event before a tool call.
pub(crate) const BEFORE_TOOL: &str = "PreToolUse";

/// The hook event after a tool call.
pub(crate) const AFTER_TOOL: &str = "PostToolUse";

/// The hook event after a tool call of Claude that failed.
pub(crate) const AFTER_BAD_TOOL: &str = "PostToolUseFailure";

/// The hook event at the end of a Codex worker.
pub(crate) const AT_END: &str = "Stop";

/// The first pause in the wait for a worker.
pub const FIRST_PAUSE: Duration = Duration::from_millis(10);

/// The longest pause in the wait for a worker.
const LAST_PAUSE: Duration = Duration::from_millis(500);

/// The sign: a file of a run folder. It is there while a step or a fan part
/// waits. The wait is for the position of `one_at_a_time` or for the load. The
/// file has one line for each wait.
pub const WAITS: &str = "waits_for_position";

/// The new text of the sign, before the rename.
const NEW_WAITS: &str = "waits_for_position.new";

/// The longest pause between two reads of the load.
const LOAD_PAUSE: Duration = Duration::from_secs(5);

/// The time limit of one read of the load.
pub const READ_LIMIT: Duration = Duration::from_secs(5);

/// This many bad reads one after the other end a wait for the load.
const BAD_READS: u32 = 3;

/// The `sysctl` for a `PATH` that has none.
const SYSCTL: &str = "/usr/sbin/sysctl";

/// The limit in total of a worker is this count of its limit with no output.
const TOTAL_LIMITS: u32 = 3;

/// The time limit in seconds that the tool has for one hook.
pub(crate) const HOOK_SECONDS: u64 = 20;

/// The hook ends itself after this time.
const HOOK_LIMIT: Duration = Duration::from_secs(10);

/// The time limit for the git command of `work_print`. It is
/// shorter than `HOOK_LIMIT`, so the hook ends git before it ends itself.
const GIT_LIMIT: Duration = Duration::from_secs(8);

/// The end of the hook file with the `Guard` of the try.
const GUARD_FILE: &str = "guard.json";

/// The end of the hook file with one `Record` for each marked command.
const RUNS_FILE: &str = "runs.jsonl";

/// The end of the hook file with one line for each error of the worker.
const ERRORS_FILE: &str = "errors.jsonl";

/// The end of the hook file that records the time warning of the try.
const TIME_FILE: &str = "time_warning";

/// The end of the hook file with one line for each refusal.
const REFUSED_FILE: &str = "refused";

/// The hook refuses a good result this many times in one try.
const MAX_REFUSED: usize = 3;

/// Each time that the same error came this many times, a warning comes.
const SAME_ERRORS: usize = 3;

/// A warning shows this many characters of the error.
const ERROR_CHARS: usize = 200;

/// The status text shows this many characters of a note or of a cause. The
/// note of a Done run takes this many of the file `done-note`.
pub const NOTE_CHARS: usize = 300;

/// This many stops of a part at the maximum time limit count as its run.
const MAX_STOPS: usize = 2;

/// The two questions of a run that the rule of a goal or machine checks can
/// answer.
const TESTS: &str = "look_at_tests";
const APPROVAL: &str = "approval";

/// The step with the question about the list of a goal.
pub const LIST: &str = "look_at_tasks";

/// The maximum number of new attacks before one question, in a run of a goal
/// or with machine checks for the tests question.
const MAX_ATTACKS: u32 = 3;

/// The maximum number of yeses of the rule of a goal, or of answers of the
/// machine checks, for one question.
const MAX_YES: u32 = 3;

/// What one call of `Run::step` gives back.
enum Did {
    /// The step ended with this result.
    Result(Outcome),
    /// The run waits for the person.
    Waits,
    /// A problem stopped the run. The text is the stop note.
    Stop(String),
    /// The run goes to this step with no result.
    Goes(String),
}

/// For each paper, the fingerprint of each of its files.
type Seen = BTreeMap<String, BTreeMap<String, u64>>;

/// What one step gives back.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Outcome {
    /// `true` if the step worked. For a check: the work agrees with the tests.
    pub ok: bool,
    /// A short text about the result.
    pub summary: String,
}

/// The work for one worker.
#[derive(Debug)]
pub struct Job<'a> {
    /// The task of the run.
    pub task: &'a str,
    /// The name of the step.
    pub step: &'a str,
    /// The words of the STE checker command, from the sheet.
    pub ste: &'a [String],
    /// The rules page of the role.
    pub rules: &'a Path,
    /// The folder of the run. The papers are in `papers/` in this folder.
    pub dir: &'a Path,
    /// The papers that the worker reads.
    pub reads: &'a [String],
    /// The papers that the worker writes.
    pub writes: &'a [String],
    /// The provider of the step. A checked sheet always sets it.
    pub provider: Option<Provider>,
    /// The model of the step. A checked sheet always sets it.
    pub model: Option<&'a str>,
    /// The effort of the step. A checked sheet always sets it.
    pub effort: Option<&'a str>,
    /// The result of the step before this one.
    pub before: Option<&'a Outcome>,
    /// One line for each paper that changed since the last run of this step.
    pub changed: &'a [String],
}

/// A provider that can do a worker step, such as Claude or Codex.
pub trait Worker: Sync {
    /// Does one step and gives back its result.
    ///
    /// # Errors
    /// Gives an error if the provider does not start, does not end in time, or
    /// gives no result.
    fn run(&self, job: &Job) -> Result<Outcome>;

    /// Does one step, and gives its result and the numbers of its worker.
    /// The default gives no numbers.
    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        (self.run(job), Numbers::default())
    }

    /// Does the task runs of the goal run `run`. A bad result has the note of
    /// the tasks that are not complete.
    ///
    /// # Errors
    /// Gives an error if it cannot do the task runs.
    fn tasks(&self, run: &mut Run, _graph: &Graph) -> Result<Outcome> {
        bail!("no task run can start for {}", run.dir.display())
    }

    /// Writes the page of the goal of the run `run`, and gives its path. `None` tells
    /// that there is no page. The default writes none.
    fn page(&self, _run: &Run, _graph: &Graph) -> Option<PathBuf> {
        None
    }
}

/// The numbers of one worker. A number is there only if the provider gives it.
#[derive(Debug, Default, Clone)]
pub struct Numbers {
    /// The time of the worker, from the start of its command to its end.
    pub seconds: Option<f64>,
    /// The cost that the provider wrote.
    pub dollars: Option<f64>,
    /// The number of turns of the worker.
    pub turns: Option<u64>,
    /// The model of the worker.
    pub model: Option<String>,
    /// The tokens that went into the model.
    pub tokens_in: Option<u64>,
    /// The tokens that came out of the model.
    pub tokens_out: Option<u64>,
    /// The shell commands of the `trace`. `None`: the worker gave no `trace` data.
    pub shells: Option<Vec<Shell>>,
}

/// One shell command of a worker, from its `trace`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shell {
    /// The text of the command.
    pub command: String,
    /// The exit code. `None`: the `trace` has no exit code for it.
    pub exit: Option<i64>,
    /// What the provider found that the exit code does not tell, if anything.
    pub hidden: Option<Hidden>,
}

/// What the provider found in a shell command: a failure behind a pipe, or a
/// stop at a time limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidden {
    /// Tests failed.
    Tests,
    /// A different command failed.
    Other,
    /// The provider stopped the command at a time limit.
    Stopped,
}

/// One act of a worker that the check of the builder uses, from its `trace`.
pub(crate) enum Act {
    /// A change of a file.
    Edit,
    /// A shell command.
    Run {
        /// The command.
        shell: Shell,
        /// The id of the tool use, if the hook gets the same id.
        id: Option<String>,
        /// Tells if the tool stopped the command at a time limit.
        stop: Stop,
    },
}

impl Act {
    /// The shell command of the act.
    pub(crate) fn shell(self) -> Option<Shell> {
        match self {
            Self::Edit => None,
            Self::Run { shell, .. } => Some(shell),
        }
    }
}

/// Tells if the tool stopped a shell command at a time limit.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stop {
    /// The tool did not stop it, or the `trace` does not show it.
    No,
    /// The tool stopped it at the maximum time limit.
    AtMaximum,
    /// The tool stopped it at a different time limit.
    Other,
}

/// What the check of the builder knows from before the start of the worker.
/// The hook reads the same facts from a file.
#[derive(Serialize, Deserialize)]
struct Guard {
    /// The text of the line `Test command:`.
    test: String,
    /// The fingerprint of the work files. `None`: there was no fingerprint.
    before: Option<u64>,
    /// `true` if an earlier try can have edits with no good test run.
    untested: bool,
    /// The `trace` file of the try.
    #[serde(skip)]
    trace: PathBuf,
}

/// The line of the hook about one marked command.
#[derive(Serialize, Deserialize)]
struct Record {
    /// The id of the tool use.
    id: Option<String>,
    /// The full text of the command.
    command: String,
    /// The fingerprint of the work files after the command, if there is one.
    print: Option<u64>,
}

/// One marked command after the last edit of the builder.
struct Marked<'a> {
    /// The text after the mark.
    text: &'a str,
    /// The words of each part of the text.
    words: Vec<Vec<&'a str>>,
    /// The parts of the test command that it runs, by number.
    runs: Vec<usize>,
    /// What the command tells about the tests.
    end: End,
    /// `true`: the command ended with a bad exit code.
    failed: bool,
}

/// What a marked command of the builder tells about the tests.
#[derive(PartialEq, Eq)]
enum End {
    /// The exit code is 0.
    Good,
    /// The tool found bad tests behind a pipe.
    FailedTests,
    /// The command can hide its exit code.
    Hidden,
    /// A stop at the maximum time limit.
    MaximumStop,
    /// A different stop, or no exit code.
    Stop,
    /// A bad exit code.
    Bad(i64),
}

/// What one worker gave back for its step.
struct Worked {
    /// The result, after the check of the exit codes.
    result: Result<Outcome>,
    /// The numbers of the worker.
    numbers: Numbers,
    /// The time that a fan part waited before its worker.
    waited: Duration,
    /// `true` if the worker said good. The check of the exit codes can then
    /// make the result bad.
    said_good: bool,
    /// The new value of `State::untested`. `None`: the worker has no `Guard`.
    untested: Option<bool>,
}

impl Worked {
    /// A step that gave no result and has no numbers.
    fn broke(error: anyhow::Error) -> Self {
        Self {
            result: Err(error),
            numbers: Numbers::default(),
            waited: Duration::ZERO,
            said_good: false,
            untested: None,
        }
    }
}

/// The total of the numbers of the workers of a run.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Total {
    /// The count of the workers that gave their time. Each try counts.
    pub workers: u64,
    /// The sum of the worker times.
    pub seconds: f64,
    /// The sum of the costs.
    pub dollars: f64,
    /// The sum of the tokens into the model.
    pub tokens_in: u64,
    /// The sum of the tokens out of the model.
    pub tokens_out: u64,
    /// The count of the workers that gave their time but no cost.
    pub no_cost: u64,
}

impl Total {
    /// Adds the numbers of one worker.
    pub fn add(&mut self, n: &Numbers) {
        if let Some(seconds) = n.seconds {
            self.workers += 1;
            self.seconds += seconds;
            self.no_cost += u64::from(n.dollars.is_none());
        }
        self.dollars += n.dollars.unwrap_or_default();
        self.tokens_in = self.tokens_in.saturating_add(n.tokens_in.unwrap_or(0));
        self.tokens_out = self.tokens_out.saturating_add(n.tokens_out.unwrap_or(0));
    }
}

/// Where a run is.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    /// The supervisor does steps.
    #[default]
    Running,
    /// The supervisor waits for an answer from the person.
    Waiting,
    /// All steps are complete.
    Done,
    /// A problem stopped the run. `resume` tries the same step again.
    Stopped,
}

/// The commit, the work files and the papers at one moment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mark {
    /// The commit of the work copy.
    head: String,
    /// The fingerprint of the work files.
    work: u64,
    /// The fingerprint of each paper.
    prints: BTreeMap<String, u64>,
}

/// The notebook of one run. The supervisor saves it after each step.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct State {
    /// The task of the run.
    pub task: String,
    /// Where the run is.
    pub status: Status,
    /// The step to do next. `None` when the run is complete.
    pub at: Option<String>,
    /// The question for the person, or the cause of a stop.
    pub note: String,
    /// The answer of the person, until a person step uses it.
    pub answer: Option<Outcome>,
    /// How many times the run did each step that has a maximum.
    pub tries: BTreeMap<String, u32>,
    /// The last result of each step.
    pub results: BTreeMap<String, Outcome>,
    /// The fingerprint of each paper when its writer ended.
    pub prints: BTreeMap<String, u64>,
    /// For each step, the files of the papers when its worker last gave a
    /// result. An older notebook has none.
    #[serde(default)]
    pub seen: BTreeMap<String, Seen>,
    /// The results of the fan parts, until the fan has its result. A new start
    /// of the fan uses them. An older notebook has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kept: BTreeMap<String, Outcome>,
    /// The bad fan parts of `kept` that get no second check. Each other bad
    /// part waits for its second check, also in an older notebook.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub no_second_check: BTreeSet<String>,
    /// The state of the work at the start of the fan of this moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fan_mark: Option<Mark>,
    /// The last results of a fan with `keep_if_only`, and their state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_fan: Option<(Mark, BTreeMap<String, Outcome>)>,
    /// The result of the last step that ended.
    pub last: Option<Outcome>,
    /// The start time of the step of this moment. An older notebook has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// The total of the numbers of the workers. An older notebook has none.
    #[serde(default)]
    pub total: Total,
    /// The count of the starts by the inspector. A yes of the person makes it 0.
    #[serde(default)]
    pub starts: u32,
    /// The line of the inspector for the person, from the last stop.
    #[serde(default)]
    pub inspector: String,
    /// `true`: the work copy can have edits of the builder with no good test
    /// run. An older notebook has none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untested: bool,
    /// `true`: the run divides a goal into tasks. An older notebook has none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_goal: bool,
    /// The id of the goal run. Only a task run of a goal has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    /// For a goal run, the task files of the yes, each with its fingerprint.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goal_tasks: BTreeMap<String, TaskPrint>,
    /// `true`: the goal run came to its task runs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conducting: bool,
    /// For a goal run, the tasks that have a live task command.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub goal_started: BTreeSet<String>,
    /// For a goal run, why the command of a task did not start it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goal_failed: BTreeMap<String, String>,
    /// For a goal run, the tasks whose command got a kill, with no new start.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub goal_killed: BTreeSet<String>,
    /// Why the rule gave no answer to the question of a task run.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub goal_cause: String,
    /// For each question of a task run, or of a run with machine checks, the
    /// work of its last answer.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goal_work: BTreeMap<String, String>,
    /// For each question, the count of the yeses of the rule of a goal or of
    /// the machine checks.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub goal_yes: BTreeMap<String, u32>,
    /// The count of the new attacks before the question of this moment.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub attacks: u32,
    /// The block `ask_person` of the sheet at the start of the run. An older
    /// notebook has none, so the person gets its questions.
    #[serde(default)]
    pub ask_person: AskPerson,
}

impl State {
    /// Tells if `text` is the text that the task file `name` of this goal run
    /// had at the yes.
    #[must_use]
    pub fn same_as_yes(&self, name: &str, text: &[u8]) -> bool {
        self.goal_tasks.get(name).is_some_and(|kept| match kept {
            TaskPrint::Sum(sum) => *sum == sha256(text),
            TaskPrint::Number(number) => *number == text_number(text),
        })
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)] // `serde` gives a reference.
fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The part of a question note that names the page of the goal.
#[must_use]
pub fn plan_part(page: &Path) -> String {
    format!("Plan: {} . ", page.display())
}

/// The name of the trial branch of the goal run `goal`.
#[must_use]
pub fn trial_branch(goal: &str) -> String {
    format!("codeumbrella/{goal}")
}

/// A `git` command in the folder `dir` that starts no hook and no
/// command of a config. It uses no network.
#[must_use]
pub fn walled_git(dir: &Path) -> Command {
    let mut git = Command::new("git");
    git.args([
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
    ]);
    git.env("GIT_ALLOW_PROTOCOL", "none").arg("-C").arg(dir);
    git
}

/// The fingerprint of the text of a task of a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskPrint {
    /// The SHA-256 sum, as 64 small hexadecimal characters.
    Sum(String),
    /// The number of an earlier version. It is not cryptographic.
    Number(u64),
}

/// The number that an earlier version kept for the text of a task.
fn text_number(text: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// The round constants of SHA-256.
const ROUNDS: [u32; 64] = [
    0x428a_2f98,
    0x7137_4491,
    0xb5c0_fbcf,
    0xe9b5_dba5,
    0x3956_c25b,
    0x59f1_11f1,
    0x923f_82a4,
    0xab1c_5ed5,
    0xd807_aa98,
    0x1283_5b01,
    0x2431_85be,
    0x550c_7dc3,
    0x72be_5d74,
    0x80de_b1fe,
    0x9bdc_06a7,
    0xc19b_f174,
    0xe49b_69c1,
    0xefbe_4786,
    0x0fc1_9dc6,
    0x240c_a1cc,
    0x2de9_2c6f,
    0x4a74_84aa,
    0x5cb0_a9dc,
    0x76f9_88da,
    0x983e_5152,
    0xa831_c66d,
    0xb003_27c8,
    0xbf59_7fc7,
    0xc6e0_0bf3,
    0xd5a7_9147,
    0x06ca_6351,
    0x1429_2967,
    0x27b7_0a85,
    0x2e1b_2138,
    0x4d2c_6dfc,
    0x5338_0d13,
    0x650a_7354,
    0x766a_0abb,
    0x81c2_c92e,
    0x9272_2c85,
    0xa2bf_e8a1,
    0xa81a_664b,
    0xc24b_8b70,
    0xc76c_51a3,
    0xd192_e819,
    0xd699_0624,
    0xf40e_3585,
    0x106a_a070,
    0x19a4_c116,
    0x1e37_6c08,
    0x2748_774c,
    0x34b0_bcb5,
    0x391c_0cb3,
    0x4ed8_aa4a,
    0x5b9c_ca4f,
    0x682e_6ff3,
    0x748f_82ee,
    0x78a5_636f,
    0x84c8_7814,
    0x8cc7_0208,
    0x90be_fffa,
    0xa450_6ceb,
    0xbef9_a3f7,
    0xc671_78f2,
];

/// The first hash value of SHA-256.
const FIRST_HASH: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

/// The count of bytes in one block of SHA-256.
const BLOCK: usize = 64;

/// The SHA-256 sum of `text` (FIPS 180-4), as 64 small hexadecimal characters.
/// The function keeps no secret, so it needs no constant time.
fn sha256(text: &[u8]) -> String {
    // The text, one bit, zero bytes and the count of the bits fill the blocks.
    // A computer holds no text whose count does not go into 64 bits.
    let bits = u64::try_from(text.len()).map_or(u64::MAX, |n| n.wrapping_mul(8));
    let count = bits.to_be_bytes();
    let mut data = text.to_vec();
    data.push(0x80);
    // A loop needs no sum or difference of the lengths of file data.
    while data.len() % BLOCK != const { BLOCK - size_of::<u64>() } {
        data.push(0);
    }
    data.extend(count);
    let mut hash = FIRST_HASH;
    for block in data.as_chunks::<BLOCK>().0 {
        compress(&mut hash, block);
    }
    hash.map(|part| format!("{part:08x}")).concat()
}

/// Adds one block to the hash value of SHA-256. The names `a` to
/// `h` are those of FIPS 180-4.
#[allow(clippy::many_single_char_names)]
fn compress(hash: &mut [u32; 8], block: &[u8; BLOCK]) {
    let mut schedule = [0u32; ROUNDS.len()];
    for (word, bytes) in schedule.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for i in 16..schedule.len() {
        let (early, late) = (schedule[i - 15], schedule[i - 2]);
        let low = early.rotate_right(7) ^ early.rotate_right(18) ^ (early >> 3);
        let high = late.rotate_right(17) ^ late.rotate_right(19) ^ (late >> 10);
        schedule[i] = schedule[i - 16]
            .wrapping_add(low)
            .wrapping_add(schedule[i - 7])
            .wrapping_add(high);
    }
    let mut state = *hash;
    for (&round, &word) in ROUNDS.iter().zip(&schedule) {
        let [a, b, c, d, e, f, g, h] = state;
        let mix_e = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let one = h
            .wrapping_add(mix_e)
            .wrapping_add(choice)
            .wrapping_add(round)
            .wrapping_add(word);
        let mix_a = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let two = mix_a.wrapping_add(majority);
        state = [one.wrapping_add(two), a, b, c, d.wrapping_add(one), e, f, g];
    }
    for (part, value) in hash.iter_mut().zip(state) {
        *part = part.wrapping_add(value);
    }
}

/// The lines of the goal text `task` that give an example: `E`, a number, and
/// `.` or `:`.
pub fn examples(task: &str) -> impl Iterator<Item = &str> {
    task.lines().map(str::trim_end).filter(|line| {
        let rest = line.strip_prefix('E').unwrap_or_default();
        let after = rest.trim_start_matches(|c: char| c.is_ascii_digit());
        after.len() < rest.len() && after.starts_with(['.', ':'])
    })
}

/// Tells if the command that started this command has the file `lock` of the
/// run folder `dir`.
#[must_use]
pub fn parent_has_lock(dir: &Path) -> bool {
    let text = fs::read_to_string(dir.join("lock")).unwrap_or_default();
    holder(&text) == Some(std::os::unix::process::parent_id())
}

/// The number of the command in `text`, the content of the file `lock`.
fn holder(text: &str) -> Option<u32> {
    text.lines().next().and_then(number)
}

/// Writes the instructions for one worker.
pub(crate) fn prompt(job: &Job) -> String {
    let run = job.dir.file_name().unwrap_or_default().to_string_lossy();
    let (task, step) = (job.task, job.step);
    let papers = job.dir.join("papers");
    let papers = papers.display();
    let mut text = format!(
        "Task: {task}\n\nYou do the step \"{step}\" of the run with the id {run}.\n\
         Each paper is a folder in {papers}.\n"
    );
    let _ = writeln!(text, "Papers that you read: {}", job.reads.join(", "));
    let _ = writeln!(text, "Papers that you write: {}", job.writes.join(", "));
    if let Some(before) = job.before {
        let (word, sum) = (if before.ok { "good" } else { "bad" }, &before.summary);
        let _ = writeln!(text, "Result of the step before ({word}): {sum}");
    }
    if !job.ste.is_empty() {
        let words = quoted(job.ste.iter().map(String::as_str));
        let _ = writeln!(text, "STE command: {words}");
    }
    for line in job.changed {
        let _ = writeln!(text, "{line}");
    }
    text.push_str("When you end, give ok and a short summary, as your rules page says.");
    text
}

/// The words as text for a shell, which reads each word as one word.
pub(crate) fn quoted<'a>(words: impl IntoIterator<Item = &'a str>) -> String {
    let quote = |w: &str| format!("'{}'", w.replace('\'', r"'\''"));
    let words: Vec<String> = words.into_iter().map(quote).collect();
    words.join(" ")
}

/// The fix for a bad project path.
const RENAME: &str = "Rename the folder or move the project.";

/// Gives back the project path as text for the settings of a role.
///
/// # Errors
/// Gives an error for a path that is not UTF-8 text. A path with a bad
/// character also gives an error. The bad characters are `"`, `\`, `{`, `}`,
/// `(`, `)`, `*`, `?`, `[`, `]` and each control character. No error has the
/// path itself.
pub fn settings_path(path: &Path) -> Result<&str> {
    let Some(text) = path.to_str() else {
        bail!("the project path is not UTF-8 text. {RENAME}");
    };
    // These characters can break the JSON text or get the run id. They can
    // also close a rule `Tool(...)` or make a rule apply to more files.
    if let Some(c) = text
        .chars()
        .find(|&c| c.is_control() || "\"\\{}()*?[]".contains(c))
    {
        bail!("the project path has a bad character: {c:?}. {RENAME}");
    }
    Ok(text)
}

/// The format of the result that each worker must give.
pub(crate) const SCHEMA: &str = r#"{"type":"object","properties":{"ok":{"type":"boolean"},"summary":{"type":"string"}},"required":["ok","summary"],"additionalProperties":false}"#;

/// The advice for a role file that is not there.
pub(crate) const INIT: &str = "Run `codeumbrella init --update`.";

/// Reads the rules page of a job, and the settings file of the role with the
/// ending `end`. Gives the page, the path of the settings file and its text.
pub(crate) fn role_files(rules: &Path, end: &str) -> Result<(String, PathBuf, String)> {
    let page = fs::read_to_string(rules)
        .with_context(|| format!("cannot read the rules page {}. {INIT}", rules.display()))?;
    let path = rules.with_extension(end);
    let settings = fs::read_to_string(&path)
        .with_context(|| format!("cannot read the settings {}. {INIT}", path.display()))?;
    Ok((page, path, settings))
}

/// Starts the worker `command` in the work copy, and waits until it ends. The
/// output goes into `trace` and the errors into `err`. The worker gets `text`
/// at its standard input. Gives the exit status and the time, as `wait` does.
pub(crate) fn run_worker(
    command: &mut Command,
    job: &Job,
    [trace, err]: [&Path; 2],
    text: &str,
    limit: Duration,
) -> Result<(ExitStatus, f64)> {
    let name = command.get_program().to_string_lossy().into_owned();
    let child = command
        // The worker does not get the GitHub token of the person.
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .envs(hook_env(job.rules, trace, limit))
        .current_dir(job.dir.join("work"))
        .stdout(fs::File::create(trace)?)
        .stderr(fs::File::create(err)?)
        .stdin(prompt_input(trace, text)?)
        .spawn()
        .with_context(|| format!("cannot start the {name} command"))?;
    wait(child, limit, trace, job.dir)
}

/// Opens the worker's standard input without using a command argument.
fn prompt_input(trace: &Path, text: &str) -> Result<fs::File> {
    let path = trace.with_extension("prompt.tmp");
    let mut input = fs::File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .context("cannot open the worker prompt")?;
    // Unlink the file before writing so a stop leaves no prompt file.
    fs::remove_file(&path).context("cannot unlink the worker prompt")?;
    input
        .write_all(text.as_bytes())
        .context("cannot write the worker prompt")?;
    input.rewind().context("cannot rewind the worker prompt")?;
    Ok(input)
}

/// The script of the paper hook. It is a part of the factory.
const PAPER_HOOK: &str = include_str!("../scripts/paper-hook");

/// The shell command of the paper hook. For the builder, the hook also checks
/// each `.md` file of the work copy.
pub(crate) fn paper_command(job: &Job, project: &Path, trace: &Path) -> String {
    let run = project.join(job.dir);
    let count = project.join(trace).with_extension("reports");
    let (project, run) = (project.to_string_lossy(), run.to_string_lossy());
    let (count, writes) = (count.to_string_lossy(), job.writes.join(","));
    let documents = if is_builder(job.rules) {
        "documents"
    } else {
        ""
    };
    let words = [PAPER_HOOK, &run, &count, &writes, documents].into_iter();
    format!(
        "cd {} && exec python3 -I -B -c {}",
        quoted([&*project]),
        quoted(words.chain(job.ste.iter().map(String::as_str)))
    )
}

/// `text` with no copy from `<tag id="…">` to `</tag id="…">` with the same
/// id. With no end mark, all text after the start goes. A line end takes the
/// position of each copy, so no sentence goes across it.
pub(crate) fn without_copies(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag} id=\""), format!("</{tag} id=\""));
    let (mut kept, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once(&open) {
        let id = after.split_once('"').map_or(after, |(id, _)| id);
        let end = format!("{close}{id}\">");
        kept.push_str(before);
        kept.push('\n');
        rest = after.split_once(&end).map_or("", |(_, rest)| rest);
    }
    kept.push_str(rest);
    kept
}

/// `text` with no part from `<tag>` to the last `</tag>`. A later `<tag>` with
/// no end mark goes too.
pub(crate) fn without_span(text: &str, tag: &str) -> String {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let Some((before, after)) = text.split_once(&open) else {
        return text.to_owned();
    };
    let after = after.rsplit_once(&close).map_or("", |a| a.1);
    let after = after.split_once(&open).map_or(after, |a| a.0);
    format!("{before}\n{after}")
}

/// A selection in a dialog on one line, with its question and the added words.
/// `selected` is a text, or a list of texts. Gives `None` for other values.
pub(crate) fn dialog_line(question: &str, selected: &Value, notes: Option<&str>) -> Option<String> {
    let selected = match selected {
        Value::Array(all) => all
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        one => one.as_str()?.to_owned(),
    };
    let mut line = format!("Question: {question} Selected: {selected}");
    if let Some(notes) = notes.filter(|n| !n.trim().is_empty()) {
        line = format!("{line} Notes: {notes}");
    }
    Some(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// A text of the person in a chat, with the time and the folder of its line.
#[derive(Debug)]
pub struct Said {
    /// The time as the chat has it.
    pub at: String,
    /// The folder of the chat at this line.
    pub folder: PathBuf,
    /// The words of the person.
    pub words: String,
}

/// A chat file, or a folder that is not readable with its cause.
pub type Chat = Result<PathBuf, (PathBuf, std::io::Error)>;

/// Adds each file of `dir` with the ending `ext` to `found`. With `top`, the
/// files are one folder below. A folder that is not readable gives an error.
pub(crate) fn list_files(dir: &Path, ext: &str, top: bool, found: &mut Vec<Chat>) {
    let paths = fs::read_dir(dir).and_then(Iterator::collect::<std::io::Result<Vec<_>>>);
    let mut paths = match paths {
        Ok(paths) => paths,
        Err(e) => return found.push(Err((dir.into(), e))),
    };
    paths.sort_by_key(fs::DirEntry::path);
    for path in paths.iter().map(fs::DirEntry::path) {
        if top && path.is_dir() {
            list_files(&path, ext, false, found);
        } else if !top && path.extension().is_some_and(|x| x == ext) {
            found.push(Ok(path));
        }
    }
}

/// The files with the ending `ext`, one folder below the folder `below` of a
/// settings folder of the person. That folder is the environment value
/// `value`, or `folder` in the home folder. An error names a folder that is not
/// readable.
pub(crate) fn person_files(value: &str, folder: &str, below: &str, ext: &str) -> Vec<Chat> {
    let own = env::var_os(value).filter(|v| !v.is_empty());
    let home = || env::home_dir().filter(|h| h.is_absolute());
    let root = own
        .map(PathBuf::from)
        .or_else(|| Some(home()?.join(folder)));
    let Some(root) = root else {
        let cause = std::io::Error::other("it is no full path");
        return vec![Err(("HOME".into(), cause))];
    };
    let mut found = Vec::new();
    list_files(&root.join(below), ext, true, &mut found);
    found
}

/// Who gave the answer `word` with the text `text`. A chat and Hollis name
/// themselves at the start of their text. The name gives no right.
fn giver(word: &str, text: &str) -> &'static str {
    let text = text.trim_start();
    // The word of the answer must be a full word.
    let starts = |start: String| {
        text.strip_prefix(&start)
            .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    };
    let chat = ["gave this", "gives this", "says"];
    let capital = if word == "yes" { "Yes" } else { "No" };
    if chat.iter().any(|v| starts(format!("The chat {v} {word}")))
        || text.starts_with(&format!("{capital}. Given by the chat"))
    {
        "A chat"
    } else if starts(format!("Hollis gave this {word}")) {
        "Hollis"
    } else {
        "The person"
    }
}

/// The JSON lines of a file of a run. A file that is not there has none.
fn json_lines(path: &Path) -> Vec<Value> {
    parsed_lines(&fs::read_to_string(path).unwrap_or_default())
}

/// The lines of `text` that are JSON. A different line does not count.
pub(crate) fn parsed_lines(text: &str) -> Vec<Value> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// The shell commands of a list of acts, in their sequence.
pub(crate) fn shells(acts: Vec<Act>) -> Vec<Shell> {
    acts.into_iter().filter_map(Act::shell).collect()
}

/// The first line of `text`, cut at `LAST_CHARS` characters.
fn one_line(text: &str) -> String {
    let first = text.lines().next().unwrap_or_default();
    first.chars().take(LAST_CHARS).collect()
}

/// The lock of one run: the file `lock` in the run folder. Only one command
/// can work on a run at a time. The lock goes when the command ends. Line 1 is
/// the number of the command, and line 2 is its start time, if `ps` gives it.
/// The command also holds a kernel lock on the file. So a different command
/// sees that it lives with no `ps`, and a child does not keep it.
#[derive(Debug)]
pub struct Lock(PathBuf, fs::File);

impl Lock {
    /// Takes the lock of the run in the folder `dir`.
    ///
    /// # Errors
    /// Gives an error if a different command has the lock, or if there is no
    /// such run folder.
    pub fn take(dir: &Path) -> Result<Self> {
        let start = start_time(std::process::id(), &SAME_FORMAT);
        Self::make(dir, start.as_deref())
    }

    /// Takes the lock as `take` does, with only the number and no use of `ps`.
    ///
    /// # Errors
    /// Gives the errors of `take`.
    pub fn take_with_number(dir: &Path) -> Result<Self> {
        Self::make(dir, None)
    }

    /// Makes the file `lock` with the number of this command and `start`. The
    /// text goes into a second file first, and `lock` is a hard link to it. So
    /// `lock` always has its full text, also after a full disk or a sudden stop.
    fn make(dir: &Path, start: Option<&str>) -> Result<Self> {
        let path = dir.join("lock");
        let id = std::process::id();
        let text = start.map_or_else(|| id.to_string(), |s| format!("{id}\n{}\n", s.trim()));
        let second = dir.join(format!("lock.{id}"));
        let made = link_text(&second, &path, &text);
        remove_or_print(&second);
        let made = made.map_err(|e| {
            let shown = path.display();
            if e.kind() != ErrorKind::AlreadyExists {
                return anyhow!("cannot make the lock file {shown}: {e}");
            }
            let words = "a different command works on this run. If not, remove the file";
            anyhow::Error::new(e).context(format!("{words} {shown}"))
        })?;
        Ok(Self(path, made))
    }

    /// Tells if a live command has the kernel lock on the file `lock` of the
    /// run folder `dir`. A leftover worker can get that lock. The lock does not
    /// count if the command with the number in the file is dead.
    #[must_use]
    pub fn is_held(dir: &Path) -> bool {
        // A shared lock: two commands that look do not see each other.
        let held = |file: fs::File| {
            if !matches!(file.try_lock_shared(), Err(fs::TryLockError::WouldBlock)) {
                return false;
            }
            // The number comes from the file that has the lock.
            let text = std::io::read_to_string(file).unwrap_or_default();
            !holder(&text).is_some_and(is_dead)
        };
        fs::File::open(dir.join("lock")).is_ok_and(held)
    }

    /// Gives the file `lock` of a dead command the name `lock.dead`. So its
    /// number stays as the proof for the lock of the run folder.
    ///
    /// # Errors
    /// Gives an error if the computer cannot change the name. A file that is
    /// not there is no error.
    pub fn set_aside(dir: &Path) -> Result<()> {
        let path = dir.join("lock");
        match fs::rename(&path, dir.join(DEAD_LOCK)) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                bail!("cannot rename {}: {e}", path.display())
            }
            _ => Ok(()),
        }
    }
}

/// The file that keeps the commands of a run apart while they look at it.
const COMMAND_LOCK: &str = "command.lock";

/// The file `lock` of a dead command, after the repair or `stop`.
const DEAD_LOCK: &str = "lock.dead";

/// The kernel lock on the file `command.lock` of a run folder. No worker can
/// open that file to read, so no leftover worker gets this lock. The end of the
/// value removes the file.
#[derive(Debug)]
pub struct CommandLock {
    dir: PathBuf,
    file: fs::File,
}

impl CommandLock {
    /// Locks the file `command.lock` of the run folder `dir`, with no wait.
    /// Gives `None` if a different command has the lock.
    ///
    /// # Errors
    /// Gives an error if the computer cannot make or lock the file.
    pub fn take(dir: &Path) -> Result<Option<Self>> {
        let path = dir.join(COMMAND_LOCK);
        let at = || format!("cannot lock the file {}", path.display());
        loop {
            // The mode comes with the new file, so no worker can read it first.
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).mode(0o200);
            let file = options.open(&path).with_context(at)?;
            match file.try_lock() {
                Ok(()) => {}
                Err(fs::TryLockError::WouldBlock) => return Ok(None),
                Err(fs::TryLockError::Error(e)) => return Err(e).with_context(at),
            }
            // The holder removes the file before it unlocks it. So the lock
            // counts only if the path still has this file.
            let own = file.metadata().with_context(at)?;
            match fs::metadata(&path) {
                Ok(now) if (now.dev(), now.ino()) == (own.dev(), own.ino()) => {
                    let dir = dir.to_path_buf();
                    return Ok(Some(Self { dir, file }));
                }
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(e).with_context(at),
                _ => {}
            }
        }
    }

    /// Waits until no command has the lock of `command.lock` in the run folder
    /// `dir`. It makes and removes no file.
    ///
    /// # Errors
    /// Gives an error if the computer cannot open or lock the file.
    pub fn wait(dir: &Path) -> Result<()> {
        let path = dir.join(COMMAND_LOCK);
        let at = || format!("cannot lock the file {}", path.display());
        let file = match fs::OpenOptions::new().write(true).open(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            file => file.with_context(at)?,
        };
        // The unlock also releases the copy that a child can have. (D138)
        file.lock().and_then(|()| file.unlock()).with_context(at)
    }

    /// Locks the run folder, with no wait. Gives `None` if that lock is not
    /// free and does not count, because the command of the run is dead.
    ///
    /// # Errors
    /// Gives `WouldBlock` if the lock of the run folder counts, and `Error` if
    /// the computer cannot lock the folder.
    pub fn folder(&self) -> std::result::Result<Option<FolderLock>, fs::TryLockError> {
        let folder = fs::File::open(&self.dir).map_err(fs::TryLockError::Error);
        match folder.and_then(FolderLock::take) {
            Ok(folder) => Ok(Some(folder)),
            Err(fs::TryLockError::WouldBlock) if dead_command(&self.dir) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl Drop for CommandLock {
    fn drop(&mut self) {
        // The name goes first, so no command takes a file that goes away.
        let path = self.dir.join(COMMAND_LOCK);
        remove_or_print(&path);
        if let Err(e) = self.file.unlock() {
            let line = format!("cannot unlock the file {}: {e}", path.display());
            log::warn(&line);
        }
    }
}

/// Tells if there is proof that the command of the run in `dir` is dead. Its
/// number is in `lock`, or with no such file in `lock.dead`.
fn dead_command(dir: &Path) -> bool {
    let text = match fs::read_to_string(dir.join("lock")) {
        Err(e) if e.kind() == ErrorKind::NotFound => fs::read_to_string(dir.join(DEAD_LOCK)),
        read => read,
    };
    text.is_ok_and(|text| holder(&text).is_some_and(is_dead))
}

/// Tells if the computer has no command with the number `id`. Each other
/// answer of `kill`, such as a refusal in a sandbox, is no proof.
fn is_dead(id: u32) -> bool {
    let mut kill = Command::new("kill");
    kill.args(["-0", &id.to_string()]).env("LC_ALL", "C");
    kill.output().is_ok_and(|out| {
        !out.status.success() && String::from_utf8_lossy(&out.stderr).contains("No such process")
    })
}

/// Writes `text` into the new file `second`, takes its kernel lock and makes
/// the hard link `path` to it. So `path` has that lock as long as it has its
/// name. The error is `AlreadyExists` only if `path` is there.
fn link_text(second: &Path, path: &Path, text: &str) -> std::io::Result<fs::File> {
    // A link of `path` to itself makes nothing. It tells that `path` is there,
    // also when a full disk does not take the second file.
    if let Err(e) = fs::hard_link(path, path)
        && e.kind() == ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    // After a sudden stop, an earlier `second` can be a second name of a
    // lock. So this command removes it and does not write into it.
    match fs::remove_file(second) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = fs::File::create_new(second)?;
    file.write_all(text.as_bytes())?;
    file.try_lock()?;
    fs::hard_link(second, path)?;
    Ok(file)
}

impl Drop for Lock {
    fn drop(&mut self) {
        // The lock goes last.
        if let Some(dir) = self.0.parent() {
            remove_alive(dir);
        }
        remove_or_print(&self.0);
        // After the name went. A child that did not start its command yet has
        // a copy of the open file. An unlock also releases that copy.
        if let Err(e) = self.1.unlock() {
            let line = format!("cannot unlock the lock file: {e}");
            log::warn(&line);
        }
    }
}

/// The lock on the open run folder, next to the file `lock`. It lasts until
/// this value goes, also if a child command has a copy of the open folder.
#[derive(Debug)]
pub struct FolderLock(fs::File);

impl FolderLock {
    /// Locks the open run folder `folder`, with no wait.
    ///
    /// # Errors
    /// Gives `WouldBlock` if a different command has the lock, and `Error` if
    /// the computer cannot lock the folder.
    pub fn take(folder: fs::File) -> std::result::Result<Self, fs::TryLockError> {
        folder.try_lock()?;
        Ok(Self(folder))
    }
}

impl Drop for FolderLock {
    fn drop(&mut self) {
        // A close is not sufficient. A child has a copy of the open folder
        // until it starts its command or ends. A copy keeps the lock. An
        // unlock releases the lock for all copies. After an error here, the
        // lock still goes when the last copy closes.
        if let Err(e) = self.0.unlock() {
            let line = format!("cannot unlock the run folder: {e}");
            log::warn(&line);
        }
    }
}

/// The settings of `ps` that give the same start time to each reader.
pub const SAME_FORMAT: [(&str, &str); 2] = [("TZ", "UTC"), ("LC_ALL", "C")];

/// The start time of the command `id`, from `ps` with the settings `env`.
/// `None`: `ps` cannot tell, as in a sandbox.
fn start_time(id: u32, env: &[(&str, &str)]) -> Option<String> {
    let mut ps = Command::new("ps");
    ps.args(["-o", "lstart=", "-p", &id.to_string()]);
    let out = ps.envs(env.iter().copied()).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    (out.status.success() && !text.trim().is_empty()).then_some(text)
}

/// Does `work`, which waits for the command `id`. During that time, the file
/// `worker.<number>` in the run folder `dir` holds the start time of the
/// command. So a later command can end it after a kill of the supervisor.
pub(crate) fn with_record<T>(id: u32, dir: &Path, work: impl FnOnce() -> T) -> T {
    let file = record_command(id, dir);
    let result = work();
    if let Some(file) = file {
        remove_or_print(&file);
    }
    result
}

/// Writes the record `worker.<number>` of the command `id` into the run folder
/// `dir`, and gives its path. With no start time, or with a write error, the
/// command works with no record.
#[must_use]
pub fn record_command(id: u32, dir: &Path) -> Option<PathBuf> {
    let file = dir.join(format!("worker.{id}"));
    // No start time is usual in a sandbox, so only the write error gets a line.
    let start = start_time(id, &[])?;
    let written = fs::write(&file, start).inspect_err(|e| {
        let line = format!("cannot write the record {}: {e}", file.display());
        log::warn(&line);
    });
    written.is_ok().then_some(file)
}

/// The trace file and the error file of the next try of the step `step` in
/// the run folder `dir`. A new try gets a new number.
pub(crate) fn try_files(dir: &Path, step: &str) -> (PathBuf, PathBuf) {
    let name = |n: u32, end: &str| dir.join(format!("{step}.{n}.{end}"));
    let n = (1..10_000)
        .find(|n| !name(*n, "trace.jsonl").exists())
        .unwrap_or(1);
    (name(n, "trace.jsonl"), name(n, "err.txt"))
}

/// Reads a text as a number larger than 0.
#[must_use]
pub fn number(text: &str) -> Option<u32> {
    text.trim().parse().ok().filter(|n| *n > 0)
}

/// The output of `ps` for one process or for the whole computer.
fn ps(columns: &str, pid: Option<u32>, canonical: bool) -> Result<String> {
    let selector = pid.map_or_else(|| "-A".to_owned(), |p| format!("-p{p}"));
    let mut command = Command::new("ps");
    command.args(["-o", columns, &selector]);
    command.envs(SAME_FORMAT.into_iter().filter(|_| canonical));
    let refused = "cannot inspect processes with ps. Run the command with no sandbox.";
    let out = command.output().context(refused)?;
    let absent = pid.is_some() && out.status.code() == Some(1) && out.stderr.is_empty();
    ensure!(out.status.success() || absent, "{refused}");
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Reads the state and a field of a live process. A zombie yields no field.
///
/// # Errors
/// Gives an error if `ps` does not work.
pub fn process(pid: u32, field: &str, canonical: bool) -> Result<(String, String)> {
    let text = ps(&format!("stat=,{field}="), Some(pid), canonical)?;
    let text = text.trim();
    let (state, value) = text.split_once(char::is_whitespace).unwrap_or_default();
    let gone = state.starts_with('Z');
    let value = if gone { "" } else { value.trim() };
    Ok((state.into(), value.into()))
}

fn signal(name: &str, pids: &[u32]) -> Result<()> {
    if !pids.is_empty() {
        let ids = pids.iter().map(u32::to_string);
        Command::new("kill").arg(name).args(ids).output()?;
    }
    Ok(())
}

/// Waits for the same process to go away, or to pause if requested.
fn wait_process(pid: u32, stamp: &str, end: Instant, pause: bool) -> Result<bool> {
    loop {
        let (state, start) = process(pid, "lstart", true)?;
        let same = !start.is_empty() && start.split_whitespace().eq(stamp.split_whitespace());
        if !same || pause && state.starts_with('T') {
            return Ok(same);
        }
        let time_left = Instant::now() < end;
        ensure!(time_left, "command tree {pid} did not end in 10 seconds");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Saves the identities of all descendants visible in this snapshot.
fn descendants(root: u32) -> Result<Vec<(u32, String)>> {
    let mut children = BTreeMap::<u32, Vec<_>>::new();
    for line in ps("pid=,ppid=,lstart=", None, true)?.lines() {
        let mut fields = line.split_whitespace();
        let mut next_number = || fields.next().and_then(number);
        if let (Some(pid), Some(parent)) = (next_number(), next_number()) {
            let stamp = fields.collect::<Vec<_>>().join(" ");
            children.entry(parent).or_default().push((pid, stamp));
        }
    }
    let mut found = vec![(root, String::new())];
    for i in 0.. {
        let Some(entry) = found.get(i) else { break };
        found.extend(children.remove(&entry.0).unwrap_or_default());
    }
    Ok(found.into_iter().skip(1).collect())
}

/// Ends the command `pid` and each command below it. It pauses each parent
/// before it finds its children, so it cannot fork past the scan.
///
/// With a folder `record`, each command gets `SIGTERM`, and a file `stop.<id>`
/// there until it ends. So a later `stop` can try again. With no folder, each
/// command gets `SIGKILL` and there is no file.
///
/// # Errors
/// Gives an error if `ps` or `kill` does not work, or a command does not end.
pub fn end_command(record: Option<&Path>, pid: u32) -> Result<()> {
    let (mut pending, mut recorded) = (vec![(pid, String::new())], BTreeMap::new());
    let end = Instant::now() + Duration::from_secs(10);
    let kept = |id: u32| record.map(|dir| dir.join(format!("stop.{id}")));
    let mut paused = Vec::new();
    let sent = (|| {
        let mut keep = |id, stamp: &str| -> Result<()> {
            recorded.insert(id, stamp.to_owned());
            if let (Some(dir), Some(file)) = (record, kept(id)) {
                let temp = dir.join(format!("stopping-{}", std::process::id()));
                fs::write(&temp, stamp)?;
                fs::rename(&temp, file)?;
            }
            Ok(())
        };
        while let Some((id, expected)) = pending.pop() {
            let (_, stamp) = process(id, "lstart", true)?;
            let same = stamp.split_whitespace().eq(expected.split_whitespace());
            if stamp.is_empty() || !expected.is_empty() && !same || paused.contains(&id) {
                continue;
            }
            // Keep the identity before pausing, so a failed stop can be retried.
            keep(id, &stamp)?;
            signal("-STOP", &[id])?;
            paused.push(id);
            if wait_process(id, &stamp, end, true)? {
                let found = descendants(id)?;
                // A later scan can fail after these children lose their parents.
                let store = |(id, stamp): &(u32, String)| keep(*id, stamp);
                found.iter().try_for_each(store)?;
                pending.extend(found);
            }
        }
        let live = |id: &u32| {
            let (_, now) = process(*id, "lstart", true)?;
            let same = now.split_whitespace().eq(recorded[id].split_whitespace());
            Ok(same.then_some(*id))
        };
        let pids = paused.iter().map(live).collect::<Result<Vec<_>>>()?;
        paused = pids.into_iter().flatten().collect();
        signal(if record.is_some() { "-TERM" } else { "-KILL" }, &paused)
    })();
    // Release the paused processes even if collection or TERM failed.
    sent.and(signal("-CONT", &paused))?;
    for (id, stamp) in recorded {
        wait_process(id, &stamp, end, false)?;
        if let Some(file) = kept(id)
            && let Err(e) = fs::remove_file(&file)
            && e.kind() != ErrorKind::NotFound
        {
            bail!("cannot remove {}: {e}", file.display());
        }
    }
    Ok(())
}

/// Waits until a worker ends, and gives its exit status and its time. The time
/// is in seconds, from the start of the command to its end. `trace` is the file
/// that grows with the output of the worker. It stops the worker at a limit of
/// `over_limit`. While it waits, the worker has its record in `dir`.
pub(crate) fn wait(
    child: Child,
    limit: Duration,
    trace: &Path,
    dir: &Path,
) -> Result<(ExitStatus, f64)> {
    let begin = Instant::now();
    let status = with_record(child.id(), dir, || wait_until(child, limit, trace));
    Ok((status?, begin.elapsed().as_secs_f64()))
}

/// The limit that a worker reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// It gave no new output for the time of the limit.
    Silent,
    /// It worked for `TOTAL_LIMITS` times the limit.
    Total,
}

/// Tells if a worker must stop. `quiet` is the time since its last new output,
/// `total` is the time since its start, and `limit` is the limit of the step.
#[must_use]
pub fn over_limit(quiet: Duration, total: Duration, limit: Duration) -> Option<Over> {
    if quiet >= limit {
        return Some(Over::Silent);
    }
    (total >= limit.saturating_mul(TOTAL_LIMITS)).then_some(Over::Total)
}

/// Returns the pause after `pause` in the wait for a worker. It is two times
/// as long, up to 500 milliseconds.
#[must_use]
pub fn next_pause(pause: Duration) -> Duration {
    (pause * 2).min(LAST_PAUSE)
}

/// Waits for the worker, with the limits of `over_limit`.
fn wait_until(mut child: Child, limit: Duration, trace: &Path) -> Result<ExitStatus> {
    let begin = Instant::now();
    let (mut size, mut changed) = (0, begin);
    let mut pause = FIRST_PAUSE;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let now = fs::metadata(trace).map_or(0, |m| m.len());
        if now > size {
            (size, changed) = (now, Instant::now());
        }
        if let Some(over) = over_limit(changed.elapsed(), begin.elapsed(), limit) {
            // The commands of the worker end first: after the worker, `ps`
            // cannot tell that they are its commands.
            if let Err(e) = end_command(None, child.id()) {
                log::warn(&format!("cannot end the commands of the worker: {e:#}"));
            }
            child.kill()?;
            child.wait()?;
            let minutes = limit.as_secs() / 60;
            match over {
                Over::Silent => {
                    bail!("the worker did not end in {minutes} minutes with no new output")
                }
                Over::Total => bail!(
                    "the worker did not end in {} minutes in total",
                    limit.saturating_mul(TOTAL_LIMITS).as_secs() / 60
                ),
            }
        }
        thread::sleep(pause);
        pause = next_pause(pause);
    }
}

/// Removes the file `alive` of the run folder `dir`.
///
/// A missing file or folder is no error. A different error prints one line
/// to stderr, and the command goes on. So `alive` cannot keep a run Running.
pub fn remove_alive(dir: &Path) {
    remove_or_print(&dir.join(ALIVE));
}

/// Removes the file `path`. A missing file is no error. A different error
/// prints one line to stderr.
fn remove_or_print(path: &Path) {
    if let Err(e) = fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        let line = format!("cannot remove the file {}: {e}", path.display());
        log::warn(&line);
    }
}

/// The heartbeat of a command. A thread writes the Unix time into the file
/// `alive` of a run folder. It writes at the start and after each interval.
/// A drop ends the thread at once. The file stays: `Lock` removes it.
#[derive(Debug)]
pub struct Heartbeat {
    /// A drop of this sender ends the thread.
    stop: Option<Sender<()>>,
    /// The thread, for the wait at the end.
    thread: Option<JoinHandle<()>>,
}

impl Heartbeat {
    /// Starts the heartbeat for the run folder `dir`, with a write each `every`.
    #[must_use]
    pub fn start(dir: &Path, every: Duration) -> Self {
        Self::start_with_clock(dir, every, SystemTime::now)
    }

    /// Starts the heartbeat with the time from `clock`. Tests use this function.
    #[must_use]
    pub fn start_with_clock(dir: &Path, every: Duration, clock: fn() -> SystemTime) -> Self {
        let path = dir.join(ALIVE);
        let (stop, ended) = mpsc::channel::<()>();
        let stop = Some(stop);
        let thread = Some(thread::spawn(move || {
            let mut told = [false; 2];
            loop {
                let since = clock().duration_since(UNIX_EPOCH);
                let early = since.is_err().then(|| format!("the clock of the computer is before 1970, so the heartbeat writes 0 into {}. Set the clock", path.display()));
                let seconds = since.unwrap_or_default().as_secs_f64();
                // A write error does not stop the command: the file is data only.
                // The heartbeat makes no folder, so a removed run stays removed.
                let failed = fs::write(&path, seconds.to_string()).map_err(|e| {
                    format!("cannot write the heartbeat into {}: {e}", path.display())
                });
                // It prints the first line of each type only.
                for (line, told) in [early, failed.err()].iter().zip(&mut told) {
                    if let (Some(line), false) = (line, *told) {
                        log::warn(line);
                        *told = true;
                    }
                }
                if ended.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
            }
        }));
        Self { stop, thread }
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        // Without its sender, the channel of the thread is closed. The thread ends.
        drop(self.stop.take());
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            let note = format!("the heartbeat thread of the file {ALIVE} ended with a panic");
            log::warn(&note);
        }
    }
}

/// One run: its folder and its notebook.
#[derive(Debug)]
pub struct Run {
    /// The folder of the run.
    pub dir: PathBuf,
    /// The notebook.
    pub state: State,
    /// The numbers of the worker of the last worker step, for its log line.
    numbers: Option<Numbers>,
    /// The file of the lock of the steps with `one_at_a_time`. With none, no
    /// step waits.
    pub position: Option<PathBuf>,
    /// The path of the sheet of this command. The commands of the sheet get
    /// it. Empty: the sheet is from no file.
    pub sheet: PathBuf,
    /// The role folder of this command, as `sheet`.
    pub roles: PathBuf,
    /// The position of the step of this moment.
    held: Option<FolderLock>,
    /// The waits of the step of this moment. They are not in its time.
    waited: Duration,
}

impl Run {
    /// Starts a new run in the folder `dir`.
    ///
    /// # Errors
    /// Gives an error if the folder or the notebook cannot be written.
    pub fn start(dir: PathBuf, task: &str, graph: &Graph) -> Result<Self> {
        Self::start_in_goal(dir, task, graph, None)
    }

    /// Starts a new run as `start` does. With `goal`, it is a task run of that
    /// goal, and the first write of the notebook has the id.
    ///
    /// # Errors
    /// Gives an error if it cannot write the folder or the notebook.
    pub fn start_in_goal(
        dir: PathBuf,
        task: &str,
        graph: &Graph,
        goal: Option<String>,
    ) -> Result<Self> {
        let state = State {
            goal,
            ..State::default()
        };
        Self::begin(dir, task, graph, state)
    }

    /// Starts a new run as `start` does, for a goal. The first write of the
    /// notebook tells that it is a goal run.
    ///
    /// # Errors
    /// Gives an error if it cannot write the folder or the notebook.
    pub fn start_goal(dir: PathBuf, task: &str, graph: &Graph) -> Result<Self> {
        let state = State {
            is_goal: true,
            ..State::default()
        };
        Self::begin(dir, task, graph, state)
    }

    /// Makes the folders and the first notebook of a new run.
    fn begin(dir: PathBuf, task: &str, graph: &Graph, state: State) -> Result<Self> {
        fs::create_dir_all(dir.join("papers"))?;
        fs::create_dir_all(dir.join("work"))?;
        let mut run = Self {
            dir,
            state,
            numbers: None,
            position: None,
            sheet: PathBuf::new(),
            roles: PathBuf::new(),
            held: None,
            waited: Duration::ZERO,
        };
        // A goal and its task runs do not use the block.
        if !run.state.is_goal && run.state.goal.is_none() {
            run.state.ask_person = graph.ask_person;
        }
        task.clone_into(&mut run.state.task);
        run.state.at = Some(graph.start.clone());
        run.save()?;
        Ok(run)
    }

    /// Opens a run from its folder.
    ///
    /// # Errors
    /// Gives an error if the notebook is not there or is not readable.
    pub fn open(dir: PathBuf) -> Result<Self> {
        let path = dir.join("state.json");
        let text = fs::read_to_string(&path).map_err(|e| {
            let task = dir.join("task.txt");
            let hint = if e.kind() == std::io::ErrorKind::NotFound && task.exists() {
                format!(". The task of this run is in {}. Move that file into .codeumbrella/queue/ to start it again.", task.display())
            } else {
                String::new()
            };
            anyhow::Error::new(e).context(format!("there is no notebook at {}{hint}", path.display()))
        })?;
        let state = serde_json::from_str(&text).context("the notebook has an error")?;
        Ok(Self {
            dir,
            state,
            numbers: None,
            position: None,
            sheet: PathBuf::new(),
            roles: PathBuf::new(),
            held: None,
            waited: Duration::ZERO,
        })
    }

    /// Writes the notebook.
    ///
    /// # Errors
    /// Gives an error if the file cannot be written.
    pub fn save(&self) -> Result<()> {
        let text = serde_json::to_string_pretty(&self.state)?;
        // First a second file, then a rename. Thus a kill cannot break the notebook.
        let tmp = self.dir.join("state.json.tmp");
        fs::write(&tmp, text).context("cannot write the notebook")?;
        fs::rename(tmp, self.dir.join("state.json")).context("cannot write the notebook")
    }

    /// Records the answer of the person to the open question, and makes the
    /// fingerprints of the papers again.
    ///
    /// # Errors
    /// Gives an error if the run does not wait for an answer, or if a paper
    /// is not readable.
    pub fn answer(&mut self, ok: bool, text: &str) -> Result<()> {
        let waiting = self.state.status == Status::Waiting;
        anyhow::ensure!(waiting, "this run has no open question");
        // The person answers for the papers as they are at this time.
        let papers = self.dir.join("papers");
        for (paper, print) in &mut self.state.prints {
            *print = fingerprint(&papers.join(paper))?;
        }
        let said = if ok { "yes" } else { "no" };
        let summary = format!("{} said {said}. {text}", giver(said, text));
        self.state.answer = Some(Outcome { ok, summary });
        // The answer of the person counts as the last answer.
        let step = self.state.at.clone().unwrap_or_default();
        let work = self.question_work(&step);
        self.state.goal_work.insert(step, work);
        self.state.goal_cause.clear();
        self.state.attacks = 0;
        self.save()?;
        let step = self.state.at.as_deref().unwrap_or_default();
        log::event(&self.dir, "answered", json!({"step": step, "ok": ok}));
        Ok(())
    }

    /// Does steps until the run ends, stops, or waits for the person.
    ///
    /// # Errors
    /// Gives an error only if the notebook cannot be written. A problem in a
    /// step stops the run and goes into the notebook.
    pub fn go(&mut self, graph: &Graph, roles: &Path, worker: &dyn Worker) -> Result<()> {
        // The notebook shows `Running` from the start. A run that goes on
        // shows no line of an earlier stop.
        self.state.inspector.clear();
        // A kill during a wait leaves this file.
        remove_or_print(&self.dir.join(WAITS));
        remove_or_print(&self.dir.join(NEW_WAITS));
        self.halt(Status::Running, String::new())?;
        // The page is old after a `resume` and after an answer. It waits until
        // a step took the answer, so it shows no answered question.
        let mut stale = true;
        while let Some(name) = self.state.at.clone() {
            if std::mem::take(&mut stale) && self.state.answer.is_none() {
                worker.page(self, graph);
            }
            let step = graph.step(&name)?;
            let start = Instant::now();
            self.state.since = Some(log::now()?);
            self.save()?;
            let result = self.step(&name, step, graph, roles, worker);
            // The waits are not in the time of the step.
            let start = start + std::mem::take(&mut self.waited);
            let numbers = self.numbers.take();
            // Free only after the log and the notebook have the result, because
            // `test-kept` of a run that waits reads them.
            let position = self.held.take();
            let note = match result {
                Ok(Did::Result(outcome)) => {
                    let summary = &outcome.summary;
                    let usage = numbers.as_ref();
                    log::record(&self.dir, &name, outcome.ok, summary, start, usage)?;
                    let target = if outcome.ok { &step.next } else { &step.on_bad };
                    if outcome.ok || target.is_some() {
                        self.state.at.clone_from(target);
                        self.state.last = Some(outcome.clone());
                        self.state.results.insert(name, outcome);
                        self.save()?;
                        stale = step.kind == Kind::Person;
                        continue;
                    }
                    let note = format!("Step {name} gave a bad result: {}", outcome.summary);
                    if step.kind == Kind::Person {
                        // A no of the person is not a problem for the inspector.
                        return self.stop(&name, note, "person_no").map(|_| ());
                    }
                    note
                }
                Ok(Did::Waits) => {
                    if self.apply_rule(graph)? {
                        continue;
                    }
                    return self.save();
                }
                Ok(Did::Goes(step)) => {
                    self.state.at = Some(step);
                    self.save()?;
                    continue;
                }
                Ok(Did::Stop(note)) => note,
                Err(error) => {
                    let note = format!("Step {name}: {error:#}");
                    log::record(&self.dir, &name, false, &note, start, numbers.as_ref())?;
                    note
                }
            };
            drop(position);
            if !self.inspect(&name, note, graph, roles, worker)? {
                return Ok(());
            }
        }
        self.halt(Status::Done, self.done_note())?;
        log::event(&self.dir, "done", json!({}));
        Ok(())
    }

    /// The note of a Done run. A command step can add one line to it, in the
    /// file `done-note` of the run folder, where no worker can write.
    fn done_note(&self) -> String {
        let note = "All steps are complete.".to_owned();
        let path = self.dir.join("done-note");
        match fs::read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                let line = text.lines().next().unwrap_or_default();
                if line.trim().is_empty() {
                    return note;
                }
                format!("{note} {}", shown(line, NOTE_CHARS))
            }
            Err(e) => {
                if e.kind() != ErrorKind::NotFound {
                    let cause = format!("cannot read {}: {e}", path.display());
                    // The run is Done also if this line cannot go out.
                    log::warn(&cause);
                }
                note
            }
        }
    }

    /// The rule of the supervisor for a question of a task run. It answers
    /// only while the command of its goal works and started this command.
    /// With each condition, it records a yes and gives `true`. If not, the
    /// notebook gets the cause.
    ///
    /// # Errors
    /// Gives an error if it cannot write the notebook.
    pub fn apply_rule(&mut self, graph: &Graph) -> Result<bool> {
        let Some(goal) = self.state.goal.clone() else {
            return Ok(false);
        };
        let Some(dir) = self.dir.parent().map(|runs| runs.join(&goal)) else {
            return Ok(false);
        };
        let Ok(conductor) = Self::open(dir.clone()) else {
            return Ok(false);
        };
        let works = conductor.state.status == Status::Running && parent_has_lock(&dir);
        if self.state.status != Status::Waiting || !works {
            return Ok(false);
        }
        let step = self.state.at.clone().unwrap_or_default();
        let work = self.question_work(&step);
        if let Err(cause) = self.judge(&step, &work, graph, &conductor.state) {
            self.state.goal_cause = one_line(&format!("{step}: {cause}"));
            self.save()?;
            return Ok(false);
        }
        self.state.goal_work.insert(step.clone(), work);
        *self.state.goal_yes.entry(step.clone()).or_default() += 1;
        self.state.goal_cause.clear();
        self.state.attacks = 0;
        let summary = format!("The yes of the goal {goal} gave this answer.");
        self.state.answer = Some(Outcome { ok: true, summary });
        self.halt(Status::Running, String::new())?;
        let fields = json!({"step": step, "ok": true, "by": "goal", "goal": goal});
        log::event(&self.dir, "answered", fields);
        Ok(true)
    }

    /// What the answer to the question of `step` is for.
    fn question_work(&self, step: &str) -> String {
        if step == APPROVAL {
            let pushed = fs::read_to_string(self.dir.join("pushed")).unwrap_or_default();
            return pushed.trim().to_owned();
        }
        let print = |paper| fingerprint(&self.paper(paper)).ok();
        format!("{:?} {:?}", print("spec"), print("tests"))
    }

    /// Gives the cause if the rule cannot say yes to the question of `step`.
    fn judge(&self, step: &str, work: &str, graph: &Graph, goal: &State) -> Result<(), String> {
        let lines = json_lines(&self.dir.join(log::EVENTS));
        let started = lines.iter().find(|l| l["event"] == "started");
        let name = started.and_then(|l| l["queue_file"].as_str());
        let task = fs::read(self.dir.join("task.txt")).ok();
        if !(name.zip(task)).is_some_and(|(name, task)| goal.same_as_yes(name, &task)) {
            return Err("the task changed after the yes".to_owned());
        }
        match step {
            TESTS => self.judge_tests(graph)?,
            APPROVAL => self.judge_approval(graph)?,
            _ => return Err(format!("the rule does not answer the question {step}")),
        }
        self.judge_repeat(step, work, "the rule said yes")
    }

    /// Gives the cause if the question of `step` is for the same work as the
    /// last answer, or if it had its maximum of yeses. `said` starts the
    /// second cause.
    fn judge_repeat(&self, step: &str, work: &str, said: &str) -> Result<(), String> {
        if self.state.goal_work.get(step).is_some_and(|w| w == work) {
            return Err("the question came a second time with the same work".to_owned());
        }
        if self.state.goal_yes.get(step).is_some_and(|n| *n >= MAX_YES) {
            return Err(format!("{said} {MAX_YES} times"));
        }
        Ok(())
    }

    /// The last line of the log of an attack, as [`is_attack`] tells. `true`:
    /// a step that writes `spec` or `tests` ended after it.
    fn last_attack(&self, graph: &Graph) -> Option<(Value, bool)> {
        let lines = json_lines(&self.dir.join("log.jsonl"));
        let at = lines.iter().rposition(|l| attack_line(graph, l))?;
        let changed = lines[at + 1..].iter().any(|l| writes_plan(graph, l));
        Some((lines[at].clone(), changed))
    }

    /// The conditions of the rule for the question about the tests.
    fn judge_tests(&self, graph: &Graph) -> Result<(), String> {
        let Some((attack, changed)) = self.last_attack(graph) else {
            return Err("there is no result of an attacker".to_owned());
        };
        let same = ["spec", "tests"].into_iter().all(|paper| {
            self.state.prints.get(paper).copied() == fingerprint(&self.paper(paper)).ok()
        });
        if changed || !same {
            return Err("the spec or a test changed after the attack".to_owned());
        }
        if team_sheet(graph) {
            return self.judge_team(graph, TESTS);
        }
        let step = attack["step"].as_str().and_then(|n| graph.steps.get(n));
        judge_attack(step, &attack)?;
        // A step with the same step in both lines starts no correction.
        if step.is_some_and(|s| s.on_bad.is_some() && s.next == s.on_bad) {
            return Err(NO_CORRECTION.to_owned());
        }
        Ok(())
    }

    /// The conditions of each attack of the team, for `question`. Each one is
    /// good and complete, and so is its check. No further attack is to come.
    /// For the tests question, a bad result of each one starts a correction.
    fn judge_team(&self, graph: &Graph, question: &str) -> Result<(), String> {
        let lines = json_lines(&self.dir.join("log.jsonl"));
        // A line for the person of a checker holds each yes, also a line from
        // before a correction.
        for line in &lines {
            let name = line["step"].as_str().unwrap_or_default();
            let text = line["summary"].as_str().unwrap_or_default();
            if is_check(graph, name) && text.lines().any(for_person) {
                return Err(format!("{name} has a line for the person"));
            }
        }
        let mut last = None;
        for at in team(graph, &lines) {
            let line = &lines[at];
            let name = line["step"].as_str().unwrap_or_default();
            let step = graph.steps.get(name);
            if question == APPROVAL && line["ok"] != true {
                return Err(format!("a bad result of {name}"));
            }
            judge_attack(step, line)?;
            let check = step.and_then(|s| s.next.as_deref());
            if let Some(check) = check.filter(|n| is_check(graph, n)) {
                let found = lines[at + 1..].iter().rfind(|l| l["step"] == check);
                let found = found.ok_or_else(|| format!("there is no result of {check}"))?;
                if found["ok"] != true {
                    return Err(format!("a bad result of {check}"));
                }
                judge_attack(graph.steps.get(check), found)?;
            }
            let on_bad = step.and_then(|s| s.on_bad.as_deref());
            if question == TESTS && on_bad.is_some_and(|n| !corrects(graph, n)) {
                return Err(NO_CORRECTION.to_owned());
            }
            last = step;
        }
        if last.is_some_and(|s| attack_follows(graph, s)) {
            return Err("an attack of the plan did not run".to_owned());
        }
        Ok(())
    }

    /// The names of the fan steps that check the code. Each one has a good
    /// result. An attack of the plan checks no code, but the last one also has
    /// a good result.
    fn checked_fans<'a>(&self, graph: &'a Graph) -> Result<Vec<&'a str>, String> {
        // An attack of the plan: a fan of the role `attacker` before the tests
        // question. Such a fan checks no code.
        let of_plan = |s: &Step| {
            let next = |n: &&str| graph.steps.get(*n)?.next.as_deref();
            let mut after = successors(s.next.as_deref(), next).take(graph.steps.len());
            s.role.as_deref() == Some("attacker") && after.any(|n| n == TESTS)
        };
        let fans = || graph.steps.iter().filter(|(_, s)| s.kind == Kind::Fan);
        if fans().all(|(_, s)| of_plan(s)) {
            return Err("the sheet has no fan step".to_owned());
        }
        if team_sheet(graph) {
            self.judge_team(graph, APPROVAL)?;
        }
        let last = self.last_attack(graph).map(|(line, _)| line);
        // An earlier attack of the plan does not count.
        let counts = |name: &str| last.as_ref().is_none_or(|l| l["step"] == name);
        for (name, _) in fans().filter(|(name, s)| !of_plan(s) || counts(name)) {
            match self.state.results.get(name) {
                None => return Err(format!("there is no result of {name}")),
                Some(result) if !result.ok => return Err(format!("a bad result of {name}")),
                Some(_) => {}
            }
        }
        // The sequence of the sheet, and then each fan that is not on its path.
        let rest = fans().map(|(name, _)| name.as_str());
        let mut found: Vec<&str> = Vec::new();
        for name in graph.path(&graph.start).into_iter().chain(rest) {
            let step = graph.steps.get(name);
            let checks = step.is_some_and(|s| s.kind == Kind::Fan && !of_plan(s));
            if checks && !found.contains(&name) {
                found.push(name);
            }
        }
        Ok(found)
    }

    /// The conditions of the rule for the question about the PR.
    fn judge_approval(&self, graph: &Graph) -> Result<(), String> {
        self.checked_fans(graph)?;
        let goal = self.state.goal.as_deref().unwrap_or_default();
        let mut git = walled_git(&self.dir.join("clean"));
        git.args(["symbolic-ref", "refs/remotes/origin/HEAD"]);
        let out = git.output().map_err(|e| format!("cannot start git: {e}"))?;
        let target = String::from_utf8_lossy(&out.stdout);
        let target = target.trim().trim_start_matches("refs/remotes/origin/");
        if target != trial_branch(goal) {
            return Err(format!(
                "the target is the branch {target}, not the trial branch"
            ));
        }
        let pushed = self.question_work(APPROVAL);
        match graph.checks {
            Checks::Github => self.judge_github(&pushed),
            Checks::Local => self.judge_local(&pushed),
        }
    }

    /// The record of the GitHub checks for the commit `pushed`.
    fn judge_github(&self, pushed: &str) -> Result<(), String> {
        let none = || "there is no good check for the pushed commit".to_owned();
        let lines = json_lines(&self.dir.join("github-checks"));
        let record = lines.iter().rfind(|l| l["commit"] == pushed);
        let record = record.ok_or_else(none)?;
        let list = |key: &str| record[key].as_array().map_or(&[][..], Vec::as_slice);
        let name = |check: &Value| check["name"].as_str().unwrap_or_default().to_owned();
        for check in list("checks") {
            let result = check["result"].as_str().unwrap_or_default();
            if result != "good" && result != "skipped" {
                return Err(format!("the check {} has the result {result}", name(check)));
            }
        }
        if let Some(check) = list("missing").first() {
            return Err(format!("the check {} is missing", name(check)));
        }
        let good = list("checks").iter().any(|c| c["result"] == "good");
        if good { Ok(()) } else { Err(none()) }
    }

    /// The record of the local checks for the commit `pushed`.
    fn judge_local(&self, pushed: &str) -> Result<(), String> {
        let none = || "there is no good check for the pushed commit".to_owned();
        let text = fs::read_to_string(self.dir.join("local-checks")).unwrap_or_default();
        if text.lines().next() != Some(&format!("commit {pushed}")) {
            return Err(none());
        }
        let bad = |l| {
            let l: &str = l;
            l.strip_prefix("bad ").or_else(|| l.strip_prefix("late "))
        };
        if let Some(name) = text.lines().find_map(bad) {
            return Err(format!("the check {name} has a bad result"));
        }
        let good = text.lines().any(|l| l.starts_with("good "));
        if good { Ok(()) } else { Err(none()) }
    }

    /// The text of the question about the tasks of a goal with the block
    /// `conductor`.
    fn list_note(&self, max_runs: u32) -> String {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let runs = log::count(u64::from(max_runs), "run");
        let branch = trial_branch(&id);
        let mut note = format!(
            "This yes also starts the runs of these tasks. {runs} at the same time, into the trial branch {branch}. "
        );
        let found: Vec<&str> = examples(&self.state.task).collect();
        if found.is_empty() {
            note.push_str("The goal has no example. ");
        }
        for example in found {
            note.push_str(example);
            note.push(' ');
        }
        if test_line(&self.state.task).is_none() {
            note.push_str("The goal has no test command. ");
        }
        note
    }

    /// The task files of the paper `tasks` of a goal run, with their
    /// fingerprints.
    fn goal_task_prints(&self) -> Result<BTreeMap<String, TaskPrint>> {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let start = format!("{id}-");
        let mut found = BTreeMap::new();
        for file in files(&self.paper("tasks"))? {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with(&start) {
                let sum = TaskPrint::Sum(sha256(&fs::read(&file)?));
                found.insert(name.into_owned(), sum);
            }
        }
        Ok(found)
    }

    /// Gives a stop of the step `name` to the inspector of the sheet, and
    /// writes its decision into the record. It gives `true` if the
    /// run does the step again. If not, the run has the status Stopped.
    fn inspect(
        &mut self,
        name: &str,
        note: String,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
    ) -> Result<bool> {
        let Some(sheet) = &graph.inspector else {
            return self.stop(name, note, "problem");
        };
        let summary = note;
        let before = Outcome { ok: false, summary };
        let (result, numbers) = worker.run_counted(&Job {
            task: &self.state.task,
            step: "inspect",
            ste: &graph.ste,
            rules: &roles.join(format!("{}.md", sheet.role)),
            dir: &self.dir,
            reads: &[],
            writes: &[],
            provider: sheet.provider,
            model: sheet.model.as_deref(),
            effort: sheet.effort.as_deref(),
            before: Some(&before),
            changed: &[],
        });
        self.state.total.add(&numbers);
        let note = before.summary;
        let field = |text: &str, key| {
            let found = text.lines().find_map(|l| l.strip_prefix(key));
            found.unwrap_or_default().trim().to_owned()
        };
        let mut wall = "none";
        let (mut kind, mut line, cause, proof) = match result {
            Err(error) => {
                let error = format!("{error:#}");
                let line = format!("{PERSON} the inspector gave no result: {error}");
                (PERSON, line, error, String::new())
            }
            Ok(said) => {
                let text = said.summary.trim_start();
                let first = text.lines().next().unwrap_or_default().trim_end();
                let mut known = [AGAIN, NEW_TASK, PERSON].into_iter();
                let kind = known.find(|k| said.ok && first.starts_with(k));
                let line = match kind {
                    Some(_) => first.to_owned(),
                    None => format!("{PERSON} the inspector gave no known result. {first}"),
                };
                let (cause, proof) = (field(text, "Cause:"), field(text, "Proof:"));
                (kind.unwrap_or(PERSON), line, cause, proof)
            }
        };
        if kind == AGAIN {
            let (starts, dollars) = (sheet.max_starts, sheet.max_dollars);
            let paper = "a person must put the paper back first.".to_owned();
            let step = format!("the sheet gives a stop at the step {name} to the person.");
            let limit = format!("the inspector reached its limit of {starts} starts for this run.");
            let cost = format!("the cost of the run is at the limit of {dollars} dollars.");
            let costly = self.state.total.dollars >= f64::from(dollars);
            let held = note.contains("Parked:") || sheet.no_start.iter().any(|s| s == name);
            let walls = [
                (note.contains(CHANGED), "changed_paper", paper),
                (held, "no_start", step),
                (self.state.starts >= starts, "max_starts", limit),
                (costly, "max_dollars", cost),
            ];
            // The first wall that holds gives the stop to the person.
            if let Some((_, name, text)) = walls.into_iter().find(|w| w.0) {
                wall = name;
                (kind, line) = (PERSON, format!("{PERSON} {text} {line}"));
            } else {
                // As `resume`: the stopped step gets new tries.
                self.state.starts = self.state.starts.saturating_add(1);
            }
        }
        let result = kind.trim_end_matches(':').to_lowercase();
        let extra = log::Extra {
            wall,
            seconds: numbers.seconds,
            dollars: numbers.dollars,
            starts: self.state.starts,
        };
        log::decision(&self.dir, name, &result, &cause, &proof, &line, &extra)?;
        if kind == AGAIN {
            self.state.tries.remove(name);
            let why = json!({"step": name, "why": "problem"});
            log::event(&self.dir, "stopped", why);
            let by = json!({"step": name, "by": "inspector"});
            log::event(&self.dir, "resumed", by);
            return Ok(true);
        }
        self.state.inspector = line;
        self.stop(name, note, "problem")
    }

    /// Stops the run at the step `name` with the stop note `note`. `why` is
    /// the cause for the event. It gives `false`: the run does not go on.
    fn stop(&mut self, name: &str, note: String, why: &str) -> Result<bool> {
        self.halt(Status::Stopped, note)?;
        log::event(&self.dir, "stopped", json!({"step": name, "why": why}));
        Ok(false)
    }

    /// The start of each question note of the run. It has the first line of
    /// the task that is not empty, cut at 80 characters. Then the run id comes.
    #[must_use]
    pub fn head(&self) -> String {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let mut lines = self.state.task.lines().map(str::trim);
        let first = lines.find(|l| !l.is_empty()).unwrap_or_default();
        let first: String = first.chars().take(TASK_CHARS).collect();
        let space = if first.is_empty() { "" } else { " " };
        format!("{first}{space}({id}): ")
    }

    /// Does one step.
    fn step(
        &mut self,
        name: &str,
        step: &Step,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
    ) -> Result<Did> {
        let mut before = self.state.last.clone();
        if step.kind != Kind::Fan {
            // This step can change the code, so the kept results do not count.
            self.state.kept.clear();
            self.state.no_second_check.clear();
        }
        // Before each step, also a step for the person: no paper changed.
        self.check_papers(step)?;
        if step.kind == Kind::Person {
            return self.ask(name, step, graph, worker, before);
        }
        if step.kind == Kind::Runs {
            self.state.conducting = true;
            self.save()?;
            let done = worker.tasks(self, graph)?;
            return Ok(if done.ok {
                Did::Result(done)
            } else {
                Did::Stop(done.summary)
            });
        }
        // Before `skip_if`: it then sees the result of the run before.
        self.wait_to_start(name, step, graph)?;
        // A step with a try or a bad result does not skip: a different run can
        // be good while this one is not.
        let ran_before = self.state.tries.get(name).is_some_and(|t| *t > 0)
            || self.state.results.get(name).is_some_and(|r| !r.ok);
        if step.kind == Kind::Worker
            && !ran_before
            && let Some(skip) = self.skipped(name, step, graph)?
        {
            return Ok(Did::Result(skip));
        }
        let mut step = step.clone();
        if let Some(max) = step.max_tries {
            let (number, text) = self.next_try(name, &step, graph);
            if number > max {
                let last = self.state.results.get(name).filter(|_| text.is_empty());
                let last = last.map_or(text, |r| r.summary.chars().take(LAST_CHARS).collect());
                let mut note = format!("Step {name} reached its maximum of {max} tries.");
                if !last.is_empty() {
                    let _ = write!(note, " Its last result: {last}");
                }
                return Ok(Did::Stop(note));
            }
            self.state.tries.insert(name.to_owned(), number);
            if number == 0 {
                let (ok, summary) = (false, text);
                return Ok(Did::Result(Outcome { ok, summary }));
            }
            if let Some(before) = before.as_mut().filter(|_| !text.is_empty()) {
                let _ = write!(before.summary, "\n{text}");
            }
            let again = step.provider.and_then(|p| step.again_model.get(&p));
            if let Some(model) = again.filter(|_| number > 1) {
                step.model = Some(model.clone());
            }
        }
        if step.kind == Kind::Command {
            let done = self.commands(&step.run, step.on_bad_exit, graph);
            return done.map(Did::Result);
        }
        if step.kind == Kind::Fan {
            return self
                .fan(&step, graph, roles, worker, before.as_ref())
                .map(Did::Result);
        }
        for paper in &step.writes {
            fs::create_dir_all(self.paper(paper))?;
        }
        let guard = self.guard(name, &step, self.state.untested)?;
        let before = before.as_ref();
        let reply = self.work(name, &step, graph, roles, worker, before, guard.as_ref());
        self.settle(slice::from_ref(&reply));
        self.state.total.add(&reply.numbers);
        self.numbers = Some(reply.numbers);
        let outcome = match reply.result {
            Err(error) if step.error_is_bad => Outcome {
                ok: false,
                summary: format!("No result: {error:#}"),
            },
            result => result?,
        };
        for paper in &step.writes {
            let print = fingerprint(&self.paper(paper))?;
            self.state.prints.insert(paper.clone(), print);
        }
        self.state.seen.insert(name.to_owned(), self.snapshot());
        Ok(Did::Result(outcome))
    }

    /// Does a step of the person: asks the question, or takes the answer.
    /// `before` is the result of the step before.
    fn ask(
        &mut self,
        name: &str,
        step: &Step,
        graph: &Graph,
        worker: &dyn Worker,
        before: Option<Outcome>,
    ) -> Result<Did> {
        let answer = self.state.answer.take();
        if answer.is_none() {
            // The attack was for an earlier plan: the attacker looks again.
            if name == TESTS
                && (self.state.goal.is_some() || !self.state.ask_person.look_at_tests)
                && self.state.attacks < MAX_ATTACKS
                && self.last_attack(graph).is_some_and(|(_, changed)| changed)
            {
                return self.attack_again(graph).map(Did::Goes);
            }
            // All commands of `skip_if` are good: no question.
            if let Some(skip) = self.skipped(name, step, graph)? {
                return Ok(Did::Result(skip));
            }
            let last = before.map_or_else(String::new, |o| o.summary);
            let on = match name {
                TESTS => !self.state.ask_person.look_at_tests,
                APPROVAL => !self.state.ask_person.approval,
                _ => false,
            };
            let mut cause = String::new();
            if on {
                match self.judge_machine(name, &last, graph) {
                    Ok(names) => {
                        self.machine_yes(name, &names)?;
                        // The notebook has the answer, so the step takes it.
                        return self.ask(name, step, graph, worker, None);
                    }
                    Err(why) => {
                        let why = one_line(&why);
                        cause = format!("The machine checks gave no answer: {why}. ");
                    }
                }
            }
            let papers = self.paper("").display().to_string();
            let head = self.head();
            let goal = graph.conductor.as_ref().filter(|_| name == LIST);
            let goal = goal.map_or_else(String::new, |c| self.list_note(c.max_runs));
            let note = format!(
                "{head}{goal}{cause}Step {name} is for you. Look at {papers} and at the result before. Answer yes or no. {RESULT_BEFORE} {last}"
            );
            self.halt(Status::Waiting, note)?;
            // The page reads the notebook with the question. Its path comes
            // directly after the start of the note, so that a cut keeps it.
            if name == LIST
                && let Some(page) = worker.page(self, graph)
            {
                let page = plan_part(&page);
                self.state.note.insert_str(head.len(), &page);
                self.save()?;
            }
            log::event(&self.dir, "asked", json!({"step": name}));
        }
        // Each answer of the person, yes or no, starts a new cycle: the named
        // steps get new tries. Only a yes gives the inspector new starts.
        if let Some(a) = &answer {
            for reset in &step.reset_tries {
                self.state.tries.insert(reset.clone(), 0);
            }
            self.state.starts *= u32::from(!a.ok);
            if a.ok && name == LIST && graph.conductor.is_some() {
                self.state.goal_tasks = self.goal_task_prints()?;
            }
        }
        Ok(answer.map_or(Did::Waits, Did::Result))
    }

    /// Records the yes of the machine checks `names` to the question of `step`,
    /// with no question for the person. The next look at the step takes it.
    fn machine_yes(&mut self, step: &str, names: &[String]) -> Result<()> {
        let work = self.question_work(step);
        self.state.goal_work.insert(step.to_owned(), work);
        *self.state.goal_yes.entry(step.to_owned()).or_default() += 1;
        self.state.attacks = 0;
        let list = names.join(", ");
        let summary = format!("The machine checks gave this answer: {list}.");
        self.state.answer = Some(Outcome { ok: true, summary });
        self.save()?;
        let fields = json!({"step": step, "ok": true, "by": "machine_checks", "checks": names});
        log::event(&self.dir, "answered", fields);
        Ok(())
    }

    /// The proofs for an answer of the machine checks to the question of
    /// `step`. `before` is the result of the step before. It gives the names of
    /// the checks, or the cause why the person gets the question.
    fn judge_machine(
        &self,
        step: &str,
        before: &str,
        graph: &Graph,
    ) -> Result<Vec<String>, String> {
        let log = log_lines(&self.dir.join("log.jsonl"))?;
        let starts = |l: &Value, name: &str, head: &str| {
            let summary = l["summary"].as_str().unwrap_or_default();
            l["step"] == name && summary.starts_with(head)
        };
        let no = |l: &Value| (l["step"] == TESTS || l["step"] == APPROVAL) && l["ok"] == false;
        if log.iter().any(no) {
            return Err("there was a no in this run".to_owned());
        }
        let work = self.question_work(step);
        self.judge_repeat(step, &work, "the machine checks answered")?;
        if step == TESTS {
            let merged = |l: &Value| {
                l["ok"] == true && starts(l, "look_for_outdated_test", "Merged commit: ")
            };
            if log.iter().any(merged) {
                return Err("a test of the default branch is outdated".to_owned());
            }
            if log.iter().any(|l| starts(l, "repair", "New plan:")) {
                return Err("the repair made a new plan".to_owned());
            }
            self.prove_tests(before, graph, &log)
        } else {
            let skipped = |l: &Value| starts(l, TESTS, "No tests question.");
            if log.iter().any(skipped) {
                return Err("the sheet skipped the tests question".to_owned());
            }
            self.prove_approval(graph, &log)
        }
    }

    /// The proofs for the tests question.
    fn prove_tests(
        &self,
        before: &str,
        graph: &Graph,
        log: &[Value],
    ) -> Result<Vec<String>, String> {
        self.judge_tests(graph)?;
        let mut parts = Vec::new();
        for at in attacks(graph, log) {
            let name = log[at]["step"].as_str().unwrap_or_default();
            match graph.steps.get(name) {
                Some(s) if s.kind == Kind::Fan => parts.extend(s.fan.iter().cloned()),
                _ => parts.push(name.to_owned()),
            }
        }
        if parts.is_empty() {
            return Err("there is no result of an attacker".to_owned());
        }
        let mut new_tests = false;
        for part in &parts {
            let text = last_text(log, part)?;
            let has = |want: &str| text.lines().any(|l| l.trim() == want);
            if !has("No person necessary: plan") {
                return Err(format!("{part} does not tell that no person is necessary"));
            }
            new_tests |= has("New tests: all bad before the code");
            if text.lines().any(for_person) {
                return Err(format!("{part} has a line for the person"));
            }
        }
        if !new_tests {
            return Err("no attacker tells that all new tests are bad before the code".to_owned());
        }
        let open = |l: &&str| not_checked(l) || l.trim_start().starts_with("Not complete:");
        if let Some(line) = before.lines().find(open) {
            return Err(line.to_owned());
        }
        self.closed_spec()?;
        Ok(parts)
    }

    /// The proofs for the PR question.
    fn prove_approval(&self, graph: &Graph, log: &[Value]) -> Result<Vec<String>, String> {
        let fans = self.checked_fans(graph)?.into_iter();
        let fans = fans.filter_map(|name| graph.steps.get(name));
        let parts: Vec<&str> = fans.flat_map(|s| &s.fan).map(String::as_str).collect();
        let record = self.prove_record(graph)?;
        let pushed = self.question_work(APPROVAL);
        let mut texts = BTreeMap::new();
        for part in &parts {
            let text = last_text(log, part)?;
            if text.lines().any(not_run) {
                return Err(format!("{part} did not run a check"));
            }
            texts.insert(*part, text);
        }
        let role = |name: &str| graph.steps.get(name).and_then(|s| s.role.as_deref());
        let of_role = |want: &str| {
            let texts = texts.iter().filter(|(p, _)| role(p) == Some(want));
            texts.map(|(p, t)| (*p, *t)).collect::<Vec<_>>()
        };
        let proof = format!("No person necessary: {pushed}");
        let safety = of_role("safety");
        if safety.is_empty() {
            return Err("there is no safety checker".to_owned());
        }
        for (part, text) in safety {
            if !text.lines().any(|l| l.trim() == proof) {
                return Err(format!("{part} does not tell that no person is necessary"));
            }
        }
        let said: Vec<&str> = of_role("user")
            .into_iter()
            .flat_map(|(_, t)| t.lines())
            .collect();
        judge_examples(&self.closed_spec()?, &said)?;
        self.judge_checklist()?;
        // A repair runs the words check again, so only its last result counts.
        let words = last_text(log, "ste_check").unwrap_or_default();
        if let Some(line) = words.lines().find(|l| not_checked(l)) {
            return Err(line.to_owned());
        }
        let roles: BTreeSet<&str> = parts.iter().filter_map(|p| role(p)).collect();
        let mut joined = false;
        for line in log {
            let name = line["step"].as_str().unwrap_or_default();
            let text = line["summary"].as_str().unwrap_or_default();
            if role(name).is_some_and(|r| roles.contains(r)) && text.lines().any(for_person) {
                return Err(format!("{name} has a line for the person"));
            }
            joined &= name != APPROVAL;
            joined |= name == "check_joined" && line["ok"] == false;
        }
        if joined {
            return Err("there is a problem in the joined code".to_owned());
        }
        self.judge_paths(&pushed)?;
        let names = parts.into_iter().chain([record]);
        Ok(names.map(str::to_owned).collect())
    }

    /// The record of the checks is good for the tested and pushed commit, and
    /// it has no error. It gives the name of the record.
    fn prove_record(&self, graph: &Graph) -> Result<&'static str, String> {
        let read = |name: &str| fs::read_to_string(self.dir.join(name)).unwrap_or_default();
        let pushed = self.question_work(APPROVAL);
        if pushed.is_empty() || read("tested").trim() != pushed {
            return Err("the checks did not test the pushed commit".to_owned());
        }
        match graph.checks {
            Checks::Github => {
                self.judge_github(&pushed)?;
                let lines = json_lines(&self.dir.join("github-checks"));
                let line = lines.iter().rfind(|l| l["commit"] == pushed.as_str());
                if line.is_some_and(|l| l.get("error").is_some()) {
                    return Err("the record of the GitHub checks has an error".to_owned());
                }
                Ok("github-checks")
            }
            Checks::Local => {
                self.judge_local(&pushed)?;
                let text = read("local-checks");
                if !text.ends_with('\n') || text.lines().any(|l| l.starts_with("error ")) {
                    return Err("the record of the local checks has an error".to_owned());
                }
                Ok("local-checks")
            }
        }
    }

    /// The checklist has a marked item and no open item.
    fn judge_checklist(&self) -> Result<(), String> {
        let list = fs::read_to_string(self.paper("pr").join("checklist.md"))
            .map_err(|e| format!("cannot read the checklist: {e}"))?;
        if !checklist_is_closed(&list) {
            return Err("the checklist has an open item or no item".to_owned());
        }
        Ok(())
    }

    /// Gives the text of `spec.md` if it has no open part for the person or for
    /// a follow-up task.
    fn closed_spec(&self) -> Result<String, String> {
        let text = fs::read_to_string(self.paper("spec").join("spec.md"))
            .map_err(|e| format!("cannot read spec.md: {e}"))?;
        if text.is_empty() {
            return Err("spec.md is empty".to_owned());
        }
        let open = |l| for_person(l) || starts_in_any_case(unmarked(l), "For a follow-up task");
        if text.lines().any(open) {
            return Err("spec.md has a part for the person or a follow-up task".to_owned());
        }
        Ok(text)
    }

    /// Gives the cause if the change of the commit `pushed` has no readable
    /// path, or a path that only the person can approve.
    fn judge_paths(&self, pushed: &str) -> Result<(), String> {
        let range = format!("refs/remotes/origin/HEAD...{pushed}");
        // A setting of the clean copy can hide a submodule.
        let all = "--ignore-submodules=none";
        let diff = ["diff", "--no-renames", "--raw", "-z", all, &range, "--"];
        let diff = self.clean_text(&diff, "the changed paths")?;
        let mut words = diff.split_terminator('\0');
        let mut paths = Vec::new();
        while let (Some(head), Some(path)) = (words.next(), words.next()) {
            let mut modes = head.trim_start_matches(':').split(' ').take(2);
            if modes.any(|mode| mode == SUBMODULE) {
                return Err(format!("the change has the submodule {path}"));
            }
            paths.push(path);
        }
        if paths.is_empty() {
            return Err("the change has no path".to_owned());
        }
        let (rules, targets) = self.guarded_by_commit(pushed)?;
        let found = paths.into_iter().find(|path| {
            let lower = path.to_lowercase();
            guarded(path, &rules) || targets.iter().any(|t| at_or_below(&lower, t))
        });
        match found {
            Some(path) => Err(format!("the change has the path {path}")),
            None => Ok(()),
        }
    }

    /// Reads the commit `pushed`. Gives the text of its rules files in small
    /// letters, and the targets of its links at a guarded path.
    ///
    /// # Errors
    /// Gives the cause if `git` cannot read one of them, or if such a link is
    /// not direct.
    fn guarded_by_commit(&self, pushed: &str) -> Result<(String, Vec<String>), String> {
        let tree = ["ls-tree", "-r", "-z", "--full-tree", pushed];
        let tree = self.clean_text(&tree, "the files of the commit")?;
        let files = tree.split_terminator('\0').filter_map(|line| {
            let (head, path) = line.split_once('\t')?;
            let mut words = head.split(' ');
            Some((words.next()?, words.nth(1)?, path))
        });
        let files: Vec<(&str, &str, &str)> = files.collect();
        let blob = |id: &str, path: &str| self.clean_text(&["cat-file", "blob", id], path);
        let mut rules = String::new();
        for (_, id, path) in &files {
            if rules_file(&path.to_lowercase()) {
                rules.push_str(&blob(id, path)?.to_lowercase());
                rules.push('\n');
            }
        }
        let links = files.iter().filter(|(mode, ..)| *mode == LINK);
        let all: BTreeSet<String> = links.clone().map(|(.., p)| p.to_lowercase()).collect();
        let mut targets = Vec::new();
        for (_, id, path) in links.filter(|(.., path)| guarded(path, &rules)) {
            let target = direct_target(path, &blob(id, path)?, &all);
            let bad = || format!("the link {path} at a guarded path is not direct");
            targets.push(target.ok_or_else(bad)?);
        }
        Ok((rules, targets))
    }

    /// The output of a `git` command in the clean copy. `what` names the thing
    /// that the command reads.
    fn clean_text(&self, args: &[&str], what: &str) -> Result<String, String> {
        let mut git = walled_git(&self.dir.join("clean"));
        let out = git.args(args).output();
        let out = out.map_err(|e| format!("cannot start git: {e}"))?;
        if !out.status.success() {
            return Err(format!("git cannot read {what}"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Counts a new attack, gives its correction step new tries, and gives
    /// the name of the attack step that starts again. With a team, that is
    /// the first attack of the team, and each check and correction behind the
    /// team gets new tries.
    fn attack_again(&mut self, graph: &Graph) -> Result<String> {
        let lines = json_lines(&self.dir.join("log.jsonl"));
        let names: Vec<&str> = attacks(graph, &lines)
            .into_iter()
            .filter_map(|at| lines[at]["step"].as_str())
            .collect();
        let first = names.first().context("there is no attack")?;
        for name in &names {
            let step = graph.step(name)?;
            let mut fixes: Vec<&String> = step.on_bad.iter().collect();
            let behind = step.on_bad.iter().chain(&step.next);
            for check in behind.filter(|n| is_check(graph, n)) {
                fixes.push(check);
                fixes.extend(&graph.step(check)?.on_bad);
            }
            for fix in fixes {
                self.state.tries.insert(fix.clone(), 0);
            }
        }
        self.state.attacks += 1;
        Ok((*first).to_owned())
    }

    /// Checks that each paper is as its writer left it. It does not compare a
    /// paper that `step` writes, because the step writes it again.
    ///
    /// # Errors
    /// Gives an error that names a changed paper, or one that it cannot read.
    fn check_papers(&self, step: &Step) -> Result<()> {
        let papers = step.reads.iter().chain(self.state.prints.keys());
        for paper in papers.filter(|p| !step.writes.contains(p)) {
            if self.state.prints.get(paper) != Some(&fingerprint(&self.paper(paper))?) {
                bail!("the paper {paper} is {CHANGED}");
            }
        }
        Ok(())
    }

    /// Does the waits before a step that is not a fan: each part of a fan
    /// waits alone. After a wait, `since` is the start of the work, and the
    /// papers get a new check.
    ///
    /// # Errors
    /// Gives an error if it cannot write the notebook, or if a paper changed
    /// during the wait.
    fn wait_to_start(&mut self, name: &str, step: &Step, graph: &Graph) -> Result<()> {
        if step.kind == Kind::Fan {
            return Ok(());
        }
        (self.held, self.waited) = self.admit(name, step, graph);
        if !self.waited.is_zero() {
            self.state.since = Some(log::now()?);
            self.save()?;
            self.check_papers(step)?;
        }
        Ok(())
    }

    /// Waits for the load of `busy`, and then for the position of a step with
    /// `one_at_a_time`. After a wait for the position it reads the load again.
    /// A run does not hold the position while it waits for the load. It gives
    /// the position and the time of all waits.
    fn admit(&self, name: &str, step: &Step, graph: &Graph) -> (Option<FolderLock>, Duration) {
        let busy = graph.busy_for(name);
        // With the checks of GitHub, a command step runs no test.
        let wants =
            step.one_at_a_time && (step.kind != Kind::Command || graph.checks == Checks::Local);
        let high = |spent| busy.and_then(|b| Some((b, high_load(name, b, spent)?)));
        // The maximum counts all waits for the load of this start.
        let (mut spent, mut position) = (Duration::ZERO, Duration::ZERO);
        let mut wait = high(spent);
        loop {
            if let Some((busy, load)) = wait {
                spent += self.wait_load(name, busy, load, spent);
            }
            let (held, waited) = self.take_position(name, wants);
            position += waited;
            wait = if waited.is_zero() { None } else { high(spent) };
            if wait.is_none() {
                return (held, spent + position);
            }
            drop(held);
        }
    }

    /// Waits until the load is not above the limit, up to the remaining time
    /// of the maximum. `load` is the high load at the start, and `spent` is the
    /// time of the earlier waits for the load. It gives the time of this wait.
    fn wait_load(&self, name: &str, busy: &Busy, mut load: f64, spent: Duration) -> Duration {
        let (begin, limit) = (Instant::now(), busy.max_load);
        let left = maximum(busy).saturating_sub(spent);
        let latest = unix_now() + left.as_secs_f64();
        let cause = Cause::Load {
            load,
            limit,
            latest,
        };
        log::warn(&format!(
            "step {name} waits for the load of the computer: {load}, limit {limit}. It starts in {} at the latest.",
            minutes(left.as_secs_f64())
        ));
        let more = json!({"load": load, "limit": limit, "minutes_left": left.as_secs_f64() / 60.0});
        self.begin_wait(name, cause, more);
        let tool = sysctl();
        let (mut pause, mut bad) = (FIRST_PAUSE, 0);
        let at_maximum = loop {
            thread::sleep(pause.min(left.saturating_sub(begin.elapsed())));
            match read_load(&tool, READ_LIMIT) {
                Ok(now) if now <= limit => break false,
                Ok(now) => (load, bad) = (now, 0),
                Err(e) => {
                    bad += 1;
                    if bad == BAD_READS {
                        log::warn(&format!(
                            "step {name} starts, because {BAD_READS} reads of the load were bad: {e:#}"
                        ));
                        break false;
                    }
                }
            }
            let remaining = left.saturating_sub(begin.elapsed());
            if remaining.is_zero() {
                break true;
            }
            pause = load_pause(pause, remaining);
        };
        let waited = begin.elapsed();
        if at_maximum {
            let time = log::count((spent + waited).as_secs(), "second");
            log::warn(&format!(
                "step {name} starts with a high load after a wait of {time}: the load is {load}, and the limit is {limit}."
            ));
        }
        self.end_wait(name, "load", at_maximum);
        waited
    }

    /// Puts the line of the wait into the sign, and then writes the event
    /// `waits` with the fields of `more`.
    fn begin_wait(&self, step: &str, cause: Cause, mut more: Value) {
        let why = cause.why();
        let sign = Sign {
            step: step.to_owned(),
            cause,
        };
        change_sign(&self.dir, |lines| lines.push(json!(sign).to_string()));
        more["step"] = step.into();
        more["why"] = why.into();
        log::event(&self.dir, "waits", more);
    }

    /// Removes the line of the wait from the sign, and then writes the event
    /// `took_position`.
    fn end_wait(&self, step: &str, why: &str, at_maximum: bool) {
        change_sign(&self.dir, |lines| {
            let own = |line: &String| {
                let sign = serde_json::from_str::<Sign>(line);
                sign.is_ok_and(|s| s.step == step && s.cause.why() == why)
            };
            if let Some(at) = lines.iter().position(own) {
                lines.remove(at);
            }
        });
        let mut fields = json!({"step": step, "why": why});
        if at_maximum {
            fields["at_maximum"] = true.into();
        }
        log::event(&self.dir, "took_position", fields);
    }

    /// For a step that `wants` the position, waits for it and takes it.
    /// The position is a lock of the system, so it is free after a kill. With
    /// an error it prints one line, and the step works with no position. It
    /// also gives the time of the wait, which is zero with no wait.
    // ponytail: no sequence of the runs that wait. Add one if a run waits long.
    fn take_position(&self, name: &str, wants: bool) -> (Option<FolderLock>, Duration) {
        let Some(path) = self.position.as_deref().filter(|_| wants) else {
            return (None, Duration::ZERO);
        };
        let (mut begin, mut pause) = (None::<Instant>, FIRST_PAUSE);
        let held = loop {
            // A new open file for each try: the lock is on the open file.
            let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
            let file = folder.and_then(|()| {
                let mut options = fs::OpenOptions::new();
                options.append(true).create(true).open(path)
            });
            let taken = file.map_err(fs::TryLockError::Error);
            match taken.and_then(FolderLock::take) {
                Ok(lock) => break Some(lock),
                Err(fs::TryLockError::WouldBlock) => {
                    if begin.is_none() {
                        begin = Some(Instant::now());
                        self.begin_wait(name, Cause::Position, json!({}));
                    }
                    thread::sleep(pause);
                    pause = next_pause(pause);
                }
                Err(fs::TryLockError::Error(e)) => {
                    let file = path.display();
                    log::warn(&format!("no test position, because of {file}: {e}"));
                    break None;
                }
            }
        };
        let Some(begin) = begin else {
            return (held, Duration::ZERO);
        };
        self.end_wait(name, "position", false);
        (held, begin.elapsed())
    }

    /// Gives the result of the commands of `skip_if`, if all of them are good.
    fn skipped(&self, name: &str, step: &Step, graph: &Graph) -> Result<Option<Outcome>> {
        if step.skip_if.is_empty() {
            return Ok(None);
        }
        let skip = self.commands(&step.skip_if, None, graph)?;
        if !skip.ok {
            return Ok(None);
        }
        log::event(&self.dir, "skipped", json!({"step": name}));
        Ok(Some(skip))
    }

    /// Gives the number of this try of the step `name`, and the text of its
    /// line `history`. There can be no such line, or an error of its commands.
    /// Then the number is 1 above the count of before, and there is no text.
    fn next_try(&self, name: &str, step: &Step, graph: &Graph) -> (u32, String) {
        let count = self.state.tries.get(name).copied().unwrap_or_default();
        let counted = (count.saturating_add(1), String::new());
        if step.history.is_empty() {
            return counted;
        }
        let told = self.commands(&step.history, None, graph).and_then(|said| {
            let text = said.summary;
            ensure!(said.ok, "{text}");
            let (first, others) = text.split_once('\n').unwrap_or((&text, ""));
            let number = first.parse().context("the first line is not a number")?;
            Ok((number, others.to_owned()))
        });
        told.unwrap_or_else(|e| {
            // The error can have the full text of a command.
            let cause = shown(&format!("{e:#}"), LAST_CHARS);
            log::warn(&format!("step {name}: no number from history: {cause}"));
            counted
        })
    }

    /// Makes the `Guard` of the step `name` before its worker starts. A role
    /// other than the builder and a task with no test command get none. It
    /// writes `untested` into the notebook, so a kill leaves the edits
    /// untested. `untested` is the value from before.
    ///
    /// # Errors
    /// Gives an error if it cannot write the notebook. Then no worker starts.
    fn guard(&mut self, name: &str, step: &Step, untested: bool) -> Result<Option<Guard>> {
        let builder = step.role.as_deref() == Some(BUILDER);
        let Some(test) = test_line(&self.state.task).filter(|_| builder) else {
            return Ok(None);
        };
        let guard = Guard {
            test: test.to_owned(),
            // With no fingerprint, the check needs the test runs.
            before: work_print(&self.dir.join("work")).ok(),
            untested,
            trace: try_files(&self.dir, name).0,
        };
        // Only the hook reads this file. The check works without it.
        let file = guard.trace.with_extension(GUARD_FILE);
        if let Err(e) = fs::write(&file, serde_json::to_string(&guard)?) {
            let line = format!("cannot write the hook file {}: {e}", file.display());
            log::warn(&line);
        }
        self.state.untested = true;
        self.save()?;
        Ok(Some(guard))
    }

    /// Sets `untested` after the workers of `replies` ended.
    fn settle(&mut self, replies: &[Worked]) {
        let found: Vec<bool> = replies.iter().filter_map(|r| r.untested).collect();
        if !found.is_empty() {
            self.state.untested = found.contains(&true);
        }
    }

    /// Gives one worker step to a worker.
    #[allow(clippy::too_many_arguments)] // The two callers have the same values.
    fn work(
        &self,
        name: &str,
        step: &Step,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
        before: Option<&Outcome>,
        guard: Option<&Guard>,
    ) -> Worked {
        let role = step.role.as_deref().unwrap_or_default();
        let filled = fs::read_dir(self.dir.join("work")).is_ok_and(|mut d| d.next().is_some());
        if !filled {
            return Worked {
                untested: guard.map(|g| g.untested),
                ..Worked::broke(anyhow!(EMPTY))
            };
        }
        let (result, numbers) = worker.run_counted(&Job {
            task: &self.state.task,
            step: name,
            ste: &graph.ste,
            rules: &roles.join(format!("{role}.md")),
            dir: &self.dir,
            reads: &step.reads,
            writes: &step.writes,
            provider: step.provider,
            model: step.model.as_deref(),
            effort: step.effort.as_deref(),
            before,
            changed: &self.changed(name),
        });
        let shells = numbers.shells.as_deref().filter(|_| step.exit_codes);
        let said_good = result.as_ref().is_ok_and(|o| o.ok);
        let cover = step.full_tests.then(|| cover_script(&self.dir)).flatten();
        let mut result =
            result.map(|o| exit_check(&self.state.task, o, shells, cover.as_deref(), &self.dir));
        let untested = guard.map(|guard| {
            // Each actual provider part makes this file before its provider starts.
            if !guard.trace.exists() {
                return guard.untested;
            }
            let Ok(outcome) = &mut result else {
                return true;
            };
            let Err(line) = guard.check() else {
                return false;
            };
            if outcome.ok {
                outcome.ok = false;
                outcome.summary = format!("{line}\n{}", outcome.summary);
            }
            true
        });
        Worked {
            result,
            numbers,
            waited: Duration::ZERO,
            said_good,
            untested,
        }
    }

    /// The files of each paper that has a fingerprint, as they are at this moment.
    // A paper that is not readable is not there. The next step stops for it.
    fn snapshot(&self) -> Seen {
        let papers = self.state.prints.keys();
        let read = |p: &String| Some((p.clone(), file_prints(&self.paper(p)).ok()?));
        papers.filter_map(read).collect()
    }

    /// One line for each paper with a new, changed or removed file since the
    /// last run of the step `name`. A first run gets no line.
    fn changed(&self, name: &str) -> Vec<String> {
        let Some(old) = self.state.seen.get(name) else {
            return Vec::new();
        };
        let mut lines = Vec::new();
        for (paper, now) in self.snapshot() {
            let before = old.get(&paper).cloned().unwrap_or_default();
            let all: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
            let differ = all.into_iter().filter(|f| before.get(*f) != now.get(*f));
            let files: Vec<String> = differ.map(|f| format!("`{f}`")).collect();
            if !files.is_empty() {
                let files = files.join(", ");
                lines.push(format!("the paper `{paper}` changed: {files}"));
            }
        }
        lines
    }

    /// Does the parts of a fan step. The result is good only if all the parts
    /// are good. The summary has the result of each part. A part gets one
    /// second check if its worker said good and its exit codes are bad. After
    /// a stop or a kill, the fan goes on with the results in the notebook.
    fn fan(
        &mut self,
        step: &Step,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
        before: Option<&Outcome>,
    ) -> Result<Outcome> {
        if self.state.kept.is_empty() && !step.keep_if_only.is_empty() {
            self.state.fan_mark = self.mark();
            self.reuse(step, graph)?;
        }
        // First the parts with no result work, and then the second checks.
        while self.parts(step, graph, roles, worker, before)? {}
        self.state.no_second_check.clear();
        let results = std::mem::take(&mut self.state.kept);
        let mark = self.state.fan_mark.take();
        self.state.last_fan = mark.map(|m| (m, results.clone()));
        let (mut ok, mut summary) = (true, String::new());
        for name in &step.fan {
            let outcome = results.get(name);
            let outcome = outcome.with_context(|| format!("the fan part {name} has no result"))?;
            ok &= outcome.ok;
            let word = if outcome.ok { "good" } else { "bad" };
            let _ = writeln!(summary, "{name} ({word}): {}", outcome.summary);
        }
        Ok(Outcome { ok, summary })
    }

    /// The state of the work at this moment. With an error there is none, so
    /// each fan part runs.
    fn mark(&self) -> Option<Mark> {
        let work = self.dir.join("work");
        let head = Command::new("git")
            .args(["--git-dir=.git", "rev-parse", "--verify", "HEAD"])
            .env("GIT_ALLOW_PROTOCOL", "none")
            .current_dir(&work)
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        Some(Mark {
            head: String::from_utf8_lossy(&head.stdout).into_owned(),
            work: work_print(&work).ok()?,
            prints: self.state.prints.clone(),
        })
    }

    /// Keeps the good results of the last fan if it was bad, and after it only
    /// papers of `keep_if_only` changed. A part that reads such a paper runs.
    ///
    /// # Errors
    /// Gives an error if it cannot write the log.
    fn reuse(&mut self, step: &Step, graph: &Graph) -> Result<()> {
        let (Some((old, results)), Some(now)) = (&self.state.last_fan, &self.state.fan_mark) else {
            return Ok(());
        };
        let names = old.prints.keys().chain(now.prints.keys());
        let changed: Vec<&String> = names
            .filter(|p| old.prints.get(*p) != now.prints.get(*p))
            .collect();
        let only = !changed.is_empty() && changed.iter().all(|p| step.keep_if_only.contains(p));
        let same = old.head == now.head && old.work == now.work;
        if !only || !same || results.values().all(|o| o.ok) {
            return Ok(());
        }
        let reads = |n: &String| {
            let part = graph.steps.get(n);
            part.is_none_or(|s| s.reads.iter().any(|r| changed.contains(&r)))
        };
        for name in step.fan.iter().filter(|n| !reads(n)) {
            if let Some(good) = results.get(name).filter(|o| o.ok) {
                let text = format!("Kept from the check before: {}", good.summary);
                log::record(&self.dir, name, true, &text, Instant::now(), None)?;
                self.state.kept.insert(name.clone(), good.clone());
            }
        }
        Ok(())
    }

    /// Does the fan parts with no kept result at the same time, and waits for
    /// all of them. If each part has a result, it does the second checks. It
    /// writes the results into the notebook, also if a different part gives no
    /// result. It gives `false` if no part had work.
    ///
    /// # Errors
    /// Gives an error that names each part with no result.
    // ponytail: the log gives each part the time of all parts of its try.
    fn parts(
        &mut self,
        step: &Step,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
        before: Option<&Outcome>,
    ) -> Result<bool> {
        let start = Instant::now();
        let (kept, closed) = (&self.state.kept, &self.state.no_second_check);
        let missing = |n: &&String| !kept.contains_key(*n);
        let waits = |n: &&String| kept.get(*n).is_some_and(|o| !o.ok) && !closed.contains(*n);
        let mut names: Vec<&String> = step.fan.iter().filter(missing).collect();
        let first = !names.is_empty();
        if !first {
            names = step.fan.iter().filter(waits).collect();
        }
        if names.is_empty() {
            return Ok(false);
        }
        let (mut guards, untested) = (Vec::new(), self.state.untested);
        for name in &names {
            guards.push(self.guard(name, graph.step(name)?, untested)?);
        }
        let kept = &self.state.kept;
        let results: Vec<Worked> = thread::scope(|scope| {
            // A second check gets the first result of its part.
            let part = |name: &String, guard: Option<&Guard>| match graph.step(name) {
                Ok(s) => {
                    let before = kept.get(name).or(before);
                    // Free at the end of this part. A fan part has no `skip_if`,
                    // and `test-kept` reads no result of a fan part.
                    let (_position, waited) = self.admit(name, s, graph);
                    let checked = if waited.is_zero() {
                        Ok(())
                    } else {
                        self.check_papers(s)
                    };
                    let reply = match checked {
                        Ok(()) => self.work(name, s, graph, roles, worker, before, guard),
                        Err(e) => Worked::broke(e),
                    };
                    Worked { waited, ..reply }
                }
                Err(e) => Worked::broke(e),
            };
            let parts = names.iter().zip(&guards);
            let parts = parts.map(|(n, g)| scope.spawn(move || part(n, g.as_ref())));
            let parts: Vec<_> = parts.collect();
            let broke = || Worked::broke(anyhow!("it broke"));
            let end = |p: thread::ScopedJoinHandle<_>| p.join().unwrap_or_else(|_| broke());
            parts.into_iter().map(end).collect()
        });
        self.settle(&results);
        // The time of the fan does not have the shortest wait of its parts.
        self.waited += results.iter().map(|r| r.waited).min().unwrap_or_default();
        // All the parts ended. Their numbers go into the total in one thread.
        for reply in &results {
            self.state.total.add(&reply.numbers);
        }
        let mut broken = Vec::new();
        for (name, reply) in names.into_iter().zip(results) {
            let outcome = match reply.result {
                Ok(outcome) => outcome,
                Err(error) => {
                    broken.push((name, error));
                    continue;
                }
            };
            let (text, numbers) = (&outcome.summary, Some(&reply.numbers));
            let start = start + reply.waited;
            log::record(&self.dir, name, outcome.ok, text, start, numbers)?;
            self.state.seen.insert(name.clone(), self.snapshot());
            let can_check_again = first && reply.said_good;
            if !outcome.ok && !can_check_again {
                self.state.no_second_check.insert(name.clone());
            }
            self.state.kept.insert(name.clone(), outcome);
        }
        if first && !self.state.no_second_check.is_empty() {
            // The fan stays bad, so a second check of a different part has no use.
            let bad = self.state.kept.iter().filter(|(_, o)| !o.ok);
            let bad = bad.map(|(name, _)| name.clone());
            self.state.no_second_check.extend(bad);
        }
        // One write for the results and the list. A kill cannot keep only one.
        self.save()?;
        if broken.len() > 1 {
            let (names, errors): (Vec<&str>, Vec<String>) = broken
                .iter()
                .map(|(name, error)| (name.as_str(), format!("{name}: {error:#}")))
                .unzip();
            let (names, errors) = (names.join(", "), errors.join("\n"));
            bail!("the fan parts {names} gave no result.\n{errors}");
        }
        match broken.pop() {
            Some((name, error)) => Err(error.context(format!("the fan part {name}"))),
            None => Ok(true),
        }
    }

    /// Runs the commands `all` with no shell. It stops at the first command
    /// that gives an error. `{run}` in a word is the run id. `{checks}` in a
    /// word is the value of the sheet line `checks`, and `{macos_opt_in}` is
    /// `true` with the line `macos_checks_let_worker_code_read_tokens: true`.
    /// The word `{ste}` becomes the words of the line `ste`, one argument for
    /// each. With `exit`, each other exit status is an error and not a bad
    /// result. Each command gets the values `CODEUMBRELLA_VERSION`,
    /// `CODEUMBRELLA_SHEET` and `CODEUMBRELLA_ROLES`.
    // ponytail: a command has no time limit. Add one if a command hangs.
    fn commands(&self, all: &[Vec<String>], exit: Option<u8>, graph: &Graph) -> Result<Outcome> {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let checks = match graph.checks {
            Checks::Github => "github",
            Checks::Local => "local",
        };
        let macos = graph.macos_checks_let_worker_code_read_tokens.to_string();
        let mut summary = String::new();
        for words in all {
            let fill = |w: &String| match w.as_str() {
                "{ste}" => graph.ste.clone(),
                _ => vec![
                    w.replace("{run}", &id)
                        .replace("{checks}", checks)
                        .replace("{macos_opt_in}", &macos),
                ],
            };
            let mut words: Vec<String> = words.iter().flat_map(fill).collect();
            if let Some(goal) = &self.state.goal {
                to_trial(&mut words, &trial_branch(goal));
            }
            let (first, others) = words.split_first().context("a command has no words")?;
            let out = Command::new(first)
                .args(others)
                .env(VERSION_VALUE, env!("CARGO_PKG_VERSION"))
                .env(SHEET_VALUE, &self.sheet)
                .env(ROLES_VALUE, &self.roles)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .and_then(|c| with_record(c.id(), &self.dir, || c.wait_with_output()))
                .with_context(|| format!("cannot start the command {first}"))?;
            if !out.status.success() {
                let error = String::from_utf8_lossy(&out.stderr);
                // The error comes first: `status` shows only the start of a note.
                let (error, words) = (error.trim(), words.join(" "));
                let summary = format!("Error: {error}\nThe command `{words}` gave it.");
                let exit = exit.map(i32::from);
                if exit.is_some() && out.status.code() != exit {
                    bail!("{summary}");
                }
                return Ok(Outcome { ok: false, summary });
            }
            let output = String::from_utf8_lossy(&out.stdout);
            output.trim().clone_into(&mut summary);
        }
        Ok(Outcome { ok: true, summary })
    }

    /// The folder of one paper.
    fn paper(&self, name: &str) -> PathBuf {
        self.dir.join("papers").join(name)
    }

    /// Sets the status and the note, and writes the notebook.
    ///
    /// # Errors
    /// Gives an error if it cannot write the notebook.
    pub fn halt(&mut self, status: Status, note: String) -> Result<()> {
        self.state.status = status;
        self.state.note = note;
        self.save()
    }
}

/// The cause for an attack whose bad result starts no correction.
const NO_CORRECTION: &str = "the last attack comes from a step that starts no correction";

/// Tells if the step `name` has the role `role`.
fn has_role(graph: &Graph, name: &str, role: &str) -> bool {
    let step = graph.steps.get(name);
    step.is_some_and(|s| s.role.as_deref() == Some(role))
}

/// Tells if the step `name` checks the result of an attack.
fn is_check(graph: &Graph, name: &str) -> bool {
    has_role(graph, name, "verifier")
}

/// Tells if the step `name` is an attack: a fan with a part of the role
/// `attacker`, or a step of that role that is no fan part.
fn is_attack(graph: &Graph, name: &str) -> bool {
    let attacker = |n: &str| has_role(graph, n, "attacker");
    match graph.steps.get(name) {
        Some(s) if s.kind == Kind::Fan => s.fan.iter().any(|p| attacker(p)),
        _ => {
            attacker(name)
                && !graph
                    .steps
                    .values()
                    .any(|s| s.fan.iter().any(|p| p == name))
        }
    }
}

/// Tells if `line` of the log is the result of an attack.
fn attack_line(graph: &Graph, line: &Value) -> bool {
    let name = line["step"].as_str().unwrap_or_default();
    // The line of a fan with an error has only the note of the stop.
    let stopped = graph.steps.get(name).is_some_and(|s| s.kind == Kind::Fan)
        && line["summary"]
            .as_str()
            .is_some_and(|t| t.starts_with(&format!("Step {name}: ")));
    !stopped && is_attack(graph, name)
}

/// Tells if the step `name` writes `spec` or `tests`.
fn writes_the_plan(graph: &Graph, name: &str) -> bool {
    let step = graph.steps.get(name);
    step.is_some_and(|s| s.writes.iter().any(|w| w == "spec" || w == "tests"))
}

/// Tells if `line` of the log is from a step that writes the plan.
fn writes_plan(graph: &Graph, line: &Value) -> bool {
    writes_the_plan(graph, line["step"].as_str().unwrap_or_default())
}

/// Tells if the `on_bad` line with the step `name` starts a correction,
/// directly or after a check.
fn corrects(graph: &Graph, name: &str) -> bool {
    let after = graph.steps.get(name).and_then(|s| s.on_bad.as_deref());
    writes_the_plan(graph, name)
        || is_check(graph, name) && after.is_some_and(|n| writes_the_plan(graph, n))
}

/// Tells if the `next` lines after `step` go to an attack before the tests
/// question.
fn attack_follows(graph: &Graph, step: &Step) -> bool {
    let next = |n: &&str| graph.steps.get(*n)?.next.as_deref();
    successors(step.next.as_deref(), next)
        .take(graph.steps.len())
        .take_while(|n| *n != TESTS)
        .any(|n| is_attack(graph, n))
}

/// Tells if a plan of this sheet has a team: it has a check of the attacks, or
/// one more attack comes after an attack.
fn team_sheet(graph: &Graph) -> bool {
    graph.steps.iter().any(|(name, step)| {
        is_check(graph, name) || is_attack(graph, name) && attack_follows(graph, step)
    })
}

/// The team of the last attack: the positions in `lines` of the last line of
/// each attack after the last change of the plan before that attack.
fn team(graph: &Graph, lines: &[Value]) -> Vec<usize> {
    let Some(last) = lines.iter().rposition(|l| attack_line(graph, l)) else {
        return Vec::new();
    };
    let change = lines[..last].iter().rposition(|l| writes_plan(graph, l));
    let mut found: Vec<usize> = Vec::new();
    for at in change.map_or(0, |at| at + 1)..=last {
        if attack_line(graph, &lines[at]) {
            found.retain(|other| lines[*other]["step"] != lines[at]["step"]);
            found.push(at);
        }
    }
    found
}

/// The positions in `lines` of the attacks that count: the team of a team
/// sheet, or else the last attack.
fn attacks(graph: &Graph, lines: &[Value]) -> Vec<usize> {
    if team_sheet(graph) {
        return team(graph, lines);
    }
    let last = lines.iter().rposition(|l| attack_line(graph, l));
    last.into_iter().collect()
}

/// Gives the cause if the result `line` of `step` is bad or not complete.
fn judge_attack(step: Option<&Step>, line: &Value) -> Result<(), String> {
    let summary = line["summary"].as_str().unwrap_or_default();
    // The report of a fan starts with a part name, so each part gets its
    // own look.
    let cut = step.into_iter().flat_map(|s| &s.fan).find_map(|part| {
        let head = format!("{part} (good): ");
        let at = summary.find(&format!("{head}Not complete:"))?;
        summary.get(at + head.len()..)
    });
    if let Some(cut) = cut {
        return Err(one_line(cut));
    }
    if line["ok"] != true || summary.starts_with("Not complete:") {
        return Err(one_line(summary));
    }
    Ok(())
}

/// The lines of the log, for a proof. A line that is not readable is an error.
fn log_lines(path: &Path) -> Result<Vec<Value>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("the log is not readable: {e}");
    let text = fs::read_to_string(path).map_err(|e| bad(&e))?;
    let read = |line| serde_json::from_str(line).map_err(|e| bad(&e));
    text.lines().map(read).collect()
}

/// The text of the last log line of the step `name`.
fn last_text<'a>(log: &'a [Value], name: &str) -> Result<&'a str, String> {
    let line = log.iter().rfind(|l| l["step"] == name);
    let text = line.and_then(|l| l["summary"].as_str());
    text.ok_or_else(|| format!("there is no text of {name}"))
}

/// The line with no spaces and marks of a list, a heading or bold text at its
/// start.
fn unmarked(line: &str) -> &str {
    let mark = |c: char| c.is_whitespace() || "-*+#>_\u{feff}".contains(c);
    let rest = line.trim_start_matches(mark);
    let number = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    match number.strip_prefix(['.', ')']) {
        Some(after) if number.len() < rest.len() => after.trim_start_matches(mark),
        _ => rest,
    }
}

/// Tells if `line` starts with `head`. Capitals make no difference.
fn starts_in_any_case(line: &str, head: &str) -> bool {
    line.get(..head.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(head))
}

/// Tells if `line` tells that the words checker did not check a text.
fn not_checked(line: &str) -> bool {
    line.trim_start().starts_with("not checked:")
}

/// Tells if `line` is a line for the person.
fn for_person(line: &str) -> bool {
    starts_in_any_case(unmarked(line), "For the person")
}

/// Tells if `line` tells that a check did not run, also in a kept result.
fn not_run(line: &str) -> bool {
    let line = unmarked(line);
    let kept = line.strip_prefix("Kept from the check before: ");
    kept.map_or(line, unmarked).starts_with("Not run:")
}

/// The word, if it names an example: `E` and digits.
fn example(word: &str) -> Option<&str> {
    let digits = word.strip_prefix('E')?;
    let all = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    all.then_some(word)
}

/// Gives the cause if an example of `spec` has no good result in the lines
/// `said` of the user.
fn judge_examples(spec: &str, said: &[&str]) -> Result<(), String> {
    let mut lines = spec.lines();
    if !lines.any(|l| l.trim_end() == "## Examples for a user") {
        return Err("spec.md has no part with examples".to_owned());
    }
    let after: Vec<&str> = lines.collect();
    let words = after
        .iter()
        .flat_map(|l| l.split(|c: char| !c.is_alphanumeric()));
    let examples: BTreeSet<&str> = words.filter_map(example).collect();
    if examples.is_empty() && !after.iter().any(|l| l.starts_with("No example:")) {
        return Err("spec.md has no example and no cause for that".to_owned());
    }
    let differs = |l: &&str| {
        let head = unmarked(l).split_once(": differs:");
        head.is_some_and(|(name, _)| example(name.trim_end_matches('*')).is_some())
    };
    if said.iter().any(differs) {
        return Err("an example has a result that differs".to_owned());
    }
    for name in examples {
        let agrees = format!("{name}: agrees:");
        if !said.iter().any(|l| l.starts_with(&agrees)) {
            return Err(format!("the example {name} has no good result"));
        }
    }
    Ok(())
}

/// Tells if only the person can approve a change of `path`: a locked folder, a
/// rules page, or a `.md` file that `rules` names. `rules` is the text of the
/// rules files in small letters. Capitals make no difference.
fn guarded(path: &str, rules: &str) -> bool {
    let path = path.to_lowercase();
    let locked = |part| matches!(part, ".github" | ".claude" | ".codeumbrella");
    let name = path.rsplit('/').next().unwrap_or_default();
    // The two history files change with almost each task.
    let history = matches!(path.as_str(), "changelog.md" | "docs/decisions.md");
    let md = Path::new(&path).extension().is_some_and(|e| e == "md");
    let named = md && !history && rules.contains(name);
    path.split('/').any(locked)
        || rules_file(&path)
        || at_or_below(&path, "docs/rules")
        || at_or_below(&path, "roles")
        || path == "graph.example.yaml"
        || named
}

/// Tells if the path, in small letters, is a rules file of a folder.
fn rules_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    matches!(name, "agents.md" | "agents.override.md" | "claude.md")
}

/// Tells if `path` is `folder` or a path below it.
fn at_or_below(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Gives the target of the link at `path` as a path of the project, in small
/// letters. `links` are all links of the project, in small letters.
///
/// A direct link has its target in the project, no link in the path of its
/// target and no link below its target. For each other link it gives `None`.
fn direct_target(path: &str, target: &str, links: &BTreeSet<String>) -> Option<String> {
    if target.starts_with('/') {
        return None;
    }
    let (path, target) = (path.to_lowercase(), target.to_lowercase());
    let mut parts: Vec<&str> = path.split('/').collect();
    parts.pop();
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => {
                parts.push(part);
                // This also examines a link before `..`, which starts at
                // the target of that link.
                if links.contains(&parts.join("/")) {
                    return None;
                }
            }
        }
    }
    let end = parts.join("/");
    let direct = !end.is_empty() && !links.iter().any(|l| at_or_below(l, &end));
    direct.then_some(end)
}

/// Makes the trial branch the target of each `set-head origin --auto`, also
/// in a shell text.
fn to_trial(words: &mut [String], branch: &str) {
    let text = "set-head origin --auto";
    let new = format!("set-head origin {branch}");
    for i in 0..words.len() {
        let own = i >= 2 && words[i - 2] == "set-head" && words[i - 1] == "origin";
        if own && words[i] == "--auto" {
            branch.clone_into(&mut words[i]);
        } else {
            words[i] = words[i].replace(text, &new);
        }
    }
}

/// The cause of a wait, with the values that the sign keeps.
#[derive(Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
enum Cause {
    /// The load of the computer is too high.
    Load {
        /// The load at the start of the wait.
        load: f64,
        /// The limit of the sheet.
        limit: f64,
        /// The latest Unix time of the start of the step, in seconds.
        latest: f64,
    },
    /// A different step has the position.
    Position,
}

impl Cause {
    /// The value of the field `why`.
    fn why(&self) -> &'static str {
        match self {
            Self::Load { .. } => "load",
            Self::Position => "position",
        }
    }
}

/// One line of the sign: one step or fan part that waits.
#[derive(Serialize, Deserialize)]
struct Sign {
    /// The name of the step.
    step: String,
    /// Why it waits.
    #[serde(flatten)]
    cause: Cause,
}

/// The text of the sign of the run folder `dir`. `None`: there is no sign.
fn read_sign(dir: &Path) -> Option<String> {
    let path = dir.join(WAITS);
    match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) => {
            if e.kind() != ErrorKind::NotFound {
                log::warn(&format!("cannot read {}: {e}", path.display()));
            }
            None
        }
    }
}

/// Changes the lines of the sign. The new text goes into a second file first,
/// so `status` reads no part of a text. With no line, the sign goes away.
fn change_sign(dir: &Path, change: impl FnOnce(&mut Vec<String>)) {
    let _lock = log::writes();
    let text = read_sign(dir).unwrap_or_default();
    let mut lines = text.lines().map(str::to_owned).collect();
    change(&mut lines);
    let path = dir.join(WAITS);
    if lines.is_empty() {
        return remove_or_print(&path);
    }
    let new = dir.join(NEW_WAITS);
    let text = format!("{}\n", lines.join("\n"));
    if let Err(e) = fs::write(&new, text).and_then(|()| fs::rename(&new, &path)) {
        log::warn(&format!("cannot write {}: {e}", path.display()));
    }
}

/// The lines of `status` about the waits of the run folder `dir`. It tells one
/// wait for the load, the one with the latest start, and one wait for the
/// position. A sign with no line comes from an earlier version, and it is a
/// wait for the position.
#[must_use]
pub fn wait_notes(dir: &Path) -> Vec<String> {
    let lock = log::writes();
    let text = read_sign(dir);
    drop(lock);
    let Some(text) = text else {
        return Vec::new();
    };
    let (mut high, mut position) = (None::<(f64, f64, f64)>, text.trim().is_empty());
    for line in text.lines() {
        match serde_json::from_str::<Sign>(line).map(|s| s.cause) {
            Ok(Cause::Load {
                load,
                limit,
                latest,
            }) => {
                if high.is_none_or(|h| latest > h.0) {
                    high = Some((latest, load, limit));
                }
            }
            _ => position = true,
        }
    }
    let mut notes = Vec::new();
    if let Some((latest, load, limit)) = high {
        notes.push(format!(
            "waits for the load of the computer. At the start of the wait the load was {load}, and the limit is {limit}. The step starts in {} at the latest.",
            minutes(latest - unix_now())
        ));
    }
    if position {
        notes.push("waits for the test position. A different run tests now.".to_owned());
    }
    notes
}

/// `seconds` as full minutes for the person. A part of a minute counts as one.
fn minutes(seconds: f64) -> String {
    log::count((seconds / 60.0).ceil().max(0.0), "minute")
}

/// The time from 1970 to this moment. It is 0 with a clock before 1970.
fn since_1970() -> Duration {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default()
}

/// The Unix time of this moment in seconds. It is 0 with a clock before 1970.
fn unix_now() -> f64 {
    since_1970().as_secs_f64()
}

/// The maximum time of all waits for the load in one start of a step.
fn maximum(busy: &Busy) -> Duration {
    Duration::from_secs_f64(busy.max_wait_minutes * 60.0)
}

/// The load at this moment, if the step `name` must wait for it. `spent` is
/// the time of the earlier waits. A bad read prints one line, and the step
/// does not wait.
fn high_load(name: &str, busy: &Busy, spent: Duration) -> Option<f64> {
    if spent >= maximum(busy) {
        return None;
    }
    match read_load(&sysctl(), READ_LIMIT) {
        Ok(load) => (load > busy.max_load).then_some(load),
        Err(e) => {
            log::warn(&format!(
                "step {name} starts, because it cannot read the load of the computer: {e:#}"
            ));
            None
        }
    }
}

/// The `sysctl` of `PATH`, or `SYSCTL` if `PATH` has none.
fn sysctl() -> PathBuf {
    let path = env::var_os("PATH").unwrap_or_default();
    let mut found = env::split_paths(&path).map(|dir| dir.join("sysctl"));
    found
        .find(|file| file.is_file())
        .unwrap_or_else(|| SYSCTL.into())
}

/// The load of the last minute, from the command `tool` with the words
/// `-n vm.loadavg`. It is the first number of the output.
///
/// # Errors
/// Gives an error if the command does not start or has a bad exit code. So
/// does a command that does not end before `limit`, and an output with no
/// finite number.
pub fn read_load(tool: &Path, limit: Duration) -> Result<f64> {
    let shown = tool.display();
    let mut child = Command::new(tool)
        .args(["-n", "vm.loadavg"])
        // With a different locale, a number can have a comma.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("cannot start {shown}"))?;
    let (begin, mut pause) = (Instant::now(), FIRST_PAUSE);
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        let left = limit.saturating_sub(begin.elapsed());
        if left.is_zero() {
            child.kill()?;
            child.wait()?;
            bail!("{shown} did not end in its time limit");
        }
        thread::sleep(pause.min(left));
        pause = next_pause(pause);
    };
    ensure!(status.success(), "{shown} gave {status}");
    let mut text = String::new();
    if let Some(mut out) = child.stdout.take() {
        out.read_to_string(&mut text)?;
    }
    let first = text.split_whitespace().find(|word| *word != "{");
    let load = first.and_then(|word| word.parse::<f64>().ok());
    load.filter(|n| n.is_finite())
        .with_context(|| format!("{shown} gave no number"))
}

/// Returns the pause after `pause` in a wait for the load. It is two times as
/// long, up to 5 seconds and not longer than `left`, the remaining time.
#[must_use]
pub fn load_pause(pause: Duration, left: Duration) -> Duration {
    (pause * 2).min(LOAD_PAUSE).min(left)
}

/// Compares a good result of a worker with the exit codes of its marked test
/// commands. A bad result, no list `shells` or a task with no line
/// `Test command:` gives the result as it is. A bad check puts its line
/// before the summary of the worker.
fn exit_check(
    task: &str,
    outcome: Outcome,
    shells: Option<&[Shell]>,
    cover: Option<&Path>,
    dir: &Path,
) -> Outcome {
    let (Some(given), Some(shells), true) = (test_line(task), shells, outcome.ok) else {
        return outcome;
    };
    let marked = shells
        .iter()
        .filter_map(|s| Some((s.command.strip_prefix(MARK)?, s)));
    let marked: Vec<(&str, &Shell)> = marked.collect();
    let find = |test: &dyn Fn(&str, &Shell) -> bool| marked.iter().find(|(t, s)| test(t, s));
    let hides =
        |t: &str, s: &Shell| s.hidden == Some(Hidden::Other) || (has_sign(t) && !own(given, t));
    // With the script of the project, a stopped part is no result. The good
    // runs must then run the whole test command.
    let no_result = |t: &str, s: &Shell| {
        cover.is_some() && s.hidden == Some(Hidden::Stopped) && runs_only_parts(given, t)
    };
    let stopped = find(&no_result).is_some();
    let line = if let Some((t, _)) = find(&|_, s| s.hidden == Some(Hidden::Tests)) {
        let t = shown(t, COMMAND_CHARS);
        format!(
            "Failed tests: the provider found failing tests behind a pipe in a marked command, so the step is bad. {ERRORS} The command: `{t}`"
        )
    } else if let Some((t, _)) = find(&hides) {
        let t = shown(t, COMMAND_CHARS);
        format!(
            "Hidden exit code: a marked command can hide the exit code of the tests. {FAULT} The command: `{t}`"
        )
    } else if let Some((t, s)) = find(&|t, s| {
        let excused = |code| {
            !SHELL_CODES.contains(&code)
                && cover.is_some_and(|c| started_no_test(c, dir, given, t, &marked))
        };
        s.exit
            .is_some_and(|e| e != 0 && !no_result(t, s) && !excused(e))
    }) {
        let (t, n) = (shown(t, COMMAND_CHARS), s.exit.unwrap_or_default());
        if SHELL_CODES.contains(&n) {
            format!(
                "Exit code {n}: the shell could not start the marked test command, or a signal killed it, so the step is bad. {FAULT} The command: `{t}`"
            )
        } else {
            format!(
                "Exit code {n}: the marked test command ended with exit code {n}, so the step is bad. {ERRORS} The command: `{t}`"
            )
        }
    } else if !stopped && find(&|_, s| s.exit == Some(0)).is_none() {
        format!("No test run: the checker ran no command with the mark `{MARK}`. {FAULT}")
    } else if let Some((part, miss)) = cover.and_then(|c| not_covered(c, dir, given, &marked)) {
        match miss {
            Miss::No(cause) if stopped => format!(
                "No test run: Claude stopped a marked command at its time limit, and the checker has no good run of the whole part `{part}`. {cause} Next: run that part again to its end. A test can hang."
            ),
            Miss::No(cause) => format!(
                "No test run: the checker has no good run of the whole part `{part}`. A run of some test targets does not count. {cause} {FAULT}"
            ),
            Miss::Broken(cause) => format!("No test run: {BROKEN} {cause}"),
        }
    } else {
        return outcome;
    };
    let summary = format!("{line}\n{}", outcome.summary);
    Outcome { ok: false, summary }
}

/// Tells if each part of the marked command `text` runs a part of the test
/// command. A part `cd <folder>` does not count.
fn runs_only_parts(given: &str, text: &str) -> bool {
    let clean = given.replace('`', "");
    let whole = needed(&clean);
    let ran = needed(without_log(text.trim()).unwrap_or(text));
    let test_part =
        |(_, has): &(&str, Vec<&str>)| whole.iter().any(|(_, need)| runs_part(has, need));
    !ran.is_empty() && ran.iter().all(test_part)
}

/// Tells if each part of the bad command `text` names no test target. The good
/// commands of `marked` must also run the whole part of the test command. They
/// can come before or after `text`.
fn started_no_test(
    cover: &Path,
    dir: &Path,
    given: &str,
    text: &str,
    marked: &[(&str, &Shell)],
) -> bool {
    let good = good_parts(marked);
    let clean = given.replace('`', "");
    let needed = needed(&clean);
    let bad = parts(without_log(text.trim()).unwrap_or(text));
    let no_target = |part: &&str| {
        let bad = words(part);
        let same = |(_, need): &&(&str, Vec<&str>)| bad.iter().take(2).eq(need.iter().take(2));
        let mut same = needed.iter().filter(same).peekable();
        let answer = |(_, need): &(&str, Vec<&str>)| {
            let answer = covers(cover, dir, &need.join(" "), &bad.join(" "), &good);
            matches!(answer, Ok(true))
        };
        same.peek().is_some() && same.all(answer)
    };
    !bad.is_empty() && bad.iter().all(no_target)
}

/// The parts of the marked commands with a good exit code.
fn good_parts(marked: &[(&str, &Shell)]) -> Vec<String> {
    marked
        .iter()
        .filter(|(_, s)| s.exit == Some(0))
        .flat_map(|(t, _)| parts(without_log(t.trim()).unwrap_or(t)))
        .map(|p| words(p).join(" "))
        .collect()
}

/// The first part of the test command that the good marked commands do not
/// run in full.
fn not_covered(
    cover: &Path,
    dir: &Path,
    given: &str,
    marked: &[(&str, &Shell)],
) -> Option<(String, Miss)> {
    let good = good_parts(marked);
    let clean = given.replace('`', "");
    needed(&clean).into_iter().find_map(|(part, need)| {
        let miss = covers(cover, dir, &need.join(" "), "", &good).err()?;
        Some((shown(part, COMMAND_CHARS), miss))
    })
}

/// The script of the project that knows the test tool, if the project has it.
/// No worker can write it. `dir` is the run folder.
fn cover_script(dir: &Path) -> Option<PathBuf> {
    fs::canonicalize(dir.join("../../test-cover")).ok()
}

/// Why the script of the project gave no yes.
enum Miss {
    /// The script says no, with its cause.
    No(String),
    /// The script did not work, so it says nothing about the runs.
    Broken(String),
}

/// Asks the script `cover` if the commands `good` together run the whole part
/// `need`. With `bad`, it also asks if `bad` runs only some tests of `need`.
/// The script gives the exit status 0 for yes and `SAYS_NO` for no. It gives
/// `NO_TARGET` for a yes with a `bad` that names no test target: then `true`.
fn covers(cover: &Path, dir: &Path, need: &str, bad: &str, good: &[String]) -> Result<bool, Miss> {
    let broken = |e: std::io::Error| Miss::Broken(shown(&e.to_string(), ERROR_CHARS));
    let mut child = Command::new(cover)
        .args([need, bad])
        .current_dir(dir.join("work"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(broken)?;
    // A script that ends before it reads gives a write error. The exit counts.
    if let Some(mut pipe) = child.stdin.take() {
        pipe.write_all(good.join("\n").as_bytes()).ok();
    }
    let out = child.wait_with_output().map_err(broken)?;
    let said = shown(String::from_utf8_lossy(&out.stderr).trim(), ERROR_CHARS);
    match out.status.code() {
        Some(0) => Ok(false),
        Some(NO_TARGET) => Ok(true),
        Some(SAYS_NO) => Err(Miss::No(said)),
        _ => Err(Miss::Broken(format!("{}: {said}", out.status))),
    }
}

/// The parts of the test command that need a run, each with its words.
fn needed(clean: &str) -> Vec<(&str, Vec<&str>)> {
    parts(clean)
        .into_iter()
        .map(|p| (p, words(p)))
        .filter(|(_, w)| w.first().is_some_and(|f| *f != "cd"))
        .collect()
}

/// The text of the line `Test command:` of a task.
#[must_use]
pub fn test_line(task: &str) -> Option<&str> {
    task.lines().find_map(|l| l.strip_prefix("Test command:"))
}

/// Tells if the line `given` of the task has the marked command `text`. The
/// command needs no sign that the line has after it. A command with one `&` at
/// its end never counts, also if the line has that `&`.
fn own(given: &str, text: &str) -> bool {
    let text = text.trim();
    // The shell does not wait for a command with one `&` at its end.
    if text.ends_with('&') && !text.ends_with("&&") {
        return false;
    }
    let part = |t: &str| !t.is_empty() && given.contains(t);
    part(text) || without_log(text).is_some_and(part)
}

/// Tells if `c` is a control character, or a character that changes the
/// direction or the line of a text.
#[must_use]
pub fn control_or_direction(c: char) -> bool {
    let direction = matches!(c, '\u{61C}' | '\u{200E}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    c.is_control() || direction
}

/// The first `count` characters of `text`, with a space for each control or
/// direction character.
fn shown(text: &str, count: usize) -> String {
    let cut = text.chars().take(count);
    cut.map(|c| if control_or_direction(c) { ' ' } else { c })
        .collect()
}

impl Guard {
    /// Checks that each part of the test command has a good run after the
    /// last edit of the builder. With no edit in this try and no untested
    /// edit of an earlier try, no run is necessary.
    ///
    /// # Errors
    /// Gives the line for the summary of a bad result.
    fn check(&self) -> Result<(), String> {
        let work = self.trace.with_file_name("work");
        let now = work_print(&work).map_err(|e| {
            let cause = shown(&format!("{e:#}"), ERROR_CHARS);
            format!("No test run: the supervisor cannot read the work files of the builder, so it cannot find an edit after the test run. The cause: {cause}")
        })?;
        if self.before == Some(now) && !self.untested {
            return Ok(());
        }
        // A file that is not there gives no command and no record.
        let trace = fs::read(&self.trace).unwrap_or_default();
        let trace = String::from_utf8_lossy(&trace);
        // The lines of one tool give no act in the format of the other tool.
        let mut acts = claude::acts(&trace);
        acts.extend(codex::acts(&trace));
        let records = fs::read_to_string(self.trace.with_extension(RUNS_FILE));
        let records = records.unwrap_or_default();
        let records = records.lines().filter_map(|l| serde_json::from_str(l).ok());
        let records = records.collect::<Vec<Record>>();
        let dir = self.trace.parent().unwrap_or(Path::new("."));
        let script = cover_script(dir);
        let broken = RefCell::new(None);
        let cover = |need: &str, bad: &str, good: &[String]| {
            let answer = covers(script.as_deref()?, dir, need, bad, good);
            if let Err(Miss::Broken(cause)) = &answer {
                broken.replace(Some(cause.clone()));
            }
            Some(answer.is_ok())
        };
        run_check(&self.test, &acts, &records, now, &cover).map_err(|line| match broken.take() {
            Some(cause) => format!("{line} {BROKEN} {cause}"),
            None => line,
        })
    }
}

/// Checks the marked commands of the builder after its last edit. `given` is
/// the line `Test command:`, and `now` is the fingerprint of the work files.
///
/// # Errors
/// Gives the line for the summary of a bad result.
fn run_check(
    given: &str,
    acts: &[Act],
    records: &[Record],
    now: u64,
    cover: Cover,
) -> Result<(), String> {
    let clean = given.replace('`', "");
    let needed = needed(&clean);
    let commands: Vec<String> = acts
        .iter()
        .map(|a| match a {
            Act::Run { shell, .. } => shell.command.replace('`', ""),
            Act::Edit => String::new(),
        })
        .collect();
    let mut runs: Vec<Marked> = Vec::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for (act, command) in acts.iter().zip(&commands) {
        let Act::Run { shell, id, stop } = act else {
            runs.clear();
            continue;
        };
        let (Some(raw), Some(text)) =
            (shell.command.strip_prefix(MARK), command.strip_prefix(MARK))
        else {
            continue;
        };
        // With no id, the records of one command have the sequence of its runs.
        let count = counts.entry(&shell.command).or_default();
        let record = if id.is_some() {
            records.iter().find(|r| r.id == *id)
        } else {
            let mut same = records.iter().filter(|r| r.command == shell.command);
            same.nth(*count)
        };
        *count += 1;
        // An edit by a shell command came after this run.
        if record.and_then(|r| r.print).is_some_and(|p| p != now) {
            continue;
        }
        let end = match (shell.hidden, shell.exit, stop) {
            (Some(Hidden::Tests), ..) => End::FailedTests,
            (Some(Hidden::Other), ..) => End::Hidden,
            _ if has_sign(raw) && !own(given, raw) && !own(&clean, raw) => End::Hidden,
            (.., Stop::AtMaximum) => End::MaximumStop,
            (.., Stop::Other) | (_, None, _) => End::Stop,
            (_, Some(0), _) => End::Good,
            (_, Some(code), _) => End::Bad(code),
        };
        let main = without_log(text.trim()).unwrap_or(text);
        let words: Vec<Vec<&str>> = parts(main).into_iter().map(words).collect();
        let is_run = |(_, need): &(&str, Vec<&str>)| words.iter().any(|w| runs_part(w, need));
        let numbers = needed.iter().enumerate().filter(|(_, n)| is_run(n));
        runs.push(Marked {
            text,
            runs: numbers.map(|(i, _)| i).collect(),
            words,
            end,
            failed: shell.exit.is_some_and(|e| e != 0),
        });
    }
    stays_bad(&needed, &runs, cover)
}

/// Asks the script of the project, as `covers`. `None`: there is no script.
type Cover<'a> = &'a dyn Fn(&str, &str, &[String]) -> Option<bool>;

/// Looks for a bad run in `runs` that no good run after it removes. It also
/// looks for a part in `needed` with no run.
///
/// # Errors
/// Gives the line for the summary of a bad result.
fn stays_bad(needed: &[(&str, Vec<&str>)], runs: &[Marked], cover: Cover) -> Result<(), String> {
    // The good runs after the run with the number `i`.
    let after = |i: usize| runs.iter().skip(i + 1).filter(|r| r.end == End::Good);
    let good_after = |i: usize, part: &usize| after(i).any(|r| r.runs.contains(part));
    let each_good = |i: usize, r: &Marked| r.runs.iter().all(|p| good_after(i, p));
    // The words of the tests, with no text about the output.
    let is_kept = |w: &&&str| **w != "2>&1";
    let same = |a: &[&str], b: &[&str]| a.iter().filter(is_kept).eq(b.iter().filter(is_kept));
    let same_tests = |i: usize, r: &Marked| {
        let is_test = |w: &&Vec<&str>| needed.iter().any(|(_, need)| runs_part(w, need));
        let good = |w: &Vec<&str>| after(i).any(|g| g.words.iter().any(|o| same(o, w)));
        !r.runs.is_empty() && r.words.iter().filter(is_test).all(good)
    };
    let find = |bad: &dyn Fn(usize, &Marked) -> bool| {
        let mut all = runs.iter().enumerate();
        let found = all.find(|(i, r)| bad(*i, r));
        found.map(|(_, r)| (shown(r.text, COMMAND_CHARS), r))
    };
    if let Some((t, _)) = find(&|i, r| r.end == End::FailedTests && !same_tests(i, r)) {
        return Err(format!(
            "Failed tests: the tool found failing tests behind a pipe in a marked command of the builder. {ERRORS} Next: repair the code or the test. Then run the same tests with no pipe. The command: `{t}`"
        ));
    }
    // The words of each part of the good runs from the run with the number `i`.
    let good_from = |i: usize| {
        let good = runs.iter().skip(i).filter(|r| r.end == End::Good);
        let each = good.flat_map(|r| &r.words);
        each.map(|w| w.join(" ")).collect::<Vec<String>>()
    };
    // Each part of the bad run has a good run after it: with the same words, or
    // the whole part of the test command that it runs some tests of.
    let whole_after = |i: usize, r: &Marked| {
        let good = good_from(i + 1);
        r.words.iter().all(|w| {
            let text = w.join(" ");
            good.contains(&text)
                || needed.iter().any(|(_, need)| {
                    let whole = need.join(" ");
                    runs_part(w, need) && cover(&whole, &text, &good) == Some(true)
                })
        })
    };
    // A hidden command with no part needs a good run of one part after it.
    // With a bad exit code, a part with no tests can be the one that failed.
    let removed = |i: usize, r: &Marked| {
        each_good(i, r) && after(i).any(|g| !g.runs.is_empty()) && (!r.failed || whole_after(i, r))
    };
    if let Some((t, _)) = find(&|i, r| r.end == End::Hidden && !removed(i, r)) {
        return Err(format!(
            "Hidden exit code: a marked command of the builder can hide the exit code of the tests. Next: run that part again, with no sign that hides the exit code. The command: `{t}`"
        ));
    }
    let bad_exit = |i: usize, r: &Marked| match r.end {
        End::Bad(code) if SHELL_CODES.contains(&code) => !each_good(i, r),
        End::Bad(_) => {
            !r.runs.is_empty() && !after(i).any(|g| g.words == r.words) && !whole_after(i, r)
        }
        _ => false,
    };
    if let Some((t, r)) = find(&bad_exit)
        && let End::Bad(code) = r.end
    {
        let next = if SHELL_CODES.contains(&code) {
            "The shell could not start it, or a signal killed it. Next: correct the command and run it again."
        } else {
            "Next: repair the code or the test, and run the same command again."
        };
        return Err(format!(
            "Exit code {code}: a marked test command of the builder ended with exit code {code}. {next} The command: `{t}`"
        ));
    }
    for (i, (part, _)) in needed.iter().enumerate() {
        let count = |end: &End| {
            let ended = runs.iter().filter(|r| r.end == *end);
            ended.filter(|r| r.runs.contains(&i)).count()
        };
        let stopped = count(&End::MaximumStop) >= MAX_STOPS;
        let stop_stays = |n: usize, r: &Marked| {
            let stop = r.end == End::Stop || (r.end == End::MaximumStop && !stopped);
            stop && r.runs.contains(&i) && !good_after(n, &i)
        };
        let ran = stopped || count(&End::Good) > 0;
        if !ran || find(&stop_stays).is_some() {
            let part = shown(part, usize::MAX);
            return Err(format!(
                "No test run: the builder has no complete run of `{part}` after its last edit. An edit of an earlier try with no good test run counts too. Next: run `{MARK}{part}`. If this part has test targets, run only the test targets that your change can break, each one in full."
            ));
        }
    }
    Ok(())
}

/// The parts of a shell text between `&&`, `;`, `|` and line ends.
fn parts(text: &str) -> Vec<&str> {
    let ends = text
        .split("&&")
        .flat_map(|t| t.split([';', '|', '\n', '\r']));
    ends.map(str::trim).filter(|p| !p.is_empty()).collect()
}

/// The words of one part, without the values `NAME=text` before the command.
/// A space between two quotation marks does not end a word.
fn words(part: &str) -> Vec<&str> {
    let mut quote = None;
    let ends = part.split(|c: char| {
        match quote {
            Some(q) if q == c => quote = None,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => {}
        }
        quote.is_none() && c.is_whitespace()
    });
    let name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let value = |w: &&str| {
        let found = w.split_once('=');
        found.is_some_and(|(n, _)| !n.is_empty() && n.chars().all(name))
    };
    ends.filter(|w| !w.is_empty()).skip_while(value).collect()
}

/// Tells if the words `has` run the part with the words `need`. The first
/// two words are the same, and `has` also has each other word.
fn runs_part(has: &[&str], need: &[&str]) -> bool {
    let start = &need[..need.len().min(2)];
    has.starts_with(start) && need.iter().all(|w| has.contains(w))
}

/// Tells if the rules page `rules` is that of the builder.
pub(crate) fn is_builder(rules: &Path) -> bool {
    rules.ends_with(format!("{BUILDER}.md"))
}

/// The environment values for the hook of the builder. `trace` is the
/// `trace` file of the try, and `limit` is the limit of the step. The worker
/// starts at this moment. A different role gets none.
pub(crate) fn hook_env(
    rules: &Path,
    trace: &Path,
    limit: Duration,
) -> Vec<(&'static str, OsString)> {
    // With no path of this command, the hook does nothing.
    match env::current_exe() {
        Ok(bin) if is_builder(rules) => {
            let total = limit.saturating_mul(TOTAL_LIMITS).as_secs();
            let end = since_1970().as_secs().saturating_add(total);
            vec![
                (HOOK_BIN, bin.into()),
                (HOOK_TRACE, trace.into()),
                (HOOK_END, end.to_string().into()),
                (HOOK_LAST, limit.as_secs().to_string().into()),
            ]
        }
        _ => Vec::new(),
    }
}

/// Does the work of the hook of the builder, and gives the text for the
/// tool. A fault or a slow input gives no text.
#[must_use]
pub fn hook() -> Option<String> {
    let (send, answer) = mpsc::channel();
    let reader = thread::spawn(move || send.send(hook_answer()).ok());
    // With no answer, the input can stay open, and a `join` could hang. Then
    // the end of the command ends the thread.
    let text = answer.recv_timeout(HOOK_LIMIT).ok()?;
    reader.join().ok()?;
    text
}

/// Reads the input of the hook, and gives the text for the tool.
fn hook_answer() -> Option<String> {
    let trace = PathBuf::from(env::var_os(HOOK_TRACE)?);
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).ok()?;
    let input: Value = serde_json::from_str(&text).ok()?;
    let event = input["hook_event_name"].as_str()?;
    let answer = match event {
        BEFORE_TOOL => {
            let command = input["tool_input"]["command"].as_str();
            // Only a task with a test command has the file of the `Guard`.
            let late = input["tool_name"] == SHELL_TOOL
                && command.is_some_and(late_mark)
                && trace.with_extension(GUARD_FILE).exists();
            let reason = if late {
                format!(
                    "This test command has text before the mark `{MARK}`, so its result does not count. Write it as `{MARK}<command>`. Put no `cd` and no other command before the mark. A value such as `A=b` comes after the mark."
                )
            } else {
                let good = input["tool_input"]["ok"] == true;
                good.then(|| refusal(&trace)).flatten()?
            };
            json!({"hookSpecificOutput": {"hookEventName": event, "permissionDecision": "deny", "permissionDecisionReason": reason}})
        }
        AT_END => {
            let said = input["last_assistant_message"].as_str()?;
            let said: Outcome = serde_json::from_str(said).ok()?;
            let reason = said.ok.then(|| refusal(&trace)).flatten()?;
            json!({"decision": "block", "reason": reason})
        }
        _ => {
            keep_record(&trace, &input);
            let error = warning(&trace, &input, event);
            let after = [AFTER_TOOL, AFTER_BAD_TOOL].contains(&event);
            let time = after.then(|| time_warning(&trace)).flatten();
            let texts: Vec<String> = [error, time].into_iter().flatten().collect();
            if texts.is_empty() {
                return None;
            }
            json!({"hookSpecificOutput": {"hookEventName": event, "additionalContext": texts.join("\n")}})
        }
    };
    Some(answer.to_string())
}

/// Tells if a command has text before a `MARK` that is shell text at the start
/// of a word. A mark in quotation marks, in a comment or after `<<` is data.
fn late_mark(command: &str) -> bool {
    if command.starts_with(MARK) {
        return false;
    }
    let mut rest = command.as_bytes();
    let mut before = b' ';
    // The open `"` and `(`, the newest one last.
    let mut open = Vec::new();
    while let Some((&byte, mut after)) = rest.split_first() {
        let quoted = open.last() == Some(&b'"');
        let starts_word = b" \t\r\n;&|(".contains(&before);
        let mut last = byte;
        match byte {
            b'\\' => {
                // A `\` at the end of a line joins it with the next one.
                if after.first() == Some(&b'\n') {
                    last = before;
                }
                after = after.get(1..).unwrap_or_default();
            }
            b'"' if quoted => {
                open.pop();
            }
            b'$' if after.first() == Some(&b'(') => {
                open.push(b'(');
                last = b'(';
                after = after.get(1..).unwrap_or_default();
            }
            _ if quoted => {}
            b'"' | b'(' => open.push(byte),
            b')' => {
                open.pop();
            }
            b'\'' => after = past_quote(after, before == b'$'),
            b'#' if starts_word => {
                let end = after.iter().position(|b| *b == b'\n');
                after = end.and_then(|n| after.get(n..)).unwrap_or_default();
            }
            b'<' if after.first() == Some(&b'<') => return false,
            b':' if starts_word && rest.starts_with(MARK.as_bytes()) => return true,
            _ => {}
        }
        before = last;
        rest = after;
    }
    false
}

/// Gives the text after the next `'`. With `escapes`, as in `$'...'`, a `\`
/// takes the next character.
fn past_quote(mut text: &[u8], escapes: bool) -> &[u8] {
    while let Some((&byte, after)) = text.split_first() {
        text = after;
        match byte {
            b'\'' => break,
            b'\\' if escapes => text = after.get(1..).unwrap_or_default(),
            _ => {}
        }
    }
    text
}

/// Gives the warning about the time, one time in a try. It comes in the last
/// part of the total time. A missing or unreadable value gives none.
fn time_warning(trace: &Path) -> Option<String> {
    let seconds = |name| env::var(name).ok()?.parse::<u64>().ok();
    let left = seconds(HOOK_END)?.saturating_sub(since_1970().as_secs());
    if left > seconds(HOOK_LAST)? {
        return None;
    }
    // Only one of the hooks at the same time can make the file. With no
    // record, the warning could come after each tool use.
    fs::File::create_new(trace.with_extension(TIME_FILE)).ok()?;
    let minutes = left / 60;
    Some(format!(
        "Minutes left: {minutes}. The supervisor stops this step at its time limit. Start no new part of the work. Commit your complete work. Then do each necessary marked test run, and give your result. If these runs cannot end in time, give `ok: false`. The summary then names each run that did not end."
    ))
}

/// Checks a good result as the supervisor does. A bad check gives the text
/// for the worker, `MAX_REFUSED` times at the maximum in one try.
fn refusal(trace: &Path) -> Option<String> {
    let text = fs::read_to_string(trace.with_extension(GUARD_FILE)).ok()?;
    let mut guard: Guard = serde_json::from_str(&text).ok()?;
    trace.clone_into(&mut guard.trace);
    let line = guard.check().err()?;
    let file = trace.with_extension(REFUSED_FILE);
    let before = fs::read_to_string(&file).unwrap_or_default();
    if before.lines().count() >= MAX_REFUSED {
        return None;
    }
    // With no count, a refusal could come again and again.
    log::append(&file, "refused\n").ok()?;
    Some(format!(
        "{line}\nThe supervisor does not accept this good result. Run the test targets that your change can break, each one in full, and each other part of the test command. If your change can break no target of a test part, run one target of that part. If it can break all targets, or if you cannot tell which ones, run the targets nearest to your changed files. A later step runs all tests. Run all tests only if no language page names the targets, or after an incorrect target name. Run each one as one command, with the mark `{MARK}` at its start. Then give your result again. If a part gets no good run, give `ok: false` and name the part."
    ))
}

/// Writes the `Record` of a marked command. A fault gives no record.
fn keep_record(trace: &Path, input: &Value) {
    let command = input["tool_input"]["command"].as_str().unwrap_or_default();
    if !command.starts_with(MARK) || !trace.with_extension(GUARD_FILE).exists() {
        return;
    }
    let record = Record {
        id: input["tool_use_id"].as_str().map(str::to_owned),
        command: command.to_owned(),
        print: work_print(&trace.with_file_name("work")).ok(),
    };
    if let Ok(line) = serde_json::to_string(&record) {
        log::append(&trace.with_extension(RUNS_FILE), &format!("{line}\n")).ok();
    }
}

/// Counts the error of a failed command or a failed edit. It gives the
/// warning at each third same error of the try.
fn warning(trace: &Path, input: &Value, event: &str) -> Option<String> {
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let command = input["tool_input"]["command"].as_str();
    let text = if event == AFTER_BAD_TOOL {
        // The event is only for Claude.
        if command.is_none() && !claude::EDITS.contains(&tool) {
            return None;
        }
        input["error"].as_str().unwrap_or_default().to_owned()
    } else {
        // The tool `apply_patch` of Codex is an edit, not a command.
        let command = command.filter(|_| tool != "apply_patch")?;
        codex::bad_output(trace, command, &input["tool_response"])?
    };
    let error = codex::error_line(&text).or(command).unwrap_or(tool);
    let key: String = error.chars().filter(|c| !c.is_ascii_digit()).collect();
    let line = Value::from(key).to_string();
    let file = trace.with_extension(ERRORS_FILE);
    log::append(&file, &format!("{line}\n")).ok()?;
    let all = fs::read_to_string(&file).ok()?;
    let count = all.lines().filter(|l| *l == line).count();
    if !count.is_multiple_of(SAME_ERRORS) {
        return None;
    }
    let error = shown(error, ERROR_CHARS);
    Some(format!(
        "The same error came {count} times in this try. Stop your edits and look for its cause first. The error: {error}"
    ))
}

/// Gives the part of a marked command before the end
/// ` > "$TMPDIR/<name>" 2>&1`, which sends the output to one file. The path
/// can have no quotation marks. A command with a different end gives `None`.
fn without_log(text: &str) -> Option<&str> {
    let (main, path) = text.strip_suffix(" 2>&1")?.rsplit_once(" > ")?;
    let quoted = path.strip_prefix('"').and_then(|p| p.strip_suffix('"'));
    let name = quoted.unwrap_or(path).strip_prefix("$TMPDIR/")?;
    // `$` is good only as a part of `$$`.
    let name = name.replace("$$", "_");
    let good = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    let main = main.trim_end_matches([' ', '\t']);
    // After such a character, the redirect is a second command. That command
    // hides the exit code of the tests.
    let second = main.ends_with([';', '|', '&', '\n', '\r']);
    (!name.is_empty() && name.chars().all(good) && !second).then_some(main)
}

/// Tells if a marked command can hide the exit code of the tests.
fn has_sign(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    // A shell with a command text, such as `bash -c` or `/bin/sh -ec`.
    let shell = |p: &[&str]| is_shell(p[0]) && p[1].starts_with('-') && p[1].contains('c');
    // An `&` with no `>` right before it or right after it. `&` has one byte.
    let mut amps = text.match_indices('&');
    let near = |r: Option<&str>, f: fn(&str, char) -> bool| r.is_some_and(|t| f(t, '>'));
    let amp = amps.any(|(i, _)| {
        !near(text.get(..i), str::ends_with) && !near(text.get(i + 1..), str::starts_with)
    });
    SIGNS.iter().any(|s| text.contains(s))
        || text.to_lowercase().contains("pipestatus")
        || words.iter().any(|w| ["eval", "!"].contains(w))
        || words.windows(2).any(shell)
        || amp
}

/// Tells if a word is the shell `bash`, `sh` or `zsh`, or a path to one.
#[must_use]
pub(crate) fn is_shell(word: &str) -> bool {
    let name = word.rsplit('/').next().unwrap_or(word);
    ["bash", "sh", "zsh"].contains(&name)
}

/// Makes one number from all the files in a paper folder.
// ponytail: not a cryptographic hash, and it can change with the Rust version.
// Use the `sha2` package if a worker tries to make a false paper on purpose.
fn fingerprint(dir: &Path) -> Result<u64> {
    let mut hasher = DefaultHasher::new();
    for file in files(dir)? {
        file.strip_prefix(dir)?.hash(&mut hasher);
        fs::read(&file)?.hash(&mut hasher);
    }
    Ok(hasher.finish())
}

/// Makes one number from the files of the work copy `work`. These are the
/// files that git tracks, and the new files that no `.gitignore` names. It
/// follows no link, and it opens only usual files.
///
/// # Errors
/// Gives an error if git cannot give the list in `GIT_LIMIT`. A name out of
/// the work copy or a file that is not readable also gives an error.
fn work_print(work: &Path) -> Result<u64> {
    let mut git = Command::new("git")
        // These two settings start no command that a worker wrote. The two
        // paths keep git in the work copy, also after a change of its config.
        .args(["-c", "core.fsmonitor=false"])
        .args(["-c", "core.hooksPath=/dev/null"])
        .args(["--git-dir=.git", "--work-tree=.", "ls-files", "-z"])
        .args(["--cached", "--others", "--exclude-per-directory=.gitignore"])
        // A git config of a worker cannot start a fetch for a missing object.
        .env("GIT_ALLOW_PROTOCOL", "none")
        .current_dir(work)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot start git")?;
    let mut pipe = git.stdout.take().context("git has no output")?;
    let (send, answer) = mpsc::channel();
    let reader = thread::spawn(move || {
        let mut list = Vec::new();
        send.send(pipe.read_to_end(&mut list).map(|_| list)).ok()
    });
    let list = answer.recv_timeout(GIT_LIMIT);
    if list.is_err() {
        // Git hangs on a `.gitignore` that is a FIFO.
        git.kill()?;
    }
    let out = git.wait_with_output()?;
    reader.join().ok();
    let list = list.with_context(|| format!("git ls-files did not end in {GIT_LIMIT:?}"))??;
    let error = String::from_utf8_lossy(&out.stderr);
    ensure!(out.status.success(), "git ls-files: {}", error.trim());
    let names = list.split(|b| *b == 0).filter(|n| !n.is_empty());
    let mut hasher = DefaultHasher::new();
    for name in names.collect::<BTreeSet<_>>() {
        let file = Path::new(OsStr::from_bytes(name));
        // A worker can write the git index, and this code has no sandbox.
        let inside = file.components().all(|c| matches!(c, Component::Normal(_)));
        ensure!(inside, "a name out of the work copy: {}", file.display());
        let path = work.join(file);
        // A folder that became a link does not have the files of git.
        let mut folders = file.ancestors().skip(1);
        if folders.any(|f| !f.as_os_str().is_empty() && work.join(f).is_symlink()) {
            continue;
        }
        let data = match fs::symlink_metadata(&path) {
            Ok(data) => data,
            // A removed file counts as no file, before and after its commit.
            Err(e) if [ErrorKind::NotFound, ErrorKind::NotADirectory].contains(&e.kind()) => {
                continue;
            }
            Err(e) => return Err(e).with_context(|| path.display().to_string()),
        };
        name.hash(&mut hasher);
        let at = || path.display().to_string();
        if data.is_symlink() {
            fs::read_link(&path).with_context(at)?.hash(&mut hasher);
        } else if data.is_file() {
            // Git keeps only this part of the mode.
            (data.permissions().mode() & 0o100).hash(&mut hasher);
            fs::read(&path).with_context(at)?.hash(&mut hasher);
        }
    }
    Ok(hasher.finish())
}

/// Makes one number for each file in a paper folder.
fn file_prints(dir: &Path) -> Result<BTreeMap<String, u64>> {
    let mut prints = BTreeMap::new();
    for file in files(dir)? {
        let mut hasher = DefaultHasher::new();
        fs::read(&file)?.hash(&mut hasher);
        let name = file.strip_prefix(dir)?.to_string_lossy().into_owned();
        prints.insert(name, hasher.finish());
    }
    Ok(prints)
}

/// The full `path`, with a space for each control or direction character.
fn shown_path(path: &Path) -> String {
    shown(&path.display().to_string(), usize::MAX)
}

/// All the files in a paper folder, at each depth, in sequence.
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let (mut folders, mut files) = (vec![dir.to_path_buf()], Vec::new());
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder)
            .with_context(|| format!("there is no paper folder {}", shown_path(&folder)))?;
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                // A read of a named pipe with no writer has no end.
                ensure!(path.is_file(), "not a usual file: {}", shown_path(&path));
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Tells if the checklist has a marked item and no open item.
fn checklist_is_closed(list: &str) -> bool {
    let has = |mark: &str| {
        list.lines().any(|l| {
            let item = unmarked(l);
            item.get(..mark.len())
                .is_some_and(|m| m.eq_ignore_ascii_case(mark))
        })
    };
    !has("[ ]") && has("[x]")
}

#[cfg(test)]
mod tests {
    use super::checklist_is_closed;

    #[test]
    fn an_open_item_with_each_list_marker_keeps_the_checklist_open() {
        for marker in ["-", "*", "+", "1.", "12)"] {
            assert!(
                checklist_is_closed(&format!("{marker} [x] a\n")),
                "{marker}"
            );
            let open = format!("- [x] a\n  {marker} [ ] b\n");
            assert!(!checklist_is_closed(&open), "{marker}");
        }
    }
}
