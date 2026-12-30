//! The tests of the area `sheet`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod after_join;
mod after_merge;
mod approval_goes_to_planner;
mod approved_rules;
mod approved_tests;
mod attack_reads_pr;
mod attacker;
mod bad_github_check;
mod bad_repair;
mod changelog_join;
mod check_no;
mod clean_up;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod conductor;
mod copy_repairs;
mod copy_tests;
mod exit_codes;
mod find_each_point;
mod follow_ups;
mod github_checks;
mod goal_end;
mod goal_long_path;
mod heading_bom;
mod history;
mod inspector_model;
mod join_master;
mod join_text;
mod learner;
mod lesson_entry_owner;
mod lesson_test_owner;
mod lessons_keep;
mod local_checks;
mod local_sandbox;
mod merge_checks;
mod merge_head;
mod merge_lock;
mod merge_queue;
mod merge_record;
mod merge_walls;
mod new_roles;
mod open_merge;
mod outdated_test;
mod person_only;
mod pr_text;
mod queue_names;
mod readers_first;
mod recall;
mod required_checks;
mod shared_setup;
mod size_check;
mod ste_check;
mod ste_check_plan;
mod ste_code_files;
mod test_before;
mod two_texts;
mod unproved_facts;
mod user_checker;
mod wait_for_merge;
mod walls;
mod writer_fix;
mod yes_giver;
mod yes_text;
