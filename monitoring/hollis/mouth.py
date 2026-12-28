"""The mouth of Hollis: Kokoro, a British voice. One JSON line in: `text`. One JSON line out: `sound`, a WAV file as base64."""
import base64, io, json, os, re, sys
from concurrent.futures import ThreadPoolExecutor
import numpy as np
import soundfile
from kokoro_onnx import Kokoro

SPEED, DOWN, PAUSE = 1.05, .8, 0  # the speed, the semitones down, and the seconds of silence after each part


def polish(x, rate, wet_db=-21.0, target_db=-20.0):
    """Mono float sentence -> stereo (n, 2): EQ, light compression, equal level, small room. wet_db and target_db are the knobs."""
    x = np.asarray(x, float); n, h = len(x) + int(.14 * rate), rate // 100; N = 1 << int(np.ceil(np.log2(n + rate // 4)))
    f = np.maximum(np.fft.rfftfreq(N, 1 / rate), 1); bell = lambda c, w, db: db * np.exp(-.5 * (np.log2(f / c) / w) ** 2)
    X = np.fft.rfft(x, N) * 10 ** ((bell(300, .7, -1.5) + bell(3200, .8, 2.5) + bell(6500, .45, -1.5)) / 20) / np.sqrt(1 + (65 / f) ** 8)
    y, s = (np.fft.irfft(X * m, N)[:n] for m in (1, 1 / np.sqrt((1 + (200 / f) ** 4) * (1 + (f / 6000) ** 4))))  # voice, room send
    r = np.sqrt(np.mean(np.pad(y, (0, -n % h)).reshape(-1, h) ** 2, axis=1)); on = r >= r.max() * .06; ref = np.sqrt(np.mean(r[on] ** 2)) + 1e-9
    cut = np.clip(.5 * (20 * np.log10(r / ref + 1e-9) - 2), 0, 4)  # 2:1 from 2 dB above the speech level, 4 dB at most
    g = 10 ** (-np.convolve(np.pad(cut, 2, 'edge'), np.ones(5) / 5, 'valid') / 20); env = np.interp(np.arange(n), np.arange(len(g)) * h + h / 2, g)
    level = min(10 ** (target_db / 20) / (np.sqrt(np.mean((r * g)[on] ** 2)) + 1e-9), 4.0); y *= env * level; s *= env * level  # +12 dB at most
    wet = np.zeros((n, 2))
    for c, taps in enumerate(((11, 17, 26, 37, 53, 71, 97, 122), (13, 21, 31, 43, 59, 79, 103, 131))):  # early reflections, ms
        for i, ms in enumerate(taps):
            d = int(ms * rate / 1000); wet[d:, c] += (-1) ** (i // 2) * np.exp(-ms / 45) * s[:n - d]
    wet *= 10 ** (wet_db / 20) * np.linalg.norm(y) / (np.sqrt(np.mean(np.sum(wet ** 2, axis=0))) + 1e-9)
    out = y[:, None] + wet; a, b = int(.004 * rate), int(.03 * rate)
    out[:a] *= np.linspace(0, 1, a)[:, None]; out[-b:] *= np.linspace(1, 0, b)[:, None]
    return out * min(1.0, .89 / (np.abs(out).max() + 1e-9))  # last guard: -1 dBFS


def speak(voice, text):
    """One part of an answer. The voice is a mix of a British voice and a deep one, with British sounds. It is not the voice of a real person."""
    lewis, onyx = voice.get_voice_style('bm_lewis'), voice.get_voice_style('am_onyx')
    style = .6 * lewis + .4 * onyx  # the first half is the colour of the voice
    style[..., 128:] = .8 * lewis[..., 128:] + .2 * onyx[..., 128:]  # the second half is melody and timing, and the deep voice makes them flat
    text = ' '.join(text.split())
    short = re.match(r'(?!(?:Mr|Mrs|Ms|Dr|St|Prof)\.)(.{1,9}?[.!?…])\s+(.+)', text)  # "Yes. It merged." has no pause in one call
    parts = short.groups() if short else (text,)
    with ThreadPoolExecutor(2) as pool:  # at the same time, so the second call costs little time
        sound = list(pool.map(lambda p: voice.create(p, voice=style, speed=1.0 if len(p) < 10 else SPEED, lang='en-gb'), parts))
    rate, out = sound[0][1], []
    for x, _ in sound:
        fade = np.minimum(1, np.minimum(np.arange(len(x)), np.arange(len(x))[::-1]) / (.005 * rate)); out += [x * fade, np.zeros(int(.23 * rate))]
    x, n = np.concatenate(out[:-1]), 2 ** (DOWN / 12)
    x = np.interp(np.arange(0, len(x) * n) / n, np.arange(len(x)), x)
    return np.concatenate([polish(x, rate), np.zeros((int(PAUSE * rate), 2))]), rate


if __name__ == '__main__':
    home = os.path.dirname(os.path.dirname(os.path.dirname(sys.executable)))
    voice = Kokoro(home + '/kokoro.onnx', home + '/voices.bin')
    print('ready', flush=True)
    for line in sys.stdin:
        try:
            q = json.loads(line)
            sound, rate = speak(voice, q['text'])
            f = io.BytesIO()
            soundfile.write(f, sound, rate, format='WAV', subtype='PCM_16')
            out = dict(sound=base64.b64encode(f.getvalue()).decode())
        except Exception as e:
            out = dict(error=repr(e))
        print(json.dumps(out), flush=True)
