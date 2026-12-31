//! Tests of `monitoring/hollis/queue_names.py`, and of the parts of Hollis
//! that use it. No worker, no AI and no network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// The start of each script: a project `shop` with no queue, in a new home
/// folder.
const START: &str = r"
import json, os, re, subprocess, sys, time
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
os.environ['TZ'] = 'Asia/Tokyo'
shop = home + '/shop'
base = shop + '/.codeumbrella/'
queue = base + 'queue/'
os.makedirs(base + 'runs')
open(base + 'graph.yaml', 'w').close()
os.makedirs(config + '/codeumbrella')
open(config + '/codeumbrella/projects', 'w').write(shop + '\n')
os.makedirs(share + '/codeumbrella/hollis')
TIME = r'\d{8}-\d{6}-\d{3}'
import queue_names

def put(name, text=b'Make it.\n'):
    os.makedirs(queue, exist_ok=True)
    with open(queue + name, 'wb') as f:
        f.write(text)

def names():
    return sorted(os.listdir(queue), key=os.fsencode)

def text(name):
    with open(queue + name, 'rb') as f:
        return f.read()

def clear():
    for n in names() if os.path.isdir(queue) else []:
        os.remove(queue + n)

def stamp():
    ms = int(time.time() * 1000)
    day = time.strftime('%Y%m%d-%H%M%S', time.gmtime(ms // 1000))
    return f'{day}-{ms % 1000:03}'

def shape(name, start, end):
    now = lambda m: '<now>' if start <= m[0] <= end else m[0]
    return re.sub(TIME, now, name, count=1)

def everything():
    '''Each entry of the factory folder. No program can read the lock.'''
    found = {}
    for folder, dirs, files in os.walk(base):
        for path in [os.path.join(folder, x) for x in dirs + files]:
            if os.path.islink(path):
                found[path] = 'link to ' + os.readlink(path)
            elif os.path.isdir(path):
                found[path] = 'a folder'
            elif not path.endswith('/auto-start.lock'):
                with open(path, 'rb') as f:
                    found[path] = f.read()
    return found

tool = [sys.executable, '-B', root + '/monitoring/hollis/queue_names.py']

def command(*words, given=''):
    line = [*tool, *words]
    return subprocess.run(line, input=given, capture_output=True, text=True)

def refused(*words, given=''):
    before = everything()
    p = command(*words, given=given)
    assert p.returncode == 1 and p.stderr.strip(), (words, p)
    assert 'Traceback' not in p.stderr, p.stderr
    assert everything() == before, (words, 'a refusal changed a file')
";

/// The card of Hollis tells the position. The person can say `first`.
const CARD: &str = r"
import act
acts = act.Acts(share + '/codeumbrella/hollis', [], 'opus')

def card(**more):
    task = 'Make the page quick'
    q = dict(do='queue', project='shop', text=task, **more)
    return acts.propose(q, 'words', lambda k: k)

def press(said, position, **more):
    was = names() if os.path.isdir(queue) else []
    c = card(**more)
    assert said in c['title'] and position in c['title'], c
    assert 'Make the page quick' in c['text'], c
    now = names() if os.path.isdir(queue) else []
    assert now == was, 'a file before the press'
    told = acts.press(c['id'])
    assert position in told, told
    new = [n for n in names() if n not in was]
    assert len(new) == 1 and len(names()) == len(was) + 1, names()
    want = '~*' + TIME + r'-make-the-page-quick\.txt'
    assert re.fullmatch(want, new[0]), new
    at = int(position.split()[1])
    assert names()[at - 1] == new[0], (position, names())
    assert text(new[0]) == b'Make the page quick\n', new

press('last', 'task 1 of 1')
clear()
put('76-one.txt')
put('~two.txt')
press('last', 'task 3 of 3')
press('last', 'task 4 of 4', place='last')
press('first', 'task 1 of 5', place='first')
press('first', 'task 1 of 6', place='first')

# A task that comes after the card changes the position.
c = card()
assert 'task 7 of 7' in c['title'], c
put('~~~~other.txt')
told = acts.press(c['id'])
assert 'task 8 of 8' in told, told
last = names()[-1]
assert last.endswith('-make-the-page-quick.txt'), names()

def no_card(**more):
    was = everything()
    try:
        got = card(**more)
    except act.Refused as e:
        assert str(e).strip(), more
    else:
        raise AssertionError(f'a card for {more}: {got}')
    assert acts.card is None and everything() == was, more

for value in ('middle', 'FIRST', 1, ['first']):
    no_card(place=value)
# No name of this rule sorts before a dot.
put('.a')
no_card(place='first')
card(place='last')

# The AI gets the word for the position.
with open(root + '/monitoring/hollis/server.py') as f:
    rules = f.read()
for value in ('first', 'last'):
    assert f'\x22place\x22:\x22{value}\x22' in rules, value
";

/// Each new fault of the night check goes after each task that waits.
const NIGHT: &str = r"
import check_night
known = home + '/known'
for n in ('76-one.txt', '~20990101-000000-000-x.txt', '~two.txt'):
    put(n)
was = names()
found = [(f'Fault {n} of a page', 'robot') for n in 'ba']
start = stamp()
assert check_night.save(shop, found, known) == found
end = stamp()
new = names()[3:]
assert names()[:3] == was, names()
want = [f'hollis-fault-{n}-of-a-page.txt' for n in 'ba']
assert [n.split('-', 3)[3] for n in new] == want, new
assert shape(new[0], start, end) == '~~<now>-' + want[0], new
for (fault, _), name in zip(found, new):
    assert fault.encode() in text(name), name
with open(known) as f:
    kept = json.load(f)
assert kept == {fault: n for (fault, _), n in zip(found, new)}, kept
assert check_night.save(shop, found, known) == []
assert names() == was + new, names()
";

/// A chat adds a task with one command.
const ADD: &str = r"
start = stamp()
p = command('add', shop, 'Make the café  page!', given='Make it.')
end = stamp()
assert p.returncode == 0, p.stderr
name = names()[0]
want = '<now>-make-the-caf-page.txt'
assert shape(name, start, end) == want, name
said = [f'Added: {name}', 'Position: 1 of 1']
assert p.stdout.splitlines() == said, p.stdout
assert text(name) == b'Make it.\n', text(name)
p = command('add', shop, 'b', '--first', given='Make b.\n')
assert p.returncode == 0, p.stderr
said = [f'Added: {names()[0]}', 'Position: 1 of 2']
assert p.stdout.splitlines() == said and names()[1] == name, p.stdout
assert text(names()[0]) == b'Make b.\n', names()
p = command('add', shop, '!!', given='Make c.\n')
assert p.returncode == 0 and names()[2].endswith('-task.txt'), names()

refused('add', shop, 'x', given=' \n')
refused('add', home, 'x', given='Make it.\n')
assert not os.path.exists(home + '/.codeumbrella'), 'a new factory folder'
clear()
os.rmdir(queue)
os.makedirs(home + '/other')
os.symlink(home + '/other', queue[:-1])
refused('add', shop, 'x', given='Make it.\n')
assert os.listdir(home + '/other') == [], 'a task went through a link'
";

/// Eight chats add a task at the same moment.
const TOGETHER: &str = r"
os.makedirs(queue)
clean = set(everything())
line = [*tool, 'add', shop, 'same']
pipe = subprocess.PIPE
chats = [subprocess.Popen(line, stdin=pipe, stdout=pipe) for _ in range(8)]
for n, p in enumerate(chats):
    p.stdin.write(f'Task {n}\n'.encode() * 900)
    p.stdin.close()
said = [p.stdout.read().decode().splitlines()[0] for p in chats]
assert [p.wait() for p in chats] == [0] * 8, said
assert sorted(said) == [f'Added: {n}' for n in names()], (said, names())
want = [f'Task {n}\n'.encode() * 900 for n in range(8)]
assert sorted(text(n) for n in names()) == want, names()
more = set(everything()) - clean
assert more == {queue + n for n in names()}, more
";

/// The first name of a queue, and the name that a new first task gets.
const FIRST: &str = r"
rows = [
    ('76-a', '<now>-b'),
    ('~a', '<now>-b'),
    ('run-1795000000-0002-01-x', '<now>-b'),
    ('20990101-000000-000-x', '<now>-b'),
    ('20200101-000000-000-x', '20191231-235959-999-b'),
    ('01-a', '0-<now>-b'),
    ('0-x', '0-<now>-b'),
    ('0-20200101-000000-000-x', '0-20191231-235959-999-b'),
    ('0-00-a', '0-0-<now>-b'),
]
for first, want in rows:
    clear()
    put(first + '.txt')
    put('~~z.txt')
    start = stamp()
    p = command('add', shop, 'b', '--first', given='Make b.\n')
    end = stamp()
    assert p.returncode == 0, (first, p.stderr)
    assert names()[1:] == [first + '.txt', '~~z.txt'], names()
    assert shape(names()[0], start, end) == want + '.txt', (first, names())
clear()
put('.a')
refused('add', shop, 'b', '--first', given='Make b.\n')
";

/// The dashboard counts a follow-up task with a new name as a repair. Its
/// source is the run id before `.txt`. The names of earlier versions count
/// too.
const REPAIRS: &str = r"
import sqlite3
ONE, TWO = 'run-1764583200-0001', 'run-1764583200-0002'
day = '20261231-003512-'
log_text = f'{day}101-log-text.{TWO}.txt'
other_parts = f'~{day}102-other-parts.{TWO}.txt'

def run(n, name=None):
    folder = f'{base}runs/run-1764583200-{n:04}'
    os.makedirs(folder)
    state = dict(task='x', status='Done', at='clean_up', note='', since='')
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    line = dict(seq=1, time='2025-12-01T10:00:00Z', event='started')
    line.update(tool='claude', queue_file=name)
    with open(folder + '/events.jsonl', 'w') as f:
        f.write(json.dumps(line) + '\n')

again = f'~{day}105-test-time.{ONE}.txt'
repairs = [log_text, f'{day}104-doc-words.{ONE}.txt', again, again]
repairs += [f'~{ONE}-1-lock.txt']
# A task by hand can have a run id in its words. It is no repair.
others = [other_parts, f'{day}106-complete-{ONE}.txt', f'{day}107-b.txt']
others += [f'{ONE}-01-goal.txt', f'~{day}108-c.txt', None, None]
for n, name in enumerate(repairs + others, 1):
    run(n, name)

db = home + '/metrics.db'
line = [sys.executable, '-I', root + '/scripts/metrics-exporter', '--once']
line += ['--no-notify', '--db', db, '--project', shop]
subprocess.run(line, check=True)
with open(root + '/monitoring/grafana/dashboards/codeumbrella.json') as f:
    panels = {p['title']: p for p in json.load(f)['panels']}

def rows(title):
    query = panels[title]['targets'][0]['queryText']
    data = sqlite3.connect(db)
    data.row_factory = sqlite3.Row
    found = [dict(r) for r in data.execute(query)]
    data.close()
    return found

total = rows('Repairs after a merge')
assert total == [dict(repairs_total=4)], total
each = rows('Repairs of each merged run')
got = [(r['run_id'], r['repairs']) for r in each]
assert got == [(ONE, 3), (TWO, 1)], each
";

/// Runs the scripts with `python3`, as one script.
fn python(scripts: &[&str]) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("queue-names");
    let script = format!("{START}{}", scripts.concat());
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &script]);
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

#[test]
fn the_card_tells_the_position_and_the_person_can_say_first() {
    python(&[CARD]);
}

#[test]
fn a_fault_of_the_night_goes_after_each_task_that_waits() {
    python(&[NIGHT]);
}

#[test]
fn a_chat_adds_a_task_with_one_command() {
    python(&[ADD]);
}

#[test]
fn eight_chats_at_the_same_moment_get_eight_names() {
    python(&[TOGETHER]);
}

#[test]
fn a_new_first_task_sorts_before_each_first_name() {
    python(&[FIRST]);
}

#[test]
fn the_dashboard_counts_the_repairs_with_the_new_names() {
    python(&[REPAIRS]);
}
