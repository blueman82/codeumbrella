// The first screen: each task is a stream of light. It comes in from the left, stops at Hollis for question 1, goes round for the build,
// comes back for question 2, and falls into the history. On a phone it comes in from the top.
import { THREE, scene, cam, renderer, clamp, over } from './stage.js';
import { way, Q1, Q2 } from './way.js';
import { STREAMS, boxHeight, headText, writeText } from './first.js';
const smooth = THREE.MathUtils.smoothstep, K = 3.2, color = c => new THREE.Color(c), YOU = color('#ff6a1c'), BAD = color('#ff2f7d'), OK = color('#8effa8');
export const TINT = ['#5fc9ff', '#a99bff', '#6fe0e8', '#7f8dff', '#c79bff', '#9fb8d8']; // one colour for each project

// On a wide page, the history has the pixels below FOOT, and the names at the right start at TOP.
// With the class `deep`, for example at an earlier time of the slider, they start at 112.
const FOOT = 176, TOP = 76;

// ---------- the light of one task: threads, dots that go along them, and a head
const PATH = `uniform vec3 uA; uniform vec4 uB; uniform vec3 uC; uniform float uT, uHead, uDam, uDim, uFade, uGap, uTall, uBase; uniform vec3 uCol;
vec3 path(float s){ vec3 p; if(s<${Q1}){ float t=1.-s/${Q1}; p=vec3(uA.x*t, uA.y*smoothstep(.04,.96,t), uA.z*sin(t*3.1416)); }
 else if(s<${Q2}){ float t=(s-${Q1})/${Q2 - Q1}, a=uB.y+uB.z*cos(t*3.1416), r=uB.x*pow(max(sin(t*3.1416),0.),.85); p=vec3(r*cos(a),r*sin(a),uB.w*sin(t*3.1416)); }
 else { float t=(s-${Q2})/${(1 - Q2).toFixed(4)}; p=vec3(uC.x*(1.-pow(max(1.-t,0.),1.6)),uC.y*pow(t,1.9),uC.z*sin(t*3.1416)); }
 return uTall>.5&&s<${Q2}?vec3(p.y,-p.x,p.z):p; }
vec3 thread(float s, vec2 o){ vec3 p=path(s); float w=mix(.012,.13,smoothstep(.3,3.2,length(p))); float a=o.x+s*9.+uT*.12+sin(s*13.+o.x*2.+uT*.3)*.5; return p+vec3(cos(a),sin(a),cos(a*1.7))*w*o.y; }`;
const HEART = `float core=mix(.015,1.,smoothstep(.25,2.1,length(p)));float gone=smoothstep(${Q2 - .002},${Q2 + .004},s)*(1.-smoothstep(${Q2 + .004},${Q2 + .02},uHead));core*=1.-gone;core*=mix(1.,step(.45,fract(s*34.)),uGap);`;
const LINES = { v: `${PATH} attribute vec3 a; varying float vB; void main(){ float s=a.x; vec3 p=thread(s,a.yz); ${HEART} float on=1.-smoothstep(uHead-.01,uHead+.002,s), near=exp(-max(uHead-s,0.)*(12.+uDam*8.))*on;
  float run=pow(fract(s*4.-uT*.22*(1.-uDam)+a.y*.7),6.); vB=(on*(.11+run*.24)+near*(.24+uDam*.5)+uBase)*core*uDim*uFade*smoothstep(0.,.05,s); gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.); }`,
  f: 'uniform vec3 uCol; varying float vB; void main(){ gl_FragColor=vec4(uCol*vB,1.); }' };
