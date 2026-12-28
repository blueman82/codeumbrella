import * as THREE from 'three/webgpu';
import { Fn, If, uniform, float, vec2, vec3, vec4, texture, uv, attribute, instancedArray, instanceIndex, hash, atan, asin, acos, sin, cos, abs, pow, mix, smoothstep, step, normalize, cross, dot, max, min, exp, fract, fwidth, length, dFdx, dFdy, positionWorld, positionLocal, normalWorld, cameraPosition, frontFacing, screenUV, pass, select, shapeCircle, vertexStage } from 'three/tsl';
import { bloom } from 'three/addons/tsl/display/BloomNode.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import GLB from './core.glb';
import MAP from './height.bin';

// Jarvis brain: one module. start(canvas) draws on its own WebGPU canvas and touches nothing else of the page.
// A brand may change the colours here: [light, deep, speed, breath, fault]
const MOODS = { work: ['#8fe9ff', '#1466ff', 1, 0, 0], waits: ['#ffb54a', '#ff6a00', .22, 1, 0], problem: ['#8fe9ff', '#1466ff', .75, 0, 1] };
const AMBER = '#ffb54a', FAULT = '#ff3b4e';
const bytes = s => Uint8Array.from(atob(s), c => c.charCodeAt(0));
const unit = v => Math.min(1, Math.max(0, +v || 0));
const TAU = Math.PI * 2;

