//! A test of the record of a press when Hollis starts the command with
//! options. No AI and no network.
//!
//! With no `python3`, the test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::io::{self, Write};
use std::process::Command;
use std::{env, fs};

/// Writes the record of a command that has an option before `answer`.
const SCRIPT: &str = r"
import sys
sys.path.insert(0, sys.argv[1] + '/monitoring/hollis')
import act
text = 'The person gave this yes. Keep the lint.'
args = ['--sheet', 'my.yaml', 'answer', 'run-1', 'approval', 'yes', text]
act.record_press(sys.argv[2], args)
";

#[test]
fn an_option_before_answer_does_not_change_the_record() {
    let project = common::temp_folder("pressed-options");
    let run = project.join(".codeumbrella/runs/run-1");
    fs::create_dir_all(&run).expect("make the run folder");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", SCRIPT]);
    command.arg(env!("CARGO_MANIFEST_DIR")).arg(&*project);
    match command.output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            writeln!(io::stderr(), "skipped: no python3: {e}").ok();
            return;
        }
        Err(e) => panic!("no python3: {e}"),
    }
    let record = fs::read_to_string(run.join("pressed.jsonl")).expect("a record");
    let found: serde_json::Value = serde_json::from_str(&record).expect("one line");
    let want = serde_json::json!({
        "step": "approval",
        "answer": "yes",
        "text": "The person gave this yes. Keep the lint.",
    });
    assert_eq!(found, want);
}
