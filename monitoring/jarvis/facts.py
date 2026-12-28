"""Reads the run folders of all projects, and the monitoring database if it is there. It writes nothing."""
import glob, json, os, re, socket, sqlite3, statistics, time
from datetime import datetime

import words

CONFIG = os.environ.get('XDG_CONFIG_HOME') or os.path.expanduser('~/.config')
SHARE = os.environ.get('XDG_DATA_HOME') or os.path.expanduser('~/.local/share')
DATABASE = SHARE + '/codeumbrella/metrics.db'
LIMIT = 30  # minutes: the time limit of one worker
RINGS = 6   # active runs come first, and then the newest ones
# Commands whose bad exit is a true problem. Other commands use a bad exit only to pick the next step.
TROUBLE = ('ste_check_plan', 'ste_check', 'take_master', 'size_check', 'test_before', 'required_checks')
CACHE = {}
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


def read_lines(path):
    out = []
    for line in open(path, errors='replace'):
        try:
            out.append(json.loads(line))
        except ValueError:
            pass  # a run can be in the middle of writing its last line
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
        if p and small(a) and small(p) and p[2] == a[2] and a[0] - p[1] < 60000:
            p[1], p[6] = max(p[1], a[1]), p[6] + [[a[3], a[4]]]
        else:
            out.append(a[:6] + [[[a[3], a[4]]]])
    for m in out:
        said = list(dict.fromkeys(s for s, _ in m[6]))
        if len(m[6]) > 1:
            read = [re.sub(r'^\w+ ', '', s) for s in said if re.match(r'(Reads|Changes) the ', s) and ', then' not in s]
            m[3] = (said[0].split()[0] + ' ' + words.listed(read)) if len(read) == len(said) and len({s.split()[0] for s in said}) == 1 else said[0] + (f', and {len(m[6]) - 1} more small actions' if len(said) > 1 else f', {len(m[6])} times')
        m[4] = '\n\n'.join(x for _, x in m[6] if x)[:4000]
        m[6] = len(m[6])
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


def read_run(project, rid, state, plain):
    d = project['runs'] + rid + '/'
    log, events, inspector = lines(d + 'log.jsonl'), lines(d + 'events.jsonl'), lines(d + 'inspector.jsonl')
    items, count, key = [], {}, project['name'] + '/' + rid

    def add(step, kind, start, end, bad, text, x=None):
        x = x or {}
        count[step] = count.get(step, 0) + 1
        job, name = words.step(step)
        if kind == 'gate' and not name.startswith('Question'):
            name = 'Question: ' + name[0].lower() + name[1:]
        items.append(dict(id=f'{key}/{step}/{count[step]}', step=step, kind=kind, job=job, name=name, start=start, end=end,
                          bad=bool(bad and job != 'attack'), own=text or '', dollars=x.get('dollars'), note=''))

    # Each step with a question. A new sheet can have questions that this code does not know.
    gates, questions = {}, {e['step'] for e in events if e['event'] == 'asked'}
    # The first logs do not mark a worker. But each worker has its own `trace` file.
    traces = {os.path.basename(p).split('.')[0] for p in glob.glob(d + '*.1.trace.jsonl')}
    for x in log:
        step, end = x['step'], ms(x['time'])
        if step in questions or words.step(step)[0] == 'gate':
            gates.setdefault(step, []).append(x)
        elif x.get('worker_seconds') is not None or step in traces or (step == 'build' and not x['ok']):
            start = end - round(x['seconds'] * 1000)
            add(step, 'worker', start, start + round(x.get('worker_seconds', x['seconds']) * 1000), not x['ok'], x.get('summary'), x)
            items[-1]['late'] = bool(re.search(r'did not end in \d+ minutes', x.get('summary') or ''))
        elif step in TROUBLE and not x['ok']:
            add(step, 'command', end - round(x['seconds'] * 1000), end, True, x.get('summary'))
    asked, seen = None, {}
    for e in events:
        if e['event'] == 'asked':
            asked = e
        elif e['event'] == 'answered' and asked:
            n = seen.get(e['step'], 0)
            seen[e['step']] = n + 1
            found = gates.get(e['step'], [])
            add(e['step'], 'gate', ms(asked['time']), ms(e['time']), not e['ok'], found[n].get('summary') if n < len(found) else '')
            asked = None
    for step, found in gates.items():  # an answer from before the event file
        for x in found[seen.get(step, 0):]:
            add(step, 'gate', ms(x['time']) - round(x['seconds'] * 1000), ms(x['time']), not x['ok'], x.get('summary'))
            items[-1]['late_start'] = True
    if asked and state['status'] == 'Waiting':
        add(asked['step'], 'gate', ms(asked['time']), None, False, state.get('note'))
    if state['status'] == 'Running' and state.get('at'):
        add(state['at'], 'worker', ms(state['since']), None, False, '')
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
        if hit:
            hit[-1]['cause'] = i['line']
        end = ms(i['time'])
        add('inspector', 'worker', end - round((i.get('seconds') or 0) * 1000), end, False, i['line'] + '\n\nCause: ' + i['cause'], i)
    items.sort(key=lambda x: x['start'])
    add_acts(d, items)
    first = state['task'].split('\n')[0]
    # A person can put a line break in the middle of a sentence.
    whole = ' '.join(re.split(r'\n\s*\n|\n(?=[A-Z][\w ]*:)', state['task'].strip())[0].split())
    purpose = next((l[8:].strip() for l in state['task'].split('\n') if l.startswith('Purpose:')), '')
    total = state.get('total') or {}
    r = dict(id=key, project=project['name'], name='', why='', task=words.clean(whole)[:600], ended=reason(state.get('note') or '') if state['status'] == 'Stopped' else '', purpose=purpose, status=state['status'], began=start_of(rid),
             since=ms(state['since']) if state.get('since') else None, total=dict(dollars=total.get('dollars') or 0, workers=total.get('workers') or 0), items=items)
    if state['status'] == 'Running':
        try:
            r['quiet'] = time.time() - os.path.getmtime(d + 'alive') > 60
        except OSError:
            r['quiet'] = False
    if project['hidden']:
        return hide(r)
    r['name'] = plain.get(first, 'name') or short(words.clean(first))
    r['purpose'] = plain.get(purpose, first=True) or words.clean(purpose)
    cause = next((i['cause'] for i in reversed(items) if i.get('cause')), '') if r['ended'] else ''
    r['why'] = plain.get(cause or r['ended'], 'stop', first=True) or ''
    r['ended'] = words.clean(r['ended'])
    live = state['status'] in ('Running', 'Waiting')
    for k, i in enumerate(items):
        checks, link = re.search(r'(\d+) good, (\d+) bad, (\d+) skipped', i['own']), re.search(r'https://github\.com/[\w.-]+/[\w.-]+/pull/\d+', i['own'])
        i['checks'], i['link'] = checks and [int(n) for n in checks.groups()], link and link[0]
        if i['kind'] == 'gate' and not i['end']:
            i['text'], i['own'] = r['purpose'], purpose
            continue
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
            if state and state.get('status'):
                yield p, path.split('/')[-2], state


