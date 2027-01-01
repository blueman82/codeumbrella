//! Tests of Hollis for the things that the factory does with no person. It can
//! start a run itself, and machine checks can answer a question. No worker, no
//! AI and no network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// Hollis notes the options of a run at work from the text of its command.
/// Without them, an `order` answers no question of that run.
const OPTIONS: &str = r"
import json, os, sys
from unittest import mock
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
shop = home + '/shop/.codeumbrella'
os.makedirs(config + '/codeumbrella')
with open(config + '/codeumbrella/projects', 'w') as f:
    f.write(home + '/shop\n')
os.makedirs(share + '/codeumbrella/hollis')

import act
sheet = ['--sheet', '.codeumbrella/other.yaml', '--step-minutes', '90']
for n, options in enumerate([[], sheet]):
    folder = f'{shop}/runs/run-{n}'
    os.makedirs(folder)
    at = '2025-12-01T11:10:00Z'
    state = dict(task='A task', status='Running', at='build', since=at)
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    with open(folder + '/lock', 'w') as f:
        f.write('4242\n')
    acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')
    line = ' '.join(['/home/bin/codeumbrella', *options, 'auto-start\n'])
    live = mock.Mock(stdout=line)
    with mock.patch.object(act.subprocess, 'run', return_value=live):
        acts.see_options()
    key = f'shop/run-{n}'
    assert key in acts.options, acts.options
    found = acts.settings(acts.find(key))
    assert found == options, (line, found)
";

/// An answer of the machine checks has no event `asked` before it. Hollis
/// shows each answer with its own text and its own time.
const ANSWERS: &str = r"
import json, os, sys
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
os.makedirs(config + '/codeumbrella')
with open(config + '/codeumbrella/projects', 'w') as f:
    f.write(home + '/shop\n')

import facts
step = 'look_at_tests'
machine = 'The machine checks gave this answer: risks, tests.'
person = 'The person said yes. Add a test.'
clock = lambda minute: f'2025-12-01T11:{minute}:00Z'

def lines(path, items):
    with open(path, 'w') as f:
        f.write(''.join(json.dumps(x) + '\n' for x in items))

for n, said in enumerate([[machine, person], [person, machine]]):
    log, events, want = [], [], []
    for text, start, end in zip(said, ('10', '30'), ('20', '40')):
        line = dict(step=step, ok=True, time=clock(end), seconds=3)
        log.append(dict(line, summary=text))
        answer = dict(event='answered', step=step, ok=True, time=clock(end))
        if text == machine:
            start = end
            answer.update(by='machine_checks', checks=['risks', 'tests'])
        else:
            events.append(dict(event='asked', step=step, time=clock(start)))
        events.append(answer)
        want.append((text, facts.ms(clock(start)), facts.ms(clock(end))))
    folder = f'{home}/shop/.codeumbrella/runs/run-{n}'
    os.makedirs(folder)
    state = dict(task='A task', status='Done', at=None, note='')
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    lines(folder + '/log.jsonl', log)
    lines(folder + '/events.jsonl', events)
    items = facts.record(f'shop/run-{n}')['items']
    found = [(i['own'], i['start'], i['end']) for i in items if i['step'] == step]
    assert found == want, (found, want)
";

/// Runs a script of this file with `python3`.
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("hollis-auto-start");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", script]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            let line = format!("skipped: no python3: {e}");
            // The test tool hides the output of a good test, but not this.
            writeln!(io::stderr(), "{line}").expect("write the line");
        }
        Err(e) => panic!("no python3: {e}"),
    }
}

#[test]
fn hollis_knows_the_command_auto_start() {
    python(OPTIONS);
}

#[test]
fn hollis_shows_each_answer_with_its_own_text() {
    python(ANSWERS);
}
