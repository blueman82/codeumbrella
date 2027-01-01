//! Tests of the numbers of the computer in `scripts/metrics-exporter`. They
//! are the memory, the processor use of each task and the time of each test run.
//! Each test starts the script with `python3 -I` in the temp folder.
//! Simulated tools and a simulated kernel give the numbers. So no test uses the
//! load of this computer. No worker, no network.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::fs;
use std::process::Command;

/// A simulated `ps`. It gives the text of `ps.txt`, or exit 1 with no file.
/// It refuses a different locale, as each tool of the exporter gets `C`.
const PS: &str = r#"#!/bin/sh
[ "$LC_ALL" = C ] || exit 1
[ "$*" = "-A -o pid=,ppid=" ] || exit 1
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
/// the layout of macOS. `SIMULATED` starts the exporter with a test function in
/// the position of `read_kernel`. That function reads `kernel.json`.
const HELPERS: &str = r"
import calendar, importlib.machinery, importlib.util, json, os, resource, shutil, sqlite3, subprocess, sys, time
root, home = sys.argv[1:]
db = home + '/metrics.db'
script = root + '/scripts/metrics-exporter'
RUN, RUN_2 = 'run-1764583200-0001', 'run-1764583200-0002'
TIME = '%Y-%m-%dT%H:%M:%SZ'
place = dict(os.environ, HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
place.update(LC_ALL='de_DE.UTF-8', PATH=home + '/bin:' + os.environ['PATH'])

SIMULATED = '''
import importlib.machinery, importlib.util, json, sys
script, numbers = sys.argv[1:3]
loader = importlib.machinery.SourceFileLoader('exporter', script)
m = importlib.util.module_from_spec(importlib.util.spec_from_loader('exporter', loader))
loader.exec_module(m)
def read_kernel(pids):
    asked = set(pids)
    with open(numbers) as f:
        found = json.load(f)
    commands = {int(p): tuple(v) for p, v in found['commands'].items() if int(p) in asked}
    return found['awake'], found['ticks'], commands
m.read_kernel = read_kernel
sys.exit(m.main(sys.argv[3:]))
'''

TOOLS = {
    'ps': '''    0     0
    1     0
  100     1
  150   100
  200   150
  210   200
  211   210
  300     1
  400     1
  500     1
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

def load():
    # Gives the exporter as a module, with no pass.
    loader = importlib.machinery.SourceFileLoader('exporter', script)
    m = importlib.util.module_from_spec(importlib.util.spec_from_loader('exporter', loader))
    loader.exec_module(m)
    return m

def write(path, text, mode='w'):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, mode) as f:
        f.write(text)

def tools():
    for name, text in TOOLS.items():
        write(f'{home}/bin/{name}.txt', text)

def kernel(awake, ticks, commands):
    write(home + '/kernel.json', json.dumps(dict(awake=awake, ticks=ticks, commands=commands)))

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
    command = [sys.executable, '-I', '-B', '-c', SIMULATED, script, home + '/kernel.json']
    command += ['--once', '--no-notify', '--print-metrics', '--db', db]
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

def forget():
    # With no row, the next pass writes a sample. The numbers of the kernel stay.
    change('DELETE FROM computer_samples')
    change('DELETE FROM task_cpu')

def sample(awake, ticks, commands):
    # A command is (parent, start, own, ended), or only (parent,) if the kernel
    # gives an error for it. The run RUN has the command 100, and RUN_2 has 200.
    if os.path.exists(db):
        forget()
    text = ''.join(f'{pid} {c[0]}\n' for pid, c in {1: (0,), **commands}.items())
    write(home + '/bin/ps.txt', text)
    kernel(awake, ticks, {pid: c[1:] for pid, c in commands.items() if len(c) == 4})
    add_run('p-rho', RUN, 'Running', 100)
    add_run('p-rho', RUN_2, 'Running', 200)
    run_pass()
    return rows('SELECT cpu_cores FROM computer_samples')[0][0], dict(rows('SELECT run_id, cores FROM task_cpu'))

def count(table):
    return rows('SELECT count(*) FROM ' + table)[0][0]

def ago(seconds):
    return time.strftime(TIME, time.gmtime(time.time() - seconds))

def near(a, b):
    return a is not None and abs(a - b) < 0.0001

def same(a, b):
    return a is None if b is None else near(a, b)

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

def ended(step, at, summary, ok=True, **more):
    return dict(dict(step=step, time='2025-12-01T' + at, summary=summary, ok=ok, seconds=366), **more)

def log(project, run, lines, mode='w'):
    text = ''.join(json.dumps(line) + '\n' for line in lines)
    write(folder(project, run) + '/log.jsonl', text, mode)

MARK = ': test_command; '
SHOW, WAIT = 'show_github_checks', 'wait_for_joined_checks'
tools()
kernel(1000.0, [0, 0, 0, 0], {})
";

/// The memory in use is (490000 - 10000 + 200000 + 250000) pages. Between the
/// samples, the cores were busy for 47400 ticks in 60 seconds. The idle ticks
/// do not count.
const MEMORY: &str = r"
add_run('p-rho', RUN)
kernel(1000.0, [60000, 30000, 900000, 500], {})
run_pass()
# The first sample has no earlier one.
assert rows('SELECT cpu_cores FROM computer_samples') == [(None,)]
forget()
kernel(1060.0, [90000, 47000, 924600, 900], {})
run_pass()
got = rows('SELECT memory_used, memory_total, swap_used, cpu_cores, time FROM computer_samples')
assert len(got) == 1, got
used, total, swap, cores, at = got[0]
assert (used, total, swap) == (15237120000, 68719476736, 1067712512), got
assert near(cores, 7.9), got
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

# The start, the own time and the time of the ended children.
first = {100: (500.0, 10.0, 5.0), 150: (900.0, 20.0, 0.0), 200: (950.0, 5.0, 5.0), 210: (960.0, 30.0, 100.0),
         211: (970.0, 12.0, 0.0), 300: (800.0, 7.0, 0.0), 400: (10.0, 1.0, 1.0), 500: (10.0, 1.0, 1.0)}
second = {100: (500.0, 11.0, 5.0), 150: (900.0, 50.0, 29.0), 200: (950.0, 6.0, 5.0), 210: (960.0, 60.0, 189.0),
          211: (970.0, 72.0, 0.0), 300: (800.0, 7.0, 0.0), 400: (10.0, 61.0, 1.0), 500: (10.0, 61.0, 1.0)}
kernel(1000.0, [0, 0, 0, 0], first)
run_pass()
assert rows('SELECT cores FROM task_cpu') == [(None,)] * 3, rows('SELECT * FROM task_cpu')
forget()
kernel(1060.0, [60000, 0, 0, 0], second)
out = run_pass()
told = [x for x in out.stderr.splitlines() if x.startswith('metrics-exporter:')]
assert told == [], told
got = {(os.path.basename(p), r): c for p, r, c in rows('SELECT project, run_id, cores FROM task_cpu')}
want = {('p-rho', RUN): 1.0, ('p-rho', RUN_2): 3.0, ('p-tau', RUN): 0.0}
assert set(got) == set(want), got
assert all(near(got[k], want[k]) for k in want), got
at_once = rows('SELECT count(*) FROM task_cpu JOIN computer_samples USING (time)')
assert at_once == [(3,)], at_once
full = rows('SELECT DISTINCT project FROM task_cpu ORDER BY project')
assert full == [(home + '/p-rho',), (home + '/p-tau',)], full
";

/// Each condition has two samples, 60 seconds apart. The result is the time in
/// seconds that each run used between them.
const ENDED: &str = r"
TOP = (1, 500.0, 10.0, 40.0)
KID, GRANDKID = (100, 900.0, 20.0, 0.0), (110, 901.0, 300.0, 0.0)
found = {
    'short commands started and ended between the samples':
        ({100: TOP}, {100: (1, 500.0, 11.0, 99.0)}, {RUN: 60.0}),
    'the earlier time of an ended command does not count again':
        ({100: TOP, 110: (100, 900.0, 20.0, 30.0)}, {100: (1, 500.0, 10.0, 96.0)}, {RUN: 6.0}),
    'a command and its child ended':
        ({100: TOP, 110: KID, 120: GRANDKID}, {100: (1, 500.0, 10.0, 366.0)}, {RUN: 6.0}),
    'a new command counts with its ended children':
        ({100: TOP}, {100: TOP, 130: (100, 1001.0, 15.0, 5.0)}, {RUN: 20.0}),
    'a new command has the number of an ended one':
        ({100: TOP, 110: (100, 900.0, 20.0, 30.0)},
         {100: (1, 500.0, 10.0, 92.0), 110: (100, 1030.0, 4.0, 0.0)}, {RUN: 6.0}),
    'a kill lost the time of a child, and the result is not below 0':
        ({100: TOP, 110: KID, 120: GRANDKID}, {100: (1, 500.0, 13.0, 61.0)}, {RUN: 3.0}),
    'a child lives longer than its parent':
        ({100: TOP, 110: KID, 120: GRANDKID},
         {100: (1, 500.0, 10.0, 65.0), 120: (1, 901.0, 330.0, 0.0)}, {RUN: 5.0}),
    'an earlier command that no sample has adds no time':
        ({100: TOP}, {100: TOP, 140: (100, 700.0, 50.0, 9.0)}, {RUN: 0.0}),
    'the kernel cannot read a command below the run':
        ({100: TOP}, {100: (1, 500.0, 12.0, 40.0), 150: (100,)}, {RUN: 2.0}),
    'the kernel cannot read the command of the run':
        ({100: TOP}, {100: (1,)}, {RUN: None}),
    'the sample before does not have the command of the run':
        ({}, {100: TOP}, {RUN: None}),
    'the run started after the sample before':
        ({}, {100: (1, 1010.0, 3.0, 9.0)}, {RUN: 12.0}),
    'a goal does not get the earlier time of its ended task':
        ({100: TOP, 200: (100, 600.0, 50.0, 400.0)}, {100: (1, 500.0, 11.0, 495.0)}, {RUN: 6.0}),
}
for name, (first, second, want) in found.items():
    sample(1000.0, [0, 0, 0, 0], first)
    _, got = sample(1060.0, [60000, 0, 0, 0], second)
    used = {run: cores if cores is None else cores * 60 for run, cores in got.items()}
    assert set(used) == set(want), (name, used)
    assert all(same(used[run], want[run]) for run in want), (name, used)
";

/// A number with no good earlier sample is missing, and it is not 0.
const GAPS: &str = r"
def check(name, awake, ticks, own, want):
    total, tasks = sample(awake, ticks, {100: (1, 5.0, own, 0.0)})
    got = (total, tasks[RUN])
    assert all(same(g, w) for g, w in zip(got, want)), (name, got)

NONE = (None, None)
check('the first sample', 1000.0, [0, 0, 0, 0], 10.0, NONE)
check('the longest gap', 1300.0, [30000, 15000, 9, 15000], 310.0, (2.0, 1.0))
check('a gap that is too long', 1601.0, [60000, 15000, 9, 15000], 320.0, NONE)
check('the sample after that gap', 1661.0, [66000, 15000, 9, 15000], 350.0, (1.0, 0.5))
check('no time went by', 1661.0, [66000, 15000, 9, 15000], 350.0, NONE)
check('the computer started again', 20.0, [100, 0, 0, 0], 1.0, NONE)
check('no ticks', 80.0, None, 31.0, NONE)
check('no ticks in the sample before', 140.0, [9000, 0, 0, 0], 61.0, NONE)
check('the ticks went down', 200.0, [8000, 0, 90000, 0], 91.0, NONE)
check('the ticks grow again', 260.0, [8000, 6000, 90000, 0], 121.0, (1.0, 0.5))

# With no ticks, one line on stderr tells it, and the pass goes on. With ticks,
# no line comes.
LINE = 'metrics-exporter: cannot read the processor use of the kernel'
for awake, ticks, lines in ((320.0, None, 1), (380.0, [8000, 9000, 90000, 0], 0)):
    forget()
    kernel(awake, ticks, {100: (5.0, 130.0, 0.0)})
    out = run_pass()
    told = [x for x in out.stderr.splitlines() if x.startswith('metrics-exporter:')]
    assert len(told) == lines and all(x.startswith(LINE) for x in told), (ticks, out.stderr)
    assert rows('SELECT memory_used FROM computer_samples') == [(15237120000,)], ticks
";

/// The kernel gives the two times of the command of this test. `getrusage`
/// gives the same times with a different function. The test also reads the
/// ticks and the clock before and after the exporter does. The numbers of the
/// exporter are between them, with each load of the computer.
const KERNEL: &str = r"
import ctypes
library = ctypes.CDLL(None)
def count_ticks():
    # The number 3 is HOST_CPU_LOAD_INFO. It gives user, system, idle and nice.
    found, size = (ctypes.c_uint32 * 4)(), ctypes.c_uint32(4)
    error = library.host_statistics(library.mach_host_self(), 3, found, ctypes.byref(size))
    assert error == 0, error
    return list(found)
def apart(a, b):
    # A counter has 32 bits, and after its maximum it starts again at 0.
    return (a - b + 2**31) % 2**32 - 2**31
def clock():
    return time.clock_gettime(time.CLOCK_UPTIME_RAW)

inner = [sys.executable, '-I', '-S', '-c', 'sum(range(3000000))']
# Each child starts a child of its own, and all of them end before the read.
outer = f'import subprocess; subprocess.run({inner!r}, check=True)'
for _ in range(5):
    subprocess.run([sys.executable, '-I', '-c', outer], check=True)
gone = subprocess.Popen(inner)
gone.wait()
m = load()
def spent(who):
    used = resource.getrusage(who)
    return used.ru_utime + used.ru_stime
before, clock_before, ticks_before = spent(resource.RUSAGE_SELF), clock(), count_ticks()
awake, ticks, commands = m.read_kernel([os.getpid(), gone.pid])
after, clock_after, ticks_after = spent(resource.RUSAGE_SELF), clock(), count_ticks()
children = spent(resource.RUSAGE_CHILDREN)
assert set(commands) == {os.getpid()}, commands
start, own, ended_time = commands[os.getpid()]
assert before - 0.02 <= own <= after + 0.02, (before, own, after)
assert children > 0.1 and abs(ended_time - children) <= 0.05 * children, (children, ended_time)
assert clock_before - 0.01 <= awake <= clock_after + 0.01, (clock_before, awake, clock_after)
# This command started less than one hour before, on the same clock.
assert max(0, awake - 3600) < start < awake, (start, awake)
assert ticks is not None and len(ticks) == 4, ticks
for name, low, got, high in zip(('user', 'system', 'idle', 'nice'), ticks_before, ticks, ticks_after):
    # The kernel can round a counter, so 100 ticks less or more are good.
    assert apart(got, low) >= -100 and apart(high, got) >= -100, (name, low, got, high)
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

/// Each tool gives an error, no text or a text with no number. Without `ps`,
/// the kernel still gives the total. The number of the task is then missing.
const BAD_TOOLS: &str = r"
awake = 1000.0
def next_pass():
    global awake
    awake += 60
    if os.path.exists(db):
        forget()
    kernel(awake, [int(awake * 100), 0, 0, 0], {100: (500.0, 10.0, 0.0)})
    add_run('p-rho', RUN, 'Running', 100)
    return run_pass()

NAMES = ('cpu_cores', 'memory_used', 'memory_total', 'swap_used')
LOST = dict(ps=(), vm_stat=('memory_used',), sysctl=('memory_total', 'swap_used'))
for tool, lost in LOST.items():
    for text in (None, '', 'no number here\n'):
        tools()
        next_pass()
        if text is None:
            os.remove(f'{home}/bin/{tool}.txt')
        else:
            write(f'{home}/bin/{tool}.txt', text)
        out = next_pass()
        got = rows('SELECT ' + ', '.join(NAMES) + ' FROM computer_samples')
        assert len(got) == 1, (tool, text, got)
        empty = {n for n, v in zip(NAMES, got[0]) if v is None}
        assert empty == set(lost), (tool, text, got)
        assert near(got[0][0], 1.0), (tool, text, got)
        task = rows('SELECT cores FROM task_cpu')
        assert task == [(None if tool == 'ps' else 0.0,)], (tool, text, task)
        told = [x for x in out.stderr.splitlines() if x.startswith('metrics-exporter: cannot use ')]
        assert len(told) == 1, (tool, text, out.stderr)
        assert told[0].startswith(f'metrics-exporter: cannot use {tool}: '), told
        assert 'Traceback' not in out.stderr, out.stderr
";

/// The `PATH` of the launchd file has no `/usr/sbin`, so `sysctl` is not on
/// it. No tool starts here: a test function takes the position of `run`. Each
/// tool on the `PATH` is not there, and the full path is at its time limit.
const NO_TOOLS: &str = r"
add_run('p-rho', RUN, 'Running', 100)
os.environ.update(place, PATH=home + '/none')
m = load()
started = []
def run(command, **named):
    locale = (named.get('env') or {}).get('LC_ALL')
    started.append((list(command), named.get('timeout'), locale))
    if command[0] == '/usr/sbin/sysctl':
        raise subprocess.TimeoutExpired(command, 5)
    raise FileNotFoundError(2, 'no such tool', command[0])
m.subprocess.run = run
m.read_kernel = lambda pids: (1000.0, None, {})
code = m.main(['--once', '--no-notify', '--db', db, '--project', home + '/p-rho'])
assert code == 0, code
commands = [command for command, _, _ in started]
assert ['/usr/sbin/sysctl', '-n', 'hw.memsize', 'vm.swapusage'] in commands, commands
# A sample starts these three tools and no other one.
names = sorted(os.path.basename(command[0]) for command in commands)
assert names == ['ps', 'sysctl', 'vm_stat'], names
# The check is here, because the exporter can catch an error of `run`.
for command, limit, locale in started:
    assert (limit, locale) == (5, 'C'), (command, limit, locale)
got = rows('SELECT memory_used, memory_total, swap_used, cpu_cores FROM computer_samples')
assert got == [(None, None, None, None)], got
";

/// The database of an earlier version has none of the five tables.
const EARLIER: &str = r"
add_run('p-rho', RUN)
tested('p-rho', RUN, 'build', '10:00:00Z', '10:01:00Z')
run_pass()
change('INSERT INTO clock_steps VALUES (?, 5.0)', '2025-12-01T10:00:00Z')
for table in ('computer_samples', 'task_cpu', 'test_runs', 'trace_files', 'kernel_last'):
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

/// The field `seconds` of the log has no wait. A step can be good with a bad
/// check, after a repair with no new commit.
const LOCAL: &str = r"
GOOD = 'Checks: 1 good, 0 bad, on this computer.'
MORE = '\nCommit: 1\nhttps://github.com/a/b/pull/1'
GAVE = '\nThe command `sh` gave it.'
add_run('p-rho', RUN)
add_run('p-tau', RUN)
log('p-rho', RUN, [
    ended('copy', '09:00:00Z', ''),
    ended(SHOW, '10:06:36.430284Z', GOOD + MORE),
    ended(WAIT, '10:20:00Z', 'Error: Checks: 0 good, 1 bad, on this computer. Bad: `test`.' + GAVE, False, seconds=60),
    ended(SHOW, '10:30:00Z', 'Joined code: x\nChecks: 1 good, 1 bad, on this computer. Bad: `test`.' + MORE, seconds=90),
    ended(SHOW, '10:40:00Z', 'Error: Fault: Local | test | 791563110\nOutput: x\n| one line' + GAVE, False, seconds=262),
    ended('check_goal_pr', '10:50:00Z', 'Error: To go on, push it.\nFault: Local | test | 1' + GAVE, False, seconds=100),
])
# A worker tests during the first local check.
tested('p-tau', RUN, 'build', '10:01:00Z', '10:02:00Z')
run_pass()
COLUMNS = 'SELECT n, step, started, ended, seconds, ok, others FROM test_runs WHERE trace = '
ROWS = COLUMNS + chr(39) + 'log.jsonl' + chr(39) + ' ORDER BY n'
DAY = '2025-12-01T'
want = [
    (2, SHOW, DAY + '10:00:30Z', DAY + '10:06:36.430284Z', 366, 1, 1),
    (3, WAIT, DAY + '10:19:00Z', DAY + '10:20:00Z', 60, 0, 0),
    (4, SHOW, DAY + '10:28:30Z', DAY + '10:30:00Z', 90, 0, 0),
    (5, SHOW, DAY + '10:35:38Z', DAY + '10:40:00Z', 262, 0, 0),
    (6, 'check_goal_pr', DAY + '10:48:20Z', DAY + '10:50:00Z', 100, 0, 0),
]
assert rows(ROWS) == want, rows(ROWS)
worker = rows('SELECT run_id, others FROM test_runs WHERE trace LIKE ' + chr(39) + 'build%' + chr(39))
assert worker == [(RUN, 1)], worker

# A second pass makes no second row. A new line gives one more row.
run_pass()
assert rows(ROWS) == want, rows(ROWS)
log('p-rho', RUN, [ended(SHOW, '10:07:00Z', GOOD + MORE, seconds=60)], 'a')
run_pass()
got = rows(ROWS)
assert len(got) == 6 and got[5][:3] == (7, SHOW, DAY + '10:06:00Z'), got
assert (got[0][6], got[5][6]) == (2, 1), got
shutil.rmtree(folder('p-rho', RUN))
run_pass()
assert rows(ROWS) == got, rows(ROWS)
";

/// No local check ran in these steps, or its time is not sure.
const NO_LOCAL: &str = r"
GOOD = 'Checks: 1 good, 0 bad, on this computer.'
add_run('p-rho', RUN)
missing = ended(SHOW, '10:00:00Z', GOOD)
del missing['seconds']
log('p-rho', RUN, [
    ended(SHOW, '10:00:00Z', 'Checks: 5 good, 0 bad.'),
    # The name of a check on GitHub can have each text.
    ended(SHOW, '10:00:00Z', 'Checks: 5 good, 1 bad. Bad: `' + GOOD + '`.'),
    ended(SHOW, '10:00:00Z', 'Error: Fault: GitHub | test | 3\nhttps://github.com/a\n| Fault: Local | test', False),
    ended(SHOW, '10:00:00Z', 'Step show_github_checks: Error: Docker does not answer, so no check started.', False),
    ended('build', '10:00:00Z', GOOD),
    missing,
    ended(SHOW, '10:00:00Z', GOOD, seconds=True),
    ended(SHOW, '10:00:00Z', GOOD, seconds='366'),
    ended(SHOW, 'no time', GOOD),
    ended(SHOW, '10:00:00Z', None),
])
out = run_pass()
got = rows('SELECT * FROM test_runs')
assert got == [], got
assert 'Traceback' not in out.stderr, out.stderr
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
fn the_time_of_an_ended_command_counts_one_time() {
    python("computer-ended", ENDED);
}

#[test]
fn a_number_with_no_good_earlier_sample_is_missing() {
    python("computer-gaps", GAPS);
}

#[test]
fn the_kernel_gives_the_time_of_the_ended_children() {
    python("computer-kernel", KERNEL);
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

#[test]
fn a_local_check_gives_a_row_with_its_time_and_no_wait() {
    python("test-runs-local", LOCAL);
}

#[test]
fn a_step_with_no_local_check_gives_no_row() {
    python("test-runs-no-local", NO_LOCAL);
}
