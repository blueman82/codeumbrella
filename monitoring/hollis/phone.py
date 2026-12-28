"""The door for the phone of the person. It goes through Tailscale, a private network with only the devices of the person."""
import base64, hmac, json, os, re, secrets, shutil, subprocess, tempfile, threading, time

APP = '/Applications/Tailscale.app/Contents/MacOS/Tailscale'


class Phone:
    """The phone makes a pair of keys, and its secret half never leaves it. The file holds the name of this computer, its owner and the public half.
    Thus the file lets nobody in. A code of eight letters and digits from the page on this computer lets the phone in one time."""

    def __init__(self, home, port):
        self.file, self.port, self.code, self.until, self.key = home + '/phone.json', port, '', 0, ''
        self.lock, self.link = threading.Lock(), None
        try:
            self.held = json.load(open(self.file))
        except (OSError, ValueError):
            self.held = {}

    def save(self, **held):
        self.held = held
        with open(self.file + '.new', 'w', opener=lambda p, f: os.open(p, f, 0o600)) as f:
            json.dump(held, f)
        os.replace(self.file + '.new', self.file)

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
        self.save(host=host, owner=owner, public=self.held.get('public') if self.held.get('host') == host and self.held.get('owner') == owner else None)
        self.code, self.until = ''.join(secrets.choice('23456789ABCDEFGHJKMNPQRSTUVWXYZ') for _ in range(8)), time.time() + 600
        return dict(address='https://' + host, code=self.code)

    def close(self):
        """Turns the door off, and no phone can come in again without a new code. The file goes first: that shuts the door also if Tailscale gives an error."""
        self.held, self.code, self.key = {}, '', ''
        if os.path.exists(self.file):
            os.remove(self.file)
        self.hang_up()
        return dict(off=True)

    def enter(self, q, boot):
        """The key of this start of the server, for a phone with the code or with a good signature. None for each other."""
        if q.get('code'):
            # No limit for the tries: a worker could use them up. Ten minutes are too short to guess one of 800 thousand million codes.
            code, public = re.sub(r'[^A-Z0-9]', '', str(q['code']).upper()), str(q.get('public'))
            if time.time() > self.until or not self.code or not hmac.compare_digest(code, self.code) or not re.fullmatch(r'[A-Za-z0-9+/=]{80,200}', public):
                return None
            self.code, self.key = '', ''  # one phone: the one before it is out
            self.save(**{**self.held, 'public': public})
        elif not self.signed(str(q.get('sign')), f'phone\n{boot}'.encode()):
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
        with tempfile.TemporaryDirectory(dir=os.path.dirname(self.file)) as place:  # not the shared temp folder: a worker can write there
            open(place + '/public', 'w').write('-----BEGIN PUBLIC KEY-----\n' + '\n'.join(re.findall('.{1,64}', self.held['public'])) + '\n-----END PUBLIC KEY-----\n')
            open(place + '/sign', 'wb').write(bytes([48, len(two)]) + two)
            return subprocess.run(['openssl', 'dgst', '-sha256', '-verify', place + '/public', '-signature', place + '/sign'], input=text, capture_output=True, timeout=5).returncode == 0
