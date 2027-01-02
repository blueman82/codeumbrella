//! Tests of the walls: each one becomes bad if a safety setting or a safety
//! check goes. They read the settings as data, and they start the real command
//! with a simulated `claude` and `codex`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::{Graph, Kind};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::{env, fs};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn json(rel: &str) -> Value {
    serde_json::from_str(&text(rel)).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

fn list(value: &Value) -> Vec<&str> {
    let items = value.as_array().expect("a list");
    items.iter().map(|v| v.as_str().expect("text")).collect()
}

#[test]
fn the_builder_and_the_checker_run_in_the_claude_sandbox_with_the_locks() {
    for role in ["builder", "checker", "simplifier", "learner"] {
        let file = json(&format!("roles/{role}.claude.json"));
        let sandbox = &file["sandbox"];
        assert_eq!(sandbox["enabled"], true, "{role}");
        assert_eq!(sandbox["allowUnsandboxedCommands"], false, "{role}");
        assert_eq!(sandbox["failIfUnavailable"], true, "{role}");
        let network = sandbox["network"].as_object().expect("network");
        assert_eq!(network.keys().collect::<Vec<_>>(), ["allowLocalBinding"]);
        let deny = list(&file["permissions"]["deny"]);
        for lock in [".codeumbrella/**", ".claude/**", ".github/**"] {
            assert!(deny.contains(&format!("Edit({lock})").as_str()), "{role}");
        }
        for lock in ["hooks/**", "config", "commondir", "config.worktree"] {
            assert!(
                deny.contains(&format!("Edit(.git/{lock})").as_str()),
                "{role}"
            );
        }
        assert_eq!(
            list(&sandbox["filesystem"]["denyRead"]),
            DENY_READ,
            "{role}"
        );
    }
}

/// The folders and files that hold keys of the person.
const KEYS: [&str; 5] = [
    "~/.ssh",
    "~/.config/gh",
    "~/.netrc",
    "~/.git-credentials",
    "~/Library/Keychains",
];

/// The keys of the person, and then the folders of the password file
/// and the database of the metrics. Then the folders of the browsers:
/// a browser keeps the key of Hollis, and that key gives the answers
/// of the person.
const DENY_READ: [&str; 18] = [
    "~/.ssh",
    "~/.config/gh",
    "~/.netrc",
    "~/.git-credentials",
    "~/Library/Keychains",
    "~/.config/codeumbrella",
    "~/.local/share/codeumbrella",
    "~/Library/Safari",
    "~/Library/Containers/com.apple.Safari",
    "~/Library/Application Support/Google",
    "~/Library/Application Support/Chromium",
    "~/Library/Application Support/Firefox",
    "~/Library/Application Support/Microsoft Edge",
    "~/Library/Application Support/BraveSoftware",
    "~/Library/Application Support/Arc",
    "~/Library/Application Support/Vivaldi",
    "~/Library/Application Support/com.operasoftware.Opera",
    "~/Library/Application Support/Claude",
];

#[test]
fn no_claude_role_runs_hooks_uses_the_web_or_reads_the_keys_of_the_person() {
    for role in [
        "planner",
        "builder",
        "checker",
        "safety",
        "attacker",
        "reviewer",
        "security",
        "simplifier",
        "user",
        "learner",
        "writer",
        "task_planner",
    ] {
        let file = json(&format!("roles/{role}.claude.json"));
        assert_eq!(file["disableAllHooks"], true, "{role}");
        let deny = list(&file["permissions"]["deny"]);
        for rule in ["WebFetch", "WebSearch"] {
            assert!(deny.contains(&rule), "{role} {rule}");
        }
        for key in KEYS {
            let folder = deny.contains(&format!("Read({key}/**)").as_str());
            let file = deny.contains(&format!("Read({key})").as_str());
            assert!(folder || file, "{role} {key}");
        }
    }
    let planner = json("roles/planner.claude.json");
    assert!(list(&planner["permissions"]["deny"]).contains(&"Bash"));
}

