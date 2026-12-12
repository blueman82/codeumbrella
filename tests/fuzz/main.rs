//! The tests of the area `fuzz`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod fuzz_crashes;
mod fuzz_plan;
