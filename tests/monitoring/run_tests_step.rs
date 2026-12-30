//! Tests of the step `run_tests` in Hollis. The readers and the full tests are
//! two steps, so each has its own usual time. No worker, no AI and no network.
//!
//! With no `python3`, the test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

/// Reads 12 simulated runs with the facts and the record check of Hollis. In
/// each run, `run_tests` is bad one time and then good.
const SCRIPT: &str = r"
import json, os, sys
root, home = sys.argv[1:]
sys.path.insert(0, root + '/monitoring/hollis')
os.environ.update(HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
os.makedirs(home + '/config/codeumbrella')
open(home + '/config/codeumbrella/projects', 'w').write(home + '/shop\n')
import check_records, facts, words

SECONDS = dict(check_safety=90, check_review=109, check_security=80, check_use=70, check_tests=453)
READERS = [s for s in SECONDS if s != 'check_tests']
def line(step, ok=True, **more):
    return dict(step=step, ok=ok, time='2025-12-01T11:00:00Z', seconds=1, summary='It ran.', **more)
def worked(*steps):
    return [line(s, worker_seconds=SECONDS[s]) for s in steps]
checks = [*worked(*READERS), line('check'), *worked('check_tests')]
log = [*checks, line('run_tests', ok=False), line('repair', worker_seconds=60), *checks, line('run_tests'), line('other_step')]
for n in range(12):
    d = f'{home}/shop/.codeumbrella/runs/run-1764583200-{n:04}'
    os.makedirs(d)
    state = dict(task=f'Task {n}', status='Stopped', at='build', since='2025-12-01T11:00:00Z', note='')
    json.dump(state, open(d + '/state.json', 'w'))
    with open(d + '/log.jsonl', 'w') as f:
        f.write(''.join(json.dumps(x) + '\n' for x in log))

# The readers work at the same time, so `check` has the time of the slowest reader.
normal = facts.normal(facts.projects())
assert normal['check'][1] == 109, normal
assert normal['run_tests'] == normal['check_tests'] and normal['run_tests'][1] == 453, normal

# The AI gets the numbers of `check_tests` one time.
told = facts.brief(dict(facts.data(facts.Known), number=lambda key: 1))
kinds = [x for x in told if x.startswith('KIND OF STEP')]
named = lambda step: [x for x in kinds if words.step(step)[1] in x]
assert named('check_tests') and not named('run_tests'), kinds

# The record check knows why `run_tests` is not on the page. It continues to find an unknown step.
found = list(check_records.check())
assert any('other_step' in f for f in found), found
assert not any('run_tests' in f for f in found), found
";

#[test]
#[allow(clippy::print_stderr)]
fn hollis_knows_the_time_of_the_readers_and_of_the_full_tests() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("run-tests-step");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", SCRIPT]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            eprintln!("skipped: no python3: {e}");
        }
        Err(e) => panic!("no python3: {e}"),
    }
}
