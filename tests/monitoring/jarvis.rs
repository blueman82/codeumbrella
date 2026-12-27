//! Tests of Jarvis in `monitoring/jarvis/`. They start its server on a
//! simulated project and send requests. No worker, no AI and no network.
//!
//! A test that needs `python3` prints one line and ends good if it
//! cannot run. But with the value `CI` in the environment, it fails.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

/// Starts the server in a clean home folder and checks its walls.
const CHECK: &str = r#"
import hashlib, http.client, json, os, re, socket, subprocess, sys, time
root, home = sys.argv[1], sys.argv[2]
jarvis = root + '/monitoring/jarvis/'
sys.path.insert(0, jarvis)

# The page is not older than its sources, and it has no path of a person.
page, mark = open(jarvis + 'jarvis.html').read(), hashlib.sha256()
for f in sorted(os.listdir(jarvis + 'src')):
    mark.update(open(jarvis + 'src/' + f, 'rb').read())
assert mark.hexdigest() in page, 'jarvis.html is older than src/: run npm run build'
assert not re.search(r'/(Users|home)/\w', page), 'a path of a person is in the page'

def project(name, task):
    run = f'{home}/{name}/.codeumbrella/runs/run-1764583200-0001'
    os.makedirs(run)
    open(run + '/state.json', 'w').write(json.dumps(dict(task=task, status='Stopped', at='build', note=f'The command of the run ended at the step attack_plan_2 with no result: {name}-reason', since='2025-12-01T10:10:00Z', total=dict(dollars=2.5, workers=1, seconds=60))))
    open(run + '/log.jsonl', 'w').write(json.dumps(dict(step='a_new_step', ok=False, time='2025-12-01T10:10:00Z', seconds=60, worker_seconds=60, dollars=2.5, summary=f'{name}-report: `src/engine.rs:12` is bad')) + '\n')
    open(run + '/events.jsonl', 'w').write(json.dumps(dict(event='asked', step='a_new_question', time='2025-12-01T10:11:00Z', seq=1)) + '\n' + '{"half a li')
    use = dict(type='tool_use', id='a', name='Read', input=dict(file_path=f'/x/{name}_plan_page.md'))
    open(run + '/a_new_step.1.trace.jsonl', 'w').write(json.dumps(dict(type='assistant', timestamp='2025-12-01T10:09:30Z', message=dict(id='m', content=[use]))) + '\n')
    return f'{home}/{name}'
def waits(place):
    run = place + '/.codeumbrella/runs/run-1764586800-0002'
    os.makedirs(run)
    open(run + '/state.json', 'w').write(json.dumps(dict(task='Wait for a person', status='Waiting', at='look_at_tests', note='Look', since='2025-12-01T11:10:00Z')))
    open(run + '/log.jsonl', 'w').write(json.dumps(dict(step='look_at_tests', ok=False, time='2025-12-01T11:05:00Z', seconds=0, summary='The person said no.')) + '\n')
    ask = [dict(event='asked', time='2025-12-01T11:04:00Z'), dict(event='answered', ok=False, time='2025-12-01T11:05:00Z'), dict(event='asked', time='2025-12-01T11:10:00Z')]
    open(run + '/events.jsonl', 'w').write(''.join(json.dumps(dict(e, step='look_at_tests', seq=n)) + '\n' for n, e in enumerate(ask)))
places = [project('open', 'Make `src/engine.rs` faster'), project('secret', 'A secret task')]
os.makedirs(home + '/config/codeumbrella')
open(home + '/config/codeumbrella/projects', 'w').write('/\n'.join(places) + '/\n')
before = {p: os.stat(p).st_mtime_ns for d, _, fs in os.walk(home) for p in [d] + [d + '/' + f for f in fs] if '/runs/' in p}

