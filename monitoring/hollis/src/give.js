// The files that the person gives to Hollis: drop, paste or choose them. The page reads each file here, and makes pictures or text from it.
// Only these parts go out, and only with the question. The file itself stays in the browser, but a PDF goes as it is.
import { call, wav } from './voice.js';

const MOST = 5, LETTERS = 100_000, SECRET = /^\.(env|netrc|npmrc|pypirc|pgpass|htpasswd|git-credentials)|id_(rsa|dsa|ecdsa|ed25519)|\.(env|pem|key|p8|p12|pfx|jks|keystore|kdbx|ovpn|tfvars|tfstate(\.backup)?|keychain(-db)?)$|(credential|secret|service.?account|access.?key)(?!.*\.(jpe?g|png|gif|webp|svg|hei[cf]|pdf|docx|xlsx|pptx|mp4|m4v|mov|webm|mp3|m4a|wav)$)/i, clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
const b64 = blob => new Promise((good, bad) => { const r = new FileReader(); r.onload = () => good(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = bad; r.readAsDataURL(blob); });
const event = (e, name, ms, start) => new Promise((good, bad) => { const late = setTimeout(() => end(bad), ms), end = f => { clearTimeout(late); e.removeEventListener(name, yes); e.removeEventListener('error', no); f(); }, yes = () => end(good), no = () => end(bad); e.addEventListener(name, yes); e.addEventListener('error', no); start?.(); });
// A part of a picture, on a white ground. It has no data of the camera, for example no place.
function draw(src, x, y, w, h, long, grow) { const k = grow ? long / Math.max(w, h) : Math.min(1, long / Math.max(w, h)), c = document.createElement('canvas'), g = c.getContext('2d'); c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k)); g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(src, x, y, w, h, 0, 0, c.width, c.height); const d = c.toDataURL('image/jpeg', .85); c.width = c.height = 0; if (d.length < 100) throw 0; return d.slice(d.indexOf(',') + 1); }
const image = data => ({ type: 'image', data }), text = data => ({ type: 'text', data });

async function picture(file, tell, blob = file, again = true) {
  const i = new Image(), url = URL.createObjectURL(blob);
  try {
    await event(i, 'load', 20000, () => { i.src = url; }); const w = i.naturalWidth || 1000, h = i.naturalHeight || 1000, svg = /svg/.test(blob.type), long = Math.max(w, h), short = Math.min(w, h);
    // A long screenshot goes as more than one picture, so that its text stays large.
    const n = long / short > 2.5 ? Math.min(8, Math.ceil(long / short / 1.5)) : 1, at = k => w > h ? [k * w / n, 0, w / n, h] : [0, k * h / n, w, h / n];
    return Array.from({ length: n }, (_, k) => image(draw(i, ...at(k), 2000, svg)));
  } catch (e) {
    if (!again || !/\.hei[cf]$/i.test(file.name) && !/hei[cf]/.test(file.type)) throw e; // Chrome cannot open the photos of an iPhone, but the Mac can
    tell('One moment'); const p = await call('heic', { method: 'POST', headers: { 'Content-Type': 'image/heic' }, body: await file.arrayBuffer() }); if (!p.ok) throw e; return picture(file, tell, await p.blob(), false);
  } finally { URL.revokeObjectURL(url); }
}

async function video(file, tell) {
  const v = document.createElement('video'), url = URL.createObjectURL(file), out = [], end = Date.now() + 30000; v.muted = v.playsInline = true; v.preload = 'auto';
  try {
    await event(v, 'loadedmetadata', 10000, () => { v.src = url; }); await v.play().then(() => v.pause()).catch(() => { });
    if (v.duration === Infinity) { await event(v, 'durationchange', 8000, () => { v.currentTime = 1e101; }).catch(() => { }); } if (!v.videoWidth || !(v.duration > 0) || v.duration === Infinity) throw 0;
    const n = Math.max(1, Math.min(12, Math.ceil(v.duration / 2)));
    for (let k = 0; k < n && Date.now() < end; k++) { tell(`Reading ${k + 1} of ${n}`); const t = v.duration * (k + .5) / n; await event(v, 'seeked', 8000, () => { v.currentTime = t; }); out.push(text(`The video at ${clock(t)}:`), image(draw(v, 0, 0, v.videoWidth, v.videoHeight, 768))); }
    out.unshift(text(`A video of ${clock(v.duration)}. These are ${out.length / 2} pictures from it.`)); return [...out, ...await sound(file, tell, v.duration)];
  } finally { v.removeAttribute('src'); v.load(); URL.revokeObjectURL(url); }
}

