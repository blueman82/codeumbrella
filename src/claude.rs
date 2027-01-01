//! The provider part for Claude: it starts one `claude -p` worker for one step.

use crate::codex::check_claude_network;
use crate::engine::{
    AFTER_BAD_TOOL, AFTER_TOOL, Act, BEFORE_TOOL, Chat, HOOK, HOOK_SECONDS, Hidden, INIT, Job,
    Numbers, Outcome, SCHEMA, SHELL_TOOL, Said, Shell, Stop, Worker, hook_env, is_builder,
    list_files, prompt, quoted, try_files, wait,
};
use crate::log;
use anyhow::{Context, Error, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;
use std::{env, fmt::Write as _, fs, fs::File, io, path::Path, path::PathBuf};

pub use crate::engine::settings_path;

/// The error for a reply with no `structured_output`.
const NO_FORMAT: &str = "claude gave no result in the correct format";

/// The tools of Claude that change a file.
pub(crate) const EDITS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];

/// The default settings of the builder. They hold the maximum time limit of
/// one Bash command.
const BUILDER_SETTINGS: &str = include_str!("../roles/builder.claude.json");

/// The exit code of a command that Claude stopped.
const STOPPED: i64 = 143;

/// The start of the second line of the result of such a command.
const TIMED_OUT: &str = "Command timed out after ";

/// The script of the paper hook. It is a part of the factory.
const PAPER_HOOK: &str = include_str!("../scripts/paper-hook");

/// Starts Claude workers.
#[derive(Debug)]
pub struct Claude {
    /// The maximum time with no new output. `over_limit` has the total.
    pub time_limit: Duration,
}

/// The part of the Claude output that the supervisor uses.
#[derive(Deserialize)]
struct Reply {
    is_error: bool,
    #[serde(default)]
    result: String,
    structured_output: Option<Outcome>,
    total_cost_usd: Option<f64>,
    num_turns: Option<u64>,
    #[serde(rename = "modelUsage")]
    model_usage: Option<serde_json::Map<String, serde_json::Value>>,
    usage: Option<Usage>,
}

/// The tokens in the result line of the Claude output. No field counts as 0.
#[derive(Default, Deserialize)]
#[serde(default)]
#[allow(clippy::struct_field_names)] // The names are those of the Claude output.
struct Usage {
    input_tokens: u64,
    cache_creation_input_tokens: u64,
    cache_read_input_tokens: u64,
    output_tokens: u64,
}

impl Worker for Claude {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let mut numbers = Numbers::default();
        let result = self.work(job, &mut numbers);
        (result, numbers)
    }
}

impl Claude {
    /// Does one step. It writes the numbers of the worker into `numbers`.
    fn work(&self, job: &Job, numbers: &mut Numbers) -> Result<Outcome> {
        let rules = fs::read_to_string(job.rules).with_context(|| {
            format!("cannot read the rules page {}. {INIT}", job.rules.display())
        })?;
        // In the settings, `{project}` is the full path of the project folder
        // and `{run}` is the run id. A role with no settings file is an error.
        let path = job.rules.with_extension("claude.json");
        let settings = fs::read_to_string(&path)
            .with_context(|| format!("cannot read the settings {}. {INIT}", path.display()))?;
        let run = job.dir.file_name().unwrap_or_default().to_string_lossy();
        let project = env::current_dir()?;
        let settings = settings
            .replace("{project}", settings_path(&project)?)
            .replace("{run}", &run);
        check_claude_network(&settings, &path)?;
        let (out, err) = try_files(job.dir, job.step);
        let settings = with_hooks(settings, job, &project, &out)?;
        let child = Command::new("claude")
            .args(["-p", "--append-system-prompt", &rules])
            .args(["--output-format", "stream-json", "--verbose"])
            .args(["--json-schema", SCHEMA])
            .args(job.model.iter().flat_map(|m| ["--model", m]))
            .args(job.effort.iter().flat_map(|e| ["--effort", e]))
            // Only the settings of the role count. The worker loads no settings,
            // hooks or tool servers of the project or of the person.
            .args(["--permission-mode", "dontAsk", "--strict-mcp-config"])
            .args(["--setting-sources", ""])
            .args(["--settings", &settings])
            // The worker does not get the GitHub token of the person.
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .envs(hook_env(job.rules, &out, self.time_limit))
            .current_dir(job.dir.join("work"))
            .stdout(File::create(&out)?)
            .stderr(File::create(&err)?)
            .stdin(crate::codex::prompt_input(&out, &prompt(job))?)
            .spawn()
            .context("cannot start the claude command")?;
        let (status, seconds) = wait(child, self.time_limit, &out, job.dir)?;
        numbers.seconds = Some(seconds);
        let text = fs::read_to_string(&out)?;
        let result = read_reply(&text, numbers).map_err(|e| {
            // With no reply, the error names the file that tells why.
            match e.downcast::<serde_json::Error>() {
                Ok(json) => Error::new(json)
                    .context(format!("claude gave no result; see {}", err.display())),
                Err(other) => other,
            }
        });
        // No reply, and an error that claude reported, come before the exit status.
        let first = matches!(&result, Err(e) if e.to_string() != NO_FORMAT);
        ensure!(
            first || status.success(),
            "claude ended with an error: {status}"
        );
        result
    }
}

