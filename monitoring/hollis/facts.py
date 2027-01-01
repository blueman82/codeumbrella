"""Reads the run folders of all projects, and the monitoring database if it is there. It writes nothing."""
import contextlib, glob, hashlib, json, os, pathlib, re, socket, sqlite3, stat, statistics, subprocess, sys, time, urllib.request
from datetime import datetime

import words
from run_waits import dead_since, kill_stop, pauses

CONFIG = os.environ.get('XDG_CONFIG_HOME') or os.path.expanduser('~/.config')
SHARE = os.environ.get('XDG_DATA_HOME') or os.path.expanduser('~/.local/share')
DATABASE = SHARE + '/codeumbrella/metrics.db'
HOLLIS = SHARE + '/codeumbrella/hollis'  # the data folder of Hollis
OTHERS = 'others.txt'  # the file in that folder with the runs that a chat owns
EXPORTER = 'http://127.0.0.1:9477/metrics'  # the numbers of this moment, which Prometheus also reads
LIMIT = 30  # minutes: the time limit of one worker
RINGS = 6   # active runs come first, and then the newest ones
HOURS = 24  # a stopped task stays on the first screen this long after its stop, and a merged one this long after its start, or less when newer tasks use its position
# Commands whose bad exit is a true problem. Other commands use a bad exit only to pick the next step.
TROUBLE = ('ste_check_plan', 'ste_check', 'take_master', 'size_check', 'test_before', 'required_checks', 'show_github_checks', 'wait_for_joined_checks')
CHECKS = TROUBLE[-2:]  # these steps run the checks on this computer, if the sheet has the line `checks: local`
MERGED = dict(wait_for_merge='merge', wait_for_goal='merge_goal')  # the step that sees the merge, and the command that did it
CACHE = {}
HELD = {}
HIDDEN = {}  # the projects with hidden text, from the last good reading
# The only words about an action of a hidden project. The usual words can have the name of a file.
ACTIONS = dict(say='Writes a comment', think='Thinks', test='Runs a check', read='Reads', change='Changes a file')


def ms(text):
    whole, _, part = text.rstrip('Z').partition('.')
    return round(datetime.fromisoformat(whole + '+00:00').timestamp() * 1000) + int((part + '000')[:3])


def cached(path, read):
    """The result of `read(path)`, made again only after the file changed. None if there is no file."""
    try:
        s = os.stat(path)
    except OSError:
        return None
    if CACHE.get(path, (None,))[0] != (s.st_mtime_ns, s.st_size):
        CACHE[path] = ((s.st_mtime_ns, s.st_size), read(path))
    return CACHE[path][1]


# On macOS, O_NOFOLLOW_ANY refuses a link in each part of a path. Python 3.9 has no name for it.
NO_LINK = 0x20000000 if sys.platform == 'darwin' else os.O_NOFOLLOW


def plain_text(name, folder=None):
    """The text of a usual file with one name, or None. The check and the read use the same open file."""
    with open(os.open(name, os.O_RDONLY | NO_LINK | os.O_NONBLOCK, dir_fd=folder), errors='replace') as f:
        found = os.fstat(f.fileno())
        return f.read() if stat.S_ISREG(found.st_mode) and found.st_nlink == 1 else None


def papers(d):
    """The text of each paper of a run, by its name. None if one of them is a link or no usual file.
    A worker writes the papers, so a link can point at a private file of the person."""
    if not os.path.lexists(d + 'papers'):
        return {}
    out = None if os.path.islink(d + 'papers') else {}
    try:
        for root, dirs, files, folder in os.fwalk(d + 'papers'):
            if out is None or any(stat.S_ISLNK(os.stat(x, dir_fd=folder, follow_symlinks=False).st_mode) for x in dirs):
                return None
            for x in sorted(files):
                text = plain_text(x, folder)
                if text is None:
                    return None
                out[os.path.relpath(os.path.join(root, x), d + 'papers')] = text
    except OSError:
        return None
    return out


def read_lines(path):
    out = []
    for line in open(path, errors='replace'):
        try:
            x = json.loads(line)
        except (ValueError, RecursionError):
            continue  # a run can be in the middle of writing its last line, and a line can nest too deep
        if isinstance(x, dict):
            out.append(x)
    return out


def lines(path):
    return cached(path, read_lines) or []


def read_state(path):
    try:
        return json.load(open(path))
    except ValueError:
        return None


def projects(hidden=()):
    """Each project of the list: its name, its folder, and if its task text stays hidden."""
    try:
        paths = [p.strip().rstrip('/') for p in open(CONFIG + '/codeumbrella/projects') if p.strip()]
    except OSError:
        paths = []
    try:
        os.stat(DATABASE)
        flags = query('select path, name from projects where hide_text', None)
        if flags is not None:
            HIDDEN['known'] = {x.rstrip('/') for f in flags for x in f if x}
    except FileNotFoundError:
        HIDDEN.setdefault('known', set())  # a database that goes away does not show a hidden project
    except OSError:
        pass
    # If the database is there but does not tell its settings, each project stays hidden.
    known = HIDDEN.get('known')
    return [dict(name=os.path.basename(p), runs=p + '/.codeumbrella/runs/', hidden=known is None or bool({p, os.path.basename(p)} & (known | set(hidden)))) for p in dict.fromkeys(paths) if os.path.isdir(p + '/.codeumbrella/runs')]


def private(path, hidden=()):
    """If a path is in a hidden project, also in one with no runs. A path that is not clear is private too."""
    projects(hidden)  # it reads the settings again
    known = HIDDEN.get('known')
    if known is None or not os.path.isabs(path or ''):
        return True
    names, full = {x.casefold() for x in known | set(hidden)}, os.path.realpath(path).casefold()
    return any(n in full.split('/') if '/' not in n else (full + '/').startswith(os.path.realpath(n).casefold() + '/') for n in names)


def query(sql, failed=()):
    if not os.path.exists(DATABASE):
        return failed
    try:
        with sqlite3.connect(f'file:{DATABASE}?mode=ro', uri=True, timeout=1) as c:
            return c.execute(sql).fetchall()
    except sqlite3.Error:
        return failed


def read_acts(path):
    """Each action as [start, end or None, kind, plain words, exact words, what went bad]. A tool result gives the end."""
    out, waiting = [], {}
    for x in read_lines(path):
        if not x.get('timestamp') or x.get('type') not in ('assistant', 'user') or x.get('parent_tool_use_id'):
            continue
        t, content = ms(x['timestamp']), x['message'].get('content', [])
        for b in content if isinstance(content, list) else []:
            if b.get('type') == 'text' and x['type'] == 'assistant' and b['text'].strip():
                out.append([t, t, 'say', words.clean(b['text'].strip()[:1500]), b['text'].strip()[:1500], ''])
            elif b.get('type') == 'tool_use':
                waiting[b['id']] = [t, None, *words.action(b['name'], b['input']), '']
                out.append(waiting[b['id']])
            elif b.get('type') == 'tool_result' and b.get('tool_use_id') in waiting:
                a, c = waiting[b['tool_use_id']], b.get('content')
                a[1] = t
                if b.get('is_error'):
                    a[5] = words.trouble(a[2], c if isinstance(c, str) else ' '.join(p.get('text', '') for p in c or [] if isinstance(p, dict)))
    return out


def moments(acts):
    """Joins small actions of one kind that come one after the other. A bad, long or open action stays alone."""
    out = []
    for a in acts:
        p = out[-1] if out else None
        small = lambda q: q[2] in ('read', 'change', 'words', 'run') and not q[5] and q[1] and q[1] - q[0] < 20000
        together = p and p[2] == a[2] != 'say' and p[1] and a[1] and not p[5] and not a[5] and a[0] < p[1] - 1000  # at the same time
        if together or p and small(a) and small(p) and p[2] == a[2] and a[0] - p[1] < 60000:
            p[1], p[6], p[7] = max(p[1], a[1]), p[6] + [[a[3], a[4]]], p[7] or together
        else:
            out.append(a[:6] + [[[a[3], a[4]]], False])
    for m in out:
        said = list(dict.fromkeys(s for s, _ in m[6]))
        if len(m[6]) > 1:
            read = [re.sub(r'^\w+ ', '', s) for s in said if re.match(r'(Reads|Changes) the ', s) and ', then' not in s]
            m[3] = (said[0].split()[0] + ' ' + words.listed(read)) if len(read) == len(said) and len({s.split()[0] for s in said}) == 1 else said[0] + (f', and {len(m[6]) - 1} more ' + ('at the same time' if m[7] else 'small actions') if len(said) > 1 else f', {len(m[6])} times')
        m[4] = '\n\n'.join(x for _, x in m[6] if x)[:4000]
        m[6] = len(m[6])
        del m[7]
    return out


def add_acts(d, items):
    """Give each trace to the one worker of its step that started nearest to it."""
    workers = [i for i in items if i['kind'] == 'worker']
    for i in workers:
        i['acts'] = []
    for p in glob.glob(d + '*.trace.jsonl'):
        step, found = os.path.basename(p).split('.')[0], cached(p, read_acts)
        step = 'inspector' if step == 'inspect' else step
        near = [i for i in workers if i['step'] == step or (i['end'] is None and found and found[0][0] >= i['start'] - 6000)]
        if found and near:
            best = min(near, key=lambda i: (abs(i['start'] - found[0][0]), i['step'] != step))
            best['acts'] = sorted(best['acts'] + found, key=lambda x: x[0])
    for i in workers:
        i['acts'] = moments(i['acts'])


