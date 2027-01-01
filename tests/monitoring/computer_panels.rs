//! Tests of the row `Computer` of the dashboard. It shows the memory, the
//! processor use of each task, each step and the test runs. The exporter makes
//! an empty database with `python3 -I`. The test writes the rows, and runs the
//! query of each panel. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::process::Command;

/// Makes the database, and gives the panels of the row `Computer`.
const HELPERS: &str = r"
import calendar, json, os, sqlite3, subprocess, sys, time
root, home = sys.argv[1:]
db = home + '/metrics.db'
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
panels = json.load(open(root + '/monitoring/grafana/dashboards/codeumbrella.json'))['panels']
MEMORY, TASKS = 'Memory of the computer', 'Processor use of each task'
STEPS, TESTS, DAYS = 'Each step and the computer', 'Time of each test run', 'Compare days'
ALL, UNKNOWN = 'all of the computer', 'no known task'
RHO, TAU = home + '/p-rho', home + '/p-tau'
ONE, TWO = 'run-1764583200-0001', 'run-1764583200-0002'
DAY = '2026-01-10T'

group, computer = '', []
for p in panels:
    group = p['title'] if p['type'] == 'row' else group
    if group == 'Computer' and p['type'] != 'row':
        computer.append(p)

for project in (RHO, TAU):
    os.makedirs(project + '/.codeumbrella/runs')
command = [sys.executable, '-I', root + '/scripts/metrics-exporter', '--once', '--no-notify', '--db', db]
subprocess.run([*command, '--project', RHO, '--project', TAU], check=True, env=place)
base = sqlite3.connect(db)
# The sample of the exporter has numbers of this computer.
base.execute('DELETE FROM computer_samples')

def add(table, names, found):
    names = names.split()
    marks = ', '.join('?' for _ in names)
    names = ', '.join(names)
    base.executemany(f'INSERT INTO {table} ({names}) VALUES ({marks})', found)

def ask(title):
    panel, = [p for p in computer if p['title'] == title]
    target, = panel['targets']
    q = base.execute(target['queryText'])
    names = [d[0] for d in q.description]
    return [dict(zip(names, r)) for r in q]

def same(got, want):
    near = lambda a, b: a == b or isinstance(a, (int, float)) and isinstance(b, (int, float)) and abs(a - b) < 0.0001 * max(1, abs(b))
    assert len(got) == len(want), got
    for g, w in zip(got, want):
        bad = {k: (g.get(k, 'no column'), v) for k, v in w.items() if not near(g.get(k, 'no column'), v)}
        assert not bad, (bad, g)

def samples():
    add('computer_samples', 'time memory_used memory_total swap_used cpu_cores', [
        ('2026-01-08T10:00:00Z', 2e9, 16e9, 0, 4.0),
        (DAY + '10:04:00Z', 1e9, 16e9, 0, 120.0),
        (DAY + '10:06:00Z', 4e9, 16e9, 3e9, 8.0),
        (DAY + '10:08:00Z', 6e9, 16e9, 6e9, 10.0),
        (DAY + '10:11:00Z', 5e9, 16e9, 1e9, 2.0),
    ])
    add('task_cpu', 'time project run_id cores', [
        (DAY + '10:04:00Z', RHO, ONE, 50.0),
        (DAY + '10:04:00Z', TAU, ONE, 50.0),
        (DAY + '10:06:00Z', RHO, ONE, 1.0),
        (DAY + '10:06:00Z', TAU, ONE, 5.0),
        (DAY + '10:08:00Z', RHO, ONE, 2.0),
        (DAY + '10:08:00Z', RHO, TWO, 1.0),
    ])

def test_run(project, run, start, end, seconds, others, n=1, day=DAY):
    return (project, run, 'check_tests.1.trace.jsonl', n, 'check_tests', day + start, day + end, seconds, 1, others)

def test_runs(found):
    add('test_runs', 'project run_id trace n step started ended seconds ok others', found)

def step_row(project, run, line, time, step, seconds):
    add('steps', 'project run_id line time step ok seconds', [(project, run, line, time, step, 1, seconds)])
";

/// The step `build` was at work from 10:05 to 10:10.
const STEPS: &str = r"
samples()
test_runs([
    test_run(TAU, ONE, '10:00:00.250Z', '10:06:00.250Z', 360.0, 1),
    test_run(TAU, ONE, '09:00:00Z', '09:10:00Z', 600.0, 0, 2),
    test_run(RHO, ONE, '10:07:00Z', '10:08:00Z', 60.0, 1),
])
step_row(RHO, ONE, 1, DAY + '09:30:00.5Z', 'plan', 60)
step_row(RHO, ONE, 2, DAY + '10:10:00.704585Z', 'build', 300)
# A step of the person has no seconds.
step_row(RHO, ONE, 3, DAY + '10:12:00Z', 'approval', None)
same(ask(STEPS), [
    dict(project=RHO, run_id=ONE, step='build', step_ended=DAY + '10:10:00.704585Z', step_seconds=300,
         memory_used=5e9, computer_cores=9.0, own_cores=1.5, other_cores=3.0, unknown_cores=4.5,
         busiest_task='p-tau/' + ONE, tests_at_work=2),
    # The exporter was off during this step.
    dict(project=RHO, run_id=ONE, step='plan', step_seconds=60, memory_used=None, computer_cores=None,
         own_cores=None, other_cores=None, unknown_cores=None, busiest_task=None, tests_at_work=0),
])

