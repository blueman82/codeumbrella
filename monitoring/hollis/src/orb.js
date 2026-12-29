// Hollis orb: a burning heart inside nested layers of data. Same interface as brain.js.
import * as THREE from 'three/webgpu';
import { Fn, uniform, float, vec2, vec3, vec4, uv, attribute, instancedBufferAttribute, instanceIndex, hash, atan, sin, cos, abs, pow, mix, smoothstep, step, normalize, cross, dot, max, exp, fract, fwidth, length, dFdx, dFdy, positionWorld, positionLocal, cameraPosition, screenUV, pass, select, vertexStage, mx_noise_float } from 'three/tsl';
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

export function start(canvas, { tone = 'gold' } = {}) {
  const S = { amber: false, fault: false, voice: [0, 0, 0], camera: null, size: null, dead: false, since: performance.now(), tasks: null };
  const frames = [], tones = TONES[tone] || TONES.gold;
  let renderer = null;
  const stir = () => { S.since = performance.now(); };
  const api = {
    lost: null,
    voice(v) { S.voice = Array.isArray(v) ? [unit(v[0]), unit(v[1]), unit(v[2])] : [unit(v), unit(v), unit(v)]; if (Math.max(...S.voice) > .02) stir(); },
    mood(name) { if (!MOODS[name]) return; S.amber = name === 'waits'; S.fault = name === 'problem'; stir(); },
    rest(waits = 0, problems = 0) { if (S.amber !== waits > 0 || S.fault !== problems > 0) stir(); S.amber = waits > 0; S.fault = problems > 0; },
    tasks(list) { const at = x => x?.filter(t => t.state === 'work').length; if (at(list || []) !== at(S.tasks)) stir(); S.tasks = list || []; },   // one stream of light for each task at work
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
  const ratio = () => Math.min(devicePixelRatio, phone ? 1 : low() ? 1.25 : 1.5);
  const measure = () => S.size || [canvas.clientWidth || innerWidth, canvas.clientHeight || innerHeight];
  renderer.toneMapping = THREE.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.05;

  const scene = new THREE.Scene(), cam = new THREE.PerspectiveCamera(30, measure()[0] / measure()[1], .1, 60);
  const orb = new THREE.Group(); scene.add(orb);

  // ---------- tones; a change of tone runs from the heart outward
  const uFront = uniform(8), WAS = [], NOW = [], uAt = uniform(new THREE.Vector3()), uSize = uniform(1), inOrb = positionWorld.sub(uAt).div(uSize);
  for (const hex of tones.work) { NOW.push(uniform(new THREE.Color(hex))); WAS.push(uniform(new THREE.Color(hex))); }
  const col = (k, r = length(inOrb)) => mix(NOW[k], WAS[k], smoothstep(uFront.sub(.3), uFront, r));
  const MAIN = 0, HOT = 1, DEEP = 2, COOL = 3, uFault = uniform(new THREE.Color(FAULT));
  const uT = uniform(0), uLow = uniform(0), uMid = uniform(0), uHigh = uniform(0), uWait = uniform(0), uProb = uniform(0), uBeat = uniform(0), uSec = uniform(0), uStreams = uniform(10), uLive = uniform(1);
  // the slow pulse of a question: a front of light that leaves the heart each BEAT seconds
  const beat = r => exp(pow(r.sub(uBeat.mul(1.75)).div(.14), 2).negate()).mul(uWait).mul(smoothstep(1, .75, uBeat));
  // outer layers are brighter while a question waits
  const lift = r => uWait.mul(smoothstep(.75, 1.15, r)).mul(1.8).add(1).add(beat(r).mul(3.5));
  // one sector in trouble, through all the layers
  const bad = p => smoothstep(.62, .5, abs(atan(p.x, p.z).sub(.85))).mul(smoothstep(-.12, .08, p.y)).mul(smoothstep(.2, .3, length(p))).mul(uProb);
  const tint = (c, p) => mix(c, uFault.mul(dot(c, vec3(.5, .6, .3)).mul(1.5).add(.012)), bad(p));
  // what is farther than the heart is dimmer: this gives the ball its depth
  const depth = () => { const d = length(cameraPosition.sub(positionWorld)).div(uSize), mid = length(cameraPosition.sub(uAt)).div(uSize); return mix(float(1.2), float(.3), smoothstep(mid.sub(.8), mid.add(.9), d)); };

  // ---------- machined parts: dark bronze glass, lit by the heart, with light in their edges
  const KEY = vec3(-.5, .65, .58).normalize(), RIM = vec3(.75, .1, -.65).normalize();
  const metal = (glass, speed, data = 0) => {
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
      c.addAssign(col(MAIN).mul(edge.mul(run.mul(1.3).add(.26))).add(mix(col(MAIN), col(HOT), .35).mul(strip.mul(run.mul(1.7).add(.5)))));
      c.mulAssign(lift(r).mul(depth()));
      if (glass) {
        // a pane of light: almost clear; its edges shine, and fine lines of data run along the curve of the ball
        const L = positionLocal, rl = length(L), lat = atan(L.y, length(L.xz)), y = lat.mul(rl).mul(62), x = atan(L.x, L.z).mul(rl);
        const row = y.floor(), h = hash(row.add(300)), cell = x.mul(h.mul(50).add(22)).add(uT.mul(h.sub(.5)).mul(4)).add(h.mul(40)), id = cell.floor();
        const q = hash(id.add(500).mul(131).add(row.add(300)).toUint()), far = smoothstep(.35, .7, fwidth(y)), thin = mix(smoothstep(.27, .1, abs(fract(y).sub(.5))), float(.2), far);
        const line = mix(thin.mul(step(.45, q)).mul(smoothstep(.02, .18, fract(cell))), float(.09), far);
        const clear = fres.mul(.5).add(.035);
        const soft = lift(r).sub(1).mul(.15).add(1);
        c.mulAssign(clear.mul(soft.div(lift(r))).add(edge.mul(.85)));
        c.addAssign(mix(col(MAIN), col(HOT), step(.94, q).mul(.6)).mul(line.mul(data).add(thin.mul(.07))).mul(step(.5, k.y)).mul(fres.add(.55)).mul(soft).mul(depth()));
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
  const mats = { iris: metal(true, .5, .5), mid: metal(true, .3, .65), crust: metal(true, .15, .45), arcA: metal(false, .7), arcB: metal(false, -.55), arcC: metal(false, .35), arcD: metal(false, -.25), arcE: metal(false, .2) };
  for (const m of parts) {
    const name = m.name.split('_')[0];
    tris += m.geometry.index.count / 3; m.material = mats[name]; layers[name].s.add(m);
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
    m.positionNode = out.mul(rr).add(east.mul(positionLocal.x).mul(b.x)).add(north.mul(positionLocal.y).mul(b.y));
    m.colorNode = Fn(() => {
      const p = inOrb, r = length(p), q = abs(uv().sub(.5)).mul(2);
      const soft = smoothstep(1, .55, q.y).mul(smoothstep(1, .93, q.x));
      const c = mix(mix(col(DEEP, r), col(MAIN, r), smoothstep(.3, .75, b.z)), mix(col(HOT, r), col(MAIN, r), .4), smoothstep(.86, 1, b.z));
      const acc = mix(c, col(COOL, r), b.w);
      const blink = sin(uT.mul(1.7).add(b.z.mul(40)).add(a.z.mul(3))).mul(.3).add(.8);
      const spark = step(.93, fract(b.z.mul(91.7))).mul(uHigh).mul(pow(sin(uSec.mul(TAU * 2).add(b.z.mul(200))).mul(.5).add(.5), 5)).mul(step(.6, r));
      return vec4(tint(acc.mul(blink).add(col(HOT, r).mul(spark.mul(3))).mul(soft).mul(opacity).mul(gain).mul(lift(r)).mul(depth()), p), 1);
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
    return list;
  };
  // ticks of a scale, in a flat ring
  const tickRing = (r, count, h, speed, bright) => Array.from({ length: count }, (_, i) => ({ r, lat: 0, lon: i / count * TAU, speed, w: .0032, h: h * (i % 17 === 0 ? 2.4 : (i * 7) % 11 < 2 ? .4 : 1), b: ((i * 13) % count) / count < .72 ? bright : 0, kind: 0 })).filter(e => e.b > 0);
  const data = [];
  const dataLayer = (list, tx, tz, spin, opacity, gain) => { const g = new THREE.Group(), s = bars(list, opacity, gain); g.rotation.set(tx, 0, tz, 'ZXY'); g.add(s); orb.add(g); data.push({ s, spin }); };
  dataLayer(sphereRows(.21, 46, .0065, .75, .5, 1), .3, .2, .1, .75);
  dataLayer(sphereRows(.39, 70, .0085, .65, .22, .95), -.45, -.2, -.05, .55);
  dataLayer(sphereRows(.73, 84, .010, .55, .11, .9), .5, .35, .03, .42);
  dataLayer(sphereRows(.97, 54, .011, .5, .06, .85, .1), .6, -.45, -.018, .36);
  dataLayer(sphereRows(1.11, 22, .006, .5, .04, .7, .15), .2, .1, .01, .34);
  dataLayer(tickRing(.51, 190, .028, .12, .85), 1.35, -.2, 0, .6);
  dataLayer(tickRing(.86, 320, .034, -.05, .75), .55, .25, 0, .55);
  dataLayer(tickRing(1.2, 420, .024, .02, .7), .95, .45, 0, .55);

  // tick bands: two or three thin rows of light with ticks, only over a part of the circle
  const band = (r, from, span, speed, bright) => {
    const list = [], n = Math.floor(span * r / .016);
    for (let i = 0; i < n; i++) {
      const lon = from + i / n * span, step = span / n * r;
      list.push({ r, lat: 0, lon, speed, w: step * 1.05, h: .0028, b: bright, kind: 0 });
      list.push({ r, lat: .022 / r, lon, speed, w: .0032, h: i % 9 === 0 ? .036 : .018, b: bright * .9, kind: 0 });
      if (i % 5 < 3) list.push({ r, lat: -.02 / r, lon, speed, w: step * .7, h: .009, b: bright * (.45 + R() * .4), kind: 0 });
    }
    return list;
  };
  for (const [r, tx, tz, span, speed] of [[.62, 1.45, .55, 4.2, .09], [.7, .75, 1.3, 3.0, -.07], [.82, 1.15, -.75, 3.6, .05], [.9, 1.55, .15, 2.6, -.045], [.98, .75, 1.05, 3.2, .035], [1.06, -.95, -.35, 3.9, -.03], [1.1, 1.35, .9, 2.4, .025], [1.15, 1.6, -.3, 4.4, -.02]])
    dataLayer(band(r, R() * TAU, span, speed, .9), tx, tz, speed * .3, .6);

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
    const a = ab.x.add(uT.mul(aa.w)).add(along.mul(ab.y)), rr = push(aa.x).add(positionLocal.y.mul(ab.z));
    const p = vec3(cos(a).mul(rr), 0, sin(a).mul(rr)), cx = cos(aa.y), sx = sin(aa.y), cz = cos(aa.z), sz = sin(aa.z);
    const q = vec3(p.x, p.z.mul(sx).negate(), p.z.mul(cx));
    return vec3(q.x.mul(cz).sub(q.y.mul(sz)), q.x.mul(sz).add(q.y.mul(cz)), q.z);
  })();
  arcMat.positionNode = onArc;
  arcMat.colorNode = Fn(() => {
    const p = inOrb, r = length(p), u = uv().x, y = abs(uv().y.sub(.5)).mul(2);
    const lead = pow(select(aa.w.greaterThan(0), u, float(1).sub(u)), 5);
    const c = mix(col(DEEP, r), col(MAIN, r), smoothstep(.2, .7, ab.w)).mul(lead.mul(.9).add(.12)).add(col(HOT, r).mul(pow(lead, 8).mul(.8).mul(step(.7, ab.w))));
    return vec4(tint(c.mul(smoothstep(1, .3, y)).mul(lift(r)).mul(depth()).mul(.75), p), 1);
  })();
  const arcs = new THREE.Mesh(instanced(strip, ARCS), arcMat); arcs.frustumCulled = false; orb.add(arcs);

  // the shell that only a question shows: a full outer layer of light
  dataLayer(Array.from({ length: 240 }, (_, i) => ({ r: 1.2, lat: 0, lon: i / 240 * TAU, speed: 0, w: TAU * 1.2 / 240 * 1.04, h: i % 4 ? .012 : .034, b: .9, kind: 0 })), 1.37, 0, 0, .75, uWait);
  const calls = data.at(-1).s;

  // ---------- light dust in the volume, thick near the heart
  const DUST = 44000, sr = n => hash(instanceIndex.add(n * 7919 + 1));
  const dustMat = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
  const dr = pow(sr(1), 1.6).mul(1.02).add(.13).mul(uMid.mul(.08).add(1));
  dustMat.positionNode = Fn(() => {
    const y = sr(2).mul(2).sub(1), a = sr(3).mul(TAU).add(uT.mul(float(.16).div(dr.add(.12))).mul(select(sr(4).lessThan(.3), -1, 1))), q = float(1).sub(y.mul(y)).sqrt();
    const flat = mix(float(1), float(.35), step(.55, sr(5)));
    return vec3(cos(a).mul(q), y.mul(flat).add(sin(a.mul(3).add(sr(6).mul(TAU))).mul(.06)), sin(a).mul(q)).mul(dr);
  })();
  dustMat.scaleNode = pow(sr(7), 5).mul(.013).add(.0042);
  dustMat.colorNode = vertexStage(Fn(() => {
    const hot = exp(dr.mul(-4.5));
    const c = mix(mix(col(DEEP, dr), col(MAIN, dr), sr(8)), col(HOT, dr), hot).mul(hot.mul(.9).add(.22)).mul(sr(9).mul(.9).add(.2));
    return mix(c, col(COOL, dr).mul(.35), step(.965, sr(10))).mul(lift(dr));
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
  const heart = sprite(.52, Fn(() => { const r = disc(); return vec4(mix(col(MAIN, float(0)), col(HOT, float(0)), smoothstep(.8, .15, r)).mul(exp(pow(r.div(.36), 2).negate()).mul(2.2).add(exp(r.mul(-3.6)).mul(.7)).add(exp(pow(r.sub(.62).div(.035), 2).negate()).mul(.35)).add(exp(pow(r.sub(.47).div(.02), 2).negate()).mul(.3))).mul(smoothstep(1, .7, r)).mul(uLow.mul(.15).add(1).add(beat(float(.05)))), 1); })(), 6);
  sprite(2.9, Fn(() => { const r = disc(); return vec4(col(DEEP, r.mul(1.4)).mul(exp(r.mul(r).mul(-22)).mul(.28).add(exp(r.mul(-4)).mul(.08))).add(col(MAIN, r).mul(exp(r.mul(r).mul(-70)).mul(.16))).mul(uLow.mul(.6).add(1)).mul(smoothstep(1, .55, r)), 1); })(), 5);
  const glow = sprite(1.6, Fn(() => {
    const q = uv().sub(.5).mul(2), r = length(q), a = atan(q.y, q.x);
    const rays = mx_noise_float(vec3(cos(a).mul(7), sin(a).mul(7), uT.mul(.35).sub(r.mul(2.5))));
    const c = mix(col(DEEP, r.mul(.6)), col(MAIN, r.mul(.6)), exp(r.mul(-2.5))).mul(exp(r.mul(r).mul(-7)).mul(.55).add(pow(rays.mul(.5).add(.5), 4).mul(exp(r.mul(-3.6))).mul(1.5))).add(col(HOT, r.mul(.5)).mul(pow(mx_noise_float(vec3(cos(a).mul(19), sin(a).mul(19), uT.mul(-.25))).mul(.5).add(.5), 7).mul(exp(r.mul(-3.2))).mul(4.5)));
    return vec4(c.mul(smoothstep(1, .5, r)).mul(uLow.mul(.35).add(1).add(beat(r.mul(.6)))), 1);
  })(), 4);
  const fire = (r, scale, speed, gain) => {
    const m = glowMat(); m.side = THREE.FrontSide;
    m.colorNode = Fn(() => {
      const V = cameraPosition.sub(positionWorld).normalize(), f = abs(dot(normalize(inOrb), V));
      const n = mx_noise_float(positionLocal.mul(scale).add(vec3(uT.mul(speed), uT.mul(speed * .7), 0))), vein = pow(float(1).sub(abs(n)), 9);
      return vec4(mix(col(DEEP, float(r)), mix(col(MAIN, float(r)), col(HOT, float(r)), .3), vein.mul(f).add(f.mul(.2))).mul(vein).mul(gain).mul(f.mul(.8).add(.2)).mul(uLow.mul(.5).add(1)), 1);
    })();
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(r, 96, 64), m); orb.add(mesh); return mesh;
  };
  const fires = [fire(.19, 15, .5, 2.2), fire(.28, 11, -.3, 1.2), fire(.47, 8, .16, .45)];

  const scenePass = pass(scene, cam, { samples: low() ? 0 : 4 });
  const pipe = new THREE.RenderPipeline(renderer);
  const lit = phone ? scenePass : scenePass.add(bloom(scenePass, .55, .45, .72));
  pipe.outputNode = Fn(() => { const q = screenUV.sub(.5); return vec4(lit.rgb.mul(float(1).sub(dot(q, q).mul(.6))), 1); })();
  scene.backgroundNode = Fn(() => { const q = screenUV.sub(.5).mul(vec2(1.75, 1)); return vec4(vec3(.0006, .0016, .0032).add(NOW[DEEP].mul(exp(dot(q, q).mul(-7)).mul(.012))), 1); })();

  let shown = [0, 0], last = performance.now(), flow = 0, amber = false, l = 0, m = 0, h = 0, wait = 0, prob = 0, own = true;
  const world = new THREE.Matrix4();
  renderer.setAnimationLoop(now => {
    const quiet = (now - S.since) / 1000;
    let rate = quiet > 300 ? 10 : quiet > 60 ? 20 : 60; if (phone || low()) rate = Math.min(rate, 30);
    if (document.hidden || now - last < 1000 / rate - 4) return;
    const real = Math.min(.1, Math.max(0, (now - last) / 1000)); last = now;
    const move = still.matches ? 0 : 1, dt = real * move;
    frames.push(now); if (frames.length > 90) frames.shift();
    const [w, hi] = measure(), pr = ratio();
    if (w !== shown[0] || hi !== shown[1] || renderer.getPixelRatio() !== pr) { shown = [w, hi]; renderer.setPixelRatio(pr); renderer.setSize(w, hi, false); cam.aspect = w / hi; cam.updateProjectionMatrix(); }
    calls.visible = wait > .02;
    dust.count = phone ? 8000 : low() ? 16000 : DUST;
    for (const d of data) d.s.geometry.instanceCount = phone ? d.s.geometry.userData.full >> 1 : d.s.geometry.userData.full;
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
    uStreams.value = S.tasks ? Math.min(12, S.tasks.filter(x => x.state === 'work').length) : 12;

    for (const layer of Object.values(layers)) layer.s.rotation.y += dt * layer.speed * TAU * .5 * pace;
    for (const d of data) d.s.rotation.y += dt * d.spin * pace;
    // middle sounds push the layers out from the heart, the near ones first; the plates open and close
    const t = flow;
    const swell = (r, k) => 1 + m * k * (1 + .5 * Math.sin(secs * 9 - r * 8));
    for (const [name, r, k] of [['arcA', .46, .12], ['arcB', .57, .1], ['arcC', .8, .06], ['arcD', .9, .05], ['arcE', 1.15, .025]]) layers[name].g.scale.setScalar(swell(r, k) * (1 + .012 * wait * pulse));
    layers.arcA.g.rotation.x = .95 + Math.sin(t * .31) * .15; layers.arcB.g.rotation.y = Math.sin(t * .23) * .4; layers.arcD.g.rotation.x = .75 + Math.sin(t * .17) * .12;
    for (const [name, open, out] of [['iris', .022, .09], ['mid', .02, .06], ['crust', .016, .035]]) for (const q of plates[name]) q.m.position.copy(q.dir).multiplyScalar(open * (.5 + .5 * Math.sin(t * .9 + q.phase)) + out * m * (.6 + .4 * Math.sin(secs * 7 + q.phase)));
    heart.scale.setScalar(.52 * (1 + l * .22 + .06 * wait * pulse));
    fires[0].rotation.y += dt * .5; fires[1].rotation.y -= dt * .3; fires[2].rotation.y += dt * .1; for (const f of fires) f.scale.setScalar(1 + l * .12); glow.scale.setScalar(1.6 * (1 + l * .3));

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
    pipe.render();
  });
}
}