def local_checks(d):
    """The checks that ran on this computer before the merge: the commit, and the result of each check of the list of now.
    A check that is new or that changed after its run has no result."""
    try:
        text = plain_text(d + 'local-checks') or ''
    except OSError:
        text = ''
    commit, said, folder = re.match(r'commit (\w+)\n', text), text.split('\n'), d.split('/runs/')[0] + '/local-checks/'
    blob = lambda x: hashlib.sha1(b'blob %d\0' % len(x) + x).hexdigest()  # as `git hash-object`
    out = [x.partition(' ')[0] for x in said if x.startswith(('bad ', 'late '))]
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if os.path.isdir(folder + name) and not name.startswith('.'):
            files = [(f, pathlib.Path(folder, name, f)) for f in ('command', 'image', 'network')]
            made = blob(''.join(f'{f} {blob(p.read_bytes())}\n' for f, p in files if p.is_file()).encode())
            if f'bad {name}' not in said and f'late {name}' not in said:
                out.append('good' if f'good {name}' in said and f'sum {made} {name}' in said else 'no result')
    return commit[1] if commit else '', out


def tries(d, log):
    """The number of the try for each start of a step, from the count of the factory: {(step, place in the log): number}.
    0 is a new plan. A start that did not end yet has the place None."""
    out = {}
    for path in glob.glob(glob.escape(d) + 'history-*.jsonl'):
        step, starts = os.path.basename(path)[8:-6], [x for x in lines(path) if isinstance(x.get('number'), int) and isinstance(x.get('log'), int)]
        for x, after in zip(starts, [*starts[1:], None]):
            place = next((n for n in range(x['log'], min(after['log'] if after else len(log), len(log))) if log[n]['step'] == step), None)
            if place is not None or not after:
                out[step, place] = x['number']
    return out


WAIT_NAMES = dict(load='Waits: the computer is too busy', position='Waits for the test position')


def work_start(d, state, events, waits):
    """The start of the open work of a Running run. None if it has none, because it only waits."""
    since = ms(state['since']) if state.get('since') else 0
    waiting = {w.get('step') for _, w, end in waits if not end}
    if waiting and (state['at'] in waiting or dead_since(d, time.time())):
        return None
    # A part of a fan started if it has a `trace` of this start of the fan.
    started = {os.path.basename(p).split('.')[0] for p in glob.glob(glob.escape(d) + '*.trace.jsonl') if os.path.getmtime(p) * 1000 > since} - waiting
    if waiting and not started:
        return None
    first = [next((ms(e['time']) for e in events if e['event'] == 'took_position' and e.get('step') == s and ms(e['time']) > since), None) for s in started]
    return min(first) if first and None not in first else since


def paused(d, state):
    """If a Running run waits for the computer and has no open work."""
    if state['status'] != 'Running' or dead_since(d, time.time()):
        return False
    events = lines(d + 'events.jsonl')
    waits = pauses(events)
    return any(not end for _, _, end in waits) and work_start(d, state, events, waits) is None


def wait_text(w, end):
    """What a wait is for, with the numbers of the factory as they are."""
    if w.get('why') == 'load':
        text = 'The load of the computer was too high.'
        if all(k in w for k in ('load', 'limit', 'minutes_left')):
            load, limit, left = (f"{w[k]:.15g}" for k in ('load', 'limit', 'minutes_left'))
            text = f'The load of the computer was {load}, and the limit is {limit}. At the start of the wait, the step had {left} minutes at the latest.'
    else:
        text = 'Only one test step works at a time.'
    if end and end.get('at_maximum'):
        text += ' Then the step started at the maximum, with a high load.'
    return text


def status_of(state, log, runs):
    """The status for a person. `runs` is the folder of the runs of the project.
    A goal that is `Done` with no merge is `Listed`: its tasks are in the queue.
    A task of a goal that is `Done` is `Trial` until the goal merged."""
    if state['status'] != 'Done':
        return state['status']
    good = lambda of, step: any(x.get('step') == step and x.get('ok') is True for x in of)
    goal = state.get('goal')
    if goal:
        merged = re.fullmatch(r'run-[\w-]+', str(goal)) and good(lines(runs + goal + '/log.jsonl'), 'merge_goal')
        return 'Done' if merged else 'Trial'
    return 'Listed' if good(log, 'queue_tasks') and not good(log, 'merge_goal') else 'Done'


def stops(log, n, state):
    """A bad line that stopped the run: the same step comes next, after a new start, or nothing comes next. Else its result only picked the next step."""
    return not log[n]['ok'] and (log[n + 1]['step'] == log[n]['step'] if n + 1 < len(log) else state.get('at') == log[n]['step'])


CHAT_TIME = 3600  # seconds that a chat has for its answer. After that time, the question is for the person.
MARKS = HOLLIS + '/' + OTHERS  # the marks of the chats. No worker can write this file.


def by_chat(project, rid, state, events):
    """A chat answers this question, and not the person. The chat of the issues 149 and 161 writes the id of each of its runs into a file (D171).
    It also answers the two questions of its goals (D183). Each other chat writes a mark for its run, and the mark gives no answer.
    A task of a goal and an old question stay with the person: that chat can be off."""
    asked = next((e for e in reversed(events) if e['event'] == 'asked'), {})
    if state['status'] != 'Waiting' or not asked or state.get('goal') or goal_of(events):
        return False
    if asked.get('step') not in (('look_at_tasks', 'approve_goal') if goal_names(project, rid, state) else ('look_at_tests', 'approval', 'look_at_tasks')):
        return False
    now, since = time.time(), ms(asked['time']) / 1000
    # Only the earliest mark counts, so a chat cannot get more time with a second one.
    marked = min((t for t in (cached(MARKS, chat_marks) or {}).get(rid, ()) if t <= now), default=None)
    if marked is not None and now - max(since, marked) <= CHAT_TIME:
        return True
    return now - since <= CHAT_TIME and any(rid in (cached(f, chat_runs) or ()) for f in glob.glob(glob.escape(os.path.realpath(project['runs'][:-5])) + '/out-149161-*.txt'))


def chat_marks(path):
    """The times of the marks of each run, in seconds. A mark is a line `<run id> <UTC time>`."""
    out = {}
    try:
        with open(path, errors='replace') as f:
            for line in f:
                if m := re.fullmatch(r'(run-[\w-]+) (\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ)\n?', line):
                    with contextlib.suppress(ValueError):  # no such day or time
                        out.setdefault(m[1], []).append(ms(m[2]) / 1000)
    except OSError:
        return {}
    return out


def chat_runs(path):
    try:
        return set(re.findall(r'^Run: +(run-[\w-]+)$', plain_text(path) or '', re.M))
    except OSError:
        return set()


def goal_of(events):
    """The goal of a task. The name of its queue file starts with the id of that goal."""
    of = next((re.match(r'(run-\d+-\d+)-\d\d-', str(e.get('queue_file'))) for e in events if e['event'] == 'started'), None)
    return of and of[1]


