//! Tests of a full check that cannot run in the sandbox of a worker.
//! They start the built command `init`. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::path::PathBuf;
use std::process::Command;
use std::{env, fs};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    let read = fs::read_to_string(&path);
    let msg = format!("cannot read {}", path.display());
    read.expect(&msg)
}

/// A new empty folder in the temp folder. It gives the full path.
fn folder() -> common::TempDir {
    common::temp_folder("fullcheck")
}

#[test]
fn init_writes_the_new_rules_pages() {
    let dir = folder();
    let mut command = Command::new(env!("CARGO_BIN_EXE_codeumbrella"));
    let out = command.arg("init").current_dir(&dir).output();
    let out = out.expect("start codeumbrella");
    assert!(out.status.success(), "{out:?}");
    for role in ["builder", "checker", "attacker"] {
        let rel = format!("roles/{role}.md");
        let written = dir.join(".codeumbrella").join(&rel);
        let msg = format!("cannot read {}", written.display());
        let page = fs::read_to_string(&written).expect(&msg);
        assert_eq!(page, text(&rel), "{rel}");
    }
}
