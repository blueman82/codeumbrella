//! The tests of the area `log`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod closed_output;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod events;
