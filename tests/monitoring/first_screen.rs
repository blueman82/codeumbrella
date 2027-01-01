//! Tests of the tasks on the first screen of Hollis. No worker, no AI and no
//! network.
//!
//! With no `python3` or no `node`, a test prints one line and ends good. But
//! with the value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

/// A simulated factory. `task` makes a task that started `age` seconds ago, and
/// the clock does not move, so each limit is exact. `since` is the age of its
/// last step, and `events` are the lines of its file `events.jsonl`.
const FACTORY: &str = r"
import json, os, sys, time
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
import facts

NOW, DAY, RUNS = int(time.time()), 86400, []
time.time = lambda: NOW
folder = home + '/shop/.codeumbrella/runs/'
shop = dict(name='shop', hidden=False, runs=folder)

def iso(age):
    shape = '%Y-%m-%dT%H:%M:%S.000001Z'
    return time.strftime(shape, time.gmtime(NOW - age))

def event(name, age):
    return dict(event=name, time=iso(age))

def task(status, age, since=None, events=()):
    rid = f'run-{NOW - age}-{len(RUNS):04}'
    state = dict(status=status, task='A task', at='build')
    if since is not None:
        state.update(since=iso(since))
    if events:
        os.makedirs(folder + rid)
        with open(folder + rid + '/events.jsonl', 'w') as f:
            f.writelines(json.dumps(e) + '\n' for e in events)
    RUNS.append((shop, rid, state))
    return 'shop/' + rid

def read(place, rid, state, plain):
    found = dict(id='shop/' + rid, name=rid, items=[1])
    return dict(found, status=state['status'])

def screen():
    got = facts.data(facts.Known)
    return got, [r['id'] for r in got['runs']]

facts.projects = lambda hidden=(): [shop]
facts.every_run = lambda places: list(RUNS)
facts.normal = lambda places: {}
facts.paused = lambda place, state: False
facts.port = lambda number: False
facts.read_run = read
";

const STOPPED: &str = r"
for active, many in ((0, 10), (3, 10), (8, 10), (10, 10), (0, 40)):
    RUNS.clear()
    for n in range(active):
        task('Running', 60 + n)
    stopped = [task('Stopped', 2000 * n + 900) for n in range(many - 1)]
    stopped.append(task('Stopped', DAY - 1))
    late = task('Stopped', DAY)
    got, ids = screen()
    assert set(stopped) <= set(ids), (active, many, ids)
    assert late not in ids, (active, many, ids)
    assert len(ids) == min(active, 8) + many, (active, many, ids)
    assert got['more'] == max(0, active - 8), (active, got['more'])
";

/// Each task started 30 hours ago. The last value is the age of its stop, or
/// `None` if the first screen does not show the task.
const STOP_TIME: &str = r"
H = 3600
first = [event('stopped', 26 * H), event('resumed', 25 * H)]
cases = (
    (H, [], H),
    (DAY - 1, [], DAY - 1),
    (DAY, [], None),
    (25 * H, [], None),
    (None, [], None),
    # The last step was long, so its start is not the time of the stop.
    (29 * H, [event('stopped', H)], H),
    (29 * H, [event('stopped', 25 * H)], None),
    (29 * H, [event('stopped', 25 * H), event('closed', H)], None),
    # The task stopped two times.
    (29 * H, [*first, event('stopped', H)], H),
    # The last stop has no event.
    (H, first, H),
    # A bad line does not hide the task.
    (H, [dict(event='stopped')], H),
    (H, [dict(event='stopped', time='x')], H),
    (H, [dict(event='stopped', time=5)], H),
    (H, [dict(time=iso(H))], H),
)
keys = [task('Stopped', 30 * H, c[0], c[1]) for c in cases]
found = {r['id']: r.get('stopped') for r in screen()[0]['runs']}
for key, case in zip(keys, cases):
    age = case[2]
    assert (key in found) == (age is not None), (case, found)
    if age is not None:
        assert found[key] == (NOW - age) * 1000, (case, found[key])
# The 24 hours of a merged task count from its start. The stopped task uses no
# position of a merged task.
for many in (3, 8):
    RUNS.clear()
    done = [task('Done', 600 * n + 600) for n in range(many)]
    stop = task('Stopped', 31 * H, H)
    task('Done', 31 * H, H)
    ids = screen()[1]
    assert ids == done[:6] + [stop], (many, ids)
