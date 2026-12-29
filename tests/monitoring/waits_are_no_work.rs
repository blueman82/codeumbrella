//! Tests of the waits for the computer in Grafana and in Hollis. They show a
//! wait as a wait, and not as work. The tests read simulated runs with
//! `python3 -I`. No worker, no AI and no network.
//!
//! A test that needs `python3` prints one line and ends good if it cannot
//! run. But with the value `CI` in the environment, it fails.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

/// Builds the database of one run, and runs the queries of the dashboard.
const GRAFANA: &str = r"
import json, os, re, sqlite3, subprocess, sys
root, home = sys.argv[1:]
rid = 'run-1764583200-0001'
run = f'{home}/shop/.codeumbrella/runs/{rid}'
os.makedirs(run)
json.dump(dict(task='Wait', status='Stopped', at='build', note='', since=''), open(run + '/state.json', 'w'))
events = [('10:00:00', 'waits', 'build', 'load'), ('10:02:00', 'took_position', 'build', 'load'),
          ('10:05:00', 'waits', 'build', 'load'), ('10:06:00', 'took_position', 'build', 'load'),
          ('10:07:00', 'waits', 'build', 'load'), ('10:07:20', 'took_position', 'build', 'load'),
          ('10:10:00', 'waits', 'check_tests', 'position'), ('10:10:30', 'took_position', 'check_tests', 'position')]
with open(run + '/events.jsonl', 'w') as f:
    for n, (at, event, step, why) in enumerate(events, 1):
        more = dict(at_maximum=True) if n in (2, 4) else {}  # two of the three waits for the load ended at the maximum
        f.write(json.dumps(dict(seq=n, time=f'2025-12-01T{at}Z', event=event, step=step, why=why, **more)) + '\n')
db = home + '/metrics.db'
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
subprocess.run([sys.executable, '-I', root + '/scripts/metrics-exporter', '--once', '--no-notify', '--db', db, '--project', home + '/shop'], check=True, env=place)

panels = json.load(open(root + '/monitoring/grafana/dashboards/codeumbrella.json'))['panels']
group, exprs, found = '', [], []
base = sqlite3.connect(db)
for p in panels:
    group = p['title'] if p['type'] == 'row' else group
    if group != 'Waits and stops':
        continue
    for t in p.get('targets', []):
        exprs.append(t.get('expr', ''))
        if t.get('queryText'):
            q = base.execute(t['queryText'])
            names = [d[0] for d in q.description]
            if 'pause_seconds' in names:
                assert 'project' in names, names
                found += [tuple(r[names.index(n)] for n in ('run_id', 'why', 'pause_seconds', 'at_maximum')) for r in q]
assert any(re.search(r'\bcodeumbrella_load\b', e) for e in exprs), 'no panel with the load'
assert sorted(found) == [(rid, 'load', 200, 2), (rid, 'position', 30, 0)], found
";

