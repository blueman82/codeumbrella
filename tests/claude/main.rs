//! The tests of the area `claude`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod document_hook;
mod exit_codes;
mod max_timeout;
mod own_words;
mod project_path;
mod ste_hook;