def normal(places):
    """Each step in all runs: how many times, the middle time and cost, the bad results, and the middle time of the last 7 days."""
    seconds, dollars, bad, week = {}, {}, {}, {}
    for p, rid, _ in every_run(places):
        for x in lines(p['runs'] + rid + '/log.jsonl'):
            if x.get('worker_seconds'):
                seconds.setdefault(x['step'], []).append(x['worker_seconds'])
                dollars.setdefault(x['step'], []).append(x.get('dollars') or 0)
                bad[x['step']] = bad.get(x['step'], 0) + (not x['ok'])
                if start_of(rid) > (time.time() - 7 * 86400) * 1000:
                    week.setdefault(x['step'], []).append(x['worker_seconds'])
    out = {k: [len(v), statistics.median(v), statistics.median(dollars[k]), bad[k], statistics.median(week.get(k, v))] for k, v in seconds.items() if len(v) >= 10}
    # The checkers work at the same time, so all of them usually end when the slowest one ends.
    fan = [out[k] for k in ('check_tests', 'check_safety', 'check_review', 'check_security', 'check_use') if k in out]
    return out | ({'check': max(fan, key=lambda x: x[1])} if fan else {})


def port(number):
    with socket.socket() as s:
        s.settimeout(.2)
        return s.connect_ex(('127.0.0.1', number)) == 0


def factory(places, runs, plain):
    """All projects: each run as [start, status, dollars, worker seconds, name, task, id], and the totals."""
    out = {p['name']: dict(name=p['name'], hidden=p['hidden'], runs=[]) for p in places}
    for p, rid, s in runs:
        t = s.get('total') or {}
        task = s['task'].split('\n')[0]
        name = 'Hidden task' if p['hidden'] else plain.get(task, 'name', last=True) or short(words.clean(task))
        out[p['name']]['runs'].append([start_of(rid), s['status'], round(t.get('dollars') or 0, 2), round(t.get('seconds') or 0), name,
                                      '' if p['hidden'] else words.clean(task)[:150], p['name'] + '/' + rid])
    waits = {n: (c, s) for n, c, s in query("select replace(project, rtrim(project, replace(project, '/', '')), ''), count(*), avg(seconds) from waits where answered is not null group by 1")}
    for p in out.values():
        p['runs'].sort()
        p['waits'], p['wait'] = waits.get(p['name'], (0, None))
    age = round(time.time() - os.path.getmtime(DATABASE)) if os.path.exists(DATABASE) else None
    return dict(projects=[p for p in out.values() if p['runs']], monitoring=port(3000), database=age)


