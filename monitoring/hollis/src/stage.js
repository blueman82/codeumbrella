// The stage: camera, light, the brain of Hollis, and the two kinds of hologram.
import { start } from './orb.js';
import * as THREE from 'three';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { UnrealBloomPass } from 'three/addons/postprocessing/UnrealBloomPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';

export { THREE };
export const TAU = Math.PI * 2, clamp = (x, a, b) => Math.min(b, Math.max(a, x));
export const canvas = document.querySelector('#c'), renderer = new THREE.WebGLRenderer({ canvas, powerPreference: 'high-performance' });
renderer.toneMapping = THREE.NoToneMapping;
export const scene = new THREE.Scene(), cam = new THREE.PerspectiveCamera(26, 1, .1, 400), root = new THREE.Group();
scene.background = new THREE.Color('#02070c'); scene.add(root);
export const composer = new EffectComposer(renderer, new THREE.WebGLRenderTarget(4, 4, { type: THREE.HalfFloatType, samples: 4 })), bloom = new UnrealBloomPass(new THREE.Vector2(4, 4), .42, .7, .42);

// uT: seconds since the first run. uC: the clock of the page. uV: the level of the voice. uK: 1 while Hollis thinks. uF: 1 on the first screen, whose streams have their own light.
export const U = { uT: { value: 5e8 }, uC: { value: 0 }, uV: { value: 0 }, uK: { value: 0 }, uPx: { value: 1 }, uBoot: { value: 0 }, uHot: { value: [0, 1, 2].map(() => new THREE.Vector4(0, 1, 0, 0)) } };
export const lens = new ShaderPass({ uniforms: { tDiffuse: { value: null }, uC: U.uC, uG: { value: 0 }, uF: { value: 0 } },
  vertexShader: 'varying vec2 v;void main(){v=uv;gl_Position=vec4(position.xy,0.,1.);}',
  fragmentShader: `uniform sampler2D tDiffuse;uniform float uC,uG,uF;varying vec2 v;float h(vec2 p){return fract(sin(dot(p,vec2(12.98,78.2)))*43758.5);}
  void main(){vec2 d=v-.5;float r=dot(d,d);vec2 u=v;float band=step(.985,h(vec2(floor(v.y*70.),floor(uC*24.))));u.x+=band*uG*.035;vec2 s=d*(r*.008+uG*.006);
  vec3 c=vec3(texture2D(tDiffuse,u+s).r,texture2D(tDiffuse,u).g,texture2D(tDiffuse,u-s).b);vec3 raw=c;c=1.-exp(-c*1.4);c*=1.-r*1.05;c+=(h(v*913.+fract(uC))-.5)*.006;gl_FragColor=vec4(mix(pow(max(c,0.),vec3(.4545*1.12)),raw,uF),1.);}` });
composer.addPass(new RenderPass(scene, cam)); composer.addPass(bloom); composer.addPass(lens);

export const add = { transparent: true, blending: THREE.AdditiveBlending, depthWrite: false };
const NOISE = `vec3 m3(vec3 x){return x-floor(x/289.)*289.;}vec4 m4(vec4 x){return x-floor(x/289.)*289.;}vec4 pm(vec4 x){return m4((x*34.+1.)*x);}
float sn(vec3 v){const vec2 C=vec2(1./6.,1./3.);vec3 i=floor(v+dot(v,C.yyy)),x0=v-i+dot(i,C.xxx),g=step(x0.yzx,x0.xyz),l=1.-g,i1=min(g,l.zxy),i2=max(g,l.zxy),x1=x0-i1+C.xxx,x2=x0-i2+C.yyy,x3=x0-.5;i=m3(i);
vec4 p=pm(pm(pm(i.z+vec4(0.,i1.z,i2.z,1.))+i.y+vec4(0.,i1.y,i2.y,1.))+i.x+vec4(0.,i1.x,i2.x,1.));vec4 j=p-49.*floor(p/49.),x_=floor(j/7.),y_=floor(j-7.*x_),x=x_*(2./7.)+.5/7.-1.,y=y_*(2./7.)+.5/7.-1.,h=1.-abs(x)-abs(y),b0=vec4(x.xy,y.xy),b1=vec4(x.zw,y.zw),s0=floor(b0)*2.+1.,s1=floor(b1)*2.+1.,sh=-step(h,vec4(0.)),a0=b0.xzyw+s0.xzyw*sh.xxyy,a1=b1.xzyw+s1.xzyw*sh.zzww;
vec3 p0=vec3(a0.xy,h.x),p1=vec3(a0.zw,h.y),p2=vec3(a1.xy,h.z),p3=vec3(a1.zw,h.w);vec4 n=1.79284-.85373*vec4(dot(p0,p0),dot(p1,p1),dot(p2,p2),dot(p3,p3));vec4 m=max(.6-vec4(dot(x0,x0),dot(x1,x1),dot(x2,x2),dot(x3,x3)),0.);m*=m;return 42.*dot(m*m,vec4(dot(p0*n.x,x0),dot(p1*n.y,x1),dot(p2*n.z,x2),dot(p3*n.w,x3)));}`;