# A step during which no task used the computer.
base.execute('DELETE FROM task_cpu')
same(ask(STEPS)[:1], [dict(step='build', computer_cores=9.0, own_cores=0, other_cores=0, unknown_cores=9.0,
                           busiest_task=None)])

# The table shows the 500 newest steps.
for n in range(4, 604):
    step_row(RHO, TWO, n, f'2026-01-09T{n // 60:02}:{n % 60:02}:00Z', 'check', 5)
got = ask(STEPS)
assert len(got) == 500, len(got)
assert [r['step'] for r in got[:3]] == ['build', 'plan', 'check'], got[:3]
assert got[2]['step_ended'] == '2026-01-09T10:03:00Z', got[2]
";

/// The first sample after a start of the exporter has no processor numbers.
/// Then one task has no number in the next sample. Its use is in the part of
/// no known task, and the parts and the total agree.
const MISSING: &str = r"
add('computer_samples', 'time memory_used memory_total swap_used cpu_cores', [
    (DAY + '10:00:00Z', 1e9, 16e9, 0, None),
    (DAY + '10:01:00Z', 1e9, 16e9, 0, 8.0),
    (DAY + '10:02:00Z', 1e9, 16e9, 0, 10.0),
    (DAY + '10:30:00Z', 1e9, 16e9, 0, None),
])
add('task_cpu', 'time project run_id cores', [
    (DAY + '10:00:00Z', RHO, ONE, None),
    (DAY + '10:00:00Z', TAU, ONE, None),
    (DAY + '10:01:00Z', RHO, ONE, 2.0),
    (DAY + '10:01:00Z', TAU, ONE, None),
    (DAY + '10:02:00Z', RHO, ONE, 4.0),
    (DAY + '10:02:00Z', TAU, ONE, 1.0),
    (DAY + '10:30:00Z', RHO, ONE, None),
    (DAY + '10:30:00Z', TAU, ONE, None),
])
step_row(RHO, ONE, 1, DAY + '10:02:30Z', 'build', 150)
step_row(RHO, ONE, 2, DAY + '10:30:20Z', 'check', 30)
same(ask(STEPS), [
    dict(step='check', memory_used=1e9, computer_cores=None, own_cores=None, other_cores=None,
         unknown_cores=None, busiest_task=None),
    dict(step='build', computer_cores=9.0, own_cores=3.0, other_cores=0.5, unknown_cores=5.5,
         busiest_task='p-rho/' + ONE),
])
# A line of a chart with no number can have an empty value or no row.
got = {(r['time'], r['task_run']): r['cores'] for r in ask(TASKS) if r['cores'] is not None}
at = DAY + '10:00:00Z'
want = {(at, ALL): 9.0, (at, 'p-rho/' + ONE): 3.0, (at, 'p-tau/' + ONE): 0.5, (at, UNKNOWN): 5.5}
assert set(got) == set(want), got
assert all(abs(got[k] - want[k]) < 0.0001 for k in want), got
same(ask(DAYS), [dict(day='2026-01-10', computer_cores=9.0, task_cores=3.5, unknown_cores=5.5)])
";

/// The exporter does not read the tasks and the total at the same moment. So
/// the tasks can be above the total, as they are here.
const ABOVE: &str = r"
times = [DAY + '10:01:00Z', DAY + '10:02:00Z']
add('computer_samples', 'time memory_used memory_total swap_used cpu_cores',
    [(t, 1e9, 16e9, 0, 4.0) for t in times])
add('task_cpu', 'time project run_id cores',
    [(t, project, ONE, cores) for t in times for project, cores in ((RHO, 3.0), (TAU, 2.0))])
step_row(RHO, ONE, 1, DAY + '10:02:30Z', 'build', 150)
same(ask(STEPS), [dict(step='build', computer_cores=4.0, own_cores=3.0, other_cores=2.0, unknown_cores=0)])
same(ask(DAYS), [dict(day='2026-01-10', computer_cores=4.0, task_cores=5.0, unknown_cores=0)])
unknown = [r['cores'] for r in ask(TASKS) if r['task_run'] == UNKNOWN]
assert unknown == [0], unknown
";

