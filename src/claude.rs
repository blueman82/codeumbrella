//! The provider part for Claude: it starts one `claude -p` worker for one step.

use crate::codex::{ONE_PATH, bad_socket, check_socket};
use crate::engine::{
    AFTER_BAD_TOOL, AFTER_TOOL, Act, BEFORE_TOOL, Chat, HOOK, HOOK_SECONDS, Hidden, Job, Numbers,
    Outcome, SCHEMA, SHELL_TOOL, Said, Shell, Stop, Worker, dialog_line, is_builder, paper_command,
    parsed_lines, person_files, prompt, role_files, run_worker, shells, try_files, without_copies,
    without_span,
};
use crate::log;
use anyhow::{Context, Error, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::process::Command;
use std::sync::LazyLock;
use std::time::Duration;
use std::{env, fs, path::Path};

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
        let (rules, path, settings) = role_files(job.rules, "claude.json")?;
        // In the settings, `{project}` is the full path of the project folder
        // and `{run}` is the run id. A role with no settings file is an error.
        let run = job.dir.file_name().unwrap_or_default().to_string_lossy();
        let project = env::current_dir()?;
        let settings = settings
            .replace("{project}", settings_path(&project)?)
            .replace("{run}", &run);
        check_claude_network(&settings, &path)?;
        let (out, err) = try_files(job.dir, job.step);
        let settings = with_hooks(settings, job, &project, &out)?;
        let (status, seconds) = run_worker(
            Command::new("claude")
                .args(["-p", "--append-system-prompt", &rules])
                .args(["--output-format", "stream-json", "--verbose"])
                .args(["--json-schema", SCHEMA])
                .args(job.model.iter().flat_map(|m| ["--model", m]))
                .args(job.effort.iter().flat_map(|e| ["--effort", e]))
                // Only the settings of the role count. The worker loads no settings,
                // hooks or tool servers of the project or of the person.
                .args(["--permission-mode", "dontAsk", "--strict-mcp-config"])
                .args(["--setting-sources", ""])
                .args(["--settings", &settings]),
            job,
            [&out, &err],
            &prompt(job),
            self.time_limit,
        )?;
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
        let command = paper_command(job, project, trace);
        let hook = json!({"type": "command", "command": command, "timeout": 30});
        after.push(json!({"matcher": "Write|Edit", "hooks": [hook]}));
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

/// The one internet host that a project can give a Claude role.
const API_HOST: &str = "api.anthropic.com";

/// Refuses settings with a bad socket entry, or with a host other than `API_HOST`.
/// A text that is not JSON gets no check, so `claude` reports its error.
fn check_claude_network(settings: &str, path: &Path) -> Result<()> {
    let file: Value = serde_json::from_str(settings).unwrap_or_default();
    let network = &file["sandbox"]["network"];
    check_sockets(network, path)?;
    let hosts = &network["allowedDomains"];
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    ensure!(
        hosts.is_null() || *hosts == json!([API_HOST]),
        "the settings file {name} lets a worker connect to {hosts}. Keep only \"{API_HOST}\" in allowedDomains."
    );
    Ok(())
}

/// Refuses a socket entry that is not the one path of a local service. It
/// also refuses a socket next to an internet host.
fn check_sockets(network: &Value, file: &Path) -> Result<()> {
    let all = &network["allowAllUnixSockets"];
    if !all.is_null() && *all != false {
        let cause = "It opens all sockets.";
        return bad_socket(file, all, cause, "Remove allowAllUnixSockets.");
    }
    let sockets = &network["allowUnixSockets"];
    if sockets.is_null() {
        return Ok(());
    }
    let hosts = &network["allowedDomains"];
    if !hosts.is_null() {
        let cause = "A role with a socket cannot have an internet host.";
        let repair = "Keep the socket or the internet host, not the two.";
        return bad_socket(file, hosts, cause, repair);
    }
    match sockets.as_array().map(Vec::as_slice) {
        Some([Value::String(path)]) => check_socket(file, path),
        _ => bad_socket(file, sockets, "It is not a list with one path.", ONE_PATH),
    }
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
    numbers.shells = Some(shells(acts(text)));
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

/// The Bash commands and the good edits of a Claude `trace`, in their
/// sequence. An edit with no result counts as good. A line that is not JSON
/// does not count.
pub(crate) fn acts(text: &str) -> Vec<Act> {
    let lines = parsed_lines(text);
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
    person_files("CLAUDE_CONFIG_DIR", ".claude", "projects", "jsonl")
}

/// The name of the dialog tool, as a line of a chat has it.
const DIALOG: &str = "AskUserQuestion";

/// The marks of Claude for a text that the person possibly did not type, such
/// as the prompt of a proposed task that the person started with a click.
const NOT_TYPED: [&str; 3] = ["textNotTyped", "hostSaysNotTyped", "mayNotBeTyped"];

/// Reads the lines of one chat, from its first line.
#[derive(Default)]
pub struct ChatReader {
    /// The id of each dialog call. It is `false` if the AI gave an answer or a
    /// note in that call.
    calls: HashMap<String, bool>,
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
        let marked = |v: &Value| NOT_TYPED.iter().any(|mark| v[mark] == true);
        if marked(&v) || marked(&v["attachment"]) {
            return None;
        }
        let words = match v["type"].as_str()? {
            "user" if v["origin"]["kind"] == "human" => {
                let source = v["promptSource"].as_str()?;
                let desktop = source == "sdk" && v["entrypoint"] == "claude-desktop";
                (desktop || source == "typed" || source == "queued")
                    .then(|| message(&v["message"]["content"]))?
            }
            "user" if self.clean_dialog(&v) => selections(&v)?,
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

    /// Keeps the id of each dialog call. A call with an `answers` or
    /// `annotations` of the AI stays bad, because the result of such a dialog
    /// can show them as of the person.
    fn note_calls(&mut self, v: &Value) {
        let items = v["message"]["content"].as_array().into_iter().flatten();
        for item in items.filter(|i| i["type"] == "tool_use" && i["name"] == DIALOG) {
            let input = &item["input"];
            let clean = input["answers"].is_null() && input["annotations"].is_null();
            if let Some(id) = item["id"].as_str() {
                *self.calls.entry(id.to_owned()).or_insert(true) &= clean;
            }
        }
    }

    /// Tells if this result is of dialog calls in which the AI put no answer.
    fn clean_dialog(&self, v: &Value) -> bool {
        let items = v["message"]["content"].as_array();
        let clean = |i: &Value| {
            let id = i["tool_use_id"].as_str();
            id.is_some_and(|id| self.calls.get(id) == Some(&true))
        };
        !self.unread && items.is_some_and(|all| !all.is_empty() && all.iter().all(clean))
    }
}

/// The words of a message: a text, or a list with items of the type `text`.
fn message(content: &Value) -> String {
    let items = content.as_array().into_iter().flatten();
    let texts = items
        .filter(|i| i["type"] == "text")
        .filter_map(|i| i["text"].as_str());
    let texts = content.as_str().into_iter().chain(texts);
    texts.map(own_text).collect::<Vec<_>>().join("\n")
}

/// `text` with no copied text and no reminder of the software. Those are not
/// words of the person.
fn own_text(text: &str) -> String {
    without_span(&without_copies(text, "pasted_content"), "system-reminder")
}

/// The selections of a dialog, each on one line with its question. A line with
/// copied text or a reminder does not count, because the removal of a part can
/// change its meaning. A program can answer the dialog of its own session, so that session does not count.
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
        let notes = &result["annotations"][question]["notes"];
        dialog_line(question, answers.get(question)?, notes.as_str())
    };
    let questions = result["questions"].as_array()?.iter();
    let lines = questions.filter_map(|q| line(q["question"].as_str()?));
    let lines = lines.filter(|line| own_text(line) == *line);
    Some(lines.collect::<Vec<_>>().join("\n"))
}
