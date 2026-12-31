//! Tests of `monitoring/hollis/push.py`: the signal for the phone, which goes
//! through Apple. A simulated Apple gets it, so no test uses the network.
//!
//! With no `python3`, a test prints one line and ends good. But with the
//! value `CI` in the environment, it is bad.

#![deny(clippy::let_underscore_must_use)]

use crate::common;

use std::env;
use std::path::Path;
use std::process::Command;

const SIGNAL: &str = r"
import base64, http.client, json, os, subprocess, sys, threading, time, types
from unittest import mock
root, home = sys.argv[1], sys.argv[2]
sys.path.insert(0, root + '/monitoring/hollis')
os.environ.update(HOME=home, XDG_CONFIG_HOME=home + '/config', XDG_DATA_HOME=home + '/share')
shop = home + '/shop'
os.makedirs(shop + '/.codeumbrella/runs')
os.makedirs(home + '/config/codeumbrella')
open(home + '/config/codeumbrella/projects', 'w').write(shop + '\n')
import phone, push
ADDRESS = 'https://web.push.apple.com/' + 'Q' * 60
iso = lambda age: time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(time.time() - age))
def run(n, status, at='look_at_tests', age=5):
    folder = f'{shop}/.codeumbrella/runs/run-1764586800-{n:04}'
    os.makedirs(folder, exist_ok=True)
    open(folder + '/state.json', 'w').write(json.dumps(dict(task='A task with a secret name', status=status, at=at, since=iso(age), pad=' ' * n)))
    push.facts.CACHE.clear()
sent, answer = [], 201
class Apple:
    def __init__(self, host, timeout): self.host = host
    def request(self, *a):
        if answer is None: raise OSError('no internet')
        sent.append((self.host, *a))
    def getresponse(self): return types.SimpleNamespace(status=answer)
    def close(self): pass
