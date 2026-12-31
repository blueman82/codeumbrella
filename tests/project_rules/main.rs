//! The tests of the area `project_rules`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod document_tests;
mod folder_rules;
mod free_space_option;
mod loop_limits;
mod no_muninn_store;
mod pub_descriptions;
mod script_error_causes;
mod shared_tool_text;
mod supervisor_lines;
mod temp_cleanup;
mod test_layout;
mod test_threads;
mod test_time;