// ---------- The brain: 60,000 points that lie on folds, a dark core, a web, and rings that turn round it.
export const orb = new THREE.Group(), shells = []; root.add(orb);
const ball = (n, k) => { const y = 1 - 2 * (k + .5) / n, a = k * 2.399963, r = Math.sqrt(1 - y * y); return new THREE.Vector3(Math.cos(a) * r, y, Math.sin(a) * r); };
export const ear = new THREE.Mesh(new THREE.RingGeometry(1.42, 1.45, 160, 1), new THREE.MeshBasicMaterial({ ...add, color: '#59f0ff', side: 2, opacity: 0 })); root.add(ear);
{
  const n = 60000, p = new Float32Array(n * 3), s = new Float32Array(n);
  for (let i = 0; i < n; i++) { ball(n, i).multiplyScalar(i % 6 === 0 ? .62 + .3 * Math.random() : 1).toArray(p, i * 3); s[i] = Math.random(); }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.BufferAttribute(p, 3)); g.setAttribute('s', new THREE.BufferAttribute(s, 1));
  const move = `uniform float uC,uV,uK,uBoot;uniform vec4 uHot[3];float hot(vec3 p){float s=0.;for(int i=0;i<3;i++)s+=uHot[i].w*smoothstep(.62,.0,distance(normalize(p),uHot[i].xyz));return s*(.8+.2*sin(uC*4.));}float fold(vec3 p){return 1.-abs(sn(p*2.1+vec3(0.,uC*.05,0.))+.45*sn(p*4.7-uC*.06));}
  vec3 wob(vec3 p){float f=fold(p);return p*(.93+.10*f*f+sn(p*1.6+uC*.25)*(.035+uV*.2)+sn(p*5.-uC*1.3)*uV*.13)*mix(1.8,1.,uBoot);}`;
  orb.add(new THREE.Points(g, new THREE.ShaderMaterial({ ...add, uniforms: U,
    vertexShader: NOISE + move + `attribute float s;uniform float uPx;varying float a,w;void main(){vec3 q=wob(position);vec4 m=modelViewMatrix*vec4(q,1.);float f=pow(clamp(fold(position),0.,1.),5.);
    float sig=pow(max(0.,1.-abs(sn(position*1.3+vec3(0.,0.,uC*(.35+uK*1.6))))*3.),3.);vec3 n=normalize(normalMatrix*position);float rim=pow(1.-abs(n.z),2.);float gap=smoothstep(.015,.075,abs(position.x));
    a=(.05+f*.75+rim*.35)*(.45+s*.55)*gap*(n.z>0.?1.:.35)*(1.+uV*1.3)*uBoot;float H=hot(position);w=sig*(.25+uK*.6+uV*.5)+H*2.4;a+=H*1.3;gl_PointSize=uPx*(16.+s*22.)*(1.+w*.7)/-m.z*2.2;gl_Position=projectionMatrix*m;}`,
    fragmentShader: `varying float a,w;void main(){float d=length(gl_PointCoord-.5);vec3 c=mix(vec3(1.,.30,.04),vec3(1.,.62,.20),clamp(a,0.,1.))+vec3(.0,.25,.3)*w;gl_FragColor=vec4(c*(1.-smoothstep(.1,.5,d))*min(a*(1.+w),1.1)*.5,1.);}` })));
  const L = [], m = 760, w = Array.from({ length: m }, (_, i) => ball(m, i));
  for (let i = 0; i < m; i++) for (let j = i + 1; j < m; j++) { const d = w[i].distanceTo(w[j]); if (d < .165 || d > .5 && d < .54 && (i * 7 + j) % 9 === 0) L.push(w[i], w[j]); }
  orb.add(new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(L), new THREE.ShaderMaterial({ ...add, uniforms: U,
    vertexShader: NOISE + move + `varying float a;void main(){vec3 n=normalize(normalMatrix*position);a=pow(max(0.,1.-abs(sn(position*1.7+vec3(uC*(.2+uK*.9),0.,0.)))*2.2),2.)*(.55+uV+uK*.6)*uBoot*(n.z>0.?1.:.3)+hot(position)*1.1;gl_Position=projectionMatrix*modelViewMatrix*vec4(wob(position)*1.015,1.);}`,
    fragmentShader: 'varying float a;void main(){gl_FragColor=vec4(vec3(1.,.66,.26)*a,1.);}' })));
  // The instrument round the brain: rings of light on the axes of a gyroscope. One shader draws a comet, a scale, a band of data or a hairline.
  // [kind, radius, half width, tilt x, tilt y, turns in a second, brightness]
  const RINGS = [[3, 1.235, .004, 1.32, .0, .0, .5], [0, 1.235, .02, 1.32, .0, .085, 1.5], [1, 1.29, .022, 1.32, .0, -.012, .8], [3, 1.33, .004, .5, 1.05, .0, .35], [0, 1.33, .022, .5, 1.05, -.06, 1.5], [2, 1.375, .016, .5, 1.05, .018, .75],
    [3, 1.42, .004, -.62, -.85, .0, .3], [0, 1.42, .018, -.62, -.85, .11, 1.3], [1, 1.46, .013, -.62, -.85, .02, .55]];
  for (const [kind, r, w, x, y, v, b] of RINGS) {
    const h = new THREE.Group(), q = new THREE.Mesh(new THREE.RingGeometry(r - w, r + w, 256, 1), new THREE.ShaderMaterial({ ...add, side: 2, uniforms: { uBoot: U.uBoot, uC: U.uC, uK: U.uK, uV: U.uV, k: { value: kind }, r: { value: r }, w: { value: w }, b: { value: b } },
      vertexShader: `uniform float uBoot;varying vec2 p;varying float z,d;void main(){p=position.xy;vec4 c=modelViewMatrix*vec4(0.,0.,0.,1.),m=modelViewMatrix*vec4(position*mix(1.8,1.,uBoot),1.);float R=length(modelViewMatrix[0].xyz)*mix(1.8,1.,uBoot);z=(m.z-c.z)/R;d=length(m.xy/m.z*c.z-c.xy)/R;gl_Position=projectionMatrix*m;}`,
      fragmentShader: `uniform float uC,uK,uV,k,r,w,b,uBoot;varying vec2 p;varying float z,d;float h1(float n){return fract(sin(n*91.7)*43758.5);}
        void main(){float a=fract(atan(p.y,p.x)/6.2831853+1.),e=(length(p)-r)/w,px=max(fwidth(e),.001),line=1.-smoothstep(0.,px*1.4+.04,abs(e)),l=0.,hot=0.;
        if(k<.5){float t=pow(a,5.),u=pow(a,60.);l=line*(t+.05)*1.1+exp(-e*e*9.)*t*.35+exp(-e*e*3.)*u*1.3;hot=u+t*.3;}
        else if(k<1.5){float n=a*240.,i=floor(n),f=abs(fract(n)-.5),big=step(mod(i,10.),.5),win=smoothstep(0.,.08,a)*(1.-smoothstep(.3,.42,a))+.55*smoothstep(.56,.6,a)*(1.-smoothstep(.72,.8,a));l=(1.-smoothstep(.1,.1+fwidth(n)*1.2,f))*step(e,mix(-.1,1.,big))*win*mix(.55,1.,big);}
        else if(k<2.5){float n=a*150.,i=floor(n),f=fract(n),on=step(.42,h1(i+floor(uC*(.6+uK*5.)+h1(i)*7.)*3.)),win=smoothstep(.05,.2,a)*(1.-smoothstep(.45,.62,a));l=on*win*smoothstep(.0,.14,f)*(1.-smoothstep(.62,.78,f))*(1.-smoothstep(.7,1.,abs(e)))*(.35+.65*h1(i));}
        else l=line*.5;
        float back=smoothstep(-.25,.3,z),veil=mix(mix(.07,.34,smoothstep(.96,1.1,d)),1.,back);
        gl_FragColor=vec4(mix(vec3(1.,.47,.10),vec3(1.,.9,.7),clamp(hot,0.,1.))*l*veil*b*(1.+uV*1.2+uK*.5)*(.45+.55*uBoot),1.);}` }));
    h.rotation.set(x, y, 0); q.rotation.z = r * 9 + kind; q.userData.v = v * TAU; h.add(q); orb.add(h); shells.push(q);
  }
}

