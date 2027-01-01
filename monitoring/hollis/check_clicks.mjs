// The click robot: it uses the page of Hollis as a person does, and tells each fault that it finds.
//
//   node check_clicks.mjs                     about one minute, on a Mac size and a phone size
//   node check_clicks.mjs --seconds 300       more clicks
//   node check_clicks.mjs --seed 7            the same clicks again
//   node check_clicks.mjs --at <folder>       a different copy of `monitoring/hollis`
//   node check_clicks.mjs --out <folder>      also one picture for each fault
//
// It starts the server of Hollis in a new home folder with invented tasks. There, the commands `codeumbrella`,
// `claude`, `gh`, `tailscale` and `open` do nothing, and the browser reaches no other address. So no click gets
// to a true task. One line for each fault, and exit code 1 with a fault. It needs Node and Google Chrome.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const args = process.argv.slice(2), option = (name, other) => { const k = args.indexOf('--' + name); return k < 0 ? other : args[k + 1]; };
const HERE = path.resolve(option('at', import.meta.dirname)), OUT = option('out'), LOOK = option('look'), SECONDS = +option('seconds', 60), SEED = +option('seed', Math.floor(Date.now() / 864e5));
const SLACK = 12; // pixels: two rows can touch or overlap by this much, and one is still above the other
const SPEAKS = 60; // seconds: the longest time that the check of the stopped tasks waits for the end of the words
const CHROME = process.env.CHROME || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const wait = ms => new Promise(r => setTimeout(r, ms));
const random = seed => () => { seed = seed + 0x6D2B79F5 | 0; let t = Math.imul(seed ^ seed >>> 15, 1 | seed); t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t; return ((t ^ t >>> 14) >>> 0) / 2 ** 32; };

// A click on these can correctly change nothing. Each one has its reason.
const NOTHING = [[/Copied/, 'it is copied already'], [/Talk to Hollis/, 'the same message can be there already'], [/Show me round/, 'the tour can be on its first page already'], [/crumbs/, 'the list can show that folder already']];

