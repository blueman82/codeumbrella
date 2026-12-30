//! A test that the Hollis test starts only its simulated `claude`. It puts a
//! different `claude` first on the `PATH`, which records each start.
//! No worker, no AI and no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::io::{self, Write};
use std::process::Command;
use std::time::Duration;
use std::{env, fs};

/// The Hollis test that shows a permission question.
const HOLLIS: &str = "hollis::only_the_page_of_the_person_gets_the_facts_and_a_card";

/// The value that gives the different `claude` its record.
const CALLS: &str = "CU_OTHER_CLAUDE";

/// The different `claude`. Each start adds one line to the record.
const OTHER: &str = r#"#!/bin/sh
echo start >> "$CU_OTHER_CLAUDE"
"#;

/// The Hollis test prints nothing while it works, so its limit is long.
const LIMIT: Duration = Duration::from_mins(10);

#[test]
fn the_hollis_test_starts_no_other_claude() {
    let dir = common::temp_folder("other-claude");
    let calls = dir.join("calls");
    let tool = common::put_tool(&dir, "claude", OTHER);
    // This first start shows that the record works.
    let status = Command::new(&tool).env(CALLS, &calls).status();
    assert!(status.expect("start the command").success());
    let first = fs::read_to_string(&calls).expect("read the record");
    assert_eq!(first, "start\n", "the record does not work");

    let before = env::var("PATH").expect("read PATH");
    let mut command = Command::new(env::current_exe().expect("own path"));
    command.args([HOLLIS, "--exact", "--show-output"]);
    command.env(CALLS, &calls);
    command.env("PATH", format!("{}:{before}", dir.path().display()));
    let found = common::output_in(&mut command, LIMIT);
    let found = found.expect("the Hollis test did not end");
    let out = String::from_utf8_lossy(&found.stdout);
    assert!(found.status.success(), "{out}");
    assert!(out.contains("1 passed"), "no Hollis test ran: {out}");
    let all = fs::read_to_string(&calls).expect("read the record");
    assert_eq!(all, first, "the Hollis test started a different claude");
    // The test tool hides the output of a good test, but not a direct write.
    if let Some(cause) = out.lines().find_map(|line| line.strip_prefix("skipped: ")) {
        let name = "the_hollis_test_starts_no_other_claude";
        writeln!(io::stderr(), "skipped: {name} shows nothing: {cause}").expect("write the line");
    }
}