// ---------- The floor under it. Its circles have the same centre as the brain.
export const floor = new THREE.Mesh(new THREE.CircleGeometry(70, 128).rotateX(-Math.PI / 2), new THREE.ShaderMaterial({ ...add, uniforms: { ...U, uA: { value: 1 } },
  vertexShader: 'varying vec3 p;void main(){p=position;gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
  fragmentShader: `varying vec3 p;uniform float uC,uBoot,uA;float ln(float x,float w){float f=abs(fract(x-.5)-.5)/max(fwidth(x),1e-5);return 1.-smoothstep(w,w+1.,f);}
  void main(){float r=length(p.xz),a=atan(p.z,p.x);vec2 g=p.xz*.5;float grid=max(ln(g.x,.2),ln(g.y,.2))*.09;float rings=ln(r*.5,.4)*.22*step(r,16.);float tick=ln(a*57.2958/3.,.4)*step(.86,fract(r*.5))*.3*step(r,16.);float w=exp(-abs(r-mod(uC*4.,46.))*.8)*.4;
  gl_FragColor=vec4(vec3(.16,.66,.9)*(grid+rings+tick)*(1.+w*3.)*exp(-r*.085)*uBoot*uA,1.);}` })); floor.position.y = -6.8; root.add(floor);

// ---------- Hologram 1: blocks of light on a ring. One block is one step or one action.
const block = new THREE.BoxGeometry(1, 1, 1, 96, 1, 1);
const HOLO = { v: `attribute vec4 aA;attribute vec4 aR;attribute vec2 aT;attribute vec3 aCol;attribute float aOn;uniform float uT,uIn;varying vec3 vC,vN,vE,vB;varying float vNow,vY,vCell,vOn;
  void main(){float g=clamp((uT-aT.x)/max(aA.w-aT.x,1.),0.,1.);vCell=(position.x+.5)*g*aR.w;float a=aA.x+(aA.y-aA.x)*g*(position.x+.5);float r=mix(aR.x,aR.y,position.y+.5);vec2 d=vec2(sin(a),cos(a));vec3 p=vec3(d*r,position.z*aR.z+aA.z)*step(aT.x,uT);vOn=aOn;p.z+=(1.-uIn)*sin(a*9.)*.9;vec2 t=vec2(d.y,-d.x);
  vec4 m=modelViewMatrix*vec4(p,1.);vN=normalize(normalMatrix*vec3(t*normal.x+d*normal.y,normal.z));vE=normalize(-m.xyz);vC=aCol;vB=position;vNow=step(aT.x,uT)*step(uT,aT.y+1.);vY=m.y;gl_Position=projectionMatrix*m;}`,
f: `uniform float uC,uA,uIn;varying vec3 vC,vN,vE,vB;varying float vNow,vY,vCell,vOn;float h1(float x){return fract(sin(x*91.7)*4375.5);}
  void main(){float f=pow(clamp(1.-abs(dot(normalize(vN),normalize(vE))),0.,1.),2.);vec3 q=abs(vB)*2.;vec2 fw=max(fwidth(q.xy),1e-4);float ed=max(smoothstep(1.-fw.y*2.,1.,q.y),smoothstep(1.-fw.x*2.,1.,q.x));float scan=.8+.2*sin(vY*46.-uC*5.*vNow);
  float cw=max(fwidth(vCell),1e-4),cf=fract(vCell),id=floor(vCell);float lineC=(1.-smoothstep(cw,cw*2.2,min(cf,1.-cf)))*step(cw,.4)*step(1.5,vCell+1.);float lit=mix(.45,1.5,h1(id+vC.r*7.))*(.8+.2*sin(uC*1.3*vNow+id*2.1));float hatch=.55+.45*step(.5,fract(q.y*3.+vCell*2.))*step(cw,.12);
  float b=(.055*lit*hatch+f*.22+min(ed,1.)*.62+lineC*.30)*scan;b*=1.+vNow*(.8+.4*sin(uC*5.));b*=vOn>1.5?2.6:vOn;gl_FragColor=vec4(min(vC*b*.8,vec3(vOn>1.5?1.3:.95))*uA*uIn,1.);}` };

