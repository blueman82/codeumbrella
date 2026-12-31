//! Tests of the numbers of the computer in `scripts/metrics-exporter`. They
//! are the memory, the processor use of each task and the time of each test run.
//! Each test starts the script with `python3 -I` in the temp folder.
//! Simulated tools give the numbers, so no test uses a value of this computer.
//! No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::process::Command;

/// A simulated `ps`. It gives the text of `ps.txt`, or exit 1 with no file.
/// It refuses a different locale, because `ps` can write a comma in a number.
const PS: &str = r#"#!/bin/sh
[ "$LC_ALL" = C ] || exit 1
[ "$*" = "-A -o pid=,ppid=,%cpu=" ] || exit 1
exec cat "$(dirname "$0")/ps.txt"
"#;

/// A simulated `vm_stat`. It gives the text of `vm_stat.txt`.
const VM_STAT: &str = r#"#!/bin/sh
[ $# = 0 ] || exit 1
exec cat "$(dirname "$0")/vm_stat.txt"
"#;

/// A simulated `sysctl`. It gives the text of `sysctl.txt`.
const SYSCTL: &str = r#"#!/bin/sh
[ "$LC_ALL" = C ] || exit 1
[ "$*" = "-n hw.memsize vm.swapusage" ] || exit 1
exec cat "$(dirname "$0")/sysctl.txt"
"#;

/// The helpers of each Python text of this file. The texts of the tools have
/// the layout of macOS.
const HELPERS: &str = r"
import calendar, json, os, shutil, sqlite3, subprocess, sys, time
root, home = sys.argv[1:]
db = home + '/metrics.db'
script = root + '/scripts/metrics-exporter'
RUN, RUN_2 = 'run-1764583200-0001', 'run-1764583200-0002'
TIME = '%Y-%m-%dT%H:%M:%SZ'
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
place.update(LC_ALL='de_DE.UTF-8', PATH=home + '/bin:' + os.environ['PATH'])

TOOLS = {
    'ps': '''    0     0   3.0
    1     0   0.5
  100     1   1.0
  150   100  99.0
  200   150  10.0
  210   200 250.5
  211   210  39.5
  300     1   0.0
  400     1  50.0
  500     1  80.0
''',
    'vm_stat': '''Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                                5000.
Pages active:                            400000.
Pages inactive:                          390000.
Pages speculative:                         1000.
Pages throttled:                              0.
Pages wired down:                        200000.
Pages purgeable:                          10000.
Pages reactivated:                       123456.
Pages purged:                             12345.
File-backed pages:                       300000.
Anonymous pages:                         490000.
Pages stored in compressor:              800000.
Pages occupied by compressor:            250000.
Swapins:                                      0.
''',
    'sysctl': '''68719476736
total = 2048.00M  used = 1018.25M  free = 1029.75M  (encrypted)
''',
}

def write(path, text, mode='w'):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, mode) as f:
        f.write(text)

def tools():
    for name, text in TOOLS.items():
        write(f'{home}/bin/{name}.txt', text)

def folder(project, run):
    return f'{home}/{project}/.codeumbrella/runs/{run}'

def add_run(project, run, status='Done', lock=None, idle=0):
    d = folder(project, run)
    state = dict(task='Zebrafish', status=status, at='build', note='', since='')
    write(d + '/state.json', json.dumps(state))
    write(d + '/alive', '')
    os.utime(d + '/alive', (time.time() - idle,) * 2)
    if lock is not None:
        write(d + '/lock', f'{lock}\nThu Dec 31 09:48:43 2026\n')

def run_pass():
    command = [sys.executable, '-I', script, '--once', '--no-notify', '--print-metrics', '--db', db]
    for name in sorted(os.listdir(home)):
        if name.startswith('p-'):
            command += ['--project', home + '/' + name]
    out = subprocess.run(command, env=place, capture_output=True, encoding='utf-8')
    assert out.returncode == 0, out.stderr
    return out

def rows(sql):
    con = sqlite3.connect(db)
    found = con.execute(sql).fetchall()
    con.close()
    return found

def change(sql, *values):
    con = sqlite3.connect(db)
    with con:
        con.execute(sql, values)
    con.close()

def count(table):
    return rows('SELECT count(*) FROM ' + table)[0][0]

def ago(seconds):
    return time.strftime(TIME, time.gmtime(time.time() - seconds))

def near(a, b):
    return a is not None and abs(a - b) < 0.0001

