//! A new error in an `except` block of a script keeps its first cause with
//! `from`. See `roles/languages/python.md`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Prints the file and the line of each `raise` of a new error with no `from`.
const CHECK: &str = r#"
import ast, sys
for path in sys.argv[1:]:
    with open(path, encoding="utf-8") as file:
        tree = ast.parse(file.read(), path)
    for block in ast.walk(tree):
        if not isinstance(block, ast.ExceptHandler):
            continue
        for node in ast.walk(block):
            if not isinstance(node, ast.Raise) or node.exc is None or node.cause:
                continue
            if not (isinstance(node.exc, ast.Name) and node.exc.id == block.name):
                print(f"{path}:{node.lineno}")
"#;

/// The Python scripts in `dir` and in its folders.
fn python_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let list = fs::read_dir(dir).unwrap_or_else(|e| panic!("read {}: {e}", dir.display()));
    for entry in list {
        let entry = entry.unwrap_or_else(|e| panic!("read an entry of {}: {e}", dir.display()));
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            python_files(&path, found);
            continue;
        }
        let bytes = fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        let first = String::from_utf8_lossy(bytes.split(|b| *b == b'\n').next().unwrap_or(&[]));
        let by_name = path.extension().is_some_and(|end| end == "py");
        if by_name || (first.starts_with("#!") && first.contains("python")) {
            found.push(path);
        }
    }
}

#[test]
fn each_new_error_of_a_script_keeps_its_cause() {
    let mut files = Vec::new();
    python_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts"),
        &mut files,
    );
    assert!(!files.is_empty(), "no Python script in scripts/");
    let out = Command::new("/usr/bin/python3")
        .args(["-I", "-c", CHECK])
        .args(&files)
        .output()
        .expect("start /usr/bin/python3");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "the check did not run: {errors}");
    let found = String::from_utf8_lossy(&out.stdout);
    assert!(found.is_empty(), "a `raise` with no `from`:\n{found}");
}
