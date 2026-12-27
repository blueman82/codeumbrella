"""The ears of Jarvis: Whisper. One JSON line in: `path` of a WAV file with 16,000 samples a second, and `hint`. One JSON line out: `text`."""
import json, sys, wave
import numpy, torch, whisper

torch.set_num_threads(6)
model = whisper.load_model('small.en')
print('ready', flush=True)
for line in sys.stdin:
    try:
        q = json.loads(line)
        with wave.open(q['path']) as w:
            sound = numpy.frombuffer(w.readframes(w.getnframes()), numpy.int16).astype(numpy.float32) / 32768
        r = model.transcribe(sound, language='en', fp16=False, temperature=0, condition_on_previous_text=False, initial_prompt=q['hint'])
        # Whisper invents words in a quiet sound. It is not sure of them, so they go away.
        out = dict(text=' '.join(s['text'].strip() for s in r['segments'] if s['compression_ratio'] < 2.4 and not (s['no_speech_prob'] > .6 and s['avg_logprob'] < -.8)))
    except Exception as e:
        out = dict(error=repr(e))
    print(json.dumps(out), flush=True)
