//! Each test file of today stays with a test. No worker, no network.
//!
//! No test reads a document. The tests are for code only.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

/// The test files of today. Each one stays.
const TEST_FILES: [&str; 52] = [
    "approval_goes_to_planner.rs",
    "attacker.rs",
    "attacker_words.rs",
    "bad_repair.rs",
    "check_no.rs",
    "clean_up.rs",
    "copy_repairs.rs",
    "copy_tests.rs",
    "disk_space.rs",
    "engine.rs",
    "find_each_point.rs",
    "follow_ups.rs",
    "for_the_person.rs",
    "full_check.rs",
    "fuzz_crashes.rs",
    "fuzz_plan.rs",
    "fuzz_repair.rs",
    "github_check.rs",
    "init_update.rs",
    "install_temp.rs",
    "kill_repair.rs",
    "known_causes.rs",
    "language_pages.rs",
    "learner.rs",
    "lessons_keep.rs",
    "locked_copies.rs",
    "new_roles.rs",
    "not_in_run.rs",
    "packaging.rs",
    "plain_words.rs",
    "pr_text.rs",
    "queue.rs",
    "queue_rules.rs",
    "reset_tries.rs",
    "rules_repairs.rs",
    "run_id.rs",
    "run_tool.rs",
    "run_total.rs",
    "same_time.rs",
    "scratch_folder.rs",
    "small_repairs.rs",
    "ste_check.rs",
    "ste_check_plan.rs",
    "step_tools.rs",
    "stop.rs",
    "supervisor_lines.rs",
    "test_parts.rs",
    "user_checker.rs",
    "walls.rs",
    "word_rounds.rs",
    "work_copy.rs",
    "writer_fix.rs",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn text(rel: &str) -> String {
    let path = root().join(rel);
    let msg = format!("read {rel}");
    fs::read_to_string(path).expect(&msg)
}

#[test]
fn each_test_file_of_today_stays_with_a_test() {
    for name in TEST_FILES {
        let rel = format!("tests/{name}");
        let body = text(&rel);
        assert!(body.contains("#[test]"), "{rel} has no test");
    }
}
