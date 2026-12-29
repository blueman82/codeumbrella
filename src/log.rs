//! The log of a run: one line for each step that ended.

use crate::engine::Numbers;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::fmt::Display;
use std::io::{self, ErrorKind, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::{ffi::OsStr, fs, fs::OpenOptions, path::Path, time::Instant};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

/// The lock for each write of an event, and for each read and write of the
/// sign of the waits. The parts of a fan are threads of one command.
static WRITES: Mutex<()> = Mutex::new(());

/// Takes the lock `WRITES`. It protects no data, so a poisoned lock is good.
pub(crate) fn writes() -> MutexGuard<'static, ()> {
    WRITES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns `n` and the word, with an "s" if `n` is not 1.
#[must_use]
pub fn count(n: impl Display, word: &str) -> String {
    let n = n.to_string();
    let s = if n == "1" { "" } else { "s" };
    format!("{n} {word}{s}")
}

/// Adds `text` to the end of the file `path` with one write.
///
/// # Errors
/// Gives an error if it cannot open the file or write to it.
pub(crate) fn append(path: &Path, text: &str) -> Result<()> {
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    Ok(file.write_all(text.as_bytes())?)
}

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
    append(&dir.join("log.jsonl"), &format!("{line}\n"))?;
    let shown = format!("{step}  {}  {took} s", if ok { "good" } else { "BAD" });
    // `log.jsonl` keeps each step, so an error of this print does not stop the run.
    warn(&shown);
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
    let full = format!("{line}\n");
    match out.write_all(full.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            bail!("cannot print to the output: {e}")
        }
        _ => Ok(()),
    }
}

/// Prints `line` to stderr. It ignores a print error, so the caller goes on.
pub fn warn(line: &str) {
    print_line(&mut io::stderr(), line).ok();
}

/// The name of the record of the inspector in the run folder.
pub const RECORD: &str = "inspector.jsonl";

/// The four fields of a decision that came after the first six.
pub struct Extra<'a> {
    /// The wall that refused a start, or `none`.
    pub wall: &'a str,
    /// The time of the inspector worker, if the provider gives it.
    pub seconds: Option<f64>,
    /// The cost of the inspector worker, if the provider gives it.
    pub dollars: Option<f64>,
    /// The count of the starts by the inspector, after this decision.
    pub starts: u32,
}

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
    extra: &Extra,
) -> Result<()> {
    let text = json!({"time": now()?, "step": step, "result": result, "cause": cause, "proof": proof, "line": line,
        "wall": extra.wall, "seconds": extra.seconds, "dollars": extra.dollars, "starts": extra.starts});
    append(&dir.join(RECORD), &format!("{text}\n"))
}

/// The name of the event file in the run folder.
pub const EVENTS: &str = "events.jsonl";

/// Adds one event line to `events.jsonl` in the run folder `dir`. The line
/// has `seq`, `time`, `event` and each field of the object `fields`.
///
/// An event is data, not a wall. A read or a write error prints one line
/// to stderr. Then the caller goes on.
pub fn event(dir: &Path, event: &str, fields: Value) {
    let path = dir.join(EVENTS);
    if let Err(e) = add_event(&path, event, fields) {
        let shown = path.display();
        let note = format!("cannot write the event {event} into {shown}: {e:#}");
        warn(&note);
    }
}

/// Adds one event line to the file `path`. `seq` is the count of its lines plus one.
///
/// # Errors
/// Gives back each read error and each write error of the file.
pub fn add_event(path: &Path, event: &str, fields: Value) -> Result<()> {
    // The lock stays until the write ends, so no two events get the same `seq`.
    let _lock = writes();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let count = text.lines().count();
    let mut line = json!({"seq": count.saturating_add(1), "time": now()?, "event": event});
    if let (Some(map), Value::Object(more)) = (line.as_object_mut(), fields) {
        map.extend(more);
    }
    // A last line with no line end gets one, so two events do not share a line.
    let need_end = !text.is_empty() && !text.ends_with('\n');
    let start = if need_end { "\n" } else { "" };
    append(path, &format!("{start}{line}\n"))
}

/// The JSON value of the name of a queue file. This is the name as a
/// string, or null for a name that is not UTF-8.
#[must_use]
pub fn queue_name(name: &OsStr) -> Value {
    name.to_str().map_or(Value::Null, Value::from)
}

/// The time of this moment in UTC, in the format of the log (RFC 3339).
///
/// # Errors
/// Gives an error if the time cannot be written.
pub fn now() -> Result<String> {
    Ok(OffsetDateTime::now_utc().format(&Rfc3339)?)
}
