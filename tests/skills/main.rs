//! The tests of the area `skills`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod full_check;
mod github_check;
mod known_causes;
mod locked_copies;
mod not_in_run;
