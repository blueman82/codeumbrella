"""The door for the phone of the person. It goes through Tailscale, a private network with only the devices of the person."""
import base64, hashlib, hmac, json, os, re, secrets, shutil, subprocess, tempfile, threading, time

APP = '/Applications/Tailscale.app/Contents/MacOS/Tailscale'
P256 = bytes.fromhex('3059301306072a8648ce3d020106082a8648ce3d030107034200')  # the start of each public key of this type


def plain(s):
    return base64.urlsafe_b64decode(str(s) + '=' * (-len(str(s)) % 4))


class Phone:
    """The phone makes a pair of keys, and its secret half never leaves it. The file holds the name of this computer, its owner and the public half.
    Thus the file lets nobody in. A code of eight letters and digits from the page on this computer lets the phone in one time.
    A pause refuses the phone, but the path stays. Only this computer or the Face ID of the person (`face`, a passkey) ends it."""

    def __init__(self, home, port):
        self.file, self.port, self.code, self.until, self.key = home + '/phone.json', port, '', 0, ''
        self.lock, self.link = threading.Lock(), None
        self.secret, self.setup = os.urandom(32), 0  # for the questions to the Face ID, and the end of the time to set it up
        try:
            self.held = json.load(open(self.file))
        except (OSError, ValueError):
            self.held = {}

    def save(self, **held):
        with open(self.file + '.new', 'w', opener=lambda p, f: os.open(p, f, 0o600)) as f:
            json.dump(held, f)
        os.replace(self.file + '.new', self.file)
        self.held = held  # after the write, so that an error leaves no half state

    def here(self, headers):
        """True for a request that came through Tailscale from a device of the same person. A name in a request is no proof, so each request also has a sign."""
        return bool(self.held) and headers.get('Host') == self.held['host'] and headers.get('Tailscale-User-Login') == self.held['owner'] and not headers.get('Tailscale-Funnel-Request')

    def run(self, *words):
        tool = shutil.which('tailscale') or APP
        try:
            p = subprocess.run([tool, *words], capture_output=True, text=True, timeout=20, stdin=subprocess.DEVNULL, env={**os.environ, 'TAILSCALE_BE_CLI': '1'})
            return p.returncode == 0, p.stdout + p.stderr
        except subprocess.TimeoutExpired as e:  # it waits for the person, and its text has the link
            return False, ''.join(x.decode() if isinstance(x, bytes) else x or '' for x in (e.stdout, e.stderr))

    def connect(self):
        """Starts the path from Tailscale to this server. The path ends with its command, so it is there only while Hollis is on.
        A path that stays would lead the phone to a worker that takes this address while Hollis is off."""
        self.hang_up()
        # The shell ends Tailscale when its input ends. That also occurs when a kill ends this server.
        p = self.link = subprocess.Popen(['/bin/sh', '-c', '"$@" </dev/null & exec >/dev/null 2>&1; read x; kill $!', 'sh', shutil.which('tailscale') or APP, 'serve', '--yes', f'--https={self.port}', f'http://127.0.0.1:{self.port}'],
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env={**os.environ, 'TAILSCALE_BE_CLI': '1'})
        said, done = [], threading.Event()

        def read():
            for line in p.stdout:  # to its end: a full pipe would stop the command
                said[20:] = []
                said.append(line)
                if 'Available' in line or 'https://login.tailscale.com/' in line:
                    done.set()
            done.set()
            if self.link is p:
                self.link = None  # Tailscale ended
        threading.Thread(target=read, daemon=True).start()
        done.wait(20)
        good = self.link is p and 'Available' in ''.join(said)
        if not good:
            self.hang_up()
        return good, ''.join(said)

    def hang_up(self):
        p, self.link = self.link, None
        if p:
            p.stdin.close()
            try:
                p.wait(3)
            except subprocess.TimeoutExpired:
                p.kill()

    def rest(self):
        """At the start and each minute: makes the path again if the phone can come in and there is no path."""
        if self.held.get('public') and self.lock.acquire(blocking=False):
            try:
                if not self.link:
                    self.connect()
            except OSError:  # Tailscale is not here at this moment
                pass
            finally:
                self.lock.release()

    def open(self):
        """Turns the door on. Gives the address and a new code, or tells what the person must do first."""
        if not shutil.which('tailscale') and not os.path.exists(APP):
            return dict(say='First install Tailscale on this computer and on your phone. Sign in on both with the same account. Then try again.', link='https://tailscale.com/download')
        good, text = self.run('status', '--json')
        s = json.loads(text) if good and text.lstrip().startswith('{') else {}
        name = (s.get('Self') or {}).get('DNSName', '').rstrip('.')
        owner = (s.get('User') or {}).get(str((s.get('Self') or {}).get('UserID')), {}).get('LoginName')
        if s.get('BackendState') != 'Running' or not name or not owner:
            return dict(say='Tailscale is on this computer, but it is not connected. Open Tailscale, sign in, and try again.')
        good, text = self.connect()
        if not good:
            link = re.search(r'https://login\.tailscale\.com/\S+', text)
            return dict(say='Tailscale must first permit a safe address for this computer. Open the link and agree. Then try again.', link=link[0]) if link else dict(say='Tailscale gave an error: ' + ' '.join(text.split())[:200])
        host = f'{name}:{self.port}'
        same = self.held.get('host') == host and self.held.get('owner') == owner
        self.save(**{**(self.held if same else {}), 'host': host, 'owner': owner})
        self.code, self.until = ''.join(secrets.choice('23456789ABCDEFGHJKMNPQRSTUVWXYZ') for _ in range(8)), time.time() + 600
        return dict(address='https://' + host, code=self.code)

    def close(self):
        """Turns the door off, and no phone can come in again without a new code. The file goes first: that shuts the door also if Tailscale gives an error."""
        self.held, self.code, self.key, self.setup = {}, '', '', 0
        if os.path.exists(self.file):
            os.remove(self.file)
        self.hang_up()
        return dict(off=True)

    def state(self):
        return dict(on=bool(self.held.get('public')), face=bool(self.held.get('face')), paused=bool(self.held.get('paused')))

    def pause(self, on):
        """The phone is out until this computer or its Face ID lets it in. The path stays, so that the phone can do that from each place."""
        if on and not self.held.get('face'):
            return dict(say='Set up Face ID on the phone first. Without it, the phone cannot come back from away.')
        if on:
            self.code, self.key, self.setup, self.secret = '', '', 0, os.urandom(32)
        if self.held.get('public'):
            self.save(**{**self.held, 'paused': on})
        return {}

    def door(self):
        """What the page of the phone must show: the state, the name of the passkey, and a question that the passkey signs.
        The question is not stored, so nobody can push a different one out. A new secret ends all earlier questions."""
        face = self.held.get('face') or {}
        text = int(time.time()).to_bytes(8, 'big') + os.urandom(16)
        question = base64.urlsafe_b64encode(text + hmac.new(self.secret, text, 'sha256').digest()).decode()
        coded = self.code and time.time() < self.until  # a new phone must get the field for its code, also in a pause
        return ' '.join(['paused' if self.held.get('paused') and not coded else 'setup' if time.time() < self.setup else 'open', face.get('id', '-'), question])

    def set_face(self, q):
        """Keeps the passkey, only in the time after a code. Its first signature must be good: a fault must show at home, not when the person is away."""
        if time.time() > self.setup or not re.fullmatch(r'[A-Za-z0-9_-]{16,1400}', str(q.get('id'))) or not self.faced(q, q.get('face'), plain(q.get('question'))):
            return False
        self.setup = 0
        self.save(**{**self.held, 'face': dict(id=q['id'], public=q['face'])})
        return True

    def faced(self, q, face, question):
        """True if the passkey `face` signed this question on the page of this address, and the phone checked the face or the passcode."""
        try:
            client, about, public = plain(q['client']), plain(q['about']), plain(face)
            said = json.loads(client)
            good = said['type'] == 'webauthn.get' and said['origin'] == 'https://' + self.held['host'] and not said.get('crossOrigin') and hmac.compare_digest(plain(said['challenge']), question)
            good = good and about[:32] == hashlib.sha256(self.held['host'].rsplit(':', 1)[0].encode()).digest() and len(about) > 36 and about[32] & 5 == 5
            return good and len(public) == 91 and public.startswith(P256) and self.check(base64.b64encode(public).decode(), plain(q['sign']), about + hashlib.sha256(client).digest())
        except (KeyError, ValueError, TypeError, AttributeError):
            return False

    def returns(self, q):
        """A phone with a good Face ID. The question has the new public half in it, so this signature lets in only the phone that made it."""
        try:
            question, public = plain(q.get('question')), base64.b64decode(str(q.get('public')), validate=True)
        except ValueError:
            return False
        sign = hmac.new(self.secret, question[:24], 'sha256').digest()
        if not self.held.get('face') or len(public) != 91 or not hmac.compare_digest(question[24:], sign) or not 0 <= time.time() - int.from_bytes(question[:8], 'big') <= 120:
            return False
        return self.faced(q, self.held['face']['public'], hashlib.sha256(question + public).digest())

    def enter(self, q, boot):
        """The key of this start of the server, for a phone with the code, with its Face ID or with a good signature. None for each other."""
        if q.get('code'):
            # No limit for the tries: a worker could use them up. Ten minutes are too short to guess one of 800 thousand million codes.
            code, public = re.sub(r'[^A-Z0-9]', '', str(q['code']).upper()), str(q.get('public'))
            if time.time() > self.until or not self.code or not hmac.compare_digest(code, self.code) or not re.fullmatch(r'[A-Za-z0-9+/=]{80,200}', public):
                return None
            self.code, self.key = '', ''  # one phone: the one before it is out
            self.save(host=self.held['host'], owner=self.held['owner'], public=public)
            self.setup = time.time() + 600
        elif q.get('client'):
            if not self.returns(q):
                return None
            self.key, self.secret = '', os.urandom(32)  # one use for each question
            self.save(**{**self.held, 'public': str(q['public']), 'paused': False})
        elif self.held.get('paused') or not self.signed(str(q.get('sign')), f'phone\n{boot}'.encode()):
            return None
        self.key = self.key or secrets.token_urlsafe(32)
        return self.key

    def signed(self, sign, text):
        """Python has no check for this type of signature, but each computer has `openssl`."""
        try:
            raw = base64.b64decode(sign, validate=True)
        except ValueError:
            return False
        if not self.held.get('public') or len(raw) != 64:
            return False
        two = b''
        for n in (raw[:32], raw[32:]):
            n = n.lstrip(b'\0') or b'\0'
            n = b'\0' + n if n[0] > 127 else n
            two += bytes([2, len(n)]) + n
        return self.check(self.held['public'], bytes([48, len(two)]) + two, text)

    def check(self, public, sign, text):
        with tempfile.TemporaryDirectory(dir=os.path.dirname(self.file)) as place:  # not the shared temp folder: a worker can write there
            open(place + '/public', 'w').write('-----BEGIN PUBLIC KEY-----\n' + '\n'.join(re.findall('.{1,64}', public)) + '\n-----END PUBLIC KEY-----\n')
            open(place + '/sign', 'wb').write(sign)
            return subprocess.run(['/usr/bin/openssl', 'dgst', '-sha256', '-verify', place + '/public', '-signature', place + '/sign'], input=text, capture_output=True, timeout=5).returncode == 0
