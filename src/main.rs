//! The `codeumbrella` command.

use anyhow::{Context, Result, anyhow, bail, ensure};
use clap::parser::ValueSource;
use clap::{ArgMatches, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use codeumbrella::engine::{
    ALIVE, CHANGED, CommandLock, FIRST_PAUSE, FolderLock, Heartbeat, Job, LIST, Lock, Numbers,
    Outcome, RESULT_BEFORE, Run, Said, Status, Worker, control_or_direction, end_command, examples,
    hook, next_pause, number, parent_has_lock, plan_part, process, record_command, remove_alive,
    test_line, trial_branch, wait_notes, walled_git,
};
use codeumbrella::graph::{Graph, Kind, Provider, merge_sheet};
use codeumbrella::log::{self, count, print_line};
use codeumbrella::{claude, claude::Claude, codex::Codex};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::{self, BufRead as _, BufReader, ErrorKind, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{collections::BTreeMap, collections::BTreeSet, fs::DirEntry, os::unix::fs::MetadataExt};
use std::{env, fs, path::Path, path::PathBuf, process::Child, process::Command, process::Stdio};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The folder in a project that holds the sheet, the rules pages and the runs.
const HOME: &str = ".codeumbrella";

/// The files of the automatic start, in the folder of the factory.
const START_LOCK: &str = "auto-start.lock";
const START_LOG: &str = "auto-start.log";
const START_ERROR: &str = "auto-start.error";
/// The name of the sheet in the folder of the factory.
const SHEET: &str = "graph.yaml";
/// The copy of the default sheet of before.
const SHEET_COPY: &str = "defaults/graph.yaml";
/// The sheet of the default.
const NEW_SHEET: &str = include_str!("../graph.example.yaml");
const START_OFF: &str = "auto-start.off";

/// The file of a run folder that keeps the word of the person for `stop`.
const STOP_ASKED: &str = "stop-asked";
/// The text of that file from the first removal of a folder.
const REMOVING: &str = "removing\n";
/// The cause in the event `stopped` of a stop of the person.
const PERSON_STOP: &str = "person_stop";
/// The step that pushes no more and opens the PR.
const OPEN_PR: &str = "open_pr";
/// The file and the folders with the rules of a run. The file tells that the
/// first folder has all its files, so it goes away first.
const RULES: [&str; 4] = [
    "approved-rules.full",
    "approved-rules",
    "approved-rules.new",
    "approved-rules.old",
];

/// The bytes of 1 GB.
const GB: u64 = 1_000_000_000;

/// The bytes of 1 MB.
const MB: u64 = 1_000_000;

/// The bytes of one block of `df -Pk`.
const DF_BLOCK: u64 = 1024;

/// The status text shows this many characters of a note or of a cause.
const NOTE_CHARS: usize = 300;

/// Causes of tasks with this many characters at the maximum come before the
/// error of the fetch.
const CAUSE_CHARS: usize = 100;

/// The interval of the heartbeat of `run`, `answer` and `resume`.
const BEAT: Duration = Duration::from_secs(5);
/// A run with no lock and no file newer than this is dead. The heartbeat writes each `BEAT`.
const STALE: Duration = Duration::from_secs(60);

/// The file at the top of a temp folder of a worker. It holds the run id.
const MARK: &str = "codeumbrella-run";

/// The word for a file that `init --update` kept as `<name>.before`.
const KEPT: &str = "Kept as .before";

/// The default files that `init` writes into the folder of the factory.
macro_rules! defaults {
    ($($role:literal),*) => {
        &[(".gitignore", "*\n"), (SHEET, NEW_SHEET),
          // For a project that has no ignore file. The path goes up to the project folder.
          ("../.gitignore", include_str!("../default.gitignore")),
          $(shipped!("roles/", $role, ".md"), shipped!("roles/", $role, ".claude.json"),
            shipped!("roles/", $role, ".codex.txt")),*,
          shipped!("roles/languages/python.md"), shipped!("roles/languages/go.md"),
          shipped!("roles/languages/javascript.md"), shipped!("roles/languages/typescript.md"),
          shipped!("roles/languages/java.md"), shipped!("roles/languages/general.md"),
          shipped!("roles/languages/rust.md")]
    };
}

/// One default file: its path in the folder of the factory, and its text.
macro_rules! shipped {
    ($($part:literal),+) => {
        (concat!($($part),+), include_str!(concat!("../", $($part),+)))
    };
}

/// What `init --update` prints about the changes of the sheet.
const SHEET_CHANGES: &str = "\
Sheet change: the line `provider:` replaces the line `tool:`.
Sheet change: the option `--tool` is gone.
Sheet change: each worker step and the line `inspector` need `provider:`, `model:` and `effort:`.";

const DEFAULTS: &[(&str, &str)] = defaults! {
    "planner", "attacker", "verifier", "builder", "checker", "safety", "reviewer",
    "security", "simplifier", "user", "learner", "writer", "inspector", "task_planner"
};

/// A software factory: it puts code into main after the tests and two answers, by default yours.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// The instruction sheet.
    #[arg(long, default_value = ".codeumbrella/graph.yaml")]
    sheet: PathBuf,
    /// The folder with the rules pages.
    #[arg(long, default_value = ".codeumbrella/roles")]
    roles: PathBuf,
    /// The maximum number of minutes that a worker works with no new output. In total, it works 3 times this.
    #[arg(long, default_value_t = 30)]
    step_minutes: u64,
    /// The free disk space in GB that `run` must find. 0 turns the check off.
    #[arg(long, default_value_t = 10)]
    min_free_gb: u64,
    #[command(subcommand)]
    command: Cmd,
}

/// Gives each worker step to the provider of the step.
struct Mixed {
    /// The maximum time of a worker with no new output.
    time_limit: Duration,
    /// The options that the person gave. Each task command of a goal gets them.
    options: Vec<String>,
}

impl Worker for Mixed {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let time_limit = self.time_limit;
        match job.provider {
            Some(Provider::Claude) => Claude { time_limit }.run_counted(job),
            Some(Provider::Codex) => Codex { time_limit }.run_counted(job),
            None => {
                let error = anyhow!("the step {} has no provider", job.step);
                (Err(error), Numbers::default())
            }
        }
    }

    fn tasks(&self, run: &mut Run, graph: &Graph) -> Result<Outcome> {
        let line = graph.conductor.as_ref();
        let line = line.context("the sheet has no block conductor")?;
        conduct(run, graph, usize::try_from(line.max_runs)?, &self.options)
    }

    fn page(&self, run: &Run, graph: &Graph) -> Option<PathBuf> {
        write_page(&run.dir, Some(graph))
    }
}

/// The lines of a command for stdout.
struct Out {
    /// With `keep`, a print error does not stop the command. `end` gives it back.
    keep: bool,
    /// The first print error that `keep` kept.
    error: Option<anyhow::Error>,
}

impl Out {
    /// Prints one line to stdout. A closed reader is no error.
    fn line(&mut self, line: &str) -> Result<()> {
        match print_line(&mut io::stdout(), line) {
            Err(e) if self.keep => {
                self.error.get_or_insert(e);
                Ok(())
            }
            printed => printed,
        }
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Put the default sheet and rules pages into this project.
    Init {
        /// Merge the new defaults with the changes of the project. The sheet merges key by key. A file with a replaced change of yours stays as `.before`.
        #[arg(long)]
        update: bool,
    },
    /// Start a new run for a task, or for the first task of the queue that is not held.
    Run {
        #[arg(required_unless_present = "next", conflicts_with = "next")]
        task: Option<String>,
        /// Start the first task of `.codeumbrella/queue/` that is not held.
        #[arg(long)]
        next: bool,
    },
    /// Start a run that divides a large goal into small tasks for the queue.
    Goal {
        #[arg(required_unless_present = "next", conflicts_with = "next")]
        goal: Option<String>,
        /// Start the first goal of `.codeumbrella/goals/`.
        #[arg(long)]
        next: bool,
    },
    /// Show the tasks that wait in the queue, and why a task is held.
    Queue,
    /// Remove the copies of each Done or Stopped run, or of one such run. Then a
    /// Stopped run cannot continue, but a run that merged its PR can.
    Clean { run: Option<String> },
    /// Show where a run is. Without an id: the newest run.
    Status {
        run: Option<String>,
        /// Wait until the run is not `Running`, then show it.
        #[arg(long, requires = "run")]
        wait: bool,
    },
    /// Answer the open question of a run, then continue.
    Answer {
        run: String,
        /// The step that has the question: `look_at_tests`, `approval` or `look_at_tasks`.
        step: String,
        answer: YesNo,
        #[arg(default_value = "")]
        text: String,
    },
    /// Try the stopped step of a run again.
    Resume {
        run: String,
        /// Who ends the stop: the person, or the chat for a known cause.
        #[arg(long, value_enum, default_value_t = By::Person)]
        by: By,
    },
    /// End an active run, or the hold of a run that stopped with a fault. Then
    /// remove its work copies. But keep them for a goal and for a task run of
    /// an open goal. Also keep them for a merged run, a run with a PR and a run
    /// that opens its PR.
    /// Only after the person says to stop it.
    Stop { run: String },
    /// Put the task of a stopped queue run back into the queue, under its old name.
    Requeue {
        run: String,
        /// The PR of the run did not merge. Only the person gives this word.
        #[arg(long)]
        not_merged: bool,
    },
    /// One task run of a goal. Only the command of a goal starts it.
    #[command(hide = true)]
    GoalTask { goal: String, file: String },
    /// Starts the next goal or queue task. Only the end of a command starts it.
    #[command(hide = true)]
    AutoStart,
    /// The hook of the builder. Only the tool of a worker starts it.
    #[command(hide = true)]
    Hook,
}

/// Who ran `resume`. The inspector is not a value: only the supervisor writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum By {
    Person,
    Chat,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum YesNo {
    Yes,
    No,
}

/// The options of the command line that a task run of a goal also gets. It
/// gets only those that the person gave.
fn given_options(matches: &ArgMatches, cli: &Cli) -> Vec<String> {
    let given = |id| matches.value_source(id) == Some(ValueSource::CommandLine);
    let options = [
        ("sheet", "--sheet", cli.sheet.display().to_string()),
        ("roles", "--roles", cli.roles.display().to_string()),
        (
            "step_minutes",
            "--step-minutes",
            cli.step_minutes.to_string(),
        ),
        ("min_free_gb", "--min-free-gb", cli.min_free_gb.to_string()),
    ];
    (options.into_iter())
        .filter(|(id, ..)| given(id))
        .flat_map(|(_, name, value)| [name.to_owned(), value])
        .collect()
}

/// The run folder of the task `file` of the goal `goal`, or none for a task
/// with no run yet.
fn goal_task_target(runs: &Path, goal: &str, file: &str) -> Result<Option<PathBuf>> {
    let held = Run::open(run_folder(runs, goal)?)?.state.goal_tasks;
    ensure!(
        held.contains_key(file),
        "the goal {goal} has no task {file}"
    );
    if queue_file(file).exists() {
        return Ok(None);
    }
    let dir = run_of_task(runs, file)?;
    Ok(Some(
        dir.with_context(|| format!("no run has the task {file}"))?,
    ))
}

/// Repairs the run after a kill, and gives its lock.
fn lock_run(cli: &Cli, dir: &Path, out: &mut Out) -> Result<Lock> {
    let busy = "another command works on this run";
    // Held until `lock` is there, so no second command comes between.
    let command = CommandLock::take(dir)?.context(busy)?;
    let resume = matches!(cli.command, Cmd::Resume { .. });
    // Before the repair, so a refused `resume` changes nothing.
    if resume {
        check_continue(dir)?;
    }
    repair_locked(dir, &command, resume, out)?;
    let _folder = command.folder().context(busy)?;
    let lock = Lock::take(dir)?;
    // The repair does nothing while a different command holds the lock of the
    // run folder. So a `stop` that did not come to its end can still be there.
    if stop_asked(dir).is_some() {
        if removing(dir) {
            return Err(no_folders(dir));
        }
        let id = run_id(dir);
        let next = if resume {
            "Run the same command again.".to_owned()
        } else {
            format!("Run `codeumbrella status {id}`, which completes the stop.")
        };
        bail!("the stop of the run {id} did not come to its end. {next}");
    }
    ensure!(!stop_pending(dir)?, "the run still has commands to stop");
    // With the lock, no `requeue` or `clean` can come between this check and
    // the start.
    if let Cmd::Resume { run, .. } = &cli.command {
        check_owner(dir, run)?;
        check_continue(dir)?;
    }
    Ok(lock)
}

fn main() -> Result<()> {
    let matches = Cli::command().get_matches();
    let cli = Cli::from_arg_matches(&matches)?;
    let options = given_options(&matches, &cli);
    let runs = env::current_dir()?.join(HOME).join("runs");
    // A run step must not stop at a print, so these commands keep a print error.
    let keep = matches!(
        cli.command,
        Cmd::Run { .. }
            | Cmd::Goal { .. }
            | Cmd::Answer { .. }
            | Cmd::Resume { .. }
            | Cmd::GoalTask { .. }
            | Cmd::AutoStart
    );
    let mut out = Out { keep, error: None };
    let target = match &cli.command {
        Cmd::Hook => return hook().map_or(Ok(()), |text| out.line(&text)),
        Cmd::Queue => return queue(&cli, &runs, &mut out),
        Cmd::Stop { run } => return stop_by_hand(&cli, &runs, run, &options, &mut out),
        Cmd::Clean { run } => {
            let auto = auto_max(&cli).is_some();
            return clean(&runs, run.as_deref(), auto, &mut out);
        }
        Cmd::Requeue { run, not_merged } => {
            requeue(&runs, run, *not_merged, &mut out)?;
            refresh_page(&cli, &runs.join(run));
            start_after(&cli, &options);
            return Ok(());
        }
        Cmd::Init { update } => {
            init(*update, &mut out)?;
            add_project();
            return Ok(());
        }
        Cmd::Status { run, wait } => return status(&cli, &runs, run.as_deref(), *wait, &mut out),
        Cmd::Answer { run, .. } | Cmd::Resume { run, .. } => Some(run_folder(&runs, run)?),
        Cmd::Run { .. } | Cmd::Goal { .. } | Cmd::AutoStart => None,
        Cmd::GoalTask { goal, file } => goal_task_target(&runs, goal, file)?,
    };
    // An answer and a resume take the lock before they read the notebook.
    let lock = target.as_deref().map(|dir| lock_run(&cli, dir, &mut out));
    let lock = lock.transpose()?;
    let mut graph = Graph::load(&cli.sheet, &cli.roles)?;
    if let Cmd::Goal {
        goal: Some(goal), ..
    } = &cli.command
    {
        set_goal_start(&mut graph, goal, &cli.sheet)?;
    }
    if let Cmd::GoalTask { goal, .. } = &cli.command {
        check_conductor(&run_folder(&runs, goal)?, &graph)?;
    }
    let held = target.zip(lock);
    let Some((mut run, lock)) = open_run(&cli, &runs, &mut graph, &options, held, &mut out)? else {
        return Ok(());
    };
    let beat = Heartbeat::start(&run.dir, BEAT);
    match &cli.command {
        Cmd::Answer {
            step, answer, text, ..
        } => {
            answer_question(&mut run, step, *answer == YesNo::Yes, text)?;
        }
        Cmd::Resume { by, .. } => resume(&mut run, *by, &graph),
        _ => {}
    }
    let task_run = matches!(cli.command, Cmd::GoalTask { .. });
    let new = matches!(
        cli.command,
        Cmd::Run { .. } | Cmd::Goal { .. } | Cmd::AutoStart
    );
    if task_run || new {
        let id = run.dir.file_name().unwrap_or_default().to_string_lossy();
        out.line(&format!("{:<10}{id}", "Run:"))?;
        // A goal and its task runs always have the value `true`.
        if !run.state.ask_person.approval {
            out.line("Warning: machine checks answer the approval question of this run.")?;
        }
    }
    run.position = position();
    run.sheet.clone_from(&cli.sheet);
    run.roles.clone_from(&cli.roles);
    let time_limit = Duration::from_secs(cli.step_minutes.saturating_mul(60));
    let worker = Mixed {
        time_limit,
        options: options.clone(),
    };
    let done = (|| {
        if !task_run || goes_on(&mut run, &graph)? {
            run.go(&graph, &cli.roles, &worker)?;
        }
        // A step error comes first. Then the kept print error comes.
        show(&run, 0, None, &[], &mut out)
    })();
    // The run is free before the page, so the page shows no ended task at work.
    drop((beat, lock));
    if done.is_ok() {
        write_page(&run.dir, Some(&graph));
    }
    // The command of a goal continues after each of its task runs.
    if !task_run && graph.auto_start.is_some() {
        start_later(&options);
    }
    done?;
    out.error.map_or(Ok(()), Err)
}

/// Answers the open question of `run` at the step `step`, after the proof of
/// the words.
fn answer_question(run: &mut Run, step: &str, ok: bool, text: &str) -> Result<()> {
    // A second answer for this question cannot answer the next one.
    let at = run.state.at.as_deref().unwrap_or("no step");
    ensure!(at == step, "the run is at {at}, not at {step}");
    let word = if ok { "yes" } else { "no" };
    let since = run.state.since.as_deref();
    let (proved, lock) = check_words(&run.dir, step, word, text, since)?;
    // An answer with no open question uses no message.
    if run.state.status == Status::Waiting {
        record_proved(&run.dir, step, since, &proved)?;
    }
    // The next step of the run can be long, so the lock is free before it.
    drop(lock);
    run.answer(ok, text)
}

/// The two starts of an answer that names the person, with only their letters.
const STARTS: [&str; 2] = ["thepersongavethisyes", "thepersongavethisno"];

/// The record of the chat messages that proved an answer, in the run folder.
const PROVED: &str = "proved.jsonl";

/// The file in `HOME` with the lock that lets one answer at a time use the
/// messages of the project.
const PROVED_LOCK: &str = "proved.lock";

/// The most paths that the error names one by one.
const MOST_PATHS: usize = 2;

/// Gives the words after a start of the person. Only the ASCII letters and
/// numbers of `text` count for the start. Gives `None` with no such start.
fn after_start(text: &str) -> Option<&str> {
    STARTS.iter().find_map(|start| {
        let mut letters = text
            .char_indices()
            .filter(|(_, c)| c.is_ascii_alphanumeric());
        let mut end = 0;
        for want in start.chars() {
            let (at, c) = letters
                .next()
                .filter(|(_, c)| c.eq_ignore_ascii_case(&want))?;
            end = at.saturating_add(c.len_utf8());
        }
        let rest = text.get(end..)?;
        let longer = rest.starts_with(|c: char| c.is_ascii_alphanumeric());
        (!longer).then(|| rest.strip_prefix('.').unwrap_or(rest))
    })
}

/// Cuts `text` into sentences, each with one space between its words. A line
/// of a dialog is one sentence.
fn sentences(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in text.lines() {
        let dialog = line.trim_start().starts_with("Question: ");
        let mut words = Vec::new();
        for word in line.split_whitespace() {
            words.push(word);
            if !dialog && word.ends_with(['.', '!', '?']) {
                found.push(words.join(" "));
                words.clear();
            }
        }
        if !words.is_empty() {
            found.push(words.join(" "));
        }
    }
    found
}

/// Refuses an answer that names the person, if its words are in no record of
/// the person. The record is a press of Hollis, or the chats. A message that
/// proved an answer to a different question, or in a different run of the
/// project, is no proof. Gives the time of each chat message that this answer
/// uses. With a proof from the chats, it also gives the lock of the used
/// messages. The caller keeps it until the record has these messages.
fn check_words(
    dir: &Path,
    step: &str,
    answer: &str,
    text: &str,
    since: Option<&str>,
) -> Result<(BTreeSet<String>, Option<fs::File>)> {
    let mut proved = BTreeSet::new();
    let Some(words) = after_start(text) else {
        return Ok((proved, None));
    };
    let given = sentences(words);
    if given.is_empty() {
        return Ok((proved, None));
    }
    // A press comes first, because the chats can be large.
    let press = pressed(dir, step, answer, text, since);
    if matches!(press, Ok(true)) {
        return Ok((proved, None));
    }
    // Before the first record, so no second answer reads a record too early.
    let path = runs_folder(dir)?.with_file_name(PROVED_LOCK);
    let lock = wait_for_lock(&path);
    let lock = lock.map_err(|e| anyhow!("nothing changed: {}: {e}", path.display()))?;
    let used = used_messages(dir, since)?;
    let mut missing = given.clone();
    let mut in_used = BTreeSet::new();
    // Each chat counts, so the same words in a second message are used too.
    let mut not_read = look_in_chats(dir, |at, said| {
        if !given.iter().any(|s| said.contains(s)) {
            return;
        }
        if used.contains(at) {
            in_used.extend(said.iter().cloned());
        } else {
            missing.retain(|s| !said.contains(s));
            proved.insert(at.to_owned());
        }
    })?;
    if let Err(e) = press {
        let path = dir.join("pressed.jsonl");
        not_read.push(format!("{}: {e}", hide(&path.display().to_string())));
    }
    if missing.is_empty() {
        return Ok((proved, Some(lock)));
    }
    let (spent, absent): (Vec<String>, Vec<String>) =
        missing.into_iter().partition(|s| in_used.contains(s));
    let quoted = |list: &[String]| {
        let all: Vec<String> = list.iter().map(|s| format!("\"{}\"", hide(s))).collect();
        all.join(", ")
    };
    // The error stays short with many files.
    if not_read.len() > MOST_PATHS {
        let others = not_read.len().saturating_sub(1);
        not_read.truncate(1);
        not_read.push(format!("and {others} other paths"));
    }
    let mut paths = String::new();
    if !not_read.is_empty() {
        paths = format!(" Not read: {}.", not_read.join("; "));
    }
    // A record of a press is there, but it was no proof. An earlier Hollis
    // writes no time into it. The hint is the last paragraph, because Hollis
    // shows that one after each cause.
    let mut again = "";
    if dir.join("pressed.jsonl").exists() {
        again = "\n\nAfter a press in Hollis that got this error, start Hollis again with `monitoring/hollis/switch on`, then press again.";
    }
    let refusal = "For a refusal, send the text with no start of the person: it gives no permission and needs no proof.";
    let spent_cause = format!(
        "an earlier answer in this project used each message with these words: {}.",
        quoted(&spent)
    );
    let next = "Next: get these words from the person again for this question, in a Claude chat of this project.";
    if absent.is_empty() {
        bail!("nothing changed, because {spent_cause}{paths} {next} {refusal}{again}");
    }
    let these = if spent.is_empty() {
        "these".to_owned()
    } else {
        format!("{spent_cause} {next}\n\nThese")
    };
    bail!(
        "nothing changed, because {these} words are in no message of the person in this run: {}.{paths} Next: send each sentence as the person typed it in a Claude chat of this project during this run. With no such words, get them from the person there. Send a selection as `Question: <question> Selected: <selection>`, with ` Notes: <words>` at its end for added words. {refusal}{again}",
        quoted(&absent)
    )
}

/// The folder of the runs, which holds the run folder `dir`.
fn runs_folder(dir: &Path) -> Result<&Path> {
    let runs = dir.parent();
    runs.with_context(|| format!("{} is in no folder", dir.display()))
}

/// Gives the time of each chat message that proved an answer in a different
/// run of the project. It also gives each one of the run `dir` that proved an
/// answer to a different question than the one of the time `since`. With no
/// `since`, each message of that run counts too. A line that is not complete
/// marks no message.
fn used_messages(dir: &Path, since: Option<&str>) -> Result<BTreeSet<String>> {
    let runs = runs_folder(dir)?;
    let at = |path: &Path, e: io::Error| anyhow!("nothing changed: {}: {e}", path.display());
    let mut used = BTreeSet::new();
    // An entry with an error can be a run with a used message, so it counts.
    for entry in fs::read_dir(runs).map_err(|e| at(runs, e))? {
        let run = entry.map_err(|e| at(runs, e))?.path();
        let path = run.join(PROVED);
        let record = match fs::read(&path) {
            // A plain file in the folder of the runs has no record.
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
                continue;
            }
            read => read.map_err(|e| at(&path, e))?,
        };
        // Only a question of the same run can use its message again.
        let since = since.filter(|_| run.file_name() == dir.file_name());
        let lines = record.split(|&b| b == b'\n');
        let lines = lines.filter_map(|line| serde_json::from_slice::<Value>(line).ok());
        let other = lines.filter(|v| since.is_none_or(|since| v["since"] != since));
        used.extend(other.filter_map(|v| v["at"].as_str().map(str::to_owned)));
    }
    Ok(used)
}