";

/// A line of `events.jsonl` with very deep nesting does not count. Each other
/// line counts, also after it, and all tasks show.
const DEEP: &str = r"
H, many = 3600, 100_000
deep = '[' * many + ']' * many
first = json.dumps(event('stopped', 25 * H))
last = json.dumps(event('stopped', H))
cases = (
    (H, [deep], H),
    (29 * H, [deep, last], H),
    (29 * H, [last, deep], H),
    (29 * H, [first, deep, last], H),
    (29 * H, [first, deep], None),
)
keys = []
for since, rows, _ in cases:
    keys.append(task('Stopped', 30 * H, since))
    where = folder + keys[-1][len('shop/'):]
    os.makedirs(where)
    with open(where + '/events.jsonl', 'w') as f:
        f.write('\n'.join(rows) + '\n')
other = task('Stopped', 2 * H)
found = {r['id']: r.get('stopped') for r in screen()[0]['runs']}
for n, (key, case) in enumerate(zip(keys, cases)):
    age = case[2]
    want = None if age is None else (NOW - age) * 1000
    assert (key in found) == (age is not None), (n, found)
    assert found.get(key) == want, (n, found.get(key), want)
assert found.get(other) == (NOW - 2 * H) * 1000, found
";

const MERGED: &str = r"
merged = [task('Done', 600 * n + 600) for n in range(8)]
ids = screen()[1]
assert ids == merged[:6], ids
# A stopped task needs no position of a merged task.
stop = task('Stopped', DAY - 1)
ids = screen()[1]
assert ids == merged[:6] + [stop], ids
# Six newer tasks use all positions.
RUNS.clear()
newer = [task('Stopped', 60 + n) for n in range(6)]
task('Done', DAY - 1)
ids = screen()[1]
assert ids == newer, ids
# With a free position, a merged task has the limit of 24 hours.
RUNS.clear()
work, last = task('Running', 60), task('Done', DAY - 1)
task('Done', DAY)
ids = screen()[1]
assert ids == [work, last], ids
";

const ORDER: &str = r"
stop, done = task('Stopped', 10), task('Done', 20)
work, asks = task('Running', 30), task('Waiting', 3 * DAY)
ids = screen()[1]
assert ids == [asks, work, stop, done], ids
";

const MEMORY: &str = r"
for n in range(8):
    task('Done', 600 * n + 600)
task('Stopped', DAY)
got, ids = screen()
all_ = {'shop/' + rid for _, rid, _ in RUNS}
kept = {r[6] for p in got['factory']['projects'] for r in p['runs']}
assert kept == all_, kept
told = facts.past(dict(got, number=lambda key: 1))
older = [l for l in told if 'OLDER TASK' in l]
assert len(ids) == 6 and len(older) == 3, (ids, told)
";

const TOLD: &str = r"
old = [task('Done', DAY * n) for n in (2, 3, 4, 5)]
got, ids = screen()
assert ids == old[:3], ids
assert got['hours'] == 24, got['hours']
assert got['older'] is True, got['older']
new = task('Stopped', 60)
got, ids = screen()
assert ids == [new], ids
assert got['hours'] == 24, got['hours']
assert got['older'] is False, got['older']
";

/// A project with one run that waits at a question, and the file `others.txt`.
/// All ages are in minutes, and the clock does not move. `who` tells who
/// answers the question: `gate` is the person, and `chat` is a chat. It reads
/// the page, the count of the project and the signal for the phone. It also
/// reads the numbers page, and the line of a queue task that waits for the run.
/// `waiting` is the number of the exporter, which counts each run that waits.
const MARKS: &str = r"
import json, os, shutil, sys, time, types
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
config, share = home + '/config', home + '/share'
os.environ.update(HOME=home, XDG_CONFIG_HOME=config, XDG_DATA_HOME=share)
import act, facts, push

NOW = int(time.time())
time.time = lambda: NOW
facts.port = lambda number: False
data, rid = share + '/codeumbrella/hollis', 'run-1764586800-0001'
key, folder = 'shop/' + rid, f'{home}/shop/.codeumbrella/runs/{rid}'
others, queue = data + '/others.txt', home + '/shop/.codeumbrella/queue'
for d in (folder, data, queue, config + '/codeumbrella'):
    os.makedirs(d)
with open(config + '/codeumbrella/projects', 'w') as f:
    f.write(home + '/shop\n')