// The ears on this computer change the sound into words.
async function sound(file, tell, long = 0) {
  if (file.size > 2e8 || long > 600) return [text('The sound is not here, because the file is too long.')]; let a; try { a = await new OfflineAudioContext(1, 1, 16000).decodeAudioData(await file.arrayBuffer()); } catch { return [text('It has no sound that I can read.')]; }
  if (a.duration > 600) return [text('The sound is not here, because it is longer than 10 minutes.')]; const all = new Float32Array(a.length), n = Math.ceil(a.duration / 30), out = []; for (let c = 0; c < a.numberOfChannels; c++) a.getChannelData(c).forEach((x, k) => { all[k] += x / a.numberOfChannels; });
  for (let k = 0; k < n; k++) { tell(`Listening ${k + 1} of ${n}`); const x = all.subarray(k * 480000, (k + 1) * 480000); if (x.length < 4800 || !x.some(y => Math.abs(y) > .01)) continue; const p = await call('listen', { method: 'POST', headers: { 'Content-Type': 'audio/wav' }, body: wav(x) }); if (!p.ok) return [...out, text('My ears could not read all of the sound.')]; const said = (await p.json()).text.trim(); if (said) out.push(text(`The words from ${clock(k * 30)}: ${said}`)); }
  return out.length ? out : [text('I hear no words in the sound.')];
}