export function start(canvas) {
  const S = { mood: 'work', amber: false, fault: false, voice: [0, 0, 0], camera: null, size: null, dead: false, since: performance.now(), tasks: [] };
  const frames = [];
  let renderer = null;
  const stir = () => { S.since = performance.now(); };
  const api = {
    lost: null,                                   // the page sets this: no WebGPU, or the device is gone
    voice(v) { S.voice = Array.isArray(v) ? [unit(v[0]), unit(v[1]), unit(v[2])] : [unit(v), unit(v), unit(v)]; if (Math.max(...S.voice) > .02) stir(); },
    mood(name) { if (!MOODS[name]) return; S.mood = name; S.amber = name === 'waits'; S.fault = name === 'problem'; stir(); },
    rest(waits = 0, problems = 0) { S.mood = 'work'; S.amber = waits > 0; S.fault = problems > 0; stir(); },
    tasks(list) { S.tasks = list || []; },        // the page draws its own task rings
    camera(m) { S.camera = m; },                  // { matrixWorld, projectionMatrix (16 numbers each, three.js order), scale, position }
    size(w, h) { S.size = [w, h]; },
    stop() { S.dead = true; renderer?.setAnimationLoop(null); renderer?.dispose(); renderer = null; },
    fps: () => frames.length > 1 ? Math.round((frames.length - 1) * 1000 / (frames.at(-1) - frames[0])) : 0,
    backend: () => renderer ? (renderer.backend.isWebGPUBackend ? 'WebGPU' : 'WebGL') : 'none',
  };
  const fail = e => { if (S.dead) return; if (e) console.error(e); api.stop(); api.lost?.(); };
  main().catch(fail);
  return api;

async function main() {
  await null;                                     // so that the page can set lost() first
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
  const uCol = uniform(new THREE.Color('#8fe9ff')), uCol2 = uniform(new THREE.Color('#1466ff'));
  const uT = uniform(0), uDt = uniform(0), uSpeed = uniform(1), uOrbit = uniform(0), uFlow = uniform(0), uVoice = uniform(0), uWave = uniform(0), uProb = uniform(0), uBreath = uniform(0), uWait = uniform(0), uOpen = uniform(0), uGain = uniform(2.1), uStudio = uniform(.75);
  const uCore = uniform(new THREE.Color('#8fe9ff')), uFault = uniform(new THREE.Color(FAULT));
  // the one sector in trouble: about 30 % of the way round, front right
  const sector = d => smoothstep(1.0, .82, abs(atan(d.x, d.z).sub(.95)).add(sin(d.y.mul(13)).mul(.07)).add(sin(d.x.mul(23)).mul(.04))).mul(smoothstep(-.2, .02, d.y.add(sin(d.x.mul(11).add(d.z.mul(9))).mul(.06)))).mul(uProb);
  const slow = () => sin(uT.mul(TAU * .5)).mul(.18).add(.9);

  const map = new THREE.DataTexture(bytes(MAP), 768, 384, THREE.RGFormat);
  map.wrapS = THREE.RepeatWrapping; map.magFilter = map.minFilter = THREE.LinearFilter; map.needsUpdate = true;
  const SCALE = vec3(.96, .9, 1.06);
  const lookup = d => texture(map, vec2(atan(d.z, d.x).div(Math.PI * 2).add(.5), asin(d.y.clamp(-.999, .999)).div(Math.PI).add(.5))).level(0);

  // ---------- light: no lamps, only a small studio that the surfaces mirror
  const L1 = vec3(-.55, .72, .42).normalize(), L2 = vec3(.9, .15, -.4).normalize(), L3 = vec3(-.85, -.1, -.5).normalize();
  const view = () => cameraPosition.sub(positionWorld).normalize();
  const studio = R => pow(max(dot(R, L1), 0), 24).mul(.55).add(pow(max(dot(R, L1), 0), 3).mul(.03))
    .add(smoothstep(.02, .0, abs(R.y.sub(.55))).mul(smoothstep(-.2, .6, R.x)).mul(.10))
    .add(pow(max(dot(R, L2), 0), 10).mul(.35));
  const rimLight = (N, V) => { const f = pow(float(1).sub(abs(dot(N, V))), 3); return f.mul(max(dot(N, L2), 0).mul(1.6).add(max(dot(N, L3), 0).mul(1.1)).add(max(N.y, 0).mul(.35)).add(.06)); };

  // the pulses that the voice sends out from the front, over the folds
  const pulse = d => pow(sin(acos(d.z.clamp(-.999, .999)).mul(9).sub(uWave)).mul(.5).add(.5), 10).mul(uVoice);

  const shellMat = new THREE.MeshBasicNodeMaterial({ side: THREE.DoubleSide });
  shellMat.colorNode = Fn(() => {
    const col = attribute('color'), d = normalize(positionLocal.div(SCALE)), h = lookup(d).x;
    const V = view(), N = normalize(normalWorld).mul(select(frontFacing, 1, -1)).toVar();
    const b1 = normalize(cross(d, vec3(.31, .93, .19))), b2 = cross(d, b1), e = .011;
    const bump = b1.mul(lookup(normalize(d.add(b1.mul(e)))).x.sub(lookup(normalize(d.sub(b1.mul(e)))).x)).add(b2.mul(lookup(normalize(d.add(b2.mul(e)))).x.sub(lookup(normalize(d.sub(b2.mul(e)))).x)));
    N.assign(normalize(N.sub(bump.mul(.5)))); const R = N.mul(dot(N, V).mul(2)).sub(V);
    const ao = col.x.mul(col.x).mul(.85).add(.15);
    const groove = pow(float(1).sub(h), 3);
    const key = max(dot(N, L1), 0);
    const c = vec3(.0016, .0045, .009).add(mix(uCol2, uCol, .25).mul(pow(key, 3).mul(.022).add(.001)).mul(h.mul(.8).add(.2))).mul(ao).toVar();
    c.addAssign(mix(uCol, vec3(1), .35).mul(studio(R)).mul(ao).mul(h.mul(.7).add(.3)).mul(.2).mul(uStudio));
    c.addAssign(mix(uCol, vec3(1), .5).mul(pow(max(dot(R, L1), 0), 90).mul(.5).add(pow(max(dot(R, L2), 0), 40).mul(.3))).mul(ao).mul(h));
    c.addAssign(uCol.mul(rimLight(N, V)).mul(ao.mul(.7).add(.3)).mul(.55));
    // light that leaks from the folds, moving in slow bands
    const band = pow(sin(d.y.mul(7).add(d.z.mul(5)).add(sin(d.x.mul(9).add(d.z.mul(6))).mul(1.6)).sub(uFlow.mul(1.3))).mul(.5).add(.5), 5);
    c.addAssign(mix(uCol2, uCol, band).mul(groove).mul(band.mul(1.1).add(.6).add(uBreath.mul(.35))).mul(uGain));
    // engraved contour lines on each gyrus
    const line = v => float(1).sub(smoothstep(0, fwidth(h).mul(1.3).add(.004), abs(h.sub(v))));
    c.addAssign(uCol.mul(line(.35).mul(.1).add(line(.93).mul(.035))).mul(band.mul(3).add(.6)));
    c.addAssign(mix(uCol, vec3(1), .4).mul(pulse(d)).mul(groove.mul(1.3).add(line(.62).mul(.5)).add(.03)));
    // fine etched traces on the tops: a lattice that the signals cross
    const cell = vec2(atan(d.z, d.x).mul(34), asin(d.y.clamp(-.999, .999)).mul(34)), f = abs(fract(cell).sub(.5));
    const tag = hash(cell.x.floor().add(cell.y.floor().mul(517)).add(9000));
    const node = smoothstep(.2, .1, length(f)).mul(step(.86, tag)), trace = smoothstep(.07, .02, select(tag.greaterThan(.5), f.x, f.y)).mul(step(.62, fract(tag.mul(13))));
    c.addAssign(uCol.mul(node.mul(.6).add(trace.mul(.12))).mul(smoothstep(.7, .92, h)).mul(band.mul(1.2).add(.22)).mul(ao));
    // a fault: one sector goes dark, and red stays in its folds
    const bad = sector(d);
    c.assign(mix(c, uFault.mul(groove.mul(1.8).add(line(.62).mul(.3)).add(rimLight(N, V).mul(.6))).mul(slow()).add(c.mul(.12)), bad));
    // inside the shell the reactor lights it
    const inside = uCore.mul(.02).add(uCol2.mul(.03)).add(uCore.mul(groove.mul(.35))).mul(exp(length(positionWorld).mul(-1.6)).mul(2.2)).mul(uVoice.mul(.7).add(1));
    return vec4(select(frontFacing, c, mix(inside, inside.mul(uFault), bad)), 1);
  })();

  const metalMat = new THREE.MeshBasicNodeMaterial({ side: THREE.DoubleSide });
  metalMat.colorNode = Fn(() => {
    const col = attribute('color'), V = view();
    const F = normalize(cross(dFdx(positionWorld), dFdy(positionWorld))), N = F.mul(select(dot(F, V).lessThan(0), -1, 1));
    const R = N.mul(dot(N, V).mul(2)).sub(V), ao = col.x.mul(.9).add(.1);
    const c = vec3(.004, .008, .013).add(mix(uCore, vec3(1), .35).mul(studio(R).mul(.5).add(pow(max(dot(N, L1), 0), 2).mul(.035)))).add(uCore.mul(rimLight(N, V).mul(.8))).mul(ao).toVar();
    c.addAssign(uCol2.mul(pow(max(R.y.negate(), 0), 2)).mul(.08));
    const lamp = float(1).sub(smoothstep(.2, .5, col.y));       // painted light strips and slots
    c.addAssign(mix(uCore, vec3(1), .15).mul(lamp).mul(uVoice.mul(.6).add(.22).add(uBreath.mul(.5))));
    return vec4(c, 1);
  })();

  // ---------- the sculpted parts
  const gltf = await new GLTFLoader().parseAsync(bytes(GLB).buffer, '');
  const brain = new THREE.Group(); scene.add(brain);
  const part = {}; let tris = 0;
  gltf.scene.traverse(o => { if (o.isMesh) part[o.name] = o; });
  for (const [name, m] of Object.entries(part)) { m.geometry.computeVertexNormals(); tris += m.geometry.index.count / 3; m.material = name.startsWith('shell') ? shellMat : metalMat; brain.add(m); }
  api.triangles = tris;

  // the core: a round light, white in the middle, the colour of the state at its edge; a little in front of the reactor rings
  const heartMat = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false });
  heartMat.colorNode = Fn(() => { const r = length(uv().sub(.5)).mul(2); return vec4(mix(uCore.mul(.75), mix(uCore, vec3(1), .8).mul(2.4), smoothstep(.85, .05, r)).mul(uVoice.mul(.3).add(1).add(uBreath.mul(.25))), smoothstep(1, .7, r)); })();
  const heart = new THREE.Sprite(heartMat); brain.add(heart);
  const glowMat = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, depthTest: false, blending: THREE.AdditiveBlending });
  glowMat.colorNode = Fn(() => { const r = length(uv().sub(.5)).mul(2); return vec4(uCore.mul(exp(r.mul(r).mul(-14)).mul(.13).add(exp(r.mul(-4.5)).mul(.05))).mul(uVoice.mul(.7).add(1)).mul(smoothstep(1, .6, r)), 1); })();
  const glow = new THREE.Sprite(glowMat); glow.scale.set(1.7, 1.7, 1); brain.add(glow);

  // ---------- 240,000 particles, moved by a compute shader
  const N = 240000, isRing = () => instanceIndex.mod(11).lessThan(2);
  const pos = instancedArray(N, 'vec4'), rnd = n => hash(instanceIndex.add(n * 7919 + 13));
  const onSurface = (d, lift) => { const m = lookup(d); return d.mul(m.y.mul(.25).add(.8).add(lift)).mul(SCALE); };
  const keep = d => { const x = select(d.x.lessThan(0), -1, 1).mul(abs(d.x).mul(.72).add(.28)); return vec3(x, d.yz.mul(float(1).sub(x.mul(x)).max(0).sqrt().div(length(d.yz).max(1e-4)))); };
  const randomDir = seed => { const y = hash(seed).mul(2).sub(1), a = hash(seed.add(77)).mul(Math.PI * 2), r = float(1).sub(y.mul(y)).sqrt(); return vec3(cos(a).mul(r), y, sin(a).mul(r)); };
  const born = seed => { const a = keep(randomDir(seed)).toVar(); for (let k = 1; k < 5; k++) { const b = keep(randomDir(seed.add(k * 1009))); If(lookup(b).x.lessThan(lookup(a).x), () => { a.assign(b); }); } return a; };

  const orbit = a => {
    const i = instanceIndex, lane = rnd(1), g = rnd(2).add(rnd(3)).add(rnd(4)).sub(1.5);
    const inner = step(.62, lane), outer = step(.86, lane);
    const rad = float(1.40).add(inner.mul(.07)).add(outer.mul(.05)).add(g.mul(mix(.045, .07, outer)));
    const R = mix(rad, float(1.46).add(g.mul(.07)), uWait).add(uBreath.mul(.07));
    const wave = sin(a.mul(28).sub(uWave)).add(sin(a.mul(11).add(uWave.mul(.7)))).mul(uVoice).mul(.045);
    const p = vec3(cos(a).mul(R), g.mul(rnd(7).sub(.5)).mul(.07).add(wave.mul(rnd(8).add(.3))), sin(a).mul(R)).toVar();
    // the ring leans as the machined ring does; the outer lane leans the other way
    const tx = mix(float(.16), float(-.3), outer.mul(float(1).sub(uWait))), tz = mix(float(-.2), float(.34), outer.mul(float(1).sub(uWait)));
    const q = vec3(p.x, p.y.mul(cos(tx)).sub(p.z.mul(sin(tx))), p.y.mul(sin(tx)).add(p.z.mul(cos(tx))));
    return vec3(q.x.mul(cos(tz)).sub(q.y.mul(sin(tz))), q.x.mul(sin(tz)).add(q.y.mul(cos(tz))), q.z);
  };
  const angles = instancedArray(N, 'float');

  const init = Fn(() => {
    const d = born(instanceIndex.add(5));
    pos.element(instanceIndex).assign(vec4(onSurface(d, .01), rnd(9)));
    angles.element(instanceIndex).assign(rnd(5).mul(TAU));
  })().compute(N);

  const step_ = Fn(() => {
    const i = instanceIndex, me = pos.element(i);
    If(isRing().not(), () => {
      const d = normalize(me.xyz.div(SCALE)).toVar(), life = me.w.sub(uDt.mul(rnd(10).mul(.18).add(.1))).toVar();
      const t1 = normalize(cross(d, vec3(.31, .93, .19))), t2 = cross(d, t1), e = .012;
      const h = lookup(d).x;
      const g1 = lookup(normalize(d.add(t1.mul(e)))).x.sub(lookup(normalize(d.sub(t1.mul(e)))).x);
      const g2 = lookup(normalize(d.add(t2.mul(e)))).x.sub(lookup(normalize(d.sub(t2.mul(e)))).x);
      const grad = t1.mul(g1).add(t2.mul(g2)), len = length(grad).add(1e-4);
      const along = cross(d, grad.div(len)).mul(select(rnd(11).greaterThan(.3), 1, -1));
      const v = along.mul(rnd(12).mul(.14).add(.09)).sub(grad.div(len).mul(h.mul(.16)));
      If(abs(d.x).lessThan(.27), () => { life.assign(-1); });
      d.assign(normalize(d.add(v.mul(uDt).mul(uSpeed.add(uVoice.mul(2.2))).mul(float(1).sub(sector(d).mul(.9))))));
      If(life.lessThan(0), () => { d.assign(born(i.add(uT.mul(977).toUint()))); life.assign(1); });
      me.assign(vec4(onSurface(d, rnd(13).mul(rnd(13)).mul(.016).add(.014).add(pulse(d).mul(.035))), life));
    }).Else(() => {
      const a = angles.element(i), lane = rnd(1), r = float(1.40).add(step(.62, lane).mul(.07));
      a.assign(a.add(uDt.mul(uSpeed).mul(uVoice.add(1)).mul(.5).mul(float(1.5).sub(r.mul(.6)))).mod(TAU));
      me.assign(vec4(orbit(a), 1));
    });
  })().compute(N);

  const pm = new THREE.SpriteNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
  const at = pos.toAttribute();
  const isFold = instanceIndex.mod(11).lessThan(2).not();
  pm.positionNode = select(isFold, at.xyz.add(vec3(select(at.x.lessThan(0), -1, 1).mul(uOpen), 0, 0)), at.xyz);
  const spark = step(.9985, rnd(14));
  pm.scaleNode = select(isFold, rnd(15).mul(.0032).add(.004), rnd(15).mul(rnd(16)).mul(.012).add(.0042)).add(spark.mul(.006));
  pm.colorNode = vertexStage(Fn(() => {
    const d = normalize(at.xyz.div(SCALE)), life = at.w;
    const fade = smoothstep(0, .25, life).mul(smoothstep(1, .7, life));
    const stream = pow(sin(d.y.mul(7).add(d.z.mul(5)).add(sin(d.x.mul(9).add(d.z.mul(6))).mul(1.6)).sub(uFlow.mul(1.3))).mul(.5).add(.5), 3);
    const inGroove = float(1).sub(lookup(d).x);
    const fc = mix(uCol2, uCol, stream).mul(stream.mul(.5).add(.08)).mul(inGroove.mul(inGroove).mul(2.2).add(.12)).mul(fade);
    const oc = mix(uCol2, uCol, rnd(17)).mul(rnd(18).mul(.34).add(.08));
    const c = select(isFold, fc.add(uCol.mul(pulse(d)).mul(.45)), oc.mul(uVoice.mul(.3).add(1).add(uBreath.mul(.6))));
    const out = c.add(mix(uCol, vec3(1), .6).mul(spark).mul(.9).mul(select(isFold, fade, float(1))));
    return vec4(mix(out, uFault.mul(rnd(18)).mul(.5).mul(fade), select(isFold, sector(d), float(0))), 1);
  })());
  pm.opacityNode = shapeCircle();
  const dust = new THREE.Sprite(pm); dust.count = N; dust.frustumCulled = false; brain.add(dust);
  api.particles = N;

  // ---------- the plate under it: fine rings and a scale, far dimmer than the brain
  const floorMat = new THREE.MeshBasicNodeMaterial({ transparent: true, depthWrite: false, blending: THREE.AdditiveBlending });
  floorMat.colorNode = Fn(() => {
    const p = positionWorld.xz, r = length(p), a = atan(p.y, p.x);
    const ring = (R, w) => float(1).sub(smoothstep(w, fwidth(r).mul(1.4).add(w), abs(r.sub(R))));
    const ticks = step(.82, fract(a.mul(180 / Math.PI / 2))).mul(smoothstep(.05, .0, abs(r.sub(1.98))));
    const arc = smoothstep(.0, .3, sin(a.mul(3).add(uOrbit.mul(.6))));
    const lines = ring(1.05, .002).mul(.5).add(ring(1.9, .002).mul(.8)).add(ring(2.06, .012).mul(arc).mul(.45)).add(ring(2.6, .001).mul(.3)).add(ring(3.4, .001).mul(.14)).add(ticks.mul(.5));
    const wave = pow(sin(r.mul(7).sub(uWave.mul(.6))).mul(.5).add(.5), 6).mul(uVoice).mul(.1).mul(exp(r.mul(-1.1)));
    const pool = exp(r.mul(r).mul(-1.1)).mul(.045).add(wave);
    return vec4(mix(uCol2, uCol, .5).mul(lines.mul(.17).add(pool)).mul(exp(r.mul(-.28))), 1);
  })();
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(14, 14).rotateX(-Math.PI / 2), floorMat); floor.position.y = -1.45; scene.add(floor);
  scene.backgroundNode = Fn(() => { const q = screenUV.sub(vec2(.5, .46)).mul(vec2(1.75, 1)); return vec4(vec3(.0006, .0021, .0037).add(uCol2.mul(exp(dot(q, q).mul(-6.5)).mul(.017))), 1); })();

  const sp = pass(scene, cam, { samples: low() ? 0 : 4 });
  const pipe = new THREE.RenderPipeline(renderer);
  const lit = phone ? sp : sp.add(bloom(sp, .5, .4, .8));
  pipe.outputNode = Fn(() => { const q = screenUV.sub(.5); return vec4(lit.rgb.mul(float(1).sub(dot(q, q).mul(.75))), 1); })();
  const backdrop = scene.backgroundNode;
  await renderer.computeAsync(init);

  let last = performance.now(), voice = 0, low3 = 0, mid = 0, high = 0, t = 0, speed = 1, breathe = 0, prob = 0, shown = [0, 0], own = true;
  const target = new THREE.Color(), world = new THREE.Matrix4();
  renderer.setAnimationLoop(now => {
    // power: 60 at work, 20 after 60 quiet seconds, 10 after 5 minutes; 30 on battery or a phone; a hidden tab draws nothing
    const quiet = (now - S.since) / 1000;
    let rate = quiet > 300 ? 10 : quiet > 60 ? 20 : 60; if (phone || low()) rate = Math.min(rate, 30);
    if (document.hidden || now - last < 1000 / rate - 4) return;
    const real = Math.min(.1, Math.max(0, (now - last) / 1000)); last = now;
    const dt = still.matches ? 0 : real; t = (t + dt) % 1000;
    frames.push(now); if (frames.length > 90) frames.shift();
    const [w, h] = measure(), pr = ratio();
    if (w !== shown[0] || h !== shown[1] || renderer.getPixelRatio() !== pr) { shown = [w, h]; renderer.setPixelRatio(pr); renderer.setSize(w, h, false); cam.aspect = w / h; cam.updateProjectionMatrix(); }
    dust.count = phone ? 50000 : low() ? 100000 : N;
    const [c1, c2, pace, breath0] = MOODS[S.mood], ease = 1 - Math.exp(-real * 2.5);
    uCol.value.lerp(target.set(c1), ease); uCol2.value.lerp(target.set(c2), ease); uCore.value.lerp(target.set(S.amber ? AMBER : c1), ease);
    const blue = S.mood === 'waits' ? 0 : 1;
    uGain.value += (1 + 1.1 * blue - uGain.value) * ease; uStudio.value += (1 - .25 * blue - uStudio.value) * ease;
    speed += (pace - speed) * ease; breathe += (breath0 - breathe) * ease; prob += ((S.fault ? 1 : 0) - prob) * ease;
    const said = still.matches ? [0, 0, 0] : S.voice, follow = (v, to) => v + (to - v) * (1 - Math.exp(-real * (to > v ? 16 : 6)));
    low3 = follow(low3, said[0]); mid = follow(mid, said[1]); high = follow(high, said[2]); voice = (low3 + mid + high) / 3;
    const breath = still.matches ? 0 : breathe * (.5 - .5 * Math.cos(now / 1000 * TAU / 2.4));
    uT.value = t; uDt.value = dt; uSpeed.value = speed; uWait.value = breathe; uProb.value = prob; uBreath.value = breath; uVoice.value = voice;
    uOrbit.value = (uOrbit.value + dt * .5 * speed * (1 + voice)) % (20 * Math.PI);
    uFlow.value = (uFlow.value + dt * 1.6 * speed * (1 + voice * 2)) % (TAU / 1.3 * 13);
    uWave.value = (uWave.value + dt * (4 + voice * 9)) % (20 * Math.PI);
    const open = voice * .035 + breath * .03; uOpen.value = open;
    renderer.compute(step_);

    if (S.camera) {                                  // the page's camera: black around the brain, so the page can lay it on with "screen"
      const m = S.camera, p = cam.projectionMatrix.elements;
      cam.matrixAutoUpdate = false; world.fromArray(m.matrixWorld); cam.matrix.copy(world); world.decompose(cam.position, cam.quaternion, cam.scale); cam.matrixWorld.copy(cam.matrix);
      cam.coordinateSystem = renderer.coordinateSystem; cam.projectionMatrix.fromArray(m.projectionMatrix);
      for (const i of [2, 6, 10, 14]) p[i] = (p[i] + p[i + 1]) / 2;     // WebGL depth -1..1 to WebGPU depth 0..1
      cam.projectionMatrixInverse.copy(cam.projectionMatrix).invert();
      brain.scale.setScalar(m.scale ?? 1); brain.position.fromArray(m.position ?? [0, 0, 0]);
      if (own) { own = false; floor.visible = false; scene.backgroundNode = null; scene.background = new THREE.Color(0); }
    } else {
      // slow camera; the fissure stays in view
      const yaw = still.matches ? .1 : .05 + .17 * Math.sin(now / 1000 * .11), pitch = still.matches ? .23 : .23 + .04 * Math.sin(now / 1000 * .083), dist = 5.55 * Math.max(1, 1.25 / cam.aspect);
      cam.position.set(Math.sin(yaw) * Math.cos(pitch) * dist, Math.sin(pitch) * dist, Math.cos(yaw) * Math.cos(pitch) * dist); cam.lookAt(0, -.12, 0);
      brain.position.y = .025 * Math.sin(t * .6);
    }
    const fault = prob * .025;
    for (const [k, side] of [['shell1', 1], ['rim1', 1], ['shell0', -1], ['rim0', -1]]) part[k].position.set(side * (open + fault * (k.endsWith('1') ? 1 : 0)), 0, 0);
    // the core sits a little toward the camera, inside the brain, so no ring part cuts its round shape
    heart.position.copy(cam.position).sub(brain.position).normalize().multiplyScalar(.6);
    heart.scale.setScalar(.2 * (1 + voice * .6 + breath * .15));
    part.reactorA.rotation.x += dt * .25 * speed;
    part.reactorB.rotation.y += dt * (.6 + voice * 2) * speed; part.reactorB.rotation.x = Math.sin(t * .4) * .5;
    part.reactorC.rotation.z -= dt * (.9 + voice * 3) * speed; part.reactorC.rotation.y = t * .3;
    part.halo.rotation.set(.16, -uOrbit.value * .35, -.2, 'ZXY');
    pipe.render();
  });
}
}