def read_run(project, rid, state, plain):
    d = project['runs'] + rid + '/'
    log, events, inspector = lines(d + 'log.jsonl'), lines(d + 'events.jsonl'), lines(d + 'inspector.jsonl')
    items, count, key = [], {}, project['name'] + '/' + rid
    local, tried = os.path.isdir(d + 'local-output'), tries(d, log)

    def add(step, kind, start, end, bad, text, x=None, place=None):
        x = x or {}
        count[step] = count.get(step, 0) + 1
        job, name = words.step(step)
        if kind in ('gate', 'chat') and not name.startswith('Question'):
            name = 'Question: ' + name[0].lower() + name[1:]
        if local and step in CHECKS:
            name = 'Run the checks on this computer'
        n = tried.get((step, place)) if place is not None or not end else None
        if n == 0:
            name = 'Go back for a new plan'
        elif n and n > 1:
            name += f', try {n}'
        items.append(dict(id=f'{key}/{step}/{count[step]}', step=step, kind=kind, job=job, name=name, start=start, end=end,
                          bad=bool(bad and job != 'attack'), again=n, own=text or '', dollars=x.get('dollars'), model=words.model(x.get('model')), note='', line=place))

    # Each step with a question. A new sheet can have questions that this code does not know.
    # An answer of the machine checks has no question before it.
    gates, skipped, questions = {}, [], {e['step'] for e in events if e['event'] == 'asked' or e.get('by') == 'machine_checks'}
    # The first logs do not mark a worker. But each worker has its own `trace` file.
    traces = {os.path.basename(p).split('.')[0] for p in glob.glob(d + '*.1.trace.jsonl')}
    waits = pauses(events)
    took = [(e.get('step'), ms(e['time'])) for e in events if e['event'] == 'took_position']

    def after_waits(step, start, end):
        # In a log of an earlier version, `seconds` includes the waits.
        return max([start] + [t for s, t in took if s == step and start <= t <= end])

    # An earlier sheet has no step that waits for the merge. There, a run that is Done is merged.
    old_merge = state['status'] == 'Done' and not any(x['step'] in MERGED for x in log)
    for n, x in enumerate(log):
        step, end = x['step'], ms(x['time'])
        if step in questions or words.step(step)[0] == 'gate':
            # A skipped question has no answer, so it takes the text of no answer.
            if (x.get('summary') or '').startswith('No tests question.'):
                skipped.append(x)
            else:
                gates.setdefault(step, []).append(x)
        elif x.get('worker_seconds') is not None or step in traces or (step == 'build' and not x['ok']):
            start = after_waits(step, end - round(x['seconds'] * 1000), end)
            add(step, 'worker', start, start + round(x.get('worker_seconds', x['seconds']) * 1000), not x['ok'], x.get('summary'), x, n)
            items[-1]['late'] = bool(re.search(r'did not end in \d+ minutes', x.get('summary') or ''))
        elif step in TROUBLE and not x['ok'] or local and step in CHECKS or stops(log, n, state):
            add(step, 'command', after_waits(step, end - round(x['seconds'] * 1000), end), end, not x['ok'], x.get('summary'), place=n)
        elif x['ok'] and (step in MERGED or old_merge and step == 'merge'):  # only this step knows that the change is in the main branch. It starts with the merge command before it.
            first = next((y for y in reversed(log[:n]) if y['step'] == MERGED.get(step)), x)
            add(step, 'merge', ms(first['time']) - round(first['seconds'] * 1000), end, False, '', place=n)
            items[-1]['name'] = 'Merged'
    asked, seen = None, {}
    for e in events:
        if e['event'] == 'asked':
            asked = e
        elif e['event'] == 'answered' and (asked or e.get('by') == 'machine_checks'):
            n = seen.get(e['step'], 0)
            seen[e['step']] = n + 1
            found = gates.get(e['step'], [])
            machine = e.get('by') == 'machine_checks'
            add(e['step'], 'gate', ms(e['time'] if machine else asked['time']), ms(e['time']), not e['ok'], found[n].get('summary') if n < len(found) else '')
            if machine:
                items[-1]['late_start'] = True
            asked = None
    # Also an answer from before the event file.
    for x in skipped + [x for step, found in gates.items() for x in found[seen.get(step, 0):]]:
        add(x['step'], 'gate', ms(x['time']) - round(x['seconds'] * 1000), ms(x['time']), not x['ok'], x.get('summary'))
        items[-1]['late_start'] = True
    if asked and state['status'] == 'Waiting':
        add(asked['step'], 'chat' if by_chat(project, rid, state, events) else 'gate', ms(asked['time']), None, False, state.get('note'))
    began = work_start(d, state, events, waits) if state['status'] == 'Running' and state.get('at') else None
    if began is not None:
        add(state['at'], 'worker', began, None, False, '')
    dead = dead_since(d, time.time())
    for n, (_, w, e) in enumerate(waits):
        start, running = ms(w['time']), state['status'] == 'Running'
        stop = ms(e['time']) if e else None if running else start
        killed = kill_stop(start / 1000, e, dead if running else None, lambda t: ms(t) / 1000 if t else None)
        if killed is not None:
            stop = round(killed * 1000)
        why, text = 'load' if w.get('why') == 'load' else 'position', wait_text(w, e)
        items.append(dict(id=f"{key}/{w['step']}/wait{n}", step=w['step'], kind='wait', job='wait', name=WAIT_NAMES[why], start=start, end=stop,
                          bad=False, again=None, own=text, text=text, dollars=None, model='', note=''))
    # A stop in the middle of a step leaves no line in the log. The `trace` of that worker still tells that it worked.
    at = state.get('at') or ''
    traces_at = sorted(glob.glob(f'{d}{glob.escape(at)}.*.trace.jsonl'), key=os.path.getmtime)
    if state['status'] == 'Stopped' and len(traces_at) > sum(x['step'] == at for x in log):
        acts = cached(traces_at[-1], read_acts)
        if acts:
            add(at, 'worker', acts[0][0], max(acts[0][0], round(os.path.getmtime(traces_at[-1]) * 1000)), True, '')
            items[-1]['cut'] = True
    for i in inspector:
        hit = [x for x in items if x['step'] == i['step'] and x['bad'] and x['end'] <= ms(i['time']) + 1000]
        for x in hit:
            x['cause'] = x.get('cause') or i['line']
        end = ms(i['time'])
        add('inspector', 'worker', end - round((i.get('seconds') or 0) * 1000), end, False, i['line'] + '\n\nCause: ' + i['cause'], i)
    items.sort(key=lambda x: x['start'])
    add_acts(d, items)
    first = state['task'].split('\n')[0]
    # A person can put a line break in the middle of a sentence.
    whole = ' '.join(re.split(r'\n\s*\n|\n(?=[A-Z][\w ]*:)', state['task'].strip())[0].split())
    purpose = next((l[8:].strip() for l in state['task'].split('\n') if l.startswith('Purpose:')), '')
    total = state.get('total') or {}
    r = dict(id=key, project=project['name'], name='', why='', task=words.clean(whole)[:600], ended=reason(state.get('note') or '') if state['status'] == 'Stopped' else '', purpose=purpose, status=status_of(state, log, project['runs']), began=start_of(rid),
             next='', since=ms(state['since']) if state.get('since') else None, total=dict(dollars=total.get('dollars') or 0, workers=total.get('workers') or 0), items=items,
             local=local, parked=state['status'] == 'Stopped' and 'Parked:' in (state.get('note') or ''))
    of = goal_of(events)
    r['goal'] = f"{project['name']}/{of}" if of else key if goal_names(project, rid, state) else None
    if state['status'] == 'Running':
        r['quiet'] = dead_since(d, time.time()) is not None
    if project['hidden']:
        return hide(r)
    r['name'] = plain.get(first, 'name') or short(words.clean(first))
    r['purpose'] = plain.get(purpose, first=True) or words.clean(purpose)
    cause = next((i['cause'] for i in reversed(items) if i.get('cause')), '') if r['ended'] else ''
    r['why'] = plain.get(cause or r['ended'], 'stop', first=True) or ''
    # A stop or a kill that ended a wait left no record of the step that waited. The run goes on there.
    if state['status'] == 'Stopped' and state.get('at') and any(
            end.get('event') in ('stopped', 'repaired') and all(e['event'] != 'resumed' for e in events[n:]) for n, _, end in waits):
        r['next'] = words.step(state['at'])[1]
    last = r['next'] or next((i['name'] for i in reversed(items) if i['kind'] != 'wait'), None)
    during = f'during the step “{last}”' if last else 'before its first step'
    if not cause and 'command of the run ended' in r['ended']:
        r['why'] = f'Something from outside ended it {during}. It can be a chat, or a restart of the computer. The record does not tell more.'
    elif not cause and r['ended'].startswith('A person stopped the run'):
        r['why'] = f'You, or a chat for you, stopped it {during}.'
    if r['parked']:
        r['why'] = ('The same fault came back after all its tries, so the' if 'the same fault came back' in state['note'] else 'The') + ' factory put this task to the side. ' + r['why']
    r['ended'] = words.clean(r['ended'])
    live = state['status'] in ('Running', 'Waiting')
    for k, i in enumerate(items):
        checks, link = re.search(r'(\d+) good, (\d+) bad(?:, (\d+) skipped)?', i['own']), re.search(r'https://github\.com/[\w.-]+/[\w.-]+/pull/\d+', i['own'])
        i['checks'], i['link'] = checks and [int(n or 0) for n in checks.groups()], link and link[0]
        if i['kind'] in ('gate', 'chat') and not i['end']:
            i['text'], i['own'] = r['purpose'], purpose
            if i['step'] == 'look_at_tasks':
                i['judge'] = 'This question is about a list of tasks. Read the list and answer in a chat.'
                continue
            # What the person must judge, in plain words: the tests, or the change.
            # The tests come first: a plan can be very long, and the AI gets only the first part of a long text.
            paper = papers(d) or {}
            names = ['pr/body.md'] if i['step'] == 'approval' else [x for x in sorted(paper) if x.startswith('tests/')] + ['spec/spec.md']
            text = '\n\n'.join(f'{os.path.basename(x)}:\n{paper[x]}' for x in names if x in paper)
            i['judge'] = plain.get(text, 'change' if i['step'] == 'approval' else 'tests', first=True) or ''
            if i['judge'] and len(text) > words.LONG:
                i['judge'] += ' The text is very long, so I read only its first part.'
            continue
        if i['kind'] == 'wait':
            continue  # no AI writes the numbers of a wait again
        for a, b in (('text', 'own'), ('cause', 'cause')):
            if i.get(b):
                new = plain.get(i[b], first=live and k > len(items) - 12)
                i['plain_' + a], i[a] = bool(new), new or words.clean(i[b])
        for a in i.get('acts', []):
            if a[2] == 'say' and a[4]:
                a[3] = plain.get(a[4], first=live and not i['end']) or a[3]
    return r


def reason(note):
    """Why a run stopped, as the supervisor wrote it, with the names of the steps for a person."""
    note = re.sub(r'^Step approval gave a bad result: ', '', re.sub(r'^Step look_at_tests gave a bad result: ', '', note))
    note = re.sub(r'\b[Ss]tep ([a-z]\w*)(?= gave | reached |: )', lambda m: f'“{words.step(m[1])[1]}”', note)
    note = re.sub(r'\bat the (step|question) ([a-z]\w*)', lambda m: f'at “{words.step(m[2])[1]}”', note)
    return note.replace('The command of the run ended', 'The factory command itself ended')


def short(task):
    """The start of the task, until the AI gives a short name."""
    task = re.split(r'[:.] ', task + ' ')[0].strip()
    return task if 0 < len(task) <= 40 else task[:40].rsplit(' ', 1)[0].rstrip(',') + ' …' if task else 'A task with no name'


def hide(r):
    """A project with hidden task text: only times, costs and results stay."""
    r.update(name='Hidden task', task='', purpose='', ended='', why='', hidden=True)
    for i in r['items']:
        i.update(own='', text='The text of this project is hidden.', cause='')
        for a in i.get('acts', []):
            a[3:] = [ACTIONS.get(a[2], 'Runs a command'), '', '']
    return r


def start_of(rid):
    return int(rid.split('-')[1]) * 1000


def every_run(places):
    """Each run of each project: (project, run id, state)."""
    for p in places:
        for path in glob.glob(p['runs'] + 'run-*/state.json'):
            state = cached(path, read_state)
            if isinstance(state, dict) and state.get('status') and isinstance(state.get('task'), str):
                yield p, path.split('/')[-2], state


# The fan of each attack with two attackers, and its steps.
ATTACKS = {'attack_plan' + t: ('attack_risks' + t, 'attack_tests' + t) for t in ('', '_2', '_3')}


