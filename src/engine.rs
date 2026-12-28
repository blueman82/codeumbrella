//! The supervisor: it does the sheet one step at a time and keeps the notebook.

use crate::graph::{Graph, Kind, Provider, Step};
use crate::log;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{ErrorKind, Write as _};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fmt::Write as _, fs, path::Path, path::PathBuf, thread};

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

/// What one call of `Run::step` gives back.
enum Did {
    /// The step ended with this result.
    Result(Outcome),
    /// The run waits for the person.
    Waits,
    /// A problem stopped the run. The text is the stop note.
    Stop(String),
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
    /// The failure that the provider found behind a pipe, if any.
    pub hidden: Option<Hidden>,
}

/// A failure behind a pipe that the provider found in a shell command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hidden {
    /// Tests failed.
    Tests,
    /// A different command failed.
    Other,
}

/// What one worker gave back for its step.
struct Worked {
    /// The result, after the check of the exit codes.
    result: Result<Outcome>,
    /// The numbers of the worker.
    numbers: Numbers,
    /// `true` if the worker said good. The check of the exit codes can then
    /// make the result bad.
    said_good: bool,
}

impl Worked {
    /// A step that gave no result and has no numbers.
    fn broke(error: anyhow::Error) -> Self {
        Self {
            result: Err(error),
            numbers: Numbers::default(),
            said_good: false,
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
}

/// The lock of one run: the file `lock` in the run folder. Only one command
/// can work on a run at a time. The lock goes when the command ends. Line 1 is
/// the number of the command. Line 2 is its start time, if `ps` gives it.
#[derive(Debug)]
pub struct Lock(PathBuf);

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
        made.map_err(|e| {
            let shown = path.display();
            if e.kind() != ErrorKind::AlreadyExists {
                return anyhow!("cannot make the lock file {shown}: {e}");
            }
            let words = "a different command works on this run. If not, remove the file";
            anyhow::Error::new(e).context(format!("{words} {shown}"))
        })?;
        Ok(Self(path))
    }
}

/// Writes `text` into the new file `second`, and makes the hard link `path`
/// to it. The error is `AlreadyExists` only if `path` is there.
fn link_text(second: &Path, path: &Path, text: &str) -> std::io::Result<()> {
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
    fs::File::create_new(second)?.write_all(text.as_bytes())?;
    fs::hard_link(second, path)
}

