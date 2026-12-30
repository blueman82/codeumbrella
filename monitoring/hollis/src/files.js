// "Files": the folders and files of the projects, only to look at. The ball opens, its names fly into the list, and a file shows as text.
// Each name and each text goes on the page as text only. So a file cannot put a link, a picture or a command on it.
import { call } from './voice.js';

// A text of the factory with its headings, lists, tables and code. Each part is text only. A line joins the one before it only if that one is long, because a short line ends there.
// `link` is only for the page of a goal: it opens a linked file. In that page, a text of a task or a worker stands 4 spaces in, and it shows as it is, with no marks.
export function markdown(el, t, link) {
  const line = (tag, t, c) => { const e = el(tag, c); t.split(link ? /(`[^`]+`|\*\*[^*]+\*\*|\[[^\]]+\]\([\w./-]+\))/ : /(`[^`]+`|\*\*[^*]+\*\*)/).forEach(x => e.append(link && /^\[.+\)$/.test(x) ? link(...x.slice(1, -1).split('](')) : /^`.+`$/.test(x) ? el('code', '', x.slice(1, -1)) : /^\*\*.+\*\*$/.test(x) ? el('b', '', x.slice(2, -2)) : x)); return e; };
  const out = [], l = t.split('\n');
  for (let k = 0; k < l.length; k++) {
    const x = l[k], h = /^(#{1,6}) (.+)/.exec(x), fence = /^\s*(`{3,})(.*)/.exec(x), last = out.at(-1);
    if (link && x.startsWith('    ')) out.push(el('p', 'said', x.trim()));
    else if (fence) { const end = new RegExp(`^\\s*\`{${fence[1].length},}\\s*$`), c = fence[2].trim() ? [fence[2]] : []; /* each word of the text shows: a person says yes to it */ while (++k < l.length && !end.test(l[k])) c.push(l[k]); out.push(el('pre', 'fence', c.join('\n'))); }
    else if (h) out.push(line(`h${Math.min(4, h[1].length + 1)}`, h[2]));
    else if (/^\s*\|/.test(x)) { const b = el('table', link ? 'slim' : ''), w = el('div', 'wide'); for (; k < l.length && /^\s*\|/.test(l[k]); k++) if (!/^[\s|:-]+$/.test(l[k])) { const r = el('tr'); l[k].trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).forEach(c => r.append(line(b.childElementCount ? 'td' : 'th', c.trim()))); b.append(r); } k--; w.append(b); out.push(w); }
    else if (/^\s*([-*]|\d+\.) /.test(x)) { const e = line('p', x.trim().replace(/^[-*] /, '• '), 'li'); e.style.marginLeft = `${Math.min(3, x.search(/\S/) / 2)}em`; out.push(e); }
    else if (x.trim()) { if (last?.tagName === 'P' && l[k - 1]?.trim().length > 60 && !/^[A-Z][\w ]*:/.test(x)) last.append(' ', ...line('p', x.trim()).childNodes); else out.push(line('p', x)); }
  }
  return out;
}

