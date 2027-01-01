//! The tests of the area `graph`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod auto_start;
mod busy;
mod checks_line;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod conductor;
mod error_is_bad;
mod exit_codes;
mod fan_role;
mod goal_line;
mod one_at_a_time;
mod providers;
mod sheet_comments;