/// Each point of a chart is the average of ten minutes. A chart shows the 24
/// hours before the newest sample.
const CHARTS: &str = r"
assert ask(MEMORY) == [] and ask(TASKS) == []
samples()
same(ask(MEMORY), [
    dict(time=DAY + '10:00:00Z', memory_used=11e9 / 3, memory_total=16e9, swap_used=3e9),
    dict(time=DAY + '10:10:00Z', memory_used=5e9, memory_total=16e9, swap_used=1e9),
])
got = ask(TASKS)
got.sort(key=lambda r: (r['time'], r['task_run']))
# A sample with no row of a task counts as 0 for that task.
early, late = DAY + '10:00:00Z', DAY + '10:10:00Z'
same(got, [
    dict(time=early, task_run=ALL, cores=46.0),
    dict(time=early, task_run=UNKNOWN, cores=29 / 3),
    dict(time=early, task_run='p-rho/' + ONE, cores=53 / 3),
    dict(time=early, task_run='p-rho/' + TWO, cores=1 / 3),
    dict(time=early, task_run='p-tau/' + ONE, cores=55 / 3),
    dict(time=late, task_run=ALL, cores=2.0),
    dict(time=late, task_run=UNKNOWN, cores=2.0),
])
# The parts and the total agree.
parts = sum(r['cores'] for r in got if r['time'] == early and r['task_run'] != ALL)
assert abs(parts - 46.0) < 0.0001, got

# The newest sample is at 10:11. LATE is less than 24 hours before it, so it
# counts. EARLY is more than 24 hours before it, so it does not count.
EARLY, LATE = '2026-01-09T10:01:00Z', '2026-01-09T10:21:00Z'
add('computer_samples', 'time memory_used memory_total swap_used cpu_cores',
    [(EARLY, 7e9, 16e9, 0, 1.0), (LATE, 8e9, 16e9, 0, 1.0)])
tasks = [(RHO, ONE), (RHO, TWO), (TAU, ONE)]
add('task_cpu', 'time project run_id cores',
    [(t, *task, 4.0) for task in tasks for t in (DAY + '10:11:00Z', LATE, EARLY)])
times = ['2026-01-09T10:20:00Z', DAY + '10:00:00Z', DAY + '10:10:00Z']
got = ask(MEMORY)
assert [r['time'] for r in got] == times, got
same(got[:1], [dict(memory_used=8e9)])
# Grafana refuses a `time series` with rows that are not in the sequence of time.
# The three tasks, the total and the use of no known task each have one row.
got = ask(TASKS)
assert [r['time'] for r in got] == [t for t in times for _ in range(5)], got
# The tasks are above the total here, and no part is below 0.
unknown = [r['cores'] for r in got if r['task_run'] == UNKNOWN]
assert unknown[0] == 0 and unknown[2] == 0, got
";

/// A test run of less than 60 seconds is usually a check of the layout.
const TEST_TABLES: &str = r"
samples()
test_runs([
    test_run(TAU, ONE, '10:00:00Z', '10:06:00Z', 360.0, 1),
    test_run(TAU, ONE, '09:00:00Z', '09:10:00Z', 600.0, 0, 2),
    test_run(RHO, ONE, '10:07:00Z', '10:08:00Z', 60.0, 2),
    test_run(RHO, ONE, '10:20:00Z', '10:20:05Z', 5.0, 9, 2),
    test_run(RHO, TWO, '10:00:00Z', '10:01:40Z', 100.0, 3, day='2025-12-01T'),
])
got = ask(TESTS)
assert [r['test_seconds'] for r in got] == [5, 60, 360, 600, 100], got
same(got[2:3], [dict(project=TAU, run_id=ONE, step='check_tests', test_started=DAY + '10:00:00Z',
                     test_seconds=360, test_ok=1, other_tests=1)])
same(ask(DAYS), [
    dict(day='2026-01-10', memory_average=4e9, memory_highest=6e9, computer_cores=35.0, task_cores=27.25,
         unknown_cores=7.75, test_count=3, test_average_seconds=340, most_other_tests=2),
    dict(day='2026-01-08', memory_average=2e9, memory_highest=2e9, computer_cores=4.0, task_cores=0,
         unknown_cores=4.0, test_count=0, test_average_seconds=None, most_other_tests=None),
    dict(day='2025-12-01', memory_average=None, memory_highest=None, computer_cores=None, task_cores=None,
         unknown_cores=None, test_count=1, test_average_seconds=100, most_other_tests=3),
])
test_runs([test_run(RHO, TWO, '11:00:00Z', '11:00:01Z', 1.0, 0, n) for n in range(10, 610)])
assert len(ask(TESTS)) == 500, len(ask(TESTS))
";

