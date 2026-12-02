// Native CLI <-> WebAssembly parity for the Mobility Matters modes.
//
// The three command-line tools (explore, dma_cli, treasure_cli) call the same `handle` as the WebAssembly builds
// (workbench/site/game.wasm, dma/site/dma.wasm, treasure/site/treasure.wasm).  This check sends the same request
// to both and requires byte-for-byte identical answers, over the modes added for the Mobility Matters pages:
//
//   workbench  two agents, synchronous and asynchronous; crash and Byzantine faults; directed graphs; whiteboards
//   dma        several agents; 1-interval and explicit temporal edges; directed edges; the SVG picture
//   treasure   graph treasure that appears late and moves; standalone geometric search on the line and the plane
//              (speeds, f2f / sr / range / wireless, crash / byzantine, delayed and moving treasure, every refusal)
//
// Every scenario also states what its answer must contain, so a request the engine refuses cannot pass as parity.
//
//   node scripts/parity-check.mjs         (after `sh build.sh`; the tools are read from $CARGO_TARGET_DIR/release,
//                                          else target/release, or from $PARITY_BIN_DIR)
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const binDir = process.env.PARITY_BIN_DIR ?? join(process.env.CARGO_TARGET_DIR ?? join(root, "target"), "release");
const exe = (name) => {
  const path = join(binDir, name);
  if (!existsSync(path)) { console.error(`parity: ${path} is missing (cargo build --release --bins, or set PARITY_BIN_DIR)`); process.exit(2); }
  return path;
};

// ---- the WebAssembly side: the page's calling convention (alloc / run / free_result / dealloc).
// Every call of the returned factory is a fresh instance, i.e. a fresh session, as a fresh native process is.
async function instantiate(file) {
  const wasm = await WebAssembly.compile(readFileSync(join(root, file)));
  const enc = new TextEncoder(), dec = new TextDecoder();
  return async () => {
    const x = (await WebAssembly.instantiate(wasm, {})).exports;
    return (text) => {
      const b = enc.encode(text);
      const p = x.alloc(b.length);
      new Uint8Array(x.memory.buffer, p, b.length).set(b);
      const o = x.run(p, b.length);
      const n = new DataView(x.memory.buffer).getUint32(o, true);
      const s = dec.decode(new Uint8Array(x.memory.buffer, o + 4, n));
      x.free_result(o);
      x.dealloc(p, b.length);
      return s;
    };
  };
}

let bad = 0, compared = 0;
const perSuite = {};
const fail = (suite, name, why) => { bad++; console.log(`FAIL  ${suite}: ${name}\n      ${why}`); };
const count = (suite) => { compared++; perSuite[suite] = (perSuite[suite] ?? 0) + 1; };
const clip = (s) => (s.length > 220 ? s.slice(0, 220) + "..." : s);
const describeDiff = (a, b) => {
  let i = 0;
  while (i < a.length && i < b.length && a[i] === b[i]) i++;
  return `first difference at byte ${i}: native ...${clip(a.slice(Math.max(0, i - 30), i + 80))} | wasm ...${clip(b.slice(Math.max(0, i - 30), i + 80))}`;
};

// ---- workbench: `explore --request-file`, one stateless request per file
const workbenchWasm = await instantiate("workbench/site/game.wasm");
const explore = exe("explore");
const tmp = mkdtempSync(join(tmpdir(), "ma-parity-"));
async function workbench(name, request, mustContain) {
  const file = join(tmp, "req.txt");
  writeFileSync(file, request);
  // the tool's exit status says explores / fails / ...; only the answer on stdout is compared
  const run = spawnSync(explore, ["--request-file", file], { encoding: "utf8", maxBuffer: 1 << 28 });
  const native = run.stdout.replace(/\n$/, "");
  const wasm = (await workbenchWasm())(request);
  count("workbench");
  if (native !== wasm) return fail("workbench", name, describeDiff(native, wasm));
  for (const s of mustContain) if (!native.includes(s)) return fail("workbench", name, `answer lacks ${s}: ${clip(native)}`);
}

