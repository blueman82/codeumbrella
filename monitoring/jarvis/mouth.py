"""The mouth of Jarvis: Kokoro, a British voice. One JSON line in: `text`, and the `path` of the WAV file to write. One JSON line out."""
import json, os, sys
import soundfile
from kokoro_onnx import Kokoro

home = os.path.dirname(os.path.dirname(os.path.dirname(sys.executable)))
voice = Kokoro(home + '/kokoro.onnx', home + '/voices.bin')
print('ready', flush=True)
for line in sys.stdin:
    try:
        q = json.loads(line)
        sound, rate = voice.create(q['text'], voice='bm_george', speed=1.05, lang='en-gb')
        soundfile.write(q['path'], sound, rate, subtype='PCM_16')
        out = dict(ok=True)
    except Exception as e:
        out = dict(error=repr(e))
    print(json.dumps(out), flush=True)
