//! The one test of the area `temp_folders`. The name of this folder is the
//! last one, so `cargo test` runs this target after all other targets.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod left_folders;