def bash(at, name, command, **more):
    item = dict(type='tool_use', id=name, name='Bash', input=dict(command=command, **more))
    return dict(type='assistant', message=dict(content=[item]), timestamp=at and '2025-12-01T' + at)

def result(at, name, text='', error=False, **tool):
    item = dict(tool_use_id=name, type='tool_result', content=text, is_error=error)
    line = dict(type='user', message=dict(content=[item]), timestamp=at and '2025-12-01T' + at)
    return dict(line, tool_use_result=tool or text)

def trace(project, run, name, lines, mode='w'):
    text = ''.join(json.dumps(line) + '\n' for line in lines)
    write(f'{folder(project, run)}/{name}.trace.jsonl', text, mode)

def tested(project, run, step, start, end):
    # One test command that is alone in its file.
    lines = [bash(start, 'a', MARK + 'cargo test'), result(end, 'a')]
    trace(project, run, step + '.1', lines)

MARK = ': test_command; '
tools()
";

/// The memory in use is (490000 - 10000 + 200000 + 250000) pages.
const MEMORY: &str = r"
add_run('p-rho', RUN)
run_pass()
got = rows('SELECT memory_used, memory_total, swap_used, cpu_cores, time FROM computer_samples')
assert len(got) == 1, got
used, total, swap, cores, at = got[0]
assert (used, total, swap) == (15237120000, 68719476736, 1067712512), got
assert near(cores, 5.335), got
assert abs(calendar.timegm(time.strptime(at, TIME)) - time.time()) < 600, at
";

/// The run `RUN_2` is a task of the goal `RUN`, so its commands are below the
/// commands of the goal.
const TASKS: &str = r"
add_run('p-rho', RUN, 'Running', 100)
add_run('p-rho', RUN_2, 'Running', 200)
add_run('p-tau', RUN, 'Running', 300)
# A dead run, a stopped run, a number that no command has, and a bad file.
add_run('p-tau', RUN_2, 'Running', 400, idle=3600)
add_run('p-tau', 'run-1764583200-0003', 'Stopped', 500)
add_run('p-tau', 'run-1764583200-0004', 'Running', 999)
add_run('p-tau', 'run-1764583200-0005', 'Running', 'no number')
add_run('p-tau', 'run-1764583200-0006', 'Running')
# A link to a good file gives no row, although the command 500 is there.
LINKED = 'run-1764583200-0007'
add_run('p-tau', LINKED, 'Running')
write(home + '/a-lock', '500\nThu Dec 31 09:48:43 2026\n')
os.symlink(home + '/a-lock', folder('p-tau', LINKED) + '/lock')
out = run_pass()
told = [x for x in out.stderr.splitlines() if x.startswith('metrics-exporter:')]
assert told == [], told
got = {(os.path.basename(p), r): c for p, r, c in rows('SELECT project, run_id, cores FROM task_cpu')}
want = {('p-rho', RUN): 1.0, ('p-rho', RUN_2): 3.0, ('p-tau', RUN): 0.0}
assert set(got) == set(want), got
assert all(near(got[k], want[k]) for k in want), got
same = rows('SELECT count(*) FROM task_cpu JOIN computer_samples USING (time)')
assert same == [(3,)], same
full = rows('SELECT DISTINCT project FROM task_cpu ORDER BY project')
assert full == [(home + '/p-rho',), (home + '/p-tau',)], full
";

/// The exporter does a pass each 15 seconds.
const RATE: &str = r"
add_run('p-rho', RUN, 'Running', 100)
run_pass()
time.sleep(1.1)
run_pass()
assert (count('computer_samples'), count('task_cpu')) == (1, 1)
change('UPDATE computer_samples SET time = ?', ago(45))
run_pass()
assert count('computer_samples') == 1
change('UPDATE computer_samples SET time = ?', ago(61))
run_pass()
assert count('computer_samples') == 2

# The clock went back one day. The samples go on.
change('DELETE FROM computer_samples')
change('INSERT INTO computer_samples (time) VALUES (?)', ago(-86400))
run_pass()
assert count('computer_samples') == 2

# A row stays for 30 days.
gone, stays = ago(31 * 86400), ago(29 * 86400)
for table in ('computer_samples', 'task_cpu'):
    change('DELETE FROM ' + table)