// ---------- Hologram 2: panes of glass on the wall of a drum. Each pane has a thin bright edge and a calm inside.
const pane = new THREE.PlaneGeometry(1, 1, 40, 1);
const DRUM = { v: `attribute vec4 aA;attribute vec4 aR;attribute vec2 aT;attribute vec3 aCol;attribute float aOn;uniform float uT,uIn;varying vec2 vP,vS;varying vec3 vC;varying float vF,vNow,vOn,vThink;
  void main(){float g=clamp((uT-aT.x)/max(aA.w-aT.x,.5),0.,1.);float w=(aA.y-aA.x)*g;if(aOn>1.5)w=min(w,-.05);float a=aA.x+w*(position.x+.5);float r=aR.x+aOn*.0+step(1.5,aOn)*.16;vec2 d=vec2(sin(a),cos(a));vec3 p=vec3(d*r,aA.z+position.y*aR.y+(1.-uIn)*sin(aA.x*5.)*3.)*step(aT.x,uT);
  vS=vec2(abs(w)*r,aR.y);vP=position.xy*vS;vC=aCol;vOn=aOn;vThink=aR.z;vF=normalize(normalMatrix*vec3(d,0.)).z;vNow=step(aT.x,uT)*step(uT,aT.y+1.);gl_Position=projectionMatrix*modelViewMatrix*vec4(p,1.);}`,
f: `uniform float uC,uA,uIn;varying vec2 vP,vS;varying vec3 vC;varying float vF,vNow,vOn,vThink;
  void main(){vec2 h=vS*.5;float c=min(.07,min(h.x,h.y));vec2 q=abs(vP)-h+c;float d=length(max(q,0.))+min(max(q.x,q.y),0.)-c,px=max(fwidth(d),1e-4);if(d>px)discard;
  float edge=1.-smoothstep(px*.8,px*2.4,abs(d+px)),inside=smoothstep(0.,-.35,d);float line=.5+.5*sin((vP.y+h.y)*70.);float t=vP.x+h.x;float beat=1.-smoothstep(0.,max(fwidth(t)*1.5,.01),abs(fract(t*2.)-.5)*.5);
  float wave=.5+.5*sin(vP.x*7.-uC*1.6*vNow+sin(vP.y*9.+uC*vNow)*1.5);float fill=mix(.20+.07*line+beat*.08,.05+.09*wave*wave,vThink);float thr=0.,go=uC*.9*vNow;for(int i=0;i<7;i++){float n=float(i),y=h.y*.86*sin(n*2.4+vP.x*(1.1+n*.23)+sin(vP.x*2.7+n)*.6-go*.35);float e=abs(vP.y-y)/max(fwidth(vP.y),1e-4);thr+=(1.-smoothstep(.4,1.9,e))*(.35+.65*pow(fract(vP.x*.55+n*.37-go*.5),4.));}thr*=smoothstep(0.,.06,h.x-abs(vP.x)+.03);float b=mix(.1+thr*1.15,.02+thr*.34,vThink)+edge*step(1.5,vOn)*.8+vNow*exp(-(h.x-vP.x)*(h.x-vP.x)*30.)*.9*(1.-vThink*.4);
  b*=vF>0.?1.:.12;b*=vOn>1.5?1.75:vOn;b*=1.+vNow*(.5+.4*sin(uC*5.));gl_FragColor=vec4(min(vC*b,vec3(1.1))*uA*uIn,1.);}` };