s = socket.socket(); s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]; s.close()
# This PATH has no Claude, so the test uses no AI.
server = subprocess.Popen([sys.executable, '-B', jarvis + 'server.py', '--port', str(port), '--hide-text', 'secret'], stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                          env=dict(HOME=home, PATH='/usr/bin:/bin', XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share'))
def ask(method, path, body=None, **head):
    c = http.client.HTTPConnection('127.0.0.1', port, timeout=20)
    c.request(method, path, body, {k.replace('_', '-'): v for k, v in head.items()})
    r = c.getresponse()
    return r.status, r.read().decode()
try:
    for _ in range(100):
        try:
            ask('GET', '/'); break
        except OSError:
            time.sleep(.1)
    good = dict(Origin=f'http://127.0.0.1:{port}', Content_Type='application/json')
    assert ask('GET', '/')[0] == 200
    code, text = ask('GET', '/data.json')
    data = json.loads(text)
    assert code == 200 and len(data['factory']['projects']) == 2, text[:300]
    run = next(r for r in data['runs'] if r['project'] == 'open')
    assert run['items'][0]['bad'] and 'engine.rs' not in run['items'][0]['text'] and '/' not in run['name'], run
    assert 'open-reason' in run['ended'] and '“Attack the plan, round 2”' in run['ended'], run['ended']
    # A hidden project gives no text, on no path.
    assert 'secret-reason' not in text
    shown = next(r for r in data['runs'] if r['project'] == 'secret')
    assert 'open plan' in text and 'secret plan' not in text and shown['items'][0]['acts'][0][3] == 'Reads', shown
    assert 'secret task' not in text and 'secret-report' not in text
    # If the settings of the exporter cannot be read, each project is hidden. Then the setting of the database counts.
    os.makedirs(home + '/share/codeumbrella', exist_ok=True)
    base = home + '/share/codeumbrella/metrics.db'
    open(base, 'w').write('not a database, only some text that is long enough')
    sys.modules.pop('facts', None)
    os.environ.update(XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
    import facts, sqlite3
    assert [p['hidden'] for p in facts.projects()] == [True, True]
    os.remove(base)
    with sqlite3.connect(base) as c:
        c.execute('create table projects(path, name, hide_text)')
        c.execute('insert into projects values (?, ?, 1)', (places[1] + '/', 'secret'))
    assert [p['hidden'] for p in facts.projects()] == [False, True]
    open(base, 'w').write('not a database, only some text that is long enough')
    assert [p['hidden'] for p in facts.projects()] == [False, True], 'the last good setting counts'
    os.remove(base)
    assert [p['hidden'] for p in facts.projects()] == [False, True], 'also after the database goes away'
    assert ask('GET', '/record.json?secret/run-1764583200-0001')[0] == 404
    assert ask('GET', '/record.json?open/run-1764583200-0001')[0] == 200
    for path in ('/server.py', '/../server.py', '/record.json?../../etc/passwd'):
        assert ask('GET', path)[0] == 404, path
    # A different website gets no data, no voice and no AI.
    assert ask('GET', '/data.json', Host='evil.example')[0] == 403
    for path in ('/ask', '/say', '/hear', '/warm'):
        assert ask('POST', path, '{"text": "hello"}', Origin='http://evil.example', Content_Type='application/json')[0] == 403, path
        assert ask('POST', path, '{"text": "hello"}', Content_Type='application/json')[0] == 403, path
    assert ask('POST', '/answer', '{}', **good)[0] == 404
    # With no AI, the page gets an error and the server stays on.
    assert ask('POST', '/ask', '{"text": "hello"}', **good)[0] == 502
    assert ask('GET', '/')[0] == 200
finally:
    server.kill()
after = {p: os.stat(p).st_mtime_ns for d, _, fs in os.walk(home) for p in [d] + [d + '/' + f for f in fs] if '/runs/' in p}
assert before == after, 'Jarvis changed a run folder'

# A question that waits comes first. An earlier answer of the same step shows one time.
waits(places[0])
first = facts.data(facts.Known)['runs'][0]
assert first['status'] == 'Waiting' and [(i['kind'], bool(i['end'])) for i in first['items']] == [('gate', True), ('gate', False)], first['items']

import words
command = words.claude('opus', 'rules')
assert command[command.index('--tools') + 1] == '' and command[command.index('--setting-sources') + 1] == '', command
for said, bad in (('See `src/engine.rs:12` and tests/sheet/walls.rs', '/'), ('Commit 1a2b3c4d5e is good', '1a2b3c4d5e'), ('run-1764583200-0001 stopped at size_check', '_'), ('Used “cargo test --lib” today', '--')):
    assert bad not in words.clean(said), words.clean(said)
assert words.same_facts('3 tests are not good', '3 tests are not good') and not words.same_facts('3 tests are not good', '3 tests are good')
"#;

#[test]
#[allow(clippy::print_stderr)]
fn jarvis_only_reads_and_only_its_own_page_gets_the_facts() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let home = common::temp_folder("jarvis");
    let result = Command::new("python3")
        .args(["-I", "-B", "-c", CHECK])
        .arg(root)
        .arg(&*home)
        .output();
    match result {
        Ok(out) => assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        ),
        Err(error) if env::var_os("CI").is_none() => eprintln!("skipped: no python3: {error}"),
        Err(error) => panic!("no python3: {error}"),
    }
}
