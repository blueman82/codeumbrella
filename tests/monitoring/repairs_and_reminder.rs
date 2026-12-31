//! Tests of the repairs after a merge, and of the message about a question
//! that waits. They give simulated runs to `scripts/metrics-exporter` with
//! `python3 -I`. No worker, no AI, no network and no true message.
//!
//! A test that needs `python3` prints one line and ends good if it cannot
//! run. But with the value `CI` in the environment, it fails.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

/// Builds the database of two projects, and runs the queries of the two panels.
const REPAIRS: &str = r"
import json, os, sqlite3, subprocess, sys
root, home = sys.argv[1:]
home = os.path.realpath(home)
db = home + '/metrics.db'
TOTAL, EACH = 'Repairs after a merge', 'Repairs of each merged run'
ONE, TWO, GONE = 'run-1764583200-0001', 'run-1764583200-0002', 'run-1764500000-0007'
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
panels = json.load(open(root + '/monitoring/grafana/dashboards/codeumbrella.json'))['panels']

def run(project, n, status, task, queue=None):
    d = f'{home}/{project}/.codeumbrella/runs/run-1764583200-{n:04}'
    os.makedirs(d)
    with open(d + '/state.json', 'w') as f:
        json.dump(dict(task=task, status=status, at='clean_up', note='', since=''), f)
    with open(d + '/events.jsonl', 'w') as f:
        f.write(json.dumps(dict(seq=1, time='2025-12-01T10:00:00Z', event='started', tool='claude', queue_file=queue)) + '\n')

def answers():
    command = [sys.executable, '-I', root + '/scripts/metrics-exporter', '--once', '--no-notify', '--db', db]
    command += ['--project', home + '/shop', '--project', home + '/secret', '--hide-text', 'secret']
    subprocess.run(command, check=True, env=place)
    base, found, group = sqlite3.connect(db), {}, ''
    for p in panels:
        group = p['title'] if p['type'] == 'row' else group
        if p['title'] not in (TOTAL, EACH):
            continue
        assert group == 'Quality', (p['title'], group)
        assert p['type'] == ('stat' if p['title'] == TOTAL else 'table'), p['type']
        assert p.get('description'), p['title']
        target, = p['targets']
        assert target['rawQueryText'] == target['queryText'], p['title']
        q = base.execute(target['queryText'])
        names = [d[0] for d in q.description]
        assert p['title'] not in found, 'two panels with one title'
        found[p['title']] = [dict(zip(names, r)) for r in q]
    base.close()
    assert set(found) == {TOTAL, EACH}, set(found)
    return found[TOTAL], found[EACH]

# With no repair, the number is 0 and the table is empty.
run('shop', 1, 'Done', 'First task')
run('secret', 1, 'Done', 'Hidden words')
total, each = answers()
assert total == [dict(repairs_total=0)], total
assert each == [], each

run('shop', 2, 'Done', 'Second task')
# One task that merged, and one task that went back to the queue. It has two runs.
run('shop', 3, 'Done', 'Repair', f'~{ONE}-1-doc-words.txt')
run('shop', 4, 'Stopped', 'Repair', f'~{ONE}-1-doc-words~{ONE}-2-test-time.txt')
run('shop', 5, 'Done', 'Repair', f'~{ONE}-1-doc-words~{ONE}-2-test-time.txt')
# In a chain of names, only the last run id is the source.
run('shop', 6, 'Stopped', 'Repair', f'90-hand~{ONE}-1-doc-words~{TWO}-1-log-text.txt')
# The database does not have the source run.
run('shop', 7, 'Done', 'Repair', f'~{GONE}-1-lock.txt')
# These tasks are no repair.
run('shop', 8, 'Done', 'Part', f'~{TWO}-1-other-parts.txt')
run('shop', 9, 'Done', 'Goal task', 'run-1764583200-0010-01-search-box.txt')
run('shop', 10, 'Done', 'By hand', '10-hand.txt')
run('shop', 11, 'Done', 'By hand', '~run-notes.txt')
run('shop', 12, 'Done', 'By hand', f'~{ONE}-1-doc-words~zz-hand.txt')
run('shop', 13, 'Done', 'By hand')
# A different project has a run with the same id, and a task with the same name.
run('secret', 3, 'Done', 'Hidden repair', f'~{ONE}-1-doc-words.txt')

total, each = answers()
assert total == [dict(repairs_total=5)], total
got = {(r['project'], r['run_id'], r['title'], r['repairs']) for r in each}
shop, secret = home + '/shop', home + '/secret'
want = {(shop, ONE, 'First task', 2), (shop, TWO, 'Second task', 1), (shop, GONE, None, 1), (secret, ONE, None, 1)}
assert got == want and len(each) == 4, each
assert each[0]['repairs'] == 2, 'the run with the most repairs is not the first row'

# A second pass changes no number.
assert answers() == (total, each)