export function hologram(list, drum) {
  const base = drum ? pane : block, g = new THREE.InstancedBufferGeometry(), c = new THREE.Color(); g.index = base.index; g.setAttribute('position', base.attributes.position); if (!drum) g.setAttribute('normal', base.attributes.normal); g.instanceCount = list.length;
  const at = (n, s, f) => { const a = new Float32Array(list.length * s); list.forEach((b, k) => a.set(f(b), k * s)); const q = new THREE.InstancedBufferAttribute(a, s); g.setAttribute(n, q); return q; };
  at('aA', 4, b => [b.a0, b.a1, b.z || 0, b.end ?? b.t1]); at('aR', 4, b => drum ? [b.r, b.h, b.think ? 1 : 0, 0] : [b.r0, b.r1, b.h, b.n || 0]); at('aT', 2, b => [b.t0, b.t1]); at('aCol', 3, b => { c.set(b.c).multiplyScalar(b.b ?? 1); return [c.r, c.g, c.b]; });
  const on = at('aOn', 1, () => [1]), u = { uT: U.uT, uC: U.uC, uA: { value: 1 }, uIn: { value: 1 } }, k = drum ? DRUM : HOLO, m = new THREE.Mesh(g, new THREE.ShaderMaterial({ ...add, side: 2, uniforms: u, vertexShader: k.v, fragmentShader: k.f }));
  m.frustumCulled = false; m.userData = { list, on, u }; return m;
}