// ---- dma and treasure: `---`-separated blocks on stdin, one JSON answer per line; svg 0 unless the block says otherwise
function lineProtocol(suite, wasmFile, cli) {
  const loader = instantiate(wasmFile);
  const bin = exe(cli);
  return async (name, blocks, mustContain = []) => {
    const run = spawnSync(bin, [], { input: blocks.join("\n---\n"), encoding: "utf8", maxBuffer: 1 << 28 });
    if (run.status !== 0) return fail(suite, name, `${cli} exited ${run.status}: ${run.stderr}`);
    const native = run.stdout.replace(/\n$/, "").split("\n");
    if (native.length !== blocks.length) return fail(suite, name, `${native.length} answers for ${blocks.length} blocks`);
    const session = await (await loader)();
    for (let i = 0; i < blocks.length; i++) {
      count(suite);
      const text = blocks[i].trim();
      const request = text.split("\n").some((l) => l.trim().startsWith("svg ")) ? text : `${text}\nsvg 0`;
      const w = session(request);
      if (native[i] !== w) return fail(suite, `${name} [block ${i}]`, describeDiff(native[i], w));
    }
    const all = native.join("\n");
    for (const s of mustContain) if (!all.includes(s)) fail(suite, name, `answers lack ${s}: ${clip(all)}`);
  };
}
const dma = lineProtocol("dma", "dma/site/dma.wasm", "dma_cli");
const treasure = lineProtocol("treasure", "treasure/site/treasure.wasm", "treasure_cli");

