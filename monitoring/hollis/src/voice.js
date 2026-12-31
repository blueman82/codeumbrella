// The mind, the mouth and the ears of Hollis, from the side of the page.
export const V = { state: 'off', level: 0, mic: 0, muted: false, open: false, heard: '', ac: null, on: {} }; // state: off, listens, hears, thinks, speaks
const set = s => { V.state = s; V.on.state?.(s); }, wait = t => new Promise(r => setTimeout(r, t));
// The key of the person signs each request, and never goes out. The browser keeps it so that no page can read it.
// macOS holds the address while Hollis starts again. After `switch off`, a different program can get the address, but the key is then of no use.
let key = null, boot = document.querySelector('meta[name=boot]')?.content || ''; const bytes = s => new TextEncoder().encode(s), hex = b => [...new Uint8Array(b)].map(x => x.toString(16).padStart(2, '0')).join('');
const store = (mode, f) => new Promise((good, bad) => { const o = indexedDB.open('hollis', 1); o.onupgradeneeded = () => o.result.createObjectStore('keys'); o.onerror = bad; o.onsuccess = () => { const r = f(o.result.transaction('keys', mode).objectStore('keys')); r.onsuccess = () => good(r.result); r.onerror = bad; }; });
// On the phone, the page makes its own pair of keys. No page can read the secret half, and it never goes out. It signs the word of this start, and so the phone gets the key of this start with no new code.
export const away = location.hostname !== '127.0.0.1';
async function enter(body) { const p = await fetch('pair', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }).catch(() => null); if (!p?.ok) return false; key = await crypto.subtle.importKey('raw', bytes((await p.json()).key), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']); return true; }
const b64 = b => btoa(String.fromCharCode(...new Uint8Array(b))), EC = { name: 'ECDSA', namedCurve: 'P-256', hash: 'SHA-256' };
async function returns() { const own = await store('readonly', s => s.get('phone')).catch(() => null); return !!own && enter({ sign: b64(await crypto.subtle.sign(EC, own, bytes(`phone\n${boot}`))) }); }
export async function join(code) { const pair = await crypto.subtle.generateKey(EC, false, ['sign', 'verify']); if (!await enter({ code, public: b64(await crypto.subtle.exportKey('spki', pair.publicKey)) })) return false; await store('readwrite', s => s.put(pair.privateKey, 'phone')); return true; }
// Face ID (a passkey). It ends a pause, and it lets the phone in if Safari erased its pair of keys. Its signature has the new public half in it, so nobody can put a different phone in its place.
const [state, face, question] = (document.querySelector('meta[name=door]')?.content || 'open - ').split(' '), url = b => b64(b).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, ''), raw = s => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), c => c.charCodeAt(0));
export const door = { state, face: face !== '-', at: Date.now() };
async function signs(id, challenge) { const r = (await navigator.credentials.get({ publicKey: { rpId: location.hostname, challenge, allowCredentials: [{ type: 'public-key', id: raw(id) }], userVerification: 'required' } })).response; return { client: url(r.clientDataJSON), about: url(r.authenticatorData), sign: url(r.signature) }; }
// All that takes time comes before the tap: Safari wants Face ID to start directly from it.
export async function faceDoor() {
  const pair = await crypto.subtle.generateKey(EC, false, ['sign', 'verify']), half = new Uint8Array(await crypto.subtle.exportKey('spki', pair.publicKey)), asked = raw(question), bound = await crypto.subtle.digest('SHA-256', new Uint8Array([...asked, ...half])), push = await navigator.serviceWorker?.getRegistration().then(r => r?.pushManager?.getSubscription()).then(s => s?.endpoint).catch(() => ''); // the address for its messages
  return async () => { if (!await enter({ question, public: b64(half), push, ...await signs(face, bound) })) return false; await store('readwrite', s => s.put(pair.privateKey, 'phone')); return true; };
}
let made = null; // after an error in the test, the next tap does only the test
export async function setFace() {
  if (!made) { const c = await navigator.credentials.create({ publicKey: { rp: { id: location.hostname, name: 'Hollis' }, user: { id: bytes('hollis'), name: 'Hollis', displayName: 'Hollis' }, challenge: crypto.getRandomValues(new Uint8Array(32)), pubKeyCredParams: [{ type: 'public-key', alg: -7 }], authenticatorSelection: { residentKey: 'required', requireResidentKey: true, userVerification: 'required' }, attestation: 'none' } }); made = { id: c.id, face: url(c.response.getPublicKey()) }; }
  const test = crypto.getRandomValues(new Uint8Array(32)), p = await post('face', { ...made, question: url(test), ...await signs(made.id, test) }); return p.ok && (await p.json()).good;
}
export async function call(path, o = {}, again = true) {
  const body = o.body == null ? new Uint8Array() : typeof o.body === 'string' ? bytes(o.body) : new Uint8Array(o.body), nonce = crypto.randomUUID(), at = Math.floor(Date.now() / 1000);
  const digest = hex(await crypto.subtle.digest('SHA-256', body)), sign = key ? hex(await crypto.subtle.sign('HMAC', key, bytes([boot, o.method || 'GET', '/' + path, at, nonce, digest].join('\n')))) : '';
  const p = await fetch(path, { ...o, headers: { ...o.headers, 'X-Hollis-Sign': `${at} ${nonce} ${sign}`, 'X-Hollis-Body': digest, 'X-Hollis-Page': page + (performance.now() - touched < 5000 ? ' touch' : '') } }), now = p.headers.get('X-Hollis-Boot'); if (p.status === 401 && away && again) { boot = now || boot; return await returns() ? call(path, o, false) : p; } if (p.status === 401 && key && now && now !== boot && again) { boot = now; return call(path, o, false); } return p;
}
export const post = (path, body, more = {}) => call(path, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body), ...more });
// The code after # in the address gives the key one time.
export async function pair() { let called = false; if (away) return called; key = await store('readonly', s => s.get('key')).catch(() => null) || null; const code = location.hash.slice(1); if (!code) return called; history.replaceState(null, '', location.pathname); const p = await post('pair', { code }); if (p.ok) { const got = await p.json(); called = got.called; key = await crypto.subtle.importKey('raw', bytes(got.key), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']); await store('readwrite', s => s.put(key, 'key')).catch(() => {}); } return called; }

// More than one page can be open, for example on the computer and on the phone. Only the page that the person touched last speaks and listens. The server tells which one. A voice is no touch, because each open page hears it. A page that sleeps has the name `-`.
let page = '-', touched = -1e9; export const touch = () => { touched = performance.now(); if (V.other !== false && page !== '-') { V.other = false; call('data.json').catch(() => {}); } }, begin = () => { page = crypto.randomUUID(); touch(); }; // the request tells the server at once
export function speaker(mine, sent) { if (page === '-' || sent < touched || V.other === !mine) return; V.other = !mine; if (V.other) { stop(); if (V.open) closeEars(); } }

// ---------- sound
let meter = null, hum = null, turn = 0, stopNow = null, cut = null; const bars = new Uint8Array(256);
export function wakeSound() {
  if (V.ac) return; const ac = V.ac = new AudioContext(); meter = ac.createAnalyser(); meter.fftSize = 512; meter.connect(ac.destination);
  hum = ac.createGain(); hum.gain.value = .01; hum.connect(ac.destination); [55, 82.6, 110.4].forEach(f => { const o = ac.createOscillator(); o.frequency.value = f; o.connect(hum); o.start(); });
}
export const tone = (f, g, d, type = 'sine', to = f) => { const ac = V.ac; if (!ac || V.muted || V.open) return; const o = ac.createOscillator(), v = ac.createGain(), t = ac.currentTime; o.type = type; o.frequency.setValueAtTime(f, t); o.frequency.exponentialRampToValueAtTime(to, t + d); v.gain.setValueAtTime(g, t); v.gain.exponentialRampToValueAtTime(.0001, t + d); o.connect(v).connect(ac.destination); o.start(); o.stop(t + d); };
export const blip = (f, g) => tone(f, g, .07), whoosh = () => { tone(180, .05, .5, 'triangle', 620); tone(900, .015, .35, 'sine', 2100); };
export function mute(m) { V.muted = m; if (m) stop(); quiet(); }
const quiet = () => { if (hum) hum.gain.value = V.muted || V.open ? 0 : .01; };
export function level() { if (V.state !== 'speaks' || !meter) return 0; meter.getByteTimeDomainData(bars); let s = 0; for (const b of bars) s += (b - 128) ** 2; return Math.min(1, Math.sqrt(s / bars.length) / 34); }

// ---------- the mouth
async function sound(text) { try { if (V.muted || V.other || !V.ac || !V.on.mouth?.()) return null; const p = await post('say', { text }); return p.ok ? await V.ac.decodeAudioData(await p.arrayBuffer()) : null; } catch { return null; } }
function play(buffer, text, id, from) {
  return new Promise(done => {
    let over = false; const end = () => { if (over) return; over = true; stopNow = null; done(); }, follow = (now, all) => V.on.word?.(from + Math.round(text.length * Math.min(1, now / all)));
    if (buffer) { const s = V.ac.createBufferSource(), t0 = V.ac.currentTime; s.buffer = buffer; s.connect(meter); s.onended = end; s.start(); stopNow = () => { s.onended = null; s.stop(); end(); }; const tick = () => { if (id === turn && stopNow) { follow(V.ac.currentTime - t0, buffer.duration); setTimeout(tick, 60); } }; tick(); return; }
    if (V.muted || V.other || !window.speechSynthesis) { V.on.word?.(1e9); return done(); } // the voice of the computer, if Kokoro is not there
    const u = new SpeechSynthesisUtterance(text), v = speechSynthesis.getVoices(); u.voice = v.find(v => /^Daniel/.test(v.name)) || v.find(v => v.lang === 'en-GB') || null; u.lang = 'en-GB'; let begun = false; u.onstart = () => { begun = true; }; u.onboundary = e => V.on.word?.(from + e.charIndex + 1); u.onend = u.onerror = end; stopNow = () => { speechSynthesis.cancel(); end(); }; speechSynthesis.speak(u); setTimeout(() => { if (!begun && !over) stopNow(); }, 1500); // a late start must not speak over the next sentence
  });
}

// HUSH: the words before it are not important now, so the voice goes on with the words after it.
const HUSH = Symbol('hush'); let skip = 0;
const means = x => x ? `It ${x.does[0].toLowerCase()}${x.does.slice(1)} ${x.undo}\n` : 'I cannot tell what it does.\n';
// Speaks a text, or a text that still comes. The first sentence starts when it is complete, but a very short one waits for the next. The other ones go together, so that the melody of the voice goes on, and they wait at most 300 ms for more.
async function speak(parts, id) {
  let all = '', left = '', from = 0; skip = 0; let chain = Promise.resolve(); const line = (t, b = sound(t.trim())) => { const at = from; from += t.length; chain = chain.then(async () => { const x = await b; if (id !== turn || at < skip) return; if (V.state !== 'speaks') set('speaks'); await play(x, t, id, at); if (id === turn) { V.on.word?.(at + t.length); V.heard = all.slice(0, at + t.length); } }); };
  let group = '', soon = 0; const flush = () => { clearTimeout(soon); if (group) line(group); group = ''; }, add = t => { group += t; if (group.length > (from ? 260 : 40)) return flush(); clearTimeout(soon); soon = setTimeout(flush, 300); };
  for await (const p of parts) { if (id !== turn) return clearTimeout(soon); if (p === HUSH) { flush(); from += left.length; left = ''; skip = all.length; stopNow?.(); continue; } if (p.whole) { flush(); all += p.whole; V.on.text?.(all); line(p.whole, p.b); continue; } all += p; left += p; V.on.text?.(all); let m; while ((m = left.match(/^[\s\S]*?[.!?](?:\s+(?=\S)|\s*\n$)/))) { add(m[0]); left = left.slice(m[0].length); } }
  if (left.trim()) group += left; flush(); await chain; return all;
}
export function stop() { turn++; cut?.abort(); cut = null; stopNow?.(); if (V.state === 'speaks' || V.state === 'thinks') set(V.open ? 'listens' : 'off'); V.on.word?.(1e9); }

// ---------- the mind
let unheard = null; // the words that the person heard before a stop, and if they are about files
// The page works before a question goes out. The answer tells if the person stopped it, or began something new.
export function starts() { stop(); const id = turn; set('thinks'); return () => id === turn; }
async function* lines(p) { const r = p.body.getReader(), d = new TextDecoder(); let s = ''; for (;;) { const { done, value } = await r.read(); s += d.decode(value, { stream: !done }); const a = s.split('\n'); s = a.pop(); for (const l of a) if (l) yield JSON.parse(l); if (done) return; } }
// Gives a question or an event to the AI. `plain` is a line of facts for the moment when the AI does not answer.
export async function ask(q, plain, wait_ = 35000) {
  stop(); const id = turn, ctl = cut = new AbortController(), late = setTimeout(() => ctl.abort(), wait_); set('thinks'); V.on.text?.(''); let eyes = null;
  const parts = async function* () {
    let any = false;
    try { const p = await post(q.files ? 'show' : 'ask', { ...q, ...unheard }, { signal: ctl.signal }); if (p.status === 401) V.on.locked?.(); if (!p.ok) throw 0; if (q.files) V.on.took?.(); for await (const x of lines(p)) { clearTimeout(late); if ('eyes' in x) eyes = x.eyes; if (x.looks && id === turn) V.on.looks?.(x.looks); if (x.looks && any) yield ' '; if ('permit' in x && id === turn) { any = true; yield HUSH; if (x.permit) { // the voice is made first, and then the window opens with its first word
      const whole = 'I need your permission. ' + ('explain' in x ? means(x.explain) : ''), b = sound(whole), t = performance.now(); await Promise.race([b, new Promise(r => setTimeout(r, 2500))]); if (id !== turn) return; x.permit.seconds -= (performance.now() - t) / 1000; V.on.permit?.(x.permit); if ('explain' in x) V.on.explain?.(x.explain); yield { whole, b };
    } else V.on.permit?.(null, x.late); } else if ('explain' in x && id === turn) { V.on.explain?.(x.explain); yield means(x.explain); } if (x.card && id === turn) V.on.card?.(x.card); if (x.recall && id === turn) V.on.recall?.(x.recall); if (x.screen && id === turn) V.on.screen?.(x.screen); if (x.say) { any = true; yield x.say; } } if (!any) throw 0; unheard = null; }
    catch { clearTimeout(late); if (!any && id === turn && q.files) V.on.failed?.(); if (!any && id === turn && plain) yield plain; }
    finally { if (id === turn) V.on.permit?.(null); }
  };
  V.heard = ''; const all = await speak(parts(), id); if (id !== turn) { unheard = { stopped: V.heard, eyes }; return; } cut = null; if (V.state !== 'off') set(V.open ? 'listens' : 'off'); return all;
}
export async function say(text) { stop(); const id = turn; await speak((async function* () { yield text; })(), id); if (id === turn) set(V.open ? 'listens' : 'off'); }
// Gets the words for an event before they are necessary.
export async function prepare(q) { try { const p = await post('ask', q); if (!p.ok) return ''; let s = ''; for await (const x of lines(p)) s = x.looks ? '' : s + (x.say || ''); // after `looks` the answer starts again
    return s.trim(); } catch { return ''; } }
export const warm = () => post('warm', {}).catch(() => {});

// ---------- the ears: they open with one press, and hear when you start and when you stop
let mic = null, quietSince = 0;
export const wav = a => { const b = new ArrayBuffer(44 + a.length * 2), d = new DataView(b), s = (o, t) => [...t].forEach((c, k) => d.setUint8(o + k, c.charCodeAt(0))); s(0, 'RIFF'); d.setUint32(4, 36 + a.length * 2, true); s(8, 'WAVEfmt '); d.setUint32(16, 16, true); d.setUint16(20, 1, true); d.setUint16(22, 1, true); d.setUint32(24, 16000, true); d.setUint32(28, 32000, true); d.setUint16(32, 2, true); d.setUint16(34, 16, true); s(36, 'data'); d.setUint32(40, a.length * 2, true); a.forEach((x, k) => d.setInt16(44 + k * 2, Math.max(-1, Math.min(1, x)) * 32767, true)); return b; };
function slower(frames, rate) { const n = frames.reduce((s, f) => s + f.length, 0), a = new Float32Array(n); let o = 0; frames.forEach(f => { a.set(f, o); o += f.length; }); const step = rate / 16000, out = new Float32Array(Math.floor(n / step)); for (let k = 0; k < out.length; k++) { let s = 0, c = 0; for (let j = Math.floor(k * step); j < Math.min(n, Math.floor((k + 1) * step)); j++) { s += a[j]; c++; } out[k] = c ? s / c : 0; } return out; }
const microphone = () => navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } });
// Cuts the sound of the microphone into the parts where somebody talks. `deaf` stops it for a time. `pause` is the silence in milliseconds that ends a part. A part has 90 seconds at the maximum, because `/hear` takes 3 MB.
export async function cutter(ac, stream, { deaf, begins, idle, got, pause }) {
  await ac.resume(); const code = URL.createObjectURL(new Blob(["registerProcessor('ear',class extends AudioWorkletProcessor{process(i){if(i[0][0])this.port.postMessage(i[0][0].slice());return true}})"], { type: 'text/javascript' })); if (!ac.ear) { await ac.audioWorklet.addModule(code); ac.ear = true; } URL.revokeObjectURL(code);
  const src = ac.createMediaStreamSource(stream), node = new AudioWorkletNode(ac, 'ear'); src.connect(node); let floor = -60, loud = 0, soft = 0, before = [], take = null, ms = 128 / ac.sampleRate * 1000, acc = 0, sum = 0, n = 0; quietSince = performance.now();
  node.port.onmessage = ({ data }) => {
    if (deaf()) { take = null; before = []; loud = 0; quietSince = performance.now(); V.mic = 0; return; }
    for (const x of data) sum += x * x; n += data.length; acc += ms; (take || before).push(data); if (!take && before.length * ms > 450) before.shift(); if (acc < 20) return;
    const db = 10 * Math.log10(sum / n + 1e-9); sum = n = 0; const talk = db > Math.max(floor + 10, -52); V.mic = Math.max(0, Math.min(1, (db + 55) / 40)); if (!talk) floor += (db - floor) * .03; if (!take) { loud = talk ? loud + acc : Math.max(0, loud - acc); if (loud > 140) { take = before; before = []; soft = 0; begins(); } else if (performance.now() - quietSince > 12000) idle(); }
    else { soft = talk ? 0 : soft + acc; if (soft > pause || take.length * ms > 90000) { const a = slower(take, ac.sampleRate); take = null; loud = 0; quietSince = performance.now(); got(a); } } acc = 0;
  };
  return { stream, end() { stream.getTracks().forEach(t => t.stop()); src.disconnect(); node.port.onmessage = null; node.disconnect(); V.mic = 0; } };
}
export async function openEars() {
  if (V.open) return closeEars(); wakeSound(); stop(); V.open = true; let stream;
  try { stream = await microphone(); } catch (e) { V.open = false; return V.on.trouble?.(e.name === 'NotAllowedError' ? 'The browser blocks the microphone for this page. Allow it beside the address, and press again.' : 'I find no microphone. You can type to me.'); }
  if (!V.open) return stream.getTracks().forEach(t => t.stop()); // pressed again before the browser gave an answer
  quiet(); mic = await cutter(V.ac, stream, { deaf: () => V.state !== 'listens' && V.state !== 'hears', begins: () => set('hears'), idle: closeEars, got, pause: 2000 }); set('listens'); // deaf while Hollis thinks or speaks
}
async function got(a) { set('thinks'); const id = turn; try { const p = await call('hear', { method: 'POST', headers: { 'Content-Type': 'audio/wav' }, body: wav(a) }); if (!p.ok) throw 0; const { text } = await p.json(); if (id !== turn) return; if (/[a-z]{2}/i.test(text)) V.on.heard?.(text); else set(V.open ? 'listens' : 'off'); } catch { if (id === turn) { set(V.open ? 'listens' : 'off'); V.on.trouble?.('I could not hear that. My ears gave an error.'); } } }
export function closeEars() { mic?.end(); mic = null; V.open = false; V.mic = 0; quiet(); if (V.state === 'listens' || V.state === 'hears') set('off'); V.on.state?.(V.state); }