for at in (gone, stays):
    change('INSERT INTO computer_samples (time) VALUES (?)', at)
    change('INSERT INTO task_cpu (time, project, run_id, cores) VALUES (?, ?, ?, 1)', at, 'x', 'y')
run_pass()
for table in ('computer_samples', 'task_cpu'):
    times = [t for t, in rows(f'SELECT time FROM {table} ORDER BY time')]
    assert len(times) == 2 and times[0] == stays, (table, times)
";

/// Each tool gives an error, no text or a text with no number.
const BAD_TOOLS: &str = r"
add_run('p-rho', RUN, 'Running', 100)
run_pass()
NAMES = ('cpu_cores', 'memory_used', 'memory_total', 'swap_used')
LOST = dict(ps=('cpu_cores',), vm_stat=('memory_used',), sysctl=('memory_total', 'swap_used'))
for tool, lost in LOST.items():
    for text in (None, '', 'no number here\n'):
        tools()
        change('DELETE FROM computer_samples')
        change('DELETE FROM task_cpu')
        if text is None:
            os.remove(f'{home}/bin/{tool}.txt')
        else:
            write(f'{home}/bin/{tool}.txt', text)
        out = run_pass()
        got = rows('SELECT ' + ', '.join(NAMES) + ' FROM computer_samples')
        assert len(got) == 1, (tool, text, got)
        empty = {n for n, v in zip(NAMES, got[0]) if v is None}
        assert empty == set(lost), (tool, text, got)
        assert count('task_cpu') == (0 if tool == 'ps' else 1), (tool, text)
        told = [x for x in out.stderr.splitlines() if x.startswith('metrics-exporter: cannot use ')]
        assert len(told) == 1, (tool, text, out.stderr)
        assert told[0].startswith(f'metrics-exporter: cannot use {tool}: '), told
        assert 'Traceback' not in out.stderr, out.stderr
";

/// The `PATH` of the launchd file has no `/usr/sbin`, so `sysctl` is not on
/// it. No tool starts here: a test function takes the position of `run`. Each
/// tool on the `PATH` is not there, and the full path is at its time limit.
const NO_TOOLS: &str = r"
import importlib.machinery, importlib.util
add_run('p-rho', RUN, 'Running', 100)
os.environ.update(place, PATH=home + '/none')
loader = importlib.machinery.SourceFileLoader('exporter', script)
m = importlib.util.module_from_spec(importlib.util.spec_from_loader('exporter', loader))
loader.exec_module(m)
started = []
def run(command, **named):
    locale = (named.get('env') or {}).get('LC_ALL')
    started.append((list(command), named.get('timeout'), locale))
    if command[0] == '/usr/sbin/sysctl':
        raise subprocess.TimeoutExpired(command, 5)
    raise FileNotFoundError(2, 'no such tool', command[0])
m.subprocess.run = run
code = m.main(['--once', '--no-notify', '--db', db, '--project', home + '/p-rho'])
assert code == 0, code
commands = [command for command, _, _ in started]
assert ['/usr/sbin/sysctl', '-n', 'hw.memsize', 'vm.swapusage'] in commands, commands
# The check is here, because the exporter can catch an error of `run`.
for command, limit, locale in started:
    assert (limit, locale) == (5, 'C'), (command, limit, locale)
got = rows('SELECT memory_used, memory_total, swap_used, cpu_cores FROM computer_samples')
assert got == [(None, None, None, None)], got
";

/// The database of an earlier version has none of the four tables.
const EARLIER: &str = r"
add_run('p-rho', RUN)
tested('p-rho', RUN, 'build', '10:00:00Z', '10:01:00Z')
run_pass()
change('INSERT INTO clock_steps VALUES (?, 5.0)', '2025-12-01T10:00:00Z')
for table in ('computer_samples', 'task_cpu', 'test_runs', 'trace_files'):
    change('DROP TABLE ' + table)
run_pass()
assert (count('computer_samples'), count('test_runs')) == (1, 1)
assert (count('clock_steps'), count('runs')) == (1, 1)
";

