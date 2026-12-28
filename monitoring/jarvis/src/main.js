// The page of Jarvis: the facts, the panels, the views and the touch.
import { THREE, TAU, U, clamp, canvas, renderer, cam, composer, bloom, lens, root, orb, ear, shells, floor, hologram, memory, MEMORY, circle, strokes, free } from './stage.js';
import * as Drum from './drum.js';
import { V, call, post, pair, ask, say, stop, prepare, warm, openEars, closeEars, wakeSound, mute, level, tone, blip, whoosh } from './voice.js';

const $ = s => document.querySelector(s), el = (t, c, x) => { const e = document.createElement(t); if (c) e.className = c; if (x != null) e.textContent = x; return e; };
const hm = t => new Date(t).toTimeString().slice(0, 5), many = (n, w) => `${n.toLocaleString('en')} ${w}${n === 1 ? '' : 's'}`, usd = n => '$' + (n >= 100 ? Math.round(n).toLocaleString('en') : n.toFixed(2)), low = s => s[0].toLowerCase() + s.slice(1), up1 = s => s[0].toUpperCase() + s.slice(1);
const dur = t => { t = Math.max(0, t); const m = Math.round(t / 6e4); return t < 1000 ? 'under 1 s' : t < 6e4 ? `${Math.round(t / 1000)} s` : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60 ? m % 60 + ' min' : ''}`.trim(); };
const still = matchMedia('(prefers-reduced-motion:reduce)').matches, HUE = ['#7fd8ff', '#5ef0d0', '#a9b8ff', '#8effa8', '#d6a8ff', '#f3a6d0', '#c6e86e', '#9fc3d8'];
const COLOUR = { read: '#5fc9ff', change: '#ffd27a', test: '#a892ff', words: '#a892ff', run: '#5ef0c0', say: '#fff1d0', think: '#86a8ea' };
const why = i => i.cut ? 'It was stopped before it finished' : i.kind === 'gate' ? 'The answer was no' : i.late ? 'It ran out of time' : i.step === 'take_master' ? 'Another change touched the same files' : i.step === 'size_check' ? 'Over the size limit' : i.step.startsWith('ste_check') ? 'The wording failed its check' : i.step === 'test_before' ? 'The starting code failed its tests' : i.job === 'check' ? 'It found problems' : 'It ended badly';
const question = i => i.step === 'approval' ? 'Merge this change?' : i.step === 'look_at_tests' ? 'Are the tests right?' : up1(i.name.replace(/^Question: /, '').replace(/\??$/, '?'));

// ---------- the facts
await pair().catch(() => {}); const first = await call('data.json').catch(() => null); let D = first?.ok ? await first.json().catch(() => null) : null;
const SIGN = '<b>I need one sign that it is you</b><span>I act only for you, and I ask one time after each start. Open a terminal in the codeumbrella folder, and type:<br><br><code>python3 monitoring/jarvis/server.py --open</code></span>'; V.on.locked = () => { $('#wake').innerHTML = SIGN; $('#wake').classList.remove('off'); document.body.classList.add('sleep'); setInterval(async () => { await pair(); if ((await call('data.json').catch(() => null))?.ok) location.reload(); }, 4000); V.on.locked = null; };
if (!D) { if (first?.status === 401) V.on.locked(); else $('#wake').innerHTML = '<b>Jarvis is off</b><span>Start his server, and load this page again.</span>'; throw new Error('no data'); }
let at = null, R = [], T0 = 0, T1 = 1, rings = [], bodies = [], fresh = true, playing = false, lost = 0;
let view = { page: 'home', task: null, item: null, project: null, old: null };
const now = () => at ?? Date.now(), rel = t => (t - T0) / 1000, byId = new Map(), SWEEP = TAU * .93, HEAD = TAU * .21; // each ring ends at one shared line: now
const ang = t => HEAD - clamp((T1 - t) / (T1 - T0), 0, 1) * SWEEP;
function model() {
  T1 = Date.now(); T0 = Math.max(Math.min(T1 - 36e5, ...D.runs.map(r => r.items[0].start)), T1 - 14 * 36e5) - 6e4; byId.clear();
  R = D.runs.map(r => { const run = { ...r }; run.items = r.items.map((i, k) => { const q = { ...i, k, run, stop: i.end || T1 }; byId.set(i.id, q); return q; }); run.open = ['Done', 'Stopped'].includes(r.status) ? null : run.items.filter(i => !i.end).at(-1) || null; run.bad = run.items.filter(i => i.bad); return run; });
  [...R].sort((a, b) => a.began - b.began).forEach((r, k) => { r.hue = HUE[k % HUE.length]; }); const rank = r => !r.open ? 2 : r.open.kind === 'gate' ? 0 : 1; R.sort((a, b) => rank(a) - rank(b) || b.began - a.began);
}
function buildRings() {
  const old = new Map(rings.map(r => [r.run.id, r])), n = R.length, gap = Math.min(.95, 3.7 / Math.max(1, n - 1)), z = gap / 1.02;
  const next = R.map((run, k) => {
    const g = new THREE.Group(), rad = 5.35 + k * gap, L = [], hue = run.hue, lanes = []; g.rotation.order = 'YXZ';
    run.items.forEach(i => {
      let l = lanes.findIndex(e => e <= i.start + 1500); if (l < 0) l = lanes.length; lanes[l] = i.stop; i.lane = Math.min(l, 4); const a0 = ang(i.start), a1 = Math.max(ang(i.stop), a0 + .008), r0 = rad + i.lane * .1 * z, gate = i.kind === 'gate';
      L.push({ i, a0: a0 + .001, a1: a1 - .001, r0, r1: r0 + (gate ? .16 : .085) * z, h: gate ? .16 : i.bad ? .2 : .1, n: (i.stop - i.start) / 15000, t0: rel(i.start), t1: i.end ? rel(i.end) : 1e9, c: i.bad ? '#ff3d55' : gate ? '#ffa62b' : hue, b: gate ? .55 : .8 });
      (i.acts || []).forEach(a => { const s = clamp(a[0], i.start, i.stop), e = clamp(a[1] || i.stop, s, i.stop), len = (e - s) / 1000, q = ang(s), talk = a[2] === 'say'; L.push({ i, a0: q, a1: Math.max(ang(e), q + .0022), r0: rad - (.09 + (talk ? .5 : .1 + .11 * Math.log10(1 + len))) * z, r1: rad - (talk ? .43 : .06) * z, h: .02, t0: rel(a[0]), t1: a[1] ? rel(a[1]) : i.end ? rel(i.end) : 1e9, c: a[5] ? '#ff3d55' : COLOUR[a[2]], b: .5 }); });
    });
    const mesh = hologram(L), deco = new THREE.Group(), p = []; g.add(mesh, deco); deco.add(circle(rad - .62 * z, hue, .22, 0, ang(T0), HEAD), circle(rad - .05 * z, hue, .5, 0, ang(T0), HEAD), circle(rad + .72 * z, hue, .13, 0, ang(T0), HEAD));
    for (let t = Math.ceil(T0 / 3e5) * 3e5; t < T1; t += 3e5) { const a = ang(t), q = rad + .72 * z, f = q + (t % 36e5 ? .08 : .22) * z; p.push(new THREE.Vector3(Math.sin(a) * q, Math.cos(a) * q, 0), new THREE.Vector3(Math.sin(a) * f, Math.cos(a) * f, 0)); } deco.add(strokes(p, hue, .45));
    root.add(g); const o = old.get(run.id); if (o) { g.quaternion.copy(o.g.quaternion); g.position.copy(o.g.position); g.scale.copy(o.g.scale); }
    return { run, g, mesh, deco, rad, z, tilt: [.05, -.05, .07, -.06, .03, -.03, .06, -.07][k % 8], roll: [.02, .05, -.04, -.02, .04, -.05, .03, 0][k % 8], dim: o?.dim ?? 1, in: o ? o.in : 0, delay: k * .22 };
  }); rings.forEach(r => free(r.g)); rings = next;
}
// The path of one task: its steps from the first to the last, as walls of light round the brain. A higher wall cost more. The newest step is in front.
let path = null; const PATH = 6.1, shownRun = () => Drum.drum ? null : view.task || view.item?.run || view.old;
function buildPath() {
  const r = shownRun(), live = r && !r.status.match(/Done|Stopped/), key = r ? `${r.id} ${r.items.length} ${live ? T1 : ''}` : ''; if (key === (path?.key || '')) return; const was = path?.id === r?.id ? path : null; if (path) free(path.g); path = null; if (!r || !r.items.length) return;
  // Steps that work at the same time stand one behind the other. The root of the time makes a short step visible also.
  const slots = []; r.items.forEach(i => { const s = slots.at(-1), end = i.stop || i.end || T1; if (s && i.start < s.end - 1500) { s.l.push(i); s.end = Math.max(s.end, end); } else slots.push({ l: [i], start: i.start, end }); });
  slots.forEach(s => { s.w = Math.sqrt(clamp((s.end - s.start) / 1000, 4, s.l[0].kind === 'gate' ? 400 : 1e9)); }); // a long wait for an answer does not fill the ring
  const sum = slots.reduce((n, s) => n + s.w, 0), round = TAU * .94, L = [], P = [], hue = r.hue || '#7fd8ff'; let a = Math.PI + .12 - round;
  slots.forEach(s => { const w = s.w / sum * round, lanes = []; s.l.forEach(i => { let l = lanes.findIndex(e => e <= i.start + 1500); if (l < 0) l = lanes.length; const end = i.stop || i.end || T1; lanes[l] = end; l = Math.min(l, 5); const q = t => a + (t - s.start) / Math.max(1, s.end - s.start) * w, gap = Math.min(.012, w * .12), a0 = q(i.start) + gap, a1 = Math.max(q(end) - gap, a0 + .008), r0 = PATH + l * .34, h = Math.min(2.1, .3 + .62 * Math.sqrt(i.dollars || 0) + (i.kind === 'gate' ? .5 : 0));
    P.push({ i, a: (a0 + a1) / 2, a0, a1, r: r0 + .13, h }); L.push({ i, a0, a1, r0, r1: r0 + .26, z: h / 2, h, n: (end - i.start) / 30000, t0: rel(i.start), t1: i.end ? rel(i.end) : 1e9, c: i.bad ? '#ff3d55' : i.kind === 'gate' ? '#ffa62b' : ['check', 'attack'].includes(i.job) ? '#a892ff' : hue, b: i.bad ? .75 : .36 });
    // What the worker did, on the floor before its wall.
    (i.acts || []).forEach(x => { const b0 = clamp(q(x[0]), a0, a1), b1 = clamp(q(x[1] || end), b0, a1); L.push({ i, a0: b0, a1: Math.max(b1, b0 + .004), r0: PATH - .5, r1: PATH - .16, z: .03, h: .05, t0: rel(x[0]), t1: rel(x[1] || end), c: x[5] ? '#ff3d55' : COLOUR[x[2]], b: .3 }); }); }); a += w; });
  const g = new THREE.Group(), m = hologram(L), deco = new THREE.Group(), from = P[0].a0, to = Math.max(...P.map(p => p.a1)); m.rotation.x = deco.rotation.x = -Math.PI / 2; g.add(m, deco); [[PATH - .6, .35], [PATH - .08, .5], [PATH + 2.1, .2]].forEach(([q, b]) => deco.add(circle(q, hue, b, 0, from, to)));
  // The names: the newest step, the last problems, and the longest steps. A thin line goes from each wall to its name.
  const best = [P.findLast(p => !p.i.end) || P.at(-1), view.item && P.find(p => p.i.id === view.item.id), ...P.filter(p => p.i.bad).slice(-4).reverse(), ...[...P].sort((x, y) => y.a1 - y.a0 - (x.a1 - x.a0))].filter(Boolean), names = [...new Set(best)].slice(0, phone() ? 5 : 10); names.forEach(p => { p.top = p.h + .55; }); deco.add(strokes(names.flatMap(p => { const x = Math.sin(p.a) * p.r, y = Math.cos(p.a) * p.r; return [new THREE.Vector3(x, y, p.h), new THREE.Vector3(x, y, p.top)]; }), '#dff6ff', .7));
  if (view.item) { L.forEach((b, k) => { m.userData.on.array[k] = b.i.id === view.item.id ? 2 : .6; }); m.userData.on.needsUpdate = true; }
  path = { key, id: r.id, g, m, deco, P, names, in: was ? was.in : 0 }; root.add(g);
}
const pathAt = (p, v, h = p.h * .5) => path.g.localToWorld(v.set(Math.sin(p.a) * p.r, h, -Math.cos(p.a) * p.r));
// The memory: each task of each project is one point in the brain. It opens for a look at all of them.
let mem = null, memKey = '', hot = []; const OLD = new Map(), memAt = id => mem?.all.find(x => x.run[6] === id), result = r => ({ Done: 'Merged', Stopped: 'Stopped' }[r[1]] || 'At work'), date = t => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'long' });
function buildMemory() { const P = D.factory.projects, key = JSON.stringify(P.map(p => p.runs.map(r => r[1] + r[2]))); if (key === memKey || !P.length) return; memKey = key; const o = mem?.open || 0; if (mem) free(mem.g); mem = memory(P); mem.open = o; root.add(mem.g); light(); }
function light() { if (!mem) return; mem.all.forEach((x, k) => { mem.on.array[k] = hot.includes(x.run[6]) || view.old?.id === x.run[6] ? 2 : view.page === 'memory' && view.project && view.project !== x.p.name ? .16 : 1; }); mem.on.needsUpdate = true; }
// Jarvis remembers: a part of the brain and the blocks of these tasks light up, and their names come with them.
let forget = 0; const PLACE = [[.42, .5, .76], [-.55, .3, .78], [.1, -.35, .93]]; function recall(ids) { hot = ids.filter(memAt).slice(0, 3); hot.forEach((id, k) => { const v = v3.fromArray(PLACE[k]).applyAxisAngle(v3b.set(0, 1, 0), -orb.rotation.y).normalize(); U.uHot.value[k].set(v.x, v.y, v.z, U.uHot.value[k].w); }); light(); tags(); clearTimeout(forget); forget = setTimeout(() => { hot = []; light(); tags(); }, 24000); }
async function load(id, n = 0) {
  try { const p = await call('record.json?' + encodeURIComponent(id)); if (!p.ok) return; const run = await p.json(), o = OLD.get(id); if (o) { if (run.why) { o.why = run.why; if (view.old === o) panels(); } } else { run.items.forEach((i, k) => { i.k = k; i.run = run; i.stop = i.end || i.start; }); run.bad = run.items.filter(i => i.bad); OLD.set(id, run); } if (run.ended && !run.why && n < 10) setTimeout(() => load(id, n + 1), 4000); return true; } catch { }
}
async function openOld(id, item) {
  if (R.some(r => r.id === id)) return go(R.find(r => r.id === id)); const x = memAt(id); if (!x) return; if (!OLD.has(id) && !await load(id)) return V.on.trouble('I find no open record of that task.');
  view.project = x.p.name; go(null, item || null, { page: 'memory', old: OLD.get(id) });
}

// ---------- panels
// Each box closes. It comes back with the button at the top. Its name has no numbers, and each question has its own name. So a closed box never hides a new question.
const closed = new Set(), place_ = () => `${view.page}${view.task ? 'task' : view.old ? 'old' : view.project ? 'project' : ''}${view.item?.kind || ''}`;
const P = (side, title, cls = '', name = title.replace(/[\d.,:$]+/g, '')) => { const p = el('section', 'p ' + cls + (fresh ? ' in' : '')), id = `${place_()} ${name}`; if (closed.has(id)) p.hidden = true; const x = button('', () => { closed.add(id); panels(); }, 'x'); x.setAttribute('aria-label', 'Close this box'); x.title = 'Close this box'; p.append(x); p.style.animationDelay = side.children.length * .09 + 's'; if (title) p.append(el('h2', '', title)); side.append(p); return p; };
const row = (t, x, sub, right, cls, fn) => { const e = el(fn ? 'button' : 'div', 'r ' + (cls || '')), m = el('div'); m.append(x); if (sub) m.append(el('small', '', sub)); e.append(el('time', '', t), m, el('em', '', right || '')); if (fn) e.onclick = fn; return e; };
const gauge = (n, v, max, mark, right) => { const g = el('div', 'g' + (v / max > .95 ? ' hot' : mark && v > mark * 2 ? ' slow' : '')), p = el('p'); p.append(el('span', '', n), el('span', 'sub', right)); const d = el('div'), b = el('b'); b.style.width = clamp(v / max, 0, 1) * 100 + '%'; d.append(b); if (mark != null) { const i = el('i'); i.style.left = clamp(mark / max, 0, 1) * 100 + '%'; d.append(i); } g.append(p, d); return g; };
const button = (t, fn, c = 'b') => { const b = el('button', c, t); b.onclick = fn; return b; };
const doing = i => { const a = (i.acts || []).filter(a => !a[1]).at(-1), z = (i.acts || []).at(-1); return a ? `${a[3]}, ${dur(now() - a[0])}` : z ? `Thinks, ${dur(now() - z[1])}` : ''; };
const gone = r => { const q = R.find(q => q.id === r.id); return r.items.length === q.items.length && { Done: 'Merged', Stopped: 'Stopped' }[r.status] || ''; };
const purpose = r => r.purpose || r.task || 'The task gives no purpose.';
let lastSeen = '';
// The first full sentences of a text. It never stops in the middle of a sentence.
const brief = (t, n = 170) => { let out = ''; for (const x of t.match(/[^.!?\n]+(?:[.!?](?!\s|$)[^.!?\n]*)*[.!?\n]*\s*/g) || [t]) { if (out && (out + x).length > n) break; out += x; } return out.trim(); };
function feed(p, i, n) { const l = []; (i.acts || []).forEach(a => { const z = l.at(-1); if (z && z[3] === a[3] && !z[5] && !a[5] && z[1]) l[l.length - 1] = [z[0], a[1], ...a.slice(2)]; else l.push(a); }); l.slice(tall() ? -3 : -n).reverse().forEach((a, k) => { const id = i.id + a[0]; p.append(row(hm(a[0]), brief(a[3]), a[5], a[2] === 'say' ? '' : a[1] ? dur(a[1] - a[0]) : 'now', (a[5] ? 'bad' : a[2] === 'say' ? 'say' : '') + (k === 0 && id !== lastSeen && lastSeen ? ' new' : ''))); if (k === 0) lastSeen = id; }); }
// The factory as it was at the time of the slider.
function past(r) {
  const items = r.items.filter(i => i.start <= at).map(i => ({ ...i, end: i.stop <= at ? i.end || i.stop : null, stop: Math.min(i.stop, at), bad: i.bad && i.stop <= at, cause: i.stop <= at ? i.cause : '', acts: (i.acts || []).filter(a => a[0] <= at).map(a => a[1] && a[1] > at ? [a[0], null, ...a.slice(2)] : a) })), done = items.filter(i => i.end);
  const o = { ...r, items, open: items.filter(i => !i.end).at(-1), bad: items.filter(i => i.bad), total: { dollars: done.reduce((n, i) => n + (i.dollars || 0), 0), workers: items.filter(i => i.kind === 'worker').length } }; items.forEach(i => { i.run = o; }); return o;
}
// A text in plain words.
// Only the few lines that count. One press shows the rest.
let full = false; const few = (l, n) => full ? l : l.slice(0, n), more = (p, all, n, what) => { if (all > n) { const b = button(full ? 'Show less' : `Show all ${all} ${what}`, () => { full = !full; panels(); }, 'link more'); p.append(b); } };
// The reason in plain words. Until the small AI has them ready, the last bad step tells it.
function stopWhy(r) { const l = r.items.findLast(i => i.bad); return r.why || (l ? `Its last bad step was “${low(l.name.replace('?', ''))}”: ${low(why(l))}.` : 'The record holds no reason.'); }
function told(p, text, title) { const part = brief(text, 190); p.append(el('div', 'words', part)); if (part.length < text.trim().length) p.append(button('Read it all', () => page(title || p.querySelector('h2').textContent, [el('div', 'read', text.trim())]), 'link more')); }
// A large page for a long text. Nothing hides in a small box.
function page(title, parts, tools = []) { const d = $('#raw'), t = el('div', 'tools'); t.append(...tools, button('Close', () => d.close(), 'b')); const h = el('div', 'head'); h.append(el('h2', '', title), t); d.replaceChildren(h, ...parts); d.onclose = () => d.replaceChildren(); if (!d.open) d.showModal(); d.querySelector('.tree,.read')?.scrollTo(0, 0); return d; }
const usualOf = i => D.normal[i.step];
let shown = 0;
function panels() {
  shown = at; const all = R, L = $('#left'), Q = $('#right'), ys = [...document.querySelectorAll('.p .s')].map(s => s.scrollTop); L.replaceChildren(); Q.replaceChildren(); const list = at == null ? all : all.map(past).filter(r => r.items.length || view.task?.id === r.id), r = view.task && list.find(r => r.id === view.task.id), i = view.item && ((r || view.old).items.find(i => i.id === view.item.id) || view.item);
  if (view.page === 'memory' && !i) memoryPanels(L, Q); else if (i && i.kind === 'gate') gatePanels(L, Q, r || i.run, i); else if (i) workerPanels(L, Q, i); else if (r) taskPanels(L, Q, r); else homePanels(L, Q, list);
  if (fresh) $('#cols').scrollTop = 0; else [...document.querySelectorAll('.p .s')].forEach((s, k) => { s.scrollTop = ys[k] || 0; }); fresh = false; document.body.classList.toggle('home', view.page === 'home' && !view.task && !i); document.body.classList.toggle('drum', !!Drum.drum); document.body.classList.toggle('full', full); rawLink($('#left')); trail(); card(); spotlight();
}
// All questions for the person, in one box.
function waiting(S, l) {
  if (l.length === 1) { const r = l[0], p = P(S, `${r.name}: ${low(question(r.open))}`, 'ask', r.open.id); p.append(el('p', '', at == null ? `Waits for your answer for ${dur(now() - r.open.start)}.` : `It waited for an answer at ${hm(at)}.`), button('Look at it', () => go(r, r.open))); }
  else if (l.length) { const p = P(S, at == null ? `${l.length} questions wait for you` : `${l.length} questions waited`, 'ask', l.map(r => r.open.id).join()); l.forEach(r => p.append(row('', r.name, question(r.open), dur(now() - r.open.start), 'due', () => go(r, r.open)))); }
}
function homePanels(L, Q, list) {
  const wait = list.filter(r => r.open?.kind === 'gate'); waiting(L, wait); orderPanel(L);
  if (!wait.length && list.length) P(L, 'Nothing waits for you', 'calm');
  const bad = list.flatMap(r => r.bad).sort((a, c) => c.stop - a.stop).slice(0, 30); if (bad.length) { const b = P(L, 'Latest problems', 'grow'), s = el('div', 's'); few(bad, 3).forEach(q => s.append(row(hm(q.stop), q.run.name, `${q.name.replace('?', '')}. ${why(q)}`, '', 'bad', () => go(q.run, q)))); b.append(s); more(b, bad.length, 3, 'problems'); }
  const c = P(Q, `${at == null ? '' : hm(at) + ': '}${many(list.length, 'task')}, ${usd(list.reduce((s, r) => s + r.total.dollars, 0))}`, 'grow'), cs = el('div', 's'); c.append(cs); if (list.length && !phone()) c.append(el('p', 'foot', 'The last 14 hours. Each time is of the step that runs now. Red is a problem.')); if (!list.length) cs.append(el('p', 'sub', 'No task yet.'));
  list.forEach(r => { const e = el('button', 't'), h = el('b', '', r.name); e.style.setProperty('--k', r.open?.kind === 'gate' ? '#ffb54a' : r.hue); h.append(el('i', '', r.open ? dur(now() - r.open.start) : gone(r))); e.append(h, el('span', '', r.quiet && at == null ? 'Gives no sign of life' : r.open ? (r.open.kind === 'gate' ? 'Waits for your answer' : r.open.name) : gone(r) ? `At ${hm(r.items.at(-1).stop)}` : r.items.length ? 'Between two steps' : 'Not started')); e.onclick = () => go(r); e.dataset.id = r.id; cs.append(e); });
  const f = D.factory.projects, p = P(Q, 'All that I remember'); p.append(el('p', 'sub', `${many(f.length, 'project')}, ${many(f.reduce((n, p) => n + p.runs.length, 0), 'task')}, ${usd(f.reduce((n, p) => n + p.runs.reduce((m, r) => m + r[2], 0), 0))} so far.`), button('Open my memory', () => go(null, null, { page: 'memory' })));
}
function taskPanels(L, Q, r) {
  const a = P(L, r.name, 'grow'); a.append(el('p', 'sub', `${r.project}. ${usd(r.total.dollars)}. ${many(r.total.workers, 'worker')}. ${many(r.bad.length, 'problem')}.`)); const w = el('div', 's words', purpose(r)); w.style.marginTop = '8px'; a.append(w); if (r.ended) { const p = P(L, 'Why it stopped'); told(p, stopWhy(r)); if (at == null && r.status === 'Stopped') p.append(el('p', 'sub', r.items.length ? `If you start it again, it goes on at “${r.items.findLast(i => i.step !== 'inspector')?.name || r.items.at(-1).name}”.` : ''), button('Start it again', () => propose({ do: 'resume', task: r.id }))); }
  if (r.open?.kind === 'worker') { const b = P(L, r.open.name); b.append(el('p', 'sub', doing(r.open))); feed(b, r.open, 3); { const f = el('div', 'two'); f.append(button('Look inside', () => go(r, r.open))); if (at == null) f.append(button('Stop this task', () => propose({ do: 'stop', task: r.id }), 'link')); b.append(f); } } else if (r.open) { const b = P(L, question(r.open), 'ask', r.open.id); b.append(el('p', '', `Open for ${dur(now() - r.open.start)}.`), button('Look at it', () => go(r, r.open))); }
  const c = P(Q, `${many(r.items.length, 'step')}, newest first`, 'grow'), s = el('div', 's'); few([...r.items].reverse(), 8).forEach(q => s.append(row(hm(q.start), q.name, q.bad ? why(q) : '', q.end ? dur(q.stop - q.start) : 'now', q.bad ? 'bad' : '', () => go(r, q)))); c.append(s); more(c, r.items.length, 8, 'steps');
}
// The person can press or speak. A card then shows what will happen, and nothing starts before a yes to that card.
function answers(r) { const f = el('div', 'two'); f.append(button('Yes', () => propose({ do: 'answer', task: r.id, yes: true })), button('No', () => { noTo = r.id; $('#q').placeholder = 'Tell me what is wrong. I send it with the no.'; $('#q').focus(); }), el('span', 'sub', 'Or answer in the factory chat.')); return f; }
let noTo = null; async function propose(q) { stop(); const p = await post('propose', q).then(p => p.json()).catch(() => ({ say: 'My server gives no answer.' })); if (p.card) { deal = p.card; dealCard(); } else { V.at = 0; say(p.say); } }
function orderPanel(L) {
  const o = D.order; if (!o || at != null || o.ended && seenOrder === o.until) return; const name = id => R.find(r => r.id === id)?.name || memAt(id)?.run[4] || 'A task', p = P(L, o.ended ? 'While you were away' : `I keep ${many(o.runs.length, 'task')} going until ${hm(o.until)}`, 'order', `order ${o.until} ${!!o.ended}`); if (o.ended) p.append(el('p', 'sub', o.ended));
  o.log.slice(-4).reverse().forEach(([t, id, x]) => p.append(row(hm(t), name(id), brief(x, 120), '', '', R.some(r => r.id === id) ? () => go(R.find(r => r.id === id)) : null))); if (!o.log.length) p.append(el('p', 'sub', o.ended ? 'No task needed me.' : `${o.runs.map(name).join(', ')}. Nothing needed me yet.`));
  if (o.log.length > 4 || o.log.some(l => brief(l[2], 120) !== l[2].trim())) p.append(button('Read it all', () => page('What I did for you', [el('div', 'read', o.log.map(([t, id, x]) => `${hm(t)}  ${name(id)} ${x}`).join('\n'))]), 'link more')); p.append(button(o.ended ? 'Close' : 'End it', () => { if (o.ended) { seenOrder = o.until; try { localStorage.setItem('jarvis-order', o.until); } catch { } panels(); } else propose({ do: 'end' }); }));
}
let seenOrder = 0; try { seenOrder = +localStorage.getItem('jarvis-order'); } catch { }
// The card of an action: one at a time. Its words come from the files of the task.
let deal = null, pulse = null; const YES = /^(yes|do it|yes do it|yes please|go ahead|go for it|please do|confirm|make it so)$/, NOT = /^(no|no thanks|cancel|not now|never mind|stop|leave it|do not|don t)$/;
function dealCard() {
  const b = $('#deal'), d = deal; b.hidden = !d; document.body.classList.toggle('dealt', !!d); if (!d) return b.replaceChildren(); const f = el('div', 'two'), yes = button('Do it', act), l = el('div', 'tools');
  if (d.heard) b.replaceChildren(el('small', '', `I heard: “${brief(d.heard, 160)}”`)); else b.replaceChildren(); b.append(el('h2', '', d.title), el('p', '', d.text)); (d.wait || []).forEach(w => b.append(el('p', 'care', `Look first: ${w}.`)));
  d.more.forEach(([t, x]) => l.append(button(t, () => page(t, [el('div', 'read', x)]), 'link'))); if (d.link) { const u = el('a', 'link', 'Open it on GitHub'); u.href = d.link; u.target = '_blank'; u.rel = 'noreferrer'; l.append(u); } if (l.children.length) b.append(l); f.append(yes, button('Not now', drop, 'link'), el('small', '', d.press ? 'This one needs your press.' : 'You can also say “do it”.')); b.append(f); tone(520, .03, .3, 'sine', 700);
}
function drop() { deal = null; dealCard(); post('drop', {}).catch(() => {}); }
async function act() {
  const d = deal; if (!d) return; $('#deal .two').replaceChildren(el('p', 'sub', 'One moment. I send it to the factory.')); pulse = { id: d.task, from: performance.now() }; whoosh();
  const p = await post('act', { id: d.id }).then(p => p.json()).catch(() => ({ good: false, say: 'My server gave no answer. Look at the task before you try again.' })); pulse = { id: d.task, from: performance.now(), bad: !p.good, back: true }; deal = null; dealCard(); fresh_(); V.at = 0; you(''); say(p.say);
}
function gatePanels(L, Q, r, i) {
  const a = P(L, question(i), i.end ? '' : 'ask', i.id); a.append(el('p', 'sub', `${r.name}. ${i.end ? i.late_start ? `Answered at ${hm(i.end)}.` : `Asked at ${hm(i.start)}, answered at ${hm(i.end)}, after ${dur(i.end - i.start)}.` : `Open for ${dur(now() - i.start)}.`}`)); if (i.end) a.append(el('p', 'big' + (i.bad ? ' bad' : ''), i.bad ? 'The answer was no.' : 'The answer was yes.')); else if (at == null) { if (!r.hidden) { a.append(el('p', 'judge', i.step === 'approval' ? 'What is new:' : 'What the tests check:')); told(a, i.judge || (now() - i.start < 15e4 ? 'I read it now. One moment.' : 'I have no short text of it. Read it before you answer.'), i.step === 'approval' ? 'What is new' : 'What the tests check'); if (!i.judge && now() - i.start >= 15e4) a.append(button('Show me all of it', () => propose({ do: 'answer', task: r.id, yes: true }), 'link more')); } a.append(answers(r)); } else a.append(el('p', '', `This was at ${hm(at)}, so you cannot answer here.`));
  if (i.checks) a.append(el('p', 'sub', `Checks on GitHub: ${i.checks[0]} good, ${i.checks[1]} bad, ${i.checks[2]} skipped.`)); if (i.link) { const u = el('a', '', 'Open it on GitHub'); u.href = i.link; u.target = '_blank'; u.rel = 'noreferrer'; a.append(u); }
  if (!i.end || !/^(the person|you) said (yes|no)\.?$/i.test(i.text.trim() || 'you said no')) told(P(L, i.end ? 'What was said' : 'What it is for', 'grow'), i.end ? i.text : purpose(r));
  const p = P(Q, 'What came before', 'grow'), q = el('div', 's'); few(r.items.slice(0, i.k).reverse(), 5).forEach(z => q.append(row(hm(z.start), z.name, z.bad ? why(z) : '', dur(z.stop - z.start), z.bad ? 'bad' : '', () => go(z.run, z)))); p.append(q); more(p, i.k, 5, 'steps');
}
function workerPanels(L, Q, i) {
  const a = P(L, i.name), nr = usualOf(i), t = i.stop - i.start; a.append(el('p', 'sub', `${i.run.name}. ${hm(i.start)} ${i.end ? 'to ' + hm(i.end) : 'until now'}.`), el('p', 'big' + (i.bad ? ' bad' : ''), !i.end ? 'At work now' : i.bad ? why(i) : i.job === 'attack' && /problem|^\s*1[.)]/i.test(i.text) ? 'Finished, with its findings' : 'Finished well')); if (nr && nr[1] && t > nr[1] * 2000) a.append(el('p', 'slow', `${Math.round(t / nr[1] / 1000)} times longer than usual.`)); else if (nr && nr[2] && i.dollars > nr[2] * 2) a.append(el('p', 'slow', `${Math.round(i.dollars / nr[2])} times the usual cost.`));
  if (i.kind === 'worker') a.append(gauge(`Time: ${dur(t)}`, t, Math.max(t, nr ? nr[1] * 1000 : 0) * 1.15, nr && nr[1] * 1000, nr ? `usually ${dur(nr[1] * 1000)}` : '')); if (i.dollars != null) a.append(gauge(`Cost: ${usd(i.dollars)}`, i.dollars, Math.max(i.dollars, nr ? nr[2] : 0) * 1.15, nr && nr[2], nr ? `usually ${usd(nr[2])}` : ''));
  if (i.bad) a.append(el('p', 'words gap', i.cause || (i.late ? `It got to its limit of ${D.limit} minutes before it finished.` : 'No cause is recorded. See its report.')));
  const m = Drum.drum?.list;
  told(P(L, i.end ? 'Its report' : 'What it said last', 'grow'), i.end ? i.text || 'It gave no report.' : (i.acts || []).filter(a => a[2] === 'say' && a[4]).at(-1)?.[3] || 'Nothing yet.');
  // The drum tells the story. The list of its moments comes only when the person asks for it.
  if (m && full) { const c = P(Q, `${many(m.length, 'moment')}`, 'grow'), s = el('div', 's'); m.forEach((q, k) => { const e = row(hm(q[0]), brief(q[3]), q[5], q[2] === 'say' ? '' : q[7] ? 'now' : dur(q[1] - q[0]), (q[5] ? 'bad' : q[2]) + (Drum.drum.seen === k ? ' on' : ''), () => moment(k)); e.querySelector('time').style.color = COLOUR[q[2]]; s.append(e); }); c.append(s); }
  const n = i.run.items.slice(i.k + 1, i.k + 4); if (n.length && full) { const c = P(Q, 'What came next'); n.forEach(q => c.append(row(hm(q.start), q.name, q.bad ? why(q) : '', dur(q.stop - q.start), q.bad ? 'bad' : '', () => go(q.run, q)))); }
}
function memoryPanels(L, Q) {
  const F = D.factory, f = F.projects, b = view.project && f.find(p => p.name === view.project), o = view.old, day = t => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
  if (o) {
    const x = memAt(o.id).run, a = P(L, o.name); a.append(el('p', 'sub', `${o.project}, ${date(x[0])}. ${x[3] ? `${usd(x[2])}, ${many(o.total.workers, 'worker')}` : 'Its cost is not recorded'}.`), el('p', 'big' + (x[1] === 'Stopped' ? ' bad' : ''), result(x)));
    if (x[1] === 'Stopped') told(a, stopWhy(o));
    told(P(L, 'What it was for', 'grow'), purpose(o)); const c = P(Q, `${many(o.items.length, 'step')}, newest first`, 'grow'), s = el('div', 's'); few([...o.items].reverse(), 8).forEach(q => s.append(row(hm(q.start), q.name, q.bad ? why(q) : '', dur(q.stop - q.start), q.bad ? 'bad' : '', () => go(null, q, { page: 'memory', old: o })))); if (!o.items.length) s.append(el('p', 'sub', 'The record holds no steps.')); c.append(s); more(c, o.items.length, 8, 'steps'); return;
  }
  waiting(L, R.filter(r => r.open?.kind === 'gate'));
  const tasks = (b ? [b] : f).flatMap(p => p.runs.filter(r => b || r[1] === 'Stopped').map(r => [r, p])).sort((x, y) => y[0][0] - x[0][0]), p = P(L, b ? `${b.name}, newest first` : 'Tasks that stopped, newest first', 'grow'), s = el('div', 's'); few(tasks, 6).forEach(([r, q]) => s.append(row(day(r[0]), r[4], b ? result(r) : q.name, r[3] ? usd(r[2]) : '', 'day ' + (r[1] === 'Stopped' ? 'bad' : ''), q.hidden ? null : () => openOld(r[6])))); p.append(s); more(p, tasks.length, 6, 'tasks');
  const all = f.flatMap(p => p.runs), c = P(Q, `${many(all.length, 'task')} in ${many(f.length, 'project')}`, 'grow'), cs = el('div', 's'); c.append(el('p', 'sub', `${all.length ? `Since ${date(Math.min(...all.map(r => r[0])))}. ` : ''}${usd(all.reduce((m, r) => m + r[2], 0))} so far.`), el('p', 'foot', 'One block is one task. A higher block cost more. Red stopped, gold is at work.'), cs);
  f.forEach(p => { const n = s => p.runs.filter(r => r[1] === s).length, e = el('button', 't' + (b === p ? ' on' : '')), h = el('b', '', p.name), act = p.runs.length - n('Done') - n('Stopped'); e.style.setProperty('--k', act ? '#ffb54a' : '#8fe9ff'); h.append(el('i', '', usd(p.runs.reduce((m, r) => m + r[2], 0)))); e.append(h, el('span', '', [n('Done') && `${n('Done')} merged`, n('Stopped') && `${n('Stopped')} stopped`, act && `${act} at work`].filter(Boolean).join(', '))); e.onclick = () => slice(b === p ? null : p.name); cs.append(e); });
  const g = P(Q, 'From the monitoring'); const W = F.week; if (W) { g.append(el('p', 'sub', 'The last 7 days:')); [['Merged', W.merged, usd(W.dollars)], ['Stopped', W.stopped, ''], W.wait != null && ['Your answers', W.questions, `${dur(W.wait * 1000)} each`]].filter(Boolean).forEach(([a, n, c]) => { const e = el('div', 'w'); e.append(el('span', '', `${a}: ${n}`), el('em', '', c)); g.append(e); }); } if (!F.monitoring) g.append(el('p', 'foot', 'Its dashboard is off now.')); if (F.monitoring) { const a = el('a', '', 'Open the Grafana dashboard'); a.href = 'http://127.0.0.1:3000'; a.target = '_blank'; a.rel = 'noreferrer'; g.append(a); }
}
function slice(name) { view.project = name; blip(1300, .04); light(); panels(); tags(); }

// The files of the factory, as they are, for a person who wants them. A branch gets its leaves only when it opens.
function leaf(k, v, open) {
  const n = v && typeof v === 'object', name = el('span', 'jk', k), kind = v === null ? 'null' : typeof v; if (!n) { const p = el('p'); p.append(name, el('span', 'j-' + kind, kind === 'string' ? `"${v}"` : String(v))); return p; }
  const d = el('details'), s = el('summary'), all = Object.entries(v), hint = v.event || v.step || v.type || ''; s.append(name, el('span', 'jn', Array.isArray(v) ? many(v.length, 'entry').replace('entrys', 'entries') : hint || many(all.length, 'field'))); d.append(s);
  d.ontoggle = () => { if (d.open && d.childElementCount === 1) d.append(...all.map(([a, b]) => leaf(a, b))); }; d.open = open; return d;
}
async function raw(x) {
  const p = await call('raw.json?' + encodeURIComponent(x.id)).catch(() => null); if (!p?.ok) return V.on.trouble('I find no raw data of that.');
  const j = await p.json(), text = JSON.stringify(j, null, 2), copy = button('Copy', () => navigator.clipboard.writeText(text).then(() => { copy.textContent = 'Copied'; }, () => { copy.textContent = 'Not copied'; }), 'link'), save = el('a', 'link', 'Save as a file'), box = el('div', 'tree');
  save.href = URL.createObjectURL(new Blob([text], { type: 'application/json' })); save.download = x.id.replaceAll('/', '-') + '.json'; box.append(...Object.entries(j).map(([k, v]) => leaf(k, v, k === 'state')));
  page(`Raw data: ${x.name}`, [box], [copy, save]).addEventListener('close', () => URL.revokeObjectURL(save.href), { once: true });
}
// Where you are, at the top left. Each name is a way back.
function rawLink(L) { const x = view.item || view.task || view.old, p = L.firstElementChild; if (x && p && !(x.run || x).hidden) p.append(button('Raw data', () => raw(x), 'link raw')); }
function trail() {
  const t = $('#trail'), way = [], o = view.old; if (view.page === 'memory') { way.push(['All tasks', () => go()]); if (o || view.project) way.push(['My memory', () => { go(null, null, { page: 'memory' }); slice(null); }]); if (o && view.item) way.push([o.name, () => go(null, null, { page: 'memory', old: o })]); } else { if (view.task || view.item) way.push(['All tasks', () => go()]); if (view.item) way.push([(view.task || view.item.run).name, () => go(view.task || view.item.run)]); }
  if (phone() && way.length) way.splice(0, way.length, ['Back', way.at(-1)[1]]); const gone_ = document.querySelectorAll('.p[hidden]'); document.body.classList.toggle('deep', !!(way.length || at != null || gone_.length)); t.replaceChildren(...way.map(([n, f]) => button(n, () => { stop(); f(); }, 'way')), ...(at == null ? [] : [button(`This is ${hm(at)}. Back to now`, () => { playing = false; setTime(null); }, 'way then')]), ...(gone_.length ? [button(`Show ${many(gone_.length, 'closed box').replace('boxs', 'boxes')}`, () => { [...closed].filter(k => k.startsWith(place_() + ' ')).forEach(k => closed.delete(k)); panels(); }, 'way show')] : []));
}
// ---------- the card of the moment, under the drum
let story = null, shut = false; const halt = () => { clearInterval(story); story = null; };
function card() {
  const c = $('#card'), d = Drum.drum, m = d?.list[d.seen]; c.hidden = !m; if (!m) return; const k = d.seen, mid = el('div', 'face'); c.classList.toggle('shut', shut); if (shut) return c.replaceChildren(button('Show this moment', () => { shut = false; card(); }));
  const x = button('', () => { shut = true; halt(); card(); }, 'x'); x.setAttribute('aria-label', 'Close this box'); x.title = 'Close this box'; mid.append(x);
  mid.append(el('small', '', `${hm(m[0])}${m[2] === 'say' ? '' : ', ' + (m[7] ? 'for ' : '') + dur((m[7] ? now() : m[1]) - m[0])}${m[6] > 1 ? `, ${m[6]} small actions` : ''}`), el('b', m[3].length > 110 ? 'long' : '', brief(m[3], 230))); if (brief(m[3], 230).length < m[3].trim().length) mid.append(button('Read it all', () => page(`At ${hm(m[0])}`, [el('div', 'read', m[3])]), 'link')); if (m[5]) mid.append(el('p', 'bad', m[5]));
  const said = m[2] === 'say' ? null : d.list.slice(0, k).findLast(q => q[2] === 'say' && q[4]); if (said) { const e = el('button', 'said', `It said before: “${brief(said[3])}”`); e.title = 'Show all that it said'; e.onclick = () => moment(d.list.indexOf(said)); mid.append(e); }
  const f = el('div', 'tools'), b = (t, label, fn, off) => { const x = button(t, fn, 'link'); x.setAttribute('aria-label', label); x.disabled = off; f.append(x); }; b('Previous', 'The moment before', () => moment(k - 1), k === 0); b(story ? 'Pause' : 'Play the story', 'Play the moments', play); b('Next', 'The next moment', () => moment(k + 1), k === d.list.length - 1); if (m[4]) b('Explain this', 'Jarvis explains this moment', () => explain(m, said)); if (d.list.length > 1) b(full ? 'Hide the list' : `All ${d.list.length} moments`, 'Show the list of all moments', () => { full = !full; panels(); }); mid.append(f);
  c.style.setProperty('--k', m[5] ? '#ff5468' : COLOUR[m[2]]); c.replaceChildren(mid);
}
['left', 'right', 'trail'].forEach(n => $('#' + n).addEventListener('click', e => { if (e.target.closest('button') && !tour && ['speaks', 'thinks'].includes(V.state)) { stop(); $('#say').replaceChildren(); you(''); } }, true));
// The person never has to read a command. The AI reads it, and tells what the worker did and why.
function explain(m, said) { const i = view.item; halt(); card(); you('Explain this'); V.at = 0; ask({ look: true, text: `Explain this moment to me: what the worker did and why, in plain words, with no command. At ${hm(m[0])}, in the step “${i.name}” of “${(i.run || view.old).name}”: ${brief(m[3])}.${m[5] ? ` Result: ${m[5]}.` : ''}${said ? ` The worker said before: “${brief(said[3], 400)}”.` : ''} The exact action: ${m[4].slice(0, 1200)}` }, 'I could not reach my mind. Please ask again.'); }
function moment(k, auto) { const d = Drum.drum; if (!d || !d.list[k]) return; if (!auto) halt(); shut = false; Drum.face(k); blip(1300, .03); panels(); document.querySelector('.r.on')?.scrollIntoView({ block: 'nearest' }); }
function play() { if (story) { halt(); return card(); } if (Drum.drum.seen >= Drum.drum.list.length - 1) Drum.face(0); story = setInterval(() => { const d = Drum.drum; if (!d || d.seen >= d.list.length - 1) { halt(); return card(); } moment(d.seen + 1, true); }, 2300); card(); }

// ---------- where you are
function go(task = null, item = null, o = {}) {
  const t = task && R.find(r => r.id === task.id), i = item && (o.old ? item : byId.get(item.id)), page = o.page || 'home', old = o.old || null; if (t === view.task && i === view.item && page === view.page && old === view.old) return; if (tour?.n < 0) leaveTour(); halt(); full = false; view = { page, task: t || null, item: i || null, project: page === 'memory' ? view.project : null, old }; fresh = true; tip.style.opacity = 0; hover = null; turn.x = turn.y = turn.vx = 0; zoom = 1; if (V.state === 'off') { $('#say').replaceChildren(); you(''); } inside(); light(); panels(); tags(); whoosh(); glitch = 1;
}
function inside(keep) {
  const i = view.item, d = Drum.drum, n = i && usualOf(i), last = keep && d && d.seen === d.list.length - 1, from = keep && d?.list[d.seen]?.[0]; Drum.close(); if (!i || i.kind !== 'worker') return; if (keep && d) Drum.open(i, Date.now(), n && n[1] * 1000, D.limit * 6e4, rel, d); else Drum.open(i, Date.now(), n && n[1] * 1000, D.limit * 6e4, rel); const l = Drum.drum.list; if (!l.length) return;
  // A live worker opens at its present moment. A finished one opens at the moment that took the most time.
  Drum.face(last || (!keep && !i.end) ? l.length - 1 : keep ? Math.max(0, l.findLastIndex(m => m[0] <= from)) : l.reduce((b, m, k) => m[1] - m[0] > l[b][1] - l[b][0] ? k : b, 0)); if (!keep) Drum.drum.spin = Drum.drum.to - 1.6;
}
const back = () => view.old ? go(null, null, { page: 'memory', old: view.item && view.old }) : view.item ? go(view.task) : view.project ? slice(null) : go();

// ---------- labels on the holograms
const tall = () => innerWidth > 760 && innerWidth / innerHeight < 1.2, phone = () => innerWidth <= 760, v3 = new THREE.Vector3(), tip = el('div', 'tag tip'); tip.style.opacity = 0; let T = [];
const memPlace = (x, v) => view.page === 'memory' ? mem.g.localToWorld(v.copy(x.at)) : orb.localToWorld(v.copy(U.uHot.value[Math.max(0, hot.indexOf(x.run[6]))]).multiplyScalar(1.02));
function tags() {
  buildPath(); const h = $('#tags'); h.replaceChildren(tip); T = []; const tag = (f, name, sub, o = {}) => { const e = el('div', 'tag ' + (o.c || ''), name); if (sub) e.append(el('small', '', sub)); e.style.opacity = 0; if (o.k) e.style.color = o.k; h.append(e); T.push({ e, f, side: o.side }); }, d = Drum.drum;
  if (!d && !path) [...new Set([...hot, view.page === 'memory' && view.old?.id])].map(memAt).filter(Boolean).forEach(x => tag(v => memPlace(x, v), x.run[4], `${x.p.name}, ${date(x.run[0])}, ${low(result(x.run))}`, { side: 'right', c: 'hot' }));
  if (d) { Drum.ROWS.forEach(([k, n, z, c]) => { const m = d.list.filter(m => Drum.rowOf(m[2])[1] === n); tag(v => { v.set(1, 0, 0).applyQuaternion(cam.quaternion).multiplyScalar(-Drum.radius - .25); v.y = z; return v; }, n, m.length ? k === 'say' ? many(m.length, 'time') : dur(Drum.spent(d.list, n)) : 'none', { side: 'left', k: c, c: want().px < 27 ? 'tight tiny' : want().px < 46 ? 'tight' : '' }); }); d.marks.forEach(([t, n]) => tag(v => { Drum.spot(v, t, 1.75); if (v.z < 0) v.set(1e4, 1e4, 0); return v; }, n, hm(t), { side: 'right' })); }
  else if (path) path.names.filter(p => at == null || p.i.start <= at).forEach((p, k) => tag(v => pathAt(p, v, p.top + .25), up1(p.i.name.replace(/^Question: /, '')), p.i.bad ? why(p.i) : p.i.end ? dur((p.i.stop || p.i.end) - p.i.start) : p.i.kind === 'gate' ? 'waits for you' : `at work, ${dur(now() - p.i.start)}`, { side: 'mid', k: p.i.bad ? '#ff9aa6' : p.i.kind === 'gate' ? '#ffcf8a' : '', c: k ? 'step' : 'step hot' }));
  else if (view.page === 'memory') { mem?.slices.forEach(q => tag(v => mem.g.localToWorld(v.set(Math.sin(q.mid) * (MEMORY.OUT + 1), 0, -Math.cos(q.mid) * (MEMORY.OUT + 1))), q.p.name, many(q.p.runs.length, 'task'), { side: 'mid', c: 'big' })); mem?.weeks.forEach(([t, r]) => { const a = mem.slices[0].a0 - .045; tag(v => mem.g.localToWorld(v.set(Math.sin(a) * r, 0, -Math.cos(a) * r)), new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' }), '', { side: 'mid', c: 'week' }); }); }
  else if (view.task && !view.item) (view.task.open ? [view.task.open] : [...view.task.items].sort((a, b) => b.stop - b.start - (a.stop - a.start)).slice(0, 3)).forEach(i => { const a = (ang(i.start) + ang(i.stop)) / 2; tag(v => { const r = rings.find(r => r.run.id === view.task.id); return r.g.localToWorld(v.set(Math.sin(a) * (r.rad + 1.05 * r.z), Math.cos(a) * (r.rad + 1.05 * r.z), 0)); }, up1(i.name.replace(/^Question: /, '')), i.bad ? why(i) : dur(i.stop - i.start), { k: i.bad && '#ff9aa6' }); });
}
const v3b = new THREE.Vector3(), proj = v => { v.project(cam); return [(v.x + 1) / 2 * innerWidth, (1 - v.y) / 2 * innerHeight, v.z]; }, esc = s => s.replace(/[&<]/g, c => c === '&' ? '&amp;' : '&lt;');
function place() {
  const boxes = [], A = area(); for (const t of T) { const [x, y] = proj(t.f(v3)); t.w ??= t.e.offsetWidth; t.h ??= t.e.offsetHeight; const X = t.side === 'left' ? Math.max(A.l - 4, x - t.w) : t.side === 'mid' ? clamp(x - t.w / 2, A.l - 5, Math.max(A.l - 5, A.r + 5 - t.w)) : t.side === 'right' ? x + 9 : x < A.cx ? x - t.w : x, Y = y - t.h / 2, ok = X > A.l - 6 && X + t.w < A.r + 6 && Y > A.t - 8 && Y + t.h < A.b + 14 && !boxes.some(b => X < b[0] + b[2] + 6 && X + t.w + 6 > b[0] && Y < b[1] + b[3] + 1 && Y + t.h + 1 > b[1]); if (ok) boxes.push([X, Y, t.w, t.h]); t.e.style.opacity = ok ? 1 : 0; t.e.style.transform = `translate(${X.toFixed(1)}px,${Y.toFixed(1)}px)`; }
  let s = ''; if (view.page === 'home' && !view.task && at == null && !phone()) for (const [n, e] of [...document.querySelectorAll('.t')].entries()) { const tl = tall(), r = rings.find(r => r.run.id === e.dataset.id); if (!r) continue; const b = e.getBoundingClientRect(), f = $('#right').getBoundingClientRect(); if (!tl && (b.top < f.top || b.top + 24 > f.bottom)) continue; v3.set(Math.sin(HEAD) * r.rad, Math.cos(HEAD) * r.rad, 0); const [x, y] = proj(r.g.localToWorld(v3)), X = tl ? innerWidth - 170 : b.left - 26, Y = tl ? A.t + n * 24 : b.top + 20, c = r.run.open?.kind === 'gate' ? '#ffb54a' : r.run.hue; s += `<path d="M${x} ${y}L${X - 14} ${Y}H${X}" fill="none" stroke="${c}" stroke-opacity=".6"/><circle cx="${x}" cy="${y}" r="4" fill="none" stroke="${c}"/><circle cx="${X}" cy="${Y}" r="2.5" fill="${c}"/>${tl ? `<text x="${X + 9}" y="${Y + 5}" fill="${c}" font-family="Avenir Next Condensed" font-weight="600" font-size="15">${esc(r.run.name)}</text>` : ''}`; } if (hot.length && mem && !tour && !Drum.drum) hot.map(memAt).filter(Boolean).forEach(x => { const [x1, y1] = proj(orb.getWorldPosition(v3)), [x2, y2] = proj(memPlace(x, v3)); s += `<path class="recall" d="M${x1} ${y1}L${x2} ${y2}"/>`; }); if (pulse) { const g = performance.now() - pulse.from, r = rings.find(r => r.run.id === pulse.id); if (g > (pulse.back ? 1600 : 30000)) pulse = null; else if (r && !Drum.drum) { const [x2, y2] = proj(path ? pathAt(path.names[0], v3) : r.g.localToWorld(v3.set(Math.sin(HEAD) * r.rad, Math.cos(HEAD) * r.rad, 0))), [x1, y1] = proj(orb.getWorldPosition(v3)), f = pulse.back ? 1 - Math.min(1, g / 700) : (g % 900) / 900, c = pulse.bad ? '#ff5468' : pulse.back ? '#8effa8' : '#ffd27a', X = x1 + (x2 - x1) * f, Y = y1 + (y2 - y1) * f; s += `<path d="M${x1} ${y1}L${x2} ${y2}" stroke="${c}" stroke-opacity=".5" stroke-width="2"/><circle cx="${X}" cy="${Y}" r="9" fill="${c}"/><circle cx="${X}" cy="${Y}" r="20" fill="none" stroke="${c}" stroke-opacity=".6"/>`; } } if (tour && !tour.away && tour.n >= 0 && !phone()) s = pointer(); $('#lines').innerHTML = s;
}

// ---------- touch
let turn = { x: 0, y: 0, vx: 0 }, zoom = 1, down = null, glitch = 0, wheel = 0, hover = null; const ray = new THREE.Raycaster(), inv = new THREE.Matrix4(), lr = new THREE.Ray(), plane = new THREE.Plane(new THREE.Vector3(0, 0, 1), 0);
function hit(e) {
  ray.setFromCamera(new THREE.Vector2(e.clientX / innerWidth * 2 - 1, 1 - e.clientY / innerHeight * 2), cam); // the ray also obeys the moved centre of the view
  if (Drum.drum) { lr.copy(ray.ray).applyMatrix4(inv.copy(Drum.drum.g.matrixWorld).invert()); return { m: Drum.hit(lr) }; }
  if (path) { let out = {}, near = 26; path.P.forEach(p => { if (at != null && p.i.start > at) return; for (let a = p.a0; a <= p.a1 + .001; a += Math.max(.05, (p.a1 - p.a0) / 12)) { const [x, y] = proj(path.g.localToWorld(v3.set(Math.sin(a) * p.r, p.h * .5, -Math.cos(a) * p.r))), d = Math.hypot(x - e.clientX, (y - e.clientY) * .7); if (d < near) { near = d; out = { r: p.i.run, i: p.i }; } } }); return out; }
  if (view.page === 'memory') { let out = {}, near = 18; mem?.all.forEach(x => { const [a, b] = proj(mem.g.localToWorld(v3.copy(x.at).setY(x.h * .6))), d = Math.hypot(a - e.clientX, b - e.clientY); if (d < near) { near = d; out = { x }; } }); return out; }
  let out = {}, near = 1e9; for (const r of rings) { lr.copy(ray.ray).applyMatrix4(inv.copy(r.g.matrixWorld).invert()); if (!lr.intersectPlane(plane, v3)) continue; const q = Math.hypot(v3.x, v3.y); if (q < r.rad - .62 * r.z || q > r.rad + .75 * r.z) continue; const d = v3.distanceTo(lr.origin); if (d > near) continue; near = d; let a = Math.atan2(v3.x, v3.y); while (a > HEAD + .02) a -= TAU; const l = r.run.items.filter(i => ang(i.start) - .012 < a && ang(i.stop) + .012 > a && rel(i.start) <= U.uT.value); out = { r: r.run, i: l.find(i => Math.abs(q - r.rad - (i.lane * .1 + .05) * r.z) < .07 * r.z) || l[0] }; } return out;
}
canvas.onpointerdown = e => { down = { x: e.clientX, y: e.clientY, m: 0 }; canvas.setPointerCapture(e.pointerId); };
canvas.onpointermove = e => {
  document.body.style.setProperty('--mx', (e.clientX / innerWidth - .5) * 2); document.body.style.setProperty('--my', (e.clientY / innerHeight - .5) * 2);
  if (down) { const dx = e.clientX - down.x, dy = e.clientY - down.y; if (Drum.drum) Drum.drum.to += dx * .006; else { turn.x += dx * .005; turn.vx = dx * .005; } turn.y = clamp(turn.y + dy * .004, -.9, .9); down.m += Math.abs(dx) + Math.abs(dy); down.x = e.clientX; down.y = e.clientY; return; }
  const h = hit(e), m = h.m >= 0 && Drum.drum.list[h.m], k = m || h.x || (path ? h.i : h.r); canvas.classList.toggle('hit', !!k);
  if (k) { const [a, b] = m ? [m[3].slice(0, 120), `${hm(m[0])}${m[2] === 'say' ? '' : ', ' + dur(m[1] - m[0])}${m[5] ? '. ' + m[5] : ''}`] : h.x ? [h.x.run[4], `${h.x.p.name}, ${date(h.x.run[0])}. ${result(h.x.run)}. ${h.x.run[3] ? `${usd(h.x.run[2])}, ${dur(h.x.run[3] * 1000)} of work` : 'Cost not recorded'}`] : [path && h.i ? h.i.name : h.r.name, h.i ? `${path ? '' : h.i.name + '. '}${hm(h.i.start)}, ${dur(h.i.stop - h.i.start)}${h.i.bad ? '. ' + why(h.i) : ''}` : '']; tip.replaceChildren(a, el('small', '', b)); tip.style.transform = `translate(${Math.min(e.clientX + 16, innerWidth - 330)}px,${e.clientY + 14}px)`; }
  tip.style.opacity = k ? 1 : 0; if (k && k !== hover) blip(1900, .012); hover = k;
};
canvas.onpointerup = e => { const d = down; down = null; if (!d || d.m > 6) return; if (V.state === 'speaks' || V.state === 'thinks') return stop(); const h = hit(e); if (Drum.drum) { if (h.m >= 0) moment(h.m); else if (Math.abs(e.clientX - area().cx) > innerWidth * .3) back(); } else if (h.x) { if (!h.x.p.hidden) openOld(h.x.run[6]); } else if (path && h.i) view.old ? go(null, h.i, { page: 'memory', old: view.old }) : go(h.i.run, h.i); else if (!path && h.r) go(h.r); else if (!h.r) back(); };
canvas.addEventListener('wheel', e => { e.preventDefault(); if (Drum.drum && !e.ctrlKey) { wheel += e.deltaY + e.deltaX; if (Math.abs(wheel) > 50) { moment(Drum.drum.seen + Math.sign(wheel)); wheel = 0; } } else zoom = clamp(zoom * Math.exp(-e.deltaY * .0011), .6, 2.2); }, { passive: false });
addEventListener('keydown', e => {
  if ($('#raw').open) return;
  if (tour && !tour.away && document.activeElement.tagName !== 'INPUT') { if (e.key === 'Escape') return endTour(); if (tour.n >= 0 && e.key === 'ArrowRight') return tourTo(tour.n + 1); if (tour.n > 0 && e.key === 'ArrowLeft') return tourTo(tour.n - 1); }
  if (e.key === 'Escape' && noTo) { noTo = null; $('#q').placeholder = hint(); return $('#q').blur(); } if (e.key === 'Escape' && deal) return drop();
  if (e.key === 'Escape') { if (V.state === 'speaks' || V.state === 'thinks') return stop(); if (V.open) return closeEars(); back(); $('#q').blur(); return; } if (document.activeElement.tagName === 'INPUT' || e.metaKey || e.ctrlKey) return;
  if (e.key === ' ' && document.activeElement === document.body) { e.preventDefault(); $('#mic').click(); } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') { const d = e.key === 'ArrowRight' ? 1 : -1, n = R[R.indexOf(view.task) + d]; if (Drum.drum) moment(Drum.drum.seen + d); else if (view.item) { const q = view.item.run.items[view.item.k + d]; if (q) go(q.run, q); } else if (n) go(n); } else if (/^[a-z]$/i.test(e.key)) $('#q').focus();
});

// ---------- talk
let awake = false; const words = s => s.toLowerCase().replace(/[^a-z ]/g, ' ').replace(/\s+/g, ' ').trim(), you = t => { $('#you').textContent = t ? `${D.you}: ${t}` : ''; };
let spans = []; V.on.text = t => { const b = $('#say'); b.replaceChildren(...t.split(/(\s+)/).map(w => /^\s*$/.test(w) ? w : el('span', '', w))); let c = 0; spans = [...b.childNodes].map(n => { const s = n.nodeType === 1 && [c, n]; c += n.textContent.length; return s; }).filter(Boolean); V.on.word(V.at || 0); };
V.on.word = n => { V.at = n; spans.forEach(([c, s]) => { if (c < n) s.className = 'o'; }); }; V.on.mouth = () => D.mouth;
const hint = () => phone() ? 'Ask me anything' : 'Ask me anything about your factory'; let fade = 0; V.on.state = s => { document.body.dataset.voice = s; clearTimeout(fade); if (s === 'off' || s === 'listens') fade = setTimeout(() => { $('#say').replaceChildren(); you(''); }, 14000); if (tour) tourBox(); const m = $('#mic'); m.classList.toggle('on', V.open); m.setAttribute('aria-label', V.open ? 'Stop the conversation' : 'Talk to Jarvis'); $('#q').placeholder = { listens: 'I listen. Speak.', hears: 'I hear you.', thinks: 'One moment.', speaks: phone() ? 'Tap to stop me' : 'Press Escape or click to stop me.' }[s] || hint(); };
V.on.trouble = t => { leaveTour(); you(''); V.at = 1e9; V.on.text(t); }; V.on.heard = t => hear(t); V.on.recall = recall; V.on.looks = () => { $('#q').placeholder = 'I look through my records.'; }; V.on.card = c => { deal = c; dealCard(); };
V.on.screen = m => { if (m.go === 'home') { setTime(null); go(); } else if (m.go === 'memory') { setTime(null); if (m.task) { recall([m.task]); openOld(m.task); } else go(null, null, { page: 'memory' }); } else if (m.go === 'replay') replay(); else if (m.go === 'tour') setTimeout(startTour, 2500); else if (m.go === 'time') { const d = new Date(), [h, n] = m.time.split(':'); d.setHours(h, n, 0, 0); if (d > Date.now()) d.setDate(d.getDate() - 1); go(); setTime(clamp(+d, T0, T1)); } else { const r = R.find(r => r.id === m.task); if (r) { setTime(null); go(r, m.item && byId.get(m.item)); } } };
function replay() { go(); setTime(T0 + 6e4); playing = true; }
function hear(text) {
  text = text.trim(); if (!text) return; you(text); blip(880, .05); V.at = 0; const q = words(text).replace(/ ?jarvis ?/, ' ').trim();
  if (tour && !tour.away) { if (/^(yes|yes please|next|go on|continue|ok|okay|sure|show me round)$/.test(q)) return tour.n < 0 ? startTour() : tourTo(tour.n + 1); if (/^(back|go back)$/.test(q) && tour.n > 0) return tourTo(tour.n - 1); if (/^(no|no thanks|no thank you|not now|stop|end|end the tour|stop the tour)$/.test(q)) return endTour(); leaveTour(); }
  if (noTo) { const task = noTo; noTo = null; $('#q').placeholder = hint(); if (!NOT.test(q)) return propose({ do: 'answer', task, yes: false, text }); return; }
  // The page, and not the AI, hears the yes for a card.
  if (deal) { if (YES.test(q)) { V.at = 1e9; if (!deal.press) return act(); you(''); say('For this one, please press the button.'); return; } if (NOT.test(q)) { stop(); return drop(); } drop(); }
  // These moves need no thought, so they come at once.
  if (/^(stop|quiet|be quiet|shut up|enough|thank you|thanks)$/.test(q)) return stop(); if (/^(go )?(back|home|go home)$/.test(q)) { stop(); return q.includes('home') ? go() : back(); } if (/^(help|i am new( here)?|(show|take) me (a)?round|(give me |start |show me )?(a |the )?tour)$/.test(q)) return startTour(); if (/^((show )?(me )?all (the |my )?projects|(open |show )?(me )?your memory)$/.test(q)) { stop(); return go(null, null, { page: 'memory' }); }
  ask({ text }, 'I could not reach my mind. Please ask again.');
}
$('#q').placeholder = hint();
$('#f').onsubmit = e => { e.preventDefault(); const t = $('#q').value; $('#q').value = ''; hear(t); }; $('#mic').onclick = () => { if (!D.ears) return V.on.trouble('My ears are not set up on this computer yet. You can type to me.'); openEars(); }; $('#mute').onclick = () => { mute(!V.muted); $('#mute').style.opacity = V.muted ? .35 : 1; };
const joinUp = a => a.length < 2 ? a.join('') : a.slice(0, -1).join(', ') + ' and ' + a.at(-1);
function plainGreeting() { const w = R.filter(r => r.open?.kind === 'gate'), o = R.filter(r => r.open?.kind === 'worker'); return `Hello, ${D.you}. ${w.length ? `${joinUp(w.map(r => r.name))} ${w.length === 1 ? 'waits' : 'wait'} for your answer.` : 'Nothing waits for you.'} ${many(o.length, 'task')} at work.`; }

// ---------- the tour: for a new user, with the tasks of this factory. The person sets the speed, and can ask or leave at each stop.
let tour = null; const seen = v => { try { if (v) localStorage.setItem('jarvis-tour', v); return localStorage.getItem('jarvis-tour'); } catch { return 'no'; } };
function stops() {
  const good = R.filter(r => !r.hidden), task = good.reduce((b, r) => !b || r.items.length > b.items.length ? r : b, null), kinds = i => new Set(i.acts.map(a => a[2])).size * 10 + Math.min(20, i.acts.length), w = good.flatMap(r => r.items).filter(i => i.kind === 'worker' && i.end && i.acts?.length > 3).reduce((b, i) => !b || kinds(i) > kinds(b) ? i : b, null), asks = R.filter(r => r.open?.kind === 'gate').length, bad = R.flatMap(r => r.bad).length, F = D.factory.projects;
  const ringEnd = () => { const r = rings[0]; return proj(r.g.localToWorld(v3.set(Math.sin(HEAD) * r.rad, Math.cos(HEAD) * r.rad, 0))); }, box = (q, x = .5) => () => { const b = (typeof q === 'string' ? $(q) : q())?.getBoundingClientRect(); return b && [b.left + b.width * x, b.top + b.height / 2]; };
  return [
    { t: 'This is me', x: `I read the records of your factory, where AI workers write and check code. I tell you what matters, in plain words. I also act for you: I can start, answer or stop a task. But only after you say yes to a card that shows what will happen.`, go: () => go(), at: () => { const [x, y] = proj(orb.getWorldPosition(v3)); return [x - orb.scale.x * px * .8, y]; } },
    R.length && { t: 'Each ring is one task', x: `You have ${many(R.length, 'task')} here. Time goes round a ring, and its bright end is now. Red is a problem. Amber waits for you. The other colours only tell the tasks apart.`, go: () => go(), at: ringEnd, spot: '#right .p' },
    { t: 'Look here first', list: 1, side: 'r', x: `${phone() ? 'A task that waits for you is amber in this list.' : 'Questions for you come at the top left, and you can answer them here.'} ${asks ? `${many(asks, 'task')} ${asks === 1 ? 'waits' : 'wait'} for you now.` : 'Nothing waits for you now.'} ${phone() ? '' : 'Below are the latest problems.'} ${bad ? 'Many problems repair themselves: a checker that finds a fault does its job.' : 'There are none now.'}`, go: () => go(), at: box(() => $('#left .p h2'), .55), spot: phone() ? '#right .p' : '#left .p' },
    task && { t: 'Inside one task', list: 1, x: `A click on a ring opens it. This is “${task.name}”. Each wall is one step, and the newest is in front. A longer wall took more time, and a higher wall cost more. Violet is a checker. The list ${phone() ? 'below' : 'on the right'} has the same steps, with the newest at the top.`, go: () => go(task), at: () => path && proj(pathAt(path.names[0], v3)), spot: '#right .p' },
    w && { t: 'The life of one worker', list: 1, x: `A click on a step opens this drum. Each row is one kind of work, and a long block took a long time. The card ${phone() ? 'below' : 'on the right'} tells the chosen moment. ${phone() ? 'Press Next' : 'Turn the drum, or press the arrow keys,'} to go through its story. ${phone() ? 'The button at the top takes' : 'The buttons at the top left take'} you back.`, go: () => go(w.run, w), at: () => { const m = Drum.drum?.list[Drum.drum.seen]; return m && proj(Drum.spot(v3, (m[0] + m[1]) / 2, Drum.rowOf(m[2])[2])); } },
    F.length && { t: 'All that I remember', x: `I know each task of each project, ${many(F.reduce((n, p) => n + p.runs.length, 0), 'task')} in all. Each one is a block of glass. One slice is one project. One street is one week, and the first week is near my brain. Blue is merged, red stopped, and a higher block cost more.`, go: () => go(null, null, { page: 'memory' }), at: () => { if (!mem) return; const x = mem.all.reduce((b, x) => x.run[2] > b.run[2] ? x : b); return proj(memPlace(x, v3)); }, spot: '#right .p' },
    { t: 'Ask me anything', x: `Type here, or press the microphone and speak. The line below it is time: drag it to see the past. The question mark starts this tour again. Now ask me something.`, go: () => go(), at: box('#mic'), ask: [bad && 'What went wrong today?', R[0] && `How is ${R[0].name}?`, 'What did today cost?'].filter(Boolean) },
  ].filter(Boolean);
}
const pointer = () => { const p = tour.list[tour.n].at(), b = $('#tour').getBoundingClientRect(); if (!p || p[0] < 0 || p[0] > innerWidth || p[1] < 0 || p[1] > innerHeight) return ''; const [x, y] = p, right = x > b.right, sx = right ? b.right : x < b.left ? b.left : clamp(x, b.left + 20, b.right - 20), sy = right || x < b.left ? clamp(y, b.top + 30, b.bottom - 30) : y > b.bottom ? b.bottom : b.top, d = Math.hypot(x - sx, y - sy) || 1; return `<path d="M${sx} ${sy}L${x - (x - sx) / d * 15} ${y - (y - sy) / d * 15}" stroke="#ffb54a" stroke-width="2"/><circle cx="${x}" cy="${y}" r="15" fill="none" stroke="#ffb54a" stroke-width="2"/><circle cx="${x}" cy="${y}" r="3" fill="#ffb54a"/>`; };
function spotlight() { document.querySelectorAll('.spot').forEach(e => e.classList.remove('spot')); const s = tour && !tour.away && tour.n >= 0 && tour.list[tour.n].spot; if (s) document.querySelectorAll(s).forEach(e => e.classList.add('spot')); }
function tourBox() {
  const b = $('#tour'), talks = ['thinks', 'speaks'].includes(V.state); b.hidden = !tour || tour.away && talks; document.body.classList.toggle('tour', !!tour && !tour.away && tour.n >= 0); if (!tour) return; const key = `${tour.n}${tour.away}`; if (b.dataset.key === key) return; b.dataset.key = key; const f = el('div', 'go'), s = tour.list?.[tour.n]; let main;
  if (tour.away) { b.className = 'at-m'; f.append(main = button('Continue the tour', () => { tour.away = false; tourTo(tour.n); }), button('End the tour', endTour, 'link')); b.replaceChildren(f); }
  else if (tour.n < 0) { b.className = 'at-m'; f.append(main = button('Show me round', startTour), button('Not now', endTour, 'link')); b.replaceChildren(el('h2', '', 'New here?'), el('p', '', tour.offer), f); }
  else { const last = tour.n === tour.list.length - 1; b.className = 'at-' + (s.side || 'l') + (s.list && phone() ? ' up' : ''); if (last) f.append(main = button('Done', endTour)); else f.append(main = button('Next', () => tourTo(tour.n + 1))); if (tour.n) f.append(button('Back', () => tourTo(tour.n - 1), 'link')); if (!last) f.append(button('End the tour', endTour, 'link')); f.append(el('small', '', `${tour.n + 1} of ${tour.list.length}`)); b.replaceChildren(el('h2', '', s.t), el('p', '', s.x), ...(s.ask || []).map(q => button(q, () => { endTour(); hear(q); })), f); }
  main.focus({ preventScroll: true });
}
function startTour() { if (!awake) return; setTime(null); playing = false; tour = { n: 0, list: stops() }; tourTo(0); }
function tourTo(n) { if (n >= tour.list.length) return endTour(); tour.n = n; tour.away = false; tour.list[n].go(); tourBox(); spotlight(); say(tour.list[n].x); }
// A question at a stop pauses the tour. A question in place of an answer to the offer means no.
function leaveTour() { if (!tour) return; if (tour.n < 0) { seen('no'); tour = null; $('#tour').dataset.key = ''; } else tour.away = true; tourBox(); }
function endTour() { if (!tour) return; const offer = tour.n < 0; seen(offer ? 'no' : 'yes'); tour = null; $('#tour').dataset.key = ''; stop(); tourBox(); spotlight(); $('#say').replaceChildren(); if (offer) greet(); else go(); }
function offerTour() { tour = { n: -1, offer: 'I can show you round. It takes about two minutes, and you can leave at any time.' }; tourBox(); say(`Hello, ${D.you}. I am Jarvis. Are you new here? I can show you round.`); }
$('#help').onclick = startTour;

// ---------- news: the code decides when, the AI decides the words. Each one comes one time.
const told_ = new Set(), queue = [], hour = dur;
function news(first) {
  const tell = (k, t) => { if (!told_.has(k)) { told_.add(k); if (!first) queue.push(t); } };
  R.forEach(r => { if (r.hidden) return; if (r.status === 'Done') tell(r.id + 'done', `${r.name} is merged.`); if (r.status === 'Stopped') tell(r.id + 'stop' + r.items.length, `${r.name} stopped.`); const o = r.open; if (o?.kind === 'gate') { tell(o.id, `${r.name} has a question for you: ${low(question(o))}`); if (now() - o.start > 9e5) tell(o.id + 'late', `${r.name} still waits for your answer: ${low(question(o))} It has waited ${hour(now() - o.start)}.`); } if (o?.kind === 'worker') { const n = usualOf(o); if (n && now() - o.start > Math.max(3e5, n[1] * 2000)) tell(o.id + 'slow', `${r.name} is slow. ${o.name} has taken ${hour(now() - o.start)}, and it usually takes ${hour(n[1] * 1000)}.`); } if (r.quiet) tell(r.id + 'quiet', `${r.name} gives no sign of life.`); });
}
function tellNews() { if (!awake || tour || !queue.length || at != null || V.muted || !['off', 'listens'].includes(V.state) || document.activeElement === $('#q') && $('#q').value) return; const t = queue.splice(0, 4).join(' '); you(''); V.at = 0; tone(660, .03, .4, 'sine', 880); ask({ event: t }, t, 8000); }

// ---------- time
function setTime(t) { at = t == null || t >= T1 - 3000 ? null : t; U.uT.value = at == null ? 5e8 : rel(at); $('#t').value = at == null ? 1000 : (at - T0) / (T1 - T0) * 1000; line(); if (at != null && view.task && view.item && view.item.start > at) return go(view.task); if (at == null || Math.abs(at - (shown || 0)) > (T1 - T0) / 160) { panels(); tags(); } }
function line() { const c = $('#tl canvas'), w = c.clientWidth, h = c.clientHeight, d = devicePixelRatio; if (!w) return; c.width = w * d; c.height = h * d; const g = c.getContext('2d'); g.scale(d, d); const X = t => (t - T0) / (T1 - T0) * w; R.forEach(r => r.items.forEach(i => (i.acts || []).forEach(a => { g.fillStyle = a[0] <= (at ?? 1e15) ? '#8fe9ff66' : '#8fe9ff1a'; g.fillRect(X(a[0]), 3, 1, 5); }))); g.fillStyle = '#ff5468'; R.forEach(r => r.bad.forEach(i => g.fillRect(X(i.stop) - 1, 0, 2, 9))); g.font = '500 11.5px "Avenir Next"'; g.fillStyle = '#8fb9c8'; const step = 36e5 * Math.ceil((T1 - T0) / 36e5 * 60 / w); for (let t = Math.ceil(T0 / 36e5) * 36e5; t < T1; t += step) if (X(t) < w - 60) g.fillText(hm(t), clamp(X(t) - 14, 0, w), 20); g.fillStyle = '#ffb54a'; g.fillRect(clamp(X(at ?? T1) - 1, 0, w - 2), 0, 2, 11); g.textAlign = 'right'; g.fillText(at == null ? 'Live' : hm(at), w, 20); }
$('#t').oninput = e => { playing = false; setTime(T0 + e.target.value / 1000 * (T1 - T0)); };

// ---------- the free space between the panels. The brain is in its centre.
function area() {
  const w = innerWidth, h = innerHeight, bar = h - 160, c = Drum.drum && tall() ? Math.max(172, $('#card').offsetHeight + 14) : 0; let a; if (phone()) a = { l: 6, r: w - 6, t: 58, b: Drum.drum ? h - $('#cols').getBoundingClientRect().height - $('#bar').offsetHeight - $('#card').offsetHeight - 60 : h - 214 - h * .36 }; else if (tall()) a = { l: 14, r: w - 14, t: h * .45, b: bar - c }; else { const p = $('#left').offsetWidth + ($('#left').offsetLeft || 30) + 14; a = { l: p, r: w - p, t: Drum.drum ? 40 : 16, b: bar - c - (c ? 14 : 0) }; } a.cx = w / 2; a.w = a.r - a.l; a.h = a.b - a.t; a.cy = Drum.drum ? a.t + a.h * .435 : (a.t + a.b) / 2; return a;
}
function want() { // pixels for one unit of the world, the angle of the camera, and the size of the brain
  const a = area(); if (Drum.drum) return { a, px: Math.min((a.w / 2 - (phone() ? 60 : 92)) / 4.75, a.h / 9.9), e: .12, orb: 1.7 }; if (path) return { a, px: Math.min((a.w + (phone() || tall() ? 0 : 70)) / 14.6, a.h / 10.6), e: .52, orb: 2.65 }; if (view.page === 'memory') return { a, px: Math.min(a.w / 20.6, a.h / 15.4), e: .8, orb: 2.45 }; return { a, px: Math.min((a.w + (phone() || tall() ? 0 : 230)) / 19.8, a.h / 11.6), e: .5, orb: 3.45 };
}
let res = 1.75, slow = 0, last = performance.now(), fr = [], sp = 0, px = 30, cy = innerHeight / 2, ce = .5; const qa = new THREE.Quaternion(), qb = new THREE.Quaternion(), eu = new THREE.Euler(), Z = new THREE.Vector3(0, 0, 1);
function size() { const w = innerWidth, h = innerHeight, d = Math.min(devicePixelRatio, res); renderer.setPixelRatio(d); renderer.setSize(w, h, false); composer.setPixelRatio(d); composer.setSize(w, h); cam.aspect = w / h; U.uPx.value = h * d / 1000; T.forEach(t => { t.w = null; }); line(); }
function tick(t) {
  const raw = t - last, dt = Math.min(.05, raw / 1000), ease = s => still ? 1 : 1 - Math.exp(-dt * s), k = ease(4.5); last = t; fr.push(raw); if (fr.length > 120) fr.shift(); slow = raw > 21 && raw < 200 ? slow + 1 : Math.max(0, slow - 1); if (slow > 70 && res > 1) { res -= .25; slow = 0; size(); }
  const C = U.uC.value = still ? 1 : t / 1000, busy = V.state === 'thinks'; U.uBoot.value += ((awake ? 1 : .55) - U.uBoot.value) * ease(1.6); U.uV.value += (level() * .9 - U.uV.value) * ease(18); U.uK.value += (busy - U.uK.value) * ease(4); glitch *= Math.exp(-dt * 5); lens.uniforms.uG.value = still ? 0 : glitch;
  if (playing) { const n = (at ?? T0) + dt * (T1 - T0) / 40; if (n >= T1 - 3000) { playing = false; setTime(null); } else setTime(n); } if (!down) { turn.vx *= Math.exp(-dt * 2.5); turn.x += turn.vx * dt * 15; }
  const W = want(), w = innerWidth, h = innerHeight; px += (W.px * zoom - px) * k; cy += (W.a.cy - cy) * k; ce += (W.e + turn.y * .7 - ce) * k; const cd = h / (2 * Math.tan(cam.fov * Math.PI / 360) * px); cam.setViewOffset(w, h, w / 2 - W.a.cx, h / 2 - cy, w, h); cam.position.set(0, Math.sin(ce) * cd, Math.cos(ce) * cd); cam.lookAt(0, 0, 0); cam.updateMatrixWorld();
  sp += dt * (.14 + U.uK.value * .9 + U.uV.value * .5); orb.rotation.y = sp; shells.forEach((q, n) => { q.rotation.z += q.userData.v * dt * (1 + U.uK.value * 3 + U.uV.value * 1.5); q.parent.rotation.z = Math.sin(C * .11 + Math.floor(n / 3) * 2.1) * .22; }); orb.scale.setScalar(orb.scale.x + (W.orb * (1 + U.uV.value * .07) - orb.scale.x) * k);
  const hear_ = V.state === 'listens' ? .55 : V.state === 'hears' ? 1 : 0; ear.material.opacity += (hear_ - ear.material.opacity) * k; ear.quaternion.copy(cam.quaternion); ear.scale.setScalar(orb.scale.x * (1 + V.mic * .16 + Math.sin(C * 2) * .008)); floor.material.uniforms.uA.value += ((Drum.drum ? .35 : view.page === 'memory' ? .16 : 1) - floor.material.uniforms.uA.value) * k;
  for (const r of rings) {
    if (awake) { r.delay -= dt; if (r.delay < 0) r.in += (1 - r.in) * ease(2.6); } const dim = view.item || view.task || view.page !== 'home' ? 0 : 1, u = r.mesh.userData.u; r.dim += (dim - r.dim) * k; u.uIn.value = r.in; u.uA.value = r.dim; r.deco.children.forEach(l => { l.material.opacity = r.dim * r.in; }); r.g.visible = r.dim * r.in > .015;
    eu.set(-Math.PI / 2 + r.tilt + Math.sin(C * .21 + r.rad) * .02, 0, r.roll * .4 + turn.x, 'XYZ'); qa.setFromEuler(eu); { qb.setFromAxisAngle(Z, r.roll * .5 + Math.sin(C * .17 + r.rad * 2) * .012); qa.premultiply(qb); } r.g.quaternion.slerp(qa, k); r.g.scale.setScalar(r.g.scale.x + ((view.task ? 1.3 : 1) - r.g.scale.x) * k);
  }
  if (path) { path.in += (1 - path.in) * ease(2.2); path.m.userData.u.uIn.value = path.in; path.g.rotation.y = turn.x + (1 - path.in) * -1.4 + Math.sin(C * .13) * .03; path.deco.children.forEach(l => { l.material.opacity = path.in; }); }
  if (mem) { const o = view.page === 'memory' && !Drum.drum && !path ? 1 : 0; mem.open += (o - mem.open) * ease(o ? 2.4 : 6); const e = mem.open; mem.g.visible = e > .01; mem.g.rotation.y = turn.x + (1 - e) * 1.2; mem.g.scale.set(.3 + .7 * e, Math.max(.01, e * e), .3 + .7 * e); mem.u.uA.value = e; mem.deco.children.forEach(l => { l.material.opacity = e; }); } U.uHot.value.forEach((h, k) => { h.w += ((hot[k] && !Drum.drum ? 1 : 0) - h.w) * ease(3); });
  const d = Drum.drum; if (d) { const u = d.m.userData.u; u.uIn.value += (1 - u.uIn.value) * ease(3); d.deco.children.forEach(l => { l.material.opacity = u.uIn.value; }); d.spin += (d.to - d.spin) * ease(3.4); d.g.rotation.y = d.spin; }
  bloom.strength = .42 + U.uV.value * .25; if (awake) place(); composer.render(dt); requestAnimationFrame(tick);
}

// ---------- start
for (const n of ['bar', 'card']) new ResizeObserver(() => document.body.style.setProperty('--' + n, $('#' + n).offsetHeight + 'px')).observe($('#' + n));
model(); buildRings(); buildMemory(); news(true); panels(); size(); addEventListener('resize', () => { size(); panels(); if (!noTo) $('#q').placeholder = hint(); }); { const W = want(); px = W.px * .8; cy = W.a.cy; } requestAnimationFrame(tick); warm();
const HELLO = 'The person woke you just now. Greet them for this time of day, and tell the one thing that they must know first: a question that waits for them, or else a problem, or else that all is well.'; let hello = prepare({ event: HELLO }), born = Date.now();
$('#wake').onclick = async () => { if (awake) return; awake = true; try { wakeSound(); } catch { mute(true); } $('#wake').classList.add('off'); document.body.classList.remove('sleep'); fresh = true; panels(); tone(70, .12, 1.8, 'sawtooth', 340); if (Date.now() - born > 12e4) hello = prepare({ event: HELLO }); if (seen()) greet(); else offerTour(); };
async function greet() { const t = await Promise.race([hello, new Promise(r => setTimeout(r, 7000))]); if (V.state === 'off' && !tour && !V.open) { V.at = 0; say(t || plainGreeting()); } }

if (window.early) $('#wake').click(); // a click that came before this code

// ---------- live
let fresh_; setInterval(fresh_ = async () => {
  if (down) return; let N; try { const p = await call('data.json'); if (p.status === 401) return V.on.locked?.(); if (!p.ok) throw 0; N = await p.json(); } catch { if (++lost === 8) V.on.trouble('I get no new facts. My server gives no answer.'); return; } lost = 0; if (at != null) return;
  const same = JSON.stringify(N.runs) === JSON.stringify(D.runs), v = view; D = N; buildMemory(); if (!same) { model(); buildRings(); view = { ...v, task: v.task && R.find(r => r.id === v.task.id) || null, item: v.item && (v.old ? v.item : byId.get(v.item.id)) || null }; if (v.item && !view.item) { Drum.close(); } if (view.item && !v.old && (!view.item.end || !v.item.end)) inside(true); else if (Drum.drum) Drum.drum.i = view.item; news(); line(); }
  if (!story) panels(); tags(); tellNews();
}, 4000);
canvas.addEventListener('webglcontextlost', () => console.error('Graphics lost'));
// For the tests of this page.
window.J = { V, hear, deal: () => deal, say, card: c => { deal = c; dealCard(); }, set: f => { f(D); panels(); }, back, moment, replay, view: () => ({ page: view.page, task: view.task?.name, item: view.item?.name, project: view.project, old: view.old?.name, seen: Drum.drum?.seen, moments: Drum.drum?.list.length, at }), runs: () => R, go: (r, k) => go(R[r], k == null ? null : R[r].items[k]), home: () => go(), memory: () => go(null, null, { page: 'memory' }), old: openOld, recall, all: () => mem?.all || [], time: f => setTime(T0 + f * (T1 - T0)), centre: () => { const a = area(), [x, y] = proj(orb.getWorldPosition(new THREE.Vector3())); return { x, y, cx: a.cx, cy: a.cy, px, orb: orb.scale.x * px * 2 }; }, fps: () => Math.round(1000 / (fr.reduce((a, b) => a + b) / fr.length)), res: () => res, mem: () => ({ ...renderer.info.memory }), tour: () => tour && { n: tour.n, of: tour.list?.length, away: !!tour.away }, tell: t => { queue.push(t); tellNews(); }, rebuild: () => { model(); buildRings(); } };
