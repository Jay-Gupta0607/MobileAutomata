// Checks the DMA WebAssembly build the way the page calls it (alloc / run / free_result / dealloc), and that
// docs/dma/index.html (what GitHub Pages serves) embeds this very build.
//   node dma/dma-wasm/testdata/check_dma_wasm.mjs        (after `sh build.sh`)
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const bytes = readFileSync(join(root, 'dma', 'site', 'dma.wasm'));
const { instance } = await WebAssembly.instantiate(bytes, {});
const ex = instance.exports, enc = new TextEncoder(), dec = new TextDecoder();
const call = (t) => { const b = enc.encode(t); const p = ex.alloc(b.length); new Uint8Array(ex.memory.buffer, p, b.length).set(b); const o = ex.run(p, b.length); const n = new DataView(ex.memory.buffer).getUint32(o, true); const s = dec.decode(new Uint8Array(ex.memory.buffer, o + 4, n)); ex.free_result(o); ex.dealloc(p, b.length); return JSON.parse(s); };

let bad = 0;
const check = (ok, what) => { if (!ok) { bad++; console.log('FAIL  ' + what); } };
const cat = call('cmd catalog');
check(cat.graphs.length === 8 && cat.strategies.length === 4 && cat.terminations.length === 4, 'catalog');
for (const g of cat.graphs) {
  const b = call(`cmd build\ngraph ${g.key}\nedges 0-1,1-2,2-0\nbudget inf\nsvg 0`);
  check(b.status === 'ok' && b.graph.n > 0, `build ${g.key}: ${JSON.stringify(b).slice(0, 120)}`);
  const r = call('cmd run\nmax 20000');
  check(r.status === 'ok' && r.svg.startsWith('<svg') && r.state.steps > 0, `run ${g.key}`);
}
// a ring with infinitely many pebbles: every vertex pebbled, then the run halts
const ring = call('cmd build\ngraph cycle\ngraph.n 8\nstrategy basicPebble\nbudget inf\ntermination all-pebbled\nsvg 0');
check(ring.status === 'ok', 'ring');
const end = call('cmd run\nmax 1000\nsvg 0');
check(end.state.halt === 'All nodes pebbled' && end.state.placed === 8, `ring halts all pebbled: ${JSON.stringify(end.state)}`);
check(call('cmd phi\nset 9 9 e drop 0').status === 'error', 'a port above the degree is refused');
check(call('cmd build\ngraph ladder').graph.warnings.length === 2, 'the ladder reports its port numbering');

const b64 = bytes.toString('base64');
const docs = readFileSync(join(root, 'docs', 'dma', 'index.html'), 'utf8');
check(docs.includes(`const WASM_B64 = "${b64}";`), 'docs/dma/index.html embeds dma/site/dma.wasm (run sh build.sh)');
console.log(bad ? `${bad} failures` : 'dma wasm ok (catalog, every family, the run, docs/dma embeds this build)');
process.exit(bad ? 1 : 0);
