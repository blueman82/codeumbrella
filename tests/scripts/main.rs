//! The tests of the area `scripts`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod after_join;
mod changelog_merge;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod exporter;
mod exporter_boot;
mod exporter_closed;
mod exporter_computer;
mod exporter_copy;
mod exporter_pauses;
mod exporter_repairs;
mod exporter_two;
mod fuzz_repair;
mod master_name;
mod measure_folders;
mod measure_rules;
mod same_number;
mod set_version;
mod shallow_file;
mod test_cover;
mod test_kept;
mod two_texts;
mod version_walls;