with open(queue + '/next.txt', 'w') as f:
    f.write('The next one\n')
cause = f'the run {rid} of a.txt has the status Waiting'
facts.held = lambda *_: {'next.txt': cause}
facts.EXPORTER = 'file://' + home + '/metrics'

def count(waiting, names=()):
    with open(home + '/metrics', 'w') as f:
        f.write('codeumbrella_questions_waiting{} %d.0\n' % waiting)
    facts.CACHE.clear()
    charts = {c['title']: c['rows'] for c in facts.numbers(names)}
    return charts['Questions that wait']

def iso(age):
    return time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(NOW - age * 60))

def mark(*rows):
    with open(others, 'w') as f:
        f.writelines(row + '\n' for row in rows)

def who(step='look_at_tests', asked=5, hidden=False, waiting=1, **more):
    state = dict(task='A task', status='Waiting', at=step, note='Look')
    state.update(since=iso(asked), **more)
    with open(folder + '/state.json', 'w') as f:
        json.dump(state, f)
    with open(folder + '/events.jsonl', 'w') as f:
        ask = dict(seq=1, event='asked', step=step, time=iso(asked))
        f.write(json.dumps(ask) + '\n')
    facts.CACHE.clear()
    names = ['shop'] if hidden else []
    place = facts.projects(names)[0]
    assert place['hidden'] == hidden, place
    run = facts.read_run(place, rid, state, facts.Known)
    kind = run['items'][-1]['kind']
    all_ = facts.factory([place], [(place, rid, state)], facts.Known)
    shop = all_['projects'][0]
    status = shop['runs'][0][1]
    assert status == dict(gate='Waiting', chat='Chat')[kind], (status, kind)
    if not hidden:
        told = str(shop['held'])
        assert ('your answer' in told) == (kind == 'gate'), (told, kind)
        assert ('chat' in told) == (kind == 'chat'), (told, kind)
    acts = types.SimpleNamespace(order=None)
    signal = push.Push(data, None, acts, names).look()
    assert bool(signal) == (kind == 'gate'), (signal, kind)
    got, want = count(waiting, names), max(0, waiting - (kind == 'chat'))
    assert got == [[want]], (got, want, kind)
    return kind
";

const MARKED: &str = r"
assert who() == 'gate', 'there is no file'
good = f'{rid} {iso(5)}'
mark(good)
for step in ('look_at_tests', 'approval', 'look_at_tasks'):
    for hidden in (False, True):
        assert who(step, hidden=hidden) == 'chat', (step, hidden)
assert who(goal='run-1-1') == 'gate', 'a task of a goal'
# The number of the exporter can be older than the mark.
for waiting in (0, 1, 3):
    assert who(waiting=waiting) == 'chat', waiting

# These lines are no mark.
for row in (
    rid,
    f'{rid} soon',
    f'{rid} 2026-13-45T10:00:00Z',
    f'{rid} {iso(-10)}',
    f'{rid} {iso(5)[:-1]}',
    f'{rid} {iso(5)[:-1]}+00:00',
    f'{rid} {iso(5)[:16]}',
    f'{rid} {iso(5)[:10]}',
    f'{good} today',
    f'{rid}0 {iso(5)}',
    f'The run {rid} {iso(5)}',
):
    mark(row)
    assert who() == 'gate', row
    mark(row, good)
    assert who() == 'chat', ('the good line after', row)

# A line can name a file with run ids. That file can have words of a worker.
with open(home + '/theirs', 'w') as f:
    f.write(good + '\n')
mark(home + '/theirs')
assert who() == 'gate', 'a mark in a different file'

# A line that is no text does not stop the page.
with open(others, 'wb') as f:
    f.write(b'\xff\xfe\n' + good.encode() + b'\n')
assert who() == 'chat', 'a good mark after a bad line'

# Three runs wait, and two of them have a mark.
for n in '23':
    shutil.copytree(folder, folder[:-1] + n)
mark(good, good.replace(rid, rid[:-1] + '2'))
assert count(3) == [[1]], count(3)
";

/// The time starts at the question. If the chat wrote its first mark later,
/// the time starts at that mark.
const MARK_TIME: &str = r"
for age, asked, want in (
    (500, 59, 'chat'),
    (500, 61, 'gate'),
    (5, 70, 'chat'),
    (59, 200, 'chat'),
    (61, 200, 'gate'),
):
    mark(f'{rid} {iso(age)}')
    assert who(asked=asked) == want, (age, asked)