// ---------- the invented factory
// Its stopped tasks of the last 24 hours, each with the minutes since its start. The first one has its own line below.
// Some stopped 15 to 23 hours before, and the last one started more than 24 hours before.
const LATE = [['Send a receipt by text', 240], ['Sort the plants by room', 420], ['Show the price with tax', 600], ['Count the visits of a page', 930], ['Keep a list of the gifts', 1050], ['Print the order of a customer', 1170], ['Tell when the soil is dry', 1290], ['Save the address of a customer', 1410], ['Move the old orders away', 1800]];
const EARLY = 'Find a product by its color';
const STOPPED = [EARLY, ...LATE.map(([name]) => name)];
function world(home) {
  const put = (file, text, mode) => { const f = path.join(home, file); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, text, { mode }); };
  const now = Date.now(), iso = m => new Date(now - m * 6e4).toISOString().slice(0, 19) + 'Z', id = (m, n) => `run-${Math.floor(now / 1000 - m * 60)}-${String(n).padStart(4, '0')}`;
  // It answers only `queue`, for the project with an automatic start. There, the first two tasks wait for the file of a run.
  put('bin/codeumbrella', '#!/bin/sh\n[ "$1" = queue ] && grep -q auto_start .codeumbrella/graph.yaml || exit 0\nn=0; for f in .codeumbrella/queue/*.txt; do echo "${f##*/}  Files: src/main.py"; n=$((n+1)); [ $n -gt 2 ] || echo "  Held: the run $(ls .codeumbrella/runs | tail -1) of an-earlier-task.txt has the status Running"; done\necho "Automatic start: on, 2 of 2 runs at work"\n', 0o755);
  for (const tool of ['open', 'muninn']) put('bin/' + tool, '#!/bin/sh\n[ "${0##*/}" != open ] || cp "$1" "$HOME/opened"\n', 0o755);
  for (const tool of ['claude', 'gh', 'tailscale']) put('bin/' + tool, '#!/bin/sh\nexit 1\n', 0o755);
  // A simulated voice: 14 seconds of silence for each sentence.
  put('share/codeumbrella/hollis/voice/bin/python', `#!/usr/bin/python3
import base64, io, json, sys, wave
b = io.BytesIO(); w = wave.open(b, 'wb'); w.setnchannels(1); w.setsampwidth(2); w.setframerate(8000); w.writeframes(bytes(224000)); w.close()
print('{}', flush=True)
for line in sys.stdin: print(json.dumps(dict(sound=base64.b64encode(b.getvalue()).decode())), flush=True)
`, 0o755);
  const names = ['shop', 'a-project-with-a-long-name', 'garden'], base = p => `${p}/.codeumbrella/`; let n = 0;
  put('config/codeumbrella/projects', names.map(p => path.join(home, p)).join('\n') + '\n');
  for (const p of names) { put(base(p) + 'graph.yaml', p === names[1] ? 'auto_start: {max_runs: 2}\n' : ''); put(p + '/src/main.py', 'print("' + 'a long line of code '.repeat(12) + '")\n'); put(p + '/README.md', `# ${p}\n\nAn invented project.\n`); put(p + '/data.jsonl', '{"a": 1, "b": [1, 2]}\n'.repeat(40)); }
  const bad = 'The test `the_shop_sends_one_receipt` is bad: the shop sent two.', steps = [['plan', 6], ['attack_plan', 5], ['look_at_tests', 20], ['build', 18], ['check_tests', 9], ['check_review', 8], ['approval', 12], ['merge', 1], ['wait_for_merge', 2]];
  const run = (p, m, task, status, at, count, more = {}) => {
    const rid = more.id || id(m, ++n), d = `${base(p)}runs/${rid}/`, log = [], events = [{ event: 'started', time: iso(m), ...more.start }]; let t = m;
    for (const [step, k] of (more.steps || steps).slice(0, count)) {
      const gate = ['look_at_tests', 'approval', 'look_at_tasks'].includes(step); t -= k;
      if (gate) events.push({ event: 'asked', step, time: iso(t + k) }, { event: 'answered', step, ok: true, time: iso(t) });
      log.push({ step, ok: true, time: iso(t), seconds: k * 60, summary: gate ? 'The person said yes.' : `The step is complete. It changed \`src/main.py\` and has 4 tests.`, ...(gate || /merge/.test(step) ? {} : { worker_seconds: k * 50, dollars: 1.25, turns: 9, model: 'claude-opus-5-6', tokens_in: 4000, tokens_out: 900 }) });
    }
    if (status === 'Waiting') events.push({ event: 'asked', step: at, time: iso(t) });
    if (more.why) events.push({ event: 'waits', step: at, time: iso(t), why: more.why });
    if (status === 'Stopped') log.push({ step: at, ok: false, time: iso(t), seconds: 60, summary: bad, worker_seconds: 60, dollars: .5 });
    put(d + 'state.json', JSON.stringify({ task, status, at, since: iso(t), note: status === 'Stopped' ? `Step ${at}: the same fault came back: ${bad}` : 'Look', total: { dollars: log.reduce((a, x) => a + (x.dollars || 0), 0), workers: log.length, seconds: 900 }, ...more.state }));
    put(d + 'log.jsonl', log.map(x => JSON.stringify(x) + '\n').join('')); put(d + 'events.jsonl', events.map((x, seq) => JSON.stringify({ seq, ...x }) + '\n').join('')); put(d + 'alive', ''); fs.utimesSync(path.join(home, d, 'alive'), now / 1000 + 86400, now / 1000 + 86400); /* no command renews it here */ put(d + 'task.txt', task);
    put(d + 'papers/spec/spec.md', '# The plan\n\n## Decisions\n\n- D1. The shop sends **one** receipt with `send()`.\n\n## What the work does\n\n1. A line of code:\n\n   ```python\n   send(receipt)\n   ```\n\n| Part | Work |\n|---|---|\n| `main.py` | One call |\n'); put(d + 'papers/tests/README.md', '# The tests\n\nThey check the receipt.\n'); put(d + 'papers/tests/test_shop.py', '# One receipt\ndef test_one():\n    assert send() == 1\n'); put(d + 'papers/pr/title.txt', 'Send a receipt\n'); put(d + 'papers/pr/body.md', '## Purpose\n\nA customer gets a receipt.\n');
    if (status === 'Running' && !more.why) put(`${d}${at}.1.trace.jsonl`, [['Read', { file_path: '/x/src/main.py' }], ['Bash', { command: 'python3 -m unittest' }]].map(([name, input], k) => JSON.stringify({ type: 'assistant', timestamp: iso(4 - k), message: { id: 'm' + k, content: [{ type: 'text', text: 'I read the code of the receipt.' }, { type: 'tool_use', id: 'u' + k, name, input }] } }) + '\n').join(''));
    return rid;
  };
  const text = (a, b) => `${a}\n\nPurpose: ${b}\n\nFiles: \`src/main.py\``;
  run('shop', 100, text('Send a receipt after each payment', 'A customer knows that the payment is good.'), 'Waiting', 'look_at_tests', 2);
  put(base('garden') + 'out-149161-label.txt', `Run:      ${run('garden', 20, text('Print a label for each plant', 'The person finds a plant fast.'), 'Waiting', 'look_at_tests', 2)}\n`); // the chat answers this one
  run('garden', 130, text('Show the weather of the next day above the list of the plants', 'The person knows when to give water.'), 'Waiting', 'approval', 6);
  run('a-project-with-a-long-name', 60, text('Read the prices from a file', 'The person changes a price with no new version.'), 'Running', 'build', 3);
  run('garden', 12, text('Tell when a plant needs a larger pot', 'A plant has space to grow.'), 'Running', 'test_before', 0, { why: 'position' }); // these two wait for the computer
  run('shop', 70, text('Put the newest products first', 'A customer sees what is new.'), 'Running', 'check_tests', 4, { why: 'load' });
  run('shop', 200, text(EARLY, 'A customer finds it faster.'), 'Stopped', 'check_tests', 4);
  run('garden', 300, text('Keep the photos of the plants', 'The person sees how a plant grows.'), 'Done', null, 9);
  for (let k = 0; k < 24; k++) run(names[k % 3], 1500 + k * 1700, text(`Earlier task ${k + 1} of the project`, 'It made the project better.'), k % 7 === 3 ? 'Stopped' : 'Done', k % 7 === 3 ? 'build' : null, k % 7 === 3 ? 3 : 9);
  LATE.forEach(([name, m], k) => run(names[k % 3], m, text(name, 'A stopped task stays in view.'), 'Stopped', 'build', m > 1440 ? 2 : 3, m > 1440 ? { steps: [['plan', 6], ['build', 600]] } : {}));
  // A goal with four tasks. One is merged, one is at work and two wait.
  const goal = id(190, ++n), parts = ['Write the text of the receipt', 'Connect the email service', 'Send the receipt after a payment', 'Switch the receipts on and off'], file = k => `${goal}-0${k + 1}-part-${k + 1}.txt`, body = k => text(parts[k], 'The shop can send a receipt.') + (k > 1 ? `\nNeeds: ${file(k - 1)}` : '') + '\n';
  run('shop', 190, text('The shop sends a receipt by email', 'A customer gets a receipt after each payment.'), 'Running', 'do_tasks', 5, { id: goal, steps: [['copy_goal', 1], ['propose_tasks', 14], ['look_at_tasks', 22], ['queue_tasks', 1], ['open_trial', 1]], state: { conducting: true, goal_tasks: Object.fromEntries(parts.map((_, k) => [file(k), 1])) } });
  parts.forEach((_, k) => put(`${base('shop')}runs/${goal}/papers/tasks/${file(k)}`, body(k))); for (const k of [2, 3]) put(`${base('shop')}queue/${file(k)}`, body(k));
  // The page of the goal, as the factory writes it. A text of a worker can have marks in it, and they show as they are.
  put(`${base('shop')}runs/${goal}/plan.md`, `# Goal ${goal}\n\n    The shop sends a receipt by email\n\n[full goal](task.txt)\n\n**1 of 4 tasks complete.**\n\n**You:** nothing at this time.\n\nUpdated: 30 December, 08:00 UTC.\n\n| # | Task | Waits for | State |\n|---|---|---|---|\n${parts.map((_, k) => `| ${k + 1} | part-${k + 1} | ${k > 1 ? k : '-'} | ${['complete', 'at work', 'waits', 'waits'][k]} |\n`).join('')}${parts.map((_, k) => `\n## ${k + 1} part-${k + 1}: ${['complete', 'at work', 'waits', 'waits'][k]}\n\n[task](papers/tasks/${file(k)})\n\n    The shop can send a receipt.\n${k > 1 ? `\nCause:\n\n    # it waits for a different task\n\nNext: this task waits for task ${k}.\n` : ''}`).join('')}\n## Goal\n\nFull test: not done. Pull request (the change for your yes): none yet.\n\nIndented text is from a task or a worker. Nobody checked it.\n`);
  const made = run('shop', 140, body(0), 'Done', null, 9, { state: { goal }, start: { queue_file: file(0) } }); put(`${base('shop')}runs/${made}/merged`, 'Merge commit: abc\n'); run('shop', 50, body(1), 'Running', 'plan', 0, { state: { goal }, start: { queue_file: file(1) } });
  for (let k = 0; k < 14; k++) put(`${base('a-project-with-a-long-name')}queue/${String(k).padStart(2, '0')}-later.txt`, text(`Later task ${k + 1}: make a page with a long title quicker`, 'The page opens in one second.') + '\n');
}

