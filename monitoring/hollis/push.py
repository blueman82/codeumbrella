"""The signal for the phone of the person: a question waits, or a task stopped. It goes through Apple, because an iPhone accepts it from no other sender.
It has no text. Apple sees the address of the phone at Apple, the time, and that Hollis sent it. The phone gets its words from this server, through Tailscale."""
import base64, http.client, json, os, re, subprocess, sys, threading, time, urllib.parse

import facts
from phone import P256

HOST = 'web.push.apple.com'  # the only place that gets something from here
ORDER = 1800  # seconds that an order of the person has for a question, before the phone gets a signal


def url(b):
    return base64.urlsafe_b64encode(b).rstrip(b'=').decode()


def two(der):
    """The signature of `openssl` as two numbers of 32 bytes, as the standard of the web wants it."""
    out, at = b'', 2
    for _ in range(2):
        size = der[at + 1]
        out += der[at + 2:at + 2 + size].lstrip(b'\0').rjust(32, b'\0')
        at += 2 + size
    return out


class Push:
    def __init__(self, home, phone, acts, hidden):
        self.file, self.seen, self.phone, self.acts, self.hidden = home + '/push.pem', home + '/push-seen.json', phone, acts, hidden
        self.kind, self.waits, self.made, self.after, self.tries, self.refused, self.lock = '', False, (0, ''), 0, 0, 0, threading.Lock()
        try:
            self.told = set(json.load(open(self.seen)))
        except (OSError, ValueError):
            self.told = None  # the first look tells nothing: all that it finds is old

    def openssl(self, *words, text=b''):
        return subprocess.run(['/usr/bin/openssl', *words], input=text, capture_output=True, timeout=10, check=True).stdout

    def public(self):
        """The public half of the key of this computer. The phone accepts a signal only from this key."""
        with self.lock:  # two requests at the same time make one key
            if not os.path.exists(self.file):
                with open(self.file + '.new', 'wb', opener=lambda p, f: os.open(p, f, 0o600)) as f:
                    f.write(self.openssl('ecparam', '-name', 'prime256v1', '-genkey', '-noout'))
                os.replace(self.file + '.new', self.file)
        return url(self.openssl('ec', '-in', self.file, '-pubout', '-outform', 'DER')[len(P256):])

    def on(self):
        return bool(self.phone.held.get('push'))

    def turn(self, address):
        """Keeps the address of the phone, or removes it with ''. It is in the file of the phone, so it also goes away with the phone."""
        if address and not self.good(address):
            return False
        held = {k: v for k, v in self.phone.held.items() if k != 'push'}
        self.phone.save(**held, **(dict(push=address) if address else {}))
        self.after = self.tries = self.refused = 0
        return True

    @staticmethod
    def good(address):
        """Only a path at Apple. The path is a secret: with it and the key, each person can send a signal. So it goes into no log."""
        return isinstance(address, str) and bool(re.fullmatch(r'https://' + re.escape(HOST) + r'/[A-Za-z0-9_-]{20,1000}', address))

    def token(self):
        """The proof for Apple that the signal is from this key. Apple wants no new one in less than an hour."""
        if time.time() - self.made[0] > 6 * 3600:
            text = '.'.join(url(json.dumps(x).encode()) for x in (dict(typ='JWT', alg='ES256'), dict(aud='https://' + HOST, exp=int(time.time()) + 12 * 3600, sub='https://example.com')))  # no name of the person goes to Apple
            self.made = time.time(), text + '.' + url(two(self.openssl('dgst', '-sha256', '-sign', self.file, text=text.encode())))
        return self.made[1]

    def send(self, kind):
        """Gives True if Apple has the signal. After `404` or `410`, or five refusals, the address goes away. The page then shows that the messages are off."""
        address = self.phone.held.get('push')
        if not address or not self.good(address) or self.phone.held.get('paused'):
            return False
        key = self.public()  # first: it makes the key if there is none
        c = http.client.HTTPSConnection(HOST, timeout=10)
        self.kind = kind  # before the request: the phone can ask for its words before Apple answers here
        try:
            c.request('POST', urllib.parse.urlsplit(address).path, b'', {'TTL': '43200', 'Urgency': 'high', 'Topic': 'hollis', 'Authorization': f'vapid t={self.token()}, k={key}'})
            status = c.getresponse().status
        finally:
            c.close()
        if status // 100 == 2:
            self.refused = 0
            return True
        self.refused += status // 100 == 4 and status != 429  # that one means: too many at this moment
        if status in (404, 410) or self.refused >= 5:
            with self.phone.lock:
                if self.phone.held.get('push') == address:
                    self.turn('')
        print('push: Apple gave', status, file=sys.stderr, flush=True)
        return False

    def look(self):
        """What waits for the person at this moment, and which tasks stopped in the last day."""
        out, order = {}, self.acts.order or {}
        for p, rid, s in facts.every_run(facts.projects(self.hidden)):
            key, since = p['name'] + '/' + rid, facts.ms(s['since']) / 1000 if s.get('since') else 0
            if s['status'] == 'Stopped' and time.time() - since < 86400:
                out[f'{key} {s.get("at")} {since}'] = 'stopped'
            elif s['status'] == 'Waiting' and not facts.by_chat(p, rid, s, facts.lines(p['runs'] + rid + '/events.jsonl')):
                if key in order.get('runs', ()) and time.time() - since < ORDER and not any(k == key and 'for you' in text and at / 1000 >= since for at, k, text in order.get('log', ())):
                    continue
                out[f'{key} {s.get("at")} {since}'] = 'question'
        return out

    def step(self):
        """One look. Each question and each stop gives one signal, also after a new start of Hollis. Two at the same time give one."""
        if time.time() < self.after:
            return
        now = self.look()
        self.waits, new = 'question' in now.values(), [now[k] for k in now if k not in (now if self.told is None else self.told)]
        if new and self.on() and not self.phone.held.get('paused'):
            try:
                sent = self.send('question' if 'question' in new else 'stopped')
            except (OSError, http.client.HTTPException, subprocess.SubprocessError) as e:
                sent = False
                print('push:', type(e).__name__, file=sys.stderr, flush=True)
            if not sent and self.on():  # a computer with no internet tries again: after 1 minute, then after 2, 4 and 5
                self.tries += 1
                self.after = time.time() + min(300, 30 * 2 ** self.tries)
                return
        self.tries = 0
        if self.told != set(now):
            self.told = set(now)
            with open(self.seen + '.new', 'w', opener=lambda p, f: os.open(p, f, 0o600)) as f:
                json.dump(sorted(self.told), f)
            os.replace(self.seen + '.new', self.seen)

    def work(self):
        while True:
            try:
                self.step()
            except Exception as e:  # one bad record must not end the signals
                print('push:', repr(e)[:200], file=sys.stderr, flush=True)
            time.sleep(10)

    def words(self):
        """The kind of the last signal, for the phone. It has no name of a task."""
        return 'answered' if self.kind == 'question' and not self.waits else self.kind or 'news'