# No panel covers one of the two new panels.
box = lambda p: [p['gridPos'][k] for k in 'xywh']
for new in panels:
    if new['title'] not in (TOTAL, EACH):
        continue
    x, y, w, h = box(new)
    assert x + w <= 24, new['title']
    for p in panels:
        a, b, c, d = box(p)
        apart = x + w <= a or a + c <= x or y + h <= b or b + d <= y
        assert p is new or apart, (new['title'], p['title'])
ids = [p['id'] for p in panels]
assert len(ids) == len(set(ids)), 'two panels with one id'
";

/// Runs the exporter with a simulated `osascript`, and reads its messages.
const REMINDER: &str = r#"
import json, os, sqlite3, subprocess, sys, time
root, home = sys.argv[1:]
home = os.path.realpath(home)
db, sent = home + '/metrics.db', home + '/bin/sent.txt'
now = time.time()
os.makedirs(home + '/bin')
with open(home + '/bin/osascript', 'w') as f:
    f.write('#!/bin/sh\nfor a; do last=$a; done\nprintf "%s\\n" "$last" >> "$(dirname "$0")/sent.txt"\n')
os.chmod(home + '/bin/osascript', 0o755)
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
place['PATH'] = home + '/bin:' + os.environ['PATH']

def ago(hours):
    return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(now - hours * 3600))

def name(n):
    return f'run-1764583200-{n:04}'

def run(n, status, at, since, events=None):
    d = f'{home}/shop/.codeumbrella/runs/{name(n)}'
    os.makedirs(d, exist_ok=True)
    with open(d + '/state.json', 'w') as f:
        json.dump(dict(task='Zebrafish', status=status, at=at, note='', since=since), f)
    if events is None:
        return
    with open(d + '/events.jsonl', 'w') as f:
        for seq, (at, event, step) in enumerate(events, 1):
            f.write(json.dumps(dict(seq=seq, time=at, event=event, step=step)) + '\n')

def messages(*more):
    command = [sys.executable, '-I', root + '/scripts/metrics-exporter', '--once', '--min-free-gb', '0']
    subprocess.run([*command, '--db', db, '--project', home + '/shop', *more], check=True, env=place)
    if not os.path.exists(sent):
        return []
    with open(sent) as f:
        return f.read().splitlines()

# Three questions that wait for 2 hours. The runs 2 and 3 have no event `asked`.
first = [(ago(3), 'asked', 'look_at_tests'), (ago(2.5), 'answered', 'look_at_tests'), (ago(2), 'asked', 'approval')]
run(1, 'Waiting', 'approval', ago(2), first)
run(2, 'Waiting', 'look_at_tests', ago(2))
run(3, 'Waiting', 'look_at_tasks', ago(2), [(ago(4), 'started', None)])
# The new question waits for 45 minutes. Only the question before it is from hours ago.
run(4, 'Waiting', 'approval', ago(0.75), [(ago(5), 'asked', 'look_at_tests'), (ago(4), 'answered', 'look_at_tests'), (ago(0.75), 'asked', 'approval')])
# The run stopped after the answer.
run(5, 'Stopped', 'approval', ago(2), [(ago(3), 'asked', 'approval'), (ago(2), 'answered', 'approval')])
# No time, and a time in the future.
run(6, 'Waiting', 'approval', '')
run(7, 'Waiting', 'approval', ago(-2), [(ago(-2), 'asked', 'approval')])
# The run put the same question two times. The newest one counts.
run(8, 'Waiting', 'look_at_tests', ago(0.5), [(ago(6), 'asked', 'look_at_tests'), (ago(0.5), 'asked', 'look_at_tests')])

got = messages('--no-notify')
assert got == [], got

# The computer slept: the newest sample of the exporter is from 5 hours ago.
base = sqlite3.connect(db)
with base:
    base.execute('UPDATE sleep_samples SET time = ?', (ago(5),))
base.close()

got = messages()
for n, step in ((1, 'approval'), (2, 'look_at_tests'), (3, 'look_at_tasks')):
    text = f'shop {name(n)}: the question {step} waits for your answer'
    assert got.count(text) == 1, (text, got)
assert len(got) == 3, got

# One question gives one message.
assert messages() == got

# The person answers, and the run puts a new question. It gives a new message.
later = [(ago(1.8), 'answered', 'approval'), (ago(1.5), 'asked', 'look_at_tests')]
run(1, 'Waiting', 'look_at_tests', ago(1.5), first + later)
more = messages()
assert more[:3] == got and len(more) == 4, more
assert name(1) in more[3] and 'look_at_tests' in more[3], more
assert not any('Zebrafish' in x for x in more), 'a message has the task text'
"#;

/// Runs a script of this file with `python3`.
#[allow(clippy::print_stderr)]
fn python(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("repairs");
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
fn the_dashboard_counts_the_repairs_after_a_merge() {
    python(REPAIRS);
}

#[test]
fn a_question_that_waits_for_one_hour_gives_one_message() {
    python(REMINDER);
}
