//! Tests of the maximum time limit in the built-in builder settings. A child
//! test reads a settings text, so the test sees its error output. No Claude,
//! no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::claude::max_timeout;
use std::path::Path;
use std::process::Command;
use std::{env, fs, io, io::Write};

/// The value that gives the child test its settings text.
const TEXT: &str = "CU_MAX_TIMEOUT_TEXT";

/// The name of the time limit in the settings.
const NAME: &str = "BASH_MAX_TIMEOUT_MS";

/// The full text of the line before the cause.
const HEAD: &str = concat!(
    "The value BASH_MAX_TIMEOUT_MS of the built-in settings ",
    "(roles/builder.claude.json) is unreadable: ",
);

/// The full text of the line after the cause: the effect and the repair.
const MORE: &str = concat!(
    ". Two stops of a test command at the maximum time limit do not count ",
    "as a test run. Correct the file and build codeumbrella again, or ",
    "install it again.",
);

/// Reads the settings text in a child of `read`, and prints the result.
#[test]
fn limit_child() {
    let Ok(text) = env::var(TEXT) else {
        return;
    };
    let found = max_timeout(&text);
    writeln!(io::stdout(), "found: {found:?}").unwrap();
}

/// The output of the child for a settings text, and its error lines about
/// the time limit.
fn read(text: &str) -> (String, Vec<String>) {
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["max_timeout::limit_child", "--exact", "--nocapture"]);
    command.env(TEXT, text);
    let output = common::output(&mut command);
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    let errors = String::from_utf8_lossy(&output.stderr);
    let lines = errors.lines().filter(|l| l.contains(NAME));
    (said, lines.map(str::to_owned).collect())
}

/// The settings text with this JSON value as the time limit.
fn with_value(value: &str) -> String {
    format!(r#"{{"env":{{"{NAME}":{value}}}}}"#)
}

#[test]
fn unreadable_settings_give_one_line_with_cause_effect_and_repair() {
    for (text, cause) in [
        ("not json".to_owned(), "line 1 column 2"),
        (String::new(), "line 1 column 0"),
        ("{}".to_owned(), "null"),
        (with_value("1200000"), "1200000"),
        (with_value(r#""20 minutes""#), r#""20 minutes""#),
        (with_value(r#""-1""#), r#""-1""#),
    ] {
        let (said, lines) = read(&text);
        assert!(said.contains("found: None"), "{text}: {said}");
        assert_eq!(lines.len(), 1, "{text}: {lines:?}");
        let line = &lines[0];
        let end = line.strip_prefix(HEAD).expect(line);
        let found = end.strip_suffix(MORE).expect(line);
        assert!(found.contains(cause), "{text}: no {cause}: {line}");
    }
}

#[test]
fn the_settings_of_the_project_give_the_limit_and_no_line() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(top.join("roles/builder.claude.json"));
    let (said, lines) = read(&text.expect("read the builder settings"));
    assert!(said.contains("found: Some(1200000)"), "{said}");
    assert_eq!(lines, Vec::<String>::new());
}