#[test]
fn no_role_can_read_a_private_folder_or_a_browser() {
    let mut files = 0;
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/roles")).expect("roles") {
        let name = entry
            .expect("a file")
            .file_name()
            .into_string()
            .expect("a name");
        let path = format!("roles/{name}");
        if name.ends_with(".claude.json") {
            let file = json(&path);
            let deny = list(&file["permissions"]["deny"]);
            for place in DENY_READ {
                let folder = deny.contains(&format!("Read({place}/**)").as_str());
                assert!(
                    folder || deny.contains(&format!("Read({place})").as_str()),
                    "{name} {place}"
                );
            }
        } else if name.ends_with(".codex.txt") {
            let file = text(&path);
            for place in DENY_READ {
                let lock = format!("\"{}\"=\"deny\"", place.replace('~', "{home}"));
                assert!(file.contains(&lock), "{name} {lock}");
            }
        } else {
            continue;
        }
        files += 1;
    }
    assert_eq!(files, 28, "each role has two settings files");
}

#[test]
fn the_claude_planner_has_no_shell_and_writes_only_the_papers_of_its_run() {
    let file = json("roles/planner.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    let papers = "Edit(/{project}/.codeumbrella/runs/{run}/papers";
    assert_eq!(
        allow,
        [
            "Read",
            "Glob",
            "Grep",
            &format!("{papers}/spec/**)"),
            &format!("{papers}/tests/**)"),
            &format!("{papers}/pr/**)")
        ]
    );
}

#[test]
fn the_task_planner_only_reads_like_the_inspector() {
    for end in ["claude.json", "codex.txt"] {
        let found = text(&format!("roles/task_planner.{end}"));
        assert_eq!(found, text(&format!("roles/inspector.{end}")), "{end}");
    }
    let file = json("roles/task_planner.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    assert_eq!(allow, ["Read(/{project}/**)"]);
    let deny = list(&file["permissions"]["deny"]);
    for tool in ["Bash", "Edit", "Write"] {
        assert!(deny.contains(&tool), "{tool}: {deny:?}");
    }
    let codex = text("roles/task_planner.codex.txt");
    assert!(codex.starts_with("{extends=\":read-only\""), "{codex}");
    assert!(!codex.contains("\"write\""), "{codex}");
}

#[test]
fn each_codex_role_has_its_sandbox_and_its_locks() {
    let planner = text("roles/planner.codex.txt");
    assert!(planner.starts_with("{extends=\":read-only\""), "{planner}");
    assert!(planner.contains("runs/{run}/papers/spec\"=\"write\""));
    for role in ["builder", "checker", "simplifier", "learner"] {
        let file = text(&format!("roles/{role}.codex.txt"));
        assert!(file.starts_with("{extends=\":workspace\""), "{file}");
        assert!(file.contains("mode=\"limited\""), "{file}");
        for lock in [
            ".codeumbrella",
            ".claude",
            ".github",
            ".git/hooks",
            ".git/config",
            ".git/commondir",
            ".git/config.worktree",
        ] {
            assert!(
                file.contains(&format!("\"{lock}\"=\"read\"")),
                "{role} {lock}"
            );
        }
    }
    for role in [
        "planner",
        "builder",
        "checker",
        "safety",
        "attacker",
        "reviewer",
        "security",
        "simplifier",
        "user",
        "learner",
        "writer",
        "task_planner",
    ] {
        let file = text(&format!("roles/{role}.codex.txt"));
        assert!(!file.contains("danger"));
        // No Codex role can read the folders that hold keys of the person.
        for key in KEYS {
            let lock = format!("\"{}\"=\"deny\"", key.replace('~', "{home}"));
            assert!(file.contains(&lock), "{role} {lock}");
        }
    }
}

#[test]
fn only_the_approval_of_the_person_goes_to_the_merge() {
    let graph = common::default_sheet();
    let merge = graph.step("merge").unwrap();
    let git_dir = "GIT_DIR=.codeumbrella/runs/{run}/clean/.git";
    assert!(merge.run.iter().all(|c| c[..2] == ["env", git_dir]));
    let lines: Vec<String> = merge.run.iter().map(|c| c.join(" ")).collect();
    let said = lines.join("\n");
    // The merge gives GitHub the commit of the file `pushed`.
    for part in ["gh pr merge", "--squash", "--match-head-commit", "/pushed"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    for part in ["--admin", "--auto", "--force"] {
        assert!(!said.contains(part), "{part}: {said}");
    }
    assert_eq!(merge.next.as_deref(), Some("wait_for_merge"));
    assert_eq!(merge.on_bad.as_deref(), Some("same_master"));
    // Only one exit code goes to `same_master`. Each other error is a stop.
    assert!(merge.on_bad_exit.is_some());
    // The short path after a clean merge of master starts at `same_master`.
    // So only a yes of the person starts it. Its last step goes to `merge`.
    let short = ["join_master", "check_joined", "wait_for_joined_checks"];
    for (name, step) in &graph.steps {
        let goes = |to: &str| [&step.next, &step.on_bad].contains(&&Some(to.to_owned()));
        let into = ["same_master", short[2]].contains(&name.as_str());
        assert_eq!(goes("merge"), into, "{name}");
        let from = ["approval", "merge"].contains(&name.as_str());
        assert_eq!(goes("same_master"), from, "{name}");
        assert_eq!(goes(short[0]), name == "same_master", "{name}");
        assert_eq!(goes(short[1]), name == short[0], "{name}");
        assert_eq!(goes(short[2]), name == short[1], "{name}");
    }
    assert_eq!(graph.step("approval").unwrap().kind, Kind::Person);
    assert_ne!(graph.start, "merge");
    assert!(!short.contains(&graph.start.as_str()), "{}", graph.start);
}

#[test]
fn only_the_step_save_lessons_writes_the_lessons_file_of_the_project() {
    let graph = common::default_sheet();
    for (name, step) in &graph.steps {
        let mut words = step.run.iter().flatten();
        let names = words.any(|w| w.contains(".codeumbrella/lessons.md"));
        let writers = ["copy", "save_lessons", "tidy_lessons"];
        assert_eq!(names, writers.contains(&name.as_str()), "{name}");
    }
    // The learner writes only in its work copy and in the paper `lessons`.
    let file = json("roles/learner.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    let edits = allow.iter().filter(|a| a.starts_with("Edit"));
    let edits: Vec<&str> = edits.copied().collect();
    let work = "Edit(/{project}/.codeumbrella/runs/{run}/work/**)";
    let paper = "Edit(/{project}/.codeumbrella/runs/{run}/papers/lessons/**)";
    let follow = "Edit(/{project}/.codeumbrella/runs/{run}/papers/follow_ups/**)";
    assert_eq!(edits, [work, paper, follow]);
}

#[test]
fn the_push_sends_only_the_checked_commit_to_the_branch_of_the_run() {
    let graph = common::default_sheet();
    let clean = ".codeumbrella/runs/{run}/clean";
    let name = "refs/heads/codeumbrella/{run}";
    let both = format!("{name}:{name}");
    let push = &graph.step("push").unwrap().run;
    assert_eq!(
        push[1],
        [
            "git",
            "-C",
            clean,
            "push",
            "--quiet",
            "--no-follow-tags",
            "origin",
            &both
        ]
    );
    // The first command examines the commit. The third command writes the
    // commit of the clean copy into `pushed`.
    assert_eq!(push.len(), 3, "{push:?}");
    let last = push[2].join(" ");
    for part in [clean, name, "/pushed"] {
        assert!(last.contains(part), "{part}: {last}");
    }
    for text in [push[0].join(" "), last] {
        let again = text.split_whitespace().any(|w| w == "push");
        assert!(!again, "a second push: {text}");
    }
    // The step before gets GitHub and the run branch into the clean copy, then compares.
    let guard = &graph.step("no_locked_files").unwrap().run;
    assert_eq!(guard.len(), 6);
    assert!(guard[1..].iter().all(|c| c[..3] == ["git", "-C", clean]));
    // The second refspec gets the trial branch of a goal.
    let trial = "remote.origin.fetch=+refs/heads/codeumbrella/*:refs/remotes/origin/codeumbrella/*";
    assert_eq!(
        guard[2][3..],
        [
            "-c",
            trial,
            "fetch",
            "--quiet",
            "--recurse-submodules=no",
            "origin"
        ]
    );
    assert_eq!(guard[4].last().unwrap(), &format!("+{both}"));
    assert_eq!(
        guard[5][3..].join(" "),
        format!(
            "--no-replace-objects diff --quiet --no-ext-diff --no-textconv \
             refs/remotes/origin/HEAD...{name} -- \
             :(icase).github :(icase).claude :(icase).codeumbrella"
        )
    );
    // No command of the sheet uses a word that goes around a check.
    let words = graph.steps.values().flat_map(|s| s.run.iter().flatten());
    for word in words {
        assert!(!["--force", "-f", "--admin", "--no-verify"].contains(&word.as_str()));
    }
}

/// A new project with the factory files, and a folder for simulated tools.
fn project() -> common::TempDir {
    let dir = common::temp_folder("walls");
    fs::create_dir_all(dir.join("bin")).unwrap();
    assert!(cu(&dir, &["init"]).status.success());
    // The first step `copy` clones the project, so it must be a git repo.
    for args in [
        &["init", "--quiet"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "--quiet",
            "-m",
            "x",
        ],
    ] {
        let status = Command::new("git").args(args).current_dir(&dir).status();
        assert!(status.unwrap().success());
    }
    dir
}

/// Writes a simulated tool: a shell script in the `bin` folder of the project.
fn tool(dir: &Path, name: &str, script: &str) {
    let text = format!("#!/bin/sh\n{script}\n");
    common::put_tool(&dir.join("bin"), name, &text);
}

/// Starts the real command with the simulated tools first on the PATH.
fn cu(dir: &Path, args: &[&str]) -> Output {
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        env::var("PATH").unwrap()
    );
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .env("CU_DATA", &tools)
        .env("GH_TOKEN", "a-secret")
        .env("GITHUB_TOKEN", "a-secret")
        .output()
        .expect("start codeumbrella")
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// The id of the run that an output names.
fn id(o: &Output) -> String {
    let all = out(o);
    let line = all
        .lines()
        .find(|l| l.starts_with("Run:      "))
        .expect("a run");
    line["Run:      ".len()..].to_owned()
}

/// A simulated `claude` that records what it got and gives a good result.
const GOOD_CLAUDE: &str = r#"env > "$CU_DATA/env.txt"
for a in "$@"; do echo "$a"; done > "$CU_DATA/args.txt"
p=""; for a in "$@"; do [ "$p" = "--settings" ] && [ ! -f "$CU_DATA/settings.json" ] && case "$a" in *papers/spec*) true;; *) false;; esac && printf '%s' "$a" > "$CU_DATA/settings.json"; p="$a"; done
echo '{"type":"result","is_error":false,"result":"","structured_output":{"ok":true,"summary":"done"}}'"#;

#[test]
fn a_claude_worker_gets_its_settings_and_no_github_token() {
    let dir = project();
    tool(&dir, "claude", GOOD_CLAUDE);
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Waiting"), "{}", out(&run));
    let args = fs::read_to_string(dir.join("bin/args.txt")).unwrap();
    let lines: Vec<&str> = args.lines().collect();
    let at = |word: &str| lines.iter().position(|l| *l == word).expect(word);
    assert_eq!(lines[at("--permission-mode") + 1], "dontAsk");
    assert_eq!(
        lines[at("--setting-sources") + 1],
        "",
        "project settings load"
    );
    at("--strict-mcp-config");
    let settings = fs::read_to_string(dir.join("bin/settings.json")).unwrap();
    let settings: Value = serde_json::from_str(&settings).unwrap();
    let allow = list(&settings["permissions"]["allow"]);
    assert!(allow[3].contains(&format!("runs/{}/papers/spec", id(&run))));
    let env = fs::read_to_string(dir.join("bin/env.txt")).unwrap();
    assert!(!env.contains("a-secret"), "the worker got a GitHub token");
}

#[test]
fn a_claude_role_with_no_settings_file_does_not_start() {
    let dir = project();
    tool(&dir, "claude", GOOD_CLAUDE);
    // The inspector looks at the stop, so its settings file goes too.
    for role in ["checker", "planner", "inspector"] {
        let file = format!(".codeumbrella/roles/{role}.claude.json");
        fs::remove_file(dir.join(file)).unwrap();
    }
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Stopped"), "{}", out(&run));
    assert!(out(&run).contains("cannot read the settings"));
    assert!(!dir.join("bin/args.txt").exists(), "the worker started");
}

#[test]
fn a_worker_that_ends_with_an_error_code_is_not_good() {
    let dir = project();
    tool(&dir, "claude", &format!("{GOOD_CLAUDE}\nexit 3"));
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Stopped"), "{}", out(&run));
    // This simulated codex writes a good result, and then ends with an error code.
    // A new project gives the run its own id: two runs in one second would share an id.
    let dir = project();
    let codex = r#"while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"done"}' > "$2"
exit 3"#;
    tool(&dir, "codex", codex);
    common::override_provider(&dir, "codex");
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Stopped"), "{}", out(&run));
}

#[test]
fn a_codex_try_cannot_use_the_result_of_a_try_before() {
    let dir = project();
    // The first six calls write a result: test_before, plan, the two attackers, their check and
    // the fresh attacker. Each call after that writes nothing. `mkdir` counts also the calls that start at the same time.
    tool(
        &dir,
        "codex",
        r#"env > "$CU_DATA/env.txt"
for a in "$@"; do echo "$a"; done > "$CU_DATA/args.txt"
mkdir "$CU_DATA/1" 2>/dev/null || mkdir "$CU_DATA/2" 2>/dev/null || mkdir "$CU_DATA/3" 2>/dev/null || mkdir "$CU_DATA/4" 2>/dev/null || mkdir "$CU_DATA/5" 2>/dev/null || mkdir "$CU_DATA/6" 2>/dev/null || exit 0
while [ "$1" != "--output-last-message" ]; do shift; done
echo '{"ok":true,"summary":"try 1"}' > "$2""#,
    );
    common::override_provider(&dir, "codex");
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    assert!(out(&run).contains("Status:   Waiting"), "{}", out(&run));
    let args = fs::read_to_string(dir.join("bin/args.txt")).unwrap();
    // A Codex worker gets no GitHub token of the person.
    let env = fs::read_to_string(dir.join("bin/env.txt")).unwrap();
    assert!(!env.contains("a-secret"), "{env}");
    assert!(args.contains("--enable\nnetwork_proxy\n"), "{args}");
    assert!(
        args.contains("permissions.role={extends=\":read-only\""),
        "{args}"
    );
    assert!(
        !args.contains("{home}") && !args.contains("{run}"),
        "{args}"
    );
    assert!(
        !fs::read_to_string(dir.join("bin/env.txt"))
            .unwrap()
            .contains("a-secret")
    );
    let no = cu(&dir, &["answer", &id(&run), "look_at_tests", "no"]);
    assert!(out(&no).contains("Status:   Stopped"), "{}", out(&no));
    assert!(out(&no).contains("codex gave no result"), "{}", out(&no));
}

#[test]
fn an_answer_is_only_for_the_step_that_it_names() {
    let dir = project();
    tool(&dir, "claude", GOOD_CLAUDE);
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let id = id(&run);
    // A yes for the PR does not answer the question about the tests.
    let yes = cu(&dir, &["answer", &id, "approval", "yes"]);
    assert!(!yes.status.success());
    assert!(
        out(&yes).contains("the run is at look_at_tests"),
        "{}",
        out(&yes)
    );
    let status = cu(&dir, &["status", &id]);
    assert!(
        out(&status).contains("Status:   Waiting"),
        "{}",
        out(&status)
    );
}

#[test]
fn a_second_command_cannot_work_on_a_run_that_has_a_lock() {
    let dir = project();
    tool(&dir, "claude", GOOD_CLAUDE);
    let run = cu(&dir, &["--min-free-gb", "0", "run", "a task"]);
    let folder = dir.join(".codeumbrella/runs").join(id(&run));
    assert!(
        !folder.join("lock").exists(),
        "the lock stayed after the run"
    );
    fs::write(folder.join("lock"), "").unwrap();
    fs::remove_file(dir.join("bin/args.txt")).unwrap();
    let again = cu(&dir, &["answer", &id(&run), "look_at_tests", "yes"]);
    assert!(!again.status.success());
    assert!(out(&again).contains("a different command works on this run"));
    // The refused command did not write its answer into the notebook.
    let notebook = fs::read_to_string(folder.join("state.json")).unwrap();
    let notebook: Value = serde_json::from_str(&notebook).unwrap();
    assert!(notebook["answer"].is_null(), "{notebook}");
    assert!(!dir.join("bin/args.txt").exists(), "a worker started");
}

/// A sheet with one worker step, and `lines` added to that step.
fn sheet_error(lines: &str) -> String {
    let text = format!(
        "start: a\nsteps:\n  a:\n    role: planner\n    provider: claude\n    model: m\n    effort: low\n{lines}"
    );
    let graph: Graph = yaml_serde::from_str(&text).unwrap();
    let error = graph.check(&root().join("roles")).unwrap_err();
    format!("{error:#}")
}

#[test]
fn the_sheet_check_refuses_a_maximum_of_0_and_a_name_that_is_a_path() {
    assert!(sheet_error("    max_tries: 0\n").contains("max_tries must be 1 or more"));
    for name in ["../../outside", "/tmp/outside", ".hidden", "a/b"] {
        let error = sheet_error(&format!("    writes: [\"{name}\"]\n"));
        assert!(error.contains("must not have a `/`"), "{name}: {error}");
        let error = sheet_error(&format!("    reads: [\"{name}\"]\n"));
        assert!(error.contains("must not have a `/`"), "{name}: {error}");
    }
    let text = "start: a\nsteps:\n  a:\n    type: command\n    run: [[]]\n";
    let graph: Graph = yaml_serde::from_str(text).unwrap();
    assert!(graph.check(&root().join("roles")).is_err());
}

#[test]
fn a_codex_worker_does_not_start_with_no_home_folder() {
    let dir = project();
    tool(&dir, "codex", "touch \"$CU_DATA/started\"");
    common::override_provider(&dir, "codex");
    // With no home folder, the read locks for the keys point at no folder.
    let tools = dir.join("bin");
    fs::create_dir_all(&tools).unwrap();
    common::simulated_muninn(&tools);
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        env::var("PATH").unwrap()
    );
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    command.args(["--min-free-gb", "0", "run", "a task"]);
    command
        .current_dir(&dir)
        .env("PATH", path)
        .env("CU_DATA", &tools)
        .env_remove("HOME");
    let run = command.output().unwrap();
    assert!(out(&run).contains("HOME is not set"), "{}", out(&run));
    assert!(!dir.join("bin/started").exists(), "the worker started");
}

#[test]
fn the_safety_checker_the_reviewer_and_the_security_checker_cannot_write_a_file() {
    for role in ["safety", "reviewer", "security"] {
        let file = json(&format!("roles/{role}.claude.json"));
        let allow = list(&file["permissions"]["allow"]);
        assert_eq!(allow, ["Read", "Glob", "Grep", "Bash"], "{role}");
        assert!(!allow.iter().any(|a| a.starts_with("Edit")), "{role}");
        assert!(!allow.contains(&"Write"), "{role}");
        let deny = list(&file["permissions"]["deny"]);
        assert!(deny.contains(&"Edit(/{project}/**)"), "{role} {deny:?}");
        let sandbox = &file["sandbox"];
        assert_eq!(sandbox["enabled"], true, "{role}");
        assert_eq!(sandbox["allowUnsandboxedCommands"], false, "{role}");
        assert_eq!(sandbox["failIfUnavailable"], true, "{role}");
        let network = sandbox["network"].as_object().expect("network");
        assert_eq!(network.keys().collect::<Vec<_>>(), ["allowLocalBinding"]);
        assert_eq!(
            list(&sandbox["filesystem"]["denyRead"]),
            DENY_READ,
            "{role}"
        );
        let codex = text(&format!("roles/{role}.codex.txt"));
        assert!(codex.starts_with("{extends=\":read-only\""), "{codex}");
        assert!(!codex.contains("\"write\""), "{codex}");
    }
}

#[test]
fn the_simplifier_writes_only_in_the_work_copy_like_the_builder() {
    let builder = text("roles/builder.claude.json");
    assert_eq!(text("roles/simplifier.claude.json"), builder);
    assert_eq!(
        text("roles/simplifier.codex.txt"),
        text("roles/builder.codex.txt")
    );
    let file = json("roles/simplifier.claude.json");
    let allow = list(&file["permissions"]["allow"]);
    let work = "Edit(/{project}/.codeumbrella/runs/{run}/work/**)";
    assert!(allow.contains(&work), "{allow:?}");
    let edits = allow.iter().filter(|a| a.starts_with("Edit")).count();
    assert_eq!(edits, 1, "{allow:?}");
    let deny = list(&file["permissions"]["deny"]);
    assert!(deny.contains(&"Bash(git push *)"), "{deny:?}");
}

#[test]
fn the_check_of_the_default_sheet_is_a_fan_with_four_checkers() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
    assert_eq!(check.kind, Kind::Fan);
    assert_eq!(
        check.fan,
        [
            "check_safety",
            "check_review",
            "check_security",
            "check_use"
        ]
    );
    assert_eq!(check.on_bad.as_deref(), Some("repair"));
    let tests = graph.step("run_tests").unwrap();
    assert_eq!(tests.kind, Kind::Fan);
    assert_eq!(tests.fan, ["check_tests"]);
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    let role = |name| graph.step(name).unwrap().role.clone().unwrap();
    assert_eq!(role("check_tests"), "checker");
    assert_eq!(role("check_safety"), "safety");
    assert_eq!(role("check_review"), "reviewer");
    assert_eq!(role("check_security"), "security");
    assert_eq!(role("check_use"), "user");
}

// ---------------------------------------------------------------------
// The work copy of a goal
// ---------------------------------------------------------------------

/// The trial branch of the goal `run-1`.
const TRIAL: &str = "codeumbrella/run-1";

/// Sets a name and an email for git, and no settings of the computer.
fn git_values(command: &mut Command) {
    command.env("GIT_CONFIG_GLOBAL", "/dev/null");
    command.env("GIT_CONFIG_SYSTEM", "/dev/null");
    for who in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{who}_NAME"), "t");
        command.env(format!("GIT_{who}_EMAIL"), "t@t");
    }
}

/// Runs a good `git` command in `dir`. Gives its output.
fn git(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    git_values(command.arg("-C").arg(dir).args(args));
    let done = common::output(&mut command);
    assert!(done.status.success(), "git {args:?}: {}", out(&done));
    String::from_utf8_lossy(&done.stdout).trim().to_owned()
}

/// Adds a file to the repo `dir` and commits it.
fn commit(dir: &Path, name: &str) {
    fs::write(dir.join(name), format!("{name}\n")).unwrap();
    git(dir, &["add", name]);
    git(dir, &["commit", "--quiet", "-m", name]);
}

/// Runs the first command of a step for the goal `run-1`. It must be good.
fn goal_step(dir: &Path, name: &str) {
    let graph = common::default_sheet();
    let words = graph.step(name).unwrap().run[0].iter();
    let words: Vec<String> = words.map(|w| w.replace("{run}", "run-1")).collect();
    let mut command = Command::new(&words[0]);
    command.args(&words[1..]).current_dir(dir);
    git_values(&mut command);
    let done = common::output(&mut command);
    assert!(done.status.success(), "{name}: {}", out(&done));
}

/// A project with a bare `origin` and the trial branch of the goal `run-1`.
fn goal_project() -> common::TempDir {
    let dir = common::temp_folder("goal-walls");
    let branch = "--initial-branch=master";
    git(&dir, &["init", "--quiet", "--bare", branch, "origin.git"]);
    git(&dir, &["init", "--quiet", branch]);
    let origin = dir.join("origin.git").display().to_string();
    git(&dir, &["remote", "add", "origin", &origin]);
    commit(&dir, "first.txt");
    git(&dir, &["push", "--quiet", "origin", "master"]);
    let run = dir.join(".codeumbrella/runs/run-1");
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("state.json"), r#"{"task": "Make it."}"#).unwrap();
    goal_step(&dir, "open_trial");
    dir
}

/// A replace ref in the git folder of the work copy changes what a commit
/// holds. A worker can write one for a commit that the copy does not have yet.
#[test]
fn a_replace_ref_of_a_worker_does_not_get_into_the_trial_branch() {
    let dir = goal_project();
    goal_step(&dir, "copy_trial");
    let work = dir.join(".codeumbrella/runs/run-1/work");
    commit(&work, "own.txt");
    // The trial branch and the default branch each get a new commit.
    git(&dir, &["checkout", "--quiet", "-b", "part"]);
    commit(&dir, "part.txt");
    let part = git(&dir, &["rev-parse", "HEAD"]);
    let to = format!("part:refs/heads/{TRIAL}");
    git(&dir, &["push", "--quiet", "origin", &to]);
    git(&dir, &["checkout", "--quiet", "master"]);
    commit(&dir, "new.txt");
    git(&dir, &["push", "--quiet", "origin", "master"]);
    let name = format!("refs/replace/{part}");
    git(&work, &["update-ref", &name, "HEAD"]);
    goal_step(&dir, "copy_trial");
    let args = ["ls-tree", "--name-only", TRIAL];
    let files = git(&dir.join("origin.git"), &args);
    assert_eq!(files, "first.txt\nnew.txt\npart.txt");
}

/// A worker can write the config of a git folder in the work copy. A step with
/// no sandbox must not start a filter of that config.
#[test]
fn a_filter_of_a_nested_git_folder_does_not_start_before_the_pr_of_a_goal() {
    let dir = goal_project();
    git(&dir, &["checkout", "--quiet", "-b", "part"]);
    let link = format!("160000,{},sub", git(&dir, &["rev-parse", "HEAD"]));
    git(&dir, &["update-index", "--add", "--cacheinfo", &link]);
    git(&dir, &["commit", "--quiet", "-m", "sub"]);
    let to = format!("part:refs/heads/{TRIAL}");
    git(&dir, &["push", "--quiet", "origin", &to]);
    goal_step(&dir, "copy_trial");
    let sub = dir.join(".codeumbrella/runs/run-1/work/sub");
    git(&sub, &["init", "--quiet"]);
    commit(&sub, "a.txt");
    fs::write(sub.join(".gitattributes"), "* filter=own\n").unwrap();
    let mark = dir.join("mark");
    let filter = format!("touch '{}'; cat", mark.display());
    git(&sub, &["config", "filter.own.clean", &filter]);
    // The new text has the same size, so git must read the file.
    fs::write(sub.join("a.txt"), "b.txt\n").unwrap();
    goal_step(&dir, "open_goal_pr");
    assert!(!mark.exists(), "the filter started");
    // The filter operates, so the check above can become bad.
    git(&sub, &["status", "--porcelain"]);
    assert!(mark.exists(), "the filter does not operate");
}