// ---------- what the page is, in words. This part runs in the page.
function inPage() {
  const seen = e => e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !e.closest('[inert]') && e.getClientRects().length && +getComputedStyle(e).opacity > .05;
  const label = e => (e.getAttribute('aria-label') || e.innerText || e.title || e.id || e.tagName).trim().split('\n')[0].replace(/\d+/g, '0').slice(0, 44);
  const modal = () => [...document.querySelectorAll('dialog[open]')].at(-1) || innerWidth <= 760 && document.querySelector('body.home.door:not(.files):not(.goal) #cols'); // an open list covers the full phone
  const box = r => [r.left, r.top, r.right, r.bottom];
  const R = window.robot = {
    kind() { const v = J.view(); return [v.page, v.item ? 'step' : v.old ? 'earlier task' : v.task ? 'task' : '', v.moments ? 'moments' : '', ...[...document.querySelectorAll('dialog[open],#goal,#files,#deal,#card,#tour')].filter(seen).map(e => e.id), document.querySelector('.drawer h2,.drawer h1,#drawer h2') ? 'list' : ''].filter(Boolean).join(', '); },
    // All that a person can see change. A time that goes on is no change.
    state() {
      const v = J.view(), list = ['view ' + JSON.stringify(v), 'voice ' + J.V.state + J.V.muted + J.V.open, 'classes ' + document.body.className, 'focus ' + (/INPUT|TEXTAREA/.test(document.activeElement.tagName) && document.activeElement.id)];
      for (const e of document.querySelectorAll('[aria-pressed],[aria-expanded],[aria-selected],[aria-current],input,dialog,.on,.hot')) list.push([e.id || label(e), e.ariaPressed, e.ariaExpanded, e.ariaSelected, e.getAttribute('aria-current'), e.value, e.open, e.className].join(' '));
      for (const e of document.querySelectorAll('*')) if (e.scrollTop && seen(e)) list.push('scroll ' + (e.id || e.className) + Math.round(e.scrollTop));
      for (const l of document.body.innerText.split('\n')) if (l.trim()) list.push('text ' + l.trim().replace(/\d+ ?(s|sec\w*|min\w*|h|hours?)\b/g, 'time').replace(/\d\d:\d\d/g, 'time'));
      return list;
    },
    controls() {
      const top = modal(), out = []; R.at = [];
      for (const e of (top || document).querySelectorAll('button,a[href],summary,[role=button],[onclick],canvas:not(#c)')) {
        if (!seen(e) || e.disabled || getComputedStyle(e).pointerEvents === 'none' || e.tagName === 'CANVAS' && !e.onclick) continue;
        const r = e.getBoundingClientRect(); if (r.width < 2 || r.height < 2) continue;
        R.at.push(e); out.push({ n: R.at.length - 1, open: e.ariaPressed === 'true', label: label(e), look: e.tagName + '.' + [...e.classList].join('.') + (e.parentElement?.id || e.parentElement?.className || ''), way: !e.closest('#tour') && /^(back|close|home|all tasks|not now|leave|shut|end)\b|\bclose\b|back to/i.test(label(e)) || !!e.closest('#trail') });
      }
      const c = document.querySelector('#c'); // the drawn things: the page tells what is at a point, with the code that gets the click
      if (!top && J.hit) { const found = new Map(); for (let y = 8; y < innerHeight; y += 24) for (let x = 8; x < innerWidth; x += 24) if (document.elementFromPoint(x, y) === c) { const id = J.hit(x, y); if (id && id !== 'moment ' + J.view().seen && id !== 'step ' + J.view().id) found.set(id, [...(found.get(id) || []), [x, y]]); } for (const [id, p] of found) out.push({ at: p[p.length >> 1], thing: id, label: 'the drawn ' + id.split(' ')[0], look: 'drawn' }); }
      return out;
    },
    point(n) {
      const e = R.at[n]; if (!e?.isConnected || !seen(e)) return null;
      for (let p = e.parentElement; p; p = p.parentElement) if (/auto|scroll/.test(getComputedStyle(p).overflowY) && p.scrollHeight > p.clientHeight + 1) { const a = e.getBoundingClientRect(), b = p.getBoundingClientRect(); if (a.top < b.top + 40 || a.bottom > b.bottom - 40) p.scrollTop += a.top - b.top - b.height / 2; } else if (/auto|scroll/.test(getComputedStyle(p).overflowX) && p.scrollWidth > p.clientWidth + 1) p.scrollLeft += e.getBoundingClientRect().left - p.getBoundingClientRect().left - 20; // only what a person can scroll
      for (const r of e.getClientRects()) for (const [a, b] of [[.5, .5], [.2, .5], [.8, .5], [.5, .2], [.5, .8]]) { const x = r.left + r.width * a, y = r.top + r.height * b, q = document.elementFromPoint(x, y); if (q && (e === q || e.contains(q))) return [x, y]; }
      const r = e.getBoundingClientRect(), q = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); const part = e => e?.closest('dialog,.col,.gt,#files,#goal,#tour,#deal,#card,#gate,#drawer,.drawer,.sheet');
      if (q && part(q) && part(q) !== part(e)) return null; /* an open part is on it, and that part has its own exit */ return { behind: q ? q.id || q.className || q.tagName : 'the edge of the window' };
    },
    // A drawn thing moves, so its position is of this moment.
    where(id) { const p = [], c = document.querySelector('#c'); for (let y = 8; y < innerHeight; y += 12) for (let x = 8; x < innerWidth; x += 12) if (document.elementFromPoint(x, y) === c && J.hit(x, y) === id) p.push([x, y]); return p[p.length >> 1]; },
    ball() { const c = J.centre(); return [c.x, c.y, document.querySelector('#say').textContent + document.querySelector('#you').textContent, ['gate', 'bar'].map(n => { const e = document.querySelector('#' + n); return `${n} ${e.offsetTop}+${e.offsetHeight}`; }).join(', ')]; },
    // The faults of the layout: each short text is on one line, in the window, and not on a different text.
    layout() {
      const out = new Set(), texts = [], top = modal();
      for (const e of (top || document).querySelectorAll('div.r')) if (seen(e)) out.add(`a row that opens nothing: "${label(e)}"`);
      for (const e of document.querySelectorAll('.p .s')) if (e.offsetParent && e.children.length && e.clientHeight < 12) out.add(`a list that shows no row: "${label(e.parentElement)}"`);
      const walk = document.createTreeWalker(top || document.body, NodeFilter.SHOW_TEXT); while (walk.nextNode()) {
        const t = walk.currentNode, e = t.parentElement, s = t.data.trim(); if (!s || !seen(e) || e.closest('script,style,svg,#say,#you,[aria-hidden=true]')) continue;
        if (!e.closest('pre,code,.tree,.said,.diff,input') && /^#{1,6} \S|```|`[^`\n]+`|\*\*\S[^*]*\*\*/m.test(s)) out.add(`a text with raw markdown marks: "${label(e)}"`);
        const range = document.createRange(); range.selectNodeContents(t); const all = [...range.getClientRects()].filter(r => r.width > 1); if (!all.length) continue;
        let r = range.getBoundingClientRect(), l = Math.max(0, r.left), a = Math.max(0, r.top), k = Math.min(innerWidth, r.right), b = Math.min(innerHeight, r.bottom), side = false;
        // The page cuts a long project name in the small list with “…”, and the title has the full name. So its text ends at its edge.
        const own = e.matches('#rest em') && e.title === e.textContent && getComputedStyle(e), end = own && own.overflowX !== 'visible' && own.textOverflow === 'ellipsis' ? Math.min(r.right, e.getBoundingClientRect().right) : r.right;
        for (let p = e; p && p !== document.body; p = p.parentElement) { const c = getComputedStyle(p); if (c.overflowX !== 'visible' || c.overflowY !== 'visible') { const q = p.getBoundingClientRect(); l = Math.max(l, q.left); a = Math.max(a, q.top); k = Math.min(k, q.right); b = Math.min(b, q.bottom); if (/auto|scroll/.test(c.overflowX) && p.scrollWidth > p.clientWidth + 1) side = true; else if (c.overflowX !== 'visible' && c.textOverflow !== 'ellipsis' && end > q.right + 6 /* the space at the end of a line can stick out */ && r.left < q.right) out.add(`a text with a cut end: "${label(e)}"`); } }
        if (k - l < 2 || b - a < 4) continue;
        if (!side && (end > innerWidth + 3 || r.left < -3)) out.add(`a text that leaves the window: "${label(e)}"`);
        const lines = new Set(all.map(r => Math.round(r.top / 6))).size, name = e.closest('button:not(.name),h1,h2,h3') && s.length <= 24 && e.textContent.trim() === s || !/[\s/.]/.test(s) && s.length <= 40; if (name && lines > 1) out.add(`a short text on ${lines} lines: "${s.replace(/\d+/g, '0')}"`);
        for (const r of all) texts.push({ e, s, l: Math.max(l, r.left), a: Math.max(a, r.top), k: Math.min(k, r.right), b: Math.min(b, r.bottom), high: r.height });
      }
      for (let i = 0; i < texts.length; i++) for (let j = i + 1; j < texts.length; j++) {
        const p = texts[i], q = texts[j], w = Math.min(p.k, q.k) - Math.max(p.l, q.l), h = Math.min(p.b, q.b) - Math.max(p.a, q.a); if (w < 6 || h < .5 * Math.min(p.high, q.high) || p.e.contains(q.e) || q.e.contains(p.e)) continue;
        const x = Math.max(p.l, q.l) + w / 2, y = Math.max(p.a, q.a) + h / 2, hit = document.elementsFromPoint(x, y); // a full background between the two texts hides the lower one
        const solid = e => { for (let u = e; u && u !== document.body; u = u.parentElement) { const c = getComputedStyle(u), alpha = +(/rgba\(.*, ([\d.]+)\)/.exec(c.backgroundColor)?.[1] ?? 1); if (alpha > .75 && hit.includes(u) && !(u.contains(p.e) && u.contains(q.e))) return true; } return false; };
        if (!solid(p.e) && !solid(q.e)) out.add(`two texts at one position: "${label(p.e)}" and "${label(q.e)}"`);
      }
      const logo = document.querySelector('#logo'), g = logo?.getBoundingClientRect(); // the name of the product is in each view, and no text is on it
      if (!logo || !seen(logo) || g.width < 60) out.add('no logo'); else if (!top) for (const x of texts) if (Math.min(x.k, g.right) - Math.max(x.l, g.left) > 4 && Math.min(x.b, g.bottom) - Math.max(x.a, g.top) > 4) out.add(`a text on the logo: "${label(x.e)}"`);
      if (!top && J.view().page === 'home' && !J.view().task && innerWidth > 760) for (const [name, d] of J.flow?.gaps?.() || []) if (d > 130) out.add(`the name "${name}" is ${Math.round(d / 50) * 50} pixels from its stream`);
      return [...out];
    },
  };
}

