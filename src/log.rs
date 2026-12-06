//! The log of a run: one line for each step that ended.

use crate::engine::Numbers;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::io::{self, ErrorKind, Write};
use std::{fs::OpenOptions, path::Path, time::Instant};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// Adds one line to `log.jsonl` in the run folder `dir`, and prints one short
/// line for the person to stderr. The time is in UTC. `start` is when the step started.
/// `numbers` are the numbers of the worker of the step, if it has one.
///
/// # Errors
/// Gives an error if the log file cannot be written.
pub fn record(
    dir: &Path,
    step: &str,
    ok: bool,
    summary: &str,
    start: Instant,
    numbers: Option<&Numbers>,
) -> Result<()> {
    let (time, took) = (now()?, start.elapsed().as_secs());
    let mut line =
        json!({"time": time, "step": step, "ok": ok, "seconds": took, "summary": summary});
    if let (Some(n), Some(map)) = (numbers, line.as_object_mut()) {
        let fields = [
            ("worker_seconds", n.seconds.map(Value::from)),
            ("dollars", n.dollars.map(Value::from)),
            ("turns", n.turns.map(Value::from)),
            ("model", n.model.clone().map(Value::from)),
            ("tokens_in", n.tokens_in.map(Value::from)),
            ("tokens_out", n.tokens_out.map(Value::from)),
        ];
        let given = fields.into_iter();
        map.extend(given.filter_map(|(key, value)| Some((key.to_owned(), value?))));
    }
    let path = dir.join("log.jsonl");
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(file, "{line}")?;
    let shown = format!("{step}  {}  {took} s", if ok { "good" } else { "BAD" });
    // `log.jsonl` keeps each step, so an error of this print does not stop the run.
    print_line(&mut io::stderr(), &shown).ok();
    Ok(())
}

/// Prints `line` and one line end to `out` with one write, then flushes `out`.
///
/// A reader that closed its end, as `head` does, is no error: the line then
/// goes nowhere.
///
/// # Errors
/// Gives an error for each other write error or flush error.
pub fn print_line<W: Write + ?Sized>(out: &mut W, line: &str) -> Result<()> {
    // One write for the full line, so the lines of two threads do not mix.
    let mut full = String::with_capacity(line.len().saturating_add(1));
    full.push_str(line);
    full.push('\n');
    match out.write_all(full.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            bail!("cannot print to the output: {e}")
        }
        _ => Ok(()),
    }
}

/// The name of the record of the inspector in the run folder.
pub const RECORD: &str = "inspector.jsonl";

/// Adds one line to the record in the run folder `dir`.
/// The line is one decision of the inspector about a stop of the step `step`.
///
/// # Errors
/// Gives an error if the supervisor cannot write the file.
pub fn decision(
    dir: &Path,
    step: &str,
    result: &str,
    cause: &str,
    proof: &str,
    line: &str,
) -> Result<()> {
    let text = json!({"time": now()?, "step": step, "result": result, "cause": cause, "proof": proof, "line": line});
    let path = dir.join(RECORD);
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    Ok(writeln!(file, "{text}")?)
}

/// The time of this moment in UTC, in the format of the log (RFC 3339).
///
/// # Errors
/// Gives an error if the time cannot be written.
pub fn now() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}