/// Claude sends four commands in one turn, and they run one after the other.
/// The command `c` has no mark, but `d` waits for its end.
const TIMES: &str = r"
add_run('p-rho', RUN)
lines = [
    bash('10:00:00.000Z', 'a', MARK + 'cargo fmt --check'),
    bash('10:00:01.000Z', 'b', MARK + 'cargo test'),
    bash('10:00:02.000Z', 'c', 'cargo test'),
    bash('10:00:03.000Z', 'd', MARK + 'cargo build --locked'),
    result('10:00:05.000Z', 'a'),
    result('10:00:45.500Z', 'b', 'Exit code 101', True),
    result('10:00:50.000Z', 'c'),
    result('10:00:52.000Z', 'd'),
    bash('10:01:00.000Z', 'e', MARK + 'cargo test'),
    result('10:01:30.000Z', 'e'),
    bash('10:02:00.000Z', 'f', 'echo x && ' + MARK + 'cargo test'),
    result('10:02:30.000Z', 'f'),
]
trace('p-rho', RUN, 'test_before.2', lines)
run_pass()
got = rows('SELECT step, started, ended, seconds, ok, others FROM test_runs ORDER BY started')
want = [
    ('test_before', '10:00:00.000Z', '10:00:05.000Z', 5.0, 1, 0),
    ('test_before', '10:00:05.000Z', '10:00:45.500Z', 40.5, 0, 0),
    ('test_before', '10:00:50.000Z', '10:00:52.000Z', 2.0, 1, 0),
    ('test_before', '10:01:00.000Z', '10:01:30.000Z', 30.0, 1, 0),
]
assert len(got) == len(want), got
for g, w in zip(got, want):
    day = [x.replace('2025-12-01T', '') for x in g[1:3]]
    assert (g[0], *day) == w[:3] and near(g[3], w[3]) and g[4:] == w[4:], (g, w)
who = rows('SELECT DISTINCT project, run_id FROM test_runs')
assert who == [(home + '/p-rho', RUN)], who
# The table has no text of a command.
everything = json.dumps(rows('SELECT * FROM test_runs'))
assert 'cargo' not in everything, everything
";

/// No start and end of these commands is sure.
const NO_ROW: &str = r"
add_run('p-rho', RUN)
test = MARK + 'cargo test'
alone = dict(
    one=[bash('10:00:00Z', 'a', test, run_in_background=True), result('10:00:01Z', 'a')],
    two=[bash('10:00:00Z', 'a', test), result('10:00:01Z', 'a', backgroundTaskId='b1')],
    three=[bash('10:00:00Z', 'a', test), result('10:00:01Z', 'a', 'The command was moved to the background.')],
    four=[bash('10:00:00Z', 'a', test)],
    five=[bash(None, 'a', test), result('10:00:01Z', 'a')],
    six=[bash('10:00:00Z', 'a', test), result(None, 'a')],
    seven=[bash('10:00:09Z', 'a', test), result('10:00:01Z', 'a')],
    # Codex gives no times.
    eight=[dict(type='item.completed', item=dict(type='command_execution', command=test, exit_code=0))],
)
for name, lines in alone.items():
    trace('p-rho', RUN, name + '.1', lines)
out = run_pass()
got = rows('SELECT * FROM test_runs')
assert got == [], got
assert 'Traceback' not in out.stderr, out.stderr
";

/// `check` starts at the end of `build`, so the two are not at work at the
/// same time. `repair` has no length.
const OTHERS: &str = r"
add_run('p-rho', RUN)
add_run('p-tau', RUN)
tested('p-rho', RUN, 'build', '10:00:00Z', '10:10:00Z')
tested('p-tau', RUN, 'check_tests', '10:05:00Z', '10:15:00Z')
tested('p-rho', RUN, 'check', '10:10:00Z', '10:12:00Z')
tested('p-tau', RUN, 'repair', '10:06:00Z', '10:06:00Z')
run_pass()
others = lambda: dict(rows('SELECT step, others FROM test_runs'))
assert others() == dict(build=2, check_tests=3, check=1, repair=2), others()

# A long test run ends after the first pass. The earlier rows change too.
add_run('p-rho', RUN_2)
tested('p-rho', RUN_2, 'plan', '09:59:00Z', '11:00:00Z')
run_pass()
assert others() == dict(build=3, check_tests=4, check=2, repair=3, plan=4), others()
";

/// With no rows in `test_runs`, a new row proves that the exporter read the
/// file again. The size and the modification time each change alone.
const READ_AGAIN: &str = r"
add_run('p-rho', RUN)
tested('p-rho', RUN, 'build', '10:00:00Z', '10:01:00Z')
path = folder('p-rho', RUN) + '/build.1.trace.jsonl'
earlier = os.stat(path).st_mtime_ns - 5 * 10**9
def look():
    found = []
    for top, _, names in os.walk(home + '/p-rho'):
        for name in names:
            info = os.lstat(top + '/' + name)
            found.append((top, name, info.st_size, info.st_mtime_ns))
    return sorted(found)
