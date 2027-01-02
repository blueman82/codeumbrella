//! Test of the positions of the last attacks on the way of a task in
//! Hollis. Without a position of its own, the light goes back to the first
//! attack. No server, no worker.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::PathBuf;

/// The list of the steps is in the source of the page and in the built page.
const PAGES: [&str; 2] = [
    "monitoring/hollis/src/way.js",
    "monitoring/hollis/hollis.html",
];

#[test]
fn the_way_of_a_task_has_the_last_attack_after_the_last_correction() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for rel in PAGES {
        let page = fs::read_to_string(root.join(rel)).unwrap();
        let at = |name: &str| {
            let found = page.find(name);
            found.unwrap_or_else(|| panic!("{rel}: no {name}"))
        };
        let fix = at("correct_plan_3");
        let attack = at("attack_plan_4");
        let words = at("ste_check_plan correct_words");
        assert!(fix < attack && attack < words, "{rel}");
        let fresh = at("check_fresh_attack");
        let fix = at("correct_plan_4");
        let last = at("attack_plan_5");
        assert!(fresh < fix && fix < last && last < words, "{rel}");
    }
}
