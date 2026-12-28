// The permission window. The brain builds it with light, and nothing runs before the person presses Allow.
// The dial is the real time that is left: at its end, the answer is no.
const NS = 'http://www.w3.org/2000/svg', $ = s => document.querySelector(s), still = matchMedia('(prefers-reduced-motion:reduce)').matches, make = (n, c, t = '') => { const e = document.createElement(n); e.className = c; e.textContent = t; return e; };
const svg = (n, a, up) => { const e = document.createElementNS(NS, n); for (const k in a) e.setAttribute(k, a[k]); up.append(e); return e; }, TICKS = 60, GROW = 300, HOLD = 700, out = t => 1 - (1 - Math.min(1, Math.max(0, t))) ** 3;
let now_ = null;
export const open = () => !!now_;
// The place on the screen above the window, where the brain goes.
export const top = () => $('#pane').offsetTop - 14;

const box = $('#permit'), pane = $('#pane'), text = $('#px'), [no, yes] = pane.querySelectorAll('button'), beam = $('#beam'), cone = $('#cone'), corners = [...box.querySelectorAll('.k')];
const ticks = Array.from({ length: TICKS }, (_, k) => { const a = k / TICKS * Math.PI * 2; return svg('line', { x1: Math.sin(a) * 62, y1: -Math.cos(a) * 62, x2: Math.sin(a) * 72, y2: -Math.cos(a) * 72 }, $('#dial .ticks')); }), rays = corners.map(() => [svg('line', { class: 'ray' }, beam), svg('line', { class: 'spark' }, beam)]);

// `at` gives the centre and the radius of the brain on the screen.
export function show(q, { at, answer, sound }) {
  hide(); const w = now_ = { q, at, answer, sound, from: performance.now(), end: performance.now() + q.seconds * 1000 };
  $('#pt').textContent = q.title; $('#ps').textContent = q.said ? `I say: ${q.said}` : ''; $('#pw').textContent = q.why; $('#pn').textContent = ''; $('#pd').className = 'waits'; $('#pd').replaceChildren(make('b', '', 'A second AI reads it for you.')); text.replaceChildren(...paint(q.text)); text.scrollTop = 0;
  w.risk = true; yes.textContent = 'Hold to allow'; yes.disabled = no.disabled = true; box.className = ''; void box.offsetWidth; box.className = 'come'; box.showModal(); pane.focus(); document.body.classList.add('asks'); sound('come');
  setTimeout(() => { if (now_ === w && !w.sent) no.disabled = false; }, 760); setTimeout(() => ready(w), 8000); more(); requestAnimationFrame(function turn() { if (now_ !== w) return; draw(w); requestAnimationFrame(turn); });
}
// Allow opens when the explanation is there, or when it does not come in time.
function ready(w) { if (now_ === w && !w.sent) yes.disabled = false; }
// A text that goes on below shows it.
function more() { const below = text.scrollHeight - text.scrollTop - text.clientHeight > 12, n = now_.q.text.split('\n').length; text.classList.toggle('below', below); $('#pm').textContent = !below ? '' : now_.told ? 'More steps below' : n > 1 ? `More below: ${n} lines in total` : 'More below'; }
text.onscroll = () => now_ && more(); new ResizeObserver(() => now_ && more()).observe(text);

function draw(w) {
  const t = performance.now(), left = Math.max(0, w.end - t), s = Math.ceil(left / 1000), b = pane.getBoundingClientRect(), [x, y, r] = w.at(), y0 = Math.min(y + r * .9, b.top), grow = still ? 1 : w.back ? 1 - out((t - w.back) / 200) : out((t - w.from) / GROW);
  $('#dial .t1').textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; ticks.forEach((e, k) => e.classList.toggle('off', k >= left / (w.q.seconds * 1000) * TICKS)); box.classList.toggle('late', s <= 15); if (s <= 30 && !w.warned) { w.warned = true; $('#pn').textContent = '30 seconds left.'; }
  // The rays start at the lower side of the brain. The corners of the window ride on their tips.
  [[b.left, b.top, -30], [b.right, b.top, 30], [b.right, b.bottom, 12], [b.left, b.bottom, -12]].forEach(([cx, cy, dx], k) => { const x0 = x + dx, tx = x0 + (cx - x0) * grow, ty = y0 + (cy - y0) * grow, R = k === 1 || k === 2, B = k > 1; rays[k].forEach(e => { e.setAttribute('x1', x0); e.setAttribute('y1', y0); e.setAttribute('x2', tx); e.setAttribute('y2', ty); }); corners[k].style.transform = `translate(${tx + (R ? -27 : -7)}px,${ty + (B ? -27 : -7)}px) scale(${R ? -1 : 1},${B ? -1 : 1})`; });
  cone.setAttribute('points', `${x - 30},${y0} ${x + 30},${y0} ${x + 30 + (b.right - x - 30) * grow},${y0 + (b.top - y0) * grow} ${x - 30 + (b.left - x + 30) * grow},${y0 + (b.top - y0) * grow}`); const g = $('#coneg'); g.setAttribute('y1', y0); g.setAttribute('y2', Math.max(y0 + 1, b.top));
}