// ---------- The light of the streams, for the other views: threads, sparks, and a head where the work is at this moment.
// `ring`: one stream round the ball, a length for each step. `spark`: one thin light for each task of the past, with its end as the head.
const base = (n, f) => { const a = new Float32Array(n * 3); for (let k = 0; k < n; k++) a.set(f(k), k * 3); return new THREE.BufferAttribute(a, 3); }, uPx = U.uLight = { value: 1 }, PIN = { ring: [30, 72, 300], spark: [7, 10, 1] };
const FLOW = `attribute vec3 a;attribute vec4 aA,aR;attribute vec2 aT;attribute vec3 aCol,aHead;attribute float aOn;uniform float uT,uIn,uC,uPx,uA;varying vec3 vC;varying float vB;
  float now(){return step(aT.x,uT)*step(uT,aT.y+1.);}float grown(){return clamp((uT-aT.x)/max(aA.w-aT.x,1.),0.,1.);}
  vec3 ring(float s,float ph,float rad){float g=aA.x+(aA.y-aA.x)*grown()*s,w=mix(.13,aR.z,pow(max(sin(3.1416*min(s,mix(1.,.62,now()))),0.),.8))*rad,t=ph+g*6.+uC*.12*now()+sin(g*9.+ph*2.)*.6,r=(aR.x+aR.y)*.5+cos(t)*w*.7;return vec3(sin(g)*r,cos(g)*r,aA.z+sin(t)*w+(1.-uIn)*sin(g*9.)*.9);}
  vec3 spark(float s,float ph,float rad){float g=(aA.x+aA.y)*.5,r=(aR.x+aR.y)*.5+cos(ph)*rad*.09*(1.-s);return vec3(sin(g+sin(ph)*rad*.014*(1.-s))*r,cos(g)*r,s*aR.z);}
  float on(){return (aOn>1.5?2.4:aOn)*step(aT.x,uT)*uA;}`;
const LIGHT = { // [threads, sparks, head] of each kind
  ring: [`vec3 p=ring(a.x,a.y,a.z);float d=mix(1.,step(.42,fract((aA.x+(aA.y-aA.x)*a.x)*9.)),step(.5,aR.w)*step(aR.w,1.5));vB=(.2+.4*pow(fract(a.x*3.-uC*.3*now()+a.y*.7),5.)+now()*.5*pow(a.x,6.))*d;vC=aCol;`,
    `float s=fract(a.x+uC*(.03+.05*fract(a.y*7.))*now());vec3 p=ring(s,a.y,sqrt(fract(a.y*3.7)));vB=.2+a.z*1.1;vC=mix(aCol,vec3(max(aCol.r,max(aCol.g,aCol.b))),.35);float z=.025+.075*pow(a.z,4.);`,
    `float bad=step(1.5,aR.w);vec3 p=ring(mix(1.,.5,bad),0.,0.);vB=max(now()*1.25,bad);vC=aCol;float z=1.3;`],
  spark: [`vec3 p=spark(a.x,a.y,a.z);vB=.12+.6*a.x*a.x;vC=aCol;`, `vec3 p=vec3(0.);vB=0.;vC=aCol;float z=0.;`, `vec3 p=spark(1.,0.,0.);vB=.85+now()*(.6+.4*sin(uC*4.));vC=aHead;float z=.5+now()*.5;`] };
