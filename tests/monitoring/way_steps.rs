//! Test of the places of the numbered steps on the way of a task in Hollis.
//! With no name of its own, a step such as `attack_plan_5` gets the place of
//! `attack_plan`, and the light goes back. No server, no worker.

#![deny(clippy::let_underscore_must_use)]

use std::fs;
use std::path::Path;

/// The name of a step of the sheet: a line with two spaces, then `name:`.
fn step_name(line: &str) -> Option<&str> {
    let (name, _) = line.strip_prefix("  ")?.split_once(':')?;
    let in_name = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(in_name))
        .then_some(name)
}

#[test]
fn each_numbered_step_of_the_sheet_has_its_own_place_on_the_way() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let sheet = fs::read_to_string(root.join("graph.example.yaml")).expect("graph.example.yaml");
    let way = root.join("monitoring/hollis/src/way.js");
    let way = fs::read_to_string(way).expect("monitoring/hollis/src/way.js");
    let (_, steps) = sheet.split_once("\nsteps:").expect("the part `steps:`");
    let numbered: Vec<&str> = steps
        .lines()
        .filter_map(step_name)
        .filter(|name| name.ends_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert!(!numbered.is_empty(), "no numbered step in the sheet");
    let placed: Vec<&str> = way.split(['\'', ' ']).collect();
    let lost: Vec<&&str> = numbered.iter().filter(|n| !placed.contains(*n)).collect();
    assert!(lost.is_empty(), "src/way.js has no own place for {lost:?}");
}