# A second mark for the same question gives no more time.
rows = [f'{rid} {iso(61)}', f'{rid} {iso(5)}']
for two in (rows, rows[::-1]):
    mark(*two)
    assert who(asked=200) == 'gate', two
    # A new question of the same run gets its own time.
    assert who(asked=20) == 'chat', two
";

const MARKED_GOAL: &str = r"
tasks = {f'{rid}-01-a.txt': 1}
mark(f'{rid} {iso(500)}')
for step in ('look_at_tasks', 'approve_goal'):
    assert who(step, goal_tasks=tasks) == 'chat', step
    g = facts.goal(key)
    got = g['step'], g['you'], g['asks']
    assert got == ('A chat answers this', [], False), got
assert who('approve_goal', asked=61, goal_tasks=tasks) == 'gate'
g = facts.goal(key)
assert g['asks'] and g['you'][0]['do'] == 'chat', g
assert g['step'] != 'A chat answers this', g
";

/// The mark gives no answer. The person gets the same card as before, and an
/// `order` of Hollis does not touch the run, also after the 60 minutes. A line
/// with no good time also keeps the `order` away.
const MARKED_CARD: &str = r"
acts = act.Acts(data, [], 'opus')
def card(**q):
    acts.propose(q, 'words', lambda k: k)
    return acts.card
for row, age in (
    (f'{rid} {iso(5)}', 5),
    (f'{rid} {iso(500)}', 500),
    (f'{rid} {iso(5)[:16]}', 5),
    (rid, 5),
):
    mark(row)
    who(asked=age)
    c = card(do='answer', task=key, step='look_at_tests', yes=True)
    assert c['args'] == ['answer', rid, 'look_at_tests', 'yes'], c
    assert any('a chat' in w for w in c['wait']), c
    c = card(do='answer', task=key, yes=False, text='Not good.')
    assert c['args'][:4] == ['answer', rid, 'look_at_tests', 'no'], c
    try:
        card(do='order', tasks=[key])
    except act.Refused as e:
        assert 'A chat' in str(e), e
    else:
        raise AssertionError('the order took a run of a chat')
with open(folder + '/state.json') as f:
    assert json.load(f)['status'] == 'Waiting'
assert not os.path.exists(folder + '/pressed.jsonl')
";

/// The start of each script for the page. `page` is the module with the rules.
/// `WRITE` tells the person that plain words are an answer too.
const PAGE: &str = r"
import assert from 'node:assert/strict';
import { pathToFileURL } from 'node:url';
const page = await import(pathToFileURL(process.argv[1]).href);
const HOUR = 36e5;
const WRITE = 'Or write what must change, and I pick yes or no.';
";

/// The stopped tasks come in with the first stop first, so the page must sort
/// them. The sequence of their starts is the opposite one. `unsent` is the count
/// of active tasks that the server does not send.
const TEN: &str = r"
const make = (mood, n) => Array.from({ length: n }, (_, k) => ({
  id: mood + k, mood, began: 1000 * (n - k),
  stopped: mood === 'stopped' ? 1e6 + 1000 * k : null,
}));
for (const busy of [0, 3, 6, 8, 9]) {
  const active = make('work', busy), stopped = make('stopped', 10);
  const all = [...active, ...stopped], got = page.shareOut(all, 0);
  const own = Math.min(3, Math.max(0, 8 - busy));
  const newest = [...stopped].reverse();
  const streams = [...active.slice(0, 8), ...newest.slice(0, own)];
  assert.deepEqual(got.streams, streams, `streams with ${busy} active`);
  assert.deepEqual(got.rest, newest.slice(own), `rest with ${busy} active`);
  for (const unsent of [0, 2]) {
    const { more } = page.shareOut(all, unsent);
    const at = `more with ${busy} active and ${unsent} not sent`;
    assert.equal(more, Math.max(0, busy - 8) + unsent, at);
  }
}
";