// ============================================================ workbench
const DIAMOND = "4 2 0-1,0-2,0-3,1-2,1-3";
const PATH3 = "3 0 0-1,1-2";
const two = (rule, k, extra = "", cmd = "exact", graph = DIAMOND) => `cmd ${cmd}\nagents 2\nk ${k}\ngraph ${graph}\ndefault ${rule}\n${extra}`;
const wbCases = [
  ["two agents, synchronous, a2c4 (communicating)", two("a2c4", 4, "timing sync\n"), ['"agents":2', '"timing":"sync"', '"status":"explores"']],
  ["two agents, asynchronous, a2c4", two("a2c4", 4, "timing async\n"), ['"timing":"async"', '"status":"explores"']],
  ["two agents, synchronous, a2c5", two("a2c5", 5, "timing sync\n"), ['"timing":"sync"']],
  ["two agents, asynchronous, a2c5", two("a2c5", 5, "timing async\n"), ['"timing":"async"']],
  ["two agents, asynchronous, a2c4n (no communication)", two("a2c4n", 4, "timing async\n"), ['"agents":2']],
  ["two agents, synchronous, a2c4n play", two("a2c4n", 4, "timing sync\nprefer 1 2 0 3\n", "play"), ['"agents":2']],
  ["two agents, async, play with a preference", two("a2c5", 5, "timing async\nprefer 2 1 0\n", "play", PATH3), ['"agents":2']],
  ["crash of agent 0 at step 0, exact", two("a2c5", 5, "timing sync\nfaults crash:0:0\n"), ['"type":"crash"', '"agent":0']],
  ["crash of agent 1 at step 3, async play", two("a2c5", 5, "timing async\nfaults crash:1:3\n", "play"), ['"type":"crash"', '"agent":1']],
  ["crash on a one-vertex graph", "cmd exact\nagents 2\ndefault a2c5\ngraph 1 0\nfaults crash:0:0\n", ['"type":"crash"']],
  ["Byzantine agent 0 (seed 7), async play", two("a2c5", 5, "timing async\nfaults byzantine:0:7\nbudget 12\n", "play"), ['"byzantine"']],
  ["Byzantine agent 1 (seed 3), sync exact", two("a2c5", 5, "timing sync\nfaults byzantine:1:3\n"), ['"byzantine"']],
  ["Byzantine agent, a2c4 async play", two("a2c4", 4, "timing async\nfaults byzantine:1:42\nbudget 40\n", "play"), ['"byzantine"']],
  ["refused fault: agent 2", two("a2c5", 5, "faults crash:2:0\n"), ['"status":"error"']],
  ["refused timing", two("a2c5", 5, "timing sometimes\n"), ['"status":"error"']],
  ["directed one-way path, play", "cmd play\ndirected 1\ngraph 3 1 0->1,1->2\ndefault chasewhite\n", ['"directed":true']],
  ["directed one-way path, exact", "cmd exact\ndirected 1\nk 5\ngraph 3 0 0->1,1->2\ndefault sigma\n", ['"directed":true']],
  ["directed with a mix of one-way and two-way edges", "cmd play\ndirected 1\ngraph 4 0 0->1,1-2,2->3,3->0\ndefault chasewhite\nbudget 400\n", ['"directed":true']],
  ["directed walks", "cmd walks\ndirected 1\ngraph 4 0 0->1,1->2,2->3,3->0\ndefault chasewhite\nwalks 8\nbudget 200\n", ['"directed":true']],
  ["the same graph undirected", "cmd play\ndirected 0\ngraph 3 1 0-1,1-2\ndefault chasewhite\n", ['"status"']],
  ["two agents on a directed cycle", two("a2c5", 5, "directed 1\ntiming sync\n", "exact", "3 0 0->1,1->2,2->0"), ['"agents":2']],
  ["refused directed value", "cmd play\ndirected maybe\ngraph 3 1 0-1,1-2\ndefault chasewhite\n", ['"status":"error"']],
  ["whiteboard, one agent, play", "cmd play\nwhiteboard 2\ngraph 3 0 0-1,1-2\ndefault chasewhite\nbudget 30\n", ['"whiteboard":{"bits":2']],
  ["whiteboard, one agent, exact", "cmd exact\nwhiteboard 1\nk 6\ngraph 3 0 0-1,1-2\ndefault agen6\n", ['"whiteboard":{"bits":1']],
  ["whiteboard, sixteen bits", "cmd play\nwhiteboard 16\ngraph 3 0 0-1,1-2\ndefault chasewhite\nbudget 20\n", ['"bits":16']],
  ["whiteboard, two agents", two("a2c5", 5, "timing sync\nwhiteboard 2\n"), ['"agents":2']],
  ["whiteboard with an initial board", "cmd play\nwhiteboard 3\nwb 1 2 3\ngraph 3 0 0-1,1-2\ndefault chasewhite\nbudget 20\n", ['"whiteboard"']],
  ["refused whiteboard (17 bits)", "cmd play\nwhiteboard 17\ngraph 3 0 0-1,1-2\ndefault chasewhite\n", ['"status":"error"']],
  ["directed, whiteboard and a crash together", two("a2c5", 5, "directed 1\ntiming async\nwhiteboard 1\nfaults crash:0:2\n", "play", "3 0 0->1,1->2,2->0"), ['"agents":2']],
];