// ---------- one browser
async function browser(port, code, size, folder) {
  const phone = size === 'phone', w = phone ? 390 : 1440, h = phone ? 844 : 900, at = await new Promise(r => { const s = import('node:net').then(n => { const v = n.createServer().listen(0, '127.0.0.1', () => { const p = v.address().port; v.close(() => r(p)); }); }); });
  const chrome = spawn(CHROME, ['--headless=new', `--remote-debugging-port=${at}`, `--user-data-dir=${folder}/chrome-${size}`, '--no-first-run', '--mute-audio', '--use-angle=metal', '--enable-unsafe-webgpu', '--autoplay-policy=no-user-gesture-required', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1', `--window-size=${w},${h}`, 'about:blank'], { stdio: 'ignore' });
  let page; for (let i = 0; i < 80 && !page; i++) { await wait(250); try { page = (await (await fetch(`http://127.0.0.1:${at}/json`)).json()).find(x => x.type === 'page'); } catch { /* it starts */ } }
  if (!page) { chrome.kill(); throw new Error('Google Chrome did not start'); }
  const ws = new WebSocket(page.webSocketDebuggerUrl), open = {}, errors = []; let id = 0, asked = 0, front; await new Promise(r => { ws.onopen = r; });
  ws.onmessage = e => {
    const m = JSON.parse(e.data); if (m.id) { open[m.id]?.(m.result || {}); delete open[m.id]; return; }
    if (m.method === 'Runtime.exceptionThrown') errors.push(String(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text).split('\n').slice(0, 2).join(' '));
    if (m.method === 'Page.windowOpen') front = alone().catch(e => console.error(`${size}: ${e.message}`));
    if (m.method === 'Page.fileChooserOpened' || m.method === 'Page.windowOpen' || m.method === 'Page.downloadWillBegin' || m.method === 'Network.requestWillBeSent' && m.params.request.method === 'POST') asked++;
  };
  const cmd = (method, params = {}) => new Promise((r, no) => { const t = setTimeout(() => no(new Error('no answer to ' + method)), 20000); open[++id] = x => { clearTimeout(t); r(x); }; ws.send(JSON.stringify({ id, method, params })); });
  const js = async x => { const r = await cmd('Runtime.evaluate', { expression: x, returnByValue: true, awaitPromise: true }); if (r.exceptionDetails) throw new Error(`${x.slice(0, 60)}: ${r.exceptionDetails.exception?.description?.split('\n')[0]}`); return r.result?.value; };
  for (const x of ['Runtime', 'Page', 'Network']) await cmd(x + '.enable'); await cmd('Page.setInterceptFileChooserDialog', { enabled: true });
  await cmd('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: 1, mobile: phone }); if (phone) await cmd('Emulation.setTouchEmulationEnabled', { enabled: true });
  await cmd('Page.addScriptToEvaluateOnNewDocument', { source: `localStorage.setItem('hollis-tour','yes'); addEventListener('DOMContentLoaded', () => (${inPage})())` });
  // A page behind a new window gives no answer to a touch. So the new window closes, and the page of Hollis is in front again.
  const alone = async () => { await wait(300); for (const x of await (await fetch(`http://127.0.0.1:${at}/json`)).json()) if (x.type === 'page' && x.id !== page.id) await fetch(`http://127.0.0.1:${at}/json/close/${x.id}`); await cmd('Page.bringToFront'); };
  const click = async (x, y) => { await front; if (phone) { await cmd('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] }); await cmd('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] }); } else for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await cmd('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 }); };
  const load = async hash => { await cmd('Page.navigate', { url: `http://127.0.0.1:${port}/${hash}` }); for (let i = 0; i < 60 && !await js('!!(window.J && window.robot && document.querySelector("#wake"))').catch(() => 0); i++) await wait(150); await js('document.querySelector("#wake").click()'); for (let i = 0; i < 40 && !await js('J.runs().length'); i++) await wait(200); await wait(1600); };
  await load('#' + code).catch(async e => { throw new Error(`${e.message}. The page: ${errors[0] || await js('document.body?.innerText.slice(0, 200)')}`); });
  return { js, cmd, click, load, errors, front: () => front, asked: () => asked, shot: async file => fs.writeFileSync(file, Buffer.from((await cmd('Page.captureScreenshot')).data, 'base64')), end: () => { ws.close(); chrome.kill(); } };
}

// ---------- the robot
async function walk(b, size, until) {
  const found = new Map(), done = new Map(), looks = new Map(), views = new Map(), pick = random(SEED), { js } = b; let clicks = 0, trail = [];
  const fault = async (rule, kind, more) => { const key = `${size}: ${rule} (${kind || 'first screen'})`; if (found.has(key)) return; found.set(key, [...trail.slice(-6), ...(more ? [more] : [])]); if (OUT) await b.shot(path.join(OUT, `${size}-${found.size}.png`)); };
  const state = () => js('robot.state()'), kindOf = () => js('robot.kind()'), more = (m, k) => m.set(k, (m.get(k) || 0) + 1);
  const press = async c => { const where = () => js(`robot.where(${JSON.stringify(c.thing)})`); let p = c.at && await where() || c.at, z;
    for (let k = 0; c.at && k < 8; k++, p = z || p) { await wait(200); z = await where(); if (z && Math.hypot(z[0] - p[0], z[1] - p[1]) < 3) break; } // the view can turn to its new position
    if (c.at && !z) return 'gone'; // it turned out of sight
    if (!p) { p = await js(`robot.point(${c.n})`); if (!p) return 'gone'; if (p.behind) return p; } clicks++; trail.push(c.label); await b.click(...p); return 'ok'; };
  // True if the page shows a change in 1.5 seconds that it does not make by itself.
  const changes = async act => {
    const a = await state(); await wait(200); const z = new Set(await state()), before = new Set(a), moving = new Set([...a.filter(x => !z.has(x)), ...[...z].filter(x => !before.has(x))]), posts = b.asked(), said = await act(); if (said !== 'ok') return said;
    for (let i = 0; i < 10; i++) { await wait(150); if (b.asked() !== posts) return true; const now = new Set(await state()); if ([...now].some(x => !z.has(x) && !moving.has(x)) || [...z].some(x => !now.has(x) && !moving.has(x))) return true; } return false;
  };
  const same = async () => { const one = await js('robot.layout()'); if (!one.length) return []; await wait(700); const two = new Set(await js('robot.layout()')); return one.filter(x => two.has(x)); };
  // A view can have no question or goal after the clicks before. Then the robot stays on the first screen.
  const go = async n => { await js(`try { ${VIEWS[(SEED + n) % VIEWS.length][1]} } catch {} 0`); await wait(1500); }; let turn = 0, lost = 0; await go(0);
  while (Date.now() < until) {
   try {
    await b.front(); const kind = await kindOf(), controls = await js('robot.controls()');
    if (!views.has(kind)) { views.set(kind, 0); await wait(900); for (const x of await same()) await fault(x, kind); }
    more(views, kind);
    // From time to time it goes to the first screen as a person does: with clicks only.
    if (clicks && clicks % 14 === 0 || !controls.length) {
      clicks++; let k = 0; const goes = new Set;
      for (; k < 20 && (await js('J.view().page') !== 'home' || await js('!!J.view().task') || await js('!!document.querySelector("dialog[open]")')); k++) { const out = (await js('robot.controls()')).filter(c => c.way), c = out.find(c => !goes.has(c.label)) || out[0]; if (!c) { await wait(900); if (k > 3) break; continue; } goes.add(c.label); await press(c); await wait(700); }
      if (await js('J.view().page') !== 'home' || await js('!!J.view().task') || await js('!!document.querySelector("dialog[open]")')) { await fault('no exit that a person can click', await kindOf()); await b.load(''); }
      else { await go(++turn); } // so each view gets its clicks
      continue;
    }
    const key = c => `${kind}|${c.look}|${c.label}`, score = c => (done.get(key(c)) || 0) * 3 + (looks.get(kind + c.look) || 0) * .5 + (c.way ? 2 : 0) + pick(), c = controls.map(c => [score(c), c]).sort((x, y) => x[0] - y[0])[0][1];
    more(done, key(c)); more(looks, kind + c.look);
    const ball = () => js('robot.ball()'), rest = async () => { const a = await ball(); await wait(250); const z = await ball(); return Math.hypot(a[0] - z[0], a[1] - z[1]) < 1 && z; }, home = kind === 'home' && await rest(), errors = b.errors.length; let r;
    try { r = await changes(() => press(c)); } catch (e) { await fault('the page gave no answer after a click: ' + e.message); await b.load(''); continue; }
    if (r?.behind) { await wait(500); const again = c.n != null && await js(`robot.point(${c.n})`); if (again?.behind) await fault(`"${c.label}" is behind "${again.behind}"`, kind); continue; }
    // A click on a card that is open already changes nothing.
    if (r === false && !c.open && trail.at(-2) !== c.label && !NOTHING.some(([x]) => x.test(c.look + c.label)) && !await changes(() => press(c))) await fault(`a click on "${c.label}" changes nothing`, kind, c.thing);
    if (b.errors.length > errors) await fault('an error of the page: ' + b.errors.at(-1).slice(0, 160), kind);
    if (home && await kindOf() === 'home' && !await js('J.view().task')) { await wait(700); const z = await ball(); if (z[2] === home[2] && Math.hypot(z[0] - home[0], z[1] - home[1]) > 8) await fault(`a click on "${c.label}" moves the ball ${Math.round(Math.hypot(z[0] - home[0], z[1] - home[1]) / 10) * 10} pixels`, kind, `${home[3]} became ${z[3]}`); }
    lost = 0;
   } catch (e) { if (++lost > 5) throw e; console.error(`${size} after ${trail.slice(-3).join(' > ')}: ${e.message}`); await wait(1000); await b.load(''); } // one bad moment of the browser does not end the run
  }
  return { found, clicks, views, done };
}

// How to get to each view.
const step = "{ const i = J.runs().findIndex(r => /prices/.test(r.name)); J.go(i, J.runs()[i].items.length - 1); }";
const VIEWS = [['first', ''], ['list', "document.querySelector('#menu button').click()"], ['hold', "[...document.querySelectorAll('#sum button')].find(e => /computer/.test(e.innerText)).click()"], ['queue', "[...document.querySelectorAll('#queued, #sum button')].filter(e => e.offsetParent !== null || e.offsetWidth).find(e => /queue/.test(e.innerText)).click()"], ['task', 'J.go(J.runs().findIndex(r => /prices/.test(r.name)))'], ['step', step], ['memory', 'J.memory()'], ['numbers', 'J.numbers()'], ['goal', 'J.goal(J.runs().find(r => r.goal).goal)'], ['files', "document.querySelector('#folder').click()"], ['no', "[...document.querySelectorAll('#gate button')].find(e => e.innerText.startsWith('No')).click()"], ['yes', "document.querySelector('#gate .yes').click()"]];

// One picture of each view, for a person or an AI that looks at them.
async function look(b, size) {
  for (const [name, go] of VIEWS) {
    await b.load(''); await b.js(go + ';0'); await wait(2600); await b.shot(path.join(LOOK, `${size}-${name}.png`));
  }
  await b.load('');
}

// The voice goes on after a click on a thing or a button, and only the page of the last touch speaks.
async function voice(b, size, found) {
  const { js } = b, bad = x => found.set(`${size}: ${x}`, []); await b.load(''); await js('J.V.ac?.resume()'); await js('J.home()'); await wait(4500);
  const talk = async () => { await js("void J.say('This is a long sentence about the work of the factory, and it goes on for a time.')"); await wait(1200); return js('J.V.state'); };
  await b.click(size === 'phone' ? 195 : 720, 12); await wait(400); if (await talk() !== 'speaks') return bad('the voice does not start');
  const at = await js('J.flow && (c => J.runs().map(r => J.flow.spot(r.id)).find(p => p && Math.hypot(p[0] - c.x, p[1] - c.y) > c.orb / 2 && document.elementFromPoint(...p)?.id === "c"))(J.centre())'); if (at) { await b.click(...at); await wait(1300); if (!await js('!!J.view().task')) bad('a click on a stream opens no task'); if (await js('J.V.state') !== 'speaks') bad('a click on a stream stops the voice'); }
  if (await talk() === 'speaks') { await js("document.querySelector('#folder').click()"); await wait(700); if (await js('J.V.state') !== 'speaks') bad('a click on “Files” stops the voice'); }
}

// A click on a count at the top left opens exactly the tasks of that count.
async function counts(b, size, found) {
  const { js } = b, all = await b.load('').then(() => js("[...document.querySelectorAll('#sum button')].map(e => e.innerText.replace(/\\s+/g, ' ').trim())")), seen = new Set();
  for (const [k, x] of all.entries()) {
    const n = parseInt(x), what = x.replace(/^\d+ /, ''); if (!n || /not shown|queued/.test(x)) continue; seen.add(what);
    await b.load(''); await js(`document.querySelectorAll('#sum button')[${k}].click()`); await wait(700);
    const got = await js("document.querySelectorAll('#cols .t[data-id]').length || +!!(J.view().task || J.view().page === 'goal')"); if (got !== n) found.set(`${size}: “${x}” opens ${got} tasks`, []);
  }
  for (const what of ['at work', 'wait for you', 'wait for the computer', 'stopped']) if (!seen.has(what)) found.set(`${size}: no count “${what}”`, []);
}

// Each stopped task of the last 24 hours has a name of a stream or a row. On a phone, the rows of the small list are the last,
// in the page code and on the screen. With an open question, the rows are in one line, so the left side counts too.
async function late(b, size, found) {
  await b.load('');
  // The words hide the rows, and they can start again. So one look reads the class and the rows.
  const look = `document.querySelector('#home.talk') ? null : {
    got: [...document.querySelectorAll('${size === 'phone' ? '#rows b' : '#names .name b, #rest b'}')].filter(e => e.checkVisibility({ visibilityProperty: true })).map(e => e.textContent),
    mixed: [...document.querySelectorAll('#rows button')].some((e, k, all) => k && !e.matches('.old') && all[k - 1].matches('.old')),
    screen: ${size === 'phone'} && (() => {
      const rows = [...document.querySelectorAll('#rows button')].filter(e => e.checkVisibility({ visibilityProperty: true })).map(e => ({ old: e.matches('.old'), box: e.getBoundingClientRect() }));
      const above = (a, b) => a.bottom <= b.top + ${SLACK}, before = (a, b) => above(a, b) || !above(b, a) && a.left < b.left;
      return rows.some(o => o.old && rows.some(s => !s.old && before(o.box, s.box)));
    })() }`;
  let seen = null; for (const until = Date.now() + SPEAKS * 1000; !(seen = await b.js(look)) && Date.now() < until;) await wait(500);
  if (!seen) return found.set(`${size}: Hollis speaks for more than ${SPEAKS} seconds, so the check of the stopped tasks did not run`, []);
  for (const name of STOPPED) if (!seen.got.includes(name)) found.set(`${size}: no name and no row for the stopped task “${name}”`, []);
  if (size === 'phone' && seen.mixed) found.set(`${size}: a row of a stream comes after a row of the small list`, []);
  if (seen.screen) found.set(`${size}: on the screen, a row of a stream comes after a row of the small list`, []);
}

// ---------- the start
const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'hollis-clicks-'))), ends = [];
const finish = () => { for (const f of ends.splice(0).reverse()) f(); for (let i = 0; i < 20; i++) try { return fs.rmSync(folder, { recursive: true, force: true }); } catch { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 200); } };
process.on('SIGINT', () => { finish(); process.exit(130); }); process.on('SIGTERM', () => { finish(); process.exit(143); });
let code = 0;
try {
  if (OUT) fs.mkdirSync(OUT, { recursive: true });
  const parts = await Promise.all(['Mac', 'phone'].map(async size => { // each size has its own server, because only one page speaks
    const home = path.join(folder, size); world(home);
    const net = await import('node:net'), port = await new Promise(r => { const v = net.createServer().listen(0, '127.0.0.1', () => { const p = v.address().port; v.close(() => r(p)); }); });
    const env = { HOME: home, PATH: `${home}/bin:/usr/bin:/bin`, XDG_CONFIG_HOME: home + '/config', XDG_DATA_HOME: home + '/share' }, log = fs.openSync(home + '/log', 'w'), start = (...a) => spawn('python3', ['-B', HERE + '/server.py', '--port', String(port), ...a], { env: { ...env, PATH: `${home}/bin:${process.env.PATH}` }, stdio: ['ignore', log, log] });
    const server = start(); ends.push(() => server.kill());
    for (let i = 0; i < 60; i++) { await wait(250); if (await fetch(`http://127.0.0.1:${port}/`).then(() => true, () => false)) break; }
    await new Promise(r => start('--open').on('exit', r)); const key = fs.readFileSync(home + '/opened', 'utf8').split('#')[1].split('"')[0];
    const b = await browser(port, key, size, folder); ends.push(b.end);
    if (LOOK) await look(b, size); const right = new Map(); await counts(b, size, right); await late(b, size, right); const r = await walk(b, size, Date.now() + SECONDS * 1000); right.forEach((v, k) => r.found.set(k, v)); await voice(b, size, r.found).catch(async e => { console.error(`${size} after the voice check: ${e.message}`); await b.load(''); await voice(b, size, r.found); }); return [size, r];
  }));
  for (const [size, r] of parts) {
    console.log(`${size}: ${r.clicks} clicks on ${r.done.size} different things in ${r.views.size} views. Seed ${SEED}.`);
    for (const [fault, trail] of r.found) { code = 1; console.log('FAULT ' + fault + (trail.length ? `\n      after: ${trail.join(' > ')}` : '')); }
    if (args.includes('--all')) console.log([...r.done.keys()].sort().join('\n'));
  }
} catch (e) { code = 2; console.error('The robot stopped: ' + e.message); for (const s of ['Mac', 'phone']) try { console.error(fs.readFileSync(`${folder}/${s}/log`, 'utf8').slice(-600)); } catch { /* it did not start */ } } finally { finish(); }
process.exit(code);