/// Adds the messages of an answer to `proved.jsonl`, before the answer goes
/// through. The record holds no words of the person.
fn record_proved(
    dir: &Path,
    step: &str,
    since: Option<&str>,
    proved: &BTreeSet<String>,
) -> Result<()> {
    if proved.is_empty() {
        return Ok(());
    }
    let path = dir.join(PROVED);
    let write = || -> io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.read(true).append(true).create(true);
        let mut file = options.open(&path)?;
        let mut text = Vec::new();
        io::Read::read_to_end(&mut file, &mut text)?;
        // A kill can leave half of a line, so the new line starts on its own.
        let need_end = !text.is_empty() && !text.ends_with(b"\n");
        let mut lines = String::from(if need_end { "\n" } else { "" });
        for at in proved {
            let line = json!({"step": step, "since": since, "at": at});
            lines.push_str(&line.to_string());
            lines.push('\n');
        }
        file.write_all(lines.as_bytes())
    };
    write().map_err(|e| anyhow!("nothing changed: {}: {e}", path.display()))
}

/// Tells if Hollis wrote this answer into `pressed.jsonl` at a press for the
/// question of the time `since`.
fn pressed(
    dir: &Path,
    step: &str,
    answer: &str,
    text: &str,
    since: Option<&str>,
) -> io::Result<bool> {
    // With no time of the question, no press belongs to it.
    let Some(since) = since else {
        return Ok(false);
    };
    // With no file, Hollis wrote no press. A line that is not readable is no proof.
    let record = match fs::read(dir.join("pressed.jsonl")) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        read => read?,
    };
    Ok(record.split(|&b| b == b'\n').any(|line| {
        serde_json::from_slice::<Value>(line).is_ok_and(|v| {
            v["step"] == step && v["answer"] == answer && v["text"] == text && v["since"] == since
        })
    }))
}

/// Gives to `found` the time and the sentences of each message that the person
/// wrote in this project during the run. Gives each path that is not readable,
/// with its cause.
fn look_in_chats(dir: &Path, mut found: impl FnMut(&str, &[String])) -> Result<Vec<String>> {
    // The run id is `run-<Unix time of its start>-<number>`.
    let id = dir.file_name().unwrap_or_default().to_string_lossy();
    let start = id.split('-').nth(1).and_then(|s| s.parse().ok());
    let start: u64 = start.with_context(|| format!("the run id {id} has no start time"))?;
    let start = UNIX_EPOCH
        .checked_add(Duration::from_secs(start))
        .with_context(|| format!("the start time of the run id {id} is too large"))?;
    let time = OffsetDateTime::from(start)..=OffsetDateTime::now_utc();
    let project = env::current_dir()?;
    let mut not_read = Vec::new();
    for chat in claude::chats() {
        let read = chat.and_then(|path| {
            let read = read_chat(&path, start, |said| {
                let at = OffsetDateTime::parse(&said.at, &Rfc3339);
                if at.is_ok_and(|at| time.contains(&at)) && said.folder.starts_with(&project) {
                    found(&said.at, &sentences(&said.words));
                }
            });
            read.map_err(|e| (path, e))
        });
        if let Err((path, e)) = read {
            not_read.push(format!("{}: {e}", hide(&path.display().to_string())));
        }
    }
    Ok(not_read)
}

/// Gives each text of the person in the chat `path` to `found`, line by line.
/// It does not open a chat with no change after `start`.
fn read_chat(path: &Path, start: SystemTime, mut found: impl FnMut(Said)) -> std::io::Result<()> {
    if fs::metadata(path)?.modified()? < start {
        return Ok(());
    }
    let mut chat = BufReader::new(fs::File::open(path)?);
    let mut line = Vec::new();
    let mut reader = claude::ChatReader::default();
    while chat.read_until(b'\n', &mut line)? > 0 {
        if let Some(said) = std::str::from_utf8(&line).ok().and_then(|l| reader.said(l)) {
            found(said);
        }
        line.clear();
    }
    Ok(())
}

/// Gives the run of the command, with its lock. Gives `None` if an automatic
/// start starts nothing.
fn open_run(
    cli: &Cli,
    runs: &Path,
    graph: &mut Graph,
    options: &[String],
    held: Option<(PathBuf, Lock)>,
    out: &mut Out,
) -> Result<Option<(Run, Lock)>> {
    let started = match (&cli.command, held) {
        (Cmd::Run { task, .. }, _) => {
            let source = task.as_deref().map_or(Source::Next, Source::Task);
            start_run(cli, runs, source, graph, out)?
        }
        (
            Cmd::Goal {
                goal: Some(goal), ..
            },
            _,
        ) => start_run(cli, runs, Source::Goal(goal), graph, out)?,
        (Cmd::Goal { .. }, _) => next_goal_by_hand(cli, runs, graph, out)?,
        (Cmd::GoalTask { goal, file }, None) => {
            start_run(cli, runs, Source::GoalTask(goal, file), graph, out)?
        }
        (Cmd::AutoStart, _) => return auto_start(cli, runs, graph, options, out),
        (_, held) => {
            let (dir, lock) = held.context("no run")?;
            (Run::open(dir)?, lock)
        }
    };
    Ok(Some(started))
}

/// Does `stop`. The end of a hold also tries a start.
fn stop_by_hand(cli: &Cli, runs: &Path, id: &str, options: &[String], out: &mut Out) -> Result<()> {
    let dir = run_folder(runs, id)?;
    let auto = auto_max(cli).is_some();
    let stopped = stop(&dir, id, auto, out);
    refresh_page(cli, &dir);
    stopped?;
    start_after(cli, options);
    Ok(())
}

/// Starts `auto-start` after a command that did not load the sheet, if the
/// sheet has the line.
fn start_after(cli: &Cli, options: &[String]) {
    if auto_max(cli).is_some() {
        start_later(options);
    }
}

/// Writes the page for a command that did not load the sheet.
fn refresh_page(cli: &Cli, dir: &Path) -> Option<PathBuf> {
    let graph = Graph::load(&cli.sheet, &cli.roles).ok();
    write_page(dir, graph.as_ref())
}

/// Shows where the run `id` is, or the run of the oldest question. With
/// `wait`, it first waits until the run is not `Running`.
fn status(cli: &Cli, runs: &Path, id: Option<&str>, wait: bool, out: &mut Out) -> Result<()> {
    let (dir, others) = match id {
        Some(id) => (run_folder(runs, id)?, 0),
        None => oldest_question(runs)?,
    };
    let max = auto_max(cli);
    repair_between_starts(max.is_some(), &dir, out)?;
    let run = if wait {
        wait_for(&dir, max.is_some(), out)?
    } else {
        Run::open(dir)?
    };
    // Only the status of the goal itself names the page.
    let page = refresh_page(cli, &run.dir).filter(|p| p.parent() == Some(run.dir.as_path()));
    let more = match max {
        Some(max) => {
            let count = at_work(runs)?.len();
            vec![("Starts:", start_state(runs, max, count))]
        }
        None => Vec::new(),
    };
    show(&run, others, page.as_deref(), &more, out)
}

/// Tells if the task run of a goal has work. A new run and a run that a kill
/// stopped have work. So does a run with a question that the rule answers yes.
fn goes_on(run: &mut Run, graph: &Graph) -> Result<bool> {
    match run.state.status {
        Status::Running => Ok(true),
        Status::Waiting => run.apply_rule(graph),
        Status::Stopped if killed(&run.dir)? && cleaned(run)?.is_none() => {
            if let Some(at) = &run.state.at {
                run.state.tries.remove(at);
                log::event(&run.dir, "resumed", json!({"step": at, "by": "goal"}));
            }
            Ok(true)
        }
        Status::Stopped | Status::Done => Ok(false),
    }
}

/// Makes the step of the line `goal` of the sheet the first step, so the start
/// writes the notebook one time. It refuses an empty goal.
fn set_goal_start(graph: &mut Graph, goal: &str, sheet: &Path) -> Result<()> {
    ensure!(!goal.trim().is_empty(), "the goal is empty");
    let shown = sheet.display();
    graph.start = graph.goal.clone().with_context(|| {
        format!("the sheet {shown} has no line `goal:`. Run `codeumbrella init --update`.")
    })?;
    Ok(())
}

/// Where the task of a new run comes from.
enum Source<'a> {
    /// The words of the person for a task.
    Task(&'a str),
    /// The words of the person for a goal.
    Goal(&'a str),
    /// A file of the list of goals, with its text.
    GoalFile(&'a Path, &'a str),
    /// The first task of the queue that is not held.
    Next,
    /// This file of the queue.
    Queued(PathBuf),
    /// The task file `.1` of the goal run `.0`.
    GoalTask(&'a str, &'a str),
}

/// Makes the folder and the notebook of a new run, and gives the run with its
/// lock.
fn start_run(
    cli: &Cli,
    runs: &Path,
    source: Source,
    graph: &Graph,
    out: &mut Out,
) -> Result<(Run, Lock)> {
    // Before the run folder and the queue: a refused run changes nothing.
    check_space(cli.min_free_gb)?;
    let is_goal = matches!(source, Source::Goal(_) | Source::GoalFile(..));
    let (mut goal_file, mut of_goal) = (None, None);
    let (task, queued) = match source {
        Source::Task(task) | Source::Goal(task) => (task.to_owned(), None),
        Source::GoalFile(file, text) => {
            goal_file = Some(file);
            (text.to_owned(), None)
        }
        Source::GoalTask(goal, name) => {
            of_goal = Some(goal);
            let file = queue_file(name);
            let text = task_text(&file)?;
            let conductor = Run::open(run_folder(runs, goal)?)?.state;
            ensure!(
                conductor.same_as_yes(name, text.as_bytes()),
                "the task {name} changed after the yes"
            );
            (text, Some(file))
        }
        Source::Next => next_task(runs, out)?,
        Source::Queued(file) => (task_text(&file)?, Some(file)),
    };
    let dir = new_run_dir(runs)?;
    let name = queued.as_ref().and_then(|f| f.file_name());
    let started = json!({"queue_file": name.map_or(Value::Null, log::queue_name)});
    let start = || {
        let lock = Lock::take(&dir)?;
        // The event comes before the notebook: `resume` needs it to know a queue task.
        if queued.is_some() {
            let path = dir.join(log::EVENTS);
            log::add_event(&path, "started", started).with_context(|| {
                format!("cannot write the event started into {}", path.display())
            })?;
        } else {
            log::event(&dir, "started", started);
        }
        let run = if is_goal {
            Run::start_goal(dir.clone(), &task, graph)?
        } else {
            let goal = of_goal.map(str::to_owned);
            Run::start_in_goal(dir.clone(), &task, graph, goal)?
        };
        // The move decides which command gets the task. It comes last, so a kill
        // leaves the task in the queue or in a run with all its files.
        let moved = queued.as_deref().map(|f| (f, "task.txt"));
        if let Some((file, to)) = moved.or(goal_file.map(|f| (f, "goal.txt"))) {
            // The branch or the earlier run can change after the first check.
            // The command of a goal looks at the lines `Needs:` of its tasks.
            if queued.is_some() && of_goal.is_none() {
                check_needs(runs, &task)
                    .map(drop)
                    .map_err(|e| anyhow!("the task is held: {}", hide(&format!("{e:#}"))))?;
            }
            fs::rename(file, dir.join(to))
                .map_err(|e| anyhow!("cannot move {}: {e}", hide(&file.display().to_string())))?;
        }
        Ok((run, lock))
    };
    let made = start();
    if made.is_ok() {
        add_project();
    } else if queued.is_some() || goal_file.is_some() {
        // The task is still in the queue, or a different command has it.
        if let Err(e) = fs::remove_dir_all(&dir) {
            let line = format!("cannot remove the run folder {}: {e}", dir.display());
            log::warn(&line);
        }
    }
    made
}

/// Adds the project folder to the list of projects. An error prints one line,
/// and the command goes on.
fn add_project() {
    if let Err(e) = list_project() {
        let line = format!("cannot add the project to the list: {e:#}");
        log::warn(&line);
    }
}

/// The file of the lock of the steps with `one_at_a_time`, next to the list of
/// projects. A project in the temp folder or in a work copy gets none: a test
/// runs there below a step that has the position, and would wait for it.
fn position() -> Option<PathBuf> {
    let project = env::current_dir().and_then(fs::canonicalize).ok()?;
    let copy = format!("/{HOME}/runs/");
    if project.to_string_lossy().contains(&copy) || in_temp(&project) {
        return None;
    }
    let folder = list_folder();
    let folder = folder.inspect_err(|e| log::warn(&format!("no test position: {e:#}")));
    Some(folder.ok()?.join("test.lock"))
}

/// Tells if the folder `project` is in the temp folder.
fn in_temp(project: &Path) -> bool {
    fs::canonicalize(env::temp_dir()).is_ok_and(|temp| project.starts_with(temp))
}

/// The folder of the list of projects.
fn list_folder() -> Result<PathBuf> {
    let set = |name| env::var_os(name).filter(|v| !v.is_empty());
    let (name, config) = match (set("XDG_CONFIG_HOME"), set("HOME")) {
        (Some(xdg), _) => ("XDG_CONFIG_HOME", PathBuf::from(xdg)),
        (None, Some(home)) => ("HOME", PathBuf::from(home).join(".config")),
        (None, None) => bail!("HOME and XDG_CONFIG_HOME are not set"),
    };
    let shown = config.display();
    ensure!(config.is_absolute(), "{name} is not a full path: {shown}");
    Ok(config.join("codeumbrella"))
}

/// Adds the canonical current folder to the list file. It skips a folder in
/// the temp folder. It skips a folder that the list has. The lock keeps
/// commands at the same time apart.
fn list_project() -> Result<()> {
    let cwd = env::current_dir()?;
    let project = fs::canonicalize(&cwd).map_err(|e| anyhow!("{}: {e}", cwd.display()))?;
    // A test project in the temp folder must not fill the list of the person.
    if in_temp(&project) {
        return Ok(());
    }
    let folder = list_folder()?;
    let file = folder.join("projects");
    let at = |e: io::Error| anyhow!("{}: {e}", file.display());
    // A line end in a path breaks the list, so the error names the list file only.
    let line = project
        .to_str()
        .with_context(|| format!("{}: the project path is not UTF-8", file.display()))?;
    let bad = |c: char| c.is_control() || c == '\u{2028}' || c == '\u{2029}';
    ensure!(
        !line.chars().any(bad),
        "{}: the project path has a control character",
        file.display()
    );
    fs::create_dir_all(&folder).map_err(|e| anyhow!("{}: {e}", folder.display()))?;
    let mut options = fs::OpenOptions::new();
    options.read(true).append(true).create(true);
    let mut list = options.open(&file).map_err(at)?;
    list.lock().map_err(at)?;
    let mut text = Vec::new();
    io::Read::read_to_end(&mut list, &mut text).map_err(at)?;
    if text.split(|b| *b == b'\n').any(|l| l == line.as_bytes()) {
        return Ok(());
    }
    let need_end = !text.is_empty() && !text.ends_with(b"\n");
    let start = if need_end { "\n" } else { "" };
    // One append, so a kill cannot put half a line between two others.
    list.write_all(format!("{start}{line}\n").as_bytes())
        .map_err(at)?;
    list.unlock().map_err(at)
}

/// Gives an error if the task of the run `id` is in the queue or in a
/// different run.
fn check_owner(dir: &Path, id: &str) -> Result<()> {
    let next = "Start the task with `codeumbrella run --next`.";
    let lines = events(dir)?;
    let from_queue = |l: &Value| l["event"] == "started" && l["queue_file"].is_string();
    ensure!(
        dir.join("task.txt").exists() || !lines.iter().any(from_queue),
        "the run {id} has no task.txt, so its task is in the queue or in a different run. {next}"
    );
    let moves = |l: &&Value| l["event"] == "requeued" || l["event"] == "resumed";
    let last = lines.iter().rfind(moves);
    ensure!(
        last.is_none_or(|l| l["event"] == "resumed"),
        "the task of the run {id} went back to the queue, so this run does not go on. {next}"
    );
    Ok(())
}

/// Gives the stopped step of the run new tries, and writes who did it.
fn resume(run: &mut Run, by: By, graph: &Graph) {
    let Some(at) = run.state.at.clone() else {
        return;
    };
    run.state.tries.remove(&at);
    // The rule of a goal looks at the question of this new try again.
    run.state.goal_cause.clear();
    let by = if by == By::Chat { "chat" } else { "person" };
    log::event(&run.dir, "resumed", json!({"step": at, "by": by}));
    // A goal that stopped between `again` and its next question starts at
    // `again`, so the earlier steps see a repair.
    let line = graph.conductor.as_ref().filter(|_| run.state.conducting);
    if let Some(line) = line {
        let path = graph.path(&line.again);
        let person = |n: &&str| graph.steps.get(*n).is_some_and(|s| s.kind == Kind::Person);
        let found = path.iter().position(|n| *n == at);
        if found.is_some_and(|i| !path[..=i].iter().any(person)) {
            run.state.tries.remove(&line.again);
            run.state.at = Some(line.again.clone());
        }
    }
}

/// Gives an error if the disk of the project has less than `limit` GB free.
fn check_space(limit: u64) -> Result<()> {
    if limit == 0 {
        return Ok(());
    }
    let df = Command::new("df")
        .arg("-Pk")
        .arg(env::current_dir()?)
        .output()
        .context("cannot start `df`, so no run started")?;
    let text = String::from_utf8_lossy(&df.stdout);
    // The name of the disk can have spaces, so count from the field with `%`.
    let blocks = text.lines().skip(1).find_map(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let pair = words.windows(2).find(|w| w[1].ends_with('%'))?;
        pair[0].parse::<u64>().ok()
    });
    let blocks = blocks.filter(|_| df.status.success()).with_context(|| {
        let error = String::from_utf8_lossy(&df.stderr);
        let error = error.trim();
        format!("`df` gave no free space, so no run started. {error}")
    })?;
    let free = blocks.saturating_mul(DF_BLOCK);
    ensure!(
        free >= limit.saturating_mul(GB),
        "the disk of the project has {} free, and the limit is {limit} GB. No run started. `codeumbrella clean` frees space.",
        gigabytes(free)
    );
    Ok(())
}

/// Bytes as GB with one digit after the point, rounded down.
fn gigabytes(bytes: u64) -> String {
    let tenths = bytes / (GB / 10);
    format!("{}.{} GB", tenths / 10, tenths % 10)
}