def normal(places):
    """Each step in all runs: how many times, the middle time and cost, the bad results, and the middle time of the last 7 days."""
    seconds, dollars, bad, week = {}, {}, {}, {}
    for p, rid, _ in every_run(places):
        for x in lines(p['runs'] + rid + '/log.jsonl'):
            if x.get('worker_seconds') and isinstance(x.get('step'), str):
                seconds.setdefault(x['step'], []).append(x['worker_seconds'])
                dollars.setdefault(x['step'], []).append(x.get('dollars') or 0)
                bad[x['step']] = bad.get(x['step'], 0) + (not x.get('ok'))
                if start_of(rid) > (time.time() - 7 * 86400) * 1000:
                    week.setdefault(x['step'], []).append(x['worker_seconds'])
    out = {k: [len(v), statistics.median(v), statistics.median(dollars[k]), bad[k], statistics.median(week.get(k, v))] for k, v in seconds.items() if len(v) >= 10}
    # The readers work at the same time, so all of them usually end when the slowest one ends.
    fan = [out[k] for k in ('check_safety', 'check_review', 'check_security', 'check_use') if k in out]
    out |= {'check': max(fan, key=lambda x: x[1])} if fan else {}
    out |= {name: max((out[k] for k in parts), key=lambda x: x[1]) for name, parts in ATTACKS.items() if all(k in out for k in parts)}
    return out | ({'run_tests': out['check_tests']} if 'check_tests' in out else {})


def port(number):
    with socket.socket() as s:
        s.settimeout(.2)
        return s.connect_ex(('127.0.0.1', number)) == 0


def queue(place):
    """The files of the tasks that wait, in their sequence. `place` is the folder `.codeumbrella/` of the project."""
    return [f for f in sorted(glob.glob(glob.escape(place + 'queue') + '/*.txt')) if not os.path.islink(f)]


def goal_tasks(place):
    """Each queue file that a goal has in its notebook. `run --next` starts none of them."""
    states = [cached(f, read_state) for f in glob.glob(glob.escape(place + 'runs') + '/run-*/state.json')]
    return {name for s in states if isinstance(s, dict) for name in s.get('goal_tasks') or {}}


def auto_start(place):
    """If a sheet has the line `auto_start`. The factory then starts the tasks of the queue itself. A sheet that this code cannot read counts as one."""
    try:
        return any(re.search(r'^\s*["\']?auto_start\b', cached(f, plain_text) or '', re.M) for f in glob.glob(glob.escape(place) + 'graph*.yaml'))
    except OSError:
        return True


def held(place, wait=2):
    """Each queue file that waits for an earlier task, with the cause, as the factory tells it. None if it does not tell in `wait` seconds."""
    needs = []
    for f in sorted(os.listdir(place + 'queue')) if os.path.isdir(place + 'queue') else []:  # as the factory: also with no `.txt`, or with a dot first
        with contextlib.suppress(OSError):  # a link, a folder, or a file that started a moment ago
            needs += [f] if re.search(r'^Needs:', plain_text(f'{place}queue/{f}') or '', re.M) else []
    goals = dict.fromkeys(goal_tasks(place), 'a goal starts this task')
    names = [os.path.basename(f) for f in queue(place)]
    if not needs and not (names and auto_start(place)):
        HELD.pop(place, None)
        return goals
    was, key = HELD.get(place), (needs, names)
    if not was or was[0] != key or time.time() - was[1] > 15:
        try:
            p = subprocess.run(['codeumbrella', 'queue'], cwd=os.path.dirname(place.rstrip('/')), stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=wait)
            said = p.stdout.split('\n') if p.returncode == 0 else []
        except (OSError, subprocess.TimeoutExpired):
            said = []
        out, name, auto = {}, None, '' if auto_start(place) else None
        for l in said:
            if l.startswith('Automatic start: '):
                auto = l[17:]
            elif not l.startswith('  '):
                name = next((n for n in {*needs, *names} if l.startswith(n + '  ')), None)
                out.update({name: ''} if name else {})
            elif name and l.startswith('  Held: '):
                out[name] = l[8:]
        was = HELD[place] = (key, time.time(), {n: c for n, c in out.items() if c} if out.keys() >= set(needs) else None, auto)
    return None if was[2] is None else {**was[2], **goals}


def starts(place, tasks):
    """What the person reads of the automatic start, from the last answer of the factory to `held`. None if there is no such line."""
    auto = (HELD.get(place) or (None,) * 4)[3]
    if auto is None:
        return None
    if not auto:
        return 'The factory does not tell me if it starts the next task itself.'
    state, _, error = auto.partition('. Error: ')
    on, fault = re.match(r'on, (\d+) of (\d+) ', state), re.match(r'held, (\S+) has a fault, and (\d+)', state)
    if on:
        n, most = int(on[1]), int(on[2])
        text = 'The factory starts the next task itself' + (f', when one of the {most} tasks at work ends.' if n >= most else f'. {n} of {most} places are in use.')
    elif fault:
        more = f' and {fault[2]} more' if fault[2] != '0' else ''
        text = f'No task starts by itself now, because “{tasks.get(fault[1], "a task")}”{more} stopped with a problem. Start it again, or end it in a chat.'
    else:
        text = 'No task starts by itself now. The automatic start is off.' if state.startswith('off') else 'Automatic start: ' + words.clean(state)[:200]
    return text + (f' The last automatic start had an error: {words.clean(error)[:200]}' if error else '')


def why_held(cause, tasks, chats=()):
    """The cause for a person. `tasks` gives the name of a task from its queue file or from its run.
    `chats` has the runs with a question that a chat answers."""
    m = re.match(r'(?:the run (\S+) of .+ has the status (\w+)|(.+) is in the queue$)', cause)
    if m:
        there = dict(Running='is at work now', Waiting='waits for your answer', Stopped='stopped').get(m[2], f'is {m[2]}' if m[2] else 'is in the queue too')
        if m[1] in chats:
            there = 'has a question that a chat answers'
        return f'Waits for “{tasks.get(m[1] or m[3], "an earlier task")}”, which {there}'
    if 'does not have the merge commit' in cause:
        return 'Waits for “git pull”: this computer does not have the earlier change yet'
    if cause.startswith('no task has the name'):
        return 'Waits for a task that nobody knows. Its line “Needs:” is not correct'
    return 'Waits: ' + words.clean(cause)[:200]


def factory(places, runs, plain):
    """All projects: each run as [start, status, dollars, worker seconds, name, task, id, start of its last step], and the totals."""
    out = {p['name']: dict(name=p['name'], hidden=p['hidden'], runs=[]) for p in places}
    for p, rid, s in runs:
        t = s.get('total') or {}
        task = s['task'].split('\n')[0]
        name = 'Hidden task' if p['hidden'] else plain.get(task, 'name', last=True) or short(words.clean(task))
        status = status_of(s, lines(p['runs'] + rid + '/log.jsonl') if s['status'] == 'Done' else [], p['runs'])
        if by_chat(p, rid, s, lines(p['runs'] + rid + '/events.jsonl') if s['status'] == 'Waiting' else []):
            status = 'Chat'
        out[p['name']]['runs'].append([start_of(rid), status, round(t.get('dollars') or 0, 2), round(t.get('seconds') or 0), name,
                                      '' if p['hidden'] else words.clean(task)[:150], p['name'] + '/' + rid, ms(s['since']) if s.get('since') else start_of(rid)])
    waits = {n: (c, s) for n, c, s in query("select replace(project, rtrim(project, replace(project, '/', '')), ''), count(*), avg(seconds) from waits where answered is not null group by 1")}
    for p in out.values():
        p['runs'].sort()
        p['waits'], p['wait'] = waits.get(p['name'], (0, None))
        p['paused'] = 0
    for p, rid, s in runs:
        out[p['name']]['paused'] += paused(p['runs'] + rid + '/', s)
    for p in places:
        first = {} if p['hidden'] else {os.path.basename(f): (plain_text(f) or '').split('\n')[0] for f in queue(p['runs'][:-5])}
        first = {f: plain.get(x, 'name') or short(words.clean(x)) for f, x in first.items() if x}
        stay, tasks = held(p['runs'][:-5]) if first else {}, {**first, **{r[6].split('/')[1]: r[4] for r in out[p['name']]['runs']}}
        chats = {r[6].split('/')[1] for r in out[p['name']]['runs'] if r[1] == 'Chat'}
        out[p['name']].update(queue=list(first.values()), queued=list(first), starts=starts(p['runs'][:-5], tasks) if first else None,
                              held=['It can wait for an earlier task' if stay is None else (c := stay.get(f)) and why_held(c, tasks, chats) for f in first])
    age = round(time.time() - os.path.getmtime(DATABASE)) if os.path.exists(DATABASE) else None
    return dict(projects=[p for p in out.values() if p['runs']], monitoring=port(3000), database=age, week=week())


def stop_time(d, rid, state):
    """The time of the stop of a task, in milliseconds: the newest of its events `stopped`, `since` and its start.
    A time that does not read does not count."""
    found = [start_of(rid)]

    def add(text):
        with contextlib.suppress(AttributeError, ValueError):  # no text, or no time in it
            found.append(ms(text))
    add(state.get('since'))  # the start of the last step, which can be long before the stop
    with contextlib.suppress(OSError):
        for e in lines(d + 'events.jsonl'):
            if e.get('event') == 'stopped':
                add(e.get('time'))
    return max(found)


def data(plain, hidden=()):
    places = projects(hidden)
    runs = sorted(every_run(places), key=lambda x: start_of(x[1]), reverse=True)
    active = sorted((r for r in runs if r[2]['status'] not in ('Done', 'Stopped')), key=lambda r: r[2]['status'] != 'Waiting')
    stops = {p['runs'] + rid: stop_time(p['runs'] + rid + '/', rid, s) for p, rid, s in runs if s['status'] == 'Stopped'}
    edge = (time.time() - HOURS * 3600) * 1000
    fresh = [r for r in runs if r not in active and stops.get(r[0]['runs'] + r[1], start_of(r[1])) > edge]
    older = not active and not fresh
    if older:
        fresh = runs[:3]
    shown, unread, most = [], [], max(RINGS, min(len(active), 8))
    stopped = [r for r in (active + fresh)[most:] if r[2]['status'] == 'Stopped']  # newer and active tasks must not hide a problem
    for p, rid, s in (active + fresh)[:most] + stopped:
        try:
            run = read_run(p, rid, s, plain)
            if s['status'] == 'Stopped':
                run['stopped'] = stops[p['runs'] + rid]
            shown.append(run)
        except Exception as e:  # a new factory can write a record that this code does not know. The other tasks still show.
            print('cannot read', rid, repr(e)[:200], file=sys.stderr, flush=True)
            unread.append(p['name'])
    unique(shown)
    return dict(limit=LIMIT, normal=normal(places), read=round(time.time() * 1000), runs=[r for r in shown if r['items']] , factory=factory(places, runs, plain),
                more=max(0, len(active) - 8), unread=unread, hours=HOURS, older=older)