// ============================================================ dma
const dmaCases = [];
const D = (name, blocks, must = []) => dmaCases.push([name, blocks, must]);
D("several agents on a path, round robin, the picture included", [
  "cmd build\ngraph path\ngraph.n 5\nagents 3\nstarts 0,0,4\ntermination never\nsvg 1", "cmd step\nsvg 1", "cmd step\ncount 4", "cmd run\nmax 50", "cmd state\nsvg 1", "cmd reset", "cmd step\ncount 7",
], ['"activeAgent":1']);
D("several agents on a cycle with all-pebbled termination", [
  "cmd build\ngraph cycle\ngraph.n 6\nagents 4\nstarts 0,1,2,3\nstrategy basicPebble\nbudget 2\ntermination all-pebbled", "cmd run\nmax 500", "cmd state",
], ['"agents":[']);
D("agents inferred from the starts", ["cmd build\ngraph path\ngraph.n 4\nstarts 0,3", "cmd step\ncount 3"], ['"agents":[{']);
D("400 agents", ["cmd build\ngraph cycle\ngraph.n 10\nagents 400", "cmd step\ncount 25"], ['"status":"ok"']);
D("1-interval dynamics on a cycle", [
  "cmd build\ngraph cycle\ngraph.n 6\ndynamics 1-interval\nstrategy basic\ntermination never\nsvg 1", ...Array(10).fill("cmd step"), "cmd run\nmax 100", "cmd reset", "cmd step\ncount 9",
], ['"dynamics":"1-interval']);
D("1-interval with a seed", ["cmd build\ngraph ladder\ngraph.n 4\ndynamics 1-interval:7\nstrategy basicPebble\ntermination never", "cmd step\ncount 20", "cmd state"], ['"dynamics":"1-interval']);
D("1-interval with several agents", ["cmd build\ngraph cycle\ngraph.n 7\ndynamics 1-interval:3\nagents 3\nstarts 0,2,4\nstrategy basic\ntermination never", "cmd step\ncount 30", "cmd state\nsvg 1"], ['"activeAgent"']);
D("explicit temporal edges", [
  "cmd build\ngraph path\ngraph.n 3\ntemporal 0-1:2:1", "cmd step", "cmd step", "cmd reset", "cmd step", "cmd step\ncount 5",
], ['"dynamics":"temporal"', '"status":"Edge unavailable"']);
D("several temporal schedules", [
  "cmd build\ngraph cycle\ngraph.n 5\ntemporal 0-1:2:0,1-2:3:1\ntemporal 3-4:4:2\nstrategy basic\ntermination never", "cmd step\ncount 12", "cmd state\nsvg 1",
], ['"dynamics":"temporal"']);
D("temporal edges with several agents", [
  "cmd build\ngraph cycle\ngraph.n 4\ntemporal 0-1:2:1,2-3:2:0\nagents 2\nstarts 0,2\nstrategy basic\ntermination never", "cmd step\ncount 10",
], ['"dynamics":"temporal"']);
D("directed edges with explicit ports", [
  "cmd build\ngraph custom\ngraph.n 2\nedges 0.7->1.4\nset start abstain 7", "cmd step", "cmd state\nsvg 1",
], ['"entry":4']);
D("directed cycle", ["cmd build\ngraph custom\ngraph.n 3\nedges 0.0->1.0,1.0->2.0,2.0->0.0\nset start abstain 0", "cmd step\ncount 6", "cmd state"], ['"status":"ok"']);
D("directed edges with several agents", ["cmd build\ngraph custom\ngraph.n 2\nedges 0.0->1.0,1.0->0.0\nstarts 0,1\nset start abstain 0", "cmd step\ncount 4"], ['"agents":[{', "Standard strategy presets assume undirected graphs"]);
D("directed edges with a temporal schedule", ["cmd build\ngraph custom\ngraph.n 3\nedges 0.0->1.0,1.0->2.0,2.0->0.0\ntemporal 0-1:2:1\nset start abstain 0", "cmd step\ncount 6"]);
D("refusals", [
  "cmd build\ngraph path\ngraph.n 3\ntemporal 0-1:2:2", "cmd build\ngraph path\ngraph.n 3\ntemporal 5-6:2:0", "cmd build\ngraph path\ngraph.n 3\ndynamics sometimes", "cmd build\ngraph path\ngraph.n 3\nagents 401", "cmd build\ngraph path\ngraph.n 3\ndynamics 1-interval:x",
], ['"status":"error"']);

