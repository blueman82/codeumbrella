//! The tests of the area `codex`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod claude_settings;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod exit_codes;
mod project_docs;