/// Adds the hooks of the factory to the role settings.
///
/// The builder gets its hook. With a `ste` line, the builder and each job with
/// a paper to write get the paper hook. No hook of the role file stays. A start with no hook gets the
/// text of the role settings. Settings that are not a JSON object give an error
/// with the paper hook. With only the builder hook, `claude` gets that text and
/// reports it.
fn with_hooks(settings: String, job: &Job, project: &Path, trace: &Path) -> Result<String> {
    let builder = is_builder(job.rules);
    let paper = !job.ste.is_empty() && (builder || !job.writes.is_empty());
    if !paper && !builder {
        return Ok(settings);
    }
    let mut file: Map<String, Value> = match serde_json::from_str(&settings) {
        Err(e) if paper => return Err(e).context("cannot read the settings of the role as JSON"),
        Err(_) => return Ok(settings),
        Ok(file) => file,
    };
    let mut after = Vec::new();
    let mut hooks = Map::new();
    if builder {
        let entry = json!({"type": "command", "command": HOOK, "timeout": HOOK_SECONDS});
        let all = json!({"hooks": [entry]});
        let before =
            json!([{"matcher": format!("{SHELL_TOOL}|StructuredOutput"), "hooks": [entry]}]);
        hooks.insert(AFTER_BAD_TOOL.into(), json!([all]));
        hooks.insert(BEFORE_TOOL.into(), before);
        after.push(all);
    }
    if paper {
        after.push(paper_hook(job, project, trace));
    }
    hooks.insert(AFTER_TOOL.into(), after.into());
    file.insert("hooks".into(), hooks.into());
    file.insert("disableAllHooks".into(), false.into());
    let text = serde_json::to_string(&file)?;
    if !paper {
        return Ok(text);
    }
    // The script is long, so these settings go into a file of the run folder.
    let path = project.join(trace).with_extension("settings.json");
    fs::write(&path, text).context("cannot write the hook settings")?;
    Ok(path.to_string_lossy().into_owned())
}

/// The entry of the paper hook for the event `PostToolUse`. For the builder,
/// the hook also checks each `.md` file of the work copy.
fn paper_hook(job: &Job, project: &Path, trace: &Path) -> Value {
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
    let command = format!(
        "cd {} && exec python3 -I -B -c {}",
        quoted([&*project]),
        quoted(words.chain(job.ste.iter().map(String::as_str)))
    );
    let hook = json!({"type": "command", "command": command, "timeout": 30});
    json!({"matcher": "Write|Edit", "hooks": [hook]})
}