/// `space` is the free height at the right, and a small name has 46 pixels. The
/// value 468 is that height in a window of 720 pixels.
const HEIGHT: &str = r"
for (let space = 468; space <= 1000; space += 4) {
  for (let names = 0; names <= 8; names++) {
    const high = page.boxHeight(space, names), at = `${space} ${names}`;
    assert.ok(high >= 96 && high <= 200, `${at}: ${high}`);
    assert.ok(high + names * 46 <= space, `${at}: ${high}`);
  }
}
assert.equal(page.boxHeight(648, 3), 200);
assert.equal(page.boxHeight(300, 8), 96);
";

const HEADING: &str = r"
for (const [count, more, text] of [
  [3, false, '3 stopped tasks'],
  [3, true, '3 more stopped tasks'],
  [10, false, '10 stopped tasks'],
  [1, false, '1 stopped task'],
  [1, true, '1 more stopped task'],
]) assert.equal(page.headText(count, more), text);
";

/// The first value is the time of the stop. With the time slider, that time can
/// be after the time that the page shows.
const LIMIT: &str = r"
const now = 1000 * HOUR;
for (const hours of [14, 24]) {
  const edge = now - hours * HOUR;
  assert.equal(page.inTime(now + HOUR, now, hours), true, `${hours}`);
  assert.equal(page.inTime(edge + 1, now, hours), true, `${hours}`);
  assert.equal(page.inTime(edge, now, hours), false, `${hours}`);
}
";

const TEXT: &str = r"
for (const hours of [24, 30]) {
  const usual = page.footText(hours, false);
  const older = page.footText(hours, true);
  for (const text of [usual, older]) {
    assert.ok(text.includes(`${hours} hours`), text);
    assert.doesNotMatch(text, /\b(14|all|every)\b/i);
  }
  const stay = `Stopped tasks stay on this screen for ${hours} hours`;
  const rule = `${stay} after they stop. Merged tasks can go away sooner.`;
  assert.ok(usual.startsWith(rule), usual);
  assert.notEqual(usual, older);
}
";

/// At a merge, only a clear yes of the person is a yes. And Hollis does not
/// know the text of a hidden project, so it cannot pick an answer there.
const WRITE_RULE: &str = r"
assert.equal(page.writeText('look_at_tests', false), WRITE);
assert.equal(page.writeText('look_at_tests', true), '');
for (const step of ['approval', 'look_at_tasks', 'approve_goal', undefined]) {
  for (const hidden of [false, true]) {
    assert.equal(page.writeText(step, hidden), '', `${step} ${hidden}`);
  }
}
";

/// Takes functions out of `main.js`, which needs a browser as a full file.
/// `load` runs them with simulated parts of the page.
const PARTS: &str = r"
import fs from 'node:fs';
const file = process.argv[1].replace(/first\.js$/, 'main.js');
const main = fs.readFileSync(file, 'utf8');
const cut = name => {
  const from = main.indexOf(`\nfunction ${name}(`) + 1;
  assert.ok(from, `no function ${name}`);
  const line = main.slice(from, main.indexOf('\n', from));
  if (!line.endsWith('{')) return line;
  return main.slice(from, main.indexOf('\n}', from) + 2);
};
const load = (names, parts) => {
  const words = /^const CHAT = .*$/m.exec(main)[0];
  const body = [words, ...names.map(cut), `return ${names[0]};`];
  const made = new Function(...Object.keys(parts), body.join('\n'));
  return made(...Object.values(parts));
};
const LINE = 'A chat answers this';
const node = (tag, text) => ({
  tag, text, kids: [], append(...more) { this.kids.push(...more); },
  classList: { add() {} }, style: { setProperty() {} }, dataset: {},
  setAttribute() {},
});
const all = n => [n, ...n.kids.flatMap(all)];
const textOf = n => all(n).map(k => k.text || '').join('\n');
// Two questions for the person and two for a chat. One of each two is in a
// project with hidden text. Each question has its own id, because `news` tells
// one id only one time.
const run = (kind, hidden) => {
  const id = `${kind} ${hidden}`;
  const item = {
    id: `${id} item`, kind, name: 'Question', step: 'look_at_tests', start: 0,
  };
  return {
    id, name: id, project: 'shop', hidden, items: [item], open: item,
    status: 'Waiting', bad: [], total: { dollars: 0, workers: 0 },
  };
};
const both = [false, true];
const R = ['gate', 'chat'].flatMap(k => both.map(h => run(k, h)));
const isChat = r => r.id.startsWith('chat');
const base = {
  R, D: {}, view: {}, at: null, now: () => 2e5,
  P: (side, title) => {
    const p = node('section', title);
    side.append(p);
    return p;
  },
  el: (tag, _, text) => node(tag, text),
  button: (text, press) => Object.assign(node('button', text), { press }),
  row: () => node('div'), few: l => l, steps: l => l.length, low: x => x,
  hm: () => '10:00', dur: () => '5 min', usd: () => '$1',
  many: (n, what) => `${n} ${what}`, phone: () => false, gone: () => '',
  question: () => 'Are the tests right?', purpose: () => '', why: () => '',
  told() {}, after() {}, more() {}, go() {}, open_() {},
  writeText: page.writeText,
};
";

