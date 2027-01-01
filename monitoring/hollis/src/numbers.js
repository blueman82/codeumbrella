// "The numbers": each chart of the monitoring as blades of light round the ball. A blade starts at the zero ring, and its length is its value.
import { THREE, TAU, add, free, root, clamp } from './stage.js';
import { call } from './voice.js';

// R0 is the rim of the ball, so a blade grows out of him. BALL is his size for that rim. FAR is where the names stand.
const R0 = 3.4, LONG = 1.8, MOST = 10, FAR = R0 + LONG + .25; export const BALL = R0 / 1.25;
const Q = [['Where does the money go?', '#ffab3d'], ['How long do tasks wait for you?', '#6fd8ff'], ['What goes wrong, and who repairs it?', '#ff6b98'], ['How good is the first try?', '#6fe0e8'], ['Claude or Codex?', '#c3a8ff'], ['Is the factory well?', '#8fe9ff'], ['Other numbers', '#e9d9a8']];
const GROUP = { Cost: 0, 'Waits and stops': 1, Quality: 3, Health: 5, Walls: 2, 'Kills and clock': 5 };

// ---------- plain words
export const s_ = (n, w) => `${n.toLocaleString('en')} ${w}${n === 1 ? '' : 's'}`, up1 = s => s ? s[0].toUpperCase() + s.slice(1) : s;
export const span = t => { if (t < 1) return 'under 1 second'; if (t < 60) return s_(Math.round(t), 'second'); const m = Math.round(t / 60), h = Math.floor(m / 60), d = Math.floor(h / 24); if (m < 60) return s_(m, 'minute'); if (h < 24) return s_(h, 'hour') + (m % 60 ? ' ' + s_(m % 60, 'minute') : ''); return s_(d, 'day') + (h % 24 ? ' ' + s_(h % 24, 'hour') : ''); };
const big = n => n >= 1e9 ? `${+(n / 1e9).toFixed(1)} billion` : n >= 1e6 ? `${+(n / 1e6).toFixed(n >= 1e8 ? 0 : 1)} million` : Math.round(n).toLocaleString('en');
export const usd = n => '$' + (n >= 100 ? Math.round(n).toLocaleString('en') : n.toFixed(2)), date = t => new Date(t).toLocaleDateString('en-GB', { day: 'numeric', month: 'long' });
const kind = (col, unit) => /dollars/.test(col) || unit === 'currencyUSD' ? 'usd' : /tokens/.test(col) ? 'tok' : /seconds/.test(col) || unit === 's' ? 'sec' : unit === 'bytes' ? 'gb' : 'n';
const FMT = { usd, tok: n => big(n) + ' tokens', sec: span, gb: n => `${Math.round(n / 2 ** 30).toLocaleString('en')} GB`, n: n => (+n.toFixed(1)).toLocaleString('en'), pc: n => Math.round(n * 100) + '%' };
const WORDS = { Done: 'Merged', Stopped: 'Stopped', Running: 'At work', Waiting: 'Waits for an answer', unknown: 'Cause not known', error: 'An error', none: 'No wall was hit', no_start: 'Not allowed to start', null: 'No state recorded', claude: 'Claude', codex: 'Codex' };
const model = m => /^claude-/.test(m) ? m.slice(7).replace(/^(\w)(\w+)-(\d+)-(\d+)/, (_, a, b, c, d) => `${a.toUpperCase()}${b} ${c}.${d}`) : m === 'none' ? 'No model' : m;