const SHINE = ['varying vec3 vC;varying float vB;void main(){gl_FragColor=vec4(vC*vB,1.);}', 'varying vec3 vC;varying float vB;void main(){float r=length(gl_PointCoord-.5);gl_FragColor=vec4(vC*vB*(1.-smoothstep(.05,.5,r)),1.);}',
  'varying vec3 vC;varying float vB;void main(){float r=length(gl_PointCoord-.5)*2.;gl_FragColor=vec4((mix(vC,vec3(1.),1.-smoothstep(0.,.2,r))*exp(-r*r*22.)*1.5+vC*exp(-r*5.)*.3)*(1.-smoothstep(.6,1.,r))*vB,1.);}'];
export function light(list, kind) {
  const [T, S, D] = PIN[kind], g = new THREE.Group(), c = new THREE.Color(), rgb = (x, b = 1) => { c.set(x).multiplyScalar(b); return [c.r, c.g, c.b]; }, u = { uT: U.uT, uC: U.uC, uPx, uA: { value: 1 }, uIn: { value: 1 } }, each = {};
  const at = (n, s, f) => { const a = new Float32Array(list.length * s); list.forEach((b, k) => a.set(f(b), k * s)); each[n] = new THREE.InstancedBufferAttribute(a, s); };
  at('aA', 4, b => [b.a0, b.a1, b.z || 0, b.end ?? b.t1]); at('aR', 4, b => [b.r0, b.r1, b.h, b.bad ? 2 : b.dash ? 1 : 0]); at('aT', 2, b => [b.t0, b.t1]); at('aCol', 3, b => rgb(b.c, b.b)); at('aHead', 3, b => rgb(b.head || b.c)); at('aOn', 1, () => [1]);
  const bits = [base(T * S * 2, k => [((k >> 1) % S + k % 2) / S, Math.floor(k / 2 / S) * 2.39996, Math.sqrt((Math.floor(k / 2 / S) + .5) / T)]), base(D, () => [Math.random(), Math.random() * 6.283, Math.random()]), base(1, () => [0, 0, 0])];
  bits.forEach((a, k) => { const q = new THREE.InstancedBufferGeometry(); q.setAttribute('a', a); q.setAttribute('position', a); for (const n in each) q.setAttribute(n, each[n]); q.instanceCount = list.length;
    const m = new (k ? THREE.Points : THREE.LineSegments)(q, new THREE.ShaderMaterial({ ...add, uniforms: u, vertexShader: `${FLOW} void main(){${LIGHT[kind][k]}vB*=on();vec4 m=modelViewMatrix*vec4(p,1.);gl_Position=projectionMatrix*m;${k ? 'gl_PointSize=uPx*z/-m.z;' : ''}}`, fragmentShader: SHINE[k] })); m.frustumCulled = false; g.add(m); });
  g.userData = { list, on: each.aOn, u }; return g;
}

