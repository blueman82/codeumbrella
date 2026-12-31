// Hollis orb: a burning heart inside nested layers of data. Same interface as brain.js.
import * as THREE from 'three/webgpu';
import { Fn, uniform, float, vec2, vec3, vec4, uv, attribute, instancedBufferAttribute, instanceIndex, hash, atan, sin, cos, abs, pow, mix, smoothstep, step, normalize, cross, dot, max, min, uniformArray, exp, fract, fwidth, length, dFdx, dFdy, positionWorld, positionLocal, cameraPosition, screenUV, pass, select, vertexStage, mx_noise_float } from 'three/tsl';
import { bloom } from 'three/addons/tsl/display/BloomNode.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import GLB from './orb.glb';

// ---------- every tone is in this table: main light, hot light, deep light, the small cool accent
const TONES = {
  gold: { work: ['#ffa526', '#fff0c8', '#b03c04', '#48b4ff'], waits: ['#ff5a14', '#ffe0cc', '#a81c00', '#48b4ff'] },
  blue: { work: ['#46b9ff', '#e4fbff', '#0a34b8', '#ffb347'], waits: ['#ffa526', '#fff0c8', '#b03c04', '#48b4ff'] },
};
const FAULT = '#ff1766', BEAT = 2.4;          // seconds of one slow pulse while a question waits
const MOODS = { work: 1, waits: 1, problem: 1 };
const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
const unit = v => Math.min(1, Math.max(0, +v || 0));
const TAU = Math.PI * 2;