// ============================================================ treasure
const trCases = [];
const T = (name, blocks, must = []) => trCases.push([name, blocks, must]);
T("graph treasure that appears late and moves back and forth", [
  "cmd build\ngraph path\ngraph.n 4\ntreasure 0\ntreasure_delay 1\ntreasure_move 1:bounce", "cmd step", "cmd step", "cmd reset", "cmd run\nmax 200", "cmd state\nsvg 1",
], ['"active":false', '"treasure":1']);
for (const mode of ["forward", "bounce", "random"]) {
  T(`graph treasure moving ${mode}, delayed by 3`, [
    `cmd build\ngraph cycle\ngraph.n 8\ntreasure 4\ntreasure_delay 3\ntreasure_move 2:${mode}\nseed 5`, "cmd step\ncount 4", "cmd step\ncount 9", "cmd phase", "cmd run", "cmd reset", "cmd step\ncount 2",
  ]);
}
T("graph treasure placed and moved after the build", ["cmd build\ngraph tree\ngraph.n 9", "cmd place\ntreasure 3\ntreasure_delay 2\ntreasure_move 3:random", "cmd step\ncount 6", "cmd place\ntreasure_move none", "cmd run"]);
T("graph treasure on the example, every sequence", [
  "cmd build\ngraph example\nsequence example\ntreasure_delay 5\ntreasure_move 4:bounce\nsvg 1", "cmd run\nmax 500\nsvg 1", "cmd reset",
  "cmd build\ngraph example\nsequence n3\ntreasure_delay 5\ntreasure_move 4:bounce", "cmd run\nmax 500", "cmd reset",
  "cmd build\ngraph example\nsequence n2\ntreasure_delay 5\ntreasure_move 4:forward", "cmd run\nmax 500",
]);
T("graph treasure refusals", ["cmd build\ngraph path\ntreasure_move 0:bounce", "cmd build\ngraph path\ntreasure_move 2:sideways", "cmd build\ngraph path\ntreasure_delay x", "cmd state\ntreasure_delay 2", "cmd step\ndomain line"], ['"status":"error"']);