/// The panel of an open question, for the person and for a chat. The test
/// presses each button. `judge` is the short text of the tests. With no such
/// text, the usual panel has one more button.
const PANEL: &str = r"
function panel(kind, hidden, judge) {
  const side = node('div'), done = [];
  const i = {
    id: 'a', kind, step: 'look_at_tests', start: 0, end: null, k: 0,
    judge, text: '',
  };
  const r = { id: 'shop/run-1', name: 'A task', hidden, items: [i], open: i };
  load(['gatePanels', 'answers'], {
    ...base, propose: q => done.push(q), sayNo: x => done.push(x.id),
  })(side, side, r, i);
  const buttons = all(side).filter(n => n.press);
  buttons.forEach(b => b.press());
  return { names: buttons.map(b => b.text), done, text: textOf(side) };
}
const yes = {
  do: 'answer', task: 'shop/run-1', step: 'look_at_tests', yes: true,
};
for (const hidden of both) for (const judge of ['They are good.', '']) {
  const usual = panel('gate', hidden, judge);
  const chat = panel('chat', hidden, judge);
  const first = judge || hidden ? [] : ['Show me all of it'];
  for (const got of [usual, chat]) {
    assert.deepEqual(got.names, [...first, 'Yes', 'No']);
    assert.deepEqual(got.done, [...first.map(() => yes), yes, 'shop/run-1']);
  }
  assert.ok(chat.text.includes(LINE), chat.text);
  assert.ok(chat.text.includes('60 minutes'), chat.text);
  assert.ok(!chat.text.includes('30 minutes'), chat.text);
  assert.ok(!usual.text.includes(LINE), usual.text);
}
";

/// The line about plain words in the panel of a question. `at` is the time of
/// the slider. At an earlier time, the person cannot answer. With an empty
/// text, the panel has one element less, so no empty element stays there.
const WRITE_PANEL: &str = r"
const draw = (kind, hidden, step, at, writeText) => {
  const side = node('div');
  const i = {
    id: 'a', kind, step, start: 0, end: null, k: 0, judge: 'Good.', text: '',
  };
  const r = { id: 'shop/run-1', name: 'A task', hidden, items: [i], open: i };
  const parts = { ...base, at, writeText, propose() {}, sayNo() {} };
  load(['gatePanels', 'answers'], parts)(side, side, r, i);
  return side;
};
const steps = ['look_at_tests', 'approval'];
for (const kind of ['gate', 'chat']) {
  for (const hidden of both) for (const step of steps) {
    for (const at of [null, 1e5]) {
      const text = textOf(draw(kind, hidden, step, at, page.writeText));
      const want = step === 'look_at_tests' && !hidden && at === null;
      assert.equal(text.includes(WRITE), want, `${kind} ${at} ${text}`);
    }
  }
  const count = text =>
    all(draw(kind, false, 'look_at_tests', null, () => text)).length;
  assert.equal(count(WRITE), count('') + 1, `the elements for ${kind}`);
}
";

/// The same line in the large question of the first screen. `ask` of
/// `streams.js` runs here with no browser. With an empty text, the question
/// has one element less.
const WRITE_QUESTION: &str = r"
const path = process.argv[1].replace(/first\.js$/, 'streams.js');
const code = fs.readFileSync(path, 'utf8');
const words = /GATE = (\{.*\});$/m.exec(code)[1];
const GATE = new Function(`return ${words};`)();
const body = /^  function ask\([^]*?^  \}$/m.exec(code)[0];
const draw = (step, hidden, writeText) => {
  const gate = node('section');
  gate.replaceChildren = (...kids) => { gate.kids = kids; };
  const parts = {
    GATE, gate, el: base.el, writeText,
    h: { act() {}, brief: x => x, question: () => 'Is it good?' },
  };
  const ask = new Function(...Object.keys(parts), `${body}\nreturn ask;`)(
    ...Object.values(parts));
  const r = { id: 'a', name: 'A task', hidden, open: { step, judge: 'Good.' } };
  ask(r, [r]);
  return gate;
};
for (const step of [...Object.keys(GATE), 'other']) for (const hidden of both) {
  const text = textOf(draw(step, hidden, page.writeText));
  assert.ok(text.includes('Is it good?'), text);
  const want = step === 'look_at_tests' && !hidden;
  assert.equal(text.includes(WRITE), want, `${step} ${hidden} ${text}`);
}
const count = text =>
  all(draw('look_at_tests', false, () => text)).length;
