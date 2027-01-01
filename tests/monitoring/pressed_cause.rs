//! Tests of the limits of the cause that Hollis shows after a refused press.
//! The factory command is simulated. No AI and no network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// `shown` gives what Hollis shows of the output `text` of a command.
const START: &str = r"
import sys
sys.path.insert(0, sys.argv[1] + '/monitoring/hollis')
import act

shown = act.error_text
";

/// Two causes share one limit. The last paragraph stays complete.
const TWO_CAUSES: &str = r"
first, second = 'one ' * 50, 'two ' * 50
assert len(first) == len(second) == 200
text = f'Error: {first}Next: go.\n\n{second}Next: go.\n\nPress again.\n'
found = shown(text)
hint = ' Press again.'
assert found.endswith(hint), found
cause = found[:-len(hint)]
assert len(cause) <= 240, (len(cause), found)
assert cause.endswith('…'), found
assert cause.startswith('one one') and 'two two' in cause, found
";

/// An error with one paragraph shows its last line.
const ONE_PARAGRAPH: &str = r"
found = shown('Error: first line\nlast line\n')
assert found == 'last line', found
";

/// Runs a script with `python3`.
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &format!("{START}{script}")]);
    command.arg(root);
    match command.output() {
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

#[test]
fn two_long_causes_share_one_limit() {
    python(TWO_CAUSES);
}

#[test]
fn an_error_with_one_paragraph_of_two_lines_shows_its_last_line() {
    python(ONE_PARAGRAPH);
}