/// Removes the copies and the temp folders of each Done or Stopped run, or
/// only of the run `only`. Then it prints the freed space. With `auto`, it
/// names each run whose fault it closed. For a goal in `only`, it also names
/// each task run whose fault no longer holds the starts.
fn clean(runs: &Path, only: Option<&str>, auto: bool, out: &mut Out) -> Result<()> {
    // A notebook that is not readable gives no status.
    let status_of = |dir: &Path| Run::open(dir.to_path_buf()).ok().map(|r| r.state.status);
    let dirs = if let Some(id) = only {
        let dir = run_folder(runs, id)?;
        if let Some(status) = status_of(&dir) {
            ensure!(
                ended(status),
                "the run {id} has the status {status:?}, so `clean` keeps its copies"
            );
        }
        vec![dir]
    } else {
        sorted(runs)?
    };
    let temp = temp_folders();
    let (mut freed, mut complete) = (0_u64, true);
    for dir in dirs {
        let real = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
        let held = only.is_none() && used_by_goal(runs, &dir);
        if !real || held || !status_of(&dir).is_some_and(ended) {
            continue;
        }
        let id = dir.file_name().unwrap_or_default().to_string_lossy();
        let _lock = match Lock::take(&dir) {
            Ok(lock) => lock,
            Err(e) => {
                out.line(&format!("Not cleaned: {id}: {e:#}"))?;
                continue;
            }
        };
        // A `resume` can change the status before the lock, so read it again.
        let Some(status) = status_of(&dir).filter(|s| ended(*s)) else {
            continue;
        };
        let merged = has_entry(&dir, "merged");
        if status == Status::Stopped {
            // Look before the event, which ends the fault.
            let held = auto && open_fault(runs, &dir);
            // The end of a goal also ends the faults of its task runs.
            let tasks = if auto && only.is_some() {
                task_faults(runs, &id)?
            } else {
                Vec::new()
            };
            match close(&dir) {
                Ok(()) => {
                    let ended = tasks.iter().filter(|t| !open_fault(runs, t));
                    let own = held.then(|| id.to_string());
                    for id in own.into_iter().chain(ended.map(|t| run_id(t))) {
                        out.line(&format!(
                            "Closed: {id}. Its fault no longer holds the automatic start."
                        ))?;
                    }
                }
                Err(e) => {
                    log::print_line(&mut io::stderr(), &format!("Not closed: {id}: {e:#}"))?;
                    // `resume` can continue the run, so all its folders stay.
                    if !merged {
                        if !copies(&dir, &id, &temp, true).is_empty() {
                            not_cleaned(out, &id, "the run can continue, so its folders stay")?;
                            complete = false;
                        }
                        continue;
                    }
                }
            }
        }
        // The steps after a merge can continue, and their workers read the rules.
        let copies = copies(&dir, &id, &temp, status == Status::Done || !merged);
        if status == Status::Stopped && !copies.is_empty() {
            let lines = events(&dir).unwrap_or_default();
            let why = stop_why(&lines).map_or_else(|| "no known cause".to_owned(), hide);
            out.line(&format!("{:<10}{id} ({why})", "Stopped:"))?;
            announce(&dir, &copies, out)?;
        }
        let (bytes, all) = remove_copies(&id, &copies, out)?;
        freed = freed.saturating_add(bytes);
        if all {
            drop_asked(&dir);
        }
        complete &= all;
    }
    freed_line(freed, out)?;
    ensure!(complete, "some folders stay. See the lines `Not cleaned:`.");
    Ok(())
}

/// The task runs of the goal `goal` with an open fault, in the sequence of
/// their ids.
fn task_faults(runs: &Path, goal: &str) -> Result<Vec<PathBuf>> {
    let of_goal =
        |dir: &PathBuf| Run::open(dir.clone()).is_ok_and(|r| r.state.goal.as_deref() == Some(goal));
    let dirs = sorted(runs)?.into_iter().filter(of_goal);
    Ok(dirs.filter(|d| open_fault(runs, d)).collect())
}

/// The folders of the run `id` that are there: `work`, `clean`, its marked
/// temp folders and, with `rules`, the paths of `RULES`. A run folder that is a
/// link has none.
fn copies(dir: &Path, id: &str, temp: &BTreeMap<PathBuf, String>, rules: bool) -> Vec<PathBuf> {
    if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) {
        return Vec::new();
    }
    let marked = temp.iter().filter(|(_, run)| *run == id);
    let own = [dir.join("work"), dir.join("clean")].into_iter();
    let rules = RULES.iter().filter(|_| rules).map(|name| dir.join(name));
    own.chain(marked.map(|(path, _)| path.clone()))
        .chain(rules)
        .filter(|path| fs::symlink_metadata(path).is_ok())
        .collect()
}

/// Tells what goes away: a line for each folder of `copies`, then the work
/// that is only there.
fn announce(dir: &Path, copies: &[PathBuf], out: &mut Out) -> Result<()> {
    for path in copies {
        let shown = hide(&path.display().to_string());
        out.line(&format!("Removes:  {shown}, {}", size_text(size(path))))?;
    }
    if !copies.contains(&dir.join("work")) {
        return Ok(());
    }
    let pushed = fs::read_to_string(dir.join("pushed")).unwrap_or_default();
    let commit = pushed.trim();
    // Only a commit id goes to the screen.
    let what = if commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        format!("the changes after the commit {commit}")
    } else {
        "all commits and changes of this run".to_owned()
    };
    out.line(&format!("Unpushed: {what} are only in these folders."))
}

/// Removes the folders `copies` of the run `id`. Gives the freed bytes, and
/// `false` if a folder stays.
fn remove_copies(id: &str, copies: &[PathBuf], out: &mut Out) -> Result<(u64, bool)> {
    let (mut freed, mut all, mut rules_stay) = (0_u64, true, false);
    for path in copies {
        // With the first file of the rules, all of the rules stay.
        if rules_stay && RULES.iter().any(|name| path.ends_with(name)) {
            continue;
        }
        let before = size(path);
        // A link goes away itself. No removal follows it.
        let folder = fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
        let removed = if folder {
            fs::remove_dir_all(path)
        } else {
            fs::remove_file(path)
        };
        if let Err(e) = removed {
            let shown = hide(&path.display().to_string());
            not_cleaned(out, id, &format!("{shown}: {e}"))?;
            all = false;
            rules_stay |= path.ends_with(RULES[0]);
        }
        freed = freed.saturating_add(before.saturating_sub(size(path)));
    }
    Ok((freed, all))
}

/// Tells that a folder of the run `id` stays, and why.
fn not_cleaned(out: &mut Out, id: &str, cause: &str) -> Result<()> {
    out.line(&format!("Not cleaned: {id}: {cause}"))
}

/// Gives `true` with no error. An error prints the line `Not cleaned:` and
/// gives `false`.
fn or_not_cleaned(done: Result<()>, id: &str, out: &mut Out) -> Result<bool> {
    match done {
        Ok(()) => Ok(true),
        Err(e) => not_cleaned(out, id, &hide(&format!("{e:#}"))).map(|()| false),
    }
}

/// Bytes as MB, or from 1 GB on as GB.
fn size_text(bytes: u64) -> String {
    if bytes < GB {
        format!("{} MB", bytes / MB)
    } else {
        gigabytes(bytes)
    }
}

/// Prints the freed space.
fn freed_line(bytes: u64, out: &mut Out) -> Result<()> {
    out.line(&format!("{:<10}{}", "Freed:", size_text(bytes)))
}

/// The text of the file `stop-asked` of the run. Only a plain file counts.
fn stop_asked(dir: &Path) -> Option<String> {
    let path = dir.join(STOP_ASKED);
    let plain = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
    plain.then(|| fs::read_to_string(path).unwrap_or_default())
}

/// Tells if a cleanup of `stop` started to remove folders and did not end.
fn removing(dir: &Path) -> bool {
    stop_asked(dir).is_some_and(|text| text == REMOVING)
}

/// Writes the file `stop-asked`. An error prints one line and gives `false`.
fn mark_stop(dir: &Path, id: &str, text: &str, out: &mut Out) -> Result<bool> {
    let written = replace_file(&dir.join(STOP_ASKED), text.as_bytes(), None);
    or_not_cleaned(written, id, out)
}

/// Removes the file `stop-asked`. An error prints one line.
fn drop_asked(dir: &Path) {
    if stop_asked(dir).is_some()
        && let Err(e) = remove(&dir.join(STOP_ASKED))
    {
        log::warn(&hide(&format!("{e:#}")));
    }
}

/// Writes the event of a stop of the person. An error prints one line and
/// gives `false`. A run that `clean` closed gets no event, because a newer
/// `stopped` would let `resume` start it with no rule files.
fn tell_stop(run: &Run, id: &str, out: &mut Out) -> Result<bool> {
    if events(&run.dir).is_ok_and(|lines| closed(&lines)) {
        return Ok(true);
    }
    let path = run.dir.join(log::EVENTS);
    let at = run.state.at.as_deref().unwrap_or_default();
    let fields = json!({"step": at, "why": PERSON_STOP});
    let written = log::add_event(&path, "stopped", fields)
        .with_context(|| format!("cannot write the event stopped into {}", path.display()));
    or_not_cleaned(written, id, out)
}

/// The cause of the last event `stopped`.
fn stop_why(lines: &[Value]) -> Option<&str> {
    let last = lines.iter().rfind(|l| l["event"] == "stopped");
    last.and_then(|l| l["why"].as_str())
}

/// Tells if the run folder has the entry `name`. A link counts.
fn has_entry(dir: &Path, name: &str) -> bool {
    fs::symlink_metadata(dir.join(name)).is_ok()
}

/// Tells if `stop` keeps the folders of the run: `resume` can still need them,
/// or the command cannot tell.
fn stop_keeps(dir: &Path) -> bool {
    let (Ok(run), Some(runs)) = (Run::open(dir.to_path_buf()), dir.parent()) else {
        return true;
    };
    let is_dir = fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    let open =
        |goal: &String| !Run::open(runs.join(goal)).is_ok_and(|g| g.state.status == Status::Done);
    // The same look for a PR as in `requeue`.
    let pull = || {
        let log = fs::read(dir.join("log.jsonl"));
        log.map_or(true, |log| names_pull(&log))
    };
    !is_dir
        || run.state.is_goal
        || run.state.goal.as_ref().is_some_and(open)
        || has_entry(dir, "merged")
        // At that step, GitHub can have a PR before the log has its link.
        || has_entry(dir, "pushed") && (run.state.at.as_deref() == Some(OPEN_PR) || pull())
}

/// Removes the folders of the run that the person stopped, after the message.
/// The caller has `command.lock`, and `folder` if it got that lock.
fn clean_stopped(
    dir: &Path,
    command: &CommandLock,
    folder: Option<&FolderLock>,
    out: &mut Out,
) -> Result<()> {
    if stop_keeps(dir) {
        drop_asked(dir);
        return Ok(());
    }
    let id = run_id(dir);
    // A command that a worker left can use the folders.
    let mut _again = None;
    if folder.is_none() {
        _again = match command.folder() {
            Ok(Some(lock)) => Some(lock),
            Err(fs::TryLockError::Error(e)) => {
                let shown = hide(&dir.display().to_string());
                return not_cleaned(out, &id, &format!("cannot lock the folder {shown}: {e}"));
            }
            _ => {
                let cause = "a different command holds the lock of the run folder";
                return not_cleaned(out, &id, cause);
            }
        };
    }
    let copies = copies(dir, &id, &temp_folders(), true);
    if copies.is_empty() {
        drop_asked(dir);
        return Ok(());
    }
    announce(dir, &copies, out)?;
    if !mark_stop(dir, &id, REMOVING, out)? {
        return Ok(());
    }
    let (freed, all) = remove_copies(&id, &copies, out)?;
    freed_line(freed, out)?;
    if all {
        drop_asked(dir);
    }
    Ok(())
}

/// Writes Stopped with the note of `stop`.
fn halt_by_person(run: &mut Run, waiting: bool) -> Result<()> {
    let at = run.state.at.as_deref().unwrap_or_default();
    let place = if waiting { "question" } else { "step" };
    let note = format!("A person stopped the run at the {place} {at}.");
    run.halt(Status::Stopped, note)
}

/// Completes a `stop` that did not come to its end. The command of the run
/// ended before. With `resume`, the run continues, so no folder goes away.
fn complete_stop(
    dir: &Path,
    command: &CommandLock,
    folder: Option<&FolderLock>,
    resume: bool,
    out: &mut Out,
) -> Result<()> {
    let id = run_id(dir);
    if let Err(e) = end_workers(dir, true) {
        // A run that is not Stopped yet must not look as if it is.
        if resume || Run::open(dir.to_path_buf())?.state.status != Status::Stopped {
            return Err(e);
        }
        return not_cleaned(out, &id, &hide(&format!("{e:#}")));
    }
    let mut run = Run::open(dir.to_path_buf())?;
    if run.state.status != Status::Stopped {
        let waiting = run.state.status == Status::Waiting;
        halt_by_person(&mut run, waiting)?;
    }
    remove_alive(dir);
    Lock::set_aside(dir)?;
    let there = events(dir)
        .is_ok_and(|lines| stop_why(&lines) == Some(PERSON_STOP) && !since_stop(&lines, "resumed"));
    let told = there || tell_stop(&run, &id, out)?;
    if resume {
        // With this file, a next command removes the folders of the run.
        return remove(&dir.join(STOP_ASKED));
    }
    if told {
        clean_stopped(dir, command, folder, out)?;
    }
    Ok(())
}

/// What a cleanup left of the folders of a run that cannot continue.
#[derive(Clone, Copy, PartialEq)]
enum Cleaned {
    /// All folders are gone.
    All,
    /// One or more folders stay.
    Part,
}

/// Looks at the folders of the run in `dir`, which `copies` names.
fn folders_left(dir: &Path) -> Cleaned {
    if copies(dir, &run_id(dir), &temp_folders(), true).is_empty() {
        Cleaned::All
    } else {
        Cleaned::Part
    }
}

/// Tells if a run is Stopped and cannot continue, because a cleanup of its
/// folders started. A run that merged can continue.
///
/// # Errors
/// Gives an error if the command cannot read the events.
fn cleaned(run: &Run) -> Result<Option<Cleaned>> {
    if run.state.status != Status::Stopped || has_entry(&run.dir, "merged") {
        return Ok(None);
    }
    if !removing(&run.dir) {
        let lines = events(&run.dir)?;
        let by_stop = !run.state.is_goal
            && !has_entry(&run.dir, "work")
            && stop_why(&lines) == Some(PERSON_STOP);
        if !closed(&lines) && !by_stop {
            return Ok(None);
        }
    }
    Ok(Some(folders_left(&run.dir)))
}

/// [`cleaned`] for a text that the person reads. With events that are not
/// readable, it gives `None`, and `resume` gives the error.
fn known_cleaned(run: &Run) -> Option<Cleaned> {
    cleaned(run).ok().flatten()
}

/// Tells if the newest of the events `stopped`, `resumed` and `closed` is
/// `closed`.
fn closed(lines: &[Value]) -> bool {
    let names = ["stopped", "resumed", "closed"];
    let last = lines
        .iter()
        .rfind(|l| names.iter().any(|n| l["event"] == *n));
    last.is_some_and(|l| l["event"] == "closed")
}

/// Tells if the note has the error of the look for links of the sheet. A new
/// start of the step gives that error again. The words of the command also have
/// the sentence, so it counts only directly before the line of the command.
fn refused_work(note: &str) -> bool {
    note.contains("Start the task again in a new run.\nThe command")
}

/// Tells if the text of `log.jsonl` has a PR link.
fn names_pull(log: &[u8]) -> bool {
    String::from_utf8_lossy(log).contains("/pull/")
}

/// Tells if the run has a PR link in its log and a record of its push.
///
/// # Errors
/// Gives an error if the run has that record and the command cannot read the
/// log.
fn has_pr(dir: &Path) -> Result<bool> {
    if !has_entry(dir, "pushed") {
        return Ok(false);
    }
    Ok(names_pull(
        &bytes(&dir.join("log.jsonl"))?.unwrap_or_default(),
    ))
}

/// How to start the task of a run that cannot continue. `stays` tells that a
/// folder of the run is still there.
fn start_over(dir: &Path, stays: bool) -> String {
    let lines = events(dir).unwrap_or_default();
    let from_queue = |l: &Value| l["event"] == "started" && l["queue_file"].is_string();
    let id = run_id(dir);
    if !lines.iter().any(from_queue) || since_stop(&lines, "requeued") {
        return "The text of its task is in the field 'task' of state.json.".to_owned();
    }
    let pr = match has_pr(dir) {
        Ok(pr) => pr && !has_entry(dir, "merged"),
        Err(e) => {
            let cause = hide(&format!("{e:#}"));
            return format!(
                "The command cannot tell if the run has a PR: {cause}. Correct that, then: codeumbrella status {id}"
            );
        }
    };
    if pr {
        format!(
            "Look at the PR on GitHub. If it merged, its task is complete. If it did not merge, close it. Then: codeumbrella requeue {id} --not-merged"
        )
    } else if stays {
        format!("After that, to start the task again: codeumbrella requeue {id}")
    } else {
        format!("To start the task again: codeumbrella requeue {id}")
    }
}

/// The lines after the cause of a run that cannot continue.
fn next_steps(dir: &Path, left: Cleaned) -> Vec<String> {
    let stays = left == Cleaned::Part;
    let clean = stays.then(|| {
        let id = run_id(dir);
        format!("Some folders stay. To remove them: codeumbrella clean {id}")
    });
    clean.into_iter().chain([start_over(dir, stays)]).collect()
}

/// The cause that `status` gives for a run that cannot continue.
fn cleanup_cause(left: Cleaned) -> &'static str {
    match left {
        Cleaned::All => "because a cleanup removed its folders.",
        Cleaned::Part => "because a cleanup of its folders started.",
    }
}

/// The error of `resume` for a run that cannot continue.
fn no_folders(dir: &Path) -> anyhow::Error {
    let (id, left) = (run_id(dir), folders_left(dir));
    let (cause, stays) = (cleanup_cause(left), left == Cleaned::Part);
    let clean = if stays {
        format!(" Some folders stay. To remove them, run `codeumbrella clean {id}`.")
    } else {
        String::new()
    };
    let next = start_over(dir, stays);
    anyhow!("the run {id} cannot continue, {cause}{clean} {next}")
}

/// Gives an error if the run cannot continue after a cleanup.
fn check_continue(dir: &Path) -> Result<()> {
    if removing(dir) {
        return Err(no_folders(dir));
    }
    let run = Run::open(dir.to_path_buf())?;
    if cleaned(&run)?.is_some() {
        return Err(no_folders(dir));
    }
    Ok(())
}

/// Writes the event `closed` into the run folder `dir`, if it is not the newest
/// event of `closed`, `stopped` and `resumed`.
fn close(dir: &Path) -> Result<()> {
    if closed(&events(dir)?) {
        return Ok(());
    }
    let path = dir.join(log::EVENTS);
    log::add_event(&path, "closed", json!({"by": "clean"}))
        .with_context(|| format!("cannot write the event closed into {}", path.display()))
}

/// The entries of the folder `dir`, in the sequence of their names. A folder
/// that is not there has none.
fn sorted(dir: &Path) -> Result<Vec<PathBuf>> {
    let found = match fs::read_dir(dir) {
        Ok(found) => found,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => bail!("cannot read {}: {e}", dir.display()),
    };
    let mut paths: Vec<_> = found.flatten().map(|e| e.path()).collect();
    paths.sort();
    Ok(paths)
}

/// The folder of the run `id`. One folder name only, so no path gets to a
/// different folder.
fn run_folder(runs: &Path, id: &str) -> Result<PathBuf> {
    let plain = !matches!(id, "" | "." | "..") && !id.contains('/');
    ensure!(plain, "{id} is not a run id");
    let dir = runs.join(id);
    fs::symlink_metadata(&dir).with_context(|| format!("there is no run {id}"))?;
    Ok(dir)
}

/// The lines of `events.jsonl` in the run folder `dir`. A line that is not
/// JSON does not count. A file that is not there gives no lines.
///
/// # Errors
/// Gives an error if the command cannot read the file.
fn events(dir: &Path) -> Result<Vec<Value>> {
    let path = dir.join(log::EVENTS);
    let text = String::from_utf8(bytes(&path)?.unwrap_or_default())
        .with_context(|| format!("cannot read {}", path.display()))?;
    let parse = |line: &str| serde_json::from_str(line).ok();
    Ok(text.lines().filter_map(parse).collect())
}

/// Tells if an event `name` comes after the last `stopped` event. With no
/// `stopped` event, each event `name` counts.
fn since_stop(lines: &[Value], name: &str) -> bool {
    let mut after = lines.iter().rev().take_while(|l| l["event"] != "stopped");
    after.any(|l| l["event"] == name)
}

/// Gives an error with the text `busy` if the error `e` tells that the file
/// `lock` is there. Gives back each other error as it is.
fn lock_error(e: anyhow::Error, busy: String) -> anyhow::Error {
    let kind = e.downcast_ref::<io::Error>().map(io::Error::kind);
    if kind == Some(ErrorKind::AlreadyExists) {
        return anyhow!(busy);
    }
    e
}

