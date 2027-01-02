//! Tests of the two attackers of an attack in Hollis and in the dashboard.
//! No worker, no AI and no network.
//!
//! With no `python3`, the test of Hollis prints one line and ends good. But
//! with the value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::io::{self, Write};
use std::path::Path;
use std::process::Command;
use std::{env, fs};

/// The steps of the attackers that work at the same time.
const PARTS: [&str; 6] = [
    "attack_risks",
    "attack_tests",
    "attack_risks_2",
    "attack_tests_2",
    "attack_risks_3",
    "attack_tests_3",
];

/// Reads 12 simulated runs with the words, the facts and the record check of
/// Hollis. In each run, the first attack is bad and the second one is good.
/// The step `attack_plan` also has a worker time, as in an earlier run.
const SCRIPT: &str = r"
import json, os, sys
root, home = sys.argv[1:]
sys.path.insert(0, root + '/monitoring/hollis')
os.environ.update(HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
os.makedirs(home + '/config/codeumbrella')
with open(home + '/config/codeumbrella/projects', 'w') as f:
    f.write(home + '/shop\n')
import check_records, facts, words

# Each attacker is an attack, with its own name and its round.
names = set()
for part in ('attack_risks', 'attack_tests'):
    job, name = words.step(part)
    assert job == 'attack', (part, job)
    names.add(name)
    assert words.step(part + '_2') == ('attack', name + ', round 2'), part
names.add(words.step('attack_plan')[1])
assert len(names) == 3, names

def line(step, ok=True, **more):
    return dict(step=step, ok=ok, time='2025-12-01T11:00:00Z', seconds=1, summary='It ran.', **more)

def attack(tail, ok):
    parts = [('attack_risks', 90), ('attack_tests', 200)]
    return [*(line(s + tail, worker_seconds=t) for s, t in parts), line('attack_plan' + tail, ok=ok)]

earlier = line('attack_plan', worker_seconds=272)
fix = line('correct_plan', worker_seconds=60)
log = [earlier, *attack('', False), fix, *attack('_2', True), line('other_step')]
for n in range(12):
    d = f'{home}/shop/.codeumbrella/runs/run-1764583200-{n:04}'
    os.makedirs(d)
    state = dict(task=f'Task {n}', status='Stopped', at='build', since='2025-12-01T11:00:00Z', note='')
    with open(d + '/state.json', 'w') as f:
        json.dump(state, f)
    with open(d + '/log.jsonl', 'w') as f:
        f.write(''.join(json.dumps(x) + '\n' for x in log))

# The two attackers work at the same time, so an attack has the time of the slowest one.
normal = facts.normal(facts.projects())
for step in ('attack_plan', 'attack_plan_2'):
    assert normal[step][1] == 200, (step, normal)

# The AI gets the numbers of each attacker, and not the same numbers again.
told = facts.brief(dict(facts.data(facts.Known), number=lambda key: 1))
kinds = [x for x in told if x.startswith('KIND OF STEP')]
named = lambda step: [x for x in kinds if x.startswith(f'KIND OF STEP {words.step(step)[1]}:')]
assert named('attack_risks') and named('attack_tests'), kinds
assert not named('attack_plan') and not named('attack_plan_2'), kinds

# The record check knows why the fan is not on the page. It continues to find an unknown step.
found = list(check_records.check())
assert any('other_step' in f for f in found), found
assert not any('attack' in f for f in found), found
";

#[test]
fn hollis_knows_the_two_attackers_and_their_time() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("two-attackers");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", SCRIPT]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            writeln!(io::stderr(), "skipped: no python3: {e}").ok();
        }
        Err(e) => panic!("no python3: {e}"),
    }
}

/// Each position on the way of a task is one text with the names of its
/// steps. The built page has the same texts as its source. With no name of
/// its own, `attack_risks_2` gets the position of the first attack.
#[test]
fn the_way_of_a_task_has_each_attacker_at_the_position_of_its_fan() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("monitoring/hollis");
    for rel in ["src/way.js", "hollis.html"] {
        let page = fs::read_to_string(root.join(rel)).unwrap();
        for round in ["", "_2", "_3"] {
            let names = ["plan", "risks", "tests"];
            let [fan, risks, tests] = names.map(|n| format!("attack_{n}{round}"));
            let found = page
                .split(['\'', '"', '`'])
                .map(|text| text.split(' ').collect::<Vec<_>>())
                .find(|steps| steps.contains(&fan.as_str()));
            let steps = found.unwrap_or_else(|| panic!("{rel}: no {fan}"));
            let check = format!("check_attack{round}");
            for part in [risks, tests, check] {
                assert!(steps.contains(&part.as_str()), "{rel}: {part}, {steps:?}");
            }
        }
    }
}

/// Each query that gives a role to the last attack also gives one to each
/// attacker of the earlier attacks.
#[test]
fn the_dashboard_counts_each_attacker_as_the_role_attacker() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("monitoring/grafana/dashboards/codeumbrella.json");
    let text = fs::read_to_string(path).unwrap();
    let count = |step: &str| {
        let words = format!("WHEN '{step}' THEN 'attacker'");
        text.matches(&words).count()
    };
    let want = count("attack_plan_4");
    assert!(want > 0, "no query has the last attack");
    for part in PARTS {
        assert_eq!(count(part), want, "{part}");
    }
}
