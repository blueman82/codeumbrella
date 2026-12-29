// The drum: the whole life of one worker, one time round the brain. Each row is one kind of work.
import { THREE, U, TAU, clamp, root, hologram, strokes, circle, free } from './stage.js';

export const ROWS = [ // kind, name, height on the drum, colour
  ['say', 'Says', 3.5, '#fff1d0'], ['think', 'Thinks', 2.78, '#86a8ea'],
  ['test', 'Tests', -2.3, '#a892ff'], ['change', 'Changes', -3.02, '#ffd27a'], ['read', 'Reads', -3.74, '#5fc9ff'], ['run', 'Commands', -4.46, '#6f8dff']];
const R = 4.7, TALL = .62, TOP = -1.9, STEP = .72, SWEEP = TAU * .94, row = k => ROWS.findIndex(r => r[0] === (k === 'words' ? 'test' : k));

// The story of a worker: its actions, and the time between them, when it thinks.
export function story(i, now) {
  const end = i.end || now, acts = (i.acts || []).filter(a => a[0] <= end).map(a => [Math.max(a[0], i.start), Math.min(a[1] || end, end), a[2], a[3], a[4], a[5], a[6], !a[1]]), out = []; let at = i.start;
  const think = (s, e, next) => { if (e - s > 2500) out.push([s, e, 'think', next ? 'Thinks. Then: ' + next[3][0].toLowerCase() + next[3].slice(1) : i.end ? 'Thinks' : 'Thinks now', '', '', 1, !next && !i.end]); };
  for (const a of acts) { think(at, a[0], a[2] === 'say' ? null : a); out.push(a); at = Math.max(at, a[1]); } think(at, end); return out;
}