before = look()
run_pass()
assert count('test_runs') == 1
change('DELETE FROM test_runs')
run_pass()
assert count('test_runs') == 0, 'the exporter read a file with no change again'
assert look() == before, 'the exporter changed a project'

# Only the modification time changes.
os.utime(path, ns=(earlier, earlier))
run_pass()
assert count('test_runs') == 1, 'the exporter did not see the new modification time'

# Only the size changes.
more = [bash('10:02:00Z', 'b', MARK + 'cargo test'), result('10:03:00Z', 'b')]
trace('p-rho', RUN, 'build.1', more, 'a')
os.utime(path, ns=(earlier, earlier))
for _ in range(2):
    run_pass()
    assert count('test_runs') == 2, rows('SELECT * FROM test_runs')

# The rows stay after the run folder goes away.
shutil.rmtree(folder('p-rho', RUN))
run_pass()
assert count('test_runs') == 2
";

/// The worker writes at the same time. So the last line of a file can be only
/// a part of a line.
const BAD_LINES: &str = r"
add_run('p-rho', RUN)
path = folder('p-rho', RUN)
write(path + '/build.1.trace.jsonl', '\n7\nno json\n' + '[' * 100000 + '\n')
trace('p-rho', RUN, 'build.1', [dict(type='assistant', message=5), dict(type='user', message=dict(content='x'))], 'a')
trace('p-rho', RUN, 'build.1', [bash('10:00:00Z', 'a', MARK + 'cargo test'), result('10:01:00Z', 'a')], 'a')
write(path + '/build.1.trace.jsonl', '{', 'a')
os.symlink(path + '/build.1.trace.jsonl', path + '/review.1.trace.jsonl')
out = run_pass()
got = rows('SELECT step, seconds FROM test_runs')
assert got == [('build', 60.0)], got
bad = [x for x in out.stdout.splitlines() if x.startswith('codeumbrella_bad_lines ')]
assert bad == ['codeumbrella_bad_lines 0'], bad
";

/// Runs `HELPERS` and then `test` with `python3`. The simulated tools are in
/// the folder `bin` of the temp folder.
fn python(name: &str, test: &str) {
    let home = common::temp_folder(name);
    let bin = home.join("bin");
    fs::create_dir_all(&bin).expect("make the folder of the tools");
    common::put_tool(&bin, "ps", PS);
    common::put_tool(&bin, "vm_stat", VM_STAT);
    common::put_tool(&bin, "sysctl", SYSCTL);
    let mut command = Command::new("python3");
    command.args(["-I", "-B", "-c", &format!("{HELPERS}{test}")]);
    command.arg(env!("CARGO_MANIFEST_DIR")).arg(&*home);
    let out = command.output().expect("start python3");
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
}

#[test]
fn a_sample_has_the_memory_the_swap_and_the_processor_use() {
    python("computer-memory", MEMORY);
}

#[test]
fn each_command_counts_for_the_nearest_live_run_above_it() {
    python("computer-tasks", TASKS);
}

#[test]
fn a_sample_comes_each_minute_and_stays_for_30_days() {
    python("computer-rate", RATE);
}

#[test]
fn a_bad_tool_removes_only_its_own_numbers() {
    python("computer-bad", BAD_TOOLS);
}

#[test]
fn with_no_tool_the_pass_is_good_and_sysctl_has_its_full_path() {
    python("computer-none", NO_TOOLS);
}

#[test]
fn a_database_of_an_earlier_version_gets_the_new_tables() {
    python("computer-earlier", EARLIER);
}

#[test]
fn a_test_run_starts_after_the_command_before_it() {
    python("test-runs-times", TIMES);
}

#[test]
fn a_test_command_with_no_sure_time_gives_no_row() {
    python("test-runs-none", NO_ROW);
}

#[test]
fn a_test_run_counts_the_others_of_all_projects() {
    python("test-runs-others", OTHERS);
}

#[test]
fn the_exporter_reads_a_trace_again_only_after_a_change() {
    python("test-runs-again", READ_AGAIN);
}

#[test]
fn a_bad_line_or_a_link_of_a_trace_changes_no_other_row() {
    python("test-runs-bad", BAD_LINES);
}