/// Puts the `task.txt` of a Stopped queue run back into the queue, under the
/// name in its event `started`. Then it writes the event `requeued`. It refuses
/// a run that merged its PR. `not_merged` is the word of the person for a PR
/// with no record of a merge.
fn requeue(runs: &Path, id: &str, not_merged: bool, out: &mut Out) -> Result<()> {
    let dir = run_folder(runs, id)?;
    let busy = format!("the run {id} has a file lock. Run `codeumbrella status {id}` first.");
    let _lock = Lock::take(&dir).map_err(|e| lock_error(e, busy))?;
    let run = Run::open(dir.clone())?;
    let status = run.state.status;
    ensure!(
        status == Status::Stopped,
        "the run {id} has the status {status:?}, not Stopped, so it cannot go back to the queue"
    );
    // The next command writes the event of that stop. After `requeued`, it
    // would permit a second `requeue`.
    ensure!(
        !removing(&dir),
        "the cleanup of the run {id} did not come to its end. Run `codeumbrella clean {id}`."
    );
    ensure!(
        stop_asked(&dir).is_none(),
        "the stop of the run {id} did not come to its end. Run `codeumbrella status {id}`, which completes the stop."
    );
    let has = |name| fs::symlink_metadata(dir.join(name)).is_ok();
    ensure!(
        !has("merged"),
        "the run {id} merged its PR, so its task is complete. To do the steps after the merge, run `codeumbrella resume {id}` only after the person says yes."
    );
    if has("pushed") && !not_merged {
        let log = bytes(&dir.join("log.jsonl"))?.unwrap_or_default();
        if names_pull(&log) {
            let merged = match cleaned(&run)? {
                Some(_) => "its task is complete".to_owned(),
                None => format!("run `codeumbrella resume {id}`"),
            };
            bail!(
                "the run {id} has a PR and no record of a merge. Look at the PR on GitHub. If it merged, {merged}. If it did not merge, close the PR and run `codeumbrella requeue {id} --not-merged`."
            );
        }
    }
    let lines = events(&dir)?;
    let started = lines.iter().find(|l| l["event"] == "started");
    let name = started.and_then(|l| l["queue_file"].as_str());
    let name = name.with_context(|| format!("the run {id} has no queue file name"))?;
    ensure!(
        !matches!(name, "" | "." | "..") && !name.contains('/') && !name.contains(char::is_control),
        "the queue file name of the run {id} is not one plain file name"
    );
    ensure!(
        !since_stop(&lines, "requeued"),
        "the stop of the run {id} went back to the queue already"
    );
    let task = dir.join("task.txt");
    let plain = fs::symlink_metadata(&task).is_ok_and(|m| m.is_file() && m.nlink() == 1);
    ensure!(
        plain,
        "the task.txt of the run {id} is not a plain file with one hard link"
    );
    let text =
        fs::read(&task).with_context(|| format!("cannot read the task.txt of the run {id}"))?;
    let home = runs.parent();
    let home = home.context("the runs folder has no parent folder")?;
    let queue = home.join("queue");
    let shown = queue.display();
    match fs::symlink_metadata(&queue) {
        Ok(m) => ensure!(m.is_dir(), "{shown} is not a folder, so the run {id} stays"),
        Err(e) if e.kind() == ErrorKind::NotFound => fs::create_dir(&queue)
            .with_context(|| format!("cannot make {shown} for the run {id}"))?,
        Err(e) => bail!("cannot read {shown} for the run {id}: {e}"),
    }
    let temp = home.join(format!("requeue-{id}.tmp"));
    let entry = queue.join(name);
    remove(&temp)?;
    // A copy in the temp file first, then one hard link: `run --next` sees no part of the text.
    let copied = fs::File::create_new(&temp)
        .and_then(|mut f| f.write_all(&text))
        .and_then(|()| fs::hard_link(&temp, &entry));
    remove(&temp)?;
    let shown = entry.display();
    let why = || format!("cannot put the task of the run {id} into {shown}");
    copied.with_context(why)?;
    let path = dir.join(log::EVENTS);
    let file = path.display();
    if let Err(e) = log::add_event(&path, "requeued", json!({"queue_file": name})) {
        remove(&entry)?;
        bail!("cannot write the event requeued of the run {id} into {file}: {e:#}");
    }
    out.line(&format!("Requeued: {name}"))
}

/// The time of the last change of a file, as RFC 3339 in UTC. A file that
/// is not there gives null. Each other error prints one line and gives null.
fn changed_at(path: &Path) -> Value {
    let shown = path.display();
    let text = match fs::metadata(path).and_then(|m| m.modified()) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Value::Null,
        Err(e) => Err(format!("cannot read the change time of {shown}: {e}")),
        Ok(time) => OffsetDateTime::from(time)
            .format(&Rfc3339)
            .map_err(|e| format!("cannot format the change time of {shown}: {e}")),
    };
    text.inspect_err(|line| log::warn(line))
        .map_or(Value::Null, Value::from)
}

/// Tells if a run with this status can lose its copies.
fn ended(status: Status) -> bool {
    matches!(status, Status::Done | Status::Stopped)
}

/// The temp folders of workers, each with the run id of its marker. The full
/// path is the key, so a folder of two bases counts one time.
fn temp_folders() -> BTreeMap<PathBuf, String> {
    let mut bases = vec![env::temp_dir(), PathBuf::from("/tmp")];
    bases.extend(env::var_os("CLAUDE_CODE_TMPDIR").map(PathBuf::from));
    // A base can be a link. A `claude` folder or a temp folder cannot.
    let is_dir = |e: &DirEntry| e.file_type().is_ok_and(|t| t.is_dir());
    let folders = |dir: &Path| entries(dir).filter(is_dir).collect::<Vec<_>>();
    let named = |e: &DirEntry, start| e.file_name().to_string_lossy().starts_with(start);
    let mut found = BTreeMap::new();
    for base in bases {
        let mut all = folders(&base);
        let claude = all.iter().filter(|e| named(e, "claude"));
        let inner: Vec<_> = claude.flat_map(|e| folders(&e.path())).collect();
        all.extend(inner);
        for e in all {
            let path = e.path();
            let mark = path.join(MARK);
            let ours = named(&e, "scratch.") || named(&e, "lesson.");
            if !ours || !fs::symlink_metadata(&mark).is_ok_and(|m| m.is_file()) {
                continue;
            }
            if let (Ok(id), Ok(full)) = (fs::read_to_string(mark), fs::canonicalize(path)) {
                found.insert(full, id.trim().to_owned());
            }
        }
    }
    found
}

/// The entries of a folder. A folder that cannot be read has none.
fn entries(dir: &Path) -> impl Iterator<Item = DirEntry> {
    fs::read_dir(dir).into_iter().flatten().flatten()
}

/// The sum of the file lengths in `path`. It follows no link.
fn size(path: &Path) -> u64 {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => entries(path)
            .map(|e| size(&e.path()))
            .fold(0, u64::saturating_add),
        Ok(m) if m.is_file() => m.len(),
        _ => 0,
    }
}

/// Makes the folder of a new run with a new id.
fn new_run_dir(runs: &Path) -> Result<PathBuf> {
    // Four digits from the clock and the command number make a same id in two folders rare.
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let digits = (u64::from(now.subsec_nanos()) + u64::from(std::process::id())) % 10_000;
    let stamp = format!("{}-{digits:04}", now.as_secs());
    fs::create_dir_all(runs)
        .with_context(|| format!("cannot make the folder {}", runs.display()))?;
    // `create_dir` fails if the id exists, so two runs never share an id.
    // Only "the folder is there already" makes it try the next id.
    let mut id = format!("run-{stamp}");
    for n in 1.. {
        match fs::create_dir(runs.join(&id)) {
            Ok(()) => break,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                id = format!("run-{stamp}-{n}");
            }
            Err(e) => bail!("cannot make the folder {}/{id}: {e}", runs.display()),
        }
    }

    Ok(runs.join(id))
}

/// Waits until the run is not `Running`, then gives it. It repairs a run
/// with a dead command.
fn wait_for(dir: &Path, auto: bool, out: &mut Out) -> Result<Run> {
    let mut no_lock = None;
    loop {
        repair_between_starts(auto, dir, out)?;
        let run = Run::open(dir.to_path_buf())?;
        if run.state.status != Status::Running {
            return Ok(run);
        }
        // No lock for 2 seconds in a row: no command works on the run.
        if dir.join("lock").exists() {
            no_lock = None;
        } else if no_lock.get_or_insert_with(Instant::now).elapsed().as_secs() >= 2 {
            let id = dir.file_name().unwrap_or_default().to_string_lossy();
            bail!(
                "the run says Running and no command works on it. Run `codeumbrella resume {id}` only after the person says yes."
            );
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The run folder that `status` with no run id shows, and the count of the
/// other questions. With two or more runs in Waiting, it is the one with the
/// earliest `since`. If not, it is the newest run.
fn oldest_question(runs: &Path) -> Result<(PathBuf, usize)> {
    let dirs = fs::read_dir(runs).context("there are no runs in this folder")?;
    let (mut newest, mut waiting) = (None, Vec::new());
    for dir in dirs.flatten().map(|e| e.path()) {
        newest = newest.max(Some(dir.clone()));
        // A notebook that is not readable does not count.
        let Ok(run) = Run::open(dir.clone()) else {
            continue;
        };
        if run.state.status == Status::Waiting {
            let since = run.state.since.as_deref();
            let since = since.and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok());
            // A notebook with no `since` comes last. Then the smaller id wins.
            waiting.push((since.is_none(), since, dir));
        }
    }
    let others = waiting.len().saturating_sub(1);
    match waiting.into_iter().min() {
        Some((_, _, dir)) if others > 0 => Ok((dir, others)),
        _ => Ok((newest.context("there are no runs in this folder")?, 0)),
    }
}

/// Removes a file. It is no error if the file is not there.
fn remove(path: &Path) -> Result<()> {
    let shown = path.display();
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => bail!("cannot remove {shown}: {e}"),
        _ => Ok(()),
    }
}

/// Returns true while this run has any stop receipts to check.
fn stop_pending(dir: &Path) -> Result<bool> {
    fs::read_dir(dir)?.try_fold(false, |pending, entry| {
        Ok(pending || entry?.file_name().to_string_lossy().starts_with("stop."))
    })
}

/// Cleans up the recorded workers and stops still in flight. Only an explicit
/// stop retries signalling a timed-out command. A matching start time owns a PID.
fn end_workers(dir: &Path, stop: bool) -> Result<bool> {
    let files = fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))?;
    let mut found = Vec::new();
    for entry in files.flatten() {
        let name = entry.file_name().into_string().unwrap_or_default();
        let (kind, n) = name.split_once('.').unwrap_or_default();
        let Some(pid) = number(n).filter(|_| matches!(kind, "worker" | "stop")) else {
            continue;
        };
        let path = entry.path();
        let saved = String::from_utf8(bytes(&path)?.unwrap_or_default())?;
        let (_, start) = process(pid, "lstart", kind == "stop")?;
        let ours = !start.is_empty() && start.split_whitespace().eq(saved.split_whitespace());
        if ours && kind == "stop" && !stop {
            return Ok(false);
        }
        found.push((path, pid, ours));
    }
    for (path, pid, ours) in found {
        if ours {
            end_command(Some(dir), pid)?;
        }
        remove(&path)?;
    }
    Ok(true)
}

/// Repairs a run after a kill of its command: ends the workers that stay,
/// gives `lock` the name `lock.dead` and writes Stopped. Gives `false` if it
/// did nothing.
fn repair(dir: &Path, out: &mut Out) -> Result<bool> {
    // With nothing to repair, the command makes no file in the run folder.
    if dead_run(dir)?.is_none() {
        return Ok(false);
    }
    match CommandLock::take(dir)? {
        Some(command) => repair_locked(dir, &command, false, out),
        None => Ok(false),
    }
}

/// Does `repair` for `queue` and `status`. With `auto`, no automatic start
/// comes between the writes of the repair.
fn repair_between_starts(auto: bool, dir: &Path, out: &mut Out) -> Result<bool> {
    if !auto {
        return repair(dir, out);
    }
    // With no dead run, the command does not wait for a start. A run that
    // dies after this check gets its repair from a later command.
    if dead_run(dir)?.is_none() {
        return Ok(false);
    }
    let _lock = start_lock()?;
    repair(dir, out)
}

/// Gives the run with no live command that needs a repair. It also gives the
/// text of its file `lock`, or none for a run with no such file.
fn dead_run(dir: &Path) -> Result<Option<(Run, Option<String>)>> {
    // A live command has the kernel lock, also if `ps` does not find it.
    if Lock::is_held(dir) {
        return Ok(None);
    }
    let lock = dir.join("lock");
    let missing = !lock.exists();
    let text = fs::read_to_string(&lock).unwrap_or_default();
    if holder(&text).map_or(Ok(!missing), is_runner)? {
        return Ok(None);
    }
    let run = Run::open(dir.to_path_buf())?;
    // A live command has a lock. With no lock, only a Running run with no fresh
    // heartbeat and no fresh notebook is dead. A starting command gets its lock before it saves the notebook.
    let recent = [ALIVE, "state.json"].iter().any(|f| fresh(&dir.join(f)));
    // A `stop` that did not come to its end needs no wait.
    let quiet = run.state.status != Status::Running || recent;
    let starting = missing && quiet && stop_asked(dir).is_none();
    let nothing = starting && !stop_pending(dir)?;
    Ok((!nothing).then_some((run, (!missing).then_some(text))))
}

