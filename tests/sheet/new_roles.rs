//! Tests of the three new roles, and the new steps of the default
//! sheet. No worker is started.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use codeumbrella::graph::Kind;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const NEW_ROLES: [&str; 3] = ["reviewer", "security", "simplifier"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

fn page(role: &str) -> String {
    text(&format!("roles/{role}.md"))
}

fn folder() -> common::TempDir {
    common::temp_folder("newroles")
}

fn cu(dir: &Path, args: &[&str]) -> bool {
    Command::new(env!("CARGO_BIN_EXE_codeumbrella"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("start codeumbrella")
        .status
        .success()
}

/// The name of each file in `dir` and in its folders.
fn file_names(dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in fs::read_dir(&next).expect("read a folder") {
            let path = entry.expect("read an entry").path();
            if path.is_dir() {
                todo.push(path);
            } else {
                let name = path.file_name().expect("a name");
                found.push(name.to_string_lossy().into_owned());
            }
        }
    }
    found
}

#[test]
fn the_nine_new_role_files_exist_and_init_writes_them() {
    let dir = folder();
    fs::create_dir_all(&dir).unwrap();
    assert!(cu(&dir, &["init"]));
    for role in NEW_ROLES {
        for ext in ["md", "claude.json", "codex.txt"] {
            let rel = format!("roles/{role}.{ext}");
            assert!(!text(&rel).trim().is_empty(), "{rel} is empty");
            let written = dir.join(".codeumbrella").join(&rel);
            assert_eq!(fs::read_to_string(&written).unwrap(), text(&rel), "{rel}");
        }
    }
    // `init --update` puts a missing file back.
    let gone = dir.join(".codeumbrella/roles/simplifier.md");
    fs::remove_file(&gone).unwrap();
    assert!(cu(&dir, &["init", "--update"]));
    assert_eq!(fs::read_to_string(&gone).unwrap(), page("simplifier"));
}

/// The folder `roles` of this project has its own rules files. They are
/// for the workers of this project only.
#[test]
fn init_puts_no_rules_file_of_this_project_into_a_project() {
    let dir = folder();
    fs::create_dir_all(&dir).unwrap();
    for args in [&["init"][..], &["init", "--update"][..]] {
        assert!(cu(&dir, args), "{args:?}");
        let names = file_names(&dir);
        let page = "reviewer.md".to_owned();
        assert!(names.contains(&page), "{args:?}: {names:?}");
        for name in ["AGENTS.md", "CLAUDE.md"] {
            let copied = names.iter().any(|n| n == name);
            assert!(!copied, "{args:?} wrote {name}: {names:?}");
        }
    }
}

#[test]
fn the_settings_files_are_the_same_text_as_the_files_of_their_model_role() {
    for (role, model) in [
        ("reviewer", "safety"),
        ("security", "safety"),
        ("simplifier", "builder"),
    ] {
        for ext in ["claude.json", "codex.txt"] {
            let new = text(&format!("roles/{role}.{ext}"));
            let old = text(&format!("roles/{model}.{ext}"));
            assert_eq!(new, old, "{role}.{ext} and {model}.{ext}");
        }
    }
    // The settings files of the new roles are valid JSON.
    for role in NEW_ROLES {
        let file = text(&format!("roles/{role}.claude.json"));
        assert!(serde_json::from_str::<Value>(&file).is_ok(), "{role}");
    }
}

#[test]
fn the_default_sheet_has_the_step_simplify_between_build_and_learn() {
    let graph = common::default_sheet();
    let build = graph.step("build").unwrap();
    assert_eq!(build.next.as_deref(), Some("look_for_no"));
    let simplify = graph.step("simplify").unwrap();
    assert_eq!(simplify.kind, Kind::Worker);
    assert_eq!(simplify.role.as_deref(), Some("simplifier"));
    assert_eq!(simplify.reads, ["spec"]);
    assert_eq!(simplify.next.as_deref(), Some("work_was_done"));
    assert_eq!(simplify.on_bad, None);
    let repair = graph.step("repair").unwrap();
    assert_eq!(repair.next.as_deref(), Some("look_for_lesson"));
    // Only the check of the no goes to `simplify`. The repair does not go through it.
    for (name, step) in &graph.steps {
        let to = [&step.next, &step.on_bad].contains(&&Some("simplify".to_owned()));
        let from = ["look_for_no", "check_no"].contains(&name.as_str());
        assert_eq!(to, from, "{name}");
    }
}

#[test]
fn the_fan_of_the_check_has_four_parts() {
    let graph = common::default_sheet();
    let check = graph.step("check").unwrap();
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
    assert_eq!(tests.fan, ["check_tests"]);
    assert_eq!(tests.on_bad.as_deref(), Some("repair"));
    for (name, role) in [
        ("check_review", "reviewer"),
        ("check_security", "security"),
        ("check_use", "user"),
    ] {
        let part = graph.step(name).unwrap();
        assert_eq!(part.role.as_deref(), Some(role), "{name}");
        let reads: &[&str] = if name == "check_review" {
            &["spec", "pr", "lessons"]
        } else {
            &["spec"]
        };
        assert_eq!(part.reads, reads, "{name}");
        assert_eq!(part.writes, [] as [String; 0], "{name}");
    }
}

/// The seven source files, and the two rules files of the folder.
#[test]
fn the_source_files_are_the_same_seven_of_today() {
    let mut names: Vec<String> = fs::read_dir(root().join("src"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let expected = [
        "AGENTS.md",
        "CLAUDE.md",
        "claude.rs",
        "codex.rs",
        "engine.rs",
        "graph.rs",
        "lib.rs",
        "log.rs",
        "main.rs",
    ];
    assert_eq!(names, expected);
}
