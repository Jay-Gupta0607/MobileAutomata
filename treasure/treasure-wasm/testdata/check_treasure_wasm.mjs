// Checks the treasure hunt WebAssembly build the way the page calls it (alloc / run / free_result / dealloc), and
// that docs/treasure/index.html (what GitHub Pages serves) embeds this very build.
//   node treasure/treasure-wasm/testdata/check_treasure_wasm.mjs        (after `sh build.sh`)
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..');
const bytes = readFileSync(join(root, 'treasure', 'site', 'treasure.wasm'));
const { instance } = await WebAssembly.instantiate(bytes, {});
const ex = instance.exports, enc = new TextEncoder(), dec = new TextDecoder();
const call = (t) => { const b = enc.encode(t); const p = ex.alloc(b.length); new Uint8Array(ex.memory.buffer, p, b.length).set(b); const o = ex.run(p, b.length); const n = new DataView(ex.memory.buffer).getUint32(o, true); const s = dec.decode(new Uint8Array(ex.memory.buffer, o + 4, n)); ex.free_result(o); ex.dealloc(p, b.length); return JSON.parse(s); };

let bad = 0;
const check = (ok, what) => { if (!ok) { bad++; console.log('FAIL  ' + what); } };
const cat = call('cmd catalog');
check(cat.graphs.length === 7 && cat.sequences.length === 3, 'catalog');
// every family with every sequence ends on the treasure
for (const g of cat.graphs) for (const s of cat.sequences) {
  const b = call(`cmd build\ngraph ${g.key}\nedges 0-1,1-2,2-3,3-0,2-4\nsequence ${s.key}\nsvg 0`);
  check(b.status === 'ok' && b.graph.n > 0, `build ${g.key}: ${JSON.stringify(b).slice(0, 120)}`);
  const r = call('cmd run');
  check(r.status === 'ok' && r.svg.startsWith('<svg') && r.state.found && r.state.cur === r.state.treasure, `run ${g.key} ${s.key}`);
}
// the simple example reproduces the atlas figure: 13 moves, found in phase N = 8 (1 + 2 + 4 + 6 moves)
call('cmd build\ngraph example\nsvg 0');
const ex13 = call('cmd run\nsvg 0');
check(ex13.state.moves === 13 && ex13.state.foundPhase === 8 && ex13.state.phases.map((p) => p.moves).join() === '1,2,4,6', `example: ${JSON.stringify(ex13.state).slice(0, 160)}`);
// the user's 32-vertex graph in the workbench's import format, ports in list order
const user = '32 0 0-1,0-2,2-3,0-4,2-5,3-6,0-7,5-8,0-9,6-10,9-11,6-12,12-13,4-14,6-15,15-16,0-17,2-18,11-19,18-20,4-21,17-22,4-23,6-24,16-25,3-26,16-27,18-28,17-29,15-30,19-31,3-4,6-20,5-31,1-6,11-20,13-30,9-30,5-24,6-19,9-29,22-28,9-15';
const u = call(`cmd build\ngraph custom\nedges ${user}\nsequence n3\nsvg 0`);
check(u.status === 'ok' && u.graph.n === 32 && u.graph.m === 43 && u.state.d === 4, 'the 32-vertex import');
check(call('cmd run\nsvg 0').state.found, 'the 32-vertex import is solved');
// refusals
for (const e of ['5 0 0-1,1-2,3-4', '3 0 0-1,1-1', '3 3 0-1,1-2', '0.0-1.0,1-2']) check(call(`cmd build\ngraph custom\nedges ${e}`).status === 'error', `refuses ${e}`);
check(call('cmd place\ntreasure 99').status === 'error', 'a treasure outside the graph is refused');

const b64 = bytes.toString('base64');
const docs = readFileSync(join(root, 'docs', 'treasure', 'index.html'), 'utf8');
check(docs.includes(`const WASM_B64 = "${b64}";`), 'docs/treasure/index.html embeds treasure/site/treasure.wasm (run sh build.sh)');
console.log(bad ? `${bad} failures` : 'treasure wasm ok (catalog, every family and sequence, the example, an import, refusals, docs/treasure embeds this build)');
process.exitCode = bad ? 1 : 0; // not process.exit(): it can cut off piped output (and trips a libuv assertion on Windows)