/// Does the repair for the command that has `command.lock`. After a `stop`
/// that did not come to its end, it completes that stop. `resume` tells that
/// the command continues the run.
fn repair_locked(dir: &Path, command: &CommandLock, resume: bool, out: &mut Out) -> Result<bool> {
    // A different command can change the run before this command has the lock.
    let Some((mut run, first)) = dead_run(dir)? else {
        return Ok(false);
    };
    // A repair must not clear the run lock while an explicit stop is in flight.
    let folder = match command.folder() {
        Ok(folder) => folder,
        Err(fs::TryLockError::WouldBlock) => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    // A different text means that a new command got the lock.
    let lock = dir.join("lock");
    let missing = first.is_none();
    if fs::read_to_string(&lock).unwrap_or_default() != first.unwrap_or_default()
        || missing && lock.exists()
    {
        return Ok(false);
    }
    if stop_asked(dir).is_some() {
        complete_stop(dir, command, folder.as_ref(), resume, out)?;
        return Ok(true);
    }
    if !end_workers(dir, false)? {
        ensure!(
            !missing && run.state.status == Status::Running || !stop_pending(dir)?,
            "the run still has commands to stop"
        );
        return Ok(false);
    }
    if run.state.status == Status::Running {
        let at = run.state.at.clone().unwrap_or_default();
        let times = json!({"step": at, "last_save": changed_at(&dir.join("state.json")), "last_alive": changed_at(&dir.join(ALIVE))});
        log::event(dir, "repaired", times);
        let note = format!("The command of the run ended at the step {at} with no result.");
        run.halt(Status::Stopped, note)?;
        log::event(dir, "stopped", json!({"step": at, "why": "kill"}));
    }
    remove_alive(dir);
    Lock::set_aside(dir)?;
    out.line("Repaired: the command of this run was dead.")
        .map(|()| true)
}

/// Tells if a file changed in the last `STALE` seconds. A time in the future counts.
fn fresh(path: &Path) -> bool {
    let modified = fs::metadata(path).and_then(|m| m.modified());
    modified.is_ok_and(|t| t.elapsed().map_or(true, |a| a < STALE))
}

/// Reads the command in the text of a `lock`: its number and its start time.
/// A lock of an earlier version has no start time, so that text is empty.
fn holder(text: &str) -> Option<(u32, &str)> {
    let mut lines = text.lines();
    let pid = number(lines.next()?)?;
    Some((pid, lines.next().unwrap_or_default().trim()))
}

/// Tells if the command of a `lock` is a live `codeumbrella` command with the
/// same start time. An empty `start` gets no check. An error means `ps` cannot tell.
fn is_runner((pid, start): (u32, &str)) -> Result<bool> {
    let (_, comm) = process(pid, "comm", false)?;
    if Path::new(&comm).file_name() != Some("codeumbrella".as_ref()) {
        return Ok(false);
    }
    if start.is_empty() {
        return Ok(true);
    }
    let (_, live) = process(pid, "lstart", true)?;
    Ok(live.split_whitespace().eq(start.split_whitespace()))
}

/// Ends an active run. For a goal, it then ends each of its task runs. With
/// `auto`, it also ends the hold of a run that stopped with a fault.
fn stop(dir: &Path, id: &str, auto: bool, out: &mut Out) -> Result<()> {
    let goal = Run::open(dir.to_path_buf())?.state;
    if goal.goal_tasks.is_empty() {
        return stop_run(dir, id, auto, out);
    }
    let runs = dir.parent().context("the run has no runs folder")?;
    let tasks = || -> Result<Vec<PathBuf>> {
        let active = |dir: &PathBuf| {
            Run::open(dir.clone())
                .is_ok_and(|r| r.state.goal.as_deref() == Some(id) && !ended(r.state.status))
        };
        Ok(sorted(runs)?.into_iter().filter(active).collect())
    };
    // A goal that ended can still have a task run that did not end.
    let fault = auto && open_fault(runs, dir);
    let asked = stop_asked(dir).is_some();
    if !ended(goal.status) || stop_pending(dir)? || tasks()?.is_empty() || fault || asked {
        // The command of the goal ends first, so it starts no new task run.
        stop_run(dir, id, auto, out)?;
    }
    for task in tasks()? {
        stop_run(&task, &run_id(&task), auto, out)?;
    }
    Ok(())
}

/// Tells if a live command works on the run.
fn has_command(dir: &Path) -> Result<bool> {
    let text = fs::read_to_string(dir.join("lock")).unwrap_or_default();
    Ok(Lock::is_held(dir) || holder(&text).map_or(Ok(false), is_runner)?)
}

/// Ends the command of an active run and its workers, writes Stopped and gives
/// `lock` the name `lock.dead`. Then it removes the folders of the run, if
/// `stop_keeps` does not keep them.
fn stop_run(dir: &Path, id: &str, auto: bool, out: &mut Out) -> Result<()> {
    let hint = format!("Wait until it ends, then run codeumbrella stop {id} again.");
    let busy = || format!("another command works on the run {id}. {hint}");
    let command = CommandLock::take(dir)?.with_context(busy)?;
    let folder = command.folder().with_context(busy)?;
    if stop_asked(dir).is_some() && !has_command(dir)? {
        complete_stop(dir, &command, folder.as_ref(), false, out)?;
        return show(&Run::open(dir.to_path_buf())?, 0, None, &[], out);
    }
    let status = Run::open(dir.to_path_buf())?.state.status;
    let runs = dir.parent().context("the run has no runs folder")?;
    // Such a run has no command, so `stop` only ends its hold.
    let fault = auto && !stop_pending(dir)? && open_fault(runs, dir);
    ensure!(
        !ended(status) || fault || stop_pending(dir)?,
        "the run has the status {status:?}, not Running, so there is nothing to stop"
    );
    // A command that holds the lock is live. With no `ps` that finds it, this
    // command cannot end it.
    if Lock::is_held(dir) {
        let text = fs::read_to_string(dir.join("lock")).unwrap_or_default();
        let seen = holder(&text).map_or(Ok(false), is_runner)?;
        ensure!(
            seen,
            "the command of the run {id} works, but ps does not find it. Run the command with no sandbox."
        );
    }
    let waiting = status == Status::Waiting;
    // A Waiting run has no command and no worker. Its lock keeps an answer out.
    let held = (waiting || fault)
        .then(|| Lock::take_with_number(dir))
        .transpose();
    let held = held.map_err(|e| lock_error(e, busy()))?;
    if fault {
        // A `resume` can come before the lock, so look again.
        ensure!(
            open_fault(runs, dir),
            "the run {id} has no fault now, so stop changed nothing"
        );
        let run = Run::open(dir.to_path_buf())?;
        let marked = mark_stop(dir, id, "", out)?;
        // A worker can continue after the fault of its run.
        let ended = end_workers(dir, true);
        let told = tell_stop(&run, id, out)?;
        match ended {
            Err(e) => not_cleaned(out, id, &hide(&format!("{e:#}")))?,
            Ok(_) if marked && told => clean_stopped(dir, &command, folder.as_ref(), out)?,
            Ok(_) => {}
        }
        return show(&run, 0, None, &[], out);
    }
    let lock = dir.join("lock");
    if !waiting
        && let Some(runner) = holder(&fs::read_to_string(&lock).unwrap_or_default())
        && is_runner(runner)?
    {
        end_command(Some(dir), runner.0)?;
    }
    let marked = mark_stop(dir, id, "", out)?;
    let halt = || -> Result<Run> {
        end_workers(dir, true)?;
        // The ended command or an answer can write the notebook, so read it again.
        let mut run = Run::open(dir.to_path_buf())?;
        let now = run.state.status;
        ensure!(
            !waiting || now == Status::Waiting,
            "the run {id} has the status {now:?} now, not Waiting, so stop changed nothing"
        );
        halt_by_person(&mut run, waiting)?;
        Ok(run)
    };
    // With no stop, no next command must complete one.
    let run = halt().inspect_err(|_| drop_asked(dir))?;
    let told = tell_stop(&run, id, out)?;
    if held.is_none() {
        remove_alive(dir);
        Lock::set_aside(dir)?;
    }
    if marked && told {
        clean_stopped(dir, &command, folder.as_ref(), out)?;
    }
    show(&run, 0, None, &[], out)
}

/// Returns `text` with no terminal codes and one space for each other
/// character that can change what the terminal shows.
///
/// It removes CSI codes (ESC `[` or U+009B), OSC codes (ESC `]` or U+009D)
/// and string codes (ESC `P`, `X`, `^`, `_` or U+0090, U+0098, U+009E,
/// U+009F). It also removes ESC with middle characters and a last character,
/// and each other ESC with its next character. A code with no end goes away
/// up to the end of the text. Each other control character and each
/// character that changes the direction or the line becomes one space.
fn hide(text: &str) -> String {
    // A code ends at its last character, and that is never ESC. So `last` needs no reset.
    let (mut out, mut chars, mut last) = (String::new(), text.chars().peekable(), ' ');
    while let Some(c) = chars.next() {
        // A second ESC is not part of the code. It starts a new code.
        let next = chars.next_if(|&n| c == '\u{1b}' && n != '\u{1b}');
        let csi = c == '\u{9b}' || next == Some('[');
        let osc = c == '\u{9d}' || next == Some(']');
        let sos =
            next.is_some_and(|n| "PX^_".contains(n)) || "\u{90}\u{98}\u{9e}\u{9f}".contains(c);
        if csi || matches!(next, Some(' '..='/')) {
            let (mid, end) = if csi { ('?', '@') } else { ('/', '0') };
            while chars.next_if(|&n| (' '..=mid).contains(&n)).is_some() {}
            chars.next_if(|&n| (end..='~').contains(&n));
        } else if osc || sos {
            // The code ends at ESC `\`, at U+009C, or for OSC also at BEL.
            let mut end = |n| (std::mem::replace(&mut last, n), n) == ('\u{1b}', '\\');
            chars.find(|&n| end(n) || n == '\u{9c}' || (osc && n == '\u{7}'));
        } else if c != '\u{1b}' {
            out.push(if control_or_direction(c) { ' ' } else { c });
        }
    }
    out
}

/// Prints the next step of a Stopped run. `note` is the note that `status`
/// shows.
fn show_next(run: &Run, note: &str, out: &mut Out) -> Result<()> {
    if run.state.status != Status::Stopped {
        return Ok(());
    }
    if let Some(left) = known_cleaned(run) {
        let cause = cleanup_cause(left);
        out.line(&format!("This run cannot continue, {cause}"))?;
        for next in next_steps(&run.dir, left) {
            out.line(&next)?;
        }
    } else if note.contains(CHANGED) {
        out.line("A person must put the paper back first.")?;
    } else if refused_work(&run.state.note) {
        out.line("This run cannot continue, because a step refused its work copy.")?;
        out.line(&start_over(&run.dir, false))?;
    } else {
        let id = run_id(&run.dir);
        out.line(&format!("To continue: codeumbrella resume {id}"))?;
        out.line("Resume only after the person says yes. An AI must not give this approval.")?;
    }
    Ok(())
}

/// Takes the lines `About the task:` out of the result in the text of a
/// question note, after its start. Gives the other text and these lines. The
/// note of a run that does not wait keeps its text.
fn task_lines(rest: &str, waiting: bool) -> (String, Vec<&str>) {
    let parts = rest.split_once(RESULT_BEFORE).filter(|_| waiting);
    let Some((question, result)) = parts else {
        return (rest.to_owned(), Vec::new());
    };
    let result = result.strip_prefix(' ').unwrap_or(result);
    let (about, other): (Vec<_>, Vec<_>) = result
        .split('\n')
        .partition(|line| line.starts_with("About the task:"));
    let other = other.join("\n");
    (format!("{question}{RESULT_BEFORE} {other}"), about)
}

/// Prints the status text of a run. `others` is the count of the other
/// questions that wait. Gives back the print error of `out`.
fn show(
    run: &Run,
    others: usize,
    page: Option<&Path>,
    more: &[(&str, String)],
    out: &mut Out,
) -> Result<()> {
    // The screen gets a short note. The full text is in the log.
    // The start of a question note stays whole, so the PR link stays in the text.
    let head = run.head();
    let id = run.dir.file_name().unwrap_or_default().to_string_lossy();
    let cut = |text: &str| hide(text).chars().take(NOTE_CHARS).collect::<String>();
    // The path of the page and the first run folder path use none of the limit.
    let folder = hide(&run.dir.display().to_string());
    let cut_note = |text: &str| {
        let text = hide(text);
        let split = text.split_once(&folder).and_then(|(before, after)| {
            let left = NOTE_CHARS.checked_sub(before.chars().count())?;
            let after: String = after.chars().take(left).collect();
            Some(format!("{before}{folder}{after}"))
        });
        split.unwrap_or_else(|| text.chars().take(NOTE_CHARS).collect())
    };
    let plan = plan_part(&run.dir.join(PAGE));
    let id_part = format!(" ({id}): ");
    let task = head.strip_suffix(&id_part).unwrap_or_default();
    let full = if run.state.goal_tasks.is_empty() {
        run.state.note.clone()
    } else {
        goal_note(run)?
    };
    let mut about = Vec::new();
    let note = full.strip_prefix(&head).map_or_else(
        || cut_note(&full),
        |rest| {
            let (page, rest) = rest
                .strip_prefix(&plan)
                .map_or_else(|| (String::new(), rest), |after| (hide(&plan), after));
            let (rest, lines) = task_lines(rest, run.state.status == Status::Waiting);
            about = lines.into_iter().map(cut).collect();
            format!("{}{id_part}{page}{}", hide(task), cut_note(&rest))
        },
    );
    // One fact on each line. Each value starts at character 11.
    let line = |out: &mut Out, name: &str, value: &str| out.line(&format!("{name:<10}{value}"));
    let (state, total) = (&run.state, &run.state.total);
    line(out, "Run:", &id)?;
    line(out, "Status:", &format!("{:?}", state.status))?;
    let cause = cut(&run.state.inspector);
    let about = about.iter().map(|text| ("", text));
    let facts = [("Note:", &note)].into_iter().chain(about);
    for (name, value) in facts.chain([("Cause:", &cause)]) {
        if !value.is_empty() {
            line(out, name, value)?;
        }
    }
    if state.status == Status::Running {
        line(out, "Step:", state.at.as_deref().unwrap_or_default())?;
        let since = state.since.as_deref();
        if let Some(Ok(since)) = since.map(|t| OffsetDateTime::parse(t, &Rfc3339)) {
            let minutes = (OffsetDateTime::now_utc() - since).whole_minutes();
            let minutes = u64::try_from(minutes).unwrap_or(0);
            line(out, "Since:", &count(minutes, "minute"))?;
        }
    }
    if state.status == Status::Running {
        for wait in wait_notes(&run.dir) {
            line(out, "Note:", &wait)?;
        }
    }
    if state.conducting {
        for (name, value) in goal_lines(run)? {
            line(out, name, &hide(&value))?;
        }
    }
    if total.workers > 0 {
        line(out, "Workers:", &total.workers.to_string())?;
        let time = format!("{:.1} worker minutes", total.seconds / 60.0);
        line(out, "Time:", &time)?;
    }
    if total.workers > total.no_cost {
        line(out, "Cost:", &format!("{:.2} dollars", total.dollars))?;
    }
    if total.no_cost > 0 && total.no_cost < total.workers {
        line(out, "No cost:", &count(total.no_cost, "worker"))?;
    }
    show_next(run, &note, out)?;
    for (name, value) in more {
        line(out, name, value)?;
    }
    if let Some(page) = page {
        line(out, "Plan:", &page.display().to_string())?;
    }
    if others > 0 {
        let others = u64::try_from(others).unwrap_or(u64::MAX);
        line(out, "Waiting:", &count(others, "other question"))?;
    }
    let record = run.dir.join(log::RECORD);
    if record.exists() {
        line(out, "Record:", &record.display().to_string())?;
    }
    let log = run.dir.join("log.jsonl");
    line(out, "More:", &log.display().to_string())
}

/// The path of the queue file `name`.
fn queue_file(name: &str) -> PathBuf {
    Path::new(HOME).join("queue").join(name)
}

/// The name of the run in the folder `dir`.
fn run_id(dir: &Path) -> String {
    dir.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// Where one task of a goal is.
enum Task {
    /// Its file is in the queue.
    Queued,
    /// Its run is `Done` with a record of this merge commit.
    Complete(PathBuf, String),
    /// A live command works on its run.
    AtWork(PathBuf),
    /// Its run is not complete, and no command works on it.
    Idle(PathBuf),
    /// The queue and the runs do not have it.
    Gone,
}

/// The commit in the text of a record of a merge.
fn merge_commit(record: &str) -> Option<&str> {
    let commit = record.lines().find_map(|l| l.strip_prefix("Merge commit:"));
    commit.map(str::trim)
}

/// Looks in the queue and in the run folders for the task `name`.
fn task_of(runs: &Path, name: &str) -> Result<Task> {
    if queue_file(name).exists() {
        return Ok(Task::Queued);
    }
    let Some(dir) = run_of_task(runs, name)? else {
        return Ok(Task::Gone);
    };
    // With no answer of `ps`, the command of a lock can be live.
    let live = |text: String| holder(&text).is_none_or(|h| is_runner(h).unwrap_or(true));
    if Lock::is_held(&dir) || fs::read_to_string(dir.join("lock")).is_ok_and(live) {
        return Ok(Task::AtWork(dir));
    }
    let done = Run::open(dir.clone())?.state.status == Status::Done;
    let record = fs::read_to_string(dir.join("merged")).unwrap_or_default();
    Ok(match merge_commit(&record).filter(|_| done) {
        Some(commit) => Task::Complete(dir, commit.to_owned()),
        None => Task::Idle(dir),
    })
}

/// The paths of the line `Files:` of a task. A folder contains its files, and
/// capital letters make no difference. A path with `*` counts as the folder
/// before the `*`.
fn task_paths(text: &str) -> Vec<String> {
    let Some(line) = text.lines().find_map(|l| l.strip_prefix("Files:")) else {
        return Vec::new();
    };
    let path = |path: &str| {
        let path = path.replace('`', "").trim().to_lowercase();
        let path = path.strip_prefix("./").unwrap_or(&path);
        let path = match path.split_once('*') {
            Some((before, _)) => before.rsplit_once('/').map_or("", |(folder, _)| folder),
            None => path,
        };
        path.trim_end_matches('/').to_owned()
    };
    line.split(',').map(path).collect()
}

/// Tells if the tasks `one` and `two` have a path in common. An empty path, as
/// from `*`, stands for each path.
fn same_files(one: &str, two: &str) -> bool {
    let inside = |a: &str, b: &str| {
        a.is_empty() || a == b || b.strip_prefix(a).is_some_and(|r| r.starts_with('/'))
    };
    let two = task_paths(two);
    let paths = task_paths(one);
    paths
        .iter()
        .any(|a| two.iter().any(|b| inside(a, b) || inside(b, a)))
}

/// Tells if the trial branch in the clean copy of the goal has `commit`.
fn in_trial(goal: &Path, commit: &str) -> bool {
    let branch = format!("refs/remotes/origin/{}", trial_branch(&run_id(goal)));
    let mut git = walled_git(&goal.join("clean"));
    git.args(["merge-base", "--is-ancestor", commit, &branch]);
    git.output().is_ok_and(|o| o.status.success())
}

/// Gets the new commits of the trial branch into the clean copy of the goal.
fn fetch_trial(goal: &Path) -> Result<()> {
    let branch = trial_branch(&run_id(goal));
    let mut git = walled_git(&goal.join("clean"));
    git.env_remove("GIT_ALLOW_PROTOCOL");
    git.args(["fetch", "--quiet", "--recurse-submodules=no", "origin"]);
    git.arg(format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"));
    let out = git.output().context("cannot start git")?;
    let error = String::from_utf8_lossy(&out.stderr);
    let error = error.trim();
    ensure!(
        out.status.success(),
        "cannot read the trial branch {branch} from origin: {error}"
    );
    Ok(())
}

/// The first line `Needs:` of the task `text` that is not complete on the
/// trial branch.
fn open_need(runs: &Path, goal: &Path, text: &str) -> Result<Option<String>> {
    for need in text.lines().filter_map(|l| l.strip_prefix("Needs:")) {
        let need = need.trim();
        if !matches!(task_of(runs, need)?, Task::Complete(_, c) if in_trial(goal, &c)) {
            return Ok(Some(need.to_owned()));
        }
    }
    Ok(None)
}

/// Tells if the goal saw a kill of the command of the task `name`. Also no
/// new command worked on its run. `task` is where the task is.
fn is_killed(goal: &Run, name: &str, task: &Task) -> Result<bool> {
    if !goal.state.goal_killed.contains(name) {
        return Ok(false);
    }
    Ok(match task {
        // With no answer of `ps`, the file `lock` of the dead command stays.
        Task::AtWork(dir) => !Lock::is_held(dir),
        // A run that stopped for a different cause had a new command.
        Task::Idle(dir) => match Run::open(dir.clone())?.state.status {
            Status::Waiting => false,
            Status::Stopped => killed(dir)?,
            _ => true,
        },
        Task::Queued => true,
        Task::Complete(..) | Task::Gone => false,
    })
}

/// The end of a cause that tells how to start the task again.
fn start_again(goal: &Run) -> String {
    let id = run_id(&goal.dir);
    format!(". To start the task again, run `codeumbrella resume {id}`")
}

/// The cause of a task whose command got a kill.
fn kill_cause(goal: &Run) -> String {
    format!("its command got a kill{}", start_again(goal))
}

/// Why the task `name` of the goal `goal` is not complete.
fn task_cause(runs: &Path, goal: &Run, name: &str) -> Result<String> {
    let task = task_of(runs, name)?;
    if is_killed(goal, name, &task)? {
        return Ok(kill_cause(goal));
    }
    Ok(match task {
        Task::Queued => {
            let text = task_text(&queue_file(name))?;
            if !goal.state.same_as_yes(name, text.as_bytes()) {
                "the task changed after the yes".to_owned()
            } else if let Some(cause) = goal.state.goal_failed.get(name) {
                cause.clone()
            } else if let Some(need) = open_need(runs, &goal.dir, &text)? {
                format!("it needs {need}")
            } else {
                "it did not start".to_owned()
            }
        }
        Task::AtWork(_) => "a command still works on its run".to_owned(),
        Task::Idle(dir) => {
            let state = Run::open(dir)?.state;
            match state.status {
                Status::Waiting if !state.goal_cause.is_empty() => state.goal_cause,
                Status::Done => "its run has no record of a merge".to_owned(),
                Status::Running => "the command of its run ended".to_owned(),
                _ => state.note,
            }
        }
        Task::Complete(..) => "it is complete".to_owned(),
        Task::Gone => "the queue and the runs do not have it".to_owned(),
    })
}

/// Tells if the merge `commit` of a task counts for the goal. A goal that is
/// `Done`, or with no clean copy, has only the records.
fn merged_in_goal(goal: &Run, commit: &str) -> bool {
    let record_only = goal.state.status == Status::Done || !goal.dir.join("clean").exists();
    record_only || in_trial(&goal.dir, commit)
}

/// The next steps of the task run of `task`, if that run cannot continue.
fn lost_task(task: &Task) -> Option<Vec<String>> {
    let Task::Idle(dir) = task else {
        return None;
    };
    let run = Run::open(dir.clone()).ok()?;
    let left = known_cleaned(&run)?;
    Some(next_steps(dir, left))
}

/// The note of the goal with no sentence that names a `resume` that does not
/// help.
fn goal_note(goal: &Run) -> Result<String> {
    let (note, again) = (&goal.state.note, start_again(goal));
    if known_cleaned(goal).is_some() {
        return Ok(note.replace(&again, ""));
    }
    let runs = goal.dir.parent().context("the run has no runs folder")?;
    let mut lost = Vec::new();
    for name in goal.state.goal_tasks.keys() {
        if lost_task(&task_of(runs, name)?).is_some() {
            lost.push(format!("{name}: "));
        }
    }
    let line = |line: &str| {
        if lost.iter().any(|name| line.starts_with(name)) {
            line.replace(&again, "")
        } else {
            line.to_owned()
        }
    };
    Ok(note.split('\n').map(line).collect::<Vec<_>>().join("\n"))
}

/// The lines of `status` about the tasks of a goal.
fn goal_lines(run: &Run) -> Result<Vec<(&'static str, String)>> {
    let runs = run.dir.parent().context("the run has no runs folder")?;
    let goal = run_id(&run.dir);
    let (mut lines, mut done) = (Vec::new(), 0);
    let (again, lost) = (start_again(run), known_cleaned(run).is_some());
    let resume = if lost {
        String::new()
    } else {
        format!("  codeumbrella resume {goal}")
    };
    for name in run.state.goal_tasks.keys() {
        let task = task_of(runs, name)?;
        if let Some(steps) = lost_task(&task) {
            let cause = task_cause(runs, run, name)?.replace(&again, "");
            let steps = steps.join("  ");
            lines.push(("Waits:", format!("{name}  {cause}  {steps}{resume}")));
            continue;
        }
        if is_killed(run, name, &task)? {
            lines.push(("Waits:", format!("{name}  {}", kill_cause(run))));
            continue;
        }
        let line = match task {
            Task::Complete(dir, commit) if merged_in_goal(run, &commit) => {
                done += 1;
                ("Done:", format!("{name}  {}", run_id(&dir)))
            }
            Task::Complete(_, commit) => {
                let cause =
                    format!("the copy of the trial branch does not have its commit {commit}");
                ("Waits:", format!("{name}  {cause}"))
            }
            Task::AtWork(dir) => {
                let id = run_id(&dir);
                let at = Run::open(dir)?.state.at.unwrap_or_default();
                ("At work:", format!("{name}  {id}  {at}"))
            }
            Task::Idle(dir) if Run::open(dir.clone())?.state.status == Status::Waiting => {
                let id = run_id(&dir);
                let state = Run::open(dir)?.state;
                let (at, cause) = (state.at.unwrap_or_default(), state.goal_cause);
                let next = format!("codeumbrella answer {id} {at} yes|no{resume}");
                ("Waits:", format!("{name}  {id}  {cause}  {next}"))
            }
            _ => (
                "Waits:",
                format!("{name}  {}", task_cause(runs, run, name)?),
            ),
        };
        lines.push(line);
    }
    if lost {
        for (_, value) in &mut lines {
            *value = value.replace(&again, "");
        }
    }
    let all = count(run.state.goal_tasks.len(), "task");
    lines.insert(0, ("Goal:", format!("{done} of {all}")));
    Ok(lines)
}

/// Tells if `clean` with no run id keeps the copies of the run in `dir`. It
/// keeps the copies of a stopped goal. It also keeps those of a task run until
/// its goal is `Done`.
fn used_by_goal(runs: &Path, dir: &Path) -> bool {
    let Ok(run) = Run::open(dir.to_path_buf()) else {
        return false;
    };
    let open =
        |goal: &String| Run::open(runs.join(goal)).is_ok_and(|g| g.state.status != Status::Done);
    run.state.conducting && run.state.status == Status::Stopped
        || run.state.status != Status::Done && run.state.goal.as_ref().is_some_and(open)
}

/// Gives an error if the run in `dir` is not a goal at its task runs. It also
/// gives one if a different command works on the goal. Only the command that
/// started this command can work on it.
fn check_conductor(dir: &Path, graph: &Graph) -> Result<()> {
    let state = Run::open(dir.to_path_buf())?.state;
    let step = state.at.as_deref().and_then(|at| graph.steps.get(at));
    let runs = step.is_some_and(|s| s.kind == Kind::Runs);
    ensure!(
        state.status == Status::Running && runs && parent_has_lock(dir),
        "only the command of a goal starts this command, while it does its task runs"
    );
    Ok(())
}

/// The command of one task run that works, and its record in the run folder.
struct Working {
    child: Child,
    record: Option<PathBuf>,
}

/// Starts the command of the task `name`. Its output goes into a file of the
/// goal run.
fn start_task(goal: &Path, name: &str, options: &[String]) -> Result<Working> {
    let folder = goal.join("task-output");
    fs::create_dir_all(&folder).with_context(|| format!("cannot make {}", folder.display()))?;
    let path = folder.join(format!("{name}.log"));
    let mut file = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    let mut args = options.to_vec();
    args.extend(["goal-task".to_owned(), run_id(goal), name.to_owned()]);
    print_line(&mut file, &format!("codeumbrella {}", args.join(" ")))?;
    let child = Command::new(env::current_exe()?)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .spawn()
        .context("cannot start the command of a task")?;
    // A new start of the goal ends each recorded command that is live.
    let record = record_command(child.id(), goal);
    Ok(Working { child, record })
}

/// The last line of the output of the command of the task `name`.
fn last_output(goal: &Path, name: &str) -> String {
    let path = goal.join("task-output").join(format!("{name}.log"));
    let text = fs::read_to_string(path).unwrap_or_default();
    let line = text.lines().rfind(|l| !l.trim().is_empty());
    hide(line.unwrap_or("its command gave no output"))
}

/// Tells if the run in `dir` stopped because of a kill of its command.
fn killed(dir: &Path) -> Result<bool> {
    let stopped = Run::open(dir.to_path_buf())?.state.status == Status::Stopped;
    let lines = events(dir)?;
    let last = lines.iter().rfind(|l| l["event"] == "stopped");
    Ok(stopped && last.is_some_and(|l| l["why"] == "kill"))
}

/// The state of the notebook of a run as text.
fn notebook(dir: &Path) -> String {
    fs::read_to_string(dir.join("state.json")).unwrap_or_default()
}

/// What the command of a goal knows about its task commands.
#[derive(Default)]
struct Conductor {
    working: BTreeMap<String, Working>,
    /// The tasks that went on after a kill. Each one does that one time.
    after_kill: BTreeSet<String>,
    /// The tasks whose command got a kill while this command of the goal
    /// worked.
    kills: BTreeSet<String>,
    /// The notebook of each task run at the end of its last command.
    looked: BTreeMap<String, String>,
}

impl Conductor {
    /// Tells if the task `name` needs a new command now.
    fn ready(&mut self, goal: &Run, runs: &Path, name: &str, out: &mut Out) -> Result<bool> {
        if self.working.contains_key(name) || goal.state.goal_failed.contains_key(name) {
            return Ok(false);
        }
        match task_of(runs, name)? {
            Task::Queued => {
                let text = task_text(&queue_file(name))?;
                Ok(goal.state.same_as_yes(name, text.as_bytes())
                    && open_need(runs, &goal.dir, &text)?.is_none()
                    && !self.file_in_use(goal, runs, &text)?)
            }
            Task::Idle(dir) => {
                repair(&dir, out)?;
                if killed(&dir)? {
                    return Ok(self.after_kill.insert(name.to_owned()));
                }
                let state = Run::open(dir.clone())?.state;
                // With no cause, the rule did not look at this question. The
                // person can start the run while its command ends.
                let changed =
                    state.goal_cause.is_empty() || self.looked.get(name) != Some(&notebook(&dir));
                Ok(state.status == Status::Waiting && changed)
            }
            _ => Ok(false),
        }
    }

    /// Tells if a task run at work changes a file of the task `text`. Two runs
    /// that work at the same time do not change the same file.
    fn file_in_use(&self, goal: &Run, runs: &Path, text: &str) -> Result<bool> {
        for other in goal.state.goal_tasks.keys() {
            let theirs = match task_of(runs, other)? {
                Task::AtWork(dir) => dir.join("task.txt"),
                // A new command did not move the file into its run yet.
                Task::Queued if self.working.contains_key(other) => queue_file(other),
                Task::Idle(dir) if self.working.contains_key(other) => dir.join("task.txt"),
                _ => continue,
            };
            let theirs = match fs::read_to_string(theirs) {
                Ok(theirs) => theirs,
                // The command moved the file between the two reads.
                Err(_) => match run_of_task(runs, other)? {
                    Some(dir) => task_text(&dir.join("task.txt"))?,
                    None => continue,
                },
            };
            if same_files(text, &theirs) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Waits until one or more commands end, and keeps what they did.
    fn collect(&mut self, goal: &mut Run, runs: &Path, out: &mut Out) -> Result<()> {
        let mut pause = FIRST_PAUSE;
        let ended = loop {
            let mut ended = Vec::new();
            for (name, working) in &mut self.working {
                if let Some(status) = working.child.try_wait()? {
                    ended.push((name.clone(), status));
                }
            }
            if !ended.is_empty() {
                break ended;
            }
            std::thread::sleep(pause);
            pause = next_pause(pause);
        };
        for (name, end) in ended {
            if let Some(record) = self.working.remove(&name).and_then(|w| w.record) {
                remove(&record)?;
            }
            goal.state.goal_started.remove(&name);
            goal.save()?;
            if end.signal().is_some() && self.after_a_kill(goal, runs, &name, out)? {
                out.line(&format!("End: {name}  killed"))?;
                continue;
            }
            let good = end.success();
            let status = match run_of_task(runs, &name)? {
                Some(dir) if good && !queue_file(&name).exists() => {
                    self.looked.insert(name.clone(), notebook(&dir));
                    format!("{:?}", Run::open(dir)?.state.status)
                }
                // With its file in the queue, or after an error of its command,
                // the task does not start again.
                _ => {
                    let cause = last_output(&goal.dir, &name);
                    goal.state.goal_failed.insert(name.clone(), cause);
                    goal.save()?;
                    "did not start".to_owned()
                }
            };
            out.line(&format!("End: {name}  {status}"))?;
        }
        Ok(())
    }

    /// Handles the command of the task `name` that a signal ended. It starts
    /// again one time, if `ps` answers. Gives `false` for a `stop` of the
    /// person, which is no kill.
    fn after_a_kill(
        &mut self,
        goal: &mut Run,
        runs: &Path,
        name: &str,
        out: &mut Out,
    ) -> Result<bool> {
        let dir = run_of_task(runs, name)?.filter(|_| !queue_file(name).exists());
        if let Some(dir) = &dir {
            // A `stop` holds `command.lock` until it wrote its record. A leftover
            // worker can have the lock of the run folder, so no wait for that one.
            CommandLock::wait(dir)?;
            let lines = events(dir)?;
            let last = lines.iter().rfind(|l| l["event"] == "stopped");
            let person = last.is_some_and(|l| l["why"] == PERSON_STOP);
            // A `resume` after that stop makes it old.
            if person && !since_stop(&lines, "resumed") {
                return Ok(false);
            }
        }
        // The goal command is live, so a correct `ps` gives its start time.
        // With no answer, the worker of the dead command can still work.
        let has_ps = process(std::process::id(), "lstart", true).is_ok_and(|p| !p.1.is_empty());
        if has_ps && self.kills.insert(name.to_owned()) {
            // `ready` starts it again.
            self.after_kill.remove(name);
            return Ok(true);
        }
        if let Some(dir) = dir.filter(|_| has_ps) {
            repair(&dir, out)?;
        }
        goal.state.goal_killed.insert(name.to_owned());
        let cause = kill_cause(goal);
        goal.state.goal_failed.insert(name.to_owned(), cause);
        goal.save()?;
        Ok(true)
    }
}

/// Does the task runs of the goal `goal`, up to `max` at the same time. A bad
/// result tells each task that is not complete, with its cause.
fn conduct(goal: &mut Run, graph: &Graph, max: usize, options: &[String]) -> Result<Outcome> {
    let runs = goal.dir.parent().context("the run has no runs folder")?;
    let runs = runs.to_path_buf();
    let names: Vec<String> = goal.state.goal_tasks.keys().cloned().collect();
    // A print error must not stop the task runs.
    let mut out = Out {
        keep: true,
        error: None,
    };
    goal.state.goal_failed.clear();
    goal.state.goal_started.clear();
    goal.save()?;
    let mut conductor = Conductor::default();
    let mut no_fetch = None;
    loop {
        // At the start and after each end of a task command, also while a
        // different task works.
        if no_fetch.is_none() {
            no_fetch = fetch_trial(&goal.dir).err();
        }
        for name in names.iter().filter(|_| no_fetch.is_none()) {
            if conductor.working.len() < max && conductor.ready(goal, &runs, name, &mut out)? {
                if goal.state.goal_killed.remove(name) {
                    goal.save()?;
                }
                let working = start_task(&goal.dir, name, options)?;
                out.line(&format!("Start: {name}"))?;
                conductor.working.insert(name.clone(), working);
                goal.state.goal_started.insert(name.clone());
                goal.save()?;
            }
        }
        write_page(&goal.dir, Some(graph));
        if conductor.working.is_empty() {
            break;
        }
        conductor.collect(goal, &runs, &mut out)?;
    }
    let mut left = Vec::new();
    for name in &names {
        let cause = match task_of(&runs, name)? {
            Task::Complete(_, commit) if in_trial(&goal.dir, &commit) => continue,
            Task::Complete(_, commit) => {
                format!("the trial branch does not have its merge commit {commit}")
            }
            _ => task_cause(&runs, goal, name)?,
        };
        left.push(format!("{name}: {}", hide(&cause)));
    }
    if left.is_empty() {
        let summary = "All tasks of the goal are complete.".to_owned();
        return Ok(Outcome { ok: true, summary });
    }
    let step = goal.state.at.as_deref().unwrap_or_default();
    let mut left = left.join("\n");
    // `status` cuts a long note. So the error comes after short causes only.
    if let Some(e) = no_fetch {
        let error = hide(&format!("{e:#}"));
        left = if left.chars().count() <= CAUSE_CHARS {
            format!("{left}\n{error}")
        } else {
            format!("{error}\n{left}")
        };
    }
    let summary = format!("Step {step}: tasks are not complete.\n{left}");
    Ok(Outcome { ok: false, summary })
}

/// The files of the queue, in the sequence of their names.
fn queued() -> Result<Vec<PathBuf>> {
    sorted(&Path::new(HOME).join("queue"))
}

/// The text of a task file. A link or a folder is an error: no read out of the queue.
fn task_text(path: &Path) -> Result<String> {
    let plain = fs::symlink_metadata(path).is_ok_and(|m| m.is_file());
    let shown = hide(&path.display().to_string());
    ensure!(plain, "{shown} is not a plain file");
    fs::read_to_string(path).with_context(|| format!("cannot read {shown}"))
}

/// Gives an error with the cause if the task `text` is held. It must not be
/// empty. Each line `Needs:` must name a queue task that is Done with its
/// merge. Gives a line for each one, with the run that did it.
fn check_needs(runs: &Path, text: &str) -> Result<Vec<String>> {
    ensure!(!text.trim().is_empty(), "the file is empty");
    let names = text.lines().filter_map(|l| l.strip_prefix("Needs:"));
    let done = |n| {
        let id = check_need(runs, n)?;
        Ok(format!("Needs: {} is done in {}", hide(n), hide(&id)))
    };
    names.map(str::trim).map(done).collect()
}

/// Gives an error with the cause if the queue task `name` is not Done with its
/// merge. `HEAD` of the project folder must have the merge commit. Gives the id
/// of the run that did it.
fn check_need(runs: &Path, name: &str) -> Result<String> {
    let waits = |f: &PathBuf| f.file_name() == Some(name.as_ref());
    ensure!(!queued()?.iter().any(waits), "{name} is in the queue");
    let newest = run_of_task(runs, name)?;
    let dir = newest.with_context(|| format!("no task has the name {name}"))?;
    let id = dir.file_name().unwrap_or_default().to_string_lossy();
    let status = Run::open(dir.clone())?.state.status;
    // With the record, only the steps after the merge are not done.
    let after = if status == Status::Stopped && dir.join("merged").exists() {
        format!(
            ". Its merge is done. Run `codeumbrella resume {id}` only after the person says yes."
        )
    } else {
        String::new()
    };
    ensure!(
        status == Status::Done,
        "the run {id} of {name} has the status {status:?}{after}"
    );
    let record = bytes(&dir.join("merged"))?.unwrap_or_default();
    let record = String::from_utf8_lossy(&record);
    let commit = merge_commit(&record)
        .with_context(|| format!("the run {id} of {name} has no record of a merge"))?;
    let mut git = Command::new("git");
    git.args(["merge-base", "--is-ancestor", commit, "HEAD"]);
    let found = git.output().context("cannot start git")?;
    // Git gives no text if it knows the commit and `HEAD` does not have it.
    let error = String::from_utf8_lossy(&found.stderr);
    let cause = format!(
        "the project folder does not have the merge commit {commit} of {name}. Run `git pull`. {error}"
    );
    ensure!(found.status.success(), "{}", cause.trim_end());
    Ok(id.into_owned())
}

/// The newest run that got the queue task `name`. A run with no `task.txt` did
/// not get the task. A task can go back to the queue. Its run then comes after
/// each other run, because two ids of the same second are in no sequence.
fn run_of_task(runs: &Path, name: &str) -> Result<Option<PathBuf>> {
    let is_start = |l: &Value| l["event"] == "started" && l["queue_file"] == name;
    let mut back = None;
    for dir in sorted(runs)?.into_iter().rev().filter(|d| d.is_dir()) {
        let task = dir.join("task.txt");
        let has_task = task.try_exists();
        let has_task = has_task.with_context(|| format!("cannot read {}", task.display()))?;
        if !has_task {
            continue;
        }
        let lines = events(&dir)?;
        if !lines.iter().any(is_start) {
            continue;
        }
        if !lines.iter().any(|l| l["event"] == "requeued") {
            return Ok(Some(dir));
        }
        back = back.or(Some(dir));
    }
    Ok(back)
}

/// The cause that holds the queue task `file`, if the notebook of a goal has
/// that task.
fn held_by_goal(runs: &Path, file: &Path) -> Result<Option<String>> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let goal = sorted(runs)?.into_iter().find_map(|dir| {
        let run = Run::open(dir).ok()?;
        let has = run.state.goal_tasks.contains_key(name.as_ref());
        has.then_some(run)
    });
    Ok(goal.map(|goal| {
        let id = run_id(&goal.dir);
        let does = if known_cleaned(&goal).is_some() {
            "has this task and cannot continue"
        } else {
            "starts this task"
        };
        format!("the goal {id} {does}. To do it alone, give its file a new name.")
    }))
}

/// Prints for each task that waits: the file name and its `Files:` line. A task
/// with a `Purpose:` line gets that line below. A held task gets a line `Held:`
/// with the cause. Then it prints a line for each run that has a task and did
/// no step.
fn queue(cli: &Cli, runs: &Path, out: &mut Out) -> Result<()> {
    let max = auto_max(cli);
    let work = match max {
        Some(_) => {
            repair_all(runs, true, out)?;
            at_work(runs)?
        }
        None => Vec::new(),
    };
    let files = queued()?;
    if files.is_empty() {
        out.line("The queue is empty.")?;
    }
    for path in files {
        let text = task_text(&path)?;
        let given = text.lines().find(|l| l.starts_with("Files:"));
        let files = hide(given.unwrap_or("Files: not given"));
        let name = hide(&path.file_name().unwrap_or_default().to_string_lossy());
        out.line(&format!("{name}  {}", files.trim()))?;
        if let Some(purpose) = text.lines().find(|l| l.starts_with("Purpose:")) {
            out.line(&format!("  {}", hide(purpose).trim()))?;
        }
        if let Some(cause) = held_by_goal(runs, &path)? {
            out.line(&format!("  Held: {cause}"))?;
            continue;
        }
        match check_needs(runs, &text) {
            Ok(done) => done.iter().try_for_each(|d| out.line(&format!("  {d}")))?,
            Err(e) => out.line(&format!("  Held: {}", hide(&format!("{e:#}"))))?,
        }
    }
    for dir in sorted(runs)?.iter().filter(|dir| not_started(dir)) {
        let id = hide(&dir.file_name().unwrap_or_default().to_string_lossy());
        out.line(&format!(
            "Not started: {id}. The queue does not have its task. Run `codeumbrella status {id}`."
        ))?;
    }
    let Some(max) = max else {
        return Ok(());
    };
    for (id, _) in work.iter().filter(|(_, w)| matches!(w, Work::Unreadable)) {
        let id = hide(id);
        out.line(&format!(
            "Not readable: {id}. It keeps one position. Move its folder out of .codeumbrella/runs/."
        ))?;
    }
    out.line(&format!(
        "Automatic start: {}",
        start_state(runs, max, work.len())
    ))
}

/// Tells if a run has a task, did no step, and had no change in the last
/// `STALE` seconds. A fresh run can be one that starts at this moment.
fn not_started(dir: &Path) -> bool {
    let has = |name| dir.join(name).exists();
    let quiet = if has("state.json") {
        Run::open(dir.to_path_buf()).is_ok_and(|r| r.state.status == Status::Running)
            && ![ALIVE, "state.json"].iter().any(|f| fresh(&dir.join(f)))
    } else {
        !fresh(dir)
    };
    has("task.txt") && !has("log.jsonl") && quiet
}

/// The maximum of the line `auto_start`. A sheet that is not good has none, so
/// the commands that need no sheet work as before.
fn auto_max(cli: &Cli) -> Option<u32> {
    let graph = Graph::load(&cli.sheet, &cli.roles).ok()?;
    graph.auto_start.map(|line| line.max_runs)
}

/// Starts `auto-start` with no wait for it. An error prints one line.
fn start_later(options: &[String]) {
    let log = Path::new(HOME).join(START_LOG);
    if let Err(e) = spawn_auto_start(&log, options) {
        let shown = log.display();
        log::warn(&format!(
            "cannot start the automatic start with {shown}: {e:#}"
        ));
    }
}

fn spawn_auto_start(log: &Path, options: &[String]) -> Result<()> {
    let mut file = fs::OpenOptions::new();
    let file = file.append(true).create(true).open(log)?;
    // An automatic start always uses the default limit of free space.
    let kept = options.chunks(2).filter(|o| o[0] != "--min-free-gb");
    // The shell ends at once, so the new command is not below this one. A
    // `stop` of this run then does not end it.
    let ended = Command::new("/bin/sh")
        .args(["-c", r#""$@" &"#, "sh"])
        .arg(env::current_exe()?)
        .args(kept.flatten())
        .arg("auto-start")
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(file.try_clone()?)
        .stderr(file)
        .status()?;
    ensure!(ended.success(), "the shell gave {ended}");
    Ok(())
}

/// Waits for the lock of the automatic starts. It keeps the count of the runs
/// and the move of a task file together.
fn start_lock() -> Result<fs::File> {
    let path = Path::new(HOME).join(START_LOCK);
    wait_for_lock(&path).with_context(|| format!("cannot lock the file {}", path.display()))
}

/// Makes the lock file `path` if it is not there, and waits for its lock. The
/// end of the value frees the lock.
fn wait_for_lock(path: &Path) -> io::Result<fs::File> {
    // As `command.lock`, so no worker can open the file to read.
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false).mode(0o200);
    let file = options.open(path)?;
    file.lock()?;
    Ok(file)
}

/// Repairs each run with a dead command. An error does not end the command.
/// `auto` is as for `repair_between_starts`.
fn repair_all(runs: &Path, auto: bool, out: &mut Out) -> Result<()> {
    for dir in sorted(runs)? {
        if dir.join("state.json").exists()
            && let Err(e) = repair_between_starts(auto, &dir, out)
        {
            let shown = hide(&dir.display().to_string());
            let error = hide(&format!("{e:#}"));
            log::warn(&format!("cannot repair the run {shown}: {error}"));
        }
    }
    Ok(())
}

/// Why a run keeps one position.
enum Work {
    /// It is Running or Waiting.
    Task,
    /// No command can read its notebook.
    Unreadable,
    /// It has no notebook at this moment.
    Starting,
}

/// The runs at work, each with its id.
fn at_work(runs: &Path) -> Result<Vec<(String, Work)>> {
    let mut found = Vec::new();
    for dir in sorted(runs)?.into_iter().filter(|d| d.is_dir()) {
        let work = if fs::symlink_metadata(dir.join("state.json")).is_ok() {
            match Run::open(dir.clone()) {
                Ok(run) if ended(run.state.status) => continue,
                Ok(_) => Work::Task,
                Err(_) => Work::Unreadable,
            }
        } else if fresh(&dir) {
            Work::Starting
        } else {
            continue;
        };
        found.push((run_id(&dir), work));
    }
    Ok(found)
}

/// Tells if the run in `dir` stopped with a fault, and no `resume`, `requeue`
/// or `clean` came after it.
fn has_fault(dir: &Path) -> bool {
    let stopped = Run::open(dir.to_path_buf()).is_ok_and(|r| r.state.status == Status::Stopped);
    if !stopped {
        return false;
    }
    // With no events to read, the run holds the starts.
    let lines = match events(dir) {
        Ok(lines) => lines,
        Err(e) => {
            log::warn(&hide(&format!("{e:#}")));
            return true;
        }
    };
    let last = lines.iter().rfind(|l| l["event"] == "stopped");
    last.is_some_and(|l| l["why"] == "problem" || l["why"] == "kill")
        && !since_stop(&lines, "resumed")
        && !since_stop(&lines, "requeued")
        && !since_stop(&lines, "closed")
}

/// Tells if the run in `dir` has a fault that holds the automatic starts. The
/// fault of a task run counts only while its goal is not at its end.
fn open_fault(runs: &Path, dir: &Path) -> bool {
    if !has_fault(dir) {
        return false;
    }
    let goal = Run::open(dir.to_path_buf()).ok().and_then(|r| r.state.goal);
    goal.is_none_or(|goal| {
        let goal = runs.join(goal);
        Run::open(goal.clone()).map_or(true, |g| !ended(g.state.status)) || has_fault(&goal)
    })
}

/// The ids of the runs with an open fault.
fn faults(runs: &Path) -> Result<Vec<String>> {
    let dirs = sorted(runs)?.into_iter();
    Ok(dirs
        .filter(|d| open_fault(runs, d))
        .map(|d| run_id(&d))
        .collect())
}

/// The text about the automatic start for `queue` and `status`. `count` is the
/// count of the runs at work.
fn start_state(runs: &Path, max: u32, count: usize) -> String {
    let off = runs.with_file_name(START_OFF);
    let faults = faults(runs).unwrap_or_else(|e| {
        log::warn(&hide(&format!("{e:#}")));
        Vec::new()
    });
    let mut text = if fs::symlink_metadata(&off).is_ok() {
        format!("off, {}", off.display())
    } else if let [first, others @ ..] = faults.as_slice() {
        let others = u64::try_from(others.len()).unwrap_or(u64::MAX);
        let others = log::count(others, "other run");
        let refused = Run::open(runs.join(first)).is_ok_and(|r| refused_work(&r.state.note));
        let resume = if refused {
            String::new()
        } else {
            format!("`codeumbrella resume {first}`, ")
        };
        format!(
            "held, {first} has a fault, and {others}. Run {resume}`codeumbrella requeue {first}`, `codeumbrella stop {first}` or `codeumbrella clean {first}`. `stop` and `clean` can remove the folder `work` of the run."
        )
    } else {
        format!("on, {count} of {max} runs at work")
    };
    let file = runs.with_file_name(START_ERROR);
    match fs::read_to_string(&file) {
        Ok(errors) => {
            let errors: Vec<&str> = errors.lines().collect();
            text = format!("{text}. Error: {}", errors.join(". Error: "));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => text = format!("{text}. Error: cannot read {}: {e}", file.display()),
    }
    hide(&text)
}

/// The first task of the queue that can start by itself.
fn free_task(runs: &Path) -> Result<Option<PathBuf>> {
    for file in queued()? {
        if held_by_goal(runs, &file)?.is_some() {
            continue;
        }
        let text = task_text(&file)?;
        if check_needs(runs, &text).is_ok() {
            return Ok(Some(file));
        }
    }
    Ok(None)
}

/// The first file of the list of goals.
fn first_goal() -> Result<Option<PathBuf>> {
    let files = sorted(&Path::new(HOME).join("goals"))?;
    let hidden = |f: &PathBuf| {
        f.file_name()
            .is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
    };
    Ok(files.into_iter().find(|f| !hidden(f)))
}

/// The goal file that can start by itself. The newest goal run must be
/// complete, and no run can be a goal that this command cannot see.
fn free_goal(runs: &Path, work: &[(String, Work)]) -> Result<Option<PathBuf>> {
    if work.iter().any(|(_, w)| !matches!(w, Work::Task)) {
        return Ok(None);
    }
    // The newest second of a goal run, and if a goal of it is not complete.
    let mut newest: Option<(u64, bool)> = None;
    for dir in sorted(runs)? {
        let Ok(run) = Run::open(dir.clone()) else {
            continue;
        };
        if !run.state.is_goal {
            continue;
        }
        let id = run_id(&dir);
        let second = id.split('-').nth(1).and_then(|s| s.parse().ok());
        let second: u64 = second.with_context(|| format!("{id} is not a run id"))?;
        let complete = run.state.status == Status::Done && run.state.conducting;
        newest = newest.max(Some((second, !complete)));
    }
    match newest {
        Some((_, false)) => first_goal(),
        _ => Ok(None),
    }
}

/// Starts the goal of the file `file`, and makes `graph` start at the step of a
/// goal.
fn start_goal_file(
    cli: &Cli,
    runs: &Path,
    file: &Path,
    graph: &mut Graph,
    out: &mut Out,
) -> Result<(Run, Lock)> {
    let text = task_text(file)?;
    let mut of_goal = graph.clone();
    set_goal_start(&mut of_goal, &text, &cli.sheet)?;
    let started = start_run(cli, runs, Source::GoalFile(file, &text), &of_goal, out)?;
    *graph = of_goal;
    Ok(started)
}

/// Does `goal --next`.
fn next_goal_by_hand(
    cli: &Cli,
    runs: &Path,
    graph: &mut Graph,
    out: &mut Out,
) -> Result<(Run, Lock)> {
    const EMPTY: &str = "the list of goals is empty";
    // Before the lock: with an empty list, the command makes no file.
    first_goal()?.context(EMPTY)?;
    let lock = start_lock()?;
    let file = first_goal()?.context(EMPTY)?;
    let started = start_goal_file(cli, runs, &file, graph, out)?;
    lock.unlock()?;
    Ok(started)
}

/// Keeps the error of an automatic start for `queue`.
fn keep_error(file: &Path, error: &anyhow::Error) {
    let name = file.file_name().unwrap_or_default();
    let line = hide(&format!("{}: {error:#}", name.to_string_lossy()));
    log::warn(&line);
    let path = Path::new(HOME).join(START_ERROR);
    let mut options = fs::OpenOptions::new();
    let written = options.append(true).create(true).open(&path);
    if let Err(e) = written.and_then(|mut f| f.write_all(format!("{line}\n").as_bytes())) {
        log::warn(&format!("cannot write {}: {e}", path.display()));
    }
}

/// Tells if a fault holds each automatic start.
fn fault_holds(runs: &Path) -> Result<bool> {
    // A command writes the status of a stop before its event.
    let stopping = sorted(runs)?.iter().any(|dir| {
        Lock::is_held(dir)
            && Run::open(dir.clone()).is_ok_and(|r| r.state.status == Status::Stopped)
    });
    Ok(stopping || !faults(runs)?.is_empty())
}

/// Starts the next goal or queue task, if the sheet and the runs permit it.
/// Then it starts one more `auto-start` for a position that stays free.
fn auto_start(
    cli: &Cli,
    runs: &Path,
    graph: &mut Graph,
    options: &[String],
    out: &mut Out,
) -> Result<Option<(Run, Lock)>> {
    let Some(max) = graph.auto_start.as_ref().map(|line| line.max_runs) else {
        return Ok(None);
    };
    let max = usize::try_from(max)?;
    let lock = start_lock()?;
    if fs::symlink_metadata(runs.with_file_name(START_OFF)).is_ok() {
        return Ok(None);
    }
    // This command has the start lock, so a repair must not take it again.
    repair_all(runs, false, out)?;
    if fault_holds(runs)? {
        return Ok(None);
    }
    let work = at_work(runs)?;
    // A fault can come before the count, which then does not have that run.
    if work.len() >= max || fault_holds(runs)? {
        return Ok(None);
    }
    // One time, so each error of this try stays in the file.
    remove(&Path::new(HOME).join(START_ERROR))?;
    let goal = free_goal(runs, &work).unwrap_or_else(|e| {
        keep_error(Path::new("goals"), &e);
        None
    });
    let mut started = None;
    if let Some(file) = &goal {
        match start_goal_file(cli, runs, file, graph, out) {
            Ok(run) => started = Some(run),
            Err(e) => keep_error(file, &e),
        }
    }
    if started.is_none() {
        match free_task(runs) {
            Ok(Some(file)) => {
                let source = Source::Queued(file.clone());
                match start_run(cli, runs, source, graph, out) {
                    Ok(run) => started = Some(run),
                    Err(e) => keep_error(&file, &e),
                }
            }
            Ok(None) => {}
            Err(e) => keep_error(Path::new("queue"), &e),
        }
    }
    lock.unlock()?;
    if started.is_some() && work.len() + 1 < max {
        start_later(options);
    }
    Ok(started)
}

/// Gives the first task of the queue that is not held, and its file. It changes
/// nothing. It gives an error for an empty queue, or if each task is held. A
/// different active run does not stop it.
fn next_task(runs: &Path, out: &mut Out) -> Result<(String, Option<PathBuf>)> {
    let files = queued()?;
    ensure!(!files.is_empty(), "the queue is empty");
    for file in files {
        let text = task_text(&file)?;
        if let Some(cause) = held_by_goal(runs, &file)? {
            let name = hide(&file.file_name().unwrap_or_default().to_string_lossy());
            out.line(&format!("Held: {name}: {cause}"))?;
            continue;
        }
        match check_needs(runs, &text) {
            Ok(done) => {
                done.iter().try_for_each(|d| out.line(d))?;
                return Ok((text, Some(file)));
            }
            Err(e) => {
                let name = hide(&file.file_name().unwrap_or_default().to_string_lossy());
                out.line(&format!("Held: {name}: {}", hide(&format!("{e:#}"))))?;
            }
        }
    }
    bail!("each task of the queue is held. `codeumbrella queue` shows each cause.")
}

/// Writes the default files into the folder of the factory. It keeps a copy
/// of each default that it writes in `.codeumbrella/defaults`. With `update`,
/// it merges a changed file with the new default. The copy is the default of
/// before for that merge. The sheet merges key by key, and its files are
/// written last. A bad sheet or a run at work stops the update before each
/// write.
fn init(update: bool, out: &mut Out) -> Result<()> {
    let copies = Path::new(HOME).join("defaults");
    if update {
        match fs::metadata(&copies) {
            Ok(m) => ensure!(m.is_dir(), "{} is not a folder", copies.display()),
            Err(e) if e.kind() == ErrorKind::NotFound => out.line(&format!(
                "There is no folder {}. So this update keeps each changed file as .before.",
                copies.display()
            ))?,
            Err(e) => bail!("cannot read {}: {e}", copies.display()),
        }
    }
    let sheet = update.then(|| plan_update(out)).transpose()?;
    // The update writes the sheet later, and keeps the `.gitignore`.
    let wanted = |(n, _): &&(&str, &str)| !(update && (*n == SHEET || n.starts_with("..")));
    for (name, text) in DEFAULTS.iter().filter(wanted) {
        let path = Path::new(HOME).join(name);
        let old = bytes(&path)?;
        if !update && old.is_some() {
            continue;
        }
        let copy = copies.join(name);
        let word = match &old {
            None => {
                write(&path, text.as_bytes())?;
                Some("Updated")
            }
            Some(old) if old == text.as_bytes() => None,
            Some(old) => merge(&path, old, &copy, text)?,
        };
        if update && let Some(word) = word {
            out.line(&format!("{word} {}", path.display()))?;
        }
        // The `.gitignore` of the project folder gets no copy.
        if !name.starts_with("..") {
            write(&copy, text.as_bytes())?;
        }
    }
    // The script of the person stays, also with `--update`.
    let script = Path::new(HOME).join("set-version");
    if !script.exists() {
        fs::write(&script, include_str!("../default.set-version"))?;
    }
    fs::create_dir_all(Path::new(HOME).join("queue"))?;
    if let Some(sheet) = sheet {
        sheet.write(out)?;
    }
    out.line(&format!(
        "The factory files are in {HOME}/. Change them for this project."
    ))
}

/// The sheet of an update, worked out before its first write.
struct SheetUpdate {
    /// The text of the sheet before, if there is one.
    old: Option<Vec<u8>>,
    text: String,
    word: Option<&'static str>,
    keep_before: bool,
    /// The lines of the report.
    report: Vec<String>,
    /// The lines about the runs.
    runs: Vec<String>,
}

/// The lines of the person have a space for each control character.
fn plain_lines(text: &str) -> String {
    text.replace(|c: char| c.is_control() && c != '\n', " ")
}

/// Works out the new sheet and runs its check and the look at the runs.
/// Prints why it changes no file, and gives an error then.
fn plan_update(out: &mut Out) -> Result<SheetUpdate> {
    let mut sheet = match new_sheet()? {
        Ok(sheet) => sheet,
        Err(cause) => {
            let after = "No factory file changed. Give these lines to your chat. After the repair, run `codeumbrella init --update` again.";
            return not_changed(out, &[cause], &[after]);
        }
    };
    let graph = Graph::parse(&sheet.text)?;
    let (causes, runs) = look_at_runs(&graph)?;
    if !causes.is_empty() {
        let starts = format!(
            "To stop the automatic starts, make the file `{HOME}/{START_OFF}`. Remove it after the update."
        );
        let after = [
            "No factory file changed. When no such run is there, run `codeumbrella init --update` again.",
            "`codeumbrella status <run-id>` repairs a run with a dead command.",
            &starts,
        ];
        return not_changed(out, &causes, &after);
    }
    sheet.runs = runs;
    Ok(sheet)
}

/// Prints why the update changes no file, and gives the error.
fn not_changed(out: &mut Out, causes: &[String], after: &[&str]) -> Result<SheetUpdate> {
    out.line(&format!("Not changed: {HOME}/{SHEET}"))?;
    for cause in causes {
        out.line(&plain_lines(&format!("Cause: {cause}")))?;
    }
    for line in after {
        out.line(line)?;
    }
    bail!("the update changed no file")
}

/// The new sheet, with its check. A project with no copy of the sheet gets the
/// new default. The inner error tells the person why the update cannot use a
/// sheet.
fn new_sheet() -> Result<std::result::Result<SheetUpdate, String>> {
    let path = Path::new(HOME).join(SHEET);
    let copy = Path::new(HOME).join(SHEET_COPY);
    let text_of = |path: &Path| -> std::result::Result<Option<String>, String> {
        let found = bytes(path).map_err(|e| format!("{e:#}"))?;
        found
            .map(String::from_utf8)
            .transpose()
            .map_err(|e| format!("the file {} is not UTF-8: {e}", path.display()))
    };
    let base = match text_of(&copy) {
        Ok(base) => base,
        Err(bad) => return Ok(Err(bad)),
    };
    if let Some(Err(e)) = base
        .as_deref()
        .map(yaml_serde::from_str::<yaml_serde::Value>)
    {
        return Ok(Err(format!("the file {} is not YAML: {e}", copy.display())));
    }
    let mut sheet = SheetUpdate {
        old: None,
        text: NEW_SHEET.to_owned(),
        word: Some("Updated"),
        keep_before: false,
        report: Vec::new(),
        runs: Vec::new(),
    };
    if let Some(base) = base {
        let mine = match text_of(&path) {
            Ok(mine) => mine,
            Err(bad) => return Ok(Err(bad)),
        };
        if let Some(mine) = mine {
            let merged = merge_sheet(&merge_temp(), &base, &mine, NEW_SHEET)
                .with_context(|| format!("cannot merge {}", path.display()))?;
            if let Some(cause) = merged.cause {
                return Ok(Err(cause));
            }
            // A new default also gives a merge that keeps each line of the person.
            sheet.word = if base == NEW_SHEET && merged.text == mine {
                None
            } else if base == mine {
                Some("Updated")
            } else {
                Some("Merged")
            };
            sheet.text = merged.text;
            sheet.keep_before = merged.keep_before;
            sheet.report = merged.report;
            sheet.old = Some(mine.into_bytes());
        }
    } else if let Some(old) = bytes(&path)? {
        let same = old == NEW_SHEET.as_bytes();
        sheet.word = (!same).then_some(KEPT);
        sheet.keep_before = !same;
        sheet.old = Some(old);
    }
    // The pages that this update writes for the first time.
    let added: Vec<&str> = DEFAULTS
        .iter()
        .filter_map(|(n, _)| n.strip_prefix("roles/")?.strip_suffix(".md"))
        .collect();
    let checked = Graph::parse(&sheet.text)
        .and_then(|g| g.check_update(&Path::new(HOME).join("roles"), &added));
    Ok(checked.map(|()| sheet).map_err(|e| format!("{e:#}")))
}

/// The causes that stop the update for a run, and the lines about the runs
/// that the update tells after it.
fn look_at_runs(graph: &Graph) -> Result<(Vec<String>, Vec<String>)> {
    let runs = Path::new(HOME).join("runs");
    let (mut at_work, mut causes, mut lines) = (Vec::new(), Vec::new(), Vec::new());
    for dir in sorted(&runs)?.into_iter().filter(|d| d.is_dir()) {
        let id = run_id(&dir);
        // A different read error goes on, and `Run::open` then gives the cause.
        let notebook = fs::symlink_metadata(dir.join("state.json"));
        if matches!(&notebook, Err(e) if e.kind() == ErrorKind::NotFound) {
            if fresh(&dir) {
                at_work.push(id);
            }
            continue;
        }
        let Ok(run) = Run::open(dir) else {
            causes.push(format!(
                "the notebook of {id} is not readable. Move its folder out of {HOME}/runs/."
            ));
            continue;
        };
        let at = run.state.at.as_deref();
        let gone = at.filter(|step| !graph.steps.contains_key(*step));
        match (run.state.status, gone) {
            (Status::Running, _) => at_work.push(id),
            (Status::Waiting, Some(step)) => causes.push(format!(
                "{id} waits at the step {step}, and the new sheet does not have this step. Answer this run or stop it."
            )),
            (Status::Waiting, None) => lines.extend([
                format!("{id} goes on with the new sheet."),
                "A new check before its step does not run for it.".to_owned(),
            ]),
            (Status::Stopped, Some(step)) => lines.push(format!(
                "{id} stopped at the step {step}, and the new sheet does not have this step. So `codeumbrella resume {id}` gives an error."
            )),
            _ => {}
        }
    }
    if !at_work.is_empty() {
        let names = at_work.join(", ");
        causes.insert(0, format!("these runs are at work: {names}"));
    }
    Ok((causes, lines))
}

impl SheetUpdate {
    /// Writes `graph.yaml.before` and the sheet, prints the lines of the sheet,
    /// and then writes the copy.
    fn write(self, out: &mut Out) -> Result<()> {
        let path = Path::new(HOME).join(SHEET);
        if let Some(old) = self.old.as_ref().filter(|_| self.keep_before) {
            replace_file(&path.with_extension("yaml.before"), old, None)?;
        }
        if self.old.as_deref() != Some(self.text.as_bytes()) {
            let at = || format!("cannot write {}", path.display());
            // A sheet can be a link. The link stays, and its file gets the text.
            let (target, mode) = if self.old.is_some() {
                let target = fs::canonicalize(&path).with_context(at)?;
                let mode = fs::metadata(&target).with_context(at)?.permissions();
                (target, Some(mode))
            } else {
                (path.clone(), None)
            };
            replace_file(&target, self.text.as_bytes(), mode).with_context(at)?;
        }
        // The new sheet is in use. So its lines come before the write of the
        // copy, which can fail.
        if let Some(word) = self.word {
            out.line(&format!("{word} {}", path.display()))?;
        }
        out.line(SHEET_CHANGES)?;
        if self.word == Some(KEPT) {
            out.line("The values of your project are in the `.before` file of the sheet.")?;
        }
        for line in self.report.iter().chain(&self.runs) {
            out.line(&plain_lines(line))?;
        }
        replace_file(
            &Path::new(HOME).join(SHEET_COPY),
            NEW_SHEET.as_bytes(),
            None,
        )
    }
}

/// Puts `data` into a new file in the folder of `path`, and renames it to
/// `path`. So a reader sees no part of the data. A failure leaves no new file.
fn replace_file(path: &Path, data: &[u8], mode: Option<fs::Permissions>) -> Result<()> {
    let folder = path.parent().context("the path has no folder")?;
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot make the folder {}", folder.display()))?;
    let name = path.file_name().context("the path has no name")?;
    let temp = folder.join(format!(
        ".{}.new-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    // A kill can leave the file of an earlier command with the same number.
    remove(&temp)?;
    let at = || format!("cannot write {}", path.display());
    let mut file = fs::File::create_new(&temp).with_context(at)?;
    let done = file
        .write_all(data)
        .and_then(|()| mode.map_or(Ok(()), |m| file.set_permissions(m)))
        .and_then(|()| fs::rename(&temp, path));
    if done.is_err() {
        remove(&temp)?;
    }
    done.with_context(at)
}

/// The path of the temp file or temp folder of a merge. It is in the folder of
/// the factory, because no worker can write there.
fn merge_temp() -> PathBuf {
    Path::new(HOME).join(format!("codeumbrella-default-{}", std::process::id()))
}

/// Puts the new default into a changed file. It keeps the changes of the
/// project with a merge of three texts, or keeps the file as `<name>.before`.
/// It gives the word for the line of the file, or None for no change.
fn merge(path: &Path, old: &[u8], copy: &Path, new: &str) -> Result<Option<&'static str>> {
    // A file that is not UTF-8 goes to `.before` whole, also if git can merge it.
    let base = bytes(copy)?.filter(|_| std::str::from_utf8(old).is_ok());
    let Some(base) = base else {
        return keep(path, old, new);
    };
    if base == old {
        write(path, new.as_bytes())?;
        return Ok(Some("Updated"));
    }
    if base == new.as_bytes() {
        return Ok(None);
    }
    match merge_file(path, copy, new)? {
        Some(merged) if merged == old => Ok(None),
        Some(merged) => {
            write(path, &merged)?;
            Ok(Some("Merged"))
        }
        None => keep(path, old, new),
    }
}

/// Keeps the file of the project as `<name>.before` and writes the new default.
fn keep(path: &Path, old: &[u8], new: &str) -> Result<Option<&'static str>> {
    write(Path::new(&format!("{}.before", path.display())), old)?;
    write(path, new.as_bytes())?;
    Ok(Some(KEPT))
}

/// The text of `git merge-file` for the file, the copy and the new default.
/// None if the two changed the same lines, or if the merge failed.
fn merge_file(path: &Path, copy: &Path, new: &str) -> Result<Option<Vec<u8>>> {
    let theirs = merge_temp();
    // `create_new` refuses a name that is there, also a link, so the write follows no link.
    // The file closes at the end of this statement, before the remove below.
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&theirs)
        .with_context(|| format!("cannot make {}", theirs.display()))?
        .write_all(new.as_bytes());
    if let Err(e) = written {
        remove(&theirs)?;
        bail!("cannot write {}: {e}", theirs.display());
    }
    let output = Command::new("git")
        .args(["merge-file", "-p"])
        .args([path, copy, &theirs])
        .output();
    remove(&theirs)?;
    let output = output.with_context(|| format!("cannot start git to merge {}", path.display()))?;
    Ok((output.status.code() == Some(0)).then_some(output.stdout))
}

/// The bytes of a file, or None if the file is not there.
fn bytes(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(found) => Ok(Some(found)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => bail!("cannot read {}: {e}", path.display()),
    }
}

/// Writes a file, and makes its folder first.
fn write(path: &Path, data: &[u8]) -> Result<()> {
    let folder = path.parent().context("the path has no folder")?;
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot make the folder {}", folder.display()))?;
    fs::write(path, data).with_context(|| format!("cannot write {}", path.display()))
}

/// The name of the page of a goal in its run folder.
const PAGE: &str = "plan.md";

/// The last line of the page.
const PAGE_END: &str = "Indented text is from a task or a worker. Nobody checked it.";

/// The words of the column `State`. Only the supervisor writes them.
const YOUR_YES: &str = "waits for your yes";
const WAITS_WORD: &str = "waits";
const AT_WORK: &str = "at work";
const FOR_YOU: &str = "waits for you";
const STOPPED: &str = "stopped";
const CHANGED_WORD: &str = "changed after your yes";
const COMPLETE: &str = "complete";
const NOT_FOUND: &str = "not found";

/// One task of the page.
struct Row {
    /// The file name in the paper `tasks`.
    file: String,
    number: u64,
    name: String,
    /// The text of that file. It is the approved text of the task.
    text: String,
    word: &'static str,
    /// The run of the task, if the queue does not have it.
    run: Option<PathBuf>,
}

/// The text of the file `path` under `base`. A link in `path` or a thing that
/// is not a file, or that is not there, gives `None`. A read of a FIFO would not
/// end. A file that the command cannot read is an error.
fn plain(base: &Path, path: &str) -> Result<Option<String>> {
    let mut full = base.to_path_buf();
    for part in Path::new(path).components() {
        full.push(part);
        if full.is_symlink() {
            return Ok(None);
        }
    }
    let read = fs::symlink_metadata(&full)
        .and_then(|m| m.is_file().then(|| fs::read_to_string(&full)).transpose());
    match read {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        read => read.with_context(|| format!("cannot read {}", full.display())),
    }
}

/// Gives an error for a run folder that is a link. It also gives one for a
/// `state.json`, events, `lock` or `merged` file of a run that is not plain.
fn check_links(runs: &Path) -> Result<()> {
    for dir in sorted(runs)? {
        let kind =
            fs::symlink_metadata(&dir).with_context(|| format!("cannot read {}", dir.display()))?;
        ensure!(!kind.is_symlink(), "{} is a link", dir.display());
        // A plain file in `runs` is not a run folder.
        if !kind.is_dir() {
            continue;
        }
        for name in ["state.json", log::EVENTS, "lock", "merged"] {
            let path = dir.join(name);
            match fs::symlink_metadata(&path) {
                Ok(m) => ensure!(m.is_file(), "{} is not a plain file", path.display()),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => bail!("cannot read {}: {e}", path.display()),
            }
        }
    }
    Ok(())
}

/// The tasks of the paper `tasks` of the goal `goal`, in the sequence of their
/// numbers. Each other file does not count.
fn goal_rows(goal: &Path) -> Result<Vec<Row>> {
    let start = format!("{}-", run_id(goal));
    if goal.join("papers").is_symlink() || goal.join("papers/tasks").is_symlink() {
        return Ok(Vec::new());
    }
    let mut rows = Vec::new();
    for path in sorted(&goal.join("papers/tasks"))? {
        let file = run_id(&path);
        let parts = file
            .strip_prefix(&start)
            .and_then(|f| f.strip_suffix(".txt"));
        let Some((number, name)) = parts.and_then(|p| p.split_once('-')) else {
            continue;
        };
        let good = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        let digits = number.chars().all(|c| c.is_ascii_digit());
        let (true, Ok(number)) = (digits && name.chars().all(good), number.parse()) else {
            continue;
        };
        if let Some(text) = plain(goal, &format!("papers/tasks/{file}"))? {
            let name = name.to_owned();
            rows.push(Row {
                file,
                number,
                name,
                text,
                word: YOUR_YES,
                run: None,
            });
        }
    }
    rows.sort_by_key(|r| r.number);
    Ok(rows)
}

/// The goal run of the run in `dir`: the run itself if it has tasks. If not,
/// it is the goal of its task.
fn goal_of(dir: &Path) -> Result<Option<PathBuf>> {
    if !goal_rows(dir)?.is_empty() {
        return Ok(Some(dir.to_path_buf()));
    }
    let runs = dir.parent().context("the run has no runs folder")?;
    if let Some(goal) = Run::open(dir.to_path_buf())?.state.goal {
        return Ok(Some(run_folder(runs, &goal)?));
    }
    // With no conductor, the queue name of the task tells the goal.
    let lines = events(dir)?;
    let started = lines.iter().find(|l| l["event"] == "started");
    let Some(name) = started.and_then(|l| l["queue_file"].as_str()) else {
        return Ok(None);
    };
    let has = |goal: &PathBuf| goal.join("papers/tasks").join(name).is_file();
    Ok(sorted(runs)?.into_iter().find(has))
}

/// Writes the page of the goal of the run in `dir`, and gives its path. A bad
/// write removes the page from before, prints one line and gives `None`. It
/// does not stop the command.
fn write_page(dir: &Path, graph: Option<&Graph>) -> Option<PathBuf> {
    // A run with no goal has no page.
    let goal = match goal_of(dir) {
        Ok(goal) => goal?,
        Err(e) => return bad_page(dir, &e),
    };
    if goal_rows(&goal).is_ok_and(|r| r.is_empty()) {
        return None;
    }
    let path = goal.join(PAGE);
    match locked_page(&goal, graph) {
        Ok(()) => Some(path),
        Err(e) => bad_page(&goal, &e),
    }
}

/// Removes the page from before in the run folder `dir`, and prints one line
/// about the error `e`. Always gives `None`.
fn bad_page(dir: &Path, e: &anyhow::Error) -> Option<PathBuf> {
    let path = dir.join(PAGE);
    let mut line = format!("cannot write the page {}: {e:#}", path.display());
    if let Err(e) = remove(&path) {
        let _ = write!(line, ". The old page stays: {e:#}");
    }
    log::warn(&hide(&line));
    None
}

/// Holds the lock of the page from the first read to the rename.
fn locked_page(goal: &Path, graph: Option<&Graph>) -> Result<()> {
    let path = goal.join("plan.lock");
    ensure!(!path.is_symlink(), "{} is a link", path.display());
    let lock = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    lock.lock().context("cannot lock the page")?;
    let written = page_text(goal, graph)
        .and_then(|text| replace_file(&goal.join(PAGE), text.as_bytes(), None));
    let unlocked = lock.unlock().context("cannot unlock the page");
    written.and(unlocked)
}

/// A text of a task, a worker, a note or a test as one indented block, after
/// an empty line. It has no hidden character and 300 characters at the maximum.
fn block(text: &str) -> String {
    let hidden = |c: &char| {
        matches!(c, '\u{ad}' | '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}')
    };
    let shown: String = hide(text).chars().filter(|c| !hidden(c)).collect();
    let shown: String = shown.trim().chars().take(NOTE_CHARS).collect();
    let shown = if shown.is_empty() { "-" } else { &shown };
    format!("\n    {shown}\n")
}

/// A cause as a block, with plain words for the branch of the goal.
fn cause_block(cause: &str) -> String {
    block(&cause.replace("trial branch", "branch of the goal"))
}

/// The two commands that answer the question of the step `step` of `id`.
fn answers(id: &str, step: &str) -> String {
    format!("`codeumbrella answer {id} {step} yes` or `codeumbrella answer {id} {step} no \"why\"`")
}

/// The step that ends a stop, for the person.
fn try_again(id: &str) -> String {
    format!("To try it again, say yes in the chat, or run `codeumbrella resume {id}`.")
}

/// The numbers of the tasks in the lines `Needs:` of `row`. `None` is a name
/// that is not a task of the goal.
fn needs<'a>(row: &'a Row, rows: &'a [Row]) -> impl Iterator<Item = Option<&'a Row>> {
    let names = row.text.lines().filter_map(|l| l.strip_prefix("Needs:"));
    names.map(|n| rows.iter().find(|r| r.file == n.trim()))
}

/// Tells if the command of the goal works.
fn works(goal: &Run) -> bool {
    goal.state.status == Status::Running && Lock::is_held(&goal.dir)
}

/// Tells if a paper of the run with the stop note `note` changed. Only the first
/// line counts, because the next lines of a goal note have the causes of tasks.
fn paper_changed(note: &str) -> bool {
    note.lines().next().is_some_and(|l| l.contains(CHANGED))
}

/// The word of the column `State` for a task, and its run.
fn state_of(goal: &Run, runs: &Path, row: &Row) -> Result<(&'static str, Option<PathBuf>)> {
    let mut task = task_of(runs, &row.file)?;
    // The file can move from the queue into a run during the first look.
    if matches!(task, Task::Gone) {
        task = task_of(runs, &row.file)?;
    }
    let mut changed = false;
    if matches!(task, Task::Queued) {
        // The approved text is the file in the paper `tasks` of the goal run.
        match task_text(&queue_file(&row.file)) {
            Ok(text) => changed = text != row.text,
            Err(e) => {
                task = task_of(runs, &row.file)?;
                ensure!(!matches!(task, Task::Queued), e);
            }
        }
    }
    let started = works(goal) && goal.state.goal_started.contains(&row.file);
    let failed = goal.state.goal_failed.contains_key(&row.file);
    let after_queue = goal.state.status == Status::Done || goal.state.conducting;
    Ok(match task {
        Task::Complete(dir, commit) if merged_in_goal(goal, &commit) => (COMPLETE, Some(dir)),
        Task::Complete(dir, _) => (STOPPED, Some(dir)),
        Task::AtWork(dir) => (AT_WORK, Some(dir)),
        Task::Idle(dir) if started => (AT_WORK, Some(dir)),
        _ if started => (AT_WORK, None),
        Task::Idle(dir) => {
            let waiting = Run::open(dir.clone())?.state.status == Status::Waiting;
            (if waiting { FOR_YOU } else { STOPPED }, Some(dir))
        }
        Task::Queued if changed => (CHANGED_WORD, None),
        _ if failed => (STOPPED, None),
        Task::Gone if after_queue => (NOT_FOUND, None),
        _ => (WAITS_WORD, None),
    })
}

/// What the page says about a task that has a cause: the cause, the step of
/// the person for the line `**You:**`, and the text of the line `Next:`.
fn cause_of(
    goal: &Run,
    runs: &Path,
    row: &Row,
    rows: &[Row],
    conducted: bool,
) -> Result<(String, Option<String>, String)> {
    let n = row.number;
    let open: Vec<String> = needs(row, rows)
        .filter(|r| r.is_none_or(|r| r.word != COMPLETE))
        .map(|r| {
            r.map_or("a different task".to_owned(), |r| {
                format!("task {}", r.number)
            })
        })
        .collect();
    let failed = goal.state.goal_failed.get(&row.file);
    let goal_id = run_id(&goal.dir);
    let run = row.run.as_deref();
    let id = run.map_or_else(String::new, run_id);
    let state = run.map(|d| Run::open(d.to_path_buf())).transpose()?;
    let state = state.map(|r| r.state);
    let status = state.as_ref().map(|s| s.status);
    let record = run.map(|d| plain(d, "merged")).transpose()?.flatten();
    let merged = record.is_some_and(|r| merge_commit(&r).is_some());
    let cause = match (row.word, run) {
        (CHANGED_WORD, _) => "the task changed after the yes".to_owned(),
        (NOT_FOUND, _) => "the queue and the runs do not have it".to_owned(),
        (STOPPED, Some(_)) if status == Some(Status::Done) && merged => {
            "The branch of the goal does not have the merge of this task.".to_owned()
        }
        (_, Some(_)) if failed.is_none() => task_cause(runs, goal, &row.file)?,
        _ => match failed {
            Some(cause) => cause.clone(),
            None if !open.is_empty() => "it waits for a different task".to_owned(),
            None => "it did not start".to_owned(),
        },
    };
    let lost = match row.word {
        STOPPED => lost_task(&task_of(runs, &row.file)?),
        _ => None,
    };
    // Why `resume` of the goal gives an error at this time.
    let lost_goal = known_cleaned(goal).is_some();
    let blocked = if lost_goal {
        Some("the goal cannot continue.")
    } else if works(goal) {
        Some("this task can start again after the goal stops. The goal works on its other tasks.")
    } else if goal.state.status == Status::Stopped && paper_changed(&goal.state.note) {
        Some("a person must put the paper of the goal back first.")
    } else {
        None
    };
    let cause = if blocked.is_some() || lost.is_some() {
        cause.replace(&start_again(goal), "")
    } else {
        cause
    };
    if let Some(steps) = lost {
        let step = steps.join(" ");
        return Ok((cause, Some(format!("task {n} stopped. {step}")), step));
    }
    let (you, next) = match (row.word, blocked) {
        (STOPPED, Some(why)) if failed.is_some() => (None, why.to_owned()),
        (CHANGED_WORD, _) => {
            let mut back = "Put the approved text back into its queue file.".to_owned();
            if !conducted {
                back.push_str(" `codeumbrella run --next` also starts the changed text.");
            }
            let you = format!("task {n} changed after your yes. {back}");
            (Some(you), back)
        }
        (FOR_YOU, _) => {
            let at = state.and_then(|s| s.at).unwrap_or_default();
            let step = format!("Run {}.", answers(&id, &at));
            (Some(format!("task {n} waits for you. {step}")), step)
        }
        (STOPPED, _) => {
            let paper = state.is_some_and(|s| s.note.contains(CHANGED));
            let step = if failed.is_some() {
                try_again(&goal_id)
            } else if paper {
                "A person must put the paper back first.".to_owned()
            } else if status == Some(Status::Done) {
                format!("Look at it with `codeumbrella status {id}`.")
            } else {
                try_again(&id)
            };
            (Some(format!("task {n} stopped. {step}")), step)
        }
        (NOT_FOUND, _) => (
            None,
            "look at the queue with `codeumbrella queue`.".to_owned(),
        ),
        _ if !open.is_empty() => (None, format!("this task waits for {}.", open.join(" and "))),
        _ if conducted && lost_goal => (
            None,
            "the goal cannot continue. To do this task alone, give its file a new name.".to_owned(),
        ),
        _ if conducted => (None, "the goal starts this task.".to_owned()),
        _ => (None, "this task can start.".to_owned()),
    };
    Ok((cause, you, next))
}

/// The time and the cost of all `runs` of one task.
fn costs(runs: &[PathBuf]) -> Result<String> {
    if runs.is_empty() {
        return Ok(String::new());
    }
    let (mut seconds, mut dollars, mut workers, mut unknown) = (0.0, 0.0, 0_u64, 0_u64);
    for dir in runs {
        let total = Run::open(dir.clone())?.state.total;
        seconds += total.seconds;
        dollars += total.dollars;
        workers = workers.saturating_add(total.workers);
        unknown = unknown.saturating_add(total.no_cost);
    }
    let cost = if unknown == 0 {
        format!("${dollars:.2}")
    } else if unknown == workers {
        "cost not known".to_owned()
    } else {
        let workers = count(unknown, "worker");
        format!("${dollars:.2} and {workers} with no known cost")
    };
    Ok(format!("{:.0} min, {cost}. ", seconds / 60.0))
}

/// The rows of the table, the part of each task, and the steps of the person
/// for the tasks. `history` has all runs of each task.
fn task_parts(
    goal: &Run,
    runs: &Path,
    rows: &[Row],
    history: &BTreeMap<String, Vec<PathBuf>>,
    yes: bool,
    conducted: bool,
) -> Result<(String, String, Vec<String>)> {
    let state = &goal.state;
    let (mut table, mut parts, mut yours) = (String::new(), String::new(), Vec::new());
    for row in rows {
        let waits: Vec<String> = needs(row, rows)
            .map(|r| r.map_or("other".to_owned(), |r| r.number.to_string()))
            .collect();
        let waits = if waits.is_empty() {
            "-".to_owned()
        } else {
            waits.join(", ")
        };
        let (n, name, word) = (row.number, &row.name, row.word);
        let _ = writeln!(table, "| {n} | {name} | {waits} | {word} |");
        let _ = write!(parts, "\n## {n} {name}: {word}\n\n");
        if word == COMPLETE && conducted && state.status != Status::Done {
            parts.push_str("Not yet merged into your project. ");
        }
        let all = history.get(&row.file).map_or(&[][..], Vec::as_slice);
        let _ = writeln!(parts, "{}[task](papers/tasks/{})", costs(all)?, row.file);
        let purpose = row.text.lines().find_map(|l| l.strip_prefix("Purpose:"));
        parts.push_str(&block(purpose.unwrap_or_default()));
        if word == COMPLETE {
            let title = row.run.as_deref();
            let title = title.map(|d| plain(d, "papers/pr/title.txt"));
            match title.transpose()?.flatten() {
                Some(title) => {
                    let _ = write!(parts, "\nDone:\n{}", block(&title));
                }
                None => parts.push_str("\nDone: the run has no title.\n"),
            }
        } else if yes && word != AT_WORK {
            let (cause, you, next) = cause_of(goal, runs, row, rows, conducted)?;
            let _ = write!(parts, "\nCause:\n{}\nNext: {next}\n", cause_block(&cause));
            yours.extend(you);
        }
    }
    Ok((table, parts, yours))
}

/// Puts the step of the person for the status of the goal into `yours`.
fn goal_step(goal: &Run, yours: &mut Vec<String>) {
    let id = run_id(&goal.dir);
    let at = goal.state.at.as_deref().unwrap_or_default();
    match (goal.state.status, known_cleaned(goal)) {
        (Status::Waiting, _) => {
            *yours = vec![format!("the goal waits. Run {}.", answers(&id, at))];
        }
        (_, Some(left)) => {
            let mut line = format!(
                "the goal stopped. It cannot continue, {}",
                cleanup_cause(left)
            );
            if left == Cleaned::Part {
                let _ = write!(
                    line,
                    " To remove the folders that stay, run `codeumbrella clean {id}`."
                );
            }
            yours.push(line);
        }
        (Status::Stopped, None) if paper_changed(&goal.state.note) => {
            yours.push("the goal stopped. A person must put the paper back first.".to_owned());
        }
        (Status::Stopped, None) => yours.push(format!(
            "the goal stopped. To go on, say yes in the chat, or run `codeumbrella resume {id}`."
        )),
        (Status::Running | Status::Done, None) => {}
    }
}

/// The full text of the page of the goal in `dir`. It also writes the goal
/// text into `task.txt`, for the link of the page.
fn page_text(dir: &Path, graph: Option<&Graph>) -> Result<String> {
    let runs = dir.parent().context("the run has no runs folder")?;
    check_links(runs)?;
    let goal = Run::open(dir.to_path_buf())?;
    let state = &goal.state;
    let id = run_id(dir);
    // The page writes this file, so a bad one gets the text again.
    if plain(dir, "task.txt").ok().flatten().as_deref() != Some(state.task.as_str()) {
        replace_file(&dir.join("task.txt"), state.task.as_bytes(), None)?;
    }
    let at = state.at.as_deref().unwrap_or_default();
    let answer = state.answer.as_ref().filter(|_| at == LIST);
    let yes = answer
        .or_else(|| state.results.get(LIST))
        .is_some_and(|a| a.ok);
    let conducted = state.conducting || !state.goal_tasks.is_empty();
    let mut rows = goal_rows(dir)?;
    if yes {
        for row in &mut rows {
            (row.word, row.run) = state_of(&goal, runs, row)?;
        }
    }
    let mut history: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for run in sorted(runs)?
        .into_iter()
        .filter(|d| d.join("state.json").exists())
    {
        for line in events(&run)?.iter().filter(|l| l["event"] == "started") {
            if let Some(name) = line["queue_file"].as_str() {
                history
                    .entry(name.to_owned())
                    .or_default()
                    .push(run.clone());
            }
        }
    }
    let total = count(u64::try_from(rows.len())?, "task");
    let number = |word| rows.iter().filter(|r| r.word == word).count();
    let stopped = match number(STOPPED) {
        0 => String::new(),
        n => format!(" {n} stopped."),
    };
    let done = number(COMPLETE);
    let first = state.task.lines().find(|l| !l.trim().is_empty());
    let (table, parts, mut yours) = task_parts(&goal, runs, &rows, &history, yes, conducted)?;
    // With no conductor, the person starts each task.
    if yes && !conducted && number(AT_WORK) == 0 {
        let ready: Vec<&Row> = rows
            .iter()
            .filter(|r| r.word == WAITS_WORD)
            .filter(|r| needs(r, &rows).all(|n| n.is_some_and(|n| n.word == COMPLETE)))
            .collect();
        if !ready.is_empty() {
            let pull = ready.iter().any(|r| needs(r, &rows).next().is_some());
            let pull = if pull { "`git pull`, then " } else { "" };
            yours.push(format!(
                "a task can start. Run {pull}`codeumbrella run --next`."
            ));
        }
    }
    goal_step(&goal, &mut yours);
    if yours.is_empty() {
        yours.push("nothing at this time.".to_owned());
    }

    let mut page = format!("# Goal {id}\n{}", block(first.unwrap_or_default()));
    let _ = write!(page, "\n[full goal](task.txt)\n\n");
    let _ = writeln!(page, "**{done} of {total} complete.{stopped}**");
    for line in yours {
        let _ = write!(page, "\n**You:** {line}\n");
    }
    let now = OffsetDateTime::now_utc();
    let (day, month) = (now.day(), now.month());
    let (hour, minute) = (now.hour(), now.minute());
    let _ = write!(
        page,
        "\nUpdated: {day} {month}, {hour:02}:{minute:02} UTC.\n"
    );
    if !yes {
        let _ = write!(
            page,
            "\nA later edit of a task file shows only after `codeumbrella status {id}` or your answer.\n"
        );
        if graph.is_some_and(|g| g.conductor.is_none()) {
            page.push_str("\nThe tasks go to the queue after your yes. No run starts by itself.\n");
        }
    }
    let _ = write!(
        page,
        "\n| # | Task | Waits for | State |\n|---|---|---|---|\n{table}"
    );
    page.push_str(&parts);
    page.push_str(&goal_end(&goal, graph)?);
    let _ = write!(page, "\n{PAGE_END}\n");
    Ok(page)
}

/// The part of the page about the full goal: the test, the PR, the examples
/// and the cause of a stop.
fn goal_end(goal: &Run, graph: Option<&Graph>) -> Result<String> {
    let line = graph.and_then(|g| g.conductor.as_ref());
    let again = line.map_or("copy_trial", |c| c.again.as_str());
    let log = plain(&goal.dir, "log.jsonl")?.unwrap_or_default();
    let log: Vec<Value> = log
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    // Only the entries after the last new copy of the goal count.
    let from = log
        .iter()
        .rposition(|l| l["step"] == again)
        .map_or(0, |i| i + 1);
    let log = &log[from..];
    let last = |step| log.iter().rfind(|l| l["step"] == step);
    let test = last("test_goal").filter(|_| test_line(&goal.state.task).is_some());
    let test = match test.map(|l| l["ok"] == true) {
        Some(true) => "good",
        Some(false) => "bad",
        None => "not done",
    };
    let pr = log.iter().rfind(|l| {
        l["ok"] == true && (l["step"] == "check_goal_pr" || l["step"] == "open_goal_pr")
    });
    let pr = pr.and_then(|l| l["summary"].as_str()).unwrap_or_default();
    let url = pr.split_whitespace().find(|w| is_pr_link(w));
    let url = url.unwrap_or("none yet");
    let mut part =
        format!("\n## Goal\n\nFull test: {test}. Pull request (the change for your yes): {url}.\n");
    let tried = last("try_goal").map(|l| l["summary"].as_str().unwrap_or_default());
    for example in examples(&goal.state.task) {
        let rest = example.get(1..).unwrap_or_default();
        let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let says = |word: &str| {
            let start = format!("E{number}: {word}:");
            tried.is_some_and(|t| t.lines().any(|l| l.starts_with(&start)))
        };
        let word = if says("differs") {
            "bad"
        } else if says("agrees") {
            "good"
        } else if tried.is_some() {
            "not run"
        } else {
            "not tried"
        };
        let _ = write!(part, "\nExample {number}: {word}\n");
    }
    if goal.state.status == Status::Stopped {
        let _ = write!(part, "\nCause:\n{}", cause_block(&goal_note(goal)?));
    }
    Ok(part)
}

/// Tells if `word` is a full `https://` link of a pull request, with no
/// character that Markdown can read.
fn is_pr_link(word: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-/".contains(c);
    let Some(rest) = word.strip_prefix("https://") else {
        return false;
    };
    let number = rest.rsplit_once("/pull/").map(|(_, n)| n);
    rest.chars().all(plain)
        && number.is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_stop_of_a_killed_task_run_is_not_a_kill() {
        let dir = std::env::temp_dir().join(format!("codeumbrella-kill-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let state = |status: &str| {
            json!({"task": "t", "status": status, "at": null, "note": "", "prints": {}, "tries": {}, "results": {},
                   "reports": {}, "total": {}})
        };
        let write = |name: &str, text: String| fs::write(dir.join(name), text).unwrap();
        write("state.json", state("Stopped").to_string());
        let mut goal = Run::open(dir.clone()).unwrap();
        goal.state.goal_killed.insert("a".to_owned());
        let task = Task::Idle(dir.clone());
        write(
            "events.jsonl",
            "{\"event\":\"stopped\",\"why\":\"kill\"}\n".to_owned(),
        );
        assert!(is_killed(&goal, "a", &task).unwrap());
        write(
            "events.jsonl",
            "{\"event\":\"stopped\",\"why\":\"tries\"}\n".to_owned(),
        );
        assert!(!is_killed(&goal, "a", &task).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }
}