impl Drop for Lock {
    fn drop(&mut self) {
        // The lock goes last.
        if let Some(dir) = self.0.parent() {
            remove_alive(dir);
        }
        let _ = fs::remove_file(&self.0);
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
            log::print_line(&mut std::io::stderr(), &line).ok();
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
    let file = dir.join(format!("worker.{id}"));
    // With no start time, or with a write error, the command works with no
    // record. No start time is usual in a sandbox, so only the error gets a line.
    let made = start_time(id, &[]).is_some_and(|start| {
        let written = fs::write(&file, start).inspect_err(|e| {
            let line = format!("cannot write the record {}: {e}", file.display());
            log::print_line(&mut std::io::stderr(), &line).ok();
        });
        written.is_ok()
    });
    let result = work();
    if made {
        remove_or_print(&file);
    }
    result
}

/// The trace file and the error file of this try. A new try gets a new number.
pub(crate) fn try_files(job: &Job) -> (PathBuf, PathBuf) {
    let name = |n: u32, end: &str| job.dir.join(format!("{}.{n}.{end}", job.step));
    let n = (1..10_000)
        .find(|n| !name(*n, "trace.jsonl").exists())
        .unwrap_or(1);
    (name(n, "trace.jsonl"), name(n, "err.txt"))
}

/// Waits until a worker ends, and gives its exit status and its time. The time
/// is in seconds, from the start of the command to its end. Stops the worker at
/// the time limit. While it waits, the worker has its record in `dir`.
pub(crate) fn wait(child: Child, limit: Duration, dir: &Path) -> Result<(ExitStatus, f64)> {
    let begin = Instant::now();
    let status = with_record(child.id(), dir, || wait_until(child, limit));
    Ok((status?, begin.elapsed().as_secs_f64()))
}

/// Waits for the worker, with the time limit.
fn wait_until(mut child: Child, limit: Duration) -> Result<ExitStatus> {
    let end = Instant::now() + limit;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if Instant::now() > end {
            child.kill()?;
            child.wait()?;
            bail!("the worker did not end in {} minutes", limit.as_secs() / 60);
        }
        thread::sleep(Duration::from_millis(500));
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
        log::print_line(&mut std::io::stderr(), &line).ok();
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
                        log::print_line(&mut std::io::stderr(), line).ok();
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
            log::print_line(&mut std::io::stderr(), &note).ok();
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
}

impl Run {
    /// Starts a new run in the folder `dir`.
    ///
    /// # Errors
    /// Gives an error if the folder or the notebook cannot be written.
    pub fn start(dir: PathBuf, task: &str, graph: &Graph) -> Result<Self> {
        fs::create_dir_all(dir.join("papers"))?;
        fs::create_dir_all(dir.join("work"))?;
        let mut run = Self {
            dir,
            state: State::default(),
            numbers: None,
        };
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
        let summary = format!("The person said {}. {text}", if ok { "yes" } else { "no" });
        self.state.answer = Some(Outcome { ok, summary });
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
        self.halt(Status::Running, String::new())?;
        while let Some(name) = self.state.at.clone() {
            let step = graph.step(&name)?;
            let start = Instant::now();
            self.state.since = Some(log::now()?);
            self.save()?;
            let result = self.step(&name, step, graph, roles, worker);
            let numbers = self.numbers.take();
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
                        continue;
                    }
                    let note = format!("Step {name} gave a bad result: {}", outcome.summary);
                    if step.kind == Kind::Person {
                        // A no of the person is not a problem for the inspector.
                        self.halt(Status::Stopped, note)?;
                        let why = json!({"step": name, "why": "person_no"});
                        log::event(&self.dir, "stopped", why);
                        return Ok(());
                    }
                    note
                }
                Ok(Did::Waits) => return self.save(),
                Ok(Did::Stop(note)) => note,
                Err(error) => {
                    let note = format!("Step {name}: {error:#}");
                    log::record(&self.dir, &name, false, &note, start, numbers.as_ref())?;
                    note
                }
            };
            if !self.inspect(&name, note, graph, roles, worker)? {
                return Ok(());
            }
        }
        self.halt(Status::Done, "All steps are complete.".to_owned())?;
        log::event(&self.dir, "done", json!({}));
        Ok(())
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
            return self.stop_for_problem(name, note);
        };
        let before = Outcome {
            ok: false,
            summary: note,
        };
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
                let known = [AGAIN, NEW_TASK, PERSON];
                let mut known = known.into_iter();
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
            // The first wall that holds gives the stop to the person.
            let found = if note.contains(CHANGED) {
                Some((
                    "changed_paper",
                    "a person must put the paper back first.".to_owned(),
                ))
            } else if sheet.no_start.iter().any(|s| s == name) {
                Some((
                    "no_start",
                    format!("the sheet gives a stop at the step {name} to the person."),
                ))
            } else if self.state.starts >= starts {
                Some((
                    "max_starts",
                    format!("the inspector reached its limit of {starts} starts for this run."),
                ))
            } else if self.state.total.dollars >= f64::from(dollars) {
                Some((
                    "max_dollars",
                    format!("the cost of the run is at the limit of {dollars} dollars."),
                ))
            } else {
                None
            };
            if let Some((name, text)) = found {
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
        self.stop_for_problem(name, note)
    }

    /// Stops the run at the step `name` for a problem, with the stop note
    /// `note`. It gives `false`: the run does not go on.
    fn stop_for_problem(&mut self, name: &str, note: String) -> Result<bool> {
        self.halt(Status::Stopped, note)?;
        let why = json!({"step": name, "why": "problem"});
        log::event(&self.dir, "stopped", why);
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
        let before = self.state.last.clone();
        if step.kind != Kind::Fan {
            // This step can change the code, so the kept results do not count.
            self.state.kept.clear();
            self.state.no_second_check.clear();
        }
        // Before each step, also a step for the person: no paper changed.
        // A paper that this step writes is not compared: the step writes it again.
        let papers = step.reads.iter().chain(self.state.prints.keys());
        for paper in papers.filter(|p| !step.writes.contains(p)) {
            if self.state.prints.get(paper) != Some(&fingerprint(&self.paper(paper))?) {
                bail!("the paper {paper} is {CHANGED}");
            }
        }
        if step.kind == Kind::Person {
            let answer = self.state.answer.take();
            if answer.is_none() {
                // All commands of `skip_if` are good: no question.
                if !step.skip_if.is_empty() {
                    let skip = self.commands(step, &graph.ste)?;
                    if skip.ok {
                        log::event(&self.dir, "skipped", json!({"step": name}));
                        return Ok(Did::Result(skip));
                    }
                }
                let last = before.map_or_else(String::new, |o| o.summary);
                let papers = self.paper("").display().to_string();
                let head = self.head();
                let note = format!(
                    "{head}Step {name} is for you. Look at {papers} and at the result before. Answer yes or no. Result before: {last}"
                );
                self.halt(Status::Waiting, note)?;
                log::event(&self.dir, "asked", json!({"step": name}));
            }
            // Each answer of the person, yes or no, starts a new cycle: the named
            // steps get new tries. Only a yes gives the inspector new starts.
            if let Some(a) = &answer {
                for reset in &step.reset_tries {
                    self.state.tries.insert(reset.clone(), 0);
                }
                self.state.starts *= u32::from(!a.ok);
            }
            return Ok(answer.map_or(Did::Waits, Did::Result));
        }
        if let Some(max) = step.max_tries {
            let tries = self.state.tries.entry(name.to_owned()).or_default();
            if *tries >= max {
                let note = format!("Step {name} reached its maximum of {max} tries.");
                let last = self.state.results.get(name).map(|r| {
                    let last: String = r.summary.chars().take(LAST_CHARS).collect();
                    format!(" Its last result: {last}")
                });
                return Ok(Did::Stop(note + &last.unwrap_or_default()));
            }
            *tries += 1;
        }
        if step.kind == Kind::Command {
            return self.commands(step, &graph.ste).map(Did::Result);
        }
        if step.kind == Kind::Fan {
            return self
                .fan(step, graph, roles, worker, before.as_ref())
                .map(Did::Result);
        }
        for paper in &step.writes {
            fs::create_dir_all(self.paper(paper))?;
        }
        let reply = self.work(name, step, graph, roles, worker, before.as_ref());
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

    /// Gives one worker step to a worker.
    fn work(
        &self,
        name: &str,
        step: &Step,
        graph: &Graph,
        roles: &Path,
        worker: &dyn Worker,
        before: Option<&Outcome>,
    ) -> Worked {
        let role = step.role.as_deref().unwrap_or_default();
        let filled = fs::read_dir(self.dir.join("work")).is_ok_and(|mut d| d.next().is_some());
        if !filled {
            return Worked::broke(anyhow!(EMPTY));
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
        let result = result.map(|o| exit_check(&self.state.task, o, shells));
        Worked {
            result,
            numbers,
            said_good,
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
        // First the parts with no result work, and then the second checks.
        while self.parts(step, graph, roles, worker, before)? {}
        self.state.no_second_check.clear();
        let results = std::mem::take(&mut self.state.kept);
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
        let results: Vec<Worked> = thread::scope(|scope| {
            // A second check gets the first result of its part.
            let part = |name: &String| match graph.step(name) {
                Ok(s) => self.work(name, s, graph, roles, worker, kept.get(name).or(before)),
                Err(e) => Worked::broke(e),
            };
            let parts = names.iter().map(|n| scope.spawn(move || part(n)));
            let parts: Vec<_> = parts.collect();
            let broke = || Worked::broke(anyhow!("it broke"));
            let end = |p: thread::ScopedJoinHandle<_>| p.join().unwrap_or_else(|_| broke());
            parts.into_iter().map(end).collect()
        });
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

    /// Runs the commands of a command step, with no shell. It stops at the
    /// first command that gives an error. `{run}` in a word is the run id.
    /// The word `{ste}` becomes the words `ste`, one argument for each.
    // ponytail: a command has no time limit. Add one if a command hangs.
    fn commands(&self, step: &Step, ste: &[String]) -> Result<Outcome> {
        let id = self.dir.file_name().unwrap_or_default().to_string_lossy();
        let mut summary = String::new();
        for words in step.run.iter().chain(&step.skip_if) {
            let fill = |w: &String| match w.as_str() {
                "{ste}" => ste.to_vec(),
                _ => vec![w.replace("{run}", &id)],
            };
            let words: Vec<String> = words.iter().flat_map(fill).collect();
            let (first, others) = words.split_first().context("a command has no words")?;
            let out = Command::new(first)
                .args(others)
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
                let exit = step.on_bad_exit.map(i32::from);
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

/// Compares a good result of a worker with the exit codes of its marked test
/// commands. A bad result, no list `shells` or a task with no line
/// `Test command:` gives the result as it is. A bad check puts its line
/// before the summary of the worker.
fn exit_check(task: &str, outcome: Outcome, shells: Option<&[Shell]>) -> Outcome {
    let given = task.lines().find_map(|l| l.strip_prefix("Test command:"));
    let (Some(given), Some(shells), true) = (given, shells, outcome.ok) else {
        return outcome;
    };
    let marked = shells
        .iter()
        .filter_map(|s| Some((s.command.strip_prefix(MARK)?, s)));
    let marked: Vec<(&str, &Shell)> = marked.collect();
    let find = |test: &dyn Fn(&str, &Shell) -> bool| marked.iter().find(|(t, s)| test(t, s));
    // A sign that the `Test command:` line has does not count.
    let part = |t: &str| !t.is_empty() && given.contains(t);
    let own = |t: &str| part(t.trim()) || without_log(t.trim()).is_some_and(part);
    let hides = |t: &str, s: &Shell| s.hidden == Some(Hidden::Other) || (has_sign(t) && !own(t));
    let shown = |t: &str| -> String {
        let cut = t.chars().take(COMMAND_CHARS);
        cut.map(|c| if c.is_control() { ' ' } else { c }).collect()
    };
    let line = if let Some((t, _)) = find(&|_, s| s.hidden == Some(Hidden::Tests)) {
        let t = shown(t);
        format!(
            "Failed tests: the provider found failing tests behind a pipe in a marked command, so the step is bad. {ERRORS} The command: `{t}`"
        )
    } else if let Some((t, _)) = find(&hides) {
        let t = shown(t);
        format!(
            "Hidden exit code: a marked command can hide the exit code of the tests. {FAULT} The command: `{t}`"
        )
    } else if let Some((t, s)) = find(&|_, s| s.exit.is_some_and(|e| e != 0)) {
        let (t, n) = (shown(t), s.exit.unwrap_or_default());
        if SHELL_CODES.contains(&n) {
            format!(
                "Exit code {n}: the shell could not start the marked test command, or a signal killed it, so the step is bad. {FAULT} The command: `{t}`"
            )
        } else {
            format!(
                "Exit code {n}: the marked test command ended with exit code {n}, so the step is bad. {ERRORS} The command: `{t}`"
            )
        }
    } else if find(&|_, s| s.exit == Some(0)).is_none() {
        format!("No test run: the checker ran no command with the mark `{MARK}`. {FAULT}")
    } else {
        return outcome;
    };
    let summary = format!("{line}\n{}", outcome.summary);
    Outcome { ok: false, summary }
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

/// All the files in a paper folder, at each depth, in sequence.
fn files(dir: &Path) -> Result<Vec<PathBuf>> {
    let (mut folders, mut files) = (vec![dir.to_path_buf()], Vec::new());
    while let Some(folder) = folders.pop() {
        let entries = fs::read_dir(&folder)
            .with_context(|| format!("there is no paper folder {}", folder.display()))?;
        for entry in entries {
            let path = entry?.path();
            let into = if path.is_dir() {
                &mut folders
            } else {
                &mut files
            };
            into.push(path);
        }
    }
    files.sort();
    Ok(files)
}