const FIRST = 20, PAPERS = ['task.txt', 'plan.md', 'spec.md', 'tests', 'pr', 'lessons', 'follow_ups'];
const OWN = ['task.txt', 'plan.md']; // these two stand with the papers of a run, not in its records
export function files({ leaf, el, button, hm, date, still, phone, runs, tasks, leave, blip, whoosh, change }) {
  const box = el('section'), list = el('div', 'p fl'), text = el('div', 'p ft'), find = el('input'), rows = el('div', 's fr'), head = el('div', 'fh'), body = el('div', 's fb text'), shut = button('Close', leave, 'way fx');
  box.id = 'files'; box.hidden = true; box.setAttribute('aria-label', 'Files'); find.type = 'search'; find.autocomplete = 'off'; body.tabIndex = 0; head.setAttribute('aria-live', 'polite'); list.append(el('h2', '', 'Files'), find, rows); text.append(head, body); box.append(shut, list, text); document.body.append(box);
  let kids, names, bad, open, more, file, cur, hits, stage = '', began = 0, turn = 0;
  const size = n => n == null ? '' : n < 1000 ? `${n} B` : n < 1e6 ? `${Math.round(n / 1000)} KB` : `${(n / 1e6).toFixed(1)} MB`, day = t => { const d = new Date(t); return d.toDateString() === new Date().toDateString() ? `today ${hm(t)}` : date(t); };
  const base = p => p.split('/').pop(), project = p => p.split('/')[0], isRuns = p => /^[^/]+\/\.codeumbrella\/runs$/.test(p), isQueue = p => /^[^/]+\/\.codeumbrella\/queue$/.test(p), isPage = p => /^[^/]+\/\.codeumbrella\/runs\/run-[\w-]+\/plan\.md$/.test(p), isRun = p => /^[^/]+\/\.codeumbrella\/runs\/run-[\w-]+$/.test(p), runOf = p => runs().find(r => r[6] === `${project(p)}/${base(p)}`);
  const ask = async (p, at = 'files', times = 1) => { const r = await call(`${at}.json?${encodeURIComponent(p)}&${times}`); if (!r.ok) throw r.status; return r.json(); };
  const node = (dir, [name, kind, n, time, label]) => ({ path: dir ? `${dir}/${name}` : name, name: label || name, kind, n, time });

  // What a folder shows. A run shows its papers first, and its records in one more folder.
  async function load(p) {
    if (kids.has(p)) return kids.get(p); const got = async q => { const d = await ask(q); return Object.assign((d.list || []).map(x => node(q, x)), { note: d.note, more: d.more }); }; let l;
    if (isRun(p)) {
      const all = await got(p), papers = all.find(x => base(x.path) === 'papers' && x.kind === 'folder'), inner = papers ? await got(papers.path) : [], spec = inner.find(x => base(x.path) === 'spec' && x.kind === 'folder'), plan = spec ? await got(spec.path) : [];
      const top = [...all.filter(x => OWN.includes(base(x.path))), ...plan, ...inner.filter(x => x !== spec)], rest = all.filter(x => x !== papers && !OWN.includes(base(x.path))), rank = x => { const k = PAPERS.indexOf(base(x.path)); return k < 0 ? 9 : k; };
      l = papers ? top.sort((a, b) => rank(a) - rank(b)) : all; if (papers && rest.length) { const r = { path: p + '/*', name: 'The records', kind: 'folder', n: rest.length }; kids.set(r.path, rest); rest.forEach(keep); l.push(r); }
    } else if (isRuns(p)) { l = (await got(p)).filter(x => x.kind === 'folder'); l.forEach(x => { const r = runOf(x.path); x.name = r?.[4] || x.name; x.time = r?.[0] || x.time; x.run = true; }); l.sort((a, b) => b.time - a.time); }
    else if (isQueue(p)) { l = await got(p); const t = tasks(project(p)); l.forEach(x => { x.name = t?.queue[t.queued.indexOf(x.name)] || x.name; }); }
    else { const all = await got(p); l = p ? [...all.filter(x => !x.name.startsWith('.')), ...all.filter(x => x.name.startsWith('.'))] : all; if (p && !p.includes('/') && all.some(x => x.name === '.codeumbrella')) { const f = await got(p + '/.codeumbrella'); l.unshift(...['runs', 'queue'].map(n => f.find(x => x.name === n && x.kind === 'folder')).filter(Boolean).map(x => ({ ...x, name: x.name === 'runs' ? 'Runs' : 'Queue' }))); } l.more = all.more; }
    l.forEach(keep); kids.set(p, l); return l;
  }
  const keep = x => names.set(x.path, x.name), called = p => names.get(p) || (isRuns(p) ? 'Runs' : p.endsWith('/*') ? 'The records' : isRun(p) && runOf(p)?.[4]) || base(p);
  // The folder that holds a path in this list. The papers of a run are in the run, and its other files are in "The records".
  function parent(p) {
    const up = p.split('/').slice(0, -1).join('/'), run = /^([^/]+\/\.codeumbrella\/runs\/run-[\w-]+)\/papers(\/[^/]+|\/spec\/[^/]+)$/.exec(p)?.[1]; if (run) return run; if (isRuns(p) || isQueue(p)) return project(p);
    return isRun(up) && !['*', ...OWN].includes(base(p)) && !(kids.has(up) && !kids.has(up + '/*')) ? up + '/*' : up;
  }
  const way = p => { const out = []; for (; p; p = parent(p)) out.unshift(p); return out; };

  // ---------- the list
  function row(x, deep) {
    const b = el('button', `f ${x.kind}${x.path === file ? ' on' : ''}`), t = el('span', '', x.name.replace(/ …$/, '\u00a0…')), folder = x.kind === 'folder'; b.dataset.path = x.path; b.style.setProperty('--deep', phone() ? 0 : deep); b.title = x.name; if (x.sub || x.run) t.append(el('small', '', x.sub || day(x.time))); b.append(t, el('em', '', x.run ? '' : folder ? (x.n === 0 ? 'empty' : x.n ?? '') : x.kind === 'closed' ? 'closed' : size(x.n)));
    if (folder) b.setAttribute('aria-expanded', open.has(x.path)); if (x.path === file) b.setAttribute('aria-current', 'true'); b.onclick = () => folder ? enter(x.path) : show(x.path, x.name); return b;
  }
  function part(p, deep) {
    const l = kids.get(p) || [], n = more.get(p) || (isRuns(p) ? FIRST : 200), out = []; if (bad) return [el('p', 'sub', bad)]; if (l.note) out.push(el('p', 'sub', l.note)); else if (!l.length) out.push(el('p', 'sub', 'This folder is empty.'));
    l.forEach((x, k) => { if (k >= n && !open.has(x.path) && x.path !== file) return; out.push(row(x, deep)); if (!phone() && x.kind === 'folder' && open.has(x.path) && kids.has(x.path)) out.push(...part(x.path, deep + 1)); });
    if (l.length > n) { const b = button(`Show more (${(l.length - n).toLocaleString('en')})`, () => { more.set(p, n + (isRuns(p) ? 40 : 400)); draw(); }, 'f link'); b.dataset.path = p + '/+'; b.style.setProperty('--deep', phone() ? 0 : deep); out.push(b); } if (l.more) out.push(el('p', 'sub', `${l.more.toLocaleString('en')} more are not in this list. Use the search.`)); return out;
  }
  function draw() {
    const y = rows.scrollTop, on = document.activeElement?.dataset?.path; find.placeholder = `Find a file in ${here()}`; find.setAttribute('aria-label', find.placeholder); list.firstElementChild.textContent = phone() && cur ? called(cur) : 'Files';
    rows.replaceChildren(...(hits ? hits.length ? hits.map(x => row(x, 0)) : [el('p', 'sub', hits.bad ? 'I cannot search now. Please try again.' : 'I find no file with these words.')] : part(phone() ? cur : '', 0))); rows.scrollTop = y; if (on) [...rows.children].find(b => b.dataset.path === on)?.focus({ preventScroll: true });
    box.classList.toggle('reads', !!file); shut.textContent = phone() && (file || cur) ? 'Back' : 'Close';
  }
  const here = () => project(file || cur || [...open].filter(p => p).at(-1) || kids.get('')?.[0]?.path || '');
  async function enter(p) {
    blip(1300, .03); if (hits) return reveal(p); if (!phone() && open.has(p)) { open.delete(p); return draw(); }
    try { await load(p); } catch { return trouble(p); } open.delete(p); open.add(p); cur = p; if (phone()) rows.scrollTop = 0; draw();
  }
  function trouble(p) { file = p; head.replaceChildren(el('h1', '', called(p))); body.replaceChildren(el('p', '', 'I cannot open this now. It is possible that it went away.')); draw(); }
  // The search looks at the names of files, and at the names of the tasks.
  let wait = 0; find.oninput = () => { clearTimeout(wait); const q = find.value.trim().toLowerCase(), n = ++turn; if (!q) { hits = null; return draw(); } wait = setTimeout(async () => {
    const p = here(), w = q.split(/\s+/), t = runs().filter(r => project(r[6]) === p && w.every(x => r[4].toLowerCase().includes(x))).slice(0, 8).map(r => ({ path: `${p}/.codeumbrella/runs/${base(r[6])}`, name: r[4], kind: 'folder', time: r[0], run: true })); let d; try { d = await ask(`${p}/${q}`, 'find'); } catch { d = { list: [], bad: true }; } if (n !== turn) return;
    hits = [...t, ...d.list.map(([f, kind, s, time, label]) => { const path = `${p}/${f}`, r = /^\.codeumbrella\/runs\/(run-[\w-]+)\//.exec(f), task = r && runOf(`${p}/.codeumbrella/runs/${r[1]}`); return { path, name: label || base(f), kind, n: s, time, sub: task ? `${task[4]}, ${day(task[0])}` : f }; })]; hits.bad = d.bad; rows.scrollTop = 0; draw();
  }, 220); };

  // ---------- the text
  // A JSON file, or each line of a JSONL file, as parts that open. Null if it is no good JSON. A bad line shows as it is.
  const words = v => { const c = v?.message?.content, b = Array.isArray(c) ? c[0] : c, x = v?.summary ?? v?.line ?? v?.why ?? (typeof b === 'string' ? b : b?.text ?? b?.thinking ?? b?.content ?? (b?.name && `${b.name}: ${Object.values(b.input || {}).find(i => typeof i === 'string') ?? ''}`)) ?? v?.result; return (typeof x === 'string' ? x : x ? JSON.stringify(x) : '').slice(0, 600); };
  function data(t, lines) {
    const all = el('div', 'tree'), read = x => { try { return [JSON.parse(x)]; } catch { } }, put = (k, v) => all.append(leaf(k, v, false)); let n = 0;
    if (lines) t.split('\n').forEach(x => { if (!x.trim()) return; n++; const v = read(x), at = v && Date.parse(v[0]?.time || v[0]?.timestamp); if (v) { put(at ? hm(at) : String(n), v[0]); if (words(v[0])) all.lastChild.firstChild.append(el('span', 'jw', words(v[0]))); } else all.append(el('p', '', x)); }); else { const v = read(t); if (!v) return null; if (v[0] && typeof v[0] === 'object') Object.entries(v[0]).forEach(([k, x]) => put(k, x)); else put('', v[0]); }
    const parts = [...all.children].filter(x => x.tagName === 'DETAILS'), set = on => { parts.forEach(x => { x.open = on; }); b.textContent = on ? 'Close all' : 'Open all'; }, b = button('Open all', () => set(b.textContent === 'Open all'), 'link'); if (parts.length && parts.length <= 5) set(true); return parts.length ? [b, all] : [all];
  }
  // A long line of code stays one line, and the page moves to the side. On the phone it wraps, and its next lines start more to the right.
  function code(t, prose) { const long = !prose && /[^\n]{1000}/.test(t), b = el('pre', prose || long ? 'prose' : '', prose || !phone() ? t : ''); if (long) b.classList.add('long'); if (!prose && phone()) b.append(...t.split('\n').map(x => el('div', '', x || '\n'))); return b; }
  // `times`: how much of a long file to get. The place where the person reads stays.
  async function show(p, name, times = 1) {
    file = p; if (name) names.set(p, name); draw(); blip(1500, .03); const n = called(p), trail = el('nav', 'crumbs'); trail.setAttribute('aria-label', 'The folders of this file'); way(p).slice(0, -1).filter(q => q !== p).forEach(q => trail.append(button(called(q), () => reveal(q), 'link'))); trail.append(el('b', '', n));
    let d; try { d = await ask(p, 'files', times); } catch { return file === p && trouble(p); } if (file !== p) return;
    let t = d.text ?? ''; const md = /\.md$|\/\.codeumbrella\/.*\.txt$/i.test(p), prose = md || /\.txt$/i.test(p), top = md && (isPage(p) ? /^# .*\n+ {4}(.+)\n/ : /\/(queue|papers\/tasks)\/[^/]+\.txt$/.test(p) ? /^(?:# )?(.+)\n?/ : /^# (.+)\n?/).exec(t); if (top) t = t.slice(top[0].length); const tree = /\.jsonl?$/i.test(p) && t.trim() && data(t, /l$/i.test(p));
    head.replaceChildren(trail, el('h1', '', top ? top[1].replace(/[`*]/g, '') : n), el('p', 'sub', [top && n, base(p) !== n && base(p), size(d.size), d.time && `changed ${day(d.time)}${day(d.time).startsWith('today') ? '' : ' ' + hm(d.time)}`, d.cut && 'only the first part is here'].filter(Boolean).join(', ')), ...(isQueue(parent(p)) && !/^run-\d+-\d+-\d\d-/.test(base(p)) ? [button('Change this task', () => change(p, top ? top[1].replace(/[`*]/g, '') : n), 'link')] : []));
    const held = times > 1 || body.contains(document.activeElement); body.replaceChildren(...(d.note ? [el('p', 'note', d.note)] : !t.trim() ? [el('p', 'note', 'This file is empty.')] : tree ? tree : md ? markdown(el, t, isPage(p) && ((word, to) => button(word, async () => { const q = `${parent(p)}/${to}`; await reveal(parent(q)); if (!box.hidden) show(q); }, 'link'))) : [code(t, prose)]), ...(d.cut ? [el('p', 'note', 'This file is long. Only its first part is here.'), ...(times < 64 ? [button('Show more of this file', e => { e.currentTarget.textContent = 'I get more of it…'; show(p, name, times * 4); }, 'link')] : [])] : [])); if (held) body.focus({ preventScroll: true }); if (times > 1) return; body.scrollTo(0, 0); if (phone()) shut.focus({ preventScroll: true });
  }
  // Opens each folder on the way to one path.
  async function reveal(p) { find.value = ''; hits = null; for (const q of way(p)) { await load(q).catch(() => { }); open.delete(q); open.add(q); } cur = p; if (phone()) file = null; draw(); [...rows.children].find(b => b.dataset.path === p)?.scrollIntoView({ block: 'nearest' }); }

  // ---------- the opening: the ball grows, its names stand on an arc, and then they fly into the list
  const spot = () => phone() ? { x: innerWidth * .06, y: innerHeight * .45, r: innerWidth * .4 } : { x: innerWidth * .33, y: innerHeight * .5, r: Math.min(innerHeight * .37, innerWidth * .25) };
  function end() { if (!stage) return; stage = ''; box.classList.remove('opening'); box.querySelectorAll('.ghost').forEach(g => g.remove()); }
  function start() {
    if (still) return; const { x, y, r } = spot(), l = [...rows.querySelectorAll('.f')].filter(b => b.getBoundingClientRect().bottom < innerHeight - 60).slice(0, phone() ? 7 : 9), step = Math.min(17, 128 / l.length); stage = 'arc'; began = performance.now(); box.classList.add('opening'); whoosh();
    l.forEach((b, k) => { const g = b.cloneNode(true), q = b.getBoundingClientRect(), a = (k - (l.length - 1) / 2) * step * Math.PI / 180, X = x + Math.cos(a) * (r + 46), Y = y + Math.sin(a) * (r + 46) - q.height / 2; g.className += ' ghost'; g.removeAttribute('data-path'); g.setAttribute('aria-hidden', 'true'); g.tabIndex = -1; g.style.setProperty('--a', a + 'rad'); box.append(g);
      const at = (u, v, s) => `translate(${u}px,${v}px) scale(${s})`; g.animate([{ opacity: 0, transform: at(x, y - q.height / 2, .4) }, { opacity: 1, transform: at(X, Y, 1.16), offset: .3, easing: 'linear' }, { opacity: 1, transform: at(X, Y, 1.16), offset: .6, easing: 'cubic-bezier(.6,0,.2,1)' }, { opacity: 1, transform: at(q.left, q.top, 1) }], { duration: 1650, delay: k * 35, fill: 'both', easing: 'cubic-bezier(.1,.8,.3,1)' }); });
    const n = began; setTimeout(() => { if (began === n && stage) stage = 'fly'; }, 1000); setTimeout(() => { if (began === n) end(); }, 1650 + l.length * 35);
  }
  box.addEventListener('pointerdown', end); box.addEventListener('keydown', e => {
    end(); const b = [...rows.querySelectorAll('.f')], k = b.indexOf(document.activeElement); if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); return find.value ? (find.value = '', find.oninput()) : leave(); } if (e.key === 'ArrowDown' && (k >= 0 || document.activeElement === find)) { e.preventDefault(); b[k + 1]?.focus(); } else if (e.key === 'ArrowUp' && k >= 0) { e.preventDefault(); (b[k - 1] || find).focus(); } else if (k >= 0 && (e.key === 'ArrowRight' || e.key === 'ArrowLeft') && b[k].getAttribute('aria-expanded') === String(e.key === 'ArrowLeft')) { e.preventDefault(); b[k].click(); } e.stopPropagation();
  });
  return {
    // One step back on a phone: from the text to the list, and then from folder to folder. False if there is no more.
    back() { if (!phone() || !(file || cur)) return false; if (file) file = null; else cur = parent(cur); draw(); return true; },
    async show(id, part) { // `id` is a task: `project/run`, or a file of the queue: `project/.codeumbrella/queue/file`. `part` is a folder of its papers, `tests` or `pr`, or the page `plan.md` of a goal
      const next = id?.includes('/.codeumbrella/queue/') && id;
      kids = new Map(); names = new Map(); bad = ''; open = new Set(); more = new Map(); file = null; hits = null; cur = ''; find.value = ''; box.hidden = false; rows.replaceChildren(el('p', 'sub', 'One moment.')); shut.textContent = 'Close'; box.classList.remove('reads');
      try { const all = await load(''), first = id ? project(id) : [...runs()].sort((a, b) => b[0] - a[0]).map(r => project(r[6])).find(p => all.some(x => x.path === p)) || all[0]?.path; if (first) { await load(first); open.add(first); if (phone()) cur = first; }
        if (next) { cur = parent(next); await load(cur); open.add(cur); } else if (id) { const runs_ = `${first}/.codeumbrella/runs`, run = `${runs_}/${id.split('/')[1]}`; await load(runs_); await load(run); open.add(runs_); open.add(run); cur = run; const p = part && kids.get(run).find(x => base(x.path) === part && x.kind === 'folder'); if (p) { await load(p.path); open.add(p.path); cur = p.path; } } } catch { bad = 'I cannot read the folders now. Close this, and open it again.'; }
      if (box.hidden) return; draw(); if (bad) return; const plan = next ? { path: next } : id && kids.get(cur)?.find(x => (part === 'plan.md' ? [part] : part && cur.endsWith('/' + part) ? ['README.md', 'body.md'] : ['spec.md']).includes(base(x.path))); start(); if (!phone()) (part === 'plan.md' ? body : find).focus({ preventScroll: true }); if (id) [...rows.children].find(b => b.dataset.path === cur)?.scrollIntoView({ block: 'nearest' }); if (plan) setTimeout(() => { if (!box.hidden && !file) show(plan.path, plan.name); }, still ? 0 : 1500);
    },
    hide() { end(); box.hidden = true; began = 0; turn++; },
    redraw() { if (!box.hidden) draw(); },
    pulse: () => stage ? Math.sin(Math.min(1, (performance.now() - began) / 1500) * Math.PI) : 0,
    // Where the ball goes, and its half width in pixels.
    ball() { if (stage === 'arc') return spot(); if (phone()) return { x: innerWidth / 2, y: innerHeight * .5, r: innerWidth * .4 }; const l = list.getBoundingClientRect().right, w = innerWidth - l; return file ? { x: innerWidth - Math.min(60, w * .06), y: innerHeight * .52, r: Math.min(innerHeight * .36, w * .3) } : { x: l + w / 2, y: innerHeight * .5, r: Math.min(innerHeight * .4, w * .42) }; },
  };
}