// Word, Excel and PowerPoint files are ZIP files with XML text in them.
async function office(file) {
  const b = await file.arrayBuffer(), d = new DataView(b), u = new TextDecoder(), at = new Map(); let e = b.byteLength - 22, room = 2e7; while (e >= 0 && d.getUint32(e, true) !== 0x06054b50) e--; if (e < 0) throw 0;
  for (let k = d.getUint16(e + 10, true), p = d.getUint32(e + 16, true); k--;) { const n = d.getUint16(p + 28, true); at.set(u.decode(new Uint8Array(b, p + 46, n)), [d.getUint16(p + 10, true), d.getUint32(p + 20, true), d.getUint32(p + 42, true)]); p += 46 + n + d.getUint16(p + 30, true) + d.getUint16(p + 32, true); }
  const xml = async name => {
    if (!at.has(name)) return null; const [how, size, p] = at.get(name), data = new Blob([new Uint8Array(b, p + 30 + d.getUint16(p + 26, true) + d.getUint16(p + 28, true), size)]).stream(), r = (how ? data.pipeThrough(new DecompressionStream('deflate-raw')) : data).getReader(), out = [];
    for (; ;) { const { done, value } = await r.read(); if (done) break; if ((room -= value.length) < 0) { r.cancel(); throw 0; } out.push(value); } return new DOMParser().parseFromString(await new Blob(out).text(), 'text/xml');
  };
  const tags = (x, t) => [...x?.getElementsByTagNameNS('*', t) || []], words = (x, t = 't') => tags(x, '*').map(y => y.localName === t ? y.textContent : /^(tab|br|cr|p)$/.test(y.localName) ? ' ' : '').join('').trim(), number = s => +/(\d+)\.xml$/.exec(s)[1], inside = (x, t) => { while ((x = x.parentNode)) if (x.localName === t) return true; };
  if (at.has('word/document.xml')) return tags(await xml('word/document.xml'), 'body').flatMap(y => tags(y, '*')).filter(x => x.localName === 'tr' || x.localName === 'p' && !inside(x, 'tr')).map(x => x.localName === 'p' ? words(x) : tags(x, 'tc').map(c => words(c)).join(' | ')).join('\n');
  if (at.has('ppt/presentation.xml')) { const out = []; for (const n of [...at.keys()].filter(n => /^ppt\/slides\/slide\d+\.xml$/.test(n)).sort((x, y) => number(x) - number(y))) out.push(`Slide ${number(n)}`, ...tags(await xml(n), 'p').map(p => words(p)), ''); return out.join('\n'); }
  if (!at.has('xl/workbook.xml')) throw 0;
  const all = tags(await xml('xl/sharedStrings.xml'), 'si').map(s => words(s)), to = new Map(tags(await xml('xl/_rels/workbook.xml.rels'), 'Relationship').map(r => [r.getAttribute('Id'), r.getAttribute('Target').replace(/^\/xl\//, '')])), out = [];
  // A date in Excel is a number of days. Only the style of its cell tells that it is a date.
  const style = await xml('xl/styles.xml'), own = new Map(tags(style, 'numFmt').map(f => [f.getAttribute('numFmtId'), /[ymdhs]/i.test(f.getAttribute('formatCode').replace(/"[^"]*"|\[[^\]]*\]|\\./g, ''))])), dates = tags(tags(style, 'cellXfs')[0], 'xf').map(f => { const n = f.getAttribute('numFmtId'); return own.get(n) ?? (n >= 14 && n <= 22 || n >= 45 && n <= 47); });
  const value = (c, v = words(c, 'v')) => { if (!v || c.getAttribute('t') || !dates[+c.getAttribute('s')] || !(v >= 0 && v < 2958466)) return v; const day = new Date(Math.round((v - 25569) * 86400) * 1000).toISOString(); return v < 1 ? day.slice(11, 16) : day.slice(0, 16).replace('T00:00', '').replace('T', ' '); };
  for (const s of tags(await xml('xl/workbook.xml'), 'sheet')) { const id = [...s.attributes].find(a => a.localName === 'id' && a.prefix)?.value, x = await xml('xl/' + to.get(id)); out.push(`Sheet ${s.getAttribute('name')}`, ...tags(x, 'row').map(r => tags(r, 'c').map(c => `${c.getAttribute('r')}: ${c.getAttribute('t') === 's' ? all[+words(c, 'v')] ?? '' : c.getAttribute('t') === 'inlineStr' ? words(c) : value(c)}`).filter(c => !c.endsWith(': ')).join(' | ')), ''); }
  return out.join('\n');
}

async function letters(file) {
  const b = new Uint8Array(await file.slice(0, 1e6).arrayBuffer()), mark = b[0] === 0xff && b[1] === 0xfe ? 'utf-16le' : b[0] === 0xfe && b[1] === 0xff ? 'utf-16be' : ''; if (!mark && b.includes(0)) throw 0;
  if (mark) return new TextDecoder(mark).decode(b); try { return new TextDecoder('utf-8', { fatal: true }).decode(b, { stream: file.size > b.length }); } catch { return new TextDecoder('windows-1252').decode(b); }
}
const cut = (t, whole) => [text(t.slice(0, LETTERS)), ...(whole && t.length <= LETTERS ? [] : [text('The file is longer. Only its first part is here.')])];

async function read(file, tell) {
  const { name, type } = file; if (SECRET.test(name)) throw 'It can hold a key'; const first = new Uint8Array(await file.slice(0, 5).arrayBuffer()), sign = String.fromCharCode(...first); if (!file.size) throw 'This file is empty';
  if (sign === '%PDF-') { if (file.size > 1e7) throw 'This PDF is larger than 10 MB'; return [{ type: 'document', data: await b64(file) }]; }
  if (/^image\//.test(type) || /\.hei[cf]$/i.test(name)) return picture(file, tell); if (/^video\//.test(type) || /\.(mov|mp4|m4v|webm)$/i.test(name)) return video(file, tell); if (/^audio\//.test(type)) return [text('A sound file.'), ...await sound(file, tell)];
  if (sign.startsWith('PK')) return cut((await office(file)).trim() || 'It has no text.', true); return cut(await letters(file), file.size <= 1e6);
}

export function gifts({ el, button, box, still, changed, away }) {
  const row = el('div', 'gifts'), note = el('p', 'gnote', 'These go to Claude when you send.'), told = el('p', 'gsaid'), has = el('div', 'ghas'), over = el('div', 'gdrop', 'Drop to add'); let list = [], sent = [], held = [];
  told.setAttribute('role', 'status'); over.setAttribute('aria-hidden', 'true'); box.append(told, note, row, has); document.body.append(over);
  const good = () => list.filter(g => !g.bad), fresh = () => { row.hidden = !list.length; note.hidden = !list.some(g => !g.bad); changed(list.length); };
  function add(files) {
    files = [...files]; if (!files.length) return; told.textContent = good().length + files.length > MOST ? `I can look at ${MOST} files at one time.` : `${files.length === 1 ? '1 file' : files.length + ' files'} added.`; told.classList.toggle('seen', good().length + files.length > MOST);
    for (const file of files.slice(0, MOST - good().length)) {
      const g = { name: file.name || 'picture', card: el('div', 'gift') }, show = el('span', 'gpic', (/\.(\w{1,5})$/.exec(g.name)?.[1] || 'file').toUpperCase()), state = el('small', '', 'Reading');
      const x = button('', () => { const k = list.indexOf(g); list.splice(k, 1); g.card.remove(); told.classList.remove('seen'); fresh(); (list[k]?.card.querySelector('button') || document.querySelector('#q')).focus(); }, 'gx'); x.setAttribute('aria-label', `Remove ${g.name}`); x.title = 'Remove';
      const what = el('span', 'gname', g.name); what.append(state); g.card.append(show, what, x); row.append(g.card); list.push(g);
      g.done = read(file, t => { state.textContent = t; }).then(parts => { if ([...good(), { parts }].reduce((n, x) => (x.parts || []).reduce((m, p) => m + p.data.length, n), 0) > 3e7) throw 'Too large with the other files'; g.parts = parts; state.textContent = parts.some(p => p.data.startsWith?.('The file is longer')) ? 'Only the first part' : 'Ready'; const p = parts.find(p => p.type === 'image'); if (p) { const i = new Image(); i.alt = ''; i.src = 'data:image/jpeg;base64,' + p.data; show.replaceChildren(i); } })
        .catch(e => { if (!list.includes(g)) return; g.bad = true; g.card.classList.add('bad'); state.textContent = typeof e === 'string' ? e : 'I cannot open this type'; told.textContent = `${g.name}: ${state.textContent}. It does not go to Claude.`; told.classList.add('seen'); row.prepend(g.card); row.scrollLeft = 0; fresh(); });
    }
    fresh();
  }
  const isFile = e => [...e.dataTransfer?.types || []].includes('Files'); let deep = 0; const lift = on => over.classList.toggle('on', on);
  // Without this, the browser opens a dropped file in the place of the page.
  addEventListener('dragenter', e => { if (isFile(e)) { e.preventDefault(); deep++; lift(!away()); } }); addEventListener('dragleave', e => { if (isFile(e) && --deep <= 0) { deep = 0; lift(false); } }); addEventListener('dragover', e => { if (isFile(e)) { e.preventDefault(); e.dataTransfer.dropEffect = away() ? 'none' : 'copy'; } });
  addEventListener('drop', e => { if (!isFile(e)) return; e.preventDefault(); deep = 0; lift(false); if (!away()) { document.dispatchEvent(new Event('gift')); add(e.dataTransfer.files); } });
  // Word and Excel put a picture of the copied text next to the text. Then the text is what the person wants.
  addEventListener('paste', e => { const kinds = e.clipboardData?.types || []; if (e.clipboardData?.files.length && !away() && !(kinds.includes('text/plain') && kinds.includes('text/html'))) { e.preventDefault(); document.dispatchEvent(new Event('gift')); add(e.clipboardData.files); } });
  fresh(); has.hidden = true;
  return {
    add, get n() { return good().length; },
    // The parts of all files. It waits until each one is read. A file that did not open does not go.
    async take() { sent = [...list]; held = []; await Promise.all(sent.map(g => g.done)); return sent.filter(g => !g.bad && list.includes(g)).map(g => ({ name: g.name, parts: g.parts })); },
    // Hollis has them now: the cards go into the ball.
    fly(x, y) { sent = sent.filter(g => list.includes(g)); sent.forEach((g, k) => { const c = g.card, r = c.getBoundingClientRect(); if (still || g.bad) return c.remove(); Object.assign(c.style, { position: 'fixed', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', zIndex: 9 }); document.body.append(c); c.animate([{ transform: 'none', opacity: 1 }, { transform: `translate(${x - r.left - r.width / 2}px,${y - r.top - r.height / 2}px) scale(.08) rotate(${k % 2 ? 14 : -14}deg)`, opacity: .2 }], { duration: 760, delay: k * 90, easing: 'cubic-bezier(.5,0,.8,.4)', fill: 'both' }).onfinish = () => c.remove(); }); held = sent.filter(g => !g.bad); list = list.filter(g => !sent.includes(g)); told.classList.remove('seen'); fresh(); },
    // The answer did not come: the cards are here again.
    back() { list = [...held, ...list]; held.forEach(g => { g.card.getAnimations().forEach(a => { a.onfinish = null; a.cancel(); }); g.card.removeAttribute('style'); row.append(g.card); }); held = []; fresh(); },
    holds(names, put) { const t = names.length ? names.length === 1 ? `Hollis has ${names[0]}` : `Hollis has ${names.length} files` : ''; if (has.dataset.t === t) return; has.dataset.t = t; has.hidden = !t; has.replaceChildren(el('span', '', t), button('Forget the files', put, 'link')); has.title = names.join('\n'); },
  };
}
