//! Tests of the papers that each attack step of the default sheet reads.
//! The attacker reads the paper `pr` too. No AI runs here.

#![deny(clippy::let_underscore_must_use)]

use codeumbrella::graph::Graph;
use std::path::PathBuf;

const SHEETS: [&str; 2] = [
    "graph.example.yaml",
    "fuzz/seeds/fuzz_sheet/graph.example.yaml",
];

const ATTACKS: [&str; 4] = [
    "attack_plan",
    "attack_plan_2",
    "attack_plan_3",
    "attack_plan_4",
];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn sheet(rel: &str) -> Graph {
    let roles = root().join("roles");
    let path = root().join(rel);
    Graph::load(&path, &roles).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

#[test]
fn each_attack_step_reads_the_spec_the_tests_and_the_paper_pr() {
    for rel in SHEETS {
        let graph = sheet(rel);
        for name in ATTACKS {
            let step = graph.step(name);
            let step = step.unwrap_or_else(|e| panic!("{rel}: {e}"));
            assert_eq!(step.reads, ["spec", "tests", "pr"], "{rel}: {name}");
            assert!(step.writes.is_empty(), "{rel}: {name}");
        }
    }
}
