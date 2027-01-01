//! The provider part for Codex: it starts one `codex exec` worker for one step.

use crate::engine::{
    AFTER_TOOL, AT_END, Act, BEFORE_TOOL, HOOK, HOOK_SECONDS, INIT, Job, Numbers, Outcome, SCHEMA,
    Shell, Stop, Worker, hook_env, is_builder, is_shell, prompt, try_files, wait,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::fmt::Display;
use std::io::{ErrorKind, Seek, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::process::Command;
use std::{env, fs, fs::File, path::Path, path::PathBuf, time::Duration};

/// The repair for a socket entry that is not one good path.
pub(crate) const ONE_PATH: &str = "Write one full path of a socket, or remove the entry.";

/// The text that each socket entry of a Codex settings file has.
const SOCKETS: &str = "unix_sockets";

/// The repair for a socket entry with a different format.
const FORMAT: &str = r#"Write it as network={enabled=true, mode="limited", unix_sockets={"<full path>"="allow"}}, or remove it."#;

/// Starts Codex workers.
#[derive(Debug)]
pub struct Codex {
    /// The maximum time with no new output. `over_limit` has the total.
    pub time_limit: Duration,
}

impl Worker for Codex {
    fn run(&self, job: &Job) -> Result<Outcome> {
        self.run_counted(job).0
    }

    fn run_counted(&self, job: &Job) -> (Result<Outcome>, Numbers) {
        let mut numbers = Numbers::default();
        let result = self.work(job, &mut numbers);
        (result, numbers)
    }
}

impl Codex {
    /// Does one step. It writes the numbers of the worker into `numbers`.
    fn work(&self, job: &Job, numbers: &mut Numbers) -> Result<Outcome> {
        let rules = fs::read_to_string(job.rules).with_context(|| {
            format!("cannot read the rules page {}. {INIT}", job.rules.display())
        })?;
        // The sandbox settings of the role. In the file, `{run}` is the run id,
        // `{project}` is the project folder and `{home}` is the home folder of the person.
        let file = job.rules.with_extension("codex.txt");
        let settings = fs::read_to_string(&file)
            .with_context(|| format!("cannot read the settings {}. {INIT}", file.display()))?;
        let run = job.dir.file_name().unwrap_or_default().to_string_lossy();
        // With no correct home folder, the read locks point at no folder.
        let home = env::var("HOME").context("the value HOME is not set")?;
        let bad = |c| ['"', '\\', '{', '}', '\n'].contains(&c);
        ensure!(
            home.starts_with('/') && !home.contains(bad),
            "the value HOME is not a path"
        );
        let project = env::current_dir()?.to_string_lossy().into_owned();
        ensure!(
            !project.contains(bad),
            "the project path has a bad character"
        );
        let settings = settings.trim().replace("{run}", &run);
        let settings = settings.replace("{home}", &home);
        let settings = settings.replace("{project}", &project);
        check_network(&settings, &file)?;
        let schema = job.dir.join("schema.json");
        fs::write(&schema, SCHEMA)?;
        let out = job.dir.join(format!("{}.out.json", job.step));
        // A new try must write its own result.
        let _ = fs::remove_file(&out);
        let (trace, err) = try_files(job.dir, job.step);
        // `HOOK` has no `'`, so it is a TOML text between two of them. Codex
        // runs no hook that the person did not trust. No option here changes
        // that, because a worker can write a hook file into the work copy.
        let hook = |event: &str| {
            format!(
                "hooks.{event}=[{{hooks=[{{type=\"command\", command='{HOOK}', timeout={HOOK_SECONDS}}}]}}]"
            )
        };
        let events: &[&str] = if is_builder(job.rules) {
            &[BEFORE_TOOL, AFTER_TOOL, AT_END]
        } else {
            &[]
        };
        let child = Command::new("codex")
            .args(["exec", "--json", "--ephemeral", "--ignore-user-config"])
            // With no proxy, a role with network settings gets the full internet.
            .args(["--enable", "network_proxy"])
            .args(["-c", "default_permissions=\"role\""])
            .args(["-c", &format!("permissions.role={settings}")])
            // Codex reads no `AGENTS.md` of `work` by itself: a worker can change it.
            .args(["-c", "project_doc_max_bytes=0"])
            .args(job.model.iter().flat_map(|m| ["-m", m]))
            .args(
                job.effort
                    .map(|e| format!("model_reasoning_effort=\"{e}\""))
                    .iter()
                    .flat_map(|e| ["-c", e]),
            )
            .args(events.iter().flat_map(|e| ["-c".to_owned(), hook(e)]))
            .arg("--output-schema")
            .arg(&schema)
            .arg("--output-last-message")
            .arg(&out)
            .arg("-")
            // The worker does not get the GitHub token of the person.
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .envs(hook_env(job.rules, &trace, self.time_limit))
            .current_dir(job.dir.join("work"))
            .stdout(File::create(&trace)?)
            .stderr(File::create(err)?)
            .stdin(prompt_input(
                &trace,
                &format!("{rules}\n\n{}", prompt(job)),
            )?)
            .spawn()
            .context("cannot start the codex command")?;
        let (status, seconds) = wait(child, self.time_limit, &trace, job.dir)?;
        numbers.seconds = Some(seconds);
        let text = fs::read_to_string(&trace).unwrap_or_default();
        count_tokens(&text, numbers);
        numbers.shells = Some(read_shells(&text));
        ensure!(status.success(), "codex ended with an error: {status}");
        let text = fs::read_to_string(&out).with_context(|| {
            format!(
                "codex gave no result; see the files of the step {}",
                job.step
            )
        })?;
        serde_json::from_str(&text).context("codex gave no result in the correct format")
    }
}

/// Refuses a socket entry that does not have one of the two permitted formats.
/// The file is not JSON and no package reads it, so this is a text check.
fn check_network(settings: &str, file: &Path) -> Result<()> {
    let Some(at) = settings.find(SOCKETS) else {
        return Ok(());
    };
    let start = settings[..at].rfind("network").unwrap_or(at);
    let entry = &settings[start..];
    match socket_path(entry) {
        Some(path) if settings.matches(SOCKETS).count() == 1 => check_socket(file, path),
        _ => {
            let cause = "The entry has a different format.";
            bad_socket(file, network_text(entry), cause, FORMAT)
        }
    }
}

/// The socket path of a `network` entry with a permitted format.
fn socket_path(entry: &str) -> Option<&str> {
    let rest = entry.strip_prefix(r#"network={enabled=true, mode="limited", "#)?;
    let rest = rest
        .strip_prefix("allow_local_binding=true, ")
        .unwrap_or(rest);
    let (path, end) = rest.strip_prefix(r#"unix_sockets={""#)?.split_once('"')?;
    end.starts_with(r#"="allow"}}"#).then_some(path)
}

/// Cuts the settings text `entry` after the last brace of its first entry.
fn network_text(entry: &str) -> &str {
    let mut open = 0_usize;
    for (i, c) in entry.char_indices() {
        match c {
            '{' => open += 1,
            '}' if open <= 1 => return &entry[..=i],
            '}' => open -= 1,
            _ => {}
        }
    }
    entry
}

/// The one internet host that a project can give a Claude role.
const API_HOST: &str = "api.anthropic.com";

/// Refuses settings with a bad socket entry, or with a host other than `API_HOST`.
/// A text that is not JSON gets no check, so `claude` reports its error.
pub(crate) fn check_claude_network(settings: &str, path: &Path) -> Result<()> {
    let file: Value = serde_json::from_str(settings).unwrap_or_default();
    let network = &file["sandbox"]["network"];
    check_sockets(network, path)?;
    let hosts = &network["allowedDomains"];
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    ensure!(
        hosts.is_null() || *hosts == serde_json::json!([API_HOST]),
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

/// Gives the error for a bad socket entry in the settings file `file`.
pub(crate) fn bad_socket(
    file: &Path,
    value: impl Display,
    cause: &str,
    repair: &str,
) -> Result<()> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    bail!("the settings file {name} has a bad socket entry: {value}. {cause} {repair}")
}

/// Refuses a `path` that is not the full, actual path of a socket. A path
/// that is not there is good, because the service can be off.
pub(crate) fn check_socket(file: &Path, path: &str) -> Result<()> {
    let bad = |cause: &str, repair: &str| bad_socket(file, format!("{path:?}"), cause, repair);
    let no_look = |e| {
        bad(
            &format!("The look at the path gave an error: {e}."),
            ONE_PATH,
        )
    };
    let full = path
        .strip_prefix('/')
        .is_some_and(|rest| rest.split('/').all(|part| !["", ".", ".."].contains(&part)));
    if !full {
        return bad("It is not a full path.", ONE_PATH);
    }
    if path.contains(|c: char| c.is_control() || "\"\\{}*?[]".contains(c)) {
        return bad("The path has a bad character.", ONE_PATH);
    }
    let found = match fs::symlink_metadata(path) {
        Ok(found) => found.file_type(),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return no_look(e),
    };
    let actual = match fs::canonicalize(path) {
        Ok(actual) => actual,
        Err(_) if found.is_symlink() => link_target(Path::new(path))?,
        Err(e) => return no_look(e),
    };
    if actual != Path::new(path) {
        let repair = format!("Use the actual path {}.", actual.display());
        return bad(
            "It is not the actual path. A symbolic link is the usual cause.",
            &repair,
        );
    }
    if !found.is_socket() {
        return bad("The path is not a socket.", ONE_PATH);
    }
    Ok(())
}

/// The path that a link with no target names. A relative path starts from
/// the folder of the link. The folder gets its actual path, if it is there.
fn link_target(link: &Path) -> Result<PathBuf> {
    let target = fs::read_link(link).context("cannot read the link of a socket entry")?;
    let target = link.with_file_name(target);
    let folder = target.parent().and_then(|f| fs::canonicalize(f).ok());
    Ok(match (folder, target.file_name()) {
        (Some(folder), Some(name)) => folder.join(name),
        _ => target,
    })
}

/// Reads the shell commands of a Codex `trace`, in their sequence. Each
/// `item.completed` line of a `command_execution` gives one command, with
/// its exit code. Codex finds no failure behind a pipe, so `hidden` is
/// always `None`. A line that is not JSON does not count.
#[must_use]
pub fn read_shells(text: &str) -> Vec<Shell> {
    acts(text).into_iter().filter_map(Act::shell).collect()
}

/// The shell commands and the good edits of a Codex `trace`, in their
/// sequence. The `trace` does not show the time limit of a command. Thus no
/// command counts as a stop at a time limit.
pub(crate) fn acts(text: &str) -> Vec<Act> {
    let events = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok());
    let act = |event: Value| {
        let item = &event["item"];
        if event["type"] != "item.completed" {
            return None;
        }
        if item["type"] == "file_change" {
            return (item["status"] != "failed").then_some(Act::Edit);
        }
        if item["type"] != "command_execution" {
            return None;
        }
        let shell = Shell {
            command: inner(item["command"].as_str().unwrap_or_default()),
            exit: item["exit_code"].as_i64(),
            hidden: None,
        };
        Some(Act::Run {
            shell,
            id: None,
            stop: Stop::No,
        })
    };
    events.filter_map(act).collect()
}

/// The output `answer` of the shell command `command` after a tool call, if
/// its exit code is bad. With no exit code in the output, the exit code comes
/// from the `trace` file.
pub(crate) fn bad_output(trace: &Path, command: &str, answer: &Value) -> Option<String> {
    let text = answer
        .as_str()
        .map_or_else(|| answer.to_string(), str::to_owned);
    let code = text.lines().find_map(exit_line).or_else(|| {
        let trace = fs::read(trace).ok()?;
        let shells = read_shells(&String::from_utf8_lossy(&trace));
        shells.iter().rfind(|s| s.command == command)?.exit
    });
    code.is_some_and(|c| c != 0).then_some(text)
}

/// The exit code of a line `Exit code: <number>` of Codex, or of a line
/// `Exit code <number>` of Claude.
fn exit_line(line: &str) -> Option<i64> {
    let rest = line.strip_prefix("Exit code")?;
    rest.strip_prefix(':').unwrap_or(rest).trim().parse().ok()
}

/// The line that names the error in the output `text` of a command. It is
/// the first line with `error` or `failed`, or the first line with text.
pub(crate) fn error_line(text: &str) -> Option<&str> {
    // Codex can put lines about the command before its output.
    let head = text.split_once("\nOutput:");
    let head = head.filter(|(h, _)| h.lines().any(|l| exit_line(l).is_some()));
    let body = head.map_or(text, |(_, body)| body);
    let lines = body.lines().map(str::trim);
    let lines = lines.filter(|l| !l.is_empty() && exit_line(l).is_none());
    let named = |l: &&str| {
        let l = l.to_lowercase();
        l.contains("error") || l.contains("failed")
    };
    lines.clone().find(named).or_else(|| lines.clone().next())
}

/// Removes the outer shell command that Codex puts around a command, such
/// as `bash -lc '<inner>'`. An inner text that is not one shell word with a
/// fixed text stays in the full text.
fn inner(text: &str) -> String {
    let word = text.split_once(' ').and_then(|(shell, rest)| {
        let body = rest.strip_prefix("-lc ").or(rest.strip_prefix("-c "))?;
        is_shell(shell).then(|| one_word(body)).flatten()
    });
    word.unwrap_or_else(|| text.to_owned())
}

/// Reads `text` as one shell word. The word has pieces between two `'`,
/// pieces between two `"`, and the characters `\'`. A different text, or a
/// value that the shell fills in, gives `None`.
fn one_word(text: &str) -> Option<String> {
    let mut word = String::new();
    let mut chars = text.chars();
    while let Some(start) = chars.next() {
        match start {
            '\'' => loop {
                match chars.next()? {
                    '\'' => break,
                    c => word.push(c),
                }
            },
            '"' => loop {
                match chars.next()? {
                    '"' => break,
                    '$' | '`' => return None,
                    '\\' => {
                        let c = chars.next()?;
                        if !['"', '\\', '$', '`'].contains(&c) {
                            word.push('\\');
                        }
                        word.push(c);
                    }
                    c => word.push(c),
                }
            },
            '\\' if chars.next() == Some('\'') => word.push('\''),
            _ => return None,
        }
    }
    Some(word)
}

/// Opens the worker's standard input without using a command argument.
pub(crate) fn prompt_input(trace: &Path, text: &str) -> Result<File> {
    let path = trace.with_extension("prompt.tmp");
    let mut input = File::options()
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

/// Adds the tokens of each `turn.completed` line of the `trace` into `numbers`.
/// The cached tokens and the reasoning tokens are parts of these two numbers.
/// A `trace` with no such line gives no token numbers. A sum that is too large
/// stays at the maximum.
pub fn count_tokens(text: &str, numbers: &mut Numbers) {
    for line in text.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if event["type"] != "turn.completed" {
            continue;
        }
        let count = |key: &str| event["usage"][key].as_u64().unwrap_or_default();
        let add = |sum: &mut Option<u64>, key| {
            *sum = Some(sum.unwrap_or_default().saturating_add(count(key)));
        };
        add(&mut numbers.tokens_in, "input_tokens");
        add(&mut numbers.tokens_out, "output_tokens");
    }
}
