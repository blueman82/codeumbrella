//! Tests of Hollis and of the exporter for the run of a goal. No worker, no AI
//! and no network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

/// The start of each script: a project `shop` in a new home folder, and a
/// function that writes a run.
const START: &str = r"
import json, os, subprocess, sys, time
from unittest import mock
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
shop = home + '/shop'
os.makedirs(shop + '/.codeumbrella/runs')
open(shop + '/.codeumbrella/graph.yaml', 'w').close()
os.makedirs(config + '/codeumbrella')
open(config + '/codeumbrella/projects', 'w').write(shop + '\n')
os.makedirs(share + '/codeumbrella/hollis')
now, at = int(time.time()), '2025-12-01T11:10:00Z'

def lines(path, items):
    with open(path, 'w') as f:
        f.write(''.join(json.dumps(x) + '\n' for x in items))

def run(n, status, step=None, log=(), events=(), dollars=0):
    d = f'{shop}/.codeumbrella/runs/run-{n}'
    os.makedirs(d + '/papers/spec')
    open(d + '/papers/spec/spec.md', 'w').write('# Spec\n')
    state = dict(task=f'Task {n}', status=status, at=step, since=at, note='Look')
    state['total'] = dict(dollars=dollars, workers=1, seconds=1)
    json.dump(state, open(d + '/state.json', 'w'))
    lines(d + '/log.jsonl', log)
    lines(d + '/events.jsonl', events)
    return f'shop/run-{n}'

def did(step, ok=True):
    more = dict(seconds=1, worker_seconds=1, summary='It ran.')
    return dict(step=step, ok=ok, time=at, **more)

def done():
    '''A goal, a usual task, and a task with a bad line of the goal step.'''
    goal = [did('propose_tasks'), did('queue_tasks')]
    bad = [did('build'), did('queue_tasks', False)]
    return [
        run(f'{now - 300}-1', 'Done', log=goal, dollars=7),
        run(f'{now - 200}-1', 'Done', log=[did('build')], dollars=5),
        run(f'{now - 100}-1', 'Done', log=bad, dollars=1),
    ]

import act, facts, words
acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')
";

/// Hollis gives no card for an answer to the list of tasks. The card for a
/// stop and the card for the tests stay.
const CARD: &str = r"
card = lambda **q: acts.propose(q, 'words', lambda k: k)
key = run(1, 'Waiting', 'look_at_tasks')
for more in (dict(yes=True), dict(yes=False, text='Make fewer tasks')):
    try:
        got = card(do='answer', task=key, **more)
    except act.Refused as e:
        assert 'chat' in str(e), str(e)
    else:
        raise AssertionError(f'a card for {more}: {got}')
    assert acts.card is None, acts.card
_, wait = acts.question(acts.find(key))
assert wait, 'an order can answer the question'
card(do='stop', task=key)
assert acts.card['args'] == ['stop', 'run-1'], acts.card
card(do='answer', task=run(2, 'Waiting', 'look_at_tests'), yes=True)
want = ['answer', 'run-2', 'look_at_tests', 'yes']
assert acts.card['args'] == want, acts.card
";

/// Hollis has a name for each step of a goal, and a person sees what the
/// question is about.
const QUESTION: &str = r"
steps = ['copy_goal', 'propose_tasks', 'sequence_tasks', 'queue_tasks']
unknown = [s for s in [*steps, 'look_at_tasks'] if s not in words.STEP]
assert not unknown, unknown
kind = words.step('look_at_tasks')
assert kind[0] == 'gate', kind

def judge(n, step):
    asked = dict(seq=1, time=at, event='asked', step=step)
    key = run(n, 'Waiting', step, events=[asked])
    item = facts.record(key)['items'][-1]
    assert item['step'] == step and not item['end'], item
    return item['judge']

said = judge(1, 'look_at_tasks')
assert 'list of tasks' in said and 'chat' in said, said
other = judge(2, 'look_at_tests')
assert 'list of tasks' not in other, other
";

/// Hollis shows a goal that is `Done` as `Listed`. It is not at work.
const STATUS: &str = r"
keys = done()
found = [facts.record(k)['status'] for k in keys]
assert found == ['Listed', 'Done', 'Done'], found
data = facts.data(facts.Known)
rows = data['factory']['projects'][0]['runs']
assert [r[1] for r in rows] == found, rows
shown = [r['id'] for r in data['runs']]
assert shown == keys[::-1], f'the goal is at work: {shown}'
key = run(f'{now}-1', 'Stopped', 'queue_tasks', log=[did('queue_tasks')])
assert facts.record(key)['status'] == 'Stopped', key
";

/// The exporter gives a goal the status `Listed`. So the merged tasks of the
/// week and their dollars do not have it.
const WEEK: &str = r#"
keys = done()
tool = root + '/scripts/metrics-exporter'
args = [sys.executable, '-I', '-B', tool, '--once', '--no-notify']
args.append('--print-metrics')
p =subprocess.run(args, capture_output=True, text=True)
assert p.returncode == 0, p.stderr
rows = facts.query('select run_id, status from runs order by run_id')
want = [(k.split('/')[1], s) for k, s in zip(keys, ['Listed', 'Done', 'Done'])]
assert rows == want, rows
week = facts.week()
assert week['merged'] == 2 and week['dollars'] == 6, week
for end in ('"Listed"} 1', '"Done"} 2'):
    line = 'codeumbrella_runs{project="shop",status=' + end
    assert line in p.stdout, (line, p.stdout)
"#;

/// An order of Hollis does not say that a goal is merged.
const ORDER: &str = r"
goal, usual, _ = done()

def told(key):
    acts.order = dict(runs=[key], until=now + 600, day='', log=[], tried={})
    acts.awake = mock.Mock()
    acts.look()
    view = acts.view()
    return ' '.join([view['ended'], *(x[2] for x in view['log'])])

said = told(goal)
assert 'merged' not in said and 'queue' in said, said
said = told(usual)
assert 'is merged.' in said and 'All tasks of the order are merged.' in said, said
";

/// Hollis reads the options of a run that `codeumbrella goal` started.
const OPTIONS: &str = r"
key = run(1, 'Running', 'propose_tasks')
open(f'{shop}/.codeumbrella/runs/run-1/lock', 'w').write('4242\n')
sheet = ['--sheet', '.codeumbrella/other.yaml']
line = ' '.join(['codeumbrella', *sheet, 'goal', 'Make', 'it', 'quick\n'])
with mock.patch.object(act.subprocess, 'run', return_value=mock.Mock(stdout=line)):
    acts.see_options()
assert acts.options.get(key) == sheet, acts.options
";

/// Runs a script of this file with `python3`.
#[allow(clippy::print_stderr)]
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("goal-card");
    let mut command = Command::new("python3");
    let script = format!("{START}{script}");
    command.args(["-I", "-B", "-c", &script]);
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

#[test]
fn hollis_gives_no_card_for_the_list_of_tasks() {
    python(CARD);
}

#[test]
fn hollis_tells_that_the_question_is_a_list_of_tasks() {
    python(QUESTION);
}

#[test]
fn hollis_shows_a_done_goal_as_listed() {
    python(STATUS);
}

#[test]
fn a_done_goal_is_not_in_the_count_of_the_merged_runs() {
    python(WEEK);
}

#[test]
fn an_order_does_not_say_that_a_goal_is_merged() {
    python(ORDER);
}

#[test]
fn hollis_knows_the_command_goal() {
    python(OPTIONS);
}