const MOST = 220; // so many runs have a mark
export function start(canvas, { tone = 'gold' } = {}) {
  const S = { amber: false, fault: false, voice: [0, 0, 0], camera: null, size: null, dead: false, since: performance.now(), tasks: null, runs: [] };
  const frames = [], tones = TONES[tone] || TONES.gold;
  let renderer = null;
  const stir = () => { S.since = performance.now(); };
  const api = {
    lost: null,
    voice(v) { S.voice = Array.isArray(v) ? [unit(v[0]), unit(v[1]), unit(v[2])] : [unit(v), unit(v), unit(v)]; if (Math.max(...S.voice) > .02) stir(); },
    mood(name) { if (!MOODS[name]) return; S.amber = name === 'waits'; S.fault = name === 'problem'; stir(); },
    rest(waits = 0, problems = 0) { if (S.amber !== waits > 0 || S.fault !== problems > 0) stir(); S.amber = waits > 0; S.fault = problems > 0; },
    tasks(list) { if (list.length !== S.tasks?.length) stir(); S.tasks = list; },   // for each task at work: how far it is, 0 to 1
    record(list) { const l = list.slice(-MOST).map(r => r.slice(0, 3)), key = JSON.stringify(l); if (key !== S.key) { S.key = key; S.runs = l; } },     // each run, the oldest one first: [start, status, dollars]
    camera(m) { S.camera = m; },                     // { matrixWorld, projectionMatrix (three.js, WebGL), scale, position }
    size(w, h) { S.size = [w, h]; },
    stop() { S.dead = true; renderer?.setAnimationLoop(null); renderer?.dispose(); renderer = null; },
    fps: () => frames.length > 1 ? Math.round((frames.length - 1) * 1000 / (frames.at(-1) - frames[0])) : 0,
    backend: () => renderer ? (renderer.backend.isWebGPUBackend ? 'WebGPU' : 'WebGL') : 'none',
  };
  const fail = e => { if (S.dead) return; if (e) console.error(e); api.stop(); api.lost?.(); };
  main().catch(fail);
  return api;

async function main() {
  await null;
  if (!navigator.gpu || !await navigator.gpu.requestAdapter()) return fail();
  const battery = await navigator.getBattery?.().catch(() => null);
  const phone = matchMedia('(pointer: coarse) and (max-width: 900px)').matches;
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  renderer = new THREE.WebGPURenderer({ canvas, antialias: false, powerPreference: 'high-performance' });
  renderer.onDeviceLost = () => fail();
  await renderer.init();
  if (S.dead) return;
  if (!renderer.backend.isWebGPUBackend) return fail();
  const low = () => battery && !battery.charging;
  const ratio = () => Math.min(devicePixelRatio, phone ? 2 : low() ? 1.5 : 2);
  const measure = () => S.size || [canvas.clientWidth || innerWidth, canvas.clientHeight || innerHeight];
  renderer.toneMapping = THREE.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.05;

  const scene = new THREE.Scene(), cam = new THREE.PerspectiveCamera(30, measure()[0] / measure()[1], .1, 60);
  const orb = new THREE.Group(); scene.add(orb);

  // ---------- tones; a change of tone runs from the heart outward
  const uFront = uniform(8), WAS = [], NOW = [], uAt = uniform(new THREE.Vector3()), uSize = uniform(1), inOrb = positionWorld.sub(uAt).div(uSize);
  for (const hex of tones.work) { NOW.push(uniform(new THREE.Color(hex))); WAS.push(uniform(new THREE.Color(hex))); }
  const col = (k, r = length(inOrb)) => mix(NOW[k], WAS[k], smoothstep(uFront.sub(.3), uFront, r));
  const MAIN = 0, HOT = 1, DEEP = 2, COOL = 3, uFault = uniform(new THREE.Color(FAULT));
  const uT = uniform(0), uLow = uniform(0), uMid = uniform(0), uHigh = uniform(0), uWait = uniform(0), uProb = uniform(0), uBeat = uniform(0), uSec = uniform(0), uStreams = uniform(10), uLive = uniform(1), uPix = uniform(.003), uFit = uniform(1);
  const uCosts = uniformArray(new Array(MOST).fill(.05), 'float'), uRuns = uniform(1), uFar = uniformArray([0, 0, 0, 0], 'float'), uWay = uniform(1);
  // the slow pulse of a question: a front of light that leaves the heart each BEAT seconds
  const beat = r => exp(pow(r.sub(uBeat.mul(1.75)).div(.14), 2).negate()).mul(uWait).mul(smoothstep(1, .75, uBeat));
  // outer layers are brighter while a question waits
  const lift = r => uWait.mul(smoothstep(.75, 1.15, r)).mul(.2).add(1).add(beat(r).mul(3.5));
  // one sector in trouble, through all the layers
  const bad = p => smoothstep(.62, .5, abs(atan(p.x, p.z).sub(.85))).mul(smoothstep(-.12, .08, p.y)).mul(smoothstep(.2, .3, length(p))).mul(uProb);
  const tint = (c, p) => mix(c, uFault.mul(dot(c, vec3(.5, .6, .3)).mul(1.5).add(.012)), bad(p));
  // what is farther than the heart is dimmer: this gives the ball its depth
  const depth = () => { const d = length(cameraPosition.sub(positionWorld)).div(uSize), mid = length(cameraPosition.sub(uAt)).div(uSize); return mix(float(1.2), float(.3), smoothstep(mid.sub(.8), mid.add(.9), d)); };

  // off(): how far a point is from the heart, as the eye sees it. gap(): the dark space between the seed and the iris.
  const off = () => length(cross(inOrb, normalize(cameraPosition.sub(uAt))));
  const gapAt = d => float(1).sub(smoothstep(.40, .24, d).mul(.9));
  // clusters: groups of data that drift, with dark glass between them
  const lane = p => { const d = normalize(p).mul(1.9), r = length(p); return smoothstep(.0, .36, mx_noise_float(d.add(vec3(uT.mul(.018), r.mul(1.7), uT.mul(-.013))))); };
  // ---------- machined parts: dark bronze glass, lit by the heart, with light in their edges
  const KEY = vec3(-.5, .65, .58).normalize(), RIM = vec3(.75, .1, -.65).normalize();
  // content of each panel: 0 sound, 1 cost of the runs, 2 the steps of a task, 3 how far each task is, 4 only a frame
  const KIND = { mid: [3, 1, 2, 3, 2, 1], crust: [2, 1, 3, 2, 1, 3, 1, 0, 2, 0, 1, 1, 0, 3] };
  const metal = (glass, speed, tooth = 0) => {
    const m = new THREE.MeshBasicNodeMaterial({ side: THREE.DoubleSide, transparent: glass, depthWrite: !glass, blending: glass ? THREE.AdditiveBlending : THREE.NormalBlending });
    m.colorNode = Fn(() => {
      const k = attribute('color'), p = inOrb, r = length(p), V = cameraPosition.sub(positionWorld).normalize();
      const F = normalize(cross(dFdx(positionWorld), dFdy(positionWorld))), N = F.mul(select(dot(F, V).lessThan(0), -1, 1)), R = N.mul(dot(N, V).mul(2)).sub(V);
      const inward = max(dot(N, p.normalize().negate()), 0), fall = exp(r.mul(-1.9)).mul(2.4);
      const fres = pow(float(1).sub(abs(dot(N, V))), 3);
      const shade = k.x.mul(k.x).mul(.85).add(.15);
      const c = col(DEEP).mul(.03).add(col(MAIN).mul(pow(max(dot(R, KEY), 0), 24).mul(.55).add(pow(max(dot(N, KEY), 0), 2).mul(.035))))
        .add(col(HOT).mul(pow(max(dot(R, KEY), 0), 120).mul(.5))).add(col(MAIN).mul(pow(max(dot(R, RIM), 0), 10).mul(.4))).add(col(MAIN).mul(fres.mul(.28)))
        .add(col(COOL).mul(pow(max(dot(N, RIM.mul(vec3(-1, -1, 1))), 0), 3).mul(.06))).toVar();
      // the heart lights every face that looks at it
      c.addAssign(mix(col(DEEP), col(HOT), inward.mul(exp(r.mul(-3)))).mul(inward.mul(.8).add(.08)).mul(fall).mul(uLow.mul(.9).add(1)));
      c.mulAssign(shade);
      const edge = float(1).sub(smoothstep(.2, .8, k.z)), strip = float(1).sub(smoothstep(.15, .5, k.y));
      const run = pow(fract(atan(positionLocal.z, positionLocal.x).mul(3 / TAU).add(r.mul(7)).sub(uT.mul(speed))), 7);
      c.addAssign(col(MAIN).mul(edge.mul(run.mul(1.3).add(.26))).add(!glass ? vec3(0) : mix(col(MAIN), col(HOT), .35).mul(strip.mul(run.mul(1.7).add(.5)))));
      if (!glass) {
        // a turned ring: fine grooves, a light channel in the middle, joints, and a brushed face
        const L = positionLocal, q = length(L.xz), w = fwidth(q).max(1e-5), ang = atan(L.z, L.x), near = smoothstep(.0032, .0012, w);
        const groove = smoothstep(.34, .5, abs(fract(q.mul(170)).sub(.5))).mul(near), cut = smoothstep(.0022, .0008, abs(fract(ang.mul(33 / TAU)).sub(.5)).mul(TAU / 33).mul(q).sub(fwidth(ang).mul(q).mul(.5)));
        const grain = mx_noise_float(vec3(q.mul(520), ang.mul(3), 1)).mul(.35).mul(near).add(1), sheen = pow(abs(sin(ang.mul(1.5).add(uT.mul(speed * 1.4)))), 6);
        const face = mix(col(DEEP), col(MAIN), .5).mul(sheen.mul(.30).add(.055)).mul(grain);
        c.addAssign(face.mul(float(1).sub(groove.mul(.75))));
        c.addAssign(mix(col(MAIN), col(HOT), .5).mul(strip.mul(smoothstep(.12, .3, k.y).oneMinus()).mul(run.mul(2.4).add(.16))));
        c.mulAssign(float(1).sub(cut.mul(.88)));
        c.addAssign(col(MAIN).mul(edge.mul(run.mul(.8).add(.20))).mul(float(1).sub(cut)));
        if (tooth) c.mulAssign(mix(float(1), float(.13), smoothstep(tooth, tooth + .003, q))); // the square teeth go dark, only the thin ring keeps its light
      }
      c.mulAssign(lift(r).mul(depth()));
      if (!glass) c.mulAssign(.8);
      if (glass) {
        // a pane of light: almost clear. A double frame, corner marks, a head line, and its content
        const pl = attribute('plate', 'vec4'), seed_ = attribute('seed', 'float');
        const drawn = Fn(() => {
          const W = pl.z, H = pl.w, s = pl.x.mul(W), t = pl.y.mul(H), px = max(fwidth(s), fwidth(t)).max(1e-5), rnd = n => hash(seed_.mul(97).add(n));
          const inset = s.min(W.sub(s)).min(t).min(H.sub(t)), hair = (d, w) => smoothstep(px.mul(1.2).add(w), w, abs(d));
          const corner = step(max(s.min(W.sub(s)), t.min(H.sub(t))), .045);
          const frame = hair(inset.sub(.012), .0008).mul(corner.mul(.85).add(.24));
          const m = .024, a = s.sub(m), b = t.sub(m), iw = W.sub(m * 2), ih = H.sub(m * 2), inside = step(0, a).mul(step(a, iw)).mul(step(0, b)).mul(step(b, ih));
          const top = ih.sub(b), head = step(top, .011).mul(step(a.div(iw), rnd(3).mul(.4).add(.25)));
          const rule = hair(top.sub(.019), .0005).mul(.5);
          const body = step(.026, top);
          const kd = attribute('kind', 'float'), bodyH = ih.sub(.026).max(.01), u_ = a.div(iw), v_ = top.sub(.026).div(bodyH), lineAt = (d, w) => smoothstep(px.mul(1.5).add(w), w, abs(d));
          // cost of the runs: one thin column for each run, bright at its top
          const nb = iw.div(.0135).floor().max(4), walk = u_.mul(nb).add(uT.mul(2.2)), bi = walk.floor(), bx = fract(walk), glide = smoothstep(0, .06, u_).mul(smoothstep(1, .94, u_)), shine = exp(abs(fract(u_.sub(uT.mul(.22))).sub(.5)).mul(-9)).mul(1.3).add(.75), high = uCosts.element(bi.add(seed_.mul(23)).mod(uRuns).toInt()), up = v_.oneMinus().sub(.06).div(.86), g = px.div(iw).mul(nb);
          const column = smoothstep(g.add(.24), .24, abs(bx.sub(.5))), bars = column.mul(glide).mul(shine).mul(step(0, up)).mul(step(up, high)).mul(up.div(high.max(.02)).mul(.6).add(.16)).add(column.mul(glide).mul(lineAt(up.sub(high).mul(bodyH), .0014)).mul(1.5)).add(lineAt(up.mul(bodyH), .0006).mul(.7)).add(lineAt(fract(up.mul(4)).sub(.5).mul(bodyH.div(4)), .0003).mul(.14));
          // the steps of the first task at work: one line, that divides into three and comes together again. The light stops where the task is. With no task it goes to the end
          const part_ = smoothstep(.26, .40, u_).mul(smoothstep(.80, .66, u_)), here = uWay.mul(.9).add(.06), go = fract(uT.mul(.3)).mul(1.7).min(1).mul(here);
          const near = x_ => { const d_ = go.sub(x_); return exp(max(d_, 0).mul(-14)).mul(step(-.012, d_)).add(step(x_, here.add(.012)).mul(.30)).add(exp(abs(here.sub(x_)).mul(-60)).mul(sin(uT.mul(4)).mul(.35).add(.65))); };
          const lane_ = k_ => { const yy = v_.sub(part_.mul(k_ * .29).add(.5)).mul(bodyH), run_ = near(u_); return lineAt(yy, run_.mul(.0012).add(.0008)).mul(run_.mul(3).add(.22)); };
          const node_ = (x_, y_, r_) => { const d_ = length(vec2(u_.sub(x_).mul(iw), v_.sub(y_).mul(bodyH))), on_ = near(float(x_)); return lineAt(d_.sub(r_), .0009).mul(on_.mul(1.7).add(.28)).add(smoothstep(r_ * .5, r_ * .36, d_).mul(on_.mul(1.6).add(.05))); };
          const inNode = [[.06, .5], [.2, .5], [.44, .21], [.44, .5], [.44, .79], [.62, .21], [.62, .5], [.62, .79], [.86, .5], [.96, .5]];
          const route = inNode.reduce((sum, [x_, y_]) => sum.add(node_(x_, y_, .0125)), max(max(lane_(-1), lane_(0)), lane_(1)));
          // dial: thin rings with an open end and one hand of light
          const pq = vec2(u_.sub(.5).mul(iw), v_.sub(.5).mul(bodyH)), rad = min(iw, bodyH).mul(.46), dr_ = length(pq).div(rad), an = fract(atan(pq.y, pq.x).div(TAU).add(.25));
          const arc_ = (at_, n_, w_) => lineAt(dr_.sub(at_).mul(rad), w_).mul(step(an, uFar.element(n_ - 1)).mul(pow(fract(an.sub(uT.mul(.3)).add(n_ * .21)), 5).mul(1.1).add(.75)).add(.13)); // one ring for each task at work: its length is how far the task is
          const dial = arc_(.94, 1, .0014).add(arc_(.70, 2, .0014)).add(arc_(.46, 3, .0014)).add(arc_(.22, 4, .0014)).mul(1.1).add(step(dr_, .98).mul(pow(fract(an.sub(uT.mul(.25))), 9)).mul(.55));
          // the sound of Hollis: larger waves when Hollis speaks
          const wv = k_ => { const c_ = sin(a.mul(34).add(uT.mul(.9)).add(k_ * .16)).mul(sin(u_.mul(3.1416))).mul(.34 - k_ * .085).add(sin(a.mul(71).sub(uT.mul(1.3)).add(k_ * .5)).mul(.05)).mul(uMid.mul(.5).add(.9)).add(.5), d_ = abs(v_.sub(c_)), w_ = fwidth(v_.sub(c_)).max(1e-4); return smoothstep(w_.mul(1.4), w_.mul(.4), d_).mul(.95 - k_ * .1); };
          const sound = wv(0).add(wv(1)).add(wv(2)).add(wv(3)).add(wv(4)).add(wv(5)).add(wv(6)).mul(mix(float(.85), float(1.35), uMid));
          const whole = select(kd.lessThan(.5), sound, select(kd.lessThan(1.5), bars, select(kd.lessThan(2.5), route, select(kd.lessThan(3.5), dial, float(0)))));
          const scan = exp(abs(fract(pl.y.sub(uT.mul(.07)).add(rnd(5))).sub(.5)).mul(-38)).mul(.6);
          const power = rnd(8).mul(.5).add(.45);
          const ink = mix(float(.2), whole, smoothstep(.014, .005, px)).mul(body).mul(inside).mul(power).mul(.72);
          return mix(col(MAIN), col(HOT), .25).mul(ink.mul(scan.mul(1.6).add(1))).add(col(MAIN).mul(frame.mul(1).add(rule.mul(inside)))).add(mix(col(MAIN), col(HOT), .6).mul(head.mul(inside).mul(.7))).add(col(MAIN).mul(scan.mul(.10))).add(col(DEEP).mul(.03));
        })();
        const clear = fres.mul(.5).add(.035);
        const soft = lift(r).sub(1).mul(.15).add(1);
        c.mulAssign(clear.mul(soft.div(lift(r))).add(edge.mul(.16)));
        c.addAssign(drawn.mul(step(.5, k.y)).mul(fres.add(.6)).mul(soft).mul(depth()));
      }
      return vec4(tint(c, p), 1);
    })();
    return m;
  };

  const gltf = await new GLTFLoader().parseAsync(bytes(GLB).buffer, '');
  const layers = {}, plates = { iris: [], mid: [], crust: [] }; let tris = 0;
  const parts = []; gltf.scene.traverse(o => { if (o.isMesh) parts.push(o); });
  // name: tilt x, tilt z, turns in one second
  const TILT = { iris: [.25, -.15, .035], mid: [-.3, .25, -.02], crust: [.12, -.22, .012], arcA: [.95, .34, .11], arcB: [-.85, -.3, -.075], arcC: [.34, -.3, .045], arcD: [.75, .5, -.03], arcE: [.75, -.4, .018] };
  for (const name of Object.keys(TILT)) { const g = new THREE.Group(), s = new THREE.Group(); g.rotation.set(TILT[name][0], 0, TILT[name][1], 'ZXY'); g.add(s); orb.add(g); layers[name] = { g, s, speed: TILT[name][2] }; }
  const mats = { iris: metal(true, .5), mid: metal(true, .3), crust: metal(true, .15), arcA: metal(false, .7), arcB: metal(false, -.55, .5785), arcC: metal(false, .35), arcD: metal(false, -.25, .9265), arcE: metal(false, .2) };
  for (const m of parts) {
    const name = m.name.split('_')[0];
    tris += m.geometry.index.count / 3; m.material = mats[name]; layers[name].s.add(m);
    if (plates[name]) { // the panel gets its own flat map: place in the panel, width and height
      const P = m.geometry.attributes.position, n = P.count, d = new Float32Array(n * 4), sd = new Float32Array(n), v = new THREE.Vector3(), mid = new THREE.Vector3(); let r = 0;
      for (let i = 0; i < n; i++) { v.fromBufferAttribute(P, i); r = Math.max(r, v.length()); mid.add(v); } const lon0 = Math.atan2(mid.x, mid.z), ll = [];
      for (let i = 0; i < n; i++) { v.fromBufferAttribute(P, i); let o = Math.atan2(v.x, v.z) - lon0; o = Math.atan2(Math.sin(o), Math.cos(o)); ll.push([o, Math.asin(v.y / v.length())]); }
      const lo = [0, 1].map(k => Math.min(...ll.map(x => x[k]))), hi = [0, 1].map(k => Math.max(...ll.map(x => x[k]))), midLat = (lo[1] + hi[1]) / 2, w = (hi[0] - lo[0]) * r * Math.cos(midLat), h = (hi[1] - lo[1]) * r, sn = parts.indexOf(m) + 1;
      ll.forEach((x, i) => { d.set([(x[0] - lo[0]) / (hi[0] - lo[0]), (x[1] - lo[1]) / (hi[1] - lo[1]), w, h], i * 4); sd[i] = sn; });
      m.geometry.setAttribute('plate', new THREE.BufferAttribute(d, 4)); m.geometry.setAttribute('seed', new THREE.BufferAttribute(sd, 1)); m.geometry.setAttribute('kind', new THREE.BufferAttribute(new Float32Array(n).fill(KIND[name]?.[+m.name.split('_')[1]] ?? 4), 1));
    }
    if (plates[name]) { m.geometry.computeBoundingBox(); plates[name].push({ m, dir: m.geometry.boundingBox.getCenter(new THREE.Vector3()).normalize(), phase: plates[name].length * 2.4 }); }
  }
  api.triangles = tris;

  // ---------- layers of data: small bars on spheres and in discs, in rows, with gaps; no letters, no numbers
  let seed = 3; const R = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const quad = new THREE.PlaneGeometry(1, 1);
  const instanced = (base, n) => { const g = new THREE.InstancedBufferGeometry(); g.index = base.index; g.setAttribute('position', base.attributes.position); g.setAttribute('uv', base.attributes.uv); g.instanceCount = n; return g; };
  const four = a => instancedBufferAttribute(new THREE.InstancedBufferAttribute(a, 4));
  const glowMat = () => new THREE.MeshBasicNodeMaterial({ transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.AdditiveBlending });
  const push = r => r.mul(uMid.mul(.07).mul(sin(r.mul(9).sub(uT.mul(7))).mul(.5).add(1)).add(1));
  const bars = (list, opacity, gain = float(1)) => {
    const n = list.length, A = new Float32Array(n * 4), B = new Float32Array(n * 4);
    list.forEach((e, i) => { A.set([e.r, e.lat, e.lon, e.speed], i * 4); B.set([e.w, e.h, e.b, e.kind], i * 4); });
    const a = four(A), b = four(B), m = glowMat();
    const lon = a.z.add(uT.mul(a.w)), rr = push(a.x);
    const out = vec3(cos(a.y).mul(sin(lon)), sin(a.y), cos(a.y).mul(cos(lon))), east = vec3(cos(lon), 0, sin(lon).negate()), north = cross(out, east);
    const bw_ = list.free ? max(b.x.mul(2.1), uPix.mul(4)) : b.x, bh_ = list.free ? max(b.y.min(.0075).mul(.42), uPix.mul(1.3)) : b.y;
    m.positionNode = out.mul(rr).add(east.mul(positionLocal.x).mul(bw_)).add(north.mul(positionLocal.y).mul(bh_));
    const group = list.free ? vertexStage(pow(lane(out.mul(a.x)), 2).mul(.75)) : float(1), thin = list.free ? b.y.min(.0075).mul(.42).div(bh_).mul(.7).add(.3) : float(1);
    m.colorNode = Fn(() => {
      const p = inOrb, r = length(p), q = abs(uv().sub(.5)).mul(2);
      const soft = smoothstep(1, .55, q.y).mul(list.free ? pow(smoothstep(1, .1, q.x), 1.4).mul(1.25) : smoothstep(1, .93, q.x));
      const c = mix(mix(col(DEEP, r), col(MAIN, r), smoothstep(.3, .75, b.z)), mix(col(HOT, r), col(MAIN, r), .4), smoothstep(.86, 1, b.z));
      const acc = mix(mix(c, col(MAIN, r), .45), col(COOL, r), b.w.mul(.75));
      const blink = sin(uT.mul(1.7).add(b.z.mul(40)).add(a.z.mul(3))).mul(.3).add(.8);
      const spark = step(.93, fract(b.z.mul(91.7))).mul(uHigh).mul(pow(sin(uSec.mul(TAU * 2).add(b.z.mul(200))).mul(.5).add(.5), 5)).mul(step(.6, r));
      return vec4(tint(acc.mul(blink).add(col(HOT, r).mul(spark.mul(3))).mul(soft).mul(opacity).mul(gain).mul(group).mul(thin).mul(gapAt(off())).mul(lift(r)).mul(depth()), p), 1);
    })();
    const mesh = new THREE.Mesh(instanced(quad, n), m); mesh.geometry.userData.full = n; mesh.frustumCulled = false; return mesh;
  };
  // rows on a sphere: runs of bars with a gap between runs
  const sphereRows = (r, rows, h, fill, speed, bright, cool = .07) => {
    const list = [];
    for (let k = 0; k < rows; k++) {
      const lat = Math.asin((R() * 1.98 - .99)), v = speed * (.4 + R()) * (R() < .35 ? -1 : 1), tall = h * (R() < .15 ? 3 : 1), c = R() < cool ? 1 : 0, lum = R();
      let x = R() * TAU; const end = x + TAU * (.25 + R() * .7);
      while (x < end) {
        const w = (.006 + R() * R() * .07) / Math.max(.3, Math.cos(lat));
        if (R() < fill) list.push({ r: r + (R() - .5) * .012, lat, lon: x + w / 2, speed: v, w: w * r * Math.cos(lat), h: tall, b: Math.min(1, lum * .7 + R() * R() * .55) * bright, kind: c });
        x += w + .008 + (R() < .08 ? R() * .5 : 0);
      }
    }
    list.free = true; return list;
  };
  const data = [];
  const dataLayer = (list, tx, tz, spin, opacity, gain) => { const g = new THREE.Group(), s = bars(list, opacity, gain); g.rotation.set(tx, 0, tz, 'ZXY'); g.add(s); orb.add(g); data.push({ s, spin }); return s; };
  dataLayer(sphereRows(.21, 46, .0065, .75, .5, 1), .3, .2, .1, .75);
  dataLayer(sphereRows(.39, 70, .0085, .65, .22, .95), -.45, -.2, -.05, .55);
  dataLayer(sphereRows(.73, 84, .010, .55, .11, .9), .5, .35, .03, .42);
  dataLayer(sphereRows(.97, 54, .011, .5, .06, .85, .1), .6, -.45, -.018, .36);
  dataLayer(sphereRows(1.11, 22, .006, .5, .04, .7, .15), .2, .1, .01, .34);

  // the record of the factory: one mark for each run, and the newest one is in front. Its height is the cost. A complete run is one bright mark, an active one is brighter, and a stopped one is broken and dim. A space is a new day.
  const marks = runs => {
    const list = [], r = 1.27, days = new Set(runs.map(x => Math.floor(x[0] / 864e5))).size, STEP = TAU * .94 / Math.max(160, runs.length + days * .8), most = Math.sqrt(Math.max(...runs.map(x => x[2] || 0))) || 1;
    let lon = 0, day;
    for (const [t, status, cost] of [...runs].reverse()) {
      const d = Math.floor(t / 864e5); if (day !== undefined && d !== day) lon -= STEP * .8; day = d;
      const h = cost ? .016 + .125 * Math.sqrt(cost) / most : .008, on = { r, lon, speed: 0, w: STEP * r * .34, kind: 0 }; lon -= STEP;
      if (status !== 'Stopped') list.push({ ...on, lat: h / 2 / r, h, b: status === 'Done' ? .8 : 1 });
      else for (let y = 0; y < Math.max(h, .024); y += .013) list.push({ ...on, lat: (y + .003) / r, h: .005, b: .36 });
    }
    for (let i = 0; i < 340; i++) list.push({ r, lat: -.012 / r, lon: -i / 360 * TAU, speed: 0, w: TAU / 360 * r * 1.05, h: .003, b: .75, kind: 0 });
    return list;
  };
  let ring = null, drawn = null;
  const record = () => {
    if (drawn === S.runs) return; drawn = S.runs; const top = Math.sqrt(Math.max(...drawn.map(x => x[2] || 0))) || 1;
    uRuns.value = Math.max(1, drawn.length); drawn.forEach((x, i) => { uCosts.array[i] = Math.max(.05, Math.sqrt(x[2] || 0) / top); });
    if (ring) { data.splice(data.findIndex(d => d.s === ring), 1); orb.remove(ring.parent); ring.geometry.dispose(); ring.material.dispose(); }
    ring = dataLayer(marks(drawn), .24, -.22, 0, 1.5); data.at(-1).own = true;
  };

  // ---------- fine arcs: hair lines of light, each in its own plane, with a bright leading end
  const ARCS = 460, strip = new THREE.PlaneGeometry(1, 1, 40, 1);
  const AA = new Float32Array(ARCS * 4), AB = new Float32Array(ARCS * 4);
  for (let i = 0; i < ARCS; i++) {
    const shellR = [.25, .36, .5, .63, .77, .9, 1.02, 1.12][Math.floor(R() * 8)];
    const family = [[.55, -.3], [-.75, -.45], [1.0, .45], [1.5, .2], [1.35, -.9], [.8, 1.2]][Math.floor(R() * 6)];
    AA.set([shellR + (R() - .5) * .025, family[0] + (R() - .5) * .35, family[1] + (R() - .5) * .35, (R() < .5 ? -1 : 1) * (.05 + R() * R() * .5) / (.4 + shellR)], i * 4);
    AB.set([R() * TAU, .25 + R() * R() * 2.6, .0012 + R() * R() * R() * .006, R()], i * 4);
  }
  const aa = four(AA), ab = four(AB), arcMat = glowMat(), along = positionLocal.x.add(.5);
  const onArc = Fn(() => {
    const a = ab.x.add(uT.mul(aa.w)).add(along.mul(ab.y)), wide = max(ab.z, uPix.mul(1.25)), rr = push(aa.x).add(positionLocal.y.mul(wide));
    const p = vec3(cos(a).mul(rr), 0, sin(a).mul(rr)), cx = cos(aa.y), sx = sin(aa.y), cz = cos(aa.z), sz = sin(aa.z);
    const q = vec3(p.x, p.z.mul(sx).negate(), p.z.mul(cx));
    return vec3(q.x.mul(cz).sub(q.y.mul(sz)), q.x.mul(sz).add(q.y.mul(cz)), q.z);
  })();
  arcMat.positionNode = onArc;
  arcMat.colorNode = Fn(() => {
    const p = inOrb, r = length(p), u = uv().x, y = abs(uv().y.sub(.5)).mul(2);
    const lead = pow(select(aa.w.greaterThan(0), u, float(1).sub(u)), 5);
    const c = mix(col(DEEP, r), col(MAIN, r), smoothstep(.2, .7, ab.w)).mul(lead.mul(.9).add(.12)).add(col(HOT, r).mul(pow(lead, 8).mul(.8).mul(step(.7, ab.w))));
    return vec4(tint(c.mul(smoothstep(1, .3, y)).mul(lift(r)).mul(depth()).mul(.75).mul(vertexStage(ab.z.div(max(ab.z, uPix.mul(1.25))).mul(.7).add(.3)).mul(mix(float(.25), float(2.6), lane(p)))).mul(gapAt(off())), p), 1);
  })();
  const arcs = new THREE.Mesh(instanced(strip, ARCS), arcMat); arcs.frustumCulled = false; orb.add(arcs);

  // threads: many thin rings, one in the other. Each one is a band with its own fine pattern of lines, as wide as a pixel
  {
    let sd = 11; const Q = () => (sd = (sd * 16807) % 2147483647) / 2147483647, N = 150, TA = new Float32Array(N * 4), TB = new Float32Array(N * 4);
    const planes = [[.95, .34], [-.85, -.3], [.34, -.3], [.75, .5], [.75, -.4], [.95, .34], [.34, -.3], [.75, -.4]];
    for (let i = 0; i < N; i++) {
      Q(); const r = [.46, .58, .80, .93, 1.15][i % 5] + (Q() - .5) * .10, f = planes[i % 5], loose = .10;
      TA.set([r, f[0] + (Q() - .5) * loose, f[1] + (Q() - .5) * loose, (Q() < .5 ? -1 : 1) * (.03 + Q() * Q() * .32) / (.35 + r)], i * 4);
      TB.set([Q() * TAU, .5 + Q() * Q() * 5.2, .006 + Q() ** 2.6 * .068, i + 1], i * 4);
    }
    const ta = four(TA), tb = four(TB), m = glowMat(), geo = new THREE.PlaneGeometry(1, 1, 120, 1), rnd = n => hash(tb.w.mul(61).add(n).toUint());
    const u = positionLocal.x.add(.5), v = positionLocal.y;
    m.positionNode = Fn(() => {
      const a = tb.x.add(uT.mul(ta.w)).add(u.mul(tb.y)), flat = step(.5, rnd(1)), rr = push(ta.x).add(v.mul(tb.z).mul(flat)), p = vec3(cos(a).mul(rr), v.mul(tb.z).mul(flat.oneMinus()), sin(a).mul(rr));
      const cx = cos(ta.y), sx = sin(ta.y), cz = cos(ta.z), sz = sin(ta.z), q = vec3(p.x, p.y.mul(cx).sub(p.z.mul(sx)), p.y.mul(sx).add(p.z.mul(cx)));
      return vec3(q.x.mul(cz).sub(q.y.mul(sz)), q.x.mul(sz).add(q.y.mul(cz)), q.z);
    })();
    m.colorNode = Fn(() => {
      const W = tb.z, x = uv().x.mul(tb.y).mul(ta.x), y = uv().y.mul(W), p = inOrb, r = length(p), wy = fwidth(y).max(1e-5), wx = fwidth(x).max(1e-5), kind = rnd(2), id = tb.w.mul(53);
      const hair = at => smoothstep(wy.mul(1.25), wy.mul(.3), abs(y.sub(at))), H = n => hash(n.toUint());
      const edges = hair(wy).add(hair(W.sub(wy)));
      // long and short parts of a line: soft at the pixel, hard to the eye
      const dash = (pitch, row, fill) => { const c = x.div(pitch), k = c.floor().add(row.mul(37)).add(id).add(5000), f = fract(c); return step(H(k), fill).mul(smoothstep(0, wx.div(pitch).add(.02), f)).mul(smoothstep(1, float(.94).sub(wx.div(pitch)), f)).mul(H(k.add(9)).mul(.8).add(.35)); };
      const lines = W.div(.0062).floor().max(1), ly = y.div(W).mul(lines), many = smoothstep(wy.div(W).mul(lines).mul(1.2), wy.div(W).mul(lines).mul(.3), abs(fract(ly).sub(.5))).mul(dash(.055, ly.floor(), .72));
      const tk = (pitch, far) => { const f = abs(fract(x.div(pitch)).sub(.5)).mul(pitch), w = wx; return smoothstep(w.mul(1.2), w.mul(.3), f).mul(smoothstep(.55, .2, w.div(pitch))).mul(far); }, comb = tk(.0085, step(y, W.mul(H(x.div(.0085).floor().add(id).add(800)).mul(.7).add(.2)))).add(hair(wy)).add(tk(.068, float(.8)));
      const cross_ = (dir) => { const g = x.add(y.mul(dir)).div(.012), w = wx.add(wy).div(.012); return smoothstep(w.mul(1.1), w.mul(.3), abs(fract(g).sub(.5))).mul(smoothstep(.6, .25, w)); }, lattice = cross_(1).add(cross_(-1)).mul(.45).add(edges.mul(.8));
      const glass_ = dash(.16, float(1), .7).mul(.16).add(edges).add(hair(W.mul(.5)).mul(dash(.03, float(2), .5)));
      const pat = select(kind.lessThan(.34), many, select(kind.lessThan(.56), comb.mul(.8), select(kind.lessThan(.7), lattice, select(kind.lessThan(.86), glass_, edges.add(hair(W.mul(.5)).mul(.6))))));
      const ends = smoothstep(0, .06, uv().x).mul(smoothstep(1, .94, uv().x)), run = pow(fract(uv().x.mul(rnd(4).mul(1.5).add(.6)).sub(uT.mul(rnd(5).mul(.08).add(.05)).mul(select(ta.w.greaterThan(0), 1, -1))).add(rnd(6))), 5);
      const power = pow(rnd(7), 2).mul(.75).add(.10), tone_ = mix(mix(col(DEEP, r), col(MAIN, r), rnd(8).mul(.5).add(.5)), col(HOT, r), run.mul(.6).add(step(.93, rnd(9)).mul(.4)));
      return vec4(tint(tone_.mul(pat).mul(uFit).mul(ends).mul(power).mul(run.mul(2.2).add(.55)).mul(gapAt(off())).mul(lift(r)).mul(depth()), p), 1);
    })();
    const g = instanced(geo, N); const mesh = new THREE.Mesh(g, m); mesh.frustumCulled = false; orb.add(mesh);
  }

  // thin spokes from the middle, with bright knots
  {
    let sd = 29; const Q = () => (sd = (sd * 16807) % 2147483647) / 2147483647, fans = 5, each = 16, N = fans * each, SA = new Float32Array(N * 4), SB = new Float32Array(N * 4), SC = new Float32Array(N * 4);
    for (let f = 0; f < fans; f++) {
      const y = 1 - 2 * (f + .5) / fans, a = f * 2.39996 + Q() * .5, q = Math.sqrt(1 - y * y), d = new THREE.Vector3(Math.cos(a) * q, y, Math.sin(a) * q), far = .58 + Q() * .06, wideFan = .05 + Q() * .07;
      for (let k = 0; k < each; k++) { const e = d.clone().add(new THREE.Vector3(Q() - .5, Q() - .5, Q() - .5).multiplyScalar(wideFan * 2)).normalize(), b = new THREE.Vector3(Q() - .5, Q() - .5, Q() - .5).multiplyScalar(.10), i = (f * each + k) * 4; SA.set([e.x, e.y, e.z, far * (.93 + Q() * .1)], i); SB.set([b.x, b.y, b.z, Q()], i); SC.set([.40 + Q() * .06, Q(), Q() ** 3, f / fans], i); }
    }
    const sa = four(SA), sb = four(SB), sc = four(SC), m = glowMat(), u = positionLocal.x.add(.5), at = w => { const r = mix(sc.x, sa.w, w); return sa.xyz.mul(r).add(sb.xyz.mul(sin(w.mul(3.1416)))).add(cross(sa.xyz, vec3(0, 1, 0)).mul(sin(uT.mul(.35).add(sb.w.mul(TAU)).add(w.mul(3))).mul(.012).mul(w))); };
    const spun = p => { const a = uT.mul(.028), c = cos(a), s = sin(a); return vec3(p.x.mul(c).add(p.z.mul(s)), p.y, p.z.mul(c).sub(p.x.mul(s))); };
    m.positionNode = Fn(() => { const p = spun(at(u)), t = spun(at(u.add(.02))).sub(p).normalize(), V = cameraPosition.sub(uAt).div(uSize).sub(p).normalize(); return p.add(normalize(cross(t, V)).mul(positionLocal.y).mul(uPix.mul(sc.z.mul(1.1).add(1.35)))); })();
    m.colorNode = Fn(() => {
      const w = uv().x, y = abs(uv().y.sub(.5)).mul(2), p = inOrb, r = length(p), knot = pow(hash(w.mul(46).floor().add(sb.w.mul(9000)).toUint()), 14).mul(smoothstep(.5, .15, abs(fract(w.mul(46)).sub(.5)))).mul(4), broken = smoothstep(-.35, .25, mx_noise_float(vec3(w.mul(9), sb.w.mul(60), uT.mul(.12))));
      const go = pow(fract(w.mul(.8).sub(uT.mul(sc.y.mul(.16).add(.12))).add(sb.w)), 9);
      const c = mix(col(DEEP, r), col(MAIN, r), .75).mul(broken.mul(sc.z.mul(.55).add(.10))).add(col(MAIN, r).mul(knot)).add(mix(col(MAIN, r), col(HOT, r), .25).mul(go.mul(.7)));
      return vec4(tint(c.mul(uFit).mul(smoothstep(1, .3, y)).mul(smoothstep(0, .30, w)).mul(lift(r)).mul(depth()).mul(uMid.mul(1.4).add(1)), p), 1);
    })();
    const spokes = new THREE.Mesh(instanced(new THREE.PlaneGeometry(1, 1, 64, 1), N), m); spokes.frustumCulled = false; orb.add(spokes);
  }

  // the shell that only a question shows: a full outer layer of light
  const calls = dataLayer(Array.from({ length: 240 }, (_, i) => ({ r: 1.1, lat: 0, lon: i / 240 * TAU, speed: .05, w: TAU * 1.1 / 240 * 1.1, h: .014, b: .9, kind: 0 })), 1.05, 0, 0, .75, uWait);

  // ---------- light dust in the volume, thick near the heart
  const DUST = 30000, sr = n => hash(instanceIndex.add(n * 7919 + 1));
  const dustMat = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
  const dr = pow(sr(1), 1.6).mul(1.02).add(.13).mul(uMid.mul(.08).add(1));
  const dustAt = Fn(() => {
    const y = sr(2).mul(2).sub(1), a = sr(3).mul(TAU).add(uT.mul(float(.16).div(dr.add(.12))).mul(select(sr(4).lessThan(.3), -1, 1))), q = float(1).sub(y.mul(y)).sqrt();
    const flat = mix(float(1), float(.35), step(.55, sr(5)));
    return vec3(cos(a).mul(q), y.mul(flat).add(sin(a.mul(3).add(sr(6).mul(TAU))).mul(.06)), sin(a).mul(q)).mul(dr);
  })();
  dustMat.positionNode = dustAt; const star = step(.985, sr(11));
  dustMat.scaleNode = max(pow(sr(7), 5).mul(.011).add(.0036), uPix.mul(1.6)).add(star.mul(.012));
  dustMat.colorNode = vertexStage(Fn(() => {
    const hot = exp(dr.mul(-4.5));
    const c = mix(mix(col(DEEP, dr), col(MAIN, dr), sr(8)), col(HOT, dr), hot).mul(hot.mul(.9).add(.22)).mul(sr(9).mul(.9).add(.2));
    return mix(c, col(COOL, dr).mul(.35), step(.965, sr(10))).mul(lift(dr)).mul(mix(float(.05), float(1.5), pow(lane(dustAt), 1.6)).add(star.mul(2.2))).mul(gapAt(length(cross(dustAt, normalize(cameraPosition.sub(uAt))))));
  })());
  dustMat.opacityNode = smoothstep(.5, .15, length(uv().sub(.5)));
  const dust = new THREE.Sprite(dustMat); dust.count = DUST; dust.frustumCulled = false; orb.add(dust);

  // ---------- streams between the layers: a comet of light from the heart to a layer, or back, and a small pop where it arrives
  const STREAMS = 12, BEADS = 90;
  const sid = instanceIndex.div(BEADS), u = float(instanceIndex.mod(BEADS)).div(BEADS - 1), st = n => hash(sid.mul(97).add(n));
  const cycle = uT.mul(st(1).mul(.1).add(.26)).add(st(2)), turn = cycle.floor().toUint(), sq = n => hash(sid.mul(97).add(turn.mul(131)).add(n));
  const dir = n => { const y = sq(n).mul(1.6).sub(.8), a = sq(n + 1).mul(TAU), q = float(1).sub(y.mul(y)).sqrt(); return vec3(cos(a).mul(q), y, sin(a).mul(q)); };
  const way = sid.mod(3).equal(0), path = select(way, float(1).sub(u), u);
  const reach = st(8).mul(.55).add(.6), end = dir(5).mul(reach), bend = normalize(dir(5).add(dir(11).mul(.9))).mul(reach.mul(.6));
  const head = fract(cycle).mul(1.4);
  const comet = exp(head.sub(u).max(0).mul(-10)).mul(step(u, head)).mul(smoothstep(.08, .2, path));
  const pop = smoothstep(.94, 1, u).mul(exp(head.sub(1).max(0).mul(-20))).mul(step(.98, head));
  const beads = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
  beads.positionNode = mix(mix(vec3(0), bend, path), mix(bend, end, path), path);
  beads.scaleNode = float(.006).add(comet.mul(.009)).add(pop.mul(hash(instanceIndex.add(turn)).mul(.035)));
  beads.colorNode = vertexStage(mix(col(MAIN, path), col(HOT, path), .5).mul(comet.mul(.8).add(pop.mul(.8))).mul(step(float(sid), uStreams.sub(.5))).mul(uLive));
  beads.opacityNode = smoothstep(.5, .15, length(uv().sub(.5)));
  const streams = new THREE.Sprite(beads); streams.count = STREAMS * BEADS; streams.frustumCulled = false; orb.add(streams);

  // ---------- the heart: a white-hot middle, a skin of fire that moves, two halos
  const sprite = (size, node, order) => { const m = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending }); m.colorNode = node; m.depthTest = order < 4; const s = new THREE.Sprite(m); s.scale.setScalar(size); s.renderOrder = order; orb.add(s); return s; };
  const disc = () => length(uv().sub(.5)).mul(2);
  const heart = sprite(.96, Fn(() => {
    // the seed: a small sun with grains and dark lanes on it, a crown of fine threads, then a dark gap, then an iris that turns
    const q = uv().sub(.5).mul(.96), r = length(q), a = atan(q.y, q.x), R0 = uLow.mul(.016).add(.098), z = float(1).sub(r.div(R0).mul(r.div(R0))).max(0).sqrt();
    const s3 = vec3(q.div(R0), z), warp = mx_noise_float(s3.mul(2.6).add(vec3(0, 0, uT.mul(.22)))), g1 = mx_noise_float(s3.mul(6.5).add(warp.mul(1.6)).add(vec3(uT.mul(.3), 0, 0))), g2 = mx_noise_float(s3.mul(16).add(warp.mul(2.2)).sub(vec3(0, uT.mul(.4), 0)));
    const cells = pow(float(1).sub(abs(g1)), 5).mul(.75).add(pow(float(1).sub(abs(g2)), 6).mul(.5)), sun = smoothstep(R0, R0.sub(.006), r);
    const body = mix(mix(col(DEEP, float(0)), col(MAIN, float(0)), .75), col(HOT, float(0)), smoothstep(.25, 1.05, cells)).mul(cells.mul(1.45).add(.35)).mul(z.mul(.55).add(.55)).add(col(HOT, float(0)).mul(exp(r.mul(r).mul(-900)).mul(1.5)));
    const limb = exp(abs(r.sub(R0)).mul(-210)).mul(1.5);
    const e = r.sub(R0).max(0), curl = mx_noise_float(vec3(cos(a).mul(3), sin(a).mul(3), r.mul(9).sub(uT.mul(.35)))).mul(.55), t1 = mx_noise_float(vec3(cos(a.add(curl)).mul(15), sin(a.add(curl)).mul(15), uT.mul(.22).sub(r.mul(6)))), t2 = mx_noise_float(vec3(cos(a.add(curl.mul(.6))).mul(42), sin(a.add(curl.mul(.6))).mul(42), uT.mul(-.3)));
    const crown = pow(float(1).sub(abs(t1)), 9).mul(1.25).add(pow(float(1).sub(abs(t2)), 7).mul(.5)).mul(exp(e.mul(-24).div(uLow.mul(1.4).add(1)))).mul(step(R0, r));
    // iris: fibres, hair rings and cut rings. Each one is as wide as a pixel or more
    const w = fwidth(r).max(1e-5), ring = (at, wide) => smoothstep(w.mul(1.1).add(wide), float(wide), abs(r.sub(at))), part = (n, duty, v) => { const f = fract(a.div(TAU).mul(n).add(uT.mul(v))), g = w.div(r.max(.05)).mul(n / TAU); return smoothstep(0, g.add(.01), f).mul(smoothstep(duty, float(duty).sub(g).sub(.01), f)); };
    const swirl = a.add(r.mul(5.5)).add(uT.mul(.05)), fib = pow(float(1).sub(abs(mx_noise_float(vec3(cos(swirl).mul(34), sin(swirl).mul(34), r.mul(5))))), 6), clump = mx_noise_float(vec3(cos(swirl).mul(4), sin(swirl).mul(4), uT.mul(.06))).mul(.6).add(.65);
    const iris = fib.mul(clump).mul(1).mul(smoothstep(.232, .25, r)).mul(smoothstep(.345, .30, r)).mul(.62);
    const rings = ring(.222, .0016).mul(part(12, .86, .35)).mul(1.15).add(ring(.232, .0004).mul(.55)).add(ring(.352, .0009).mul(.6)).add(ring(.366, .0042).mul(part(36, .62, -.55)).mul(.7)).add(ring(.381, .0006).mul(part(5, .7, .16)).mul(1.1)).add(ring(.40, .0021).mul(part(90, .4, .6)).mul(.55));
    const pulse = float(1).add(beat(float(.05))).add(uLow.mul(.35));
    return vec4(body.mul(sun).add(col(HOT, float(0)).mul(limb.mul(.55))).add(mix(col(MAIN, r), col(HOT, r), .35).mul(crown.mul(1.1))).mul(pulse).mul(.34).add(mix(col(DEEP, r), col(MAIN, r), .8).mul(iris).add(mix(col(MAIN, r), col(HOT, r), .3).mul(rings)).mul(.7).mul(uMid.mul(.5).add(1)).mul(beat(r).add(1))), 1);
  })(), 6);
  sprite(2.9, Fn(() => { const r = disc(); return vec4(col(DEEP, r.mul(1.4)).mul(exp(r.mul(r).mul(-22)).mul(.13).add(exp(r.mul(-4)).mul(.08))).add(col(MAIN, r).mul(exp(r.mul(r).mul(-70)).mul(.05))).mul(.34).mul(uLow.mul(.6).add(1)).mul(smoothstep(1, .55, r)), 1); })(), 5);
  const glow = sprite(1.6, Fn(() => {
    const q = uv().sub(.5).mul(2), r = length(q), a = atan(q.y, q.x);
    const rays = mx_noise_float(vec3(cos(a).mul(7), sin(a).mul(7), uT.mul(.35).sub(r.mul(2.5))));
    const c = mix(col(DEEP, r.mul(.6)), col(MAIN, r.mul(.6)), exp(r.mul(-2.5))).mul(exp(r.mul(r).mul(-7)).mul(.12).add(pow(rays.mul(.5).add(.5), 4).mul(exp(r.mul(-3.6))).mul(.25))).add(col(HOT, r.mul(.5)).mul(pow(mx_noise_float(vec3(cos(a).mul(19), sin(a).mul(19), uT.mul(-.25))).mul(.5).add(.5), 7).mul(exp(r.mul(-3.2))).mul(smoothstep(.12, .3, r).mul(2.1))));
    return vec4(c.mul(smoothstep(1, .5, r)).mul(.34).mul(uLow.mul(.35).add(1).add(beat(r.mul(.6)))), 1);
  })(), 4);
  const scenePass = pass(scene, cam, { samples: low() ? 0 : 4 });
  const pipe = new THREE.RenderPipeline(renderer);
  const lens = lit => Fn(() => { const q = screenUV.sub(.5); return vec4(lit.rgb.mul(float(1).sub(dot(q, q).mul(.6))), 1); })();
  pipe.outputNode = lens(scenePass.add(bloom(scenePass, .55, .45, .72)));
  // A phone starts with the full ball. If half of its last 90 pictures came late, it gets the light ball: no glow and fewer parts.
  let light = false, steady = 0;
  const slow = gap => { steady = gap < 250 ? steady + 1 : 0; if (steady < 120) return; const gaps = frames.slice(1).map((t, k) => t - frames[k]).sort((a, b) => a - b); if (gaps[gaps.length >> 1] > 45) { light = true; pipe.outputNode = lens(scenePass); pipe.needsUpdate = true; } };
  scene.backgroundNode = Fn(() => { const q = screenUV.sub(.5).mul(vec2(1.75, 1)); return vec4(vec3(.0006, .0016, .0032).add(NOW[DEEP].mul(exp(dot(q, q).mul(-7)).mul(.012))), 1); })();

  let shown = [0, 0], last = performance.now(), flow = 0, amber = false, l = 0, m = 0, h = 0, wait = 0, prob = 0, own = true;
  const world = new THREE.Matrix4();
  renderer.setAnimationLoop(now => {
    const quiet = (now - S.since) / 1000;
    let rate = quiet > 300 ? 10 : quiet > 60 ? 20 : 60; if (phone || low()) rate = Math.min(rate, 30);
    if (document.hidden || now - last < 1000 / rate - 4) return;
    const real = Math.min(.1, Math.max(0, (now - last) / 1000)); last = now;
    const move = still.matches ? 0 : 1, dt = real * move;
    if (phone && !light && rate === 30) slow(now - frames.at(-1)); else steady = 0;
    frames.push(now); if (frames.length > 90) frames.shift();
    const [w, hi] = measure(), pr = ratio();
    if (w !== shown[0] || hi !== shown[1] || renderer.getPixelRatio() !== pr) { shown = [w, hi]; renderer.setPixelRatio(pr); renderer.setSize(w, hi, false); cam.aspect = w / hi; cam.updateProjectionMatrix(); }
    calls.visible = wait > .02;
    dust.count = light ? 8000 : low() ? 16000 : DUST;
    for (const d of data) if (!d.own) d.s.geometry.instanceCount = light ? d.s.geometry.userData.full >> 1 : d.s.geometry.userData.full;
    if (amber !== S.amber) { tones.work.forEach((_, k) => { if (uFront.value > 2) WAS[k].value.copy(NOW[k].value); NOW[k].value.set(tones[S.amber ? 'waits' : 'work'][k]); }); amber = S.amber; uFront.value = 0; }
    uFront.value = Math.min(8, uFront.value + real * (uFront.value < 1.6 ? 1.8 : 12));
    const said = move ? S.voice : [0, 0, 0], follow = (v, to) => v + (to - v) * (1 - Math.exp(-real * (to > v ? 14 : 5))), ease = 1 - Math.exp(-real * 3);
    l = follow(l, said[0]); m = follow(m, said[1]); h = follow(h, said[2]);
    wait += ((S.amber ? 1 : 0) - wait) * ease; prob += ((S.fault ? 1 : 0) - prob) * ease;
    const voice = (l + m + h) / 3;
    // a busy orb turns at its full speed; one that waits for you holds back
    const pace = (1 - .7 * wait) * (1 + voice * 1.6);
    flow = (flow + dt * pace) % 7200;
    uT.value = flow; uLow.value = l; uMid.value = m; uHigh.value = h; uWait.value = wait; uProb.value = prob; uLive.value = move;
    const secs = now / 1000, pulse = move * Math.sin(secs * TAU / BEAT);
    uSec.value = secs % 1000; uBeat.value = move ? (secs % BEAT) / BEAT : .62;
    uStreams.value = S.tasks ? Math.min(12, S.tasks.length) : 12; record();
    for (let k = 0; k < 4; k++) { const to = S.tasks?.[k] ?? 0; uFar.array[k] += (to - uFar.array[k]) * ease; } uWay.value += ((S.tasks?.[0] ?? 1) - uWay.value) * ease;
    ring.rotation.y = Math.sin(flow * .12) * .5; // the newest run stays in front

    for (const layer of Object.values(layers)) layer.s.rotation.y += dt * layer.speed * TAU * .5 * pace;
    for (const d of data) d.s.rotation.y += dt * d.spin * pace;
    // middle sounds push the layers out from the heart, the near ones first; the plates open and close
    const t = flow;
    const swell = (r, k) => 1 + m * k * (1 + .5 * Math.sin(secs * 9 - r * 8));
    for (const [name, r, k] of [['arcA', .46, .12], ['arcB', .57, .1], ['arcC', .8, .06], ['arcD', .9, .05], ['arcE', 1.15, .025]]) layers[name].g.scale.setScalar(swell(r, k) * (1 + .012 * wait * pulse));
    layers.arcA.g.rotation.x = .95 + Math.sin(t * .31) * .15; layers.arcB.g.rotation.y = Math.sin(t * .23) * .4; layers.arcD.g.rotation.x = .75 + Math.sin(t * .17) * .12;
    for (const [name, open, out] of [['iris', .022, .09], ['mid', .02, .06], ['crust', .016, .035]]) for (const q of plates[name]) q.m.position.copy(q.dir).multiplyScalar(open * (.5 + .5 * Math.sin(t * .9 + q.phase)) + out * m * (.6 + .4 * Math.sin(secs * 7 + q.phase)));
    heart.scale.setScalar(.96 * (1 + .02 * wait * pulse));
    glow.scale.setScalar(1.6 * (1 + l * .3));

    if (S.camera) {
      const c = S.camera, p = cam.projectionMatrix.elements;
      cam.matrixAutoUpdate = false; world.fromArray(c.matrixWorld); cam.matrix.copy(world); world.decompose(cam.position, cam.quaternion, cam.scale); cam.matrixWorld.copy(cam.matrix);
      cam.coordinateSystem = renderer.coordinateSystem; cam.projectionMatrix.fromArray(c.projectionMatrix);
      for (const i of [2, 6, 10, 14]) p[i] = (p[i] + p[i + 1]) / 2;
      cam.projectionMatrixInverse.copy(cam.projectionMatrix).invert();
      orb.scale.setScalar(c.scale ?? 1); orb.position.fromArray(c.position ?? [0, 0, 0]); uSize.value = orb.scale.x; uAt.value.copy(orb.position);
      if (own) { own = false; scene.backgroundNode = null; scene.background = new THREE.Color(0); }
    } else {
      const yaw = move ? .2 * Math.sin(secs * .11) : .1, pitch = .2 + (move ? .05 * Math.sin(secs * .083) : 0), dist = 4.95 * Math.max(1, 1.25 / cam.aspect);
      cam.position.set(Math.sin(yaw) * Math.cos(pitch) * dist, Math.sin(pitch) * dist, Math.cos(yaw) * Math.cos(pitch) * dist); cam.lookAt(0, 0, 0);
    }
    { const e = cam.projectionMatrix.elements[5], d = cam.position.distanceTo(orb.position); uPix.value = 2 * d / (e * hi * pr) / uSize.value; uFit.value = Math.min(1, Math.max(.22, (.0023 / uPix.value) ** .85)); }
    pipe.render();
  });
}
}
