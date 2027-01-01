//! The tests of the area `engine`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod answer_giver;
mod background_run;
mod builder_hook;
mod command_position;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod engine;
mod error_is_bad;
mod exit_code_run;
mod exit_codes;
mod folder_lock;
mod goal_task_hash;
mod heartbeat_clock;
mod history;
mod inspector;
mod inspector_cli;
mod inspector_fields;
mod kept_results;
mod kept_values;
mod late_mark;
mod load_wait;
mod lock_drop_error;
mod narrow_attack;
mod paper_pipe;
mod pipe_name;
mod providers;
mod refusal_text;
mod remove_alive;
mod reset_tries;
mod run_total;
mod second_check;
mod small_repairs;
mod speed;
mod step_tools;
mod stopped_parts;
mod test_position;
mod time_warning;
mod two_attackers;
mod work_copy;
mod worker_limit;
mod worker_wait;