// ---------- the charts that I know: question, plain name, the one sentence, the plain note. A chart that I do not know still shows.
// In a sentence: t = the top name, v = its value, all = the total of the chart, n = the count of items.
const most = (verb, noun) => x => `${x.t} ${verb}: ${x.v} of ${x.all}${noun ? ' ' + noun : ''}.`;
const C = {
  'Cost for each project': [0, 'Each project', most('costs the most'), 'Only the workers count here. The cost of the helper that finds causes is not in this chart.'],
  'Cost for each step': [0, 'Each kind of step', most('costs the most'), 'Only the workers count here. The cost of the helper that finds causes is not in this chart.'],
  'Cost for each role': [0, 'Each kind of worker', most('costs the most'), 'Each step belongs to one kind of worker. A step that the plan of the factory does not have counts as other.'],
  'Most costly runs': [0, 'The costliest runs', x => `The costliest run is ${x.t}, at ${x.v}.`, 'One run is one try at a task. The factory stops a run at its cost limit of $200.'],
  'Cost of each task over all its runs': [0, 'Each task, all tries', x => `The costliest task is ${x.t}, at ${x.v}.`, 'All tries of one task count together.'],
  'Dollars of runs that did not merge': [0, 'Spent on work that is not merged', 0, 'The cost of each run that did not end with a merge. It includes the helper that finds causes.'],
  'Wait time for each question type': [1, 'The wait for you', x => x.m ? `The longest wait was ${x.v}, at ${x.t}.` : `On average, ${x.t} waits about ${x.v} for your answer.`, 'Each question counts. Some times are estimates, and some include time when the computer slept. So read them as about right.'],
  'Load of the computer': [5, 'How busy the computer is', 0, 'The load is about the count of the commands that want a processor core. A step waits while it is above your limit.'],
  'Time that each run waited for the computer': [1, 'The wait for the computer', x => `The longest wait was ${x.v}, at ${x.t}.`, 'A run waits while the computer is too busy, or while a different run tests. This time is not work.'],
  'Questions that wait': [1, 'Questions for you now'], 'Tasks in the queue': [1, 'Tasks in the queue'],
  'Stops for each step': [2, 'Where the work stops', most('stops the work most', 'stops'), 'A stop is a point where the factory cannot go on by itself.'],
  'Tries of each step against max_tries': [2, 'How often a step tried again', x => `${x.t} needed the most tries: ${x.v} in one run.`, 'The most times one step ran in one run. The white mark is the limit in the plan of the factory. One run can have more than one round, so a count above the mark does not mean that the limit broke.'],
  'Time to close a stop, and who closed it': [2, 'How long a stop stayed open', x => `The longest stop stayed open for ${x.v}: ${x.t}.`, 'The time from the stop until someone started the run again or closed it.'],
  'Inspector fix rate': [2, 'The helper fixed the stop', 0, 'The helper looks for the cause of a stop. It counts as fixed when the next try of that step was good.'],
  'Open stops': [2, 'Stops that are still open'], 'Stops at no_locked_files': [2, 'Stops at locked files'], 'Stops for a changed paper': [2, 'Stops for a changed paper'],
  'Decisions of the inspector by wall': [2, 'What held the helper back', x => `${x.t}: ${x.v} of ${x.all} decisions of the helper.`, 'A wall is a safety rule. It can forbid the helper to start a run again.'],
  'Kills by cause class': [2, 'Why runs were cut off', x => `${x.t}: ${x.v} of ${x.all} runs that were cut off.`, 'A cut off run ended without a proper stop, for example when the computer restarted.'],
  'Kills': [2, 'Work lost by a cut off', x => `The most work lost in one cut off was ${x.v}: ${x.t}.`, 'The time from the last sign of life to the repair.'],
  'First-pass yield of each step': [3, 'Where the first try gets a no', x => `${x.t} most often gets a no at its first try: ${x.v} of the time.`, 'For each step of a worker, only its first try in each run counts. A longer blade means that more first tries got a no. A checker says no when it finds a fault. Steps with fewer than ten runs stay out.'],
  'First checker in the list that gives a bad result': [3, 'Which checker says no first', most('is most often the first checker to find a fault', 'runs'), 'Some checkers work at the same time. For each run, only the first one in the list that found a fault counts.'],
  'No of the person at look_at_tests': [3, 'You said no to the tests', 0, 'How often your answer to “Are the tests right?” was no.'],
  'No of the person at approval': [3, 'You said no to a merge', 0, 'How often your answer to “Merge this change?” was no.'],
  'Runs that saved lessons': [3, 'Runs that saved lessons'], 'Runs that tidied lessons': [3, 'Runs that tidied lessons'],
  'Repairs after a merge': [2, 'Repairs after a merge', 0, 'A repair is a follow-up task that the factory made after a merge. It counts when its run starts, so the number is a minimum.'],
  'Repairs of each merged run': [2, 'Repairs of each merged task', x => `${x.t} got the most repairs after its merge: ${x.v}.`, 'A repair is a follow-up task that the factory made after a merge. It counts when its run starts, so the number is a minimum.'],
  'Claude and Codex side by side': [4, 'Good results for each tool', x => x.n > 1 ? `${x.t} does best: ${x.v} of its steps are good.` : `${x.t} did all of the work, and ${x.v} of its steps were good.`, 'Each step of a worker counts. The bright part of the light is the good ones.'],
  'Cost for each model': [4, 'Each AI model', most('costs the most'), 'Only the workers count here. Codex gives no dollars.'],
  'Claude dollars': [4, 'Spent on Claude', 0, 'Only the workers count here.'], 'Codex tokens': [4, 'Tokens of Codex', 0, 'Codex gives no dollars, so only its tokens count.'],
  'Runs by status': [5, 'How the runs ended', x => { const d = x.items.find(i => i.name === 'Merged'); return d ? `${d.text} of ${x.all} runs are merged.` : `${x.t} leads: ${x.v} of ${x.all} runs.`; }, 'One run is one try at a task.'],
  'Sleep time of each run': [5, 'Time asleep during a run', x => `The computer slept longest during ${x.t}: ${x.v}.`, 'How long the computer slept while a run was at work.'],
  'Clock steps': [5, 'Jumps of the clock', x => `The largest jump of the clock was ${x.v}.`, 'A jump of the clock of the computer can make a time wrong.'],
  'Free disk space': [5, 'Free disk space'], 'Age of the last pass of the exporter': [5, 'Age of these numbers', 0, 'The time since the numbers were read last. It grows when the reader stops.'],
  'Bad lines in the last pass': [5, 'Records that I could not read'], 'Projects in the list': [5, 'Projects'],
};
const BY = { person: 'you', chat: 'the chat', clean: 'a clean up', inspector: 'the helper' }, WHY = { problem: 'after a problem', kill: 'after a cut off', person_stop: 'after you stopped it' }, low_ = s => s ? s[0].toLowerCase() + s.slice(1) : s;
const TWO = { cost_dollars: 'Dollars', cost_tokens: 'Tokens', task_dollars: 'Dollars', task_tokens: 'Tokens', wait_seconds: 'Average', longest_seconds: 'Longest' };
const SHARE = { first_good: 'first_runs', good_lines: 'all_lines' };

