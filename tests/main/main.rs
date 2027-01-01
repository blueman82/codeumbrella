//! The tests of the area `main`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod auto_start;
mod auto_start_faults;
mod auto_start_holds;
mod cause_control;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod conductor;
mod disk_space;
mod fault_commands;
mod folder_lock;
mod goal;
mod goal_kills;
mod goal_page;
mod goal_page_and_note;
mod init_update;
mod kill_repair;
mod leftover_lock;
mod linked_stop;
mod lock_number;
mod needs;
mod note_control;
mod own_words;
mod proved_record;
mod proven_words;
mod providers;
mod queue;
mod queue_codes;
mod queue_rules;
mod registry;
mod requeue;
mod requeue_error;
mod run_id;
mod run_tool;
mod same_time;
mod sheet_update;
mod stop;
mod stop_clean;
mod stop_waiting;
mod wrong_run_id;