const DOTS = { v: `${PATH} uniform float uPx; attribute vec4 a; varying float vB; void main(){ float q=fract(a.x+uT*(.016+a.w*.03)); float s=uHead*pow(q,1./(1.+uDam*2.5)); vec3 p=thread(s,vec2(a.y,a.z)); ${HEART}
  vB=(.12+a.w*.75)*min(1.,.12+uHead*1.8)*core*uDim*uFade*smoothstep(0.,.05,s)*(1.-smoothstep(.94,1.,q)); vB+=uDam*exp(-(uHead-s)*30.)*.5*uFade*mix(.2,1.,smoothstep(.1,1.,length(p))); vec4 m=modelViewMatrix*vec4(p,1.); gl_Position=projectionMatrix*m; gl_PointSize=uPx*(.018+.05*pow(a.w,5.))/-m.z; }`,
  f: 'uniform vec3 uCol; varying float vB; void main(){ float r=length(gl_PointCoord-.5); gl_FragColor=vec4(mix(uCol,vec3(1.),.35)*vB*(1.-smoothstep(.05,.5,r)),1.); }' };
const HEAD = { v: `${PATH} uniform float uPx; varying float vB; void main(){ vB=mix(.3,1.,smoothstep(.1,1.,length(path(uHead)))); /* the middle of the ball stays dim */ vec4 m=modelViewMatrix*vec4(path(uHead),1.); gl_Position=projectionMatrix*m; gl_PointSize=uPx*.62/-m.z; }`,
  f: 'uniform vec3 uCol; uniform float uDim, uFade; varying float vB; void main(){ float r=length(gl_PointCoord-.5)*2.; gl_FragColor=vec4((mix(uCol,vec3(1.),1.-smoothstep(0.,.16,r))*exp(-r*r*26.)*1.6+uCol*exp(-r*5.)*.35)*(1.-smoothstep(.6,1.,r))*uDim*uFade*vB,1.); }' };
const add = { blending: THREE.AdditiveBlending, transparent: true, depthTest: false, depthWrite: false }, TH = 40, SEG = 330, PTS = 1900, uPx = { value: 1 }, uTall = { value: 0 };
const lineA = new Float32Array(TH * SEG * 6); { let k = 0; for (let i = 0; i < TH; i++) for (let j = 0; j < SEG; j++) for (const e of [j, j + 1]) lineA.set([e / SEG, i * 2.39996, Math.sqrt((i + .5) / TH)], 3 * k++); }
const dotA = new Float32Array(PTS * 4).map((_, i) => [Math.random(), Math.random() * 6.283, Math.sqrt(Math.random()), Math.random()][i % 4]);
const geo = (a, n) => { const g = new THREE.BufferGeometry(); g.setAttribute('a', new THREE.BufferAttribute(a, n)); g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(a.length / n * 3), 3)); return g; };
const BITS = [[THREE.LineSegments, LINES, geo(lineA, 3)], [THREE.Points, DOTS, geo(dotA, 4)], [THREE.Points, HEAD, geo(new Float32Array(1), 1)]], group = new THREE.Group(), v3 = new THREE.Vector3(); group.scale.setScalar(K); scene.add(group);

const DAY = 864e5, noon = t => new Date(t).setHours(12, 0, 0, 0), GATE = { look_at_tests: ['Question 1 of 2', 'Yes, they are right', 'Show me the tests'], look_at_tasks: ['Question 1 of 2', '', 'Read the list'], approval: ['Question 2 of 2', 'Yes, merge it', 'Show me the change'], approve_goal: ['Question 2 of 2', '', 'Read the change'] };