// ---------- The memory: a town of light round the brain. One light is one task of the past, and a higher light cost more.
// One slice is one project. One street is one week: the first week is near the brain. A longer street had more tasks.
const IN = 3.7, OUT = 8.6, WEEK = 6048e5;
// The states of a task that ended, with the words for the person. `Trial` is a task of a goal, and it merges with its goal.
export const ENDS = { Done: 'Merged', Stopped: 'Stopped', Listed: 'Tasks in the queue', Trial: 'Complete, not merged' }, over = s => s in ENDS;
export const MEMORY = { IN, OUT };
export function memory(P, works) { // `works` tells if a worker is at work for that task at this moment
  const first = Math.min(...P.map(p => p.runs[0][0])), last = Math.max(...P.map(p => p.runs.at(-1)[0])), d0 = new Date(first); d0.setHours(0, 0, 0, 0); d0.setDate(d0.getDate() - (d0.getDay() + 6) % 7);
  const each = Math.ceil(((last - d0) / WEEK + .01) / 8), rows = Math.floor((last - d0) / WEEK / each) + 1, high = (OUT - IN) / Math.max(rows, 4), street = t => Math.floor((t - d0) / WEEK / each), gap = P.length > 1 ? .1 : 0, least = Math.min(.3, 4 / P.length), wide = TAU - P.length * (gap + least) - .16, inner = k => OUT - (rows - k) * high; let a = -.55, w = .62;
  // The project with the fullest street gets the widest slice, so the blocks fill the circle.
  const need = P.map(p => { const c = {}; p.runs.forEach(r => { const k = street(r[0]); c[k] = (c[k] || 0) + 1 / (inner(k) + high / 2); }); return Math.max(...Object.values(c)); }), sum = need.reduce((s, x) => s + x, 0);
  const slices = P.map((p, i) => { const s = { p, a0: a, a1: a + least + wide * need[i] / sum, streets: {} }; s.mid = (s.a0 + s.a1) / 2; a = s.a1 + gap; p.runs.forEach(run => (s.streets[street(run[0])] ??= []).push(run)); return s; });
  slices.forEach(s => Object.entries(s.streets).forEach(([k, l]) => { w = Math.min(w, (s.a1 - s.a0) * (inner(+k) + high / 2) / l.length); }));
  const all = [], list = []; slices.forEach(s => Object.entries(s.streets).forEach(([k, l]) => { const r0 = inner(+k) + high * .1, r1 = r0 + high * .72, r = (r0 + r1) / 2; l.forEach((run, q) => { const a = s.a0 + (q + .5) * w / r, h = .07 + .17 * Math.sqrt(run[2]), stopped = run[1] === 'Stopped', live = !over(run[1]);
    all.push({ p: s.p, run, h, at: new THREE.Vector3(Math.sin(a) * r, h, -Math.cos(a) * r) }); list.push({ a0: a - w * .43 / r, a1: a + w * .43 / r, r0, r1, z: h / 2, h, t0: -1e9, t1: live && works(run[6]) ? 1e9 : -1e8, c: s.p.hue || '#5fc9ff', b: stopped || live ? .9 : .6, head: stopped ? '#ff2f7d' : run[1] === 'Waiting' ? '#ff6a1c' : live && works(run[6]) ? '#ffffff' : run[1] === 'Done' ? '#8effa8' : '#9fb8d8' }); }); }));
  const g = new THREE.Group(), m = light(list, 'spark'), deco = new THREE.Group(); m.rotation.x = deco.rotation.x = -Math.PI / 2; g.add(m, deco); const weeks = [];
  for (let k = 0; k < rows; k++) { weeks.push([+d0 + k * each * WEEK, inner(k) + high / 2]); slices.forEach(s => deco.add(circle(inner(k) + high * .02, s.p.hue || '#4fd6ff', .22, 0, s.a0, s.a1))); } slices.forEach(s => deco.add(circle(OUT + .12, s.p.hue || '#8fe9ff', .7, 0, s.a0, s.a1)));
  return { g, m, all, slices, weeks, deco, on: m.userData.on, u: m.userData.u, open: 0 };
}
export const circle = (r, c, b, z = 0, a0 = 0, a1 = TAU, seg = 220) => { const p = []; for (let i = 0; i <= seg; i++) { const a = a0 + (a1 - a0) * i / seg; p.push(new THREE.Vector3(Math.sin(a) * r, Math.cos(a) * r, z)); } return new THREE.Line(new THREE.BufferGeometry().setFromPoints(p), new THREE.LineBasicMaterial({ ...add, color: new THREE.Color(c).multiplyScalar(b) })); };
export const strokes = (p, c, b) => new THREE.LineSegments(new THREE.BufferGeometry().setFromPoints(p), new THREE.LineBasicMaterial({ ...add, color: new THREE.Color(c).multiplyScalar(b) }));
export function free(o) { o.traverse(m => { m.geometry?.dispose(); m.material?.dispose(); }); o.removeFromParent(); }

// ---------- The ball of light, on its own WebGPU canvas behind this one. With no WebGPU, the globe of points above stays.
export const mind = { api: null, on: false }; {
  const c = document.querySelector('#brain'), old = [...orb.children], wall = new THREE.Mesh(new THREE.SphereGeometry(1.06, 48, 32), new THREE.MeshBasicMaterial({ colorWrite: false }));
  wall.renderOrder = -1; wall.visible = false; orb.add(wall); // it hides the part of a ring that is behind the brain
  const show = on => { mind.on = on; c.hidden = !on; wall.visible = on; old.forEach(o => { o.visible = !on; }); scene.background.set(on ? '#000' : '#02070c'); };
  if (navigator.gpu) { show(true); mind.api = start(c); mind.api.lost = () => show(false); }
}