// ---------- the wake words: the page listens for its name while it sleeps, only while the person can see it. The ears on this computer read each short sound, and nothing else gets it.
let word = null, calls = 0;
export const deafen = () => { calls++; word?.end(); word?.ac.close(); word = null; };
// `tell` gets the state: listens, thinks, hears (a sound comes, only the light changes), blocked and none (no microphone), open (a different tab has him), bad (the ears failed), click (it gives no sound). `woke` comes one time, and at once with `now`.
export async function listenForName(tell, woke, now) {
  deafen(); const id = calls; let stream, busy = false;
  // A browser gives sound to a page with no click only while its microphone is open.
  const wakes = async () => { if (key) { wakeSound(); await Promise.race([V.ac.resume(), wait(600)]); if (V.ac.state !== 'running') return tell('click'); } deafen(); woke(); };
  try { stream = await microphone(); } catch (e) { if (id === calls) tell(e.name === 'NotAllowedError' ? 'blocked' : 'none'); return; }
  if (id !== calls) return stream.getTracks().forEach(t => t.stop());
  if (now) { word = { ac: { close() { } }, end: () => stream.getTracks().forEach(t => t.stop()) }; return wakes(); }
  const ac = new AudioContext(), send = a => call('wake', { method: 'POST', headers: { 'Content-Type': 'audio/wav' }, body: wav(a) }).then(p => p.status, () => 0), first = send(new Float32Array(1600)); // the first sound is empty: it starts the ears
  const got = async a => { busy = true; await first; const x = a.slice(0, 5 * 16000); let s = await send(x); if (s === 429) { await wait(700); s = await send(x); } busy = false; if (id !== calls) return; if (s === 200) wakes(); else tell(s === 409 ? 'open' : s === 204 || s === 400 || s === 429 ? 'listens' : 'bad'); };
  const w = await cutter(ac, stream, { deaf: () => busy, begins() { tell('hears'); }, idle() { }, got, pause: 850 }); if (id !== calls) { w.end(); return ac.close(); }
  word = { ac, end: w.end }; tell('listens');
}