def unique(runs):
    seen = {}
    for r in runs:
        n = seen[r['name']] = seen.get(r['name'], 0) + 1
        if n > 1:
            r['name'] += f' {n}'


class Known:
    """Plain words without the AI, for a record that Hollis looks up one time."""
    get = staticmethod(lambda *a, **k: None)


def record(key, hidden=(), plain=Known):
    """One task of the past, with all its steps."""
    for p, rid, state in every_run(projects(hidden)):
        if p['name'] + '/' + rid == key and not p['hidden']:
            return read_run(p, rid, state, plain)


def raw(key, hidden=()):
    """The files of the factory as they are: of one task (`project/run`), or of one step of it (`project/run/step/number`)."""
    name, rid, step, number = (key.split('/') + ['', ''])[:4]
    for p, r, state in every_run(projects(hidden)):
        if p['name'] == name and r == rid and not p['hidden']:
            d = p['runs'] + r + '/'
            files = {f: lines(d + f + '.jsonl') for f in ('log', 'events', 'inspector')}
            if not step:
                return dict(state=state, **files)
            if not re.fullmatch(r'\w+', step) or not number.isdigit():
                return None
            of = 'inspect' if step == 'inspector' else step
            trace = list(read_lines(f'{d}{of}.{number}.trace.jsonl')) if os.path.exists(f'{d}{of}.{number}.trace.jsonl') else []
            return dict(**{f: [x for x in l if x.get('step') == step] for f, l in files.items()}, trace=trace)


def past(d):
    """The whole history: the totals of each day, and one line for each older task. `number` gives a task its number."""
    out, days, shown = [], {}, {r['id'] for r in d['runs']}
    for p in d['factory']['projects']:
        for r in p['runs'] if not p['hidden'] else []:
            when = datetime.fromtimestamp(r[0] / 1000)
            day = days.setdefault((when.date(), p['name']), [0, {}, 0])
            day[0], day[2] = day[0] + 1, day[2] + r[2]
            day[1][r[1]] = day[1].get(r[1], 0) + 1
            if r[6] not in shown:
                out.append((r[0], f"T{d['number'](r[6])} OLDER TASK in {p['name']}, started {when:%A %d %B %H:%M}, {RESULT.get(r[1], r[1])}, {f'{r[2]:.2f} dollars, {r[3] / 60:.0f} worker minutes' if r[3] else 'cost not recorded'}: {r[5]}"))
    # ponytail: the newest 800 tasks. Older ones are only in the totals of each day.
    return [f"DAY {k[0]:%A %d %B %Y}, {k[1]}: {n} tasks started, " + ', '.join(f'{c} {RESULT.get(s, s)}' for s, c in by.items()) + f', {cost:.2f} dollars.' for k, (n, by, cost) in sorted(days.items())] + [l for _, l in sorted(out)[-800:]]


RESULT = dict(Done='merged', Trial='complete, and it merges with its goal', Listed='complete, with its tasks in the queue', Stopped='stopped', Running='at work', Waiting='waits for an answer', Chat='waits for a chat, which answers it')


def brief(d):
    """The facts for the AI: one line for each fact."""
    out = past(d) + [f"KIND OF STEP {words.step(k)[1]}: {n} times, usually {s / 60:.0f} minutes and {c:.2f} dollars, a bad result {b} times. In the last 7 days usually {w / 60:.0f} minutes." for k, (n, s, c, b, w) in d['normal'].items() if k not in ('check', 'run_tests') and not (k in ATTACKS and all(p in d['normal'] for p in ATTACKS[k]))]
    for p in d['factory']['projects']:
        if p['hidden']:
            continue
        by = {}
        for r in p['runs']:
            by[r[1]] = by.get(r[1], 0) + 1
        top = max(p['runs'], key=lambda r: r[2])
        out.append(f"PROJECT {p['name']}: {len(p['runs'])} tasks in all, " + ', '.join(f'{n} {s}' for s, n in by.items()) + f", {sum(r[2] for r in p['runs']):.0f} dollars. Most expensive: {top[4]}, {top[2]:.0f} dollars. Newest task {datetime.fromtimestamp(p['runs'][-1][0] / 1000):%d %B %H:%M}."
                   + (f" A question waited {p['wait'] / 60:.0f} minutes on average ({p['waits']} questions)." if p['wait'] else ''))
        out += [f'QUEUE of {p["name"]}: {p["starts"]}'] if p.get('starts') else []
        stay = [f'QUEUE of {p["name"]}: "{n}" cannot start now. {h}.' for n, h in zip(p.get('queue', []), p.get('held', [])) if h]
        out += stay[:10] + ([f'QUEUE of {p["name"]}: {len(stay) - 10} more tasks wait too.'] if stay[10:] else [])
    out.append(f"The monitoring (Grafana) is {'on' if d['factory']['monitoring'] else 'off'}.")
    out += [f'I cannot read the records of one task in {n} now. It can have a new format.' for n in d.get('unread', [])]
    for r in d['runs']:
        if not r.get('hidden'):
            out += steps(r, d['number'](r['id']), d)
            g = goal(r['id']) if r.get('goal') == r['id'] else None
            if g:
                out.append(' '.join((f"GOAL {d['number'](r['id'])}: {g['done']} of {len(g['tasks'])} tasks complete. " + ' '.join(f"Task {t['n']}, {json.dumps(t['title'], ensure_ascii=False)}: {t['word']}. {json.dumps(t['why'], ensure_ascii=False) if t['why'] else ''}".strip() for t in g['tasks']) + ''.join(f" The person must: {y['text']}" for y in g['you'])).split()))
    return out


def steps(r, t, d):
    """One task with all its steps."""
    out, clock = [], lambda t: datetime.fromtimestamp(t / 1000).strftime('%H:%M') if t else 'now'
    out.append(f"T{t} TASK \"{r['name']}\" in project {r['project']}. Status {r['status']}{', but it gives no sign of life' if r.get('quiet') else ''}. {r['total']['dollars']:.2f} dollars, {r['total']['workers']} workers. Task: {r['task']} Purpose: {r['purpose']}" + (f" REASON OF THE STOP: {r['ended'][:900]}" if r.get('ended') else ''))
    for n, i in enumerate(r['items'], 1):
        took, usual = ((i['end'] or d['read']) - i['start']) / 6e4, None if i['kind'] == 'wait' else d['normal'].get(i['step'])
        out.append(f"T{t}.{n} {clock(i['start'])}-{clock(i['end'])} {i['name']}, {took:.0f} min" + (f", usually {usual[1] / 60:.0f}" if usual else '') + (f", ${i['dollars']:.2f}" if i['dollars'] else '') + (f", by {i['model']}" if i.get('model') else '')
                   + (', PROBLEM' if i['bad'] else '') + (', STILL OPEN' if not i['end'] else '') + (', A CHAT ANSWERS THIS and the person has nothing to do' if i['kind'] == 'chat' else '') + '. ' + ' '.join(i.get('text', '').split())[:700] + (' CAUSE: ' + i['cause'][:300] if i.get('cause') else ''))
        if i['kind'] in ('gate', 'chat') and i.get('checks'):
            out.append(f"T{t}.{n} Checks {'on this computer' if r.get('local') else 'on GitHub'}: {i['checks'][0]} good, {i['checks'][1]} bad, {i['checks'][2]} skipped.")
        if not i['end']:
            out += [f"T{t}.{n} {clock(a[0])} {a[3][:240]}{' ' + a[5] if a[5] else ''}{'' if a[1] else ' (still runs)'}" for a in i.get('acts', [])[-6:]]
    return [' '.join(l.split()) for l in out]  # a line of a worker cannot look like a line of the person


# ---------- for the AI: each record of the factory, on its request. Text goes to Claude, so keys and passwords go out first.
# No part reads the same characters again and again, so a hostile text cannot keep this search busy for minutes.
SECRET = re.compile(r"""gh[pousr]_\w{20,}|github_pat_\w+|sk-[\w-]{20,}|xox\w-[\w-]+|AKIA\w{16}|eyJ[\w-]{10,2000}\.[\w.-]+|-----BEGIN[^-]{0,80}PRIVATE KEY.*?(-----END[^-]*-----|$)|(?P<word>(?i:(password|passwd|secret|token|api_?key|bearer)(?:_[a-z_]{1,20})?["'\\]*(?:\s*[:=]\s*|\s+)["'\\]*))(?=\S{0,200}\d)[\w+/.=-]{12,}|(?<![\w+/])[\w+/]{64,}={0,2}""", re.S)


