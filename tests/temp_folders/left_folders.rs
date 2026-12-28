//! The full check of the folders that stay after the tests. It runs one
//! time and alone: this target has one test, and `cargo test` runs it last.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

/// The record names each temp folder that stayed at the end of its test. All
/// test targets of this work copy write it, also with one `cargo test` for
/// each target. The check makes the record empty.
#[test]
fn no_test_of_this_work_copy_keeps_a_folder() {
    let kept = common::take_kept(&common::record_file());
    if let Some(text) = common::kept_problem("cargo test", &kept) {
        panic!("{text}");
    }
}