/// The database has 30 days of samples with four tasks, 2000 steps and 5000
/// test runs. `LIMIT` is in seconds of processor time, so the other tests at
/// work do not count. SQLite stops a query that goes above it.
const SPEED: &str = r"
LIMIT = 2.0
MINUTES = 30 * 24 * 60
START = calendar.timegm((2026, 1, 1, 0, 0, 0))
at = [time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(START + 60 * m)) for m in range(MINUTES)]
tasks = [(RHO, ONE), (RHO, TWO), (TAU, ONE), (TAU, TWO)]
add('computer_samples', 'time memory_used memory_total swap_used cpu_cores',
    [(t, 4e9, 16e9, 0, 8.0) for t in at])
add('task_cpu', 'time project run_id cores', [(t, *task, 1.5) for t in at for task in tasks])
for n in range(2000):
    step_row(*tasks[n % 4], n, at[MINUTES - 1 - 21 * n], 'build', 600)
found = []
for n in range(5000):
    m = MINUTES - 6 - 8 * n
    found.append(test_run(*tasks[n % 4], at[m], at[m + 5], 300.0, 0, n, ''))
test_runs(found)

for title in (MEMORY, TASKS, STEPS, TESTS, DAYS):
    began = time.process_time()
    base.set_progress_handler(lambda: time.process_time() - began > LIMIT, 100000)
    try:
        got = ask(title)
    except sqlite3.OperationalError as e:
        raise AssertionError(f'{title}: {e}, after {time.process_time() - began} seconds')
    spent = time.process_time() - began
    assert spent <= LIMIT, (title, spent)
    assert got, title
    if title == STEPS:
        assert len(got) == 500, len(got)
        same(got[:1], [dict(step_ended=at[-1], computer_cores=8.0, own_cores=1.5, other_cores=4.5,
                            unknown_cores=2.0)])
";

/// Grafana makes one line for each task only with the type `time series`. The
/// dashboard shows 30 days, so each chart of 24 hours sets its own time.
const LAYOUT: &str = r"
kinds = [(p['title'], p['type']) for p in computer]
assert kinds == [(MEMORY, 'timeseries'), (TASKS, 'timeseries'), (STEPS, 'table'), (TESTS, 'table'), (DAYS, 'table')], kinds
for p in computer:
    target, = p['targets']
    assert target['rawQueryText'] == target['queryText'], p['title']
    assert target['queryType'] == ('time series' if p['title'] == TASKS else 'table'), p['title']
    assert p['type'] != 'timeseries' or 'time' in target['timeColumns'], p['title']
    assert p['type'] != 'timeseries' or p.get('timeFrom') == '24h', (p['title'], p.get('timeFrom'))
    assert p.get('description'), p['title']
unit = {p['title']: p['fieldConfig']['defaults'].get('unit') for p in computer}
assert unit[MEMORY] == 'bytes', unit

# Hollis uses the sequence of the file, and Grafana uses `gridPos`.
place_of = lambda p: (p['gridPos']['y'], p['gridPos']['x'])
for listed in (panels, sorted(panels, key=place_of)):
    names = [p['title'] for p in listed]
    first = names.index('Computer')
    want = ['Computer', MEMORY, TASKS, STEPS, TESTS, DAYS, 'Run browser']
    assert names[first:first + 7] == want, names[first:first + 7]

box = lambda p: [p['gridPos'][k] for k in 'xywh']
for i, new in enumerate(panels):
    x, y, w, h = box(new)
    assert x + w <= 24, new['title']
    for p in panels[:i]:
        a, b, c, d = box(p)
        apart = x + w <= a or a + c <= x or y + h <= b or b + d <= y
        assert apart, (new['title'], p['title'])
ids = [p['id'] for p in panels]
assert len(ids) == len(set(ids)), 'two panels with one id'
";

/// Runs `HELPERS` and then `test` with `python3`.
fn python(test: &str) {
    let home = common::temp_folder("computer-panels");
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &format!("{HELPERS}{test}")]);
    command.arg(env!("CARGO_MANIFEST_DIR")).arg(&*home);
    let out = command.output().expect("start python3");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
}

#[test]
fn each_step_shows_the_computer_and_the_tasks_during_its_time() {
    python(STEPS);
}

#[test]
fn a_missing_number_is_not_0_and_the_parts_agree_with_the_total() {
    python(MISSING);
}

#[test]
fn the_use_of_no_known_task_is_not_below_0() {
    python(ABOVE);
}

#[test]
fn the_charts_show_the_memory_and_the_processor_use_of_each_task() {
    python(CHARTS);
}

#[test]
fn the_tables_show_each_test_run_and_each_day() {
    python(TEST_TABLES);
}

#[test]
fn each_query_is_quick_with_30_days_of_samples() {
    python(SPEED);
}

#[test]
fn the_row_computer_has_five_panels_and_no_panel_covers_a_different_one() {
    python(LAYOUT);
}
