//! The tests of the area `engine`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod builder_hook;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod engine;
mod error_is_bad;
mod exit_code_run;
mod exit_codes;
mod folder_lock;
mod heartbeat_clock;
mod history;
mod inspector;
mod inspector_cli;
mod inspector_fields;
mod kept_results;
mod load_wait;
mod providers;
mod refusal_text;
mod remove_alive;
mod reset_tries;
mod run_total;
mod second_check;
mod small_repairs;
mod speed;
mod step_tools;
mod test_position;
mod time_warning;
mod work_copy;
mod worker_limit;
mod worker_wait;
