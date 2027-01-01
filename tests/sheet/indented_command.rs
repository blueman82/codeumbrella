//! Tests that the two goal steps refuse an indented line `Test command:`, and
//! that its command does not run. They run the commands of the default sheet.
//! No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::process::Command;

/// The id of the run.
const ID: &str = "run-1";

/// A task whose indented line would make the file `made`.
const TASK: &str = "Do a.\nPurpose: a.\nFiles: a.rs\n  Test command: touch made\n";

#[test]
fn each_goal_step_refuses_an_indented_command_and_does_not_run_it() {
    let graph = common::default_sheet();
    for (name, code) in [("sequence_tasks", 3), ("queue_tasks", 1)] {
        let dir = common::temp_folder("indented-command");
        let run = dir.join(".codeumbrella/runs").join(ID);
        fs::create_dir_all(run.join("papers/tasks")).unwrap();
        let summary = format!("Task file: a.txt\n{TASK}");
        let state = serde_json::json!({
            "task": "A goal",
            "results": {"propose_tasks": {"summary": summary}},
        });
        fs::write(run.join("state.json"), state.to_string()).unwrap();
        let file = format!("papers/tasks/{ID}-01-a.txt");
        fs::write(run.join(file), TASK).unwrap();
        let words = &graph.step(name).unwrap().run[0];
        let words: Vec<String> = words.iter().map(|w| w.replace("{run}", ID)).collect();
        let mut command = Command::new(&words[0]);
        command.args(&words[1..]).current_dir(&*dir);
        let out = common::output(&mut command);
        let error = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{name}: {error}");
        let want = "has a space or a tab before `Test command:`";
        assert!(error.contains(want), "{name}: {error}");
        assert!(!dir.join("made").exists(), "{name}");
        assert!(!dir.join(".codeumbrella/queue").exists(), "{name}");
    }
}
