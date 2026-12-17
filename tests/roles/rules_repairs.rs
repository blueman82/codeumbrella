//! Tests: the version files have the same version.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

fn text(rel: &str) -> String {
    fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap()
}

/// The version text of a file: the first `version = "x"` or `"version": "x"`.
fn version(rel: &str) -> String {
    let t = text(rel);
    let mut parts = t.split("version");
    parts.next();
    let rest = parts.next().unwrap();
    let rest = rest.trim_start_matches(['"', ' ', '=', ':']);
    rest.split('"').next().unwrap().to_owned()
}

#[test]
fn the_four_files_have_the_same_version_with_three_numbers() {
    let v = version("Cargo.toml");
    assert_ne!(v, "");
    assert_eq!(version(".claude-plugin/plugin.json"), v);
    assert_eq!(version(".codex-plugin/plugin.json"), v);
    let lock = text("Cargo.lock");
    let at = lock.find("name = \"codeumbrella\"\nversion = \"").unwrap();
    let lock_v = lock[at..].lines().nth(1).unwrap();
    assert_eq!(lock_v, format!("version = \"{v}\""));
    let parts: Vec<u32> = v.split('.').map(|p| p.parse().unwrap()).collect();
    assert_eq!(parts.len(), 3, "{v}");
}