/// Reads the reply text of a Claude worker. The result is the last line with
/// `"type":"result"`. `claude` can write more lines after it, for example when
/// the disk is full. This function writes the cost, the turns, the model and
/// the tokens into `numbers`. It also writes the shell commands of the
/// `trace` into `numbers`, also for a text with no result line.
///
/// # Errors
/// Gives an error for a text with no result line. A result line that it cannot
/// read also gives an error. So does an error that claude reported. The same
/// applies to a reply with no result in the correct format.
pub fn read_reply(text: &str, numbers: &mut Numbers) -> Result<Outcome> {
    numbers.shells = Some(read_shells(text));
    let line = text.lines().rev().find(|line| {
        serde_json::from_str::<serde_json::Value>(line).is_ok_and(|v| v["type"] == "result")
    });
    // With no result line, the empty text gives the JSON error that `work` looks for.
    let reply: Reply =
        serde_json::from_str(line.unwrap_or_default()).context("claude gave no result")?;
    numbers.dollars = reply.total_cost_usd;
    numbers.turns = reply.num_turns;
    numbers.model = reply.model_usage.and_then(|m| m.keys().next().cloned());
    if let Some(u) = reply.usage {
        // A sum that is too large stays at the maximum.
        let input = u.input_tokens.saturating_add(u.cache_creation_input_tokens);
        numbers.tokens_in = Some(input.saturating_add(u.cache_read_input_tokens));
        numbers.tokens_out = Some(u.output_tokens);
    }
    if reply.is_error {
        bail!("claude reported an error: {}", reply.result);
    }
    reply.structured_output.context(NO_FORMAT)
}

/// The Bash commands of a Claude `trace`, in their sequence.
fn read_shells(text: &str) -> Vec<Shell> {
    acts(text).into_iter().filter_map(Act::shell).collect()
}

/// The Bash commands and the good edits of a Claude `trace`, in their
/// sequence. An edit with no result counts as good. A line that is not JSON
/// does not count.
pub(crate) fn acts(text: &str) -> Vec<Act> {
    let lines: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    // Each item of the type `item` in a line of the type `kind`, with its line.
    let items = |kind: &'static str, item: &'static str| {
        let lines = lines.iter().filter(move |l| l["type"] == kind);
        lines.flat_map(move |l| {
            let content = l["message"]["content"].as_array().into_iter().flatten();
            content
                .filter(move |i| i["type"] == item)
                .map(move |i| (l, i))
        })
    };
    let act = |(_, call): (&Value, &Value)| {
        let id = &call["id"];
        let mut results = items("user", "tool_result");
        let found = results.find(|(_, r)| !id.is_null() && r["tool_use_id"] == *id);
        let name = call["name"].as_str().unwrap_or_default();
        if EDITS.contains(&name) {
            let bad = found.is_some_and(|(_, r)| r["is_error"] == true);
            return (!bad).then_some(Act::Edit);
        }
        if name != SHELL_TOOL {
            return None;
        }
        let (exit, hidden) = found.map_or((None, None), |(line, r)| ended(call, line, r));
        let command = call["input"]["command"].as_str().unwrap_or_default();
        let stop = match (exit, found) {
            (Some(STOPPED), Some((_, r))) => stopped(call, r),
            _ => Stop::No,
        };
        let timed_out = (!matches!(stop, Stop::No)).then_some(Hidden::Stopped);
        let shell = Shell {
            command: command.to_owned(),
            exit,
            hidden: hidden.or(timed_out),
        };
        let id = id.as_str().map(str::to_owned);
        Some(Act::Run { shell, id, stop })
    };
    items("assistant", "tool_use").filter_map(act).collect()
}

/// The maximum of the built-in settings. One start of the command reads it one
/// time, so the line about bad settings comes one time.
static MAX_TIMEOUT: LazyLock<Option<u64>> = LazyLock::new(|| max_timeout(BUILDER_SETTINGS));

/// Returns the maximum time limit of one Bash command in the settings text
/// `settings`, in milliseconds.
///
/// Unreadable settings give `None` and print one line to stderr.
#[must_use]
pub fn max_timeout(settings: &str) -> Option<u64> {
    let found = serde_json::from_str::<Value>(settings)
        .map_err(|e| e.to_string())
        .and_then(|file| {
            let value = &file["env"]["BASH_MAX_TIMEOUT_MS"];
            let number = value.as_str().and_then(|v| v.parse().ok());
            number.ok_or_else(|| value.to_string())
        });
    let bad = |cause: String| {
        log::warn(&format!(
            "The value BASH_MAX_TIMEOUT_MS of the built-in settings (roles/builder.claude.json) is unreadable: {cause}. Two stops of a test command at the maximum time limit do not count as a test run. Correct the file and build codeumbrella again, or install it again."
        ));
    };
    found.map_err(bad).ok()
}

