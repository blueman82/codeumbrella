//! A paper that changes while a step waits for the load stops the run. A
//! simulated `sysctl` and `claude` do the work. No AI, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::Path;
use std::process::{Command, Stdio};
use std::{env, fs};

/// The step `one` writes the paper `spec` and does not wait.
const START: &str = "busy: {max_load: 7.5, max_wait_minutes: 10, no_wait: [copy, one]}
start: copy
steps:
  copy:
    type: command
    run:
      - [git, clone, --quiet, --no-hardlinks, ., '.codeumbrella/runs/{run}/work']
    next: one
  one:
    role: planner
    provider: claude
    model: m
    effort: low
    writes: [spec]
    next: two
";

const COMMAND: &str = "  two:
    type: command
    run:
      - [sh, -c, 'echo two >> ../started']
";

const FAN: &str = "  two:
    type: fan
    fan: [part]
  part:
    role: planner
    provider: claude
    model: m
    effort: low
";

/// It adds a line to the file `started` for each start of a worker.
const CLAUDE: &str = r#"#!/bin/sh
echo worker >> "$(dirname "$0")/../started"
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'
"#;

fn command(dir: &Path, program: &str) -> Command {
    let path = env::var("PATH").unwrap();
    let mut command = Command::new(program);
    command.current_dir(dir.join("project"));
    command.env("PATH", format!("{}:{path}", dir.join("bin").display()));
    command.env("HOME", dir.join("home"));
    command.env("XDG_CONFIG_HOME", dir.join("config"));
    command.env("TMPDIR", dir.join("tmp"));
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    command
}

/// Changes the paper while the step `two` waits. The run then stops, and
/// only the worker of the step `one` started.
fn a_changed_paper_stops_the_run(two: &str) {
    let dir = common::temp_folder("paper-wait");
    for name in ["bin", "tmp", "project"] {
        fs::create_dir_all(dir.join(name)).unwrap();
    }
    common::simulated_muninn(&dir.join("bin"));
    common::simulated_ps(&dir.join("bin"));
    common::put_tool(&dir.join("bin"), "claude", CLAUDE);
    let sysctl = "#!/bin/sh\nexec cat \"$(dirname \"$0\")/load\"\n";
    common::put_tool(&dir.join("bin"), "sysctl", sysctl);
    fs::write(dir.join("bin/load"), "{ 12.50 3.00 2.00 }\n").unwrap();
    let cu = env!("CARGO_BIN_EXE_codeumbrella");
    let good = |command: &mut Command| assert!(command.status().unwrap().success());
    good(command(&dir, cu).arg("init").stdout(Stdio::null()));
    let project = dir.join("project");
    let sheet = format!("{START}{two}");
    fs::write(project.join(".codeumbrella/graph.yaml"), sheet).unwrap();
    good(command(&dir, "git").args(["init", "--quiet"]));
    good(command(&dir, "git").args(["add", "-A"]));
    let commit = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-qm",
        "x",
    ];
    good(command(&dir, "git").args(commit));
    let words = ["--min-free-gb", "0", "run", "A.\nTest command: true"];
    let mut run = command(&dir, cu);
    run.args(words)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let run = run.spawn().unwrap();
    let runs = project.join(".codeumbrella/runs");
    let mut folder = None;
    common::wait_for(
        common::SILENCE,
        "the wait for the load",
        || 0,
        || {
            let mut found = fs::read_dir(&runs).into_iter().flatten().flatten();
            folder = found.next().map(|f| f.path());
            folder.as_ref().is_some_and(|f| {
                let events = fs::read_to_string(f.join("events.jsonl"));
                events.unwrap_or_default().contains("\"waits\"")
            })
        },
    );
    let folder = folder.unwrap();
    fs::write(folder.join("papers/spec/more.md"), "changed\n").unwrap();
    fs::write(dir.join("bin/load"), "{ 1.00 3.00 2.00 }\n").unwrap();
    let out = common::finish(run);
    let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    assert!(
        text.contains("the paper spec is not as its writer left it"),
        "{text}"
    );
    let started = fs::read_to_string(dir.join("started")).unwrap();
    assert_eq!(started, "worker\n", "{text}");
}

#[test]
fn a_command_step_checks_the_papers_after_its_wait() {
    a_changed_paper_stops_the_run(COMMAND);
}

#[test]
fn a_fan_part_checks_the_papers_after_its_wait() {
    a_changed_paper_stops_the_run(FAN);
}
