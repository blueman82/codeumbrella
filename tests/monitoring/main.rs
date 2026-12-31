//! The tests of the area `monitoring`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod auto_start;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod computer_panels;
mod conductor;
mod dashboards;
mod goal_card;
mod hollis;
mod hollis_skip;
mod last_attack;
mod queue_names;
mod repairs_and_reminder;
mod run_tests_step;
mod simulated_claude;
mod waits_are_no_work;
