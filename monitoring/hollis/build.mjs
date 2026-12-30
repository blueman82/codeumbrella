// Puts the page, its code and three.js into the one file hollis.html. Run: npm ci && npm run build
import { build } from 'esbuild';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
// The build itself says nothing if a file uses a function of a different file with no import. The page would stop there.
const src = readdirSync(import.meta.dirname + '/src').filter((f) => /^\w.*\.js$/.test(f)).map((f) => [f, readFileSync(import.meta.dirname + '/src/' + f, 'utf8')]);
const given = src.flatMap(([f, t]) => [...t.matchAll(/^export (?:async )?(?:function|const|let|class) (\w+)/gm)].map((m) => [f, m[1]]));
for (const [f, t] of src) for (const [from, name] of given) if (f !== from) { const uses = [...t.matchAll(new RegExp(`(?<![\\w$'"\`-]|(?<!\\.\\.)\\.)${name}\\b(\\((?![^)]*\\) \\{))?`, 'g'))]; if (uses.length && uses.every((m) => m[1])) throw new Error(`src/${f} uses ${name} of src/${from} with no import`); }
const out = await build({ entryPoints: ['src/main.js'], bundle: true, minify: true, format: 'esm', target: 'es2022', write: false, legalComments: 'inline', loader: { '.glb': 'base64' }, absWorkingDir: import.meta.dirname });
const js = out.outputFiles[0].text.replaceAll('</script', '<\\/script');
// The test of this folder reads this mark. It fails if the page is older than its sources.
const mark = createHash('sha256'); for (const f of readdirSync(import.meta.dirname + '/src').filter((f) => !f.startsWith('.')).sort()) mark.update(readFileSync(import.meta.dirname + '/src/' + f));
writeFileSync(import.meta.dirname + '/hollis.html', readFileSync(import.meta.dirname + '/src/index.html', 'utf8').replace('/*APP*/', () => js) + `<!-- sources ${mark.digest('hex')} -->\n`);
console.log('hollis.html:', Math.round(js.length / 1024), 'KB');
