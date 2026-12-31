//! Tests of the thread count of the tests. `.cargo/config.toml` gives it to
//! each `cargo test`. A value from the shell wins.

#![deny(clippy::let_underscore_must_use)]

use std::path::Path;
use std::{env, fs};

/// The name of the value that the test runner reads.
const NAME: &str = "RUST_TEST_THREADS";

/// The full line. With no `force`, cargo keeps a value from the shell.
const LINE: &str = r#"RUST_TEST_THREADS = "12""#;

#[test]
fn the_settings_give_twelve_test_threads() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = fs::read_to_string(top.join(".cargo/config.toml"));
    let text = text.expect("read the settings of cargo");
    let mut part = "";
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            part = line;
        } else if line.starts_with(NAME) {
            found.push((part, line));
        }
    }
    assert_eq!(found, [("[env]", LINE)]);
}

/// The value can be different from 12, because a value from the shell wins.
#[test]
fn a_test_gets_the_thread_count() {
    let value = env::var(NAME).expect("no thread count from cargo");
    let count = value.parse::<usize>().expect("a number");
    assert!(count > 0, "{value}");
}