/// Tells if Claude stopped the Bash command `call`, which has the exit code
/// `STOPPED`. The second line of its result item `result` shows it.
fn stopped(call: &Value, result: &Value) -> Stop {
    let second = result_text(result).lines().nth(1).unwrap_or_default();
    let Some(time) = second.strip_prefix(TIMED_OUT) else {
        return Stop::No;
    };
    let limit = call["input"]["timeout"].as_u64();
    // Claude writes the maximum of 20 minutes as `20m 0s`.
    let at_maximum = |max| {
        let text = format!("{}m {}s", max / 60_000, max / 1000 % 60);
        limit.is_some_and(|l| l >= max) && time == text
    };
    if MAX_TIMEOUT.is_some_and(at_maximum) {
        Stop::AtMaximum
    } else {
        Stop::Other
    }
}

/// The text of a result item of the `trace`.
fn result_text(result: &Value) -> &str {
    let content = &result["content"];
    let text = content.as_str().or_else(|| content[0]["text"].as_str());
    text.unwrap_or_default()
}

/// The exit code and the hidden failure of the Bash command `call`, from its
/// result item `result` in the `trace` line `line`. A command in the
/// background, or one that Claude stopped, has no exit code.
fn ended(call: &Value, line: &Value, result: &Value) -> (Option<i64>, Option<Hidden>) {
    // A `tool_use_result` that is a text gives null for each field.
    let tool = &line["tool_use_result"];
    let hidden = match &tool["hiddenRunFailure"] {
        Value::Null | Value::Bool(false) => None,
        Value::String(s) if s == "tests" => Some(Hidden::Tests),
        _ => Some(Hidden::Other),
    };
    let text = result_text(result);
    let error = result["is_error"] == true;
    let moved = !error && text.contains("was moved to the background");
    if call["input"]["run_in_background"] == true || !tool["backgroundTaskId"].is_null() || moved {
        return (None, None);
    }
    if tool["interrupted"] == true {
        return (None, hidden);
    }
    if !error {
        return (Some(0), hidden);
    }
    let first = text.lines().next().unwrap_or_default();
    let first = first.strip_prefix("Error: ").unwrap_or(first);
    let exit = first
        .strip_prefix("Exit code ")
        .and_then(|n| n.parse().ok());
    (exit, hidden)
}

/// The chat files of the person: `projects/*/*.jsonl` in the folder of Claude.
/// An error names a folder that is not readable.
#[must_use]
pub fn chats() -> Vec<Chat> {
    let own = env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty());
    let home = || env::home_dir().filter(|h| h.is_absolute());
    let root = own
        .map(PathBuf::from)
        .or_else(|| Some(home()?.join(".claude")));
    let Some(root) = root else {
        return vec![Err(("HOME".into(), io::Error::other("it is no full path")))];
    };
    let mut found = Vec::new();
    list_files(&root.join("projects"), "jsonl", true, &mut found);
    found
}

/// The name of the dialog tool, as a line of a chat has it.
const DIALOG: &str = "AskUserQuestion";

/// Reads the lines of one chat, from its first line.
#[derive(Default)]
pub struct ChatReader {
    /// The dialog calls in which the AI gave an answer or a note.
    filled: HashSet<String>,
    /// A dialog call was not readable, so the AI possibly filled it.
    unread: bool,
}