def safe(text, most):
    text = SECRET.sub('(a secret)', ' '.join(str(text).split()))
    return text if len(text) <= most else text[:most * 2 // 3] + ' (…) ' + text[-most // 3:]


def near(text, at):
    """The text at one place. The secrets go out before the cut, because a half of a secret has no form that this code knows."""
    start = max(0, at - 20_000)
    hide = lambda s: SECRET.sub('(a secret)', s)
    first = max(0, len(hide(text[start:at])) - 50)
    return safe(hide(text[start:at + 25_000])[first:first + 600], 600)


def step_record(item, hidden=()):
    """All that one worker did, in its own words and with its exact actions."""
    files = raw(item, hidden)
    if not files:
        return ['No record of that step.']
    out = [f"{f.upper()}: {safe(json.dumps(x, ensure_ascii=False), 3000)}" for f in ('log', 'events', 'inspector') for x in files.get(f) or []]
    for x in files.get('trace') or []:
        content = (x.get('message') or {}).get('content') if x.get('type') in ('assistant', 'user') else None
        for b in content if isinstance(content, list) else []:
            text = b.get('text') or b.get('thinking') or b.get('input') and json.dumps(b['input'], ensure_ascii=False) or b.get('content')
            if text:
                kind = {'text': 'SAID', 'thinking': 'THOUGHT', 'tool_use': f"DID {b.get('name')}", 'tool_result': 'RESULT' + (' BAD' if b.get('is_error') else '')}.get(b['type'], b['type'])
                out.append(f"{(x.get('timestamp') or '')[11:16]} {kind}: {safe(text if isinstance(text, str) else json.dumps(text, ensure_ascii=False), 700)}")
    return out


def find(text, name, hidden=()):
    """Looks for words in the records of all runs, the papers, the sheets, the rules and the documents of the project."""
    parts = sorted(re.findall(r'[\w.-]{2,}', text.lower())[:6], key=len, reverse=True)
    if not parts:
        return ['Give me words to look for.']

    def grep(files, *more):
        try:  # LC_ALL=C makes it 20 times faster
            return subprocess.run(['grep', '-HIiF', '--null', *more, '-e', parts[0], *files], capture_output=True, text=True, errors='replace', timeout=20, env=dict(os.environ, LC_ALL='C')).stdout
        except (OSError, subprocess.TimeoutExpired):
            return ''
    records, texts = [], []
    for p in projects(hidden):
        if p['hidden']:
            continue
        # Only the project folder can be behind a link. A link in the project gives no text.
        root = os.path.realpath(p['runs'][:-len('.codeumbrella/runs/')]) + '/'
        base = root + '.codeumbrella/'
        # `recall.txt` can hold text of a different project, so it stays out.
        where = [x for x in [base + 'runs', *glob.glob(base + '*.yaml'), base + 'lessons.md', base + 'roles', base + 'queue', root + 'docs', *glob.glob(root + '*.md')] if os.path.exists(x) and not os.path.islink(x)]
        # A worker can write some of these files. So grep gives only their names, and the safe read gives the text.
        for path in filter(None, grep(where, '-rl', '--exclude-dir=work', '--exclude-dir=clean', '--exclude=recall.txt', '--exclude=lock', '--exclude=*.trace.jsonl').split('\0')):
            try:
                texts += [(p, path, l) for l in (plain_text(path) or '').split('\n')]
            except OSError:
                pass
        # ponytail: the newest 500 traces, about 4 seconds. Older ones need an index.
        traces = sorted(glob.glob(p['runs'] + '*/*.trace.jsonl'), key=os.path.getmtime)[-500:]
        records += [(p, *l.split('\0', 1)) for l in (grep(traces) if traces else '').split('\n') if '\0' in l and '"type":"system"' not in l[:400]]
    out, total = [], 0
    for found in texts, records:
        hits = []
        for p, path, said in found:
            low = said.lower()
            if all(w in low for w in parts):
                run, at = re.search(r'/runs/(run-[\w-]+)/', path), max(0, low.find(parts[0]) - 200)
                hits.append((start_of(run[1]) if run else 0, p['name'], run and run[1], os.path.basename(path), at, said))
        total += len(hits)
        hits = sorted(hits, key=lambda x: -x[0])[:60]
        out += list(dict.fromkeys(f"{name(p + '/' + run) if run else p}, {file}: {near(said, at)}" for _, p, run, file, at, said in hits))[:20]
    return [f'{total} lines have these words. The newest:'] + out


def git(place, *command):
    """Reads the last commit, and not the disk. So no link, no private file and no work that is not complete gets out."""
    try:
        p = subprocess.run(['git', '-C', place['runs'].split('/.codeumbrella/')[0], '-c', 'core.fsmonitor=false', *command], capture_output=True, text=True, errors='replace', timeout=20)
        return p.stdout if p.returncode == 0 else ''
    except (OSError, subprocess.TimeoutExpired):
        return ''


def code(text, hidden=()):
    """The lines of the code of all projects that have these words."""
    words_, out = re.findall(r'[\w.-]{2,}', text)[:4], []
    if not words_:
        return ['Give me words to look for.']
    both = [x for w in words_ for x in ('--and', '-e', w)][1:]
    for p in projects(hidden):
        if not p['hidden']:
            found = git(p, 'grep', '-nIiF', '--no-color', '--no-textconv', *both, 'HEAD').split('\n')
            hits = [l[5:].split(':', 1) for l in found[:40] if l.startswith('HEAD:')]
            out += [f"{p['name']}/{path}:{near(line, 0)}" for path, line in hits if not private(p['runs'].split('/.codeumbrella/')[0] + '/' + path, hidden)]
    return [f'{len(out)} lines of code have these words:'] + out


def queue_texts(project, name, hidden=()):
    """The exact text of one task that waits. With no name: the file and the first line of each one."""
    p = next((p for p in projects(hidden) if p['name'] == project and not p['hidden']), None)
    files = {os.path.basename(f): f for f in queue(p['runs'][:-5])} if p else {}
    out = []
    for n, f in files.items() if not name else [(name, files[name])] if name in files else []:
        with contextlib.suppress(OSError):  # it started a moment ago
            text = SECRET.sub('(a secret)', plain_text(f) or '')
            out += [f'{n} has this text:', *text[:20000].split('\n')] if name else [f'{n}: ' + text.split('\n')[0][:200]]
    return out or ['No such task waits in the queue.']


def code_file(text, hidden=()):
    """One file of a project, from 200 lines before the line that the AI names."""
    m = re.fullmatch(r'([^/\s]+)/([^:\n]+?)(?::(\d+))?', text.strip())
    good = m and '..' not in m[2].split('/') and m[2][0] != '/'
    if good and m[2].startswith('.codeumbrella/queue'):
        return queue_texts(m[1], m[2][20:].strip('/'), hidden)
    for p in projects(hidden) if good else []:
        if p['name'] == m[1] and not p['hidden'] and not private(p['runs'].split('/.codeumbrella/')[0] + '/' + m[2], hidden):
            found = SECRET.sub('(a secret)', git(p, 'cat-file', 'blob', f'HEAD:./{m[2]}')).split('\n')
            first = max(0, int(m[3] or 0) - 200)
            if any(found):
                return [f'{text.strip()} has {len(found)} lines. From line {first + 1}:'] + [l[:300] for l in found[first:first + 600]]
    return ['There is no such file in the last commit.']


def chats(text, hidden=()):
    """What the person and the AI chats said before, from the store `muninn` on this computer."""
    mine = lambda path: not private(path, hidden)

    def ask(*command):
        try:
            return json.loads(subprocess.run(['muninn', *command], capture_output=True, text=True, timeout=20).stdout)
        except (OSError, ValueError, subprocess.TimeoutExpired):
            return {}
    asked = ' '.join(re.findall(r"[\w'][\w'.-]*", text)[:8])
    if not asked:
        return ['Give me words to look for.']
    found = ask('search', '--all-projects', '--kind', 'prompt,reply', '--limit', '12', asked)
    if not found:
        return ['I cannot read the earlier chats: the command muninn gives no answer on this computer.']
    out = [f"NOTE of an earlier chat: {safe(k.get('text'), 600)}" for k in found.get('knowledge') or [] if mine((k.get('scope') or {}).get('project_id'))]
    for h in [h for h in found.get('hits') or [] if mine(h.get('cwd'))][:8]:
        full = ask('open', h['ref']).get('text') or h.get('snippet')
        out.append(f"{h['ts'][:16]} {'the person' if h['kind'] == 'prompt' else 'an AI chat'} said in {os.path.basename(h.get('cwd') or '')}: {safe(full, 1500)}")
    return out or ['No earlier chat has these words.']


TEXTS = {'title', 'task', 'summary', 'cause', 'proof', 'line', 'queue_file', 'task_sha256'}


def count(sql):
    """One question to the monitoring database. It gives numbers, times and results, and no text of a task."""
    steps = [0]

    def permit(action, a, b, *_):
        if action == sqlite3.SQLITE_READ:
            return sqlite3.SQLITE_DENY if b in TEXTS or a and a.startswith('sqlite_') else sqlite3.SQLITE_OK
        return sqlite3.SQLITE_OK if action in (sqlite3.SQLITE_SELECT, 33) or action == sqlite3.SQLITE_FUNCTION and b != 'load_extension' else sqlite3.SQLITE_DENY  # 33: WITH RECURSIVE

    def tired():
        steps[0] += 1
        return steps[0] > 2000
    if not os.path.exists(DATABASE):
        return ['The monitoring database is not there.']
    c = sqlite3.connect(f'file:{DATABASE}?mode=ro', uri=True, timeout=1)
    try:
        c.set_authorizer(permit)
        c.set_progress_handler(tired, 10000)
        q = c.execute(sql)
        rows = q.fetchmany(80)
        return [' | '.join(x[0] for x in q.description or [])] + [' | '.join('' if v is None else str(v)[:120] for v in r) for r in rows] + ([] if rows else ['no rows'])
    except sqlite3.Error as e:
        return [f'The database refused it: {e}']
    finally:
        c.close()


def week():
    """The last 7 days from the monitoring: merged, their cost, stopped, and how long the questions waited for the person, in seconds."""
    since = "datetime('now', '-7 days')"
    a = query(f"select sum(status = 'Done'), sum(case when status = 'Done' then dollars end), sum(status = 'Stopped') from runs where started > {since}")
    b = query(f'select count(*), avg(seconds), max(seconds) from waits where answered is not null and asked > {since}')
    return dict(merged=a[0][0] or 0, dollars=a[0][1] or 0, stopped=a[0][2] or 0, questions=b[0][0], wait=b[0][1], longest=b[0][2]) if a and b else None


# ---------- the numbers of Grafana. Its own dashboard file has each question, so the page and the AI tell the same as Grafana.
# The one difference is the count of the questions that wait: here it has no question that a chat answers.
def numbers(hidden=()):
    """Each chart of the dashboard: its group, title, note, unit, columns and rows. The part for one run stays out, because the page shows each task.
    Unlike Grafana, the count of the questions that wait has no question that a chat answers."""
    here = os.path.dirname(os.path.abspath(__file__))
    path = next(p for p in (here + '/codeumbrella.json', here + '/../grafana/dashboards/codeumbrella.json') if os.path.exists(p))
    try:
        with urllib.request.urlopen(EXPORTER, timeout=2) as p:
            live = re.findall(r'^(\w+)(?:\{.*\})? (\S+)$', p.read().decode(), re.M)
    except OSError:
        live = []
    out, group, secret = [], '', {}
    for p in json.load(open(path))['panels']:
        if p['type'] == 'row':
            group = p['title']
        if p['type'] == 'row' or group == 'Run browser':
            continue
        t, columns, rows = p['targets'][0], [], []
        if t.get('expr'):
            found = [float(v) for n, v in live if n == re.search(r'codeumbrella_\w+', t['expr'])[0]]
            if found:
                columns, rows = ['value'], [[time.time() - max(found) if t['expr'].startswith('time()') else sum(found)]]
                if 'codeumbrella_questions_waiting' in t['expr']:  # only Hollis knows which questions a chat answers
                    chats = sum(by_chat(q, rid, s, lines(q['runs'] + rid + '/events.jsonl')) for q, rid, s in every_run(projects(hidden)) if s['status'] == 'Waiting')
                    rows = [[max(0, rows[0][0] - chats)]]
        elif os.path.exists(DATABASE):
            columns, rows = ask(t['queryText'])
        if 'project' in columns:
            at = columns.index('project')
            for r in rows:
                full, r[at] = r[at], os.path.basename(r[at] or '')
                if full not in secret:
                    secret[full] = private(full, hidden)
                if secret[full] and 'title' in columns:
                    r[columns.index('title')] = 'Hidden task'
        out.append(dict(group=group, title=p['title'], note=p.get('description', ''), unit=p['fieldConfig']['defaults'].get('unit', ''), columns=columns, rows=rows))
    return out


def ask(sql, again=True):
    """The column names and the rows. The exporter puts a new file there each 15 seconds, and that can break a reading, so it reads again one time."""
    try:
        with contextlib.closing(sqlite3.connect(f'file:{DATABASE}?mode=ro', uri=True, timeout=1)) as c:
            q = c.execute(sql)
            return [d[0] for d in q.description], [list(r) for r in q.fetchall()]
    except sqlite3.Error:
        if not again:
            raise
        return ask(sql, False)


def parts(charts):
    """The charts for the page. The page adds up the rows of a chart, so the row of the total goes out. The other rows give that total."""
    return [dict(x, rows=[r for r in x['rows'] if dict(zip(x['columns'], r)).get('task_run') != 'all of the computer']) for x in charts]


def told(charts):
    """The numbers as lines for the AI."""
    cell = lambda v: f'{v:.2f}'.rstrip('0').rstrip('.') if isinstance(v, float) else str(v)
    out = []
    for x in charts:
        unit = '' if x['unit'] in ('', 'none') else f" ({x['unit']})"
        out.append(f"{x['group'].upper()}: {x['title']}{unit}. {x['note']}".strip())
        out += ['  ' + ', '.join(f'{c} {safe(cell(v), 160)}' for c, v in zip(x['columns'], r) if v is not None) for r in x['rows'][:25]] or ['  no data']
        if len(x['rows']) > 25:
            out.append(f"  and {len(x['rows']) - 25} more rows. Use COUNT for them.")
    return out


# ---------- the files of the projects, only to look at. The person opens them on the page. The AI does not get them.
# `recall.txt` can hold text of a different project. The other names usually hold keys and passwords.
# A file of code can have such a name, so it opens.
CLOSED = re.compile(r'(?i)(?!.*\.(example|sample|template|rs|py|js|mjs|cjs|jsx|ts|tsx|go|rb|java|kt|swift|c|h|cpp|cs|php|sh|md|html|css)$)(\.env([^a-z].*)?|.*\.env|\.envrc|\.(ssh|aws|gnupg|netrc|npmrc|pypirc|pgpass|htpasswd|git-credentials)|.*\.(pem|key|p8|p12|pfx|jks|keystore|kdbx|ovpn|tfvars|tfstate)|.*id_(rsa|dsa|ecdsa|ed25519).*|.*(credential|secret|service.?account).*|recall\.txt)$')
MOST = 300_000  # characters of one file
SKIP = {'.git', 'target', 'node_modules', 'worktrees', 'work', 'clean'}  # the search does not look in these folders


def shown(text, end=None):
    """The text up to the character `end`, with no secret in it. A secret that goes past `end` goes out in full.
    A long name of a test is no secret."""
    out, at, end = [], 0, len(text) if end is None else end
    for m in SECRET.finditer(text):
        if m.start() >= end:
            break
        if not ('_' in m[0] and re.fullmatch(r'(?!gh)[a-z0-9_/]+', m[0])):
            out += [text[at:m.end('word') if m['word'] else m.start()], '(a secret)']  # the word before it stays, so JSON stays correct
            at = m.end()
    return ''.join(out) + text[at:end]


def files(key, hidden=(), times=1):
    """One folder or one text of a project (`project/folder/file`), or the list of the projects. None if it is not there.
    `times`: how many parts of the size MOST the person wants. It always starts at the first character, so that it finds each secret.
    It opens each part of the path from the open folder before it, and it follows no link. Thus nothing leads out of the project."""
    name, *parts = key.split('/')
    if not key:
        return dict(list=[[p['name'], 'folder', None, 0, ''] for p in projects(hidden) if not p['hidden']])
    place = next((p['runs'].split('/.codeumbrella/')[0] for p in projects(hidden) if p['name'] == name and not p['hidden']), None)
    if not place or any(x in ('', '.', '..') or x.casefold() == '.git' for x in parts) or '\0' in key or private('/'.join([place, *parts]), hidden):
        return None
    if any(CLOSED.match(x) for x in parts):
        return dict(note='This file stays closed, because it can hold a key, a password or text of a different project.')
    held = [os.open(place, os.O_RDONLY | os.O_DIRECTORY)]
    try:
        for k, x in enumerate(parts):
            held.append(os.open(x, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | (os.O_DIRECTORY if k < len(parts) - 1 else 0), dir_fd=held[-1]))
        found = os.fstat(held[-1])
        if stat.S_ISDIR(found.st_mode):
            return folder(held[-1], '/'.join([place, *parts]), hidden)
        if not stat.S_ISREG(found.st_mode) or found.st_nlink != 1:
            return dict(note='This is no usual file, so it stays closed.')
        data, most = b'', MOST * min(max(times, 1), 64) + 4096
        while len(data) < most and (more := os.read(held[-1], most - len(data))):
            data += more
        about = dict(size=found.st_size, time=round(found.st_mtime * 1000), label=label('/'.join(parts)))
        if b'\0' in data:
            return dict(about, note='This file is no text.')
        text, cut = data.decode(errors='replace'), len(data) == most
        # The last 4096 characters of a cut file do not show, because a key there can have its end in the next part.
        return dict(about, text=shown(text, len(text) - 4096 if cut else None), cut=cut)
    except OSError:
        return None
    finally:
        for x in held:
            os.close(x)


def folder(at, path, hidden):
    """The entries of an open folder: name, kind, size or count of entries, time, and the plain name of a known file."""
    out = []
    for x in os.listdir(at):
        try:
            s = os.stat(x, dir_fd=at, follow_symlinks=False)
            if x.casefold() == '.git' or x == '.DS_Store' or stat.S_ISDIR(s.st_mode) and private(f'{path}/{x}', hidden):
                continue
            kind, size = 'closed', None
            if stat.S_ISDIR(s.st_mode) and not CLOSED.match(x):
                kind, inner = 'folder', os.open(x, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=at)
                try:
                    size = len(os.listdir(inner))
                finally:
                    os.close(inner)
            elif stat.S_ISREG(s.st_mode) and not CLOSED.match(x):
                kind, size = 'file', s.st_size
            out.append([x, kind, size, round(s.st_mtime * 1000), label(f'{path}/{x}')])
        except OSError:
            pass  # it went away, or this user cannot read it
    out.sort(key=lambda x: (x[1] != 'folder', x[0].casefold()))
    return dict(list=out[:2000], more=max(0, len(out) - 2000))


def label(path):
    """The plain name of a paper or a record of a run. Other files keep their name."""
    m = re.search(r'\.codeumbrella/runs/run-[\w-]+/(.+)$', path)
    return next((said for x, said in PAPERS if m and re.fullmatch(x, m[1])), '')


PAPERS = [(r'task\.txt', 'The task'), (r'plan\.md', 'The plan page of the goal'), (r'papers/spec/spec\.md', 'The plan'), (r'papers/spec', 'The plan and its files'), (r'papers/tests', 'The planned tests'), (r'papers/pr', 'The PR text'),
          (r'papers/pr/title\.txt', 'The title of the PR'), (r'papers/pr/body\.md', 'The text of the PR'), (r'papers/pr/checklist\.md', 'The checklist'), (r'papers/lessons(/lessons\.md)?', 'The lessons'),
          (r'papers/follow_ups', 'The next tasks'), (r'papers/tasks', 'The tasks of the goal'), (r'papers', 'The papers'), (r'state\.json', 'The notebook'), (r'log\.jsonl', 'The log'), (r'events\.jsonl', 'The events'), (r'inspector\.jsonl', 'The record of the inspector')]


def goal_names(project, rid, state):
    """The files of the tasks of a goal, in their sequence: those of the folder, and those of the yes of the person. No name stays out, because then a goal could look complete."""
    place = os.path.realpath(project['runs']) + f'/{rid}/papers/tasks'
    try:
        found = os.listdir(place) if os.path.realpath(place) == place else []
    except OSError:
        found = []
    return sorted(x for x in {*found, *(state.get('goal_tasks') or {})} if re.fullmatch(re.escape(rid) + r'-\d\d-[a-z0-9-]+\.txt', x))


def goal(key, hidden=()):
    """A goal (`project/run`) with all its tasks, its tests and what the person must do. None if it is no goal.
    The rules are those of `goal_lines` and `show_goal`: a task is complete only with `Done` and the record of its merge."""
    name, _, rid = key.partition('/')
    p = next((p for p in projects(hidden) if p['name'] == name and not p['hidden']), None)
    d = p and re.fullmatch(r'run-[\w-]+', rid) and p['runs'] + rid + '/'
    state = d and cached(d + 'state.json', read_state)
    names = goal_names(p, rid, state) if isinstance(state, dict) and state.get('status') and isinstance(state.get('task'), str) else []
    if not names:
        return None
    log, cut = lines(d + 'log.jsonl'), lambda t, n=300: words.clean(shown(str(t or '')))[:n]
    did, at_work = any(x.get('step') == 'queue_tasks' and x.get('ok') for x in log), state['status'] == 'Running'

    def own(path):
        """The text of a file with no secret, or None. It follows no link, and a very large file is no task."""
        try:
            text = plain_text(path) if os.path.getsize(path) < 4 * MOST else None
            return text and shown(text.replace('\r\n', '\n'))[:MOST]
        except OSError:
            return None

    runs = {}  # the newest run comes first
    for path in sorted(glob.glob(glob.escape(p['runs']) + 'run-*/events.jsonl'), reverse=True):
        events = lines(path)
        of = next((e.get('queue_file') for e in events if e.get('event') == 'started'), None)
        if of in names and os.path.exists(os.path.dirname(path) + '/task.txt'):
            runs.setdefault(of, []).append((any(e.get('event') == 'requeued' for e in events), os.path.dirname(path) + '/'))
    out = []
    for n, f in enumerate(names, 1):
        text = own(d + 'papers/tasks/' + f) or ''
        line = lambda k: [l[len(k):].strip() for l in text.split('\n') if l.startswith(k)]
        t = dict(n=n, title=cut(text.strip().split('\n')[0], 160) or f[len(rid) + 4:-4], purpose=cut(' '.join(line('Purpose:'))), text=text[:6000],
                 needs=[names.index(x) + 1 for x in line('Needs:') if x in names and x != f], state='later', word='Not started', why='', run=None, step='', since=None, result='', dollars=0, seconds=0, workers=0)
        mine = runs.get(f, [])
        for _, place in mine:  # a task can have two or more runs, and each one has a cost
            total = (cached(place + 'state.json', read_state) or {}).get('total') or {}
            for k in ('dollars', 'seconds', 'workers'):
                t[k] += total.get(k) or 0
        place = next((x for back, x in mine if not back), mine[0][1] if mine else None)
        s = place and cached(place + 'state.json', read_state)
        waiting = own(p['runs'][:-5] + 'queue/' + f)
        if waiting is not None:
            failed = (state.get('goal_failed') or {}).get(f)
            if text and waiting != text:
                t.update(state='bad', word='Changed', why='Its text changed after your yes, so it cannot start.')
            elif failed:
                t.update(state='bad', word='Did not start', why=cut(failed))
        elif s:
            t['run'], step, status = f"{name}/{place.split('/')[-2]}", s.get('at') or '', s['status']
            t.update(step=words.step(step)[1] if step else '', since=ms(s['since']) if s.get('since') else None)
            if status == 'Done':
                merged = re.search(r'^Merge commit:', own(place + 'merged') or '', re.M)
                t.update(dict(state='ok', word='Complete') if merged else dict(state='bad', word='Not merged', why='Its run has no record of a merge.'))
                t['result'] = cut((files(f"{name}/.codeumbrella/runs/{place.split('/')[-2]}/papers/pr/title.txt", hidden) or {}).get('text'), 200) if merged else ''
            elif status == 'Stopped':
                t.update(state='bad', word='Stopped', why=cut(s.get('inspector') or reason(s.get('note') or '')))
            elif status == 'Waiting' and (s.get('goal_cause') or not (at_work and state.get('conducting'))):
                t.update(state='ask', word='Waits for you', why=cut(re.sub(r'^\w+: ', '', s.get('goal_cause') or '')))
            else:
                dead = status == 'Running' and dead_since(place, time.time())
                hold = not dead and paused(place, s)
                t.update(state='dead' if dead or hold else 'work', word='Gives no sign of life' if dead else 'Waits for the computer' if hold else 'At work', why='Its command writes nothing.' if dead else '')
        elif did:
            t.update(state='bad', word='Not found', why='The queue and the runs do not have it.')
        out.append(t)
    for t in out:
        first = [n for n in t['needs'] if out[n - 1]['state'] != 'ok']
        if t['state'] == 'later' and first:
            t['word'] = 'Waits for task ' + ' and '.join(map(str, first))
    # Only the results after the newest copy of the main branch count.
    start = max((k for k, x in enumerate(log) if x.get('step') == 'copy_trial'), default=-1)
    last = {x.get('step'): x for x in log[start + 1:]} if start >= 0 else {}
    said, examples = [l.rstrip('\r') for l in str(last.get('try_goal', {}).get('summary') or '').split('\n')], []
    for m in re.finditer(r'^(E\d+)[.:]\s*(.*)$', state['task'], re.M):
        mine = [l for l in said if re.match(rf'(Not run: )?{m[1]}:', l)]
        good = any(l.startswith(m[1] + ': agrees') for l in mine) and not any(l.startswith(m[1] + ': differs') for l in mine)
        examples.append(dict(text=cut(m[2]), state='ok' if good else 'later' if not mine else 'not' if all(l.startswith('Not run') for l in mine) else 'bad', said=cut(' '.join(re.sub(rf'^(Not run: )?{m[1]}:\s*', '', l) for l in mine))))
    link = next((m[0] for k in ('check_goal_pr', 'open_goal_pr') if (m := re.search(r'https://github\.com/[\w.-]+/[\w.-]+/pull/\d+', str(last.get(k, {}).get('summary') or '')))), None)
    test = last.get('test_goal')
    # What the person must do. Each task that stopped comes first, because the goal cannot merge without it.
    you = [dict(do='resume' if t['word'] == 'Stopped' else 'look', task=t['run'], n=t['n'], text=f"task {t['n']} stopped. The goal cannot merge without it." if t['word'] == 'Stopped' else f"task {t['n']} has a question for you.") for t in out if t['word'] in ('Stopped', 'Waits for you')]
    chat = by_chat(p, rid, state, lines(d + 'events.jsonl'))
    if state['status'] == 'Waiting' and not chat:
        you.insert(0, dict(do='chat', task=key, n=0, text='look at the list of the tasks, and answer in a chat.' if state.get('at') == 'look_at_tasks' else 'the goal is complete. Answer in a chat if it can merge.' if state.get('at') == 'approve_goal' else 'the goal has a question. Answer it in a chat.'))
    elif state['status'] == 'Stopped':
        you.append(dict(do='resume', task=key, n=0, text='then start the goal again.' if you else 'the goal stopped. Look at the cause, and start it again.'))
    full = status_of(state, log, p['runs'])
    return dict(id=key, page=own(d + 'plan.md') is not None, title=cut(state['task'].strip().split('\n')[0], 160), text=shown(state['task'])[:6000], status=full, why=cut(reason(state.get('note') or ''), 600) if state['status'] == 'Stopped' else '', conductor=bool(state.get('conducting')) or not did,
                merged=full == 'Done', step='A chat answers this' if chat else words.step(state['at'])[1] if state.get('at') else '', tasks=out, done=sum(t['state'] == 'ok' for t in out), test=None if not test else bool(test.get('ok')), examples=examples, link=link, you=you, asks=state['status'] == 'Waiting' and state.get('at') == 'approve_goal' and not chat, question=shown(state.get('note') or '').strip()[:9000] if state['status'] == 'Waiting' else '',
                dollars=((state.get('total') or {}).get('dollars') or 0) + sum(t['dollars'] for t in out))


def find_file(key, hidden=()):
    """The files of one project that have all the words in their path or plain name: `project/words`. The best names come first, and then the newest."""
    name, _, said = key.partition('/')
    parts, place = said.casefold().split(), next((p['runs'].split('/.codeumbrella/')[0] for p in projects(hidden) if p['name'] == name and not p['hidden']), None)
    if not parts or not place:
        return dict(list=[])
    out, end = [], time.time() + 4
    for root, dirs, names, at in os.fwalk(place):
        dirs[:] = [x for x in dirs if x not in SKIP and not CLOSED.match(x) and not private(f'{root}/{x}', hidden)] if time.time() < end else []
        for x in names:
            path = f'{root}/{x}'[len(place) + 1:]
            plain = label(path)
            if not CLOSED.match(x) and all(w in f'{path} {plain}'.casefold() for w in parts):
                try:
                    s = os.stat(x, dir_fd=at, follow_symlinks=False)
                except OSError:
                    continue
                if stat.S_ISREG(s.st_mode):
                    out.append([path, 'file', s.st_size, round(s.st_mtime * 1000), plain])
    # ponytail: it reads all the folders for each search, at most 4 seconds. An index is for larger projects.
    best = lambda x: 0 if all(w in x[4].casefold() for w in parts) else 1 if all(w in os.path.basename(x[0]).casefold() for w in parts) else 2
    return dict(list=sorted(out, key=lambda x: (best(x), -x[3]))[:60], more=max(0, len(out) - 60))
