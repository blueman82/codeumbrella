//! The tests of the area `monitoring`. Each file of this folder is one module.

#![deny(clippy::let_underscore_must_use)]

mod auto_start;
mod checker_notes;
#[allow(dead_code)]
#[path = "../common/mod.rs"]
mod common;
mod computer_panels;
mod conductor;
mod dashboards;
mod first_screen;
mod goal_card;
mod hollis;
mod hollis_skip;
mod last_attack;
mod phone_rows;
mod pressed_cause;
mod pressed_words;
mod push;
mod queue_names;
mod queue_same_millisecond;
mod repairs_and_reminder;
mod run_tests_step;
mod simulated_claude;
mod stop_card;
mod two_attackers;
mod waits_are_no_work;
mod way_steps;
mod words_of_the_person;