impl ChatReader {
    /// Reads the next line. Gives `None` for a line with no words of the
    /// person.
    pub fn said(&mut self, line: &str) -> Option<Said> {
        // A chat can be large, so most lines do not get to the JSON reader.
        let call = line.contains(&format!("\"{DIALOG}\""));
        if !call && !line.contains("\"human\"") && !line.contains("\"answers\"") {
            return None;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            self.unread |= call;
            return None;
        };
        if v["type"] == "assistant" {
            self.note_calls(&v);
            return None;
        }
        let words = match v["type"].as_str()? {
            "user" if v["origin"]["kind"] == "human" => {
                let source = v["promptSource"].as_str()?;
                let desktop = source == "sdk" && v["entrypoint"] == "claude-desktop";
                (desktop || source == "typed" || source == "queued")
                    .then(|| message(&v["message"]["content"]))?
            }
            "user" if !self.filled_by_ai(&v) => selections(&v)?,
            "attachment" => {
                let sent = &v["attachment"];
                (sent["type"] == "queued_command" && sent["origin"]["kind"] == "human")
                    .then(|| message(&sent["prompt"]))?
            }
            _ => return None,
        };
        Some(Said {
            at: v["timestamp"].as_str()?.to_owned(),
            folder: v["cwd"].as_str()?.into(),
            words,
        })
    }

    /// Keeps the id of each dialog call with an `answers` or `annotations`
    /// of the AI. The result of such a dialog can show them as of the person.
    fn note_calls(&mut self, v: &Value) {
        let items = v["message"]["content"].as_array().into_iter().flatten();
        for item in items.filter(|i| i["type"] == "tool_use" && i["name"] == DIALOG) {
            let input = &item["input"];
            if input["answers"].is_null() && input["annotations"].is_null() {
                continue;
            }
            if let Some(id) = item["id"].as_str() {
                self.filled.insert(id.to_owned());
            }
        }
    }

    /// Tells if the AI possibly filled the dialog of this result.
    fn filled_by_ai(&self, v: &Value) -> bool {
        let mut items = v["message"]["content"].as_array().into_iter().flatten();
        self.unread
            || items.any(|i| {
                let id = i["tool_use_id"].as_str();
                id.is_some_and(|id| self.filled.contains(id))
            })
    }
}

/// The words of a message: a text, or a list with items of the type `text`.
fn message(content: &Value) -> String {
    let items = content.as_array().into_iter().flatten();
    let texts = items
        .filter(|i| i["type"] == "text")
        .filter_map(|i| i["text"].as_str());
    let texts = content.as_str().into_iter().chain(texts);
    texts.map(own_words).collect::<Vec<_>>().join("\n")
}

/// `text` with no copied text and no reminder of the software. A line end
/// takes the position of each one, so no sentence goes across it.
fn own_words(text: &str) -> String {
    let (mut kept, mut rest) = (String::new(), text);
    while let Some((before, after)) = rest.split_once("<pasted_content id=\"") {
        let id = after.split_once('"').map_or(after, |(id, _)| id);
        let end = format!("</pasted_content id=\"{id}\">");
        kept.push_str(before);
        kept.push('\n');
        rest = after.split_once(&end).map_or("", |(_, rest)| rest);
    }
    kept.push_str(rest);
    let open = "<system-reminder>";
    let Some((before, after)) = kept.split_once(open) else {
        return kept;
    };
    // A reminder goes to the last end mark. A later one with no end mark goes too.
    let after = after.rsplit_once("</system-reminder>").map_or("", |a| a.1);
    let after = after.split_once(open).map_or(after, |a| a.0);
    format!("{before}\n{after}")
}

/// The selections of a dialog, each on one line with its question. A program
/// can answer the dialog of its own session, so that session does not count.
fn selections(v: &Value) -> Option<String> {
    let program = v["entrypoint"]
        .as_str()
        .is_some_and(|e| e.starts_with("sdk"));
    if program || v["isSidechain"] == true {
        return None;
    }
    let result = &v["toolUseResult"];
    let answers = result["answers"].as_object()?;
    let line = |question: &str| {
        let selected = match answers.get(question)? {
            Value::Array(all) => all
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(", "),
            one => one.as_str()?.to_owned(),
        };
        let mut line = format!("Question: {question} Selected: {selected}");
        let notes = result["annotations"][question]["notes"].as_str();
        if let Some(notes) = notes.filter(|n| !n.trim().is_empty()) {
            let _ = write!(line, " Notes: {notes}");
        }
        Some(line.split_whitespace().collect::<Vec<_>>().join(" "))
    };
    let questions = result["questions"].as_array()?.iter();
    let lines = questions.filter_map(|q| line(q["question"].as_str()?));
    Some(lines.collect::<Vec<_>>().join("\n"))
}