assert.equal(count(WRITE), count('') + 1, 'the elements of the question');
";

/// The streams of the first screen. `asks` has the questions that call the
/// person with the large card. `news` makes the sentences for the voice, for a
/// new question and for an old one. `OF` has the rules of the counts.
const STREAM: &str = r"
const got = load(['lights'], {
  ...base, liveAt: () => true, stays: () => false, way: () => .1,
  usual() {}, shareOut: list => ({ list }),
})(R);
assert.deepEqual(got.asks.map(r => r.id), ['gate false', 'gate true']);
for (const r of got.list) {
  assert.equal(r.words.startsWith(LINE), isChat(r), r.words);
}
for (const time of [2e5, 36e5]) {
  const queue = [];
  load(['news'], {
    ...base, queue, told_: new Set(), ENDS: {}, usualOf() {},
    now: () => time,
  })(false);
  assert.equal(queue.length, 1, queue.join('\n'));
  assert.ok(queue[0].startsWith('gate false'), queue[0]);
}
const rules = /^const OF = \{$[^]*?^\};$/m.exec(main)[0];
const no = () => false;
const make = new Function('at', 'quiet_', 'holds', 'stays', `${rules}
return OF;`);
const OF = make(null, no, no, no);
assert.deepEqual(R.filter(OF.wait[0]), R.filter(r => !isChat(r)));
assert.deepEqual(R.filter(OF.work[0]), R.filter(isChat));
";

/// The list of the tasks, the panels of one task, and the list of the projects.
/// That list shows the open tasks of the project that the person selected.
const LISTS: &str = r"
const list = node('div');
load(['taskList'], { ...base, footText: () => '' })(list, R, () => 'open');
const rows = all(list).filter(n => n.tag === 'button');
assert.equal(rows.length, R.length);
rows.forEach((row, k) => {
  const text = textOf(row);
  assert.equal(text.includes(LINE), isChat(R[k]), text);
});
for (const r of R) {
  const side = node('div');
  load(['taskPanels'], base)(side, side, r);
  const text = textOf(side);
  assert.equal(text.includes(LINE), isChat(r), text);
}
const projects = load(['board'], {
  ...base, view: { project: 'shop' }, work: () => R, state: () => '',
  counts: () => [{ name: 'shop', wait: 2, work: 2 }], narrow() {},
})(R);
const [, ...open] = all(projects).filter(n => n.tag === 'button');
assert.equal(open.length, R.length);
open.forEach((row, k) => {
  const text = textOf(row);
  assert.equal(text.includes(LINE), isChat(R[k]), text);
});
";

/// The charts of the numbers page that show the status of a run. They count
/// each run that waits, so their text does not say who must answer. `build` of
/// `numbers.js` runs here with no browser.
const STATUS: &str = r"
import fs from 'node:fs';
const file = process.argv[1].replace(/first\.js$/, 'numbers.js');
const code = fs.readFileSync(file, 'utf8');
const [top, view] = code.split('export function numbers(');
const body = [
  top.replace(/^import .*$/gm, '').replaceAll('export const', 'const'),
  /^  const nums = .*$/m.exec(view)[0],
  /^  function build\([^]*?^  \}$/m.exec(view)[0],
  'return build;',
].join('\n');
const parts = {
  data: { charts: [] }, h: { phone: () => false }, measure: 0,
  task: () => ({ name: 'A task' }), innerHeight: 900,
};
const build = new Function(...Object.keys(parts), body)(
  ...Object.values(parts));
const items = (title, columns, ...rows) =>
  build({ c: { title, columns, rows, unit: '' } }).items;
const ends = items('Runs by status', ['status', 'runs'],
  ['Done', 3], ['Waiting', 2]);
