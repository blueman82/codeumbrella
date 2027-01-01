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

/// The start of each script for the page. `page` is the module with the rules.
const PAGE: &str = r"
import assert from 'node:assert/strict';
import { pathToFileURL } from 'node:url';
const page = await import(pathToFileURL(process.argv[1]).href);
const HOUR = 36e5;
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

/// Runs a script with the server code of Hollis.
fn server(script: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("hollis-first-screen");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c"]);
    command.arg(format!("{FACTORY}{script}"));
    command.arg(root).arg(&*home);
    good(&mut command, "python3");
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