// The colours of a command. They change no sign of it: the parts always join to the exact text.
const PART = /("(?:[^"\\]|\\.)*"|'[^']*')|(&&|\|\||\d?>>?(?:&\d)?|[;|&<])|((?:^|(?<=\s))--?[\w-]+)|((?:~|\.{0,2})\/[^\s"';|&<>]*)|([^\s"';|&<>]+)|(\s+)|(.)/g;
function paint(t) {
  let first = true; return [...t.matchAll(PART)].flatMap(m => { const [x, quote, sign, flag, path, word, space] = m; if (space) { if (x.includes('\n')) first = true; return [x]; } if (sign) { first = !/[<>]/.test(x); return [make('i', 'sign', x)]; } const was = first; first = false; if (quote) return [make('i', 'quote', x)]; if (flag) return [make('i', 'flag', x)];
    if (path && !was) { const k = x.replace(/\/$/, '').lastIndexOf('/') + 1; return [make('i', 'dir', x.slice(0, k)), make('i', 'file', x.slice(k))]; } return [make('i', was ? 'verb' : 'word', x)]; });
}
// The voice leads a light over the words. All words are readable from the start, so the person never waits for them.
const lit = t => t.split(/(\s+)/).map(x => x.trim() ? make('span', 'lit', x) : x);
export function word(n, all) { const w = now_; if (!w?.does) return; const from = all.indexOf(w.does.slice(1)) - 1; let c = 0; if (from < 0) return; for (const s of $('#pd').querySelectorAll('b, .undo')) { for (const e of s.childNodes) { if (e.nodeType === 1) { e.classList.toggle('o', from + c < n); e.classList.toggle('at', from + c < n && from + c + e.textContent.length >= n); } c += e.textContent.length; } c++; } }
const KIND = { reads: 'It only reads', changes: 'It changes something', deletes: 'It deletes something', sends: 'It uses the network', unknown: 'Not fully clear' };
// The words of the second AI. The exact text stays in the window, in steps with their meaning.
export function explain(x) {
  const w = now_, d = $('#pd'); if (!w || w.sent) return; setTimeout(() => ready(w), 760); w.risk = !['reads', 'changes', 'sends'].includes(x?.kind); box.classList.toggle('risk', w.risk); yes.textContent = !w.risk ? 'Allow once' : x?.kind === 'deletes' ? 'Hold to delete' : 'Hold to allow'; d.className = x ? x.kind : '';
  if (!x) return d.replaceChildren(make('b', '', 'I cannot tell what this does.'), make('span', 'undo', 'If you are not sure, press Do not allow.'));
  w.told = true; w.does = x.does; box.classList.add('told'); const b = make('b', ''), u = make('span', 'undo'); b.append(...lit(x.does)); u.append(...lit(x.undo)); d.replaceChildren(b, make('span', 'kind', KIND[x.kind] || KIND.unknown), u, make('small', '', 'A second AI wrote this. It can be wrong.')); $('#ps').textContent = '';
  const same = x.steps.map(s => s.code).join('') === w.q.text; // never a text that differs from the real one
  text.replaceChildren(...same ? x.steps.map((s, k) => { const r = make('div', 'step'), c = make('code', ''); r.style.animationDelay = Math.min(k * 40, 220) + 'ms'; c.append(...paint(s.code)); r.append(make('p', s.means ? '' : 'none', s.means || 'Nobody explained this part.'), c); return r; }) : paint(w.q.text)); more();
}

