//! Test of the border between the two provider parts. It reads the code of the
//! Codex part. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::Path;

/// The check of the Claude settings, and the settings that it reads.
const NAMES: [&str; 4] = [
    "check_claude_network",
    "allowedDomains",
    "allowUnixSockets",
    "allowAllUnixSockets",
];

#[test]
fn the_codex_part_names_no_network_setting_of_claude() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/codex.rs");
    let code = fs::read_to_string(file).expect("read the code");
    let mut found = Vec::new();
    for name in NAMES {
        if code.contains(name) {
            found.push(name);
        }
    }
    assert_eq!(found, Vec::<&str>::new());
}
