//! A lesson test: `last_name` of `monitoring/hollis/queue_names.py` compares
//! the time of a name with the time of this moment to the millisecond.
//!
//! With no `python3`, the test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use std::env;
use std::io::{self, Write};
use std::process::Command;

/// The last name has the millisecond of this moment, and a later short name.
const SAME_MILLISECOND: &str = r"
import sys
from datetime import datetime, timezone
sys.path.insert(0, sys.argv[1] + '/monitoring/hollis')
import queue_names
now = datetime(2026, 1, 1, 0, 0, 0, 500, tzinfo=timezone.utc)
name = queue_names.last_name(['20260101-000000-000-z.txt'], 'b', now)
assert name == '20260101-000000-001-b.txt', name
";

#[test]
fn a_name_of_the_same_millisecond_gets_the_next_millisecond() {
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", SAME_MILLISECOND]);
    match command.arg(env!("CARGO_MANIFEST_DIR")).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            writeln!(io::stderr(), "skipped: no python3: {e}").ok();
        }
        Err(e) => panic!("no python3: {e}"),
    }
}