// `h` gives what the page knows: el, still, narrow(), dur, usd, brief, question, act(name, run).
export function streams(h) {
  const { el, still } = h, box = el('div'), make = (t, id) => { const e = el(t); e.id = id; box.append(e); return e; }; box.id = 'home'; document.querySelector('#tags').after(box);
  const sum = make('nav', 'sum'), menu = make('nav', 'menu'), names = make('div', 'names'), queue = make('button', 'queued'), calm = make('div', 'calm'), gate = make('section', 'gate'), rows = make('div', 'rows'), day = make('div', 'day'), past = make('canvas', 'past');
  // The stopped tasks with no stream: at the right above the history, or below the rows of the streams.
  const small = make('section', 'rest'), smallHead = el('h2'), smallRows = el('div'); small.append(smallHead, smallRows); small.hidden = true; let smallKey = '';
  const settle = () => { const home = h.narrow() ? rows : box; if (small.parentElement !== home) home.append(small); };
  const put = (n, x) => { if (n.textContent !== x) n.textContent = x; };
  // A name of a stream and a row of a list have the same parts.
  const entry = (e, id) => { e.append(el('b'), el('small')); e.lastChild.append(el('em'), el('span')); e.onclick = () => h.act('open', id); return e; };
  const fill = (e, r, words) => { const [b, s] = e.children; put(b, r.name); put(s.firstChild, r.sub || ''); put(s.lastChild, words); };
  sum.setAttribute('aria-label', 'The factory at this moment'); menu.setAttribute('aria-label', 'More of the factory'); queue.onclick = () => h.act('queue'); gate.setAttribute('role', 'status'); gate.inert = true; past.setAttribute('role', 'img'); past.setAttribute('aria-label', 'Your history. One column is one day. Green merged, pink stopped. A click opens my memory.');
  let S = [], first = true, F = { asks: [], at: null }, slots = 3, front = 0, burst = 0, flash = 0, V = { w: 1, h: 1, px: 1, cx: 0, cy: 0 }, days = [], dayKey = '', dirty = true, hot = -1, sumKey = '', gateKey = '', seen = 0, vis = 0, tap = -1, touch = false, held, foot0 = 102;

  // ---------- the tasks
  function start(r) {
    const v = x => ({ value: x }), u = { uA: v(new THREE.Vector3()), uB: v(new THREE.Vector4()), uC: v(new THREE.Vector3()), uT: v(Math.random() * 9), uHead: v(first || F.at != null ? r.p : 0), uDam: v(0), uDim: v(.5), uFade: v(0), uGap: v(0), uBase: v(.02), uCol: v(color(r.tint)), uPx, uTall };
    const bits = BITS.map(([T, s, g]) => { const m = new T(g, new THREE.ShaderMaterial({ ...add, uniforms: u, vertexShader: s.v, fragmentShader: s.f })); m.frustumCulled = false; group.add(m); return m; }), tag = el('button', 'name'), row = el('button');
    for (const e of [tag, row]) entry(e, r.id); names.append(tag); rows.insertBefore(row, small.parentElement === rows ? small : null);
    let slot = 0; while (S.some(t => t.slot === slot)) slot++; const t = { id: r.id, u, bits, tag, row, slot, own: color(r.tint) }; S.push(t); return t;
  }
  function end(t) { t.bits.forEach(b => { b.removeFromParent(); b.material.dispose(); }); t.tag.remove(); t.row.remove(); S = S.filter(x => x !== t); }
  // The facts, each four seconds or when the person moves the time. A task keeps its line and its name, so nothing jumps.
  function update(f) {
    const was = F.at; F = f; const l = f.list.slice(0, STREAMS), jump = first || f.at !== was;
    for (const t of [...S]) if (!l.some(r => r.id === t.id) && !t.leave) { const done = !jump && f.at == null && f.done(t.id); t.leave = done ? 4.5 : .8; if (done) { t.mood = 'done'; t.p = 1; t.words = 'Merged'; } else if (jump && f.at != null) end(t); }
    l.forEach(r => { let t = S.find(t => t.id === r.id); if (t?.leave) { end(t); t = null; } t ||= start(r); Object.assign(t, { p: r.p, mood: r.mood, words: r.words, sub: r.sub, name: r.name }); if (jump) t.u.uHead.value = t.p; });
    S.forEach(tell); slots = S.every(t => t.slot < 3) ? 3 : Math.max(slots, ...S.map(t => t.slot + 1)); // the lines go near each other again only when there is space
    first = false; stoppedList(); history(); question(); head();
  }
  // The rows change only when the tasks change, so the scroll position and the keyboard position stay.
  function stoppedList() {
    const l = F.rest, key = l.map(r => r.id).join(); settle(); small.hidden = !l.length; small.style.visibility = F.drawer ? 'hidden' : ''; put(smallHead, headText(l.length, F.list.some(r => r.mood === 'stopped')));
    if (key !== smallKey) { smallKey = key; smallRows.replaceChildren(...l.map(r => entry(el('button', 'old'), r.id))); }
    l.forEach((r, k) => { const e = smallRows.children[k]; fill(e, r, r.words); e.lastChild.firstChild.title = r.sub || ''; });
  }
  const cls = t => ({ ask: ' you', stopped: ' bad', repair: ' bad', done: ' ok', silent: ' bad' })[t.mood] || '';
  function tell(t) { for (const e of [t.tag, t.row]) { fill(e, t, t.words.replace(/ (min|h|s)$/, '\u00a0$1')); e.lastChild.firstChild.style.color = '#' + t.own.getHexString(); } t.tag.className = 'name' + cls(t) + (t.one || ''); t.row.className = cls(t).trim(); t.row.style.setProperty('--k', { ask: '#e8693f', stopped: '#ff6b98', repair: '#ff6b98', done: '#8effa8' }[t.mood] || '#' + t.own.getHexString()); t.h = 0; }

  // ---------- the words: the counts, the doors to the lists, and the question
  function head() {
    const key = JSON.stringify([F.counts, F.menu, F.queue, F.quiet, F.drawer, h.narrow()]); if (key === sumKey) return; sumKey = key; const b = ([n, x, c, a]) => { const e = el('button', c); if (n !== '') e.append(el('b', '', n)); e.append(el('span', '', x)); e.onclick = () => h.act(a); if (a === F.drawer) e.classList.add('on'); return e; };
    sum.replaceChildren(...F.counts.map(b)); menu.replaceChildren(...F.menu.map(b)); const dots = el('i'); dots.style.width = Math.min(F.queue, 26) * 11 + 'px'; queue.replaceChildren(el('b', '', F.queue), ` ${F.queue === 1 ? 'task' : 'tasks'} in the queue`, dots); queue.hidden = !F.queue; calm.replaceChildren(el('b', '', 'All is quiet'), el('span', '', F.queue ? `No task is at work. ${F.queue} ${F.queue === 1 ? 'waits' : 'wait'} in the queue.` : 'No task is at work.')); calm.classList.toggle('on', F.quiet);
    sum.classList.remove('tight'); const logo = document.querySelector('#logo'); logo.classList.remove('low'); const mark = logo.getBoundingClientRect(), n = h.narrow(), hits = () => mark.width > 0 && sum.getBoundingClientRect().right > mark.left - 20; sum.classList.toggle('tight', n ? sum.offsetHeight > 50 : hits()); logo.classList.toggle('low', !n && hits()); foot0 = n ? sum.offsetTop + sum.offsetHeight : 0; // more counts get smaller, and then the logo goes below them
  }
  // The buttons change only when the question changes, so a click always goes to the question that the person sees.
  let tall = {}, most = 0;
  function question() {
    const l = F.asks, r = l.find(r => r.id === front) || l[0], old = seen; front = seen = r?.id || 0; if (front !== old) h.act('front', front); gate.classList.toggle('on', !!r); gate.inert = !r; box.classList.toggle('asks', !!r); box.classList.toggle('more', S.length > 1); S.forEach(t => t.row.classList.toggle('front', t.id === front)); if (!r) { gateKey = ''; return; } const key = JSON.stringify([innerWidth, ...[r, ...l].map(r => [r.open.id, r.open.judge, r.open.checks, r.name])]); if (key === gateKey) return; gateKey = key;
    const had = front === old && gate.contains(document.activeElement) ? [...gate.querySelectorAll('button')].indexOf(document.activeElement) : -1; most = 0; for (const o of l) if (o !== r) { ask(o, l); most = Math.max(most, gate.offsetHeight); } const f = ask(r, l); // the space of the highest question, so the next one does not move the ball
    if (front !== old) { f.inert = true; setTimeout(() => { f.inert = false; }, 1200); } else if (had >= 0) [...gate.querySelectorAll('button')][had]?.focus(); // a click for the question before must not go to this one
  }
  function ask(r, l) {
    const i = r.open, [n, can, see] = GATE[i.step] || ['A question', '', 'Look at it'], yes = r.hidden ? '' : can, more = l.length - 1, top = el('i', '', n + (more ? '. ' : '')), f = el('div'), b = (x, a, c) => { const e = el('button', c, x); e.onclick = () => h.act(a, r.id); f.append(e); }, PART = 'The text is very long, so I read only its first part.', all = r.hidden ? '' : (i.judge || '').replace(PART, '').replace(/^\s*[-*•] +/gm, '').trim(), short = all && h.brief(all, 170), text = r.hidden ? 'The text of this project is hidden.' : all ? short + (short.length < all.length ? ' There is more to read.' : '') + (i.judge.includes(PART) ? ` ${PART}` : '') : yes ? 'I have no summary of it. Read it before you answer.' : '';
    if (more) { const e = el('button', 'next', `${more} more ${more === 1 ? 'task waits' : 'tasks wait'} for you`); e.onclick = () => { front = l[(l.indexOf(r) + 1) % l.length].id; gateKey = ''; question(); }; top.append(e); }
    const write = writeText(i.step, r.hidden); if (yes) { b(yes, 'yes', 'yes'); b('No, send it back', 'no'); } b(see, 'see', yes ? '' : 'yes'); gate.replaceChildren(top, el('b', '', r.name), el('p', '', h.question(i)), ...(text ? [el('p', 'why', text)] : []), ...(yes ? [] : [el('p', 'why', 'Answer this one in the factory chat.')]), ...(write ? [el('p', 'why', write)] : []), f); return f;
  }

  // ---------- the history: one column for each day, from the records. Green merged, pink stopped.
  function history() {
    const all = F.runs, key = `${all.length} ${all.filter(r => over(r[1])).length} ${noon(Date.now())}`; if (key === dayKey || !all.length) return; dayKey = key; dirty = true; const m = new Map(), end = r => noon(r[7] || r[0]), to = noon(Date.now()); let t = Math.max(Math.min(...all.map(end)), to - 89 * DAY);
    for (t = noon(t); t <= to; t = noon(t + DAY)) m.set(t, { t, ok: 0, bad: 0, usd: 0 }); for (const r of all) { const d = m.get(end(r)); if (!d) continue; if (r[1] === 'Done') d.ok++; else if (r[1] === 'Stopped') d.bad++; else continue; d.usd += r[2]; } days = [...m.values()];
  }
  function draw() {
    const g = past.getContext('2d'), d = Math.min(2, devicePixelRatio), w = past.clientWidth, H = past.clientHeight; if (!w || !days.length) return; dirty = false; past.width = w * d; past.height = H * d; g.setTransform(d, 0, 0, d, 0, 0); g.font = '14.5px "Avenir Next",system-ui';
    const base = H - 20, step = w / days.length, bw = Math.max(2, Math.min(26, step * .56)), u = Math.min(5, (base - 3) / Math.max(6, ...days.map(x => x.ok + x.bad))), today = days.at(-1); let month = '', edge = -1e3;
    days.forEach((r, i) => { const x = i * step + (step - bw) / 2, name = new Date(r.t).toLocaleString('en-GB', { month: 'long' }); let y = base; for (const [n, c] of [[r.ok, '#8effa8'], [r.bad, '#ff6b98']]) for (let k = 0; k < n; k++) { const last = flash > 0 && r === today && c === '#8effa8' && k === n - 1; g.globalAlpha = last || i === hot ? 1 : r === today ? .8 : .42; g.fillStyle = c; y -= u; g.shadowColor = c; g.shadowBlur = last ? 16 : 0; g.fillRect(x, y, bw, Math.max(1, u - 1)); } g.shadowBlur = 0; if (name !== month) { month = name; g.globalAlpha = .9; g.fillStyle = '#b4d3e4'; if (x > edge + 80 && x < w - 60 - g.measureText(name).width) { g.fillText(name, x, H - 3); edge = x; } } });
    g.globalAlpha = .9; g.fillStyle = '#b4d3e4'; g.textAlign = 'right'; g.fillText('Today', w, H - 3); g.textAlign = 'left'; g.globalAlpha = .3; g.fillRect(0, base, w, 1); g.globalAlpha = 1;
  }
  const say = (s, ms) => { day.textContent = s; clearTimeout(say.t); if (ms) say.t = setTimeout(() => { day.textContent = ''; }, ms); };
  past.onpointermove = past.onpointerdown = e => { touch = e.pointerType === 'touch'; const i = clamp(Math.floor(e.offsetX / past.clientWidth * days.length), 0, days.length - 1), d = days[i]; if (!d) return; hot = say.last = i; dirty = true; say(`${new Date(d.t).toLocaleString('en-GB', { day: 'numeric', month: 'long' })}: ${d.ok} merged${d.bad ? `, ${d.bad} stopped` : ''}${d.usd ? `, ${h.usd(d.usd)}` : ''}`); };
  past.onpointerleave = e => { if (e.pointerType === 'touch') return setTimeout(() => { if (hot === say.last) { hot = tap = -1; dirty = true; say(''); } }, 4000); hot = -1; dirty = true; say(''); }; past.onclick = () => { if (!touch || tap === say.last) return h.act('memory'); tap = say.last; }; // on a phone, the first tap shows the day

  // ---------- where the light goes. All sizes come from the window, as pixels.
  function room() { const H = V.h = innerHeight; V.w = innerWidth; const size = `${V.w} ${H}`, high = F.asks.length ? gate.offsetHeight : 0; if (tall.size !== size || !high) tall = { size, high }; tall.high = Math.max(tall.high, high, F.asks.length ? most : 0); // the next question can be shorter, and the ball does not move for that
    const n = h.narrow(), foot = Math.max(n ? 178 : FOOT, box.classList.contains('talk') ? document.querySelector('#bar').offsetHeight + 34 : 0), top = n ? foot0 + 26 : 74; const r = { w: V.w, top, foot, b: n && F.asks.length && gate.offsetTop ? gate.offsetTop + high - tall.high + 18 : H - foot - (n ? Math.min(H * .3, 262) : Math.max(168, gate.classList.contains('on') ? tall.high + 10 : 0)), cx: V.w / 2 }; if (F.drawer && held?.key === size) r.b = held.b; else held = { key: size, b: r.b }; return r; } // an open list does not move the ball
  function place(t) {
    const n = slots, k = t.slot / (n - 1), T = h.narrow(), q = V.px * K, u = t.u, half = T ? .92 : .6, side = Math.min(V.cx, V.w - V.cx), low = V.h - FOOT - 92, high = document.body.classList.contains('deep') ? 226 : 190;
    u.uA.value.set(T ? -(V.cy - foot0 - 8) / q : -(V.cx - 8) / q, T ? (1 - 2 * k) * side * .8 / q : (V.cy - (high + (low - high) * k)) / q, (k - .4) * 3);
    const far = T ? V.h - V.foot - Math.min(V.h * .3, 262) + 18 - V.cy : Math.min(side * .6, side - 292, (V.cy - 96) / .56); u.uB.value.set(Math.max(40, far) / q, half - 2 * half * k, Math.min(.26, 1.05 / n), (.5 - k) * 2.4); u.uC.value.set((V.w - (T ? 24 : 44) - V.cx) / q, (V.cy - (V.h - 122)) / q, .6);
  }
  function at(s, t, v = v3) {
    const A = t.u.uA.value, B = t.u.uB.value, C = t.u.uC.value, P = Math.PI; if (s < Q1) { const k = 1 - s / Q1; v.set(A.x * k, A.y * smooth(k, .04, .96), A.z * Math.sin(k * P)); } else if (s < Q2) { const k = (s - Q1) / (Q2 - Q1), a = B.y + B.z * Math.cos(k * P), r = B.x * Math.max(0, Math.sin(k * P)) ** .85; v.set(r * Math.cos(a), r * Math.sin(a), B.w * Math.sin(k * P)); } else { const k = (s - Q2) / (1 - Q2); v.set(C.x * (1 - Math.max(0, 1 - k) ** 1.6), C.y * k ** 1.9, C.z * Math.sin(k * P)); }
    if (uTall.value && s < Q2) v.set(v.y, -v.x, v.z); v.multiplyScalar(K).project(cam); return [(v.x + 1) / 2 * innerWidth, (1 - v.y) / 2 * innerHeight];
  }
  // Two names never lie on each other: each side goes from the top to the bottom, and a name moves down if there is no space.
  function label() {
    const L = [], R = [], W = V.w; for (const t of S) { const left = t.p < Q1 + .01, [x, y] = at(left ? .035 : clamp(t.u.uHead.value, Q1 + .02, (Q1 + Q2) / 2), t), side = V.cx + Math.sqrt(Math.max(0, V.r ** 2 - (y - V.cy) ** 2)); /* the name goes with the light, and never on the ball */ t.h ||= t.tag.offsetHeight; (left ? L : R).push({ t, x: left ? 28 : Math.min(W - 262, Math.max(x + 30, side + 16)), y: left ? y - t.h - (t.mood === 'ask' ? 32 : 20) : y - t.h / 2 }); }
    // The small list takes the lower part of the right side, and the names end above it. It also stays above a question that gets to it.
    const free = V.h - FOOT - TOP; let under = 0; if (h.narrow() || small.hidden) small.style.bottom = small.style.maxHeight = ''; else { const lift = F.asks.length && gate.offsetLeft + gate.offsetWidth / 2 > small.offsetLeft ? Math.max(0, V.h - gate.offsetTop - (FOOT - 8)) : 0; small.style.bottom = `${FOOT + lift}px`; small.style.maxHeight = `${boxHeight(free - lift, R.length)}px`; under = lift + small.offsetHeight + 4; }
    for (const l of [L, R]) { const cut = l === L ? 48 : under, space = free - cut, one = l.length * 90 > space ? l.length * 70 > space ? ' one tiny' : ' one' : ''; for (const q of l) if ((q.t.one || '') !== one) { q.t.one = one; q.t.tag.className = 'name' + cls(q.t) + one; q.t.h = q.t.tag.offsetHeight; } l.sort((a, b) => a.y - b.y); let y = document.body.classList.contains('deep') ? 112 : TOP; for (const q of l) y = (q.y = Math.max(q.y, y)) + q.t.h + 4; y = V.h - FOOT - cut; for (const q of [...l].reverse()) { q.y = Math.min(q.y, y - q.t.h); y = q.y - 4; } }
    const top = F.asks.length ? gate.offsetTop : 1e4, side = gate.offsetLeft + gate.offsetWidth / 2 + 14; for (const q of R) if (q.y + q.t.h > top) q.x = clamp(Math.max(q.x, side), q.x, W - 262); // a name never lies on the question
    for (const { t, x, y } of [...L, ...R]) { t.tag.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`; const under = F.drawer && x > W / 2; /* an open list lies over the names at the right */ t.tag.style.visibility = under ? 'hidden' : ''; t.tag.style.opacity = t.leave && t.mood !== 'done' ? 0 : F.asks.length && !['ask', 'stopped', 'repair'].includes(t.mood) ? .62 : 1; }
  }
  function frame(dt, view, show, gain, lit) {
    vis = show; group.visible = show > .01; box.classList.toggle('off', show < .5); box.inert = show < .5; if (!group.visible) return; Object.assign(V, view, { foot: room().foot }); uTall.value = h.narrow() ? 1 : 0; uPx.value = renderer.domElement.height * 2.166 * K * (uTall.value ? 1.3 : 1);
    const k = 1 - Math.exp(-dt * 4), a0 = F.asks.length && F.at == null; burst = Math.max(0, burst - dt / 1.6); if (flash > 0 && (flash -= dt) <= 0) dirty = true;
    for (const t of [...S]) {
      const u = t.u, ask = t.mood === 'ask', bad = t.mood === 'stopped' || t.mood === 'repair', rest = ['busy', 'silent', 'stopped'].includes(t.mood), step = t.p - u.uHead.value; if (t.leave) { t.leave -= dt; if (t.leave <= 0) { end(t); continue; } } place(t);
      u.uT.value += dt * (still ? 0 : ask || rest ? .6 : 1); /* each stream moves at all times. One with no work of this moment has slower light, and breathes */ if ((ask || rest) && !still) t.breath = (t.breath || 0) + dt * 1.7; u.uHead.value += t.mood === 'done' ? Math.min(step, dt * .09 + step * dt * .9) : step * (1 - Math.exp(-dt * (still ? 60 : F.at != null ? 9 : 1.6))); if (t.mood === 'done' && !t.fell && u.uHead.value > .975) { t.fell = true; flash = 4; dirty = true; dayKey = ''; history(); }
      u.uDam.value += ((ask ? 1 : 0) - u.uDam.value) * k; u.uGap.value = t.mood === 'silent' ? 1 : 0; u.uDim.value += (((ask || rest ? 1 + .3 * Math.sin(t.breath || 0) : 1) * (ask ? t.id === front ? .62 : .42 : bad ? .6 : t.mood === 'done' ? .85 : t.mood === 'busy' ? .26 : a0 ? .16 : lit === t.id ? .9 : .55)) - u.uDim.value) * k; u.uBase.value += ((slots > 4 ? .014 : .024) - u.uBase.value) * k;
      t.in = Math.min(1, (t.in || 0) + dt * 1.2); u.uFade.value = (t.leave ? Math.min(1, t.leave / (t.mood === 'done' ? 1.5 : .8)) : t.in) * show * gain; u.uCol.value.lerp(ask ? YOU : bad ? BAD : t.mood === 'done' ? OK : t.own, k);
    }
    label(); if (dirty) draw();
  }
  addEventListener('resize', () => { dirty = true; S.forEach(t => { t.h = 0; }); sumKey = ''; head(); settle(); });
  // For the click robot: the pixels from each name to the drawn part of its stream.
  const gaps = () => S.filter(t => !t.leave && t.tag.offsetWidth).map(t => { const b = t.tag.getBoundingClientRect(); let d = 1e9; for (let s = .03; s <= t.u.uHead.value; s += .01) { const [x, y] = at(s, t); d = Math.min(d, Math.hypot(Math.max(b.left - x, 0, x - b.right), Math.max(b.top - y, 0, y - b.bottom))); } return [t.name, Math.round(d)]; });
  return { update, frame, room, gaps, asks: () => F.asks.length, burst: () => burst, cheer: () => { burst = 1; }, spot: id => { const t = S.find(t => t.id === id); return t && at(t.u.uHead.value, t).slice(); },
    talk: on => { box.classList.toggle('talk', on); }, hit: (x, y) => { if (vis < .5) return; let near = 20, id; for (const t of S) if (!t.leave) for (let s = .03, tip = t.u.uHead.value; s < tip + .012; s += .012) { const [a, b] = at(Math.min(s, tip), t), d = Math.hypot(a - x, b - y); if (d < near) { near = d; id = t.id; } } return id; }, debug: () => S.map(t => ({ id: t.id, name: t.name, mood: t.mood, p: +t.p.toFixed(3), head: +t.u.uHead.value.toFixed(3), slot: t.slot, words: t.words })) };
}
