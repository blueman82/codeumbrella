//! Each test file of today stays with a test. No worker, no network.
//!
//! No test reads a document. The tests are for code only.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

/// The test files of today. Each one stays.
const TEST_FILES: [&str; 52] = [
    "sheet/approval_goes_to_planner.rs",
    "sheet/attacker.rs",
    "roles/attacker_words.rs",
    "sheet/bad_repair.rs",
    "sheet/check_no.rs",
    "sheet/clean_up.rs",
    "sheet/copy_repairs.rs",
    "sheet/copy_tests.rs",
    "main/disk_space.rs",
    "engine/engine.rs",
    "sheet/find_each_point.rs",
    "sheet/follow_ups.rs",
    "roles/for_the_person.rs",
    "skills/full_check.rs",
    "fuzz/fuzz_crashes.rs",
    "fuzz/fuzz_plan.rs",
    "scripts/fuzz_repair.rs",
    "skills/github_check.rs",
    "main/init_update.rs",
    "install/install_temp.rs",
    "main/kill_repair.rs",
    "skills/known_causes.rs",
    "roles/language_pages.rs",
    "sheet/learner.rs",
    "sheet/lessons_keep.rs",
    "skills/locked_copies.rs",
    "sheet/new_roles.rs",
    "skills/not_in_run.rs",
    "install/packaging.rs",
    "roles/plain_words.rs",
    "sheet/pr_text.rs",
    "main/queue.rs",
    "main/queue_rules.rs",
    "engine/reset_tries.rs",
    "roles/rules_repairs.rs",
    "main/run_id.rs",
    "main/run_tool.rs",
    "engine/run_total.rs",
    "main/same_time.rs",
    "roles/scratch_folder.rs",
    "engine/small_repairs.rs",
    "sheet/ste_check.rs",
    "sheet/ste_check_plan.rs",
    "engine/step_tools.rs",
    "main/stop.rs",
    "project_rules/supervisor_lines.rs",
    "roles/test_parts.rs",
    "sheet/user_checker.rs",
    "sheet/walls.rs",
    "sheet/word_rounds.rs",
    "engine/work_copy.rs",
    "sheet/writer_fix.rs",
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