// A delete, or a thing that is not clear, needs a hold. A short press does nothing but show how.
let held = 0, key = false; const drop = () => { clearTimeout(held); held = 0; yes.classList.remove('hold-on'); }, hold = () => { if (yes.disabled || held) return; yes.classList.add('hold-on'); held = setTimeout(() => { drop(); press(true); }, HOLD); };
no.onclick = () => press(false); yes.onpointerdown = () => { key = true; if (now_?.risk) hold(); }; yes.onkeydown = e => { if (e.key === 'Enter' || e.key === ' ') { key = true; if (now_?.risk) { e.preventDefault(); hold(); } } }; for (const n of ['pointerup', 'pointerleave', 'pointercancel', 'keyup', 'blur']) yes.addEventListener(n, drop);
yes.onclick = () => { const own = key; key = false; if (!now_?.risk || !own) return press(true); $('#pn').textContent = 'Keep it pressed.'; }; // a screen reader cannot hold, so its click counts

async function press(good) {
  const w = now_; if (!w || w.sent) return; if (good && !text.offsetHeight) return void ($('#pn').textContent = 'You cannot see the command, so there is no yes.'); w.sent = true; yes.disabled = no.disabled = true; const took = await w.answer(w.q.id, good); if (now_ !== w) return;
  if (!took) return bye(w, 'My server did not take the answer, so nothing ran. Ask me again.');
  w.left = true; w.sound(good ? 'yes' : 'no'); box.classList.add(good ? 'yes' : 'no'); const [x, y] = w.at(), b = pane.getBoundingClientRect();
  if (still) return hide();
  if (good) { // the rays pull the window into the brain, and the brain takes the light
    await pane.animate([{ transform: 'none', filter: 'brightness(1)' }, { transform: 'scale(1.015)', filter: 'brightness(1.6)', offset: .2 }, { transform: `translate(${x - b.left - b.width / 2}px,${y - b.top - b.height / 2}px) scale(.03)`, filter: 'brightness(3)' }], { duration: 640, easing: 'cubic-bezier(.6,0,.3,1)', fill: 'forwards' }).finished.catch(() => {});
    if (now_ !== w) return; hide(); const s = make('div', 'shell'); document.body.append(s); (function follow() { if (!s.isConnected) return; const [x, y, r] = w.at(); s.style.cssText = `left:${x - r}px;top:${y - r}px;width:${r * 2}px;height:${r * 2}px`; requestAnimationFrame(follow); })(); s.animate([{ transform: 'scale(1)', opacity: 1 }, { transform: 'scale(1.6)', opacity: 0 }], { duration: 560, easing: 'cubic-bezier(.2,.7,.3,1)', fill: 'forwards' }).finished.finally(() => s.remove());
  } else { // the light goes first, and the window has nothing that holds it
    w.back = performance.now(); await pane.animate([{ clipPath: 'inset(0)' }, { clipPath: 'inset(0)', offset: .3 }, { clipPath: 'inset(49.6% 0 49.6% 0)', filter: 'brightness(2)', offset: .75 }, { clipPath: 'inset(49.6% 50% 49.6% 50%)', filter: 'brightness(4)' }], { duration: 620, easing: 'cubic-bezier(.7,0,.3,1)', fill: 'forwards' }).finished.catch(() => {}); if (now_ === w) hide();
  }
}
function bye(w, words) { w.sent = true; yes.disabled = no.disabled = true; $('#pn').textContent = words; setTimeout(() => now_ === w && hide(), 3500); }
// The server closed the question: the time ended, or the talk stopped. An answer that leaves keeps its picture.
export function end(late) { const w = now_; if (w && !w.sent) late ? bye(w, 'No answer, so nothing ran.') : hide(); }
export function hide() { if (!now_) return; now_ = null; drop(); pane.getAnimations().forEach(a => a.cancel()); box.close(); document.body.classList.remove('asks'); }
box.addEventListener('cancel', e => { e.preventDefault(); press(false); });
box.addEventListener('pointermove', e => { if (still || innerWidth <= 760) return; pane.style.setProperty('--tx', ((e.clientX / innerWidth - .5) * 7).toFixed(2) + 'deg'); pane.style.setProperty('--ty', ((.5 - e.clientY / innerHeight) * 5).toFixed(2) + 'deg'); });