door, acts = phone.Phone(home, 1), types.SimpleNamespace(order=None)
door.save(host='mac.net.example:1', owner='me@example', public='x')
make = lambda: push.Push(home, door, acts, ())
with mock.patch.object(http.client, 'HTTPSConnection', Apple):
    p = make()
    # Only a path at Apple gets a signal.
    for bad in ('http' + ADDRESS[5:], 'https://bad.example/' + 'Q' * 60, 'https://web.push.apple.com.bad.example/' + 'Q' * 60, 'https://web.push.apple.com@bad.example/' + 'Q' * 60, 'https://web.push.apple.com:99/' + 'Q' * 60, ADDRESS + '/../x', ADDRESS + '\r\nX: y', ADDRESS + '\n', 'https://web.push.apple.com/', ADDRESS + 'Q' * 1000, 7, None, ['x'], {}):
        assert not p.good(bad) and (not bad or not p.turn(bad)) and not p.on(), bad
    # What the first look finds is old. After it, each question gives one signal.
    run(1, 'Waiting')
    assert p.turn(ADDRESS) and p.on() and door.held['public'] == 'x'
    p.step(); assert not sent, 'an old question gave a signal'
    run(2, 'Waiting'); p.step(); p.step()
    assert len(sent) == 1 and p.words() == 'question'
    host, verb, path, body, head = sent[0]
    assert (host, verb, path, body, head['TTL']) == ('web.push.apple.com', 'POST', '/' + 'Q' * 60, b'', '43200'), sent
    # The signal has no word of the factory and no name of the person.
    t, k = head['Authorization'].removeprefix('vapid t=').split(', k=')
    raw = lambda s: base64.urlsafe_b64decode(s + '=' * (-len(s) % 4))
    claims = json.loads(raw(t.split('.')[1]))
    assert set(head) == {'TTL', 'Urgency', 'Topic', 'Authorization'} and set(claims) == {'aud', 'exp', 'sub'} and claims['aud'] == 'https://web.push.apple.com' and claims['sub'] == 'https://example.com' and 0 < claims['exp'] - time.time() <= 86400, claims
    # The phone knows the public half, and the signature agrees with it.
    assert raw(k)[0] == 4 and len(raw(k)) == 65 and len(raw(t.split('.')[2])) == 64
    r, s = (n.lstrip(b'\0') or b'\0' for n in (raw(t.split('.')[2])[:32], raw(t.split('.')[2])[32:]))
    r, s = (b'\0' + n if n[0] > 127 else n for n in (r, s))
    der = bytes([2, len(r)]) + r + bytes([2, len(s)]) + s
    assert door.check(base64.b64encode(phone.P256 + raw(k)).decode(), bytes([48, len(der)]) + der, t.rpartition('.')[0].encode()), 'the signature is bad'
    assert os.stat(home + '/push.pem').st_mode & 0o77 == 0 and os.stat(home + '/push-seen.json').st_mode & 0o77 == 0
    for _ in range(40): assert len(push.two(p.openssl('dgst', '-sha256', '-sign', p.file, text=os.urandom(9)))) == 64
    # A new start of Hollis tells nothing two times, but it tells what came while he was off.
    p = make(); p.step(); assert len(sent) == 1, 'a new start gave the signal again'
    run(3, 'Stopped', 'build'); p = make(); p.step(); assert len(sent) == 2 and p.words() == 'stopped'
    run(4, 'Stopped', 'build', 90000); p.step(); assert len(sent) == 2, 'an old stop gave a signal'
    # Two questions at the same time give one signal. After all the answers, the phone does not say that a question waits.
    run(5, 'Waiting'); run(6, 'Waiting', 'approval'); p.step(); assert len(sent) == 3 and p.words() == 'question'
    for n in (1, 2, 5, 6): run(n, 'Running')
    p.step(); assert len(sent) == 3 and p.words() == 'answered'
    # The same step asks again later: that is a new question.
    run(5, 'Waiting', age=1); p.step(); assert len(sent) == 4
    # An order of the person answers a question itself. The signal comes if it leaves the question to the person, or after half an hour.
    acts.order = dict(runs=['shop/run-1764586800-0007', 'shop/run-1764586800-0008'], log=[])
    run(7, 'Waiting'); p.step(); assert len(sent) == 4, 'the order did not get its time'
    acts.order['log'].append([time.time() * 1000, 'shop/run-1764586800-0007', 'waits for you: a check is bad']); p.step(); assert len(sent) == 5
    run(8, 'Waiting', age=1801); p.step(); assert len(sent) == 6
    # In a pause nothing goes out, and the end of the pause sends nothing old.
    door.save(**{**door.held, 'paused': True}); run(9, 'Waiting'); p.step(); assert not p.send('test')
    door.save(**{**door.held, 'paused': False}); p.step(); assert len(sent) == 6, 'the pause did not hold'
    # With no internet, the signal comes later.
    answer = None; run(10, 'Waiting'); p.step(); assert len(sent) == 6 and 50 < p.after - time.time() < 61
    p.tries = 9; p.after = 0; p.step(); assert 290 < p.after - time.time() < 301, 'a new question waits too long'
    answer = 201; p.after = 0; p.step(); assert len(sent) == 7
    # Apple does not know the phone now: its address goes away, and the phone stays in.
    answer = 410; run(11, 'Waiting'); p.step(); assert not p.on() and door.held['public'] == 'x' and len(sent) == 8
    answer = 201; run(12, 'Waiting'); p.step(); assert len(sent) == 8
    # Five refusals also end the messages. A busy Apple does not.
    p.turn(ADDRESS); answer = 429; assert not any(p.send('test') for _ in range(9)) and p.on()
    answer = 403; assert not any(p.send('test') for _ in range(4)) and p.on() and not p.send('test') and not p.on()
    answer = 201; del sent[8:]
    # The phone can ask for its words before Apple answers here.
    p.turn(ADDRESS)
    with mock.patch.object(Apple, 'request', lambda *a: sent.append(p.words())): p.send('test')
    assert sent.pop() == 'test'
    # Two requests at the same time make one key.
    os.remove(p.file); keys = []; both = [threading.Thread(target=lambda: keys.append(p.public())) for _ in range(6)]
    [t.start() for t in both]; [t.join() for t in both]; assert len(keys) == 6 and len(set(keys)) == 1, keys
    # The address goes away with the phone, and a new phone does not get it.
    p.turn(ADDRESS); assert ADDRESS in open(home + '/phone.json').read()
    door.code, door.until = 'ABCD2345', time.time() + 60
    assert door.enter(dict(code='ABCD2345', public='A' * 120), 'boot') and not p.on(), 'a new phone has the address of the one before'
    p.turn(ADDRESS); door.close(); assert not p.on() and not os.path.exists(home + '/phone.json')
    run(13, 'Waiting'); p.step(); assert len(sent) == 8
";

#[test]
#[allow(clippy::print_stderr)]
fn a_question_gives_the_phone_one_signal_with_no_text() {
    let root = env!("CARGO_MANIFEST_DIR");
    let home = common::temp_folder("hollis-push");
    match Command::new("python3")
        .args(["-I", "-B", "-c", SIGNAL, root])
        .arg::<&Path>(home.as_ref())
        .output()
    {
        Ok(out) => {
            let error = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{error}");
        }
        Err(e) if env::var_os("CI").is_none() => {
            eprintln!("skipped: no python3: {e}");
        }
        Err(e) => panic!("no python3: {e}"),
    }
}