// standalone geometric search: every domain x communication x fault, with distinct speeds
const comms = [["f2f", ""], ["sr", ""], ["sr", "sender 1\n"], ["range", "radius 0\n"], ["range", "radius 3\n"], ["range", ""], ["wireless", ""]];
const treasuresFor = { line: ["1", "-7", "10", "-8", "40"], plane: ["1,0", "3,-2", "-4,5", "0,-6", "7,7"] };
const speedSets = ["1", "1,2", "2,1", "4,1", "1,2,3", "1,1,2,5", "3,3", "32,1"];
const faultSets = ["none", "crash:0:0", "crash:1:3", "byzantine:1:7", "byzantine:0:7:silent", "byzantine:1:silent", "byzantine:0:2"];
let n = 0;
for (const domain of ["line", "plane"]) {
  const blocks = [];
  for (const [mode, extra] of comms) {
    for (const faults of faultSets) {
      const speeds = speedSets[n % speedSets.length];
      const treasureAt = treasuresFor[domain][n % 5];
      n++;
      const agents = speeds.split(",").length;
      const f = faults.replace(/^(crash|byzantine):(\d+)/, (_, k, id) => `${k}:${+id % agents}`);
      const sender = extra.startsWith("sender") && agents < 2 ? "" : extra;
      blocks.push(`cmd geometric\ndomain ${domain}\ntreasure ${treasureAt}\nspeeds ${speeds}\ncommunication ${mode}\n${sender}faults ${f}\ncount 120`);
    }
  }
  T(`geometric ${domain}: communication x faults x speeds`, blocks, [`"domain":"${domain}"`, '"status":"ok"']);
}
for (const domain of ["line", "plane"]) {
  const target = domain === "line" ? "9" : "-3,4";
  // the page's way of stepping: the same search for 0..N ticks
  T(`geometric ${domain}: tick by tick, as the page replays it`, [...Array(26).keys()].map((t) => `cmd geometric\ndomain ${domain}\ntreasure ${target}\nspeeds 1,2\ncommunication wireless\ncount ${t}`), ['"ticks":0']);
  T(`geometric ${domain}: delayed and moving treasure`, ["forward", "bounce", "random"].flatMap((m) => [
    `cmd geometric\ndomain ${domain}\ntreasure ${target}\nspeeds 1,2\ncommunication f2f\ntreasure_delay 4\ntreasure_move 3:${m}\ncount 150`,
    `cmd geometric\ndomain ${domain}\ntreasure ${target}\nspeeds 2,3\ncommunication range\nradius 2\ntreasure_delay 0\ntreasure_move 2:${m}\nseed 9\ncount 150`,
    `cmd geometric\ndomain ${domain}\ntreasure ${target}\nspeeds 1,1,2\ncommunication sr\nsender 2\nfaults byzantine:0:4\ntreasure_delay 6\ntreasure_move 5:${m}\ncount 150`,
  ]), ['"treasureActive"']);
}
T("geometric: the default tick budget, the cap and the picture flag", [
  "cmd geometric\ntreasure 300", "cmd geometric\ntreasure 6\nspeeds 1,2\ncount 100000", "cmd geometric\ntreasure 5\nspeeds 1\ncount 999999", "cmd geometric\ndomain plane\ntreasure 2,2\nsvg 1",
], ['"domain":"line"']);
T("geometric: every refusal", [
  "cmd geometric\ndomain sphere\ntreasure 1", "cmd geometric\ndomain plane\ntreasure 1", "cmd geometric\ndomain line\ntreasure 1,2", "cmd geometric\ndomain line", "cmd geometric\ntreasure 1\nspeeds 0", "cmd geometric\ntreasure 1\nspeeds 33",
  "cmd geometric\ntreasure 1\nspeeds " + Array(17).fill(1).join(","), "cmd geometric\ntreasure 1\ncommunication carrier-pigeon", "cmd geometric\ntreasure 1\nradius 2", "cmd geometric\ntreasure 1\nsender 0",
  "cmd geometric\ntreasure 1\ncommunication sr\nsender 5", "cmd geometric\ntreasure 1\ncommunication range\nradius -1", "cmd geometric\ntreasure 1\nfaults crash:3:0", "cmd geometric\ntreasure 1\nfaults byzantine:x:1",
  "cmd geometric\ntreasure 1\nfaults meltdown:0:0", "cmd geometric\ntreasure 1\ncount -2", "cmd step\ndomain line\ntreasure 1", "cmd geometric\ntreasure 1\ntreasure_move 0:bounce",
], ['"status":"error"']);
T("geometric: radius selects range, sr with a radius is range", [
  "cmd geometric\ndomain line\ntreasure 4\nspeeds 4,1\ncount 3\ncommunication radius\nradius 10", "cmd geometric\ndomain line\ntreasure 4\nspeeds 4,1\ncount 3\ncommunication sr\nradius 10", "cmd geometric\ndomain line\ntreasure 4\nspeeds 4,1\ncount 3\ncommunication sr\nsender 1",
], ['"radius":10']);
T("catalogue and graph mode are unaffected by geometric requests", ["cmd catalog", "cmd build\ngraph example", "cmd geometric\ntreasure 3\nspeeds 1,2", "cmd state", "cmd step"], ['"status":"ok"']);

// ============================================================ run
for (const [name, request, must] of wbCases) await workbench(name, request, must);
for (const [name, blocks, must] of dmaCases) await dma(name, blocks, must);
for (const [name, blocks, must] of trCases) await treasure(name, blocks, must);
rmSync(tmp, { recursive: true, force: true });

const need = { workbench: 25, dma: 60, treasure: 200 };
for (const [suite, least] of Object.entries(need)) if ((perSuite[suite] ?? 0) < least) { bad++; console.log(`FAIL  only ${perSuite[suite] ?? 0} ${suite} requests compared (expected at least ${least})`); }
console.log(bad ? `${bad} failures` : `native/wasm parity ok: ${compared} identical answers (${Object.entries(perSuite).map(([k, v]) => `${k} ${v}`).join(", ")})`);
process.exitCode = bad ? 1 : 0;