def data(plain, hidden=(), limit=RINGS):
    places = projects(hidden)
    runs = sorted(every_run(places), key=lambda x: start_of(x[1]), reverse=True)
    active = sorted((r for r in runs if r[2]['status'] in ('Running', 'Waiting')), key=lambda r: r[2]['status'] != 'Waiting')
    fresh = [r for r in runs if r not in active and start_of(r[1]) > (time.time() - 14 * 3600) * 1000]
    if not active and not fresh:
        fresh = runs[:3]
    shown = [read_run(p, rid, s, plain) for p, rid, s in (active + fresh)[:max(limit, min(len(active), 8))]]
    unique(shown)
    return dict(limit=LIMIT, normal=normal(places), read=round(time.time() * 1000), runs=[r for r in shown if r['items']] , factory=factory(places, runs, plain),
                more=max(0, len(active) - 8))


def unique(runs):
    seen = {}
    for r in runs:
        n = seen[r['name']] = seen.get(r['name'], 0) + 1
        if n > 1:
            r['name'] += f' {n}'


class Known:
    """Plain words without the AI, for a record that Jarvis looks up one time."""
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


RESULT = dict(Done='merged', Stopped='stopped', Running='at work', Waiting='waits for an answer')


def brief(d):
    """The facts for the AI: one line for each fact."""
    out = past(d) + [f"KIND OF STEP {words.step(k)[1]}: {n} times, usually {s / 60:.0f} minutes and {c:.2f} dollars, a bad result {b} times. In the last 7 days usually {w / 60:.0f} minutes." for k, (n, s, c, b, w) in d['normal'].items() if k != 'check']
    for p in d['factory']['projects']:
        if p['hidden']:
            continue
        by = {}
        for r in p['runs']:
            by[r[1]] = by.get(r[1], 0) + 1
        top = max(p['runs'], key=lambda r: r[2])
        out.append(f"PROJECT {p['name']}: {len(p['runs'])} tasks in all, " + ', '.join(f'{n} {s}' for s, n in by.items()) + f", {sum(r[2] for r in p['runs']):.0f} dollars. Most expensive: {top[4]}, {top[2]:.0f} dollars. Newest task {datetime.fromtimestamp(p['runs'][-1][0] / 1000):%d %B %H:%M}."
                   + (f" A question waited {p['wait'] / 60:.0f} minutes on average ({p['waits']} questions)." if p['wait'] else ''))
    out.append(f"The monitoring (Grafana) is {'on' if d['factory']['monitoring'] else 'off'}.")
    for r in d['runs']:
        if not r.get('hidden'):
            out += steps(r, d['number'](r['id']), d)
    return out


def steps(r, t, d):
    """One task with all its steps."""
    out, clock = [], lambda t: datetime.fromtimestamp(t / 1000).strftime('%H:%M') if t else 'now'
    out.append(f"T{t} TASK \"{r['name']}\" in project {r['project']}. Status {r['status']}{', but it gives no sign of life' if r.get('quiet') else ''}. {r['total']['dollars']:.2f} dollars, {r['total']['workers']} workers. Task: {r['task']} Purpose: {r['purpose']}" + (f" REASON OF THE STOP: {r['ended'][:900]}" if r.get('ended') else ''))
    for n, i in enumerate(r['items'], 1):
        took, usual = ((i['end'] or d['read']) - i['start']) / 6e4, d['normal'].get(i['step'])
        out.append(f"T{t}.{n} {clock(i['start'])}-{clock(i['end'])} {i['name']}, {took:.0f} min" + (f", usually {usual[1] / 60:.0f}" if usual else '') + (f", ${i['dollars']:.2f}" if i['dollars'] else '')
                   + (', PROBLEM' if i['bad'] else '') + (', STILL OPEN' if not i['end'] else '') + '. ' + ' '.join(i.get('text', '').split())[:700] + (' CAUSE: ' + i['cause'][:300] if i.get('cause') else ''))
        if i['kind'] == 'gate' and i.get('checks'):
            out.append(f"T{t}.{n} GitHub checks: {i['checks'][0]} good, {i['checks'][1]} bad, {i['checks'][2]} skipped.")
        if not i['end']:
            out += [f"T{t}.{n} {clock(a[0])} {a[3][:240]}{' ' + a[5] if a[5] else ''}{'' if a[1] else ' (still runs)'}" for a in i.get('acts', [])[-6:]]
    return out