export function numbers(h) { // h: what main.js lends to this view. h.tall tells a screen that stands upright.
  let data = null, on = false, chart = '', measure = 0, sel = 0, hover = -1, g = null, mesh = null, unit = 40, mix = 1, items = [], cur = null, timer = 0, tapped = -1, drift = 0, seen = '';
  const $ = (t, c, x) => h.el(t, c, x), head = $('section', 'num-head'), read = $('div', 'num-read'); head.id = 'numhead'; read.id = 'numread'; read.setAttribute('aria-live', 'polite'); head.setAttribute('aria-label', 'The chart of the moment'); head.hidden = read.hidden = true; const around = $('div', 'num-around'); around.id = 'numfigs'; around.hidden = true; document.body.append(head, around, read);

  const place = (e, x, y, w) => { if (e.x !== x || e.y !== y || e.w !== w) { e.x = x; e.y = y; e.w = w; e.style.left = x + 'px'; e.style.top = y + 'px'; e.style.width = w + 'px'; } }; // no new text in a frame
  // ----- the data as a list of charts, each with its question
  const stepName = c => `“${up1(data.steps[c]?.replace(/^Question: /, '') || String(c).replaceAll('_', ' '))}”`;
  const nums = c => c.columns.filter((k, i) => c.rows.some(r => typeof r[i] === 'number') && !/^(project|run_id|step|title)$/.test(k));
  const isFig = c => { const known = C[c.title]; if (known) return !known[2]; return c.rows.length === 1 && c.rows[0].every(v => typeof v !== 'string'); };
  const charts = () => (data?.charts || []).map(c => { const k = C[c.title]; return { c, id: c.group + '/' + c.title, q: k ? k[0] : GROUP[c.group] ?? 6, name: k ? k[1] : up1(c.title.replaceAll('_', ' ')), say: k?.[2], note: k ? k[3] || '' : c.note, fig: isFig(c) }; });
  // The entries of one question: each chart with blades, and one entry for all of its single figures.
  const entries = q => { const all = charts().filter(x => x.q === q), f = all.filter(x => x.fig); return [...all.filter(x => !x.fig), ...(f.length ? [{ id: 'figures' + q, q, name: 'Single figures', figs: f }] : [])]; };
  const flat = () => Q.flatMap((_, q) => entries(q));

  // ----- a row that is a task: its everyday name, and the way to it
  const norm = s => String(s || '').toLowerCase().replace(/[^a-z]/g, '').slice(0, 60);
  function task(c, r) {
    const at = k => r[c.columns.indexOf(k)], project = at('project'), id = at('run_id'), title = at('title'), p = h.D().factory.projects.find(p => p.name === project);
    if (p?.hidden || title === 'Hidden task') return { name: 'Hidden task', project };
    const x = p?.runs.find(x => id ? x[6] === project + '/' + id : norm(x[5]) && norm(x[5]) === norm(title));
    if (x) return { name: x[4], project, id: x[6] };
    const t = +String(id || '').split('-')[1];
    const full = String(title || '').replaceAll('`', ''), words = full.split(/[.:;,] /)[0].split(' ');
    return { name: title ? words.slice(0, 6).join(' ') + (words.length > 6 ? '\u00a0…' : '') : `A task of ${project}${t ? ', ' + date(t * 1000) : ''}`, project, full }; // the blade has a short name; the other places show the whole title
  }

  // ----- one chart as items, the largest first
  function build(x) {
    const c = x.c, n = nums(c), col = k => c.columns.indexOf(k), two = n.filter(k => TWO[k]), share = n.find(k => SHARE[k] && n.includes(SHARE[k])), tries = col('tries') >= 0 && col('max_tries') >= 0;
    const value = share ? share : two.length > 1 ? two[Math.min(measure, two.length - 1)] : tries ? 'tries' : n.find(k => /dollars|seconds|wait|fails|stops|kills|runs|decisions/.test(k)) || n[0], form = share ? 'pc' : kind(value || '', c.unit);
    // Only a step of a worker can fail a first try in a way that tells something. A worker has a cost or tokens.
    const yields = share === 'first_good', work = new Set((data.charts.find(x => x.title === 'Cost for each step')?.rows || []).filter(r => r[1] || r[2]).map(r => r[0]));
    const rows = yields ? c.rows.filter(r => (!work.size || work.has(r[col('step')])) && r[col('first_runs')] >= 10) : c.rows;
    const list = rows.map(r => {
      const v = r[col(value)], isTask = col('project') >= 0 && (col('run_id') >= 0 || col('title') >= 0), label = c.columns.findIndex((k, i) => !n.includes(k) && typeof r[i] === 'string');
      let it;
      if (isTask) it = task(c, r);
      else { const k = col('step') >= 0 ? 'step' : col('checker') >= 0 ? 'checker' : c.columns[Math.max(0, label)], raw = r[col(k)]; it = { name: k === 'step' || k === 'checker' ? stepName(raw) : k === 'model' ? model(raw) : k === 'time' ? date(raw) : k === 'role' ? up1(raw) : WORDS[raw] ?? (k === 'project' ? raw : up1(String(raw).replaceAll('_', ' '))) }; }
      if (share) { const all = r[col(SHARE[share])], good = yields ? all - v : v; Object.assign(it, { v: all ? good / all : null, text: all ? FMT.pc(good / all) : 'no record', more: all ? `${good.toLocaleString('en')} of ${all.toLocaleString('en')} ${yields ? 'first tries got a no' : 'tries were good'}` : '' }); }
      else { it.v = typeof v === 'number' ? v : null; it.text = it.v == null ? 'no record' : FMT[form](it.v); if (tries) { it.mark = r[col('max_tries')]; it.more = `The limit is ${it.mark}`; } }
      if (two.length > 1) { const o = two.find(k => k !== value), w = r[col(o)]; if (typeof w === 'number') it.more = TWO[o] === 'Tokens' ? FMT.tok(w) : `${TWO[o]}: ${FMT[kind(o, c.unit)](w)}`; }
      const get = k => r[col(k)], when = get('stopped');
      if (when) it.more = [date(when), col('step') >= 0 && stepName(get('step')), col('how') >= 0 && (get('how') ? `${get('how') === 'resumed' ? 'started again' : 'closed'} by ${BY[get('by')] ?? get('by')}` : 'still open'), col('why') >= 0 && WHY[get('why')], col('cause_class') >= 0 && low_(WORDS[get('cause_class')] ?? get('cause_class'))].filter(Boolean).join(', ');
      if (col('status') >= 0 && isTask) it.more = WORDS[get('status')] ?? get('status');
      if (col('runs') >= 0 && isTask) it.more = [s_(get('runs'), 'run'), it.more].filter(Boolean).join(', ');
      // A chart that I do not know shows each of its other numbers in words.
      if (!C[c.title]) it.more = n.filter(k => k !== value && typeof get(k) === 'number').map(k => `${k.replaceAll('_', ' ')}: ${FMT[kind(k, c.unit)](get(k))}`).join(', ') || it.more;
      return it;
    }).sort((a, b) => (b.v ?? -1) - (a.v ?? -1));
    // Only a few blades, so each one has a name. The rest of a sum is one blade, but only if it does not hide the others.
    const room = h.phone() ? 4 : col('stopped') >= 0 ? 6 : innerHeight < 800 || list.some(i => i.project) ? 8 : MOST, // only as many as can each have a name
      many = list.length > room, shown = list.slice(0, room), total = share ? null : list.reduce((s, i) => s + (i.v || 0), 0);
    let rest = '';
    if (many && !share && !tries && /^(usd|tok|n)$/.test(form)) { const add = from => list.slice(from).reduce((s, i) => s + (i.v || 0), 0), sum = add(room - 1); if (sum && sum <= shown[0].v * 1.5) shown.splice(room - 1, 1, { name: 'All others', v: sum, text: FMT[form](sum), more: `${list.length - room + 1} more together`, other: true }); else if (add(room)) rest = `The other ${list.length - room} together: ${FMT[form](add(room))}`; }
    const max = share ? 1 : Math.max(0, ...shown.map(i => Math.max(i.v || 0, i.mark || 0)));
    shown.forEach(i => { i.len = max ? (i.v || 0) / max * LONG : 0; });
    return { x, items: shown, all: list, many, rest, phone: h.phone(), share, form, max, total, two: two.length > 1 ? two : null };
  }
  function sentence(b) {
    const i = b.items.find(i => i.v != null), x = b.x;
    if (!i) return x.c.title === 'Clock steps' ? 'The clock of the computer made no jumps.' : 'No record of this yet.';
    if (!b.share && !i.v) return 'Each value in this chart is zero.';
    const ctx = { t: i.project && b.x.c.columns.includes('title') ? `“${i.full?.length <= 90 ? i.full : i.name}”` : i.name, v: i.text, all: b.total == null ? '' : FMT[b.form](b.total), n: b.items.length, m: measure, items: b.items };
    const t = x.say ? x.say(ctx) : b.total && /usd|^n$/.test(b.form) ? `${i.name} is the largest: ${i.text} of ${ctx.all}.` : `${i.name} is the largest, at ${i.text}.`;
    return up1((b.form === 'tok' ? t.replace('costs the most', 'uses the most').replace('costliest', 'hungriest').replace(' tokens of ', ' of ') : t).replace(/A task of/g, 'a task of'));
  }
  // ----- the single figures
  function figure(x) {
    const c = x.c, r = c.rows[0], n = nums(c);
    if (!r || !n.length || n.every(k => r[c.columns.indexOf(k)] == null)) return { name: x.name, text: c.rows.length || c.columns.length ? 'None' : 'Not known', sub: c.columns.length ? 'Nothing is recorded' : 'The reader of the numbers is off', x };
    const v = k => r[c.columns.indexOf(k)], a = v(n[0]);
    if (n.length > 1) { const b = v(n[1]); return { name: x.name, text: `${a.toLocaleString('en')} of ${b.toLocaleString('en')}`, sub: b ? `${Math.round(a / b * 100)} in each 100` : '', x }; }
    return { name: x.name, text: FMT[kind(n[0], c.unit)](a), sub: '', x };
  }

  // ---------- the blades: one mesh of light, with room for the most that one chart shows
  const room = MOST, geo = new THREE.InstancedBufferGeometry(), base = new THREE.PlaneGeometry(1, 1), attr = {}; base.translate(0, .5, 0); geo.index = base.index; geo.setAttribute('position', base.attributes.position);
  for (const [n, s] of [['fA', 4], ['tA', 4], ['fB', 2], ['tB', 2], ['aOn', 1]]) { attr[n] = new THREE.InstancedBufferAttribute(new Float32Array(room * s), s).setUsage(THREE.DynamicDrawUsage); geo.setAttribute(n, attr[n]); }
  const U = { uM: { value: 1 }, uC: { value: 0 }, uA: { value: 0 }, uCol: { value: new THREE.Color() } }, want = new THREE.Color();
  const material = () => new THREE.ShaderMaterial({ ...add, side: 2, uniforms: U,
    vertexShader: `attribute vec4 fA,tA;attribute vec2 fB,tB;attribute float aOn;uniform float uM,uC,uA;varying vec2 p;varying float L,F,K,W,b,on,id;
    void main(){vec4 A=mix(fA,tA,uM);vec2 B=mix(fB,tB,uM);id=float(gl_InstanceID);float a=A.x+sin(uC*.5+id*1.7)*.004;W=A.y*(1.+aOn*.5);L=A.z*uA;F=B.x*uA;K=B.y;b=A.w;on=aOn;
    float x=position.x*W*5.,y=mix(-.3,max(L,K)+.45,position.y);p=vec2(x,y);vec2 d=vec2(sin(a),cos(a)),s=vec2(d.y,-d.x);gl_Position=projectionMatrix*modelViewMatrix*vec4(d*(${R0.toFixed(2)}+y+aOn*.12)+s*x,aOn*.05,1.);}`,
    fragmentShader: `uniform vec3 uCol;uniform float uC,uA;varying vec2 p;varying float L,F,K,W,b,on,id;
    void main(){float u=abs(p.x)/(W*.5),px=max(fwidth(u),.001);float body=(1.-smoothstep(1.-px,1.+px,u))*step(0.,p.y)*step(p.y,F),glow=exp(-u*u*.3)*smoothstep(-.18,.05,p.y)*(1.-smoothstep(F,F+.3,p.y));
    float along=clamp(p.y/max(F,.01),0.,1.),flow=.85+.15*sin(p.y*9.-uC*3.+id*2.);float core=exp(-u*u*14.),run=pow(.5+.5*cos(6.2832*(p.y*.6-uC*.45+id*.37)),8.),air=.8+.2*sin(uC*1.7+id*1.9);
    float thr=0.;for(int i=0;i<9;i++){float n=float(i),q=W*.62*sin(n*2.4+p.y*(2.2+n*.3)+sin(p.y*4.+n)*.5-uC*.7)*(.35+.65*along);float e=abs(p.x-q)/max(fwidth(p.x),1e-4);thr+=(1.-smoothstep(.4,1.9,e))*(.3+.9*pow(.5+.5*cos(6.2832*(p.y*.9+n*.37-uC*.6)),4.));}thr*=step(-.1,p.y)*step(p.y,F);vec3 c=uCol*thr*.95+uCol*glow*.22*air+mix(uCol,vec3(1.),.5)*core*body*(.18+.6*run);
    float ghost=step(0.,p.y)*step(p.y,L)*step(F,p.y)*(smoothstep(1.-px*3.,1.-px,u)*(1.-smoothstep(1.,1.+px,u))*.55+body+step(u,1.)*.05);c+=uCol*ghost;
    vec2 q=vec2(p.x,p.y-F);float tip=exp(-dot(q,q)/(W*W*.2+.002));c+=mix(uCol,vec3(1.),.75)*tip*(F>.015?.9:.45)*air;
    if(K>0.){float k=1.-smoothstep(.018,.034,abs(p.y-K));c+=vec3(1.,.97,.9)*k*step(u,2.1)*.9;}
    gl_FragColor=vec4(min(c*b*(1.+on*.8),vec3(1.25))*uA,1.);}` });
  function lights(list) { // the new shape starts from where the light is now, so it flows into it
    const m = mix, A = attr.fA.array, B = attr.tA.array, E = attr.fB.array, F = attr.tB.array, n = list.length, old = items.length;
    for (let k = 0; k < room; k++) { for (let j = 0; j < 4; j++) A[k * 4 + j] += (B[k * 4 + j] - A[k * 4 + j]) * m; for (let j = 0; j < 2; j++) E[k * 2 + j] += (F[k * 2 + j] - E[k * 2 + j]) * m; }
    const gap = TAU / Math.max(n, 1), wide = Math.min(.5, R0 * gap * .42);
    for (let k = 0; k < room; k++) {
      const i = list[k]; if (k >= old) { A.set([i ? (k + .5) * gap : 0, 0, 0, 0], k * 4); E.set([0, 0], k * 2); }
      if (!i) { B.set([B[k * 4], .02, 0, 0], k * 4); F.set([0, 0], k * 2); continue; }
      i.a = n > 1 ? (k + .5) * gap : TAU / 4; /* one blade alone lies to the side, clear of the words */ const full = cur.share ? LONG : i.len, top = cur.max && !cur.share ? (i.v || 0) / cur.max : i.v || 0;
      B.set([i.a, wide, full, i.v == null || i.other ? .3 : .55 + .45 * top ** .6], k * 4); F.set([i.len, i.mark && cur.max ? i.mark / cur.max * LONG : 0], k * 2);
    }
    for (const a of ['fA', 'tA', 'fB', 'tB']) attr[a].needsUpdate = true; geo.instanceCount = Math.max(n, old); mix = h.still ? 1 : 0;
  }

  // ---------- the words round the light
  function set(id) {
    const all = flat(); if (!all.length) return; const e = all.find(e => e.id === id) || all[0]; if (e.id !== chart) { measure = 0; sel = 0; tapped = -1; } chart = e.id; hover = -1;
    cur = e.figs ? { x: e, items: [], all: [], figs: e.figs.map(figure) } : build(e); lights(cur.items); items = cur.items; sel = clamp(sel, 0, Math.max(0, items.length - 1)); want.set(Q[e.q][1]);
  }
  const listPage = () => {
    const box = $('div', 'tree num-list'); cur.all.slice().sort((a, b) => (b.v ?? -1) - (a.v ?? -1)).forEach(i => { const r = h.row('', i.full || i.name, i.more || '', i.text, '', i.id ? () => { document.querySelector('#raw').close(); h.open(i.id); } : null); box.append(r); });
    h.page(`${cur.x.name}: all ${cur.all.length}`, [box]);
  };
  function header() {
    const q = cur.x.q, note = cur.figs ? null : cur.x.note, top = $('small', '', Q[q][0]), tools = $('div', 'num-tools');
    head.style.setProperty('--k', Q[q][1]); head.replaceChildren(top, $('h1', '', cur.figs ? 'Single figures' : cur.x.name));
    if (!cur.figs) head.append($('p', 'num-say', sentence(cur)));
    if (cur.two) cur.two.forEach((k, m) => { const b = h.button(TWO[k], () => { measure = m; sel = 0; set(chart); h.render(); document.querySelector('#numhead [aria-pressed="true"]')?.focus(); }, 'num-b'); b.setAttribute('aria-pressed', m === Math.min(measure, cur.two.length - 1)); tools.append(b); });
    if (!cur.figs && cur.all.length) tools.append(h.button(cur.many ? `All ${cur.all.length} as a list` : 'As a list', listPage, 'link'));
    if (note) tools.append(h.button('What is this?', () => h.page(cur.x.name, [$('div', 'read', note + (cur.many ? `\n\nThe light shows the largest of ${cur.all.length}. The list has all of them.` : ''))]), 'link'));
    if (cur.rest) tools.append($('span', 'num-of', cur.rest));
    head.append(tools); around.hidden = !cur.figs; around.classList.toggle('one', cur.figs?.length === 1); around.style.setProperty('--k', Q[q][1]);
    around.replaceChildren(...(cur.figs || []).map(i => { const e = $(i.x.note ? 'button' : 'div', 'num-fig'); e.append($('b', '', i.text), $('span', '', i.name)); if (i.sub) e.append($('small', '', i.sub)); if (i.x.note) e.onclick = () => h.page(i.name, [$('div', 'read', i.x.note)]); return e; }));
  }
  function readout() {
    const i = items[hover >= 0 ? hover : sel]; read.hidden = !i || !on || h.phone() && !i.id; if (!i) return read.replaceChildren();
    const t = $('div'); t.append($('b', '', i.text), $('span', '', i.full || i.name)); if (i.more) t.append($('small', '', i.more)); read.style.setProperty('--k', Q[cur.x.q][1]); read.replaceChildren(t);
    if (i.id) read.append(h.button('Open the task', () => h.open(i.id), 'b'));
    document.querySelectorAll('.tag.num').forEach(e => e.classList.toggle('hot', +e.dataset.k === (hover >= 0 ? hover : sel)));
  }
  function pick(k) { sel = k; hover = -1; readout(); h.tags(); h.blip(1500, .02); }
  const move = d => { const all = flat(), k = all.findIndex(e => e.id === chart); choose(all[(k + d + all.length) % all.length].id); };
  function choose(id, focus) { set(id); h.blip(1300, .04); h.render(); if (focus) [...document.querySelectorAll('.num-menu .on')].at(-1)?.focus(); }

  async function load() {
    try { const p = await call('numbers.json'); if (!p.ok) throw 0; const text = await p.text(); if (!on) return; if (text === seen && data) return; seen = text; data = JSON.parse(text); set(chart); const t = document.activeElement?.closest('#numhead, .num-menu') && document.activeElement.textContent; h.render(); if (t) [...document.querySelectorAll('#numhead button, .num-menu button')].find(b => b.textContent === t)?.focus({ preventScroll: true }); }
    catch { if (on && !data) head.replaceChildren($('p', 'num-say', 'I cannot read the numbers now. My server gives no answer.')); }
  }

  return {
    show(yes) {
      if (yes === on) return; on = yes; document.body.classList.toggle('numbers', yes); head.hidden = !yes; read.hidden = around.hidden = true; clearInterval(timer);
      if (!yes) { if (g) free(g); g = mesh = null; U.uA.value = 0; items = []; cur = null; return; }
      g = new THREE.Group(); mesh = new THREE.Mesh(geo, material()); mesh.frustumCulled = false; g.add(mesh); root.add(g); geo.instanceCount = 0; attr.fA.array.fill(0); attr.tA.array.fill(0);
      head.replaceChildren($('p', 'num-say', 'I read the numbers. One moment.')); if (data) set(chart); timer = setInterval(load, 30000); load();
    },
    // the questions, and the charts of the chosen one
    panels(L) {
      if (!cur) return; if (!cur.figs && cur.phone !== h.phone()) set(chart); header(); readout();
      const p = h.P(L, 'The numbers', 'grow num-menu', 'The numbers'), s = $('div', 's');
      Q.forEach(([q, colour], k) => { const list = entries(k); if (!list.length) return; const open = k === cur.x.q, b = h.button(q, () => choose(list[0].id, true), 'num-q' + (open ? ' on' : '')); b.style.setProperty('--k', colour); b.setAttribute('aria-expanded', open); s.append(b); if (open) list.forEach(e => { const c = h.button(e.name, () => choose(e.id, true), 'num-c' + (e.id === chart ? ' on' : '')); c.style.setProperty('--k', colour); if (e.id === chart) c.setAttribute('aria-current', 'true'); s.append(c); }); });
      p.append(s);
      // A phone shows only a few lines of the menu, so it opens at the chart of the moment.
      if (h.phone()) requestAnimationFrame(() => { const c = document.querySelector('#cols'), o = [...p.querySelectorAll('.on')].at(-1); if (o) c.scrollTop = o.getBoundingClientRect().top - c.getBoundingClientRect().top + c.scrollTop - c.clientHeight * .5; });
    },
    tags(tag) {
      if (!cur || !g) return; const order = [sel, ...items.map((_, k) => k)].filter((k, n, a) => items[k] && a.indexOf(k) === n);
      order.forEach(k => { const i = items[k], mid = h.phone() || Math.abs(Math.sin(i.a)) < .2, far = mid ? FAR + .15 : FAR, lim = h.phone() ? (innerWidth / 2 - 58) / unit : far; // the names at the top and the bottom stand in the middle of their blade
        tag(v => { v.set(clamp(Math.sin(i.a) * far, -lim, lim), Math.cos(i.a) * far, 0); return g.localToWorld(v); }, i.name.replace(/[“”]/g, ''), i.text, { side: mid ? 'mid' : undefined, c: 'num' + (k === (hover >= 0 ? hover : sel) ? ' hot' : '') });
        document.querySelector('#tags').lastChild.dataset.k = k; });
    },
    frame(dt, t, turn, quat, px) {
      if (!g) return; unit = px || unit;
      if (cur?.figs) { const rim = Math.round(R0 * px); if (around.rim !== rim) { around.rim = rim; around.style.setProperty('--rim', rim + 'px'); } } const ease = h.still ? 1 : 1 - Math.exp(-dt * 4); mix += (1 - mix) * ease; U.uM.value = mix; U.uC.value = t; U.uA.value += (1 - U.uA.value) * ease; U.uCol.value.lerp(want, ease);
      drift = turn + (h.still ? 0 : Math.sin(t * .13) * .025); g.quaternion.copy(quat); g.rotateZ(-drift); g.updateMatrixWorld();
      const a = attr.aOn.array; let moved = false; for (let k = 0; k < room; k++) { const to = k === hover ? 1 : k === sel && items.length > 1 ? .45 : 0, d = to - a[k]; if (Math.abs(d) > .004) { a[k] += d * (h.still ? 1 : 1 - Math.exp(-dt * 10)); moved = true; } } if (moved) attr.aOn.needsUpdate = true;
    },
    // x and y from the middle of the ball, in units of the world. The blade under the pointer.
    hit(x, y) { if (!items.length) return -1; const r = Math.hypot(x, y); if (r < R0 - .35 || r > FAR + .5) return -1; const n = items.length, a = Math.atan2(x, y) - drift; return ((Math.round(a / TAU * n - .5) % n) + n) % n; },
    point(k) { if (k === hover) return; hover = k; readout(); if (k >= 0) h.blip(1900, .012); },
    click(k, touch) { if (k < 0) return false; const i = items[k], first = touch && tapped !== k; tapped = k; if (i.id && !first) h.open(i.id); else pick(k); return true; }, // a finger has no hover: its first tap shows the name
    key(e) {
      if (!cur) return false; const n = items.length;
      if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && n) pick((sel + (e.key === 'ArrowRight' ? 1 : n - 1)) % n);
      else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); move(e.key === 'ArrowDown' ? 1 : -1); }
      else if (e.key === 'Enter' && document.activeElement === document.body && items[sel]?.id) h.open(items[sel].id);
      else return false; return true;
    },
    // On a wide screen the words stand beside the light, so he gets the whole height. Else they stand above and below.
    area(a) {
      const w = innerWidth, hh = innerHeight, phone = h.phone(), tall = h.tall(), side = !phone && !tall, bar = document.querySelector('#bar').offsetHeight, col = 280;
      head.classList.toggle('side', side); read.classList.toggle('side', side);
      if (side) {
        place(head, w - col - 14, 56, col); place(read, w - col - 14, 56 + head.offsetHeight + 24, col); a.r = w - col - 24; a.t = 8; a.b = Math.max(300, hh - bar - 30);
      } else {
        a.l = phone ? 8 : 14; a.r = w - a.l; const top = phone ? 52 : Math.round(hh * .34); place(head, a.l, top, a.r - a.l);
        const low = phone ? Math.round(document.querySelector('#cols').getBoundingClientRect().top) - 4 : hh - bar - 30, rh = read.hidden ? 0 : read.offsetHeight; place(read, a.l, low - rh, a.r - a.l);
        a.t = top + head.offsetHeight + 2; a.b = Math.max(a.t + 60, low - rh);
      }
      a.w = a.r - a.l; a.h = a.b - a.t; a.cy = (a.t + a.b) / 2; if (cur?.figs) { place(around, a.l, a.t, a.w); const high = Math.round(a.h); if (around.high !== high) { around.high = high; around.style.height = high + 'px'; } }
    },
    // Pixels for one unit of the world. The names must fit round the light, and the single figures beside him.
    px(a) {
      const phone = h.phone();
      if (cur?.figs) return Math.max(12, (phone ? Math.min(a.h / 2 - 96, a.w * .32) : Math.min(a.h / 2 - 60, a.w / 2 - (h.tall() ? 250 : 215))) / R0); // a phone has the figures above and below him
      return Math.max(12, Math.min(phone ? (a.h / 2 - 34) / .72 : a.h / 2 - 24, phone ? (a.w / 2 - 56) / .72 : (a.w / 2 - 150) / .98) / FAR);
    },
    // for the tests of this page
    debug: () => ({ chart, ids: flat().map(e => e.id), titles: flat().flatMap(e => e.figs ? e.figs.map(f => f.c.title) : [e.c.title]), say: head.querySelector('.num-say')?.textContent, items: items.map(i => ({ name: i.name, value: i.v, text: i.text, len: i.len, id: i.id })), figs: cur?.figs?.map(f => [f.name, f.text]), max: cur?.max, sel, choose: id => choose(id) }),
    set: id => choose(id),
  };
}