assert.deepEqual(ends.map(i => [i.name, i.v]),
  [['Merged', 3], ['Waits for an answer', 2]]);
const [costly] = items('Most costly runs',
  ['project', 'run_id', 'status', 'run_dollars'],
  ['shop', 'run-1', 'Waiting', 9]);
assert.equal(costly.more, 'Waits for an answer');
";

/// Starts the command. It must end good.
fn good(command: &mut Command, tool: &str) {
    match command.output() {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            let line = format!("skipped: no {tool}: {e}");
            // The test tool hides the output of a good test, but not this.
            writeln!(io::stderr(), "{line}").expect("write the line");
        }
        Err(e) => panic!("no {tool}: {e}"),
    }
}

/// Runs a script with the server code of Hollis, after the script `start`.
fn python(start: &str, script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("hollis-first-screen");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c"]);
    command.arg(format!("{start}{script}"));
    command.arg(root).arg(&*home);
    good(&mut command, "python3");
}

/// Runs a script with the simulated factory.
fn server(script: &str) {
    python(FACTORY, script);
}

/// Runs a script with the rules of the page.
fn page(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut command = Command::new("node");
    command.args(["--input-type=module", "-e"]);
    command.arg(format!("{PAGE}{script}"));
    command.arg(root.join("monitoring/hollis/src/first.js"));
    good(&mut command, "node");
}

#[test]
fn each_stopped_task_stays_for_24_hours_with_no_maximum() {
    server(STOPPED);
}

#[test]
fn the_24_hours_of_a_stopped_task_start_when_it_stopped() {
    server(STOP_TIME);
}

#[test]
fn an_event_line_with_very_deep_nesting_does_not_stop_the_page() {
    server(DEEP);
}

#[test]
fn a_merged_task_stays_for_24_hours_or_until_newer_tasks_use_its_position() {
    server(MERGED);
}

#[test]
fn active_tasks_come_first() {
    server(ORDER);
}

#[test]
fn a_task_that_the_first_screen_does_not_show_stays_in_the_memory() {
    server(MEMORY);
}

#[test]
fn the_server_tells_the_page_the_limit_and_if_the_tasks_are_older() {
    server(TOLD);
}

#[test]
fn a_question_with_a_mark_of_a_chat_does_not_call_the_person() {
    python(MARKS, MARKED);
}

#[test]
fn a_marked_question_comes_back_to_the_person_after_60_minutes() {
    python(MARKS, MARK_TIME);
}

#[test]
fn the_view_of_a_marked_goal_has_no_work_for_the_person() {
    python(MARKS, MARKED_GOAL);
}

#[test]
fn the_person_can_answer_a_marked_question_and_an_order_cannot() {
    python(MARKS, MARKED_CARD);
}

#[test]
fn ten_stopped_tasks_are_all_on_the_page() {
    page(TEN);
}

#[test]
fn the_list_of_stopped_tasks_leaves_space_for_the_names() {
    page(HEIGHT);
}

#[test]
fn the_heading_of_the_list_tells_if_more_stopped_tasks_have_a_stream() {
    page(HEADING);
}

#[test]
fn the_page_counts_the_hours_from_the_stop_of_a_task() {
    page(LIMIT);
}

#[test]
fn the_text_of_the_page_is_correct_for_the_two_groups() {
    page(TEXT);
}

#[test]
fn the_page_takes_plain_words_only_for_the_tests_question() {
    page(WRITE_RULE);
}

#[test]
fn a_marked_question_has_its_line_and_the_same_buttons() {
    page(&format!("{PARTS}{PANEL}"));
}

#[test]
fn the_panel_of_the_tests_question_tells_of_plain_words() {
    page(&format!("{PARTS}{WRITE_PANEL}"));
}

#[test]
fn the_first_screen_tells_of_plain_words_at_the_tests_question() {
    page(&format!("{PARTS}{WRITE_QUESTION}"));
}

#[test]
fn a_marked_question_gets_its_line_and_no_card_voice_or_count() {
    page(&format!("{PARTS}{STREAM}"));
}

#[test]
fn a_marked_question_has_its_line_in_the_lists_and_in_its_task() {
    page(&format!("{PARTS}{LISTS}"));
}

#[test]
fn the_charts_of_the_status_do_not_say_who_answers() {
    page(STATUS);
}
