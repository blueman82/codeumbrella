// The view of a goal: its tasks flow into the ball, in the sequence in which they wait for each other. A click on a task moves them into a list, with the text of that task.
// Each text comes from a task or a worker, so it goes on the page as text only.
import { call } from './voice.js';
import { markdown } from './files.js';

const NS = 'http://www.w3.org/2000/svg', COLOR = { ok: '#8effa8', work: '#ffffff', dead: '#9fb8d8', bad: '#ff6b98', ask: '#e8693f', later: '#7fb4c4' };
export function goals({ el, button, dur, usd, many, still, phone, leave, openTask, openPlan, propose, blip, whoosh, hue }) {
  const box = el('section'), shut = button('Close', leave, 'way fx'), back = el('div', 'p gl'), head = el('div', 'gh'), list = el('div', 'gs'), inner = el('div', 'gi'), text = el('div', 'p gt s'), lines = document.createElementNS(NS, 'svg'), glow = el('canvas'), pen = glow.getContext('2d'), cards = new Map();
  box.id = 'goal'; box.hidden = true; box.setAttribute('aria-label', 'A goal and its tasks'); text.tabIndex = 0; lines.setAttribute('aria-hidden', 'true'); list.append(inner); box.append(glow, lines, back, head, list, text, shut); document.body.append(box);
  const words = t => { const e = el('div', 'text'); e.append(...markdown(el, t)); return e; };
  let id = '', g = null, sel = null, last = '', mode = '', born = 0, turn = 0, drawn = 0, lit = false;
  const spent = t => t.seconds ? `${dur(t.seconds * 1000)}, ${usd(t.dollars)}` : '', small = t => t.state === 'ok' ? spent(t) : t.state === 'work' ? [t.step, t.since && dur(Date.now() - t.since)].filter(Boolean).join(', ') : t.state === 'dead' ? t.step : t.state === 'ask' ? t.step.replace(/^Question: (.)/, (_, c) => c.toUpperCase()) : t.why;
  const green = () => !g.conductor || g.merged; // green is for merged work only
  const EX = { ok: 'good', bad: 'bad', not: 'not run', later: 'not tried' }, test = () => g.test == null ? 'not done' : g.test ? 'good' : 'bad', tried = () => { const l = g.examples, n = s => l.filter(x => x.state === s).length; return !l.length ? 'none' : n('later') === l.length ? 'not tried' : `${n('ok')} of ${l.length} good`; };
  const end = () => [['Full test', test(), g.test == null ? 'later' : g.test ? 'ok' : 'bad'], [g.examples.length ? many(g.examples.length, 'example') : 'Examples', tried(), g.examples.some(x => ['bad', 'not'].includes(x.state)) ? 'bad' : g.examples.length && g.examples.every(x => x.state === 'ok') ? 'ok' : 'later'], ['Your yes', g.merged ? 'merged' : 'then it merges', g.merged ? 'ok' : g.asks ? 'ask' : 'later']];

  // ---------- the parts
  const todo = l => { const e = el('div', 'gy'); l.slice(0, 3).forEach((y, k) => { const r = el('div'), p = el('p'); p.append(el('b', '', k ? '' : 'You: '), k ? y.text[0].toUpperCase() + y.text.slice(1) : y.text); r.append(p); if (y.do !== 'chat' || sel == null) r.append(button(y.do === 'resume' ? 'Start it again' : 'Look at it', () => y.do === 'resume' ? propose({ do: 'resume', task: y.task }) : y.do === 'chat' ? pick(0) : openTask(y.task), k ? 'link' : 'go')); e.append(r); }); if (l.length > 3) e.append(el('p', 'far', `And ${l.length - 3} more.`)); if (l.length > 1) e.append(el('p', 'near', `And ${l.length - 1} more, in the list.`)); return e; };
  function card(n) { let c = cards.get(n); if (!c) { c = button('', () => pick(n), 'gk'); cards.set(n, c); inner.append(c); } return c; }
  const parts = () => [...box.querySelectorAll('button,a,h2')].filter(e => e.offsetParent);
  function draw() {
    // A new part takes the place of an old one, so the keyboard stays where it was.
    if (!lit) { lit = true; requestAnimationFrame(shine); } const on = document.activeElement, held = box.contains(on) && on.textContent; drawn = Date.now(); box.style.setProperty('--hue', hue(id)); box.style.setProperty('--done', green() ? COLOR.ok : hue(id));
    head.replaceChildren(el('h1', '', g.title), el('p', 'gc', g.merged ? 'Merged' : `${g.done} of ${many(g.tasks.length, 'task')} complete`), ...(g.page ? [button('The plan page', () => openPlan(id, 'plan.md'), 'link')] : []), ...(g.you.length && (sel == null || phone()) ? [todo(g.you)] : []));
    g.tasks.forEach(t => { const c = card(t.n), s = small(t); c.className = `gk ${t.state}`; c.setAttribute('aria-pressed', sel === t.n); c.replaceChildren(el('b', '', `${t.n}. ${t.title}`), el('i', '', t.word), ...(s ? [el('small', '', s)] : [])); });
    const c = card(0); c.className = 'gk then'; c.setAttribute('aria-pressed', sel === 0); c.replaceChildren(el('b', '', 'Then'), ...(g.conductor ? end().map(([a, b, s]) => { const r = el('span', s, a); r.append(el('i', '', b)); return r; }) : [el('span', '', 'Each task merges by itself.')]));
    box.querySelectorAll('.gate').forEach(x => x.remove()); if (g.conductor) end().forEach(([a, b, s], k) => { const e = button('', () => pick(0), `gate ${s}`); e.append(el('b', '', a), b); if (k === 1) e.classList.add('up'); box.append(e); });
    if (sel != null) read(); place(); if (held && (!on.isConnected || !on.offsetParent)) (parts().find(e => e.textContent === held) || shut).focus({ preventScroll: true });
  }
  const top = s => { const h = el('h2', '', s); h.tabIndex = -1; return h; };
  function read() {
    const t = g.tasks.find(t => t.n === sel), dl = el('dl'), fact = (a, b) => { if (b) dl.append(el('dt', '', a), typeof b === 'string' ? el('dd', '', b) : b); }, l = [], y = text.scrollTop;
    if (t) {
      const mine = g.you.filter(y => y.n === t.n), need = t.needs.map(n => g.tasks[n - 1]); l.push(top(`${t.n}. ${t.title}`), el('p', `gw ${t.state}`, t.word)); if (mine.length) l.push(todo(mine));
      fact('For what', t.purpose); fact('Result', t.result); fact('Cause', t.why); if (['work', 'ask', 'dead'].includes(t.state)) fact('Step', small(t)); fact('Waits for', need.map(n => `${n.n}. ${n.title} (${n.word.toLowerCase()})`).join(', ')); fact('So far', spent(t) && `${spent(t)}, ${many(t.workers, 'worker')}`); l.push(dl);
      if (t.run) { const r = el('div', 'gb'); r.append(button('Open the task', () => openTask(t.run), 'link'), button('The plan', () => openPlan(t.run), 'link')); l.push(r); } l.push(el('h3', '', 'The text of the task'), words(t.text));
    } else {
      l.push(top('The goal'), el('p', 'gw', g.merged ? 'Merged' : g.step || g.status)); const mine = g.you.filter(y => !y.n); if (mine.length) l.push(todo(mine)); fact('Cause', g.why); if (g.conductor) fact('Full test', test()); fact('So far', usd(g.dollars)); if (g.link) { const a = el('a', '', 'Open the pull request, the change for your yes'), d = el('dd'); a.href = g.link; a.target = '_blank'; a.rel = 'noreferrer'; d.append(a); fact('On GitHub', d); } l.push(dl);
      if (g.examples.length) { l.push(el('h3', '', 'The examples')); g.examples.forEach(x => { const p = el('p', `ge ${x.state}`, x.text); p.append(el('i', '', EX[x.state]), ...(x.said && x.state !== 'ok' ? [el('small', '', x.said)] : [])); l.push(p); }); }
      if (g.question) l.push(el('h3', '', 'The question'), words(g.question)); const r = el('div', 'gb'); r.append(button('The steps of the goal', () => openTask(id, true), 'link')); l.push(r, el('h3', '', 'The text of the goal'), words(g.text));
    }
    text.replaceChildren(...l, el('p', 'sub', 'These texts come from tasks and workers. Nobody checked them.')); text.scrollTop = y;
  }

  // ---------- the places
  const spot = () => { const r = Math.min(innerHeight * .24, innerWidth * .135); return { x: innerWidth - r * .9, y: innerHeight * .46, r }; };
  // The columns of the flow: a task stands after each task that it waits for. Null if there is not enough space.
  function flow() {
    if (phone() || sel != null) return null; const b = spot(), yes = b.x - b.r * .7, right = (g.conductor ? yes - 190 : b.x - b.r) - 56, deep = new Map(), of = (t, path = []) => { if (deep.has(t.n)) return deep.get(t.n); const d = path.includes(t.n) ? 0 : 1 + Math.max(-1, ...t.needs.map(n => of(g.tasks[n - 1], [...path, t.n]))); deep.set(t.n, d); return d; };
    const cols = [], needed = new Set(g.tasks.flatMap(t => t.needs)), far = Math.max(...g.tasks.map(t => of(t))); /* a task that no task waits for stands last, so its line goes behind no card */ g.tasks.forEach(t => (cols[needed.has(t.n) ? of(t) : far] ||= []).push(t));
    // A line that goes past a column gets an empty lane there, so it goes behind no card.
    const col = n => cols.findIndex(l => l.some(t => t.n === n)), lanes = (n, t) => { const a = []; for (let c = col(n) + 1; c < col(t); c++) a.push(`${n}@${c}`); return a; }; g.tasks.forEach(t => t.needs.forEach(n => lanes(n, t.n).forEach(k => { const c = cols[k.split('@')[1]]; if (!c.some(x => x.n === k)) c.push({ n: k, needs: [n], lane: true }); }))); const gap = 46, w = Math.min(270, (right - 40 - gap * (cols.length - 1)) / cols.length); if (w < 176) return null; const gy = b.y + 40, foot = innerHeight - 44, at = new Map();
    for (const tight of [false, true]) {
      box.classList.toggle('tight', tight); inner.style.width = ''; g.tasks.forEach(t => { card(t.n).style.width = `${w}px`; }); const top = head.getBoundingClientRect().bottom + 22, h = t => t.lane ? 0 : card(t.n).offsetHeight, sum = l => l.reduce((a, t) => a + h(t) + 16, -16); if (cols.some(l => sum(l) > foot - top)) continue;
      cols.forEach((l, c) => { const mean = t => t.needs.length ? t.needs.reduce((a, n) => a + at.get(n).y + at.get(n).h / 2, 0) / t.needs.length : t.n; l.sort((a, b) => mean(a) - mean(b) || !!b.lane - !!a.lane || a.n - b.n); const all = sum(l); let y = Math.max(top, Math.min(gy - all / 2, foot - all)); l.forEach(t => { at.set(t.n, { x: 40 + c * (w + gap), y, w, h: h(t) }); y += h(t) + 16; }); }); return { at, yes, gy, lanes };
    }
    return null;
  }
  function place() {
    if (box.hidden || !g) return; const old = new Map([...cards].map(([n, c]) => [n, mode && c.getBoundingClientRect()])), was = mode; box.className = ''; box.classList.toggle('reads', sel != null); box.classList.add('flow'); const f = flow(); if (!f) box.classList.replace('flow', 'list'); mode = f ? 'flow' : 'list'; lines.replaceChildren();
    shut.textContent = sel != null || phone() ? 'Back' : 'Close'; cards.get(0).hidden = !!f;
    if (f) {
      list.style.top = ''; const move = (e, x, y) => { e.style.left = `${x}px`; e.style.top = `${y}px`; }; inner.style.height = ''; f.at.forEach((p, n) => { if (typeof n === 'number') move(card(n), p.x, p.y); }); const gates = [...box.querySelectorAll('.gate')], X = k => f.yes - (2 - k) * 95; gates.forEach((e, k) => move(e, X(k), f.gy));
      const path = (x, y, u, v, s, by = []) => { const e = document.createElementNS(NS, 'path'); let d = `M${x} ${y}`; const to = (u, v) => { const m = (x + u) / 2; d += `C${m} ${y} ${m} ${v} ${u} ${v}`; x = u; y = v; }; by.forEach(p => { to(p.x, p.y); x += p.w; d += `H${x}`; }); to(u, v); e.setAttribute('d', d); e.setAttribute('class', s); e.setAttribute('stroke', s === 'ok' && !green() ? hue(id) : COLOR[s]); lines.append(e); }, out = n => { const p = f.at.get(n); return [p.x + p.w, p.y + p.h / 2]; }, needed = new Set(g.tasks.flatMap(t => t.needs)), b = spot();
      g.tasks.forEach(t => { t.needs.forEach(n => { const p = f.at.get(t.n); path(...out(n), p.x, p.y + p.h / 2, g.tasks[n - 1].state, f.lanes(n, t.n).map(k => f.at.get(k))); }); if (!needed.has(t.n)) path(...out(t.n), g.conductor ? X(0) - 9 : b.x - b.r * .8, f.gy, t.state); }); if (g.conductor) end().forEach(([, , s], k) => path(X(k) + 9, f.gy, k < 2 ? X(k + 1) - 9 : b.x - b.r * .35, f.gy, s === 'ask' ? 'later' : s));
    } else { box.classList.toggle('tight', g.tasks.length > 6); list.style.top = `${head.getBoundingClientRect().bottom + 12}px`; let y = 0; [...g.tasks.map(t => t.n), 0].forEach(n => { const c = card(n); c.style.width = '100%'; c.style.left = 0; c.style.top = `${y}px`; y += c.offsetHeight + (phone() ? 7 : 9); }); inner.style.height = `${y}px`; }
    if (!still && was && was !== mode) cards.forEach((c, n) => { const a = old.get(n), b = c.getBoundingClientRect(); if (a?.width && b.width) c.animate([{ transform: `translate(${a.left - b.left}px,${a.top - b.top}px)` }, { transform: 'none' }], { duration: 520, easing: 'cubic-bezier(.2,.8,.2,1)' }); });
  }
  // Each line is a stream: threads and sparks along the path. Only the work of this moment moves.
  function shine(ms) {
    if (box.hidden) { lit = false; return; } requestAnimationFrame(shine); const q = Math.min(2, devicePixelRatio), w = innerWidth, h = innerHeight, t = still ? 0 : ms / 1000; if (glow.width !== w * q || glow.height !== h * q) { glow.width = w * q; glow.height = h * q; } pen.setTransform(q, 0, 0, q, 0, 0); pen.clearRect(0, 0, w, h); if (mode !== 'flow') return; pen.globalCompositeOperation = 'lighter'; const open = Math.min(1, (performance.now() - born - 700) / 900); if (open <= 0) return;
    for (const e of lines.children) { const s = e.getAttribute('class'), c = e.getAttribute('stroke'), P = e.pts ??= (() => { const n = e.getTotalLength(), m = Math.max(8, Math.ceil(n / 7)), l = []; for (let k = 0; k <= m; k++) { const a = e.getPointAtLength(n * k / m), b = e.getPointAtLength(Math.min(n, n * k / m + 1)), z = e.getPointAtLength(Math.max(0, n * k / m - 1)), d = Math.hypot(b.x - z.x, b.y - z.y) || 1; l.push([a.x, a.y, -(b.y - z.y) / d, (b.x - z.x) / d]); } return l; })(), n = P.length - 1, far = Math.floor(n * open), dim = s === 'later' ? .2 : 1, move = s === 'work' ? 1 : 0, wide = s === 'later' ? 4 : 11;
      const y = (k, i) => wide * Math.sin(Math.PI * k / n) ** .5 * Math.sin(i * 2.4 + k * .16 + Math.sin(k * .09 + i) + t * move * .75); pen.strokeStyle = pen.fillStyle = c;
      pen.lineJoin = 'round'; for (const [lw, al] of [[26, .05], [15, .08], [7, .12]]) { pen.lineWidth = lw * (s === 'later' ? .5 : 1); pen.globalAlpha = al * dim; pen.beginPath(); for (let k = 0; k <= far; k++) pen.lineTo(P[k][0], P[k][1]); pen.stroke(); } pen.lineWidth = .9;
      for (let i = 0; i < 14; i++) { pen.globalAlpha = dim * (.5 + .1 * (i % 4)); pen.beginPath(); for (let k = 0; k <= far; k++) { const [a, b, u, v] = P[k], o = y(k, i); pen.lineTo(a + u * o, b + v * o); } pen.stroke(); }
      for (let i = 0; i < n * 1.6; i++) { const f = (i * .618 + t * move * (.03 + .05 * (i * .37 % 1))) % 1 * n, k = Math.floor(f); if (k > far) continue; const [a, b, u, v] = P[k], o = y(k, i % 14); pen.globalAlpha = dim * (.6 + .4 * (i * .71 % 1)); pen.beginPath(); pen.arc(a + u * o, b + v * o, .8 + 1.7 * (i * .53 % 1) ** 3, 0, 7); pen.fill(); } }
    pen.globalAlpha = 1; pen.globalCompositeOperation = 'source-over';
  }
  function pick(n) { sel = n; blip(1500, .03); text.scrollTop = 0; draw(); text.querySelector('h2').focus({ preventScroll: true }); if (!phone()) card(n).scrollIntoView({ block: 'nearest' }); }
  // At the start, the tasks come out of the ball and go to their places.
  function start() { born = performance.now(); whoosh(); if (still) return; const b = spot(), out = phone() ? { x: innerWidth / 2, y: innerHeight * .4 } : b; [...cards.values(), ...box.querySelectorAll('.gate')].forEach((c, k) => { const r = c.getBoundingClientRect(); if (r.width) c.animate([{ opacity: 0, transform: `translate(${out.x - r.left - r.width / 2}px,${out.y - r.top - r.height / 2}px) scale(.2)` }, { opacity: 1, transform: 'none' }], { duration: 760, delay: 120 + Math.min(k, 12) * 55, fill: 'backwards', easing: 'cubic-bezier(.2,.8,.2,1)' }); }); }
  async function load() { const n = turn, r = await call('goal.json?' + encodeURIComponent(id)).catch(() => null); if (n !== turn || box.hidden) return false; if (!r?.ok) { if (!g) { head.replaceChildren(el('h1', '', 'I cannot read this goal'), el('p', 'gc bad', 'Close this, and try again.')); } return false; } const s = await r.text(); if (n !== turn || s === last && Date.now() - drawn < 6e4) return true; last = s; g = JSON.parse(s); if (sel && !g.tasks[sel - 1]) sel = null; return draw(), true; }
  addEventListener('resize', () => place());
  return {
    async show(goal) { if (goal !== id) { id = goal; g = null; sel = null; last = ''; cards.clear(); inner.replaceChildren(); text.replaceChildren(); lines.replaceChildren(); box.querySelectorAll('.gate').forEach(x => x.remove()); box.className = ''; head.replaceChildren(el('p', 'gc', 'One moment.')); } turn++; mode = ''; box.hidden = false; if (g) draw(); await load(); if (g && !box.hidden) { start(); shut.focus({ preventScroll: true }); } },
    refresh() { if (!box.hidden) load(); },
    // One step back: from the text to the flow. False if there is no more.
    back() { if (sel == null) return false; const n = sel; sel = null; draw(); (n || mode === 'list' ? card(n) : box.querySelector('.gate') || shut).focus({ preventScroll: true }); return true; },
    hide() { box.hidden = true; turn++; },
    pulse: () => still ? 0 : Math.sin(Math.min(1, (performance.now() - born) / 1100) * Math.PI),
    ball() { if (phone()) return { x: innerWidth / 2, y: innerHeight * .5, r: innerWidth * .4 }; return mode === 'flow' ? spot() : { x: innerWidth - Math.min(60, innerWidth * .05), y: innerHeight * .52, r: Math.min(innerHeight * .36, innerWidth * .2) }; },
  };
}
