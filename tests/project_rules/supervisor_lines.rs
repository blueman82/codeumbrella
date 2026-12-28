//! The limits of lines of code of the supervisor and of each tool part.
//! No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

const SUPERVISOR: [&str; 5] = ["graph", "engine", "main", "log", "lib"];

/// The tool parts.
const TOOLS: [&str; 2] = ["claude", "codex"];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect(path)
}

/// Counts as `grep -v -E '^\s*(//|$)' <file> | wc -l` does.
fn code_lines(path: &str) -> usize {
    let text = read(path);
    let lines = text.lines().map(str::trim_start);
    lines
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .count()
}

/// The limit of lines of code of the supervisor. The person set it.
const LIMIT: usize = 10000;

/// The limit of lines of code of each tool part. The person set it.
const TOOL_LIMIT: usize = 400;

#[test]
fn the_supervisor_is_in_the_limit() {
    let mut sum = 0;
    for name in SUPERVISOR {
        sum += code_lines(&format!("src/{name}.rs"));
    }
    assert!(sum <= LIMIT, "{sum} lines, the limit is {LIMIT}");
    // Code in a new file must not get out of the count.
    for entry in fs::read_dir(root().join("src")).expect("src") {
        let name = entry.expect("src").file_name();
        let name = name.to_string_lossy();
        let stem = name.trim_end_matches(".rs");
        let tool = TOOLS.contains(&stem);
        assert!(tool || SUPERVISOR.contains(&stem), "{name} is not counted");
    }
}

#[test]
fn each_tool_part_is_in_the_limit() {
    for name in TOOLS {
        let lines = code_lines(&format!("src/{name}.rs"));
        let limit = TOOL_LIMIT;
        assert!(
            lines <= limit,
            "{name}: {lines} lines, the limit is {limit}"
        );
    }
}