/// Reads simulated runs with the facts of Hollis.
const HOLLIS: &str = r"
import json, os, sys
root, home = sys.argv[1:]
sys.path.insert(0, root + '/monitoring/hollis')
os.environ.update(HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
import facts
BUSY, POSITION = 'Waits: the computer is too busy', 'Waits for the test position'
MAXIMUM = 'the step started at the maximum, with a high load'
ONE_TEST = 'Only one test step works at a time.'
LOAD = dict(load=12.5, limit=7.5, minutes_left=10)
time = lambda at: at if 'T' in at else f'2025-12-01T{at}Z'
ms = lambda at: facts.ms(time(at))
os.makedirs(home + '/config/codeumbrella')
open(home + '/config/codeumbrella/projects', 'w').write(f'{home}/shop\n{home}/secret\n')
def event(seq, when, name, step, why=None, more=()):
    return dict(dict(more), seq=seq, time=time(when), event=name, step=step, **(dict(why=why) if why else {}))
def run(n, status, at, since, events, log=(), traces=(), place='shop'):
    rid = f'run-1764583200-{n:04}'
    d = f'{home}/{place}/.codeumbrella/runs/{rid}'
    os.makedirs(d)
    json.dump(dict(task=f'Task {n}', status=status, at=at, since=time(since), note=''), open(d + '/state.json', 'w'))
    with open(d + '/events.jsonl', 'w') as f:
        f.write(''.join(json.dumps(event(seq, *e)) + '\n' for seq, e in enumerate(events, 1)))
    with open(d + '/log.jsonl', 'w') as f:
        f.write(''.join(json.dumps(x) + '\n' for x in log))
    for step in traces:
        open(f'{d}/{step}.1.trace.jsonl', 'w').close()
    return f'{place}/{rid}'
def items(key):
    r = facts.record(key)
    assert r, key
    assert not any(i['bad'] or i['dollars'] for i in r['items'] if i['kind'] == 'wait'), r['items']
    return [(i['kind'], i['step'], i['start'], i['end']) for i in r['items']]
def names(key):
    return [i['name'] for i in facts.record(key)['items'] if i['kind'] == 'wait']
def texts(key):
    return [i['text'] for i in facts.record(key)['items'] if i['kind'] == 'wait']

# A step that waits for the load. It is not at work.
load = run(1, 'Running', 'build', '10:00:00', [('10:00:00', 'waits', 'build', 'load', LOAD)])
assert items(load) == [('wait', 'build', ms('10:00:00'), None)], items(load)
assert names(load) == [BUSY], names(load)
assert all(x in texts(load)[0] for x in ('12.5', '7.5', '10')) and MAXIMUM not in texts(load)[0], texts(load)

# An event of an earlier version has no cause. It is a wait for the position.
old = run(2, 'Running', 'test_before', '10:00:00', [('10:00:00', 'waits', 'test_before')])
assert items(old) == [('wait', 'test_before', ms('10:00:00'), None)], items(old)
assert names(old) == [POSITION], names(old)
assert texts(old) == [ONE_TEST], texts(old)

# After the wait, the step is at work. The wait ended at its maximum.
works = run(3, 'Running', 'build', '10:05:00', [('10:00:00', 'waits', 'build', 'load', LOAD), ('10:05:00', 'took_position', 'build', 'load', dict(at_maximum=True))])
want = [('wait', 'build', ms('10:00:00'), ms('10:05:00')), ('worker', 'build', ms('10:05:00'), None)]
assert items(works) == want, items(works)
assert all(x in texts(works)[0] for x in ('12.5', '7.5', '10', MAXIMUM)), texts(works)

# A fan where the only part that started waits. Then a fan where a different part works.
part = [('10:00:00', 'waits', 'check_tests', 'position')]
alone = run(4, 'Running', 'check', '09:59:00', part)
assert [x[:2] for x in items(alone)] == [('wait', 'check_tests')], items(alone)
assert texts(alone) == [ONE_TEST], texts(alone)
busy = run(5, 'Running', 'check', '09:59:00', part, traces=['check_review'])
assert sorted(x[:2] for x in items(busy)) == [('wait', 'check_tests'), ('worker', 'check')], items(busy)
assert all(x[3] is None for x in items(busy)), items(busy)
assert ('worker', 'check', ms('09:59:00'), None) in items(busy), items(busy)

# The different part has only a `trace` of an earlier start of the fan. So no part works.
again = run(10, 'Running', 'check', '09:59:00', part, traces=['check_review'])
before = ms('09:50:00') / 1000
os.utime(f'{home}/shop/.codeumbrella/runs/{again[5:]}/check_review.1.trace.jsonl', (before, before))
assert [x[:2] for x in items(again)] == [('wait', 'check_tests')], items(again)

# A finished step. In a log of an earlier version, `seconds` includes the wait.
ended = [('10:00:00', 'waits', 'plan', 'load'), ('10:05:00', 'took_position', 'plan', 'load')]
want = [('wait', 'plan', ms('10:00:00'), ms('10:05:00')), ('worker', 'plan', ms('10:05:00'), ms('10:10:00'))]
for n, seconds in ((6, 300), (7, 600)):
    line = dict(step='plan', ok=True, time=time('10:10:00'), seconds=seconds, worker_seconds=300, summary='x')
    key = run(n, 'Done', 'plan', '10:05:00', ended, [line])
    assert items(key) == want, (seconds, items(key))

# A stop during a wait ends the wait.
stop = run(8, 'Stopped', 'build', '10:00:00', [('10:00:00', 'waits', 'build', 'load'), ('10:03:00', 'stopped', 'build', 'person_stop')])
assert items(stop) == [('wait', 'build', ms('10:00:00'), ms('10:03:00'))], items(stop)

# A hidden project shows the wait, and no text.
run(9, 'Running', 'build', '10:00:00', [('10:00:00', 'waits', 'build', 'load', LOAD)], place='secret')
got = facts.data(facts.Known, ['secret'])
assert not got['unread'], got['unread']
secret = next(r for r in got['runs'] if r['project'] == 'secret')
assert [i['kind'] for i in secret['items']] == ['wait'] and secret['hidden'], secret
assert 'Task 9' not in json.dumps(got), 'the text of a hidden project'
assert '12.5' not in json.dumps(secret), secret

# Only the runs with no work count as paused: the runs 1, 2, 4 and 10.
count = {p['name']: p['paused'] for p in got['factory']['projects']}
assert count == dict(shop=4, secret=1), count

# The AI gets the wait as an open wait.
told = facts.brief(dict(got, number=lambda key: 1))
assert any(BUSY in l and 'STILL OPEN' in l for l in told), told

# Two tries of one step. The second try waits two times. Its work starts after its last wait.
# In a log of an earlier version, `seconds` includes the waits.
twice = [('10:00:00', 'waits', 'test_before', 'load'), ('10:05:00', 'took_position', 'test_before', 'load'),
         ('10:10:00', 'waits', 'test_before', 'load'), ('10:12:00', 'took_position', 'test_before', 'load'),
         ('10:12:00', 'waits', 'test_before', 'position'), ('10:15:00', 'took_position', 'test_before', 'position')]
want = [('wait', ms('10:00:00'), ms('10:05:00')), ('worker', ms('10:05:00'), ms('10:10:00')), ('wait', ms('10:10:00'), ms('10:12:00')),
        ('wait', ms('10:12:00'), ms('10:15:00')), ('worker', ms('10:15:00'), ms('10:20:00'))]
for n, seconds in ((11, 300), (12, 600)):
    log = [dict(step='test_before', ok=ok, time=time(at), seconds=seconds, worker_seconds=300, summary='x') for ok, at in ((False, '10:10:00'), (True, '10:20:00'))]
    key = run(n, 'Done', 'test_before', '10:15:00', twice, log)
    assert [(x[0], *x[2:]) for x in items(key)] == want, (seconds, items(key))

# A command step has no worker, and its work starts after its wait too.
line = dict(step='take_master', ok=False, time=time('10:06:00'), seconds=360, summary='x')
key = run(13, 'Stopped', 'take_master', '10:05:00', [('10:00:00', 'waits', 'take_master', 'load'), ('10:05:00', 'took_position', 'take_master', 'load')], [line])
want = [('wait', 'take_master', ms('10:00:00'), ms('10:05:00')), ('command', 'take_master', ms('10:05:00'), ms('10:06:00'))]
assert items(key) == want, items(key)

# Each started part of an open fan waited. So its work starts at the first end of a wait.
parts = [('10:00:00', 'waits', 'check_tests', 'load'), ('10:00:00', 'waits', 'check_review', 'load'),
         ('10:03:00', 'took_position', 'check_review', 'load'), ('10:05:00', 'took_position', 'check_tests', 'load')]
key = run(14, 'Running', 'check', '09:59:00', parts, traces=['check_tests', 'check_review'])
assert [x for x in items(key) if x[0] == 'worker'] == [('worker', 'check', ms('10:03:00'), None)], items(key)

# A repair on the next day. The wait ends at the last sign of life, and not before its start.
NEXT = '2025-12-02T10:00:00Z'
start = ('10:00:00', 'waits', 'build', 'load')
for n, alive, end in ((15, time('10:01:00'), '10:01:00'), (16, time('09:59:00'), '10:00:00'), (17, None, NEXT)):
    key = run(n, 'Stopped', 'build', '10:00:00', [start, (NEXT, 'repaired', 'build', None, dict(last_alive=alive)), (NEXT, 'stopped', 'build', 'kill')])
    assert items(key) == [('wait', 'build', ms('10:00:00'), ms(end))], (alive, items(key))
for n, name in ((18, 'resumed'), (19, 'closed'), (20, 'done')):
    key = run(n, 'Stopped', 'build', '10:00:00', [start, (NEXT, name, 'check')])
    assert items(key) == [('wait', 'build', ms('10:00:00'), ms(NEXT))], (name, items(key))

# A run with an earlier file `alive` is dead. It does not wait and does not work.
key = run(21, 'Running', 'build', '10:00:00', [start])
alive = f'{home}/shop/.codeumbrella/runs/{key[5:]}/alive'
open(alive, 'w').close()
last = ms('10:02:00') / 1000
os.utime(alive, (last, last))
assert items(key) == [('wait', 'build', ms('10:00:00'), ms('10:02:00'))], items(key)
count = {p['name']: p['paused'] for p in facts.data(facts.Known, ['secret'])['factory']['projects']}
assert count == dict(shop=4, secret=1), count
";

/// Runs a script of this file with `python3`.
#[allow(clippy::print_stderr)]
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("waits");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", script]);
    match command.arg(root).arg(&*home).output() {
        Ok(out) => assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(error) if env::var_os("CI").is_none() => eprintln!("skipped: no python3: {error}"),
        Err(error) => panic!("no python3: {error}"),
    }
}

#[test]
fn grafana_shows_the_load_and_the_time_that_each_run_waits() {
    python(GRAFANA);
}

#[test]
fn hollis_shows_the_two_waits_as_a_wait_and_not_as_work() {
    python(HOLLIS);
}