export let drum = null;
export const angle = t => -(t - drum.i.start) / drum.span * SWEEP; // the time goes from left to right
export function close() { if (drum) { free(drum.g); drum = null; } }
export function open(i, now, usual, limit, rel, keep, dead) { // `dead`: the command of an open step gives no sign of life
  const was = drum; close(); if (!i || i.kind !== 'worker') return; const g = new THREE.Group(), list = story(i, now), life = (i.end || now) - i.start, span = Math.max(life, usual && usual < life * 3 ? usual * 1.04 : 0, 4000);
  drum = { g, i, list, span, life, seen: keep && was ? was.seen : 0, spin: keep && was ? was.spin : -.5, to: keep && was ? was.to : 0 };
  // Only the kinds with work get a row. The rows lie below his heart, so he can be large.
  const rows = drum.rows = ROWS.filter((r, q) => list.some(m => row(m[2]) === q)).map((r, n) => [r[0], r[1], TOP - n * STEP, r[3]]), Z = q => rows.find(r => r[0] === ROWS[q][0])[2], top = TOP + TALL / 2 + .08, FOOT = drum.foot = TOP - Math.max(0, rows.length - 1) * STEP - TALL / 2 - .09;
  // Two actions of one row at the same time: the row divides.
  const L = [], lanes = {}, place = []; list.forEach((m, k) => { const l = lanes[row(m[2])] ??= []; let n = l.findIndex(e => e <= m[0] + 1); if (n < 0) n = l.length; l[n] = m[1]; place[k] = n; });
  drum.most = Math.max(0, ...Object.values(lanes).map(l => l.length));
  list.forEach((m, k) => { const q = row(m[2]), n = Math.min(6, lanes[q].length), h = TALL / n, a = angle(m[0]), b = angle(Math.max(m[1], m[0])), w = Math.max(.022, a - b); L.push({ k, a0: a, a1: a - w + Math.min(.004, w * .1), z: Z(q) + TALL / 2 - h * (Math.min(place[k], n - 1) + .5), r: R, h: h * .9, think: m[2] === 'think', t0: rel(m[0]), t1: m[7] && !dead ? 1e9 : rel(Math.max(m[1], m[0] + 500)), end: rel(Math.max(m[1], m[0] + 500)), c: m[5] ? '#ff2f87' : ROWS[q][3], b: m[2] === 'say' ? .75 : 1 }); });
  // A faint band of glass for each row, so the wall of the drum is there also where nothing happens.
  rows.forEach(([, , z, c]) => L.push({ k: -1, a0: 0, a1: -SWEEP, z, r: R, h: TALL, t0: -1e9, t1: -1e9 + 1, c, b: .30, think: true }));
  drum.m = hologram(L, true); g.add(drum.m); drum.m.userData.u.uIn.value = keep ? 1 : 0;
  const deco = drum.deco = new THREE.Group(), edge = (z, b) => deco.add(circle(R + .04, '#4fd6ff', b, z)); g.add(deco); [top, FOOT].forEach(z => edge(z, .5)); for (let k = 0; k < 2; k++) deco.add(circle(R + .3 + k * .07, '#4fd6ff', .3 - k * .15, FOOT));
  // Time marks at the foot: about 12 of them, at whole times.
  const step = [1e3, 5e3, 1e4, 3e4, 6e4, 12e4, 3e5].find(s => span / s <= 16) || 6e5, p = [], post = (a, z0, z1, r = R) => [new THREE.Vector3(Math.sin(a) * r, Math.cos(a) * r, z0), new THREE.Vector3(Math.sin(a) * r, Math.cos(a) * r, z1)]; for (let t = 0; t <= span; t += step / 5) p.push(...post(angle(i.start + t), FOOT, FOOT - (Math.round(t / (step / 5)) % 5 ? .08 : .22), R + .04)); deco.add(strokes(p, '#8fe9ff', .7)); drum.step = step;
  drum.marks = [[i.start, 'Start']]; if (usual && usual <= span) { deco.add(strokes(post(angle(i.start + usual), FOOT - .1, top, R + .06), '#ffffff', .9)); drum.marks.push([i.start + usual, 'Usually done here']); } if (life > limit * .8) { deco.add(strokes([...post(angle(i.start + Math.min(limit, span)), FOOT - .1, top, R + .06), ...post(angle(i.start + Math.min(limit, span)) - .012, FOOT - .1, top, R + .06)], '#ff2f87', 1.3)); drum.marks.push([i.start + Math.min(limit, span), 'The time limit']); }
  g.rotation.x = -Math.PI / 2; const h = new THREE.Group(); h.add(g); drum.g = h; root.add(h); return drum;
}
// Turns the drum so that this moment is in front.
export function face(k) { drum.seen = k; const m = drum.list[k]; if (m) { let to = angle((m[0] + m[1]) / 2) - Math.PI; while (to - drum.to > Math.PI) to -= TAU; while (to - drum.to < -Math.PI) to += TAU; drum.to = to; } const { list, on } = drum.m.userData; list.forEach((b, n) => { on.array[n] = b.k === k ? 2 : b.k < 0 ? 1 : .7; }); on.needsUpdate = true; }
export const spot = (v, t, z, r = R) => { const a = angle(t); return drum.g.localToWorld(v.set(Math.sin(a) * r, z, -Math.cos(a) * r)); };
export const rowOf = k => drum?.rows.find(r => r[0] === ROWS[row(k)][0]) || ROWS[row(k)];
export const radius = R;

// The time of one row. Two actions at the same time count one time.
export function spent(list, name) { let sum = 0, end = 0; for (const m of list.filter(m => rowOf(m[2])[1] === name)) { sum += Math.max(0, m[1] - Math.max(m[0], end)); end = Math.max(end, m[1]); } return sum; }
// The moment under a ray, on the front wall.
export function hit(ray) {
  const o = ray.origin, d = ray.direction, a = d.x * d.x + d.z * d.z, b = o.x * d.x + o.z * d.z, q = b * b - a * (o.x * o.x + o.z * o.z - R * R); if (q < 0) return -1; const t = (-b - Math.sqrt(q)) / a, x = o.x + d.x * t, y = o.y + d.y * t, z = o.z + d.z * t; let g = Math.atan2(x, -z); if (g > 0) g -= TAU;
  let best = -1, near = .035; for (const p of drum.m.userData.list) { if (p.k < 0 || Math.abs(y - p.z) > p.h / 2 + .03) continue; const far = Math.max(p.a1 - g, g - p.a0, 0); if (far < near) { near = far; best = p.k; } } return best;
}
