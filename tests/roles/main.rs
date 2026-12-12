//! The tests of the area `roles`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod attacker_words;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod for_the_person;
mod inspector_read;
mod language_pages;
mod live_claude;
mod plain_words;
mod rules_repairs;
mod scratch_folder;
mod shell_limits;
mod test_parts;
