// Puts the page, its code and three.js into the one file hollis.html. Run: npm ci && npm run build
import { build } from 'esbuild';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
const out = await build({ entryPoints: ['src/main.js'], bundle: true, minify: true, format: 'esm', target: 'es2022', write: false, legalComments: 'inline', loader: { '.glb': 'base64' }, absWorkingDir: import.meta.dirname });
const js = out.outputFiles[0].text.replaceAll('</script', '<\\/script');
// The test of this folder reads this mark. It fails if the page is older than its sources.
const mark = createHash('sha256'); for (const f of readdirSync(import.meta.dirname + '/src').filter((f) => !f.startsWith('.')).sort()) mark.update(readFileSync(import.meta.dirname + '/src/' + f));
writeFileSync(import.meta.dirname + '/hollis.html', readFileSync(import.meta.dirname + '/src/index.html', 'utf8').replace('/*APP*/', () => js) + `<!-- sources ${mark.digest('hex')} -->\n`);
console.log('hollis.html:', Math.round(js.length / 1024), 'KB');
