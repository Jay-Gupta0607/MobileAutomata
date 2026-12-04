// A headless check of the page's Play tab: the real script of site/index.html runs in Node against the real
// WebAssembly engine (site/game.wasm), with a stand-in for the browser's DOM, and its state machine is driven the way
// the buttons drive it (stepOnce, undo, loadReplay).  What is checked is what only manual browser runs covered before:
// when a play ends (classic and paper model), the banners and indicators it renders, rule numbers, colour names,
// the "does a rule stop" cache, undo after a stop, and the replay of an execution the engine found.
//   node testdata/check_page_play.mjs        (after `sh workbench/build.sh`)
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const site = join(here, '..', '..', 'site');
const html = readFileSync(join(site, 'index.html'), 'utf8').replace(/\r\n/g, '\n');
let src = html.match(/<script>([\s\S]*?)<\/script>/)[1];

// test-only hooks, added to a copy of the source: a promise for when the page has started, and its internals
const head = '(async function () {', tail = /resetPlay\(\); render\(\);\n\}\)\(\);\s*$/;
if (!src.includes(head) || !tail.test(src)) throw new Error('the page script no longer has the shape this test expects');
src = src.replace(head, 'globalThis.__ready = ' + head).replace(tail, `resetPlay(); render();
globalThis.__page = { state, loadGraphText, resetPlay, stepOnce, undo, loadReplay, render, save, paperMode, namedColours, cname, usesStop, engine, requestText, compileAlgo, ALGO_TEMPLATES, playPaperStatus, makeRandomGraph, analyse, togglePlay, applyAgents, setTwoRule, applyChoice, applyPreset, chooseColours, frameRule, restore };
})();`);

// a stand-in for an element: remembers what is set on it, answers every method with itself (and notes which were called)
const elements = new Map();
const calls = [], alerts = [];
function element(sel) {
  if (elements.has(sel)) return elements.get(sel);
  const props = Object.create(null);
  const el = new Proxy(function () {}, {
    get(_, k) {
      if (typeof k === 'symbol') return undefined;
      if (k in props) return props[k];
      if (['value', 'innerHTML', 'textContent', 'innerText'].includes(k)) return '';
      if (['disabled', 'checked', 'open', 'hidden'].includes(k)) return false;
      if (k === 'length') return 0;
      if (k === 'options' || k === 'selectedOptions') return [];
      if (k === 'querySelectorAll') return () => [];
      if (k === 'querySelector') return (s) => element(sel + ' ' + s);
      return props[k] = (...a) => { calls.push(k); return el; };
    },
    set(_, k, v) { props[k] = v; return true; },
    apply() { return el; },
  });
  elements.set(sel, el);
  return el;
}
const docListeners = {}; // what the page registers on the document, by event
const document = { hidden: false, querySelector: (s) => element(s), querySelectorAll: () => [], activeElement: null, addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); } };
let fakeNow = 0; // performance.now() for the page, moved by the test
// a worker that starts (answers 'init') but never finishes a search, so a search can be "running" while the test acts
let workersStarted = 0;
const workers = []; // every worker the page starts; one that is told a number is the play clock, and remembers its interval
class Worker { constructor() { workersStarted++; workers.push(this); } postMessage(m) { if (m && m.type === 'init') queueMicrotask(() => this.onmessage({ data: { type: 'ready' } })); else if (typeof m === 'number') this.tickMs = m; } terminate() {} }
const sandbox = {
  document, Worker, performance: { now: () => fakeNow }, console, setInterval, clearInterval, setTimeout, clearTimeout, Blob, URL, TextEncoder, TextDecoder,
  localStorage: (() => { const kept = new Map(); return { getItem: (key) => (kept.has(key) ? kept.get(key) : null), setItem: (key, value) => { kept.set(key, String(value)); } }; })(), // empty at the start, as before
  fetch: async () => { const b = readFileSync(join(site, 'game.wasm')); return { ok: true, arrayBuffer: async () => b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) }; },
  alert: (m) => alerts.push(String(m)), confirm: () => true,
};
sandbox.globalThis = sandbox;
vm.createContext(sandbox);
vm.runInContext(src, sandbox, { filename: 'site/index.html' });
await sandbox.__ready;
const P = sandbox.__page;

let bad = 0;
const check = (ok, what) => { if (!ok) { bad++; console.log('FAIL  ' + what); } };
const same = (got, want, what) => check(JSON.stringify(got) === JSON.stringify(want), `${what}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
const panel = () => P.state.play ? (P.render(), String(element('#playstatus').innerHTML)) : '';
const setup = (o) => { // graph, colours, rule
  Object.assign(P.state, { k: o.k, def: o.def || 'none', table: new Map(o.table || []), algoSrc: o.algoSrc || '', algo: null, algoError: null });
  P.loadGraphText(o.graph); P.save();
};
const run = (max = 200) => { // Auto step until the play is over; remember when every vertex was first visited
  const p = P.state.play; let n = 0, allAt = null;
  while (!p.done && p.pending && n < max) { P.stepOnce(true); n++; if (allAt === null && p.vis.size === P.state.nodes.length) allAt = { step: n, over: !!p.done }; }
  return { steps: n, allAt };
};
const wrong = [['0.10', { paint: 1, target: 0 }], ['0.01', { paint: 0, target: -2 }]];

// 1. the classic game ends as soon as every vertex is visited, with no indicators
setup({ k: 5, def: 'sigma', graph: '4 0 0-1,0-2,1-3' });
same(P.paperMode(), false, 'sigma* is not the paper model');
let r = run(); const classic = panel();
same([P.state.play.done.kind, r.steps], ['explored', 4], 'classic sigma* on the tree ends when everything is visited');
check(classic.includes('Explored: all 4 vertices visited') && !classic.includes('class="pills"'), 'classic banner, no indicators');

// 2. A_Gen6 (paper model): the play does not end when the last vertex is reached; it ends at the stop, after 24 steps
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
same(P.paperMode(), true, 'A_Gen6 is the paper model');
r = run(); const explored = panel(), p = P.state.play;
same([p.done.kind, r.steps], ['stopped', 24], 'A_Gen6 on the tree stops after 24 steps');
same(r.allAt, { step: 13, over: false }, 'every vertex is first visited at step 13 and the play goes on');
same(P.playPaperStatus(p).outcome, 'explores', 'and it explores in this play');
check(p.pending === null, 'nothing is left pending after the stop (the panel used to keep the stop action)');
check(explored.includes('Explored in this play (paper model)') && !explored.includes('paints'), 'the banner replaces the pending action');
const text = explored.replace(/<[^>]+>/g, ''); // what a reader, or a screen reader, gets
check(['coverage: 4 of 4 visited', 'return: stopped on the start vertex', 'termination: stopped'].every((t) => text.includes(t)), `three indicators, readable as text: ${text.slice(0, 160)}`);
same(p.steps.slice(0, 5).map((s) => s.rule), [3, 4, 2, 5, 7], 'the rule numbers of the paper, as in the hand trace');
same(p.steps.at(-1).rule, 9, 'the last step is rule 9');
same(p.steps.at(-1).target, -2, 'and it is a stop');

// 3. undo after a stop brings the play back, and stepping again ends it the same way
P.undo();
check(p.done === null && p.pending !== null && p.steps.length === 23, 'undo after the stop reopens the play');
P.stepOnce(true);
same([p.done && p.done.kind, p.steps.length], ['stopped', 24], 'stepping again stops again');

// 4. the three ways to fail, and a rule that never stops
const cases = [
  ['wrong stop', { k: 2, table: wrong, graph: '2 0 0-1' }, 'stopped', 'stopped_off_start', 'Stopped away from the start in this play'],
  ['early stop', { k: 2, table: [['0.10', { paint: 1, target: -2 }]], graph: '2 0 0-1' }, 'stopped', 'stopped_early', 'Stopped early in this play'],
  ['return and stop', { k: 2, table: [['0.10', { paint: 1, target: 0 }], ['0.01', { paint: 0, target: 1 }], ['1.10', { paint: 1, target: -2 }]], graph: '2 0 0-1' }, 'stopped', 'explores', 'Explored in this play'],
  ['never stops', { k: 3, table: [['0.100', { paint: 1, target: 0 }], ['0.010', { paint: 0, target: 1 }], ['1.100', { paint: 1, target: 0 }], ['2.100', { paint: 2, target: -2 }]], graph: '2 0 0-1' }, 'confined', 'never_stops', 'Never stops, under these choices'],
];
for (const [name, o, kind, outcome, text] of cases) {
  setup(o); P.render(); run();
  const pl = P.state.play, shown = panel();
  same([pl.done && pl.done.kind, P.playPaperStatus(pl).outcome], [kind, outcome], `${name}: how the play ends`);
  check(shown.includes(text), `${name}: the banner says "${text}"`);
  check(shown.replace(/<[^>]+>/g, '').includes('termination: '), `${name}: the indicators are shown`);
}
setup(cases[1][1]); run(); same(P.state.play.done.unvisited, [1], 'an early stop names the unvisited vertex');

// 5. "does a rule stop" is cached, and save() (called after every table edit in the page) clears it
setup({ k: 2, graph: '2 0 0-1', table: [['0.10', { paint: 1, target: 0 }]] });
same(P.usesStop(), false, 'no stop row: the classic game');
P.state.table.set('0.01', { paint: 0, target: -2 });
same(P.usesStop(), false, 'the answer is cached until save()');
P.save();
same(P.usesStop(), true, 'after save() the stop row is seen');
P.state.table.delete('0.01'); P.save();
same(P.usesStop(), false, 'and its removal too');

// 6. a play that the engine's own analysis found can be replayed step by step
setup({ k: 2, table: wrong, graph: '2 0 0-1' });
const found = P.engine(P.requestText('exact', { cap: 1000000 }));
same([found.status, found.reason], ['fails', 'stopped_off_start'], 'the engine finds the wrong stop');
P.loadReplay(found.trace); run();
same([P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'stopped_off_start'], 'the replay ends in the same place');

// 7. colour names: only when A_Gen6 is the rule that answers
setup({ k: 6, def: 'agen6', graph: '3 0 0-1,1-2' });
same([P.namedColours(), P.cname(3)], [true, 'head1'], 'A_Gen6 as the fallback names its colours');
setup({ k: 6, def: 'agen6', graph: '3 0 0-1,1-2', algoSrc: 'return { paint: 1, target: "stay" };' });
same([P.namedColours(), P.cname(3)], [false, 'colour 3'], 'another algorithm in use keeps numbers');
setup({ k: 6, def: 'none', graph: '3 0 0-1,1-2', algoSrc: P.ALGO_TEMPLATES.agen6 });
same(P.namedColours(), true, 'the A_Gen6 template names its colours');
setup({ k: 5, def: 'sigma', graph: '3 0 0-1,1-2' });
same([P.namedColours(), P.cname(0), P.cname(2)], [false, 'white', 'colour 2'], 'classic rules keep numbers');

// 7b. the hint next to the colours picker, as the page draws it
const hint = () => (P.render(), { text: String(element('#khint').textContent), warn: String(element('#khint').className).includes('warn') });
setup({ k: 6, def: 'agen6', graph: '3 0 0-1,1-2' });
same(hint(), { text: 'A_Gen6 needs 6 colours', warn: false }, 'the hint for A_Gen6 with six colours');
setup({ k: 3, def: 'agen6', graph: '3 0 0-1,1-2' });
same(hint(), { text: 'A_Gen6 needs 6 colours (now 3)', warn: true }, 'the hint warns when there are too few colours');
setup({ k: 6, def: 'none', graph: '3 0 0-1,1-2', algoSrc: P.ALGO_TEMPLATES.agen6 });
same(hint().text, 'A_Gen6 needs 6 colours', 'the A_Gen6 template has the same hint');
setup({ k: 6, def: 'agen6', graph: '3 0 0-1,1-2', algoSrc: 'return { paint: 1, target: "stay" };' });
same(hint(), { text: '', warn: false }, 'other code in use has no stated need, whatever the fallback says');
setup({ k: 4, def: 'flipsweep5', graph: '3 0 0-1,1-2' });
same(hint(), { text: 'flipsweep5 needs at least 5 colours (now 4)', warn: true }, 'a built-in rule with a minimum');
setup({ k: 2, def: 'sigma', graph: '3 0 0-1,1-2' });
same(hint(), { text: '', warn: false }, 'sigma* works with any number: no hint');

// 7c. a step must not scroll the panel or the page (scrollIntoView did, at every step); the ledger's own box follows
//     the newest step only when it was already at the bottom
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
const box = element('#ledgerwrap');
Object.assign(box, { scrollHeight: 500, clientHeight: 260, scrollTop: 240 }); // scrolled to the bottom
calls.length = 0; P.stepOnce(true); P.stepOnce(true); P.render();
check(!calls.includes('scrollIntoView'), 'stepping does not call scrollIntoView (it scrolled the whole panel)');
same(box.scrollTop, 500, 'the ledger box follows the newest step when it was at the bottom');
box.scrollTop = 0; // the reader scrolled up to look at older steps
P.stepOnce(true); P.render();
same(box.scrollTop, 0, 'and stays where the reader put it');
check(!calls.includes('scrollIntoView'), 'still no scrollIntoView');

// 8. compiled code keeps the paper's rule number and knows that it stops
const compiled = P.compileAlgo(P.ALGO_TEMPLATES.agen6, 6, 3);
same([compiled.table.get('4.000010').rule, compiled.table.get('4.000010').target, compiled.stops], [9, -2, true], 'the template compiles with rule numbers and a stop');
same(compiled.errors, [], 'and without rejected rows');
same(compiled.table.has('2.000001'), false, 'fin rows stay undefined');

// 9. the random graph option, as the button drives it: every size from 2 to 32 gives a graph on the canvas that the
//    real engine accepts, with a fresh play at the start vertex; A_Gen6 explores each of them (Definition 1)
Object.assign(P.state, { k: 6, def: 'agen6', table: new Map(), algoSrc: '', algo: null, algoError: null });
const seenGraphs = new Set();
for (let n = 2; n <= 32; n++) {
  element('#rn').value = String(n); alerts.length = 0;
  P.makeRandomGraph();
  const { nodes, edges } = P.state, text = `${nodes.length} ${P.state.start} ${edges.map(([u, v]) => u + '-' + v).join(',')}`;
  same([nodes.length, P.state.start, alerts.length], [n, 0, 0], `n=${n}: the canvas has the chosen number of vertices, start 0, no complaint`);
  check(nodes.every((nd) => nd.x >= 50 && nd.x <= 950 && nd.y >= 40 && nd.y <= 600), `n=${n}: every vertex is on the canvas (the svg is 1000 by 640)`);
  check(P.state.play && P.state.play.cur === 0 && P.state.play.steps.length === 0 && P.state.play.vis.size === 1, `n=${n}: a fresh play at the start vertex`);
  const ans = P.engine(P.requestText('walks', { walks: 8 }));
  same([ans.status, ans.model], ['unrefuted', 'paper'], `n=${n}: the engine accepts the graph (${text}) and A_Gen6 survives the walks`);
  seenGraphs.add(text);
}
check(seenGraphs.size >= 20, `the button gives different graphs each time (${seenGraphs.size} different of 31)`);
// the rule, the colours and the rows in use are left alone
Object.assign(P.state, { k: 3, def: 'sigma', table: new Map([['0.10', { paint: 1, target: 0 }]]) });
element('#rn').value = '6'; P.makeRandomGraph();
same([P.state.k, P.state.def, P.state.table.size, P.state.nodes.length], [3, 'sigma', 1, 6], 'a new graph does not change the colours, the rule or the rows');
// a size that is not 2 to 32 is refused with a message, and the graph on the canvas stays
const graphOf = () => `${P.state.nodes.length} ${P.state.start} ${P.state.edges.map(([u, v]) => u + '-' + v).join(',')}`;
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
for (const bad of ['', '0', '1', '33', '-4', '2.5', 'abc', '1e3']) {
  element('#rn').value = bad; alerts.length = 0;
  P.makeRandomGraph();
  same([alerts, graphOf()], [['A random graph has 2 to 32 vertices.'], '4 0 0-1,0-2,1-3'], `"${bad}" vertices: refused, canvas unchanged`);
}

// 9b. the "start" label above the start vertex is clear of the agent's ring (radius 27, stroke 5: 29.5 out) and of the
//     option halo (34.2 out), and is not pushed off the top of the canvas
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' }); // the agent starts on the start vertex, so its ring is drawn there
P.render();
const startLabel = () => { const m = String(element('#svg').innerHTML).match(/<text x="([\d.]+)" y="(-?[\d.]+)"[^>]*>start<\/text>/); return m ? { x: +m[1], y: +m[2] } : null; };
const startNode = P.state.nodes[P.state.start], startY = startNode.y, label = startLabel();
check(label !== null, 'the start vertex has a label');
check(label && startY - label.y >= 34.2 + 2, `the label's baseline is above the halo, so above the ring (${label && (startY - label.y).toFixed(1)} units over the centre)`);
check(label && label.x === startNode.x, 'and it is centred on the vertex');
startNode.y = 20; P.render(); // a vertex dragged to the top edge
check(startLabel().y >= 8, `near the top of the canvas the label stays on it (baseline ${startLabel().y})`);
startNode.y = startY; P.render();

// 10. what the Analysis tab shows belongs to the graph it was computed for: replacing the whole graph (the random graph
//     button, a preset, Import) clears it, and cancels a search that is still running for the old graph.  Before this,
//     "Load this execution" stayed on the page and replayed the old graph's trace on the new graph ("Trapped").
const analysis = () => String(element('#analysis').innerHTML), buttons = () => [element('#b-exact').disabled, element('#b-cancel').disabled];
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
element('#analysis').innerHTML = '<div class="banner bad"><b>Fails.</b></div><button id="b-load-trace">Load this execution into the player</button>';
const started = workersStarted;
element('#rn').value = '9'; P.makeRandomGraph();
same(analysis(), '', 'a finished result is gone once a random graph replaces the canvas');
same(workersStarted, started, 'and no search was running, so the worker is left alone');
element('#analysis').innerHTML = '<div class="banner good">Explores</div>';
P.loadGraphText('3 0 0-1,1-2');
same(analysis(), '', 'loading a graph from text (Import, presets) clears it too');
// a search that is still running
P.analyse('exact');
await new Promise((res) => setTimeout(res, 0));
same([buttons(), analysis().includes('Running')], [[true, false], true], 'a search is running: search disabled, cancel enabled');
P.makeRandomGraph();
same([buttons(), analysis(), workersStarted > started], [[false, true], '', true], 'a new graph cancels it: buttons back, panel empty, a fresh worker');
// 11. the algorithms of Hiraoka et al. in the page, chosen as the rule and as the code of the template: the same play, the paper's
//     letter on the rule numbers of the ledger, the algorithm's own colour names.  The engine's formula and the page's template
//     are two transcriptions of the paper's rules; every step of the two plays must agree.
const hiraoka = [
  ['atc3', 3, '5 0 0-1,1-2,2-3,3-4,0-4', 'D', 'l0'], ['atc3', 3, '7 0 0-1,0-2,1-3,1-4,2-5,2-6', 'D', 'l1'],
  ['ac4', 4, '5 0 0-1,1-2,2-3,3-4,1-4', 'C', 'front'], ['ac4', 4, '5 0 0-3,0-4,1-3,1-4,2-3,2-4', 'C', 'path'],
  ['aus5', 5, '4 0 0-1,0-2,0-3,1-2,1-3,2-3', 'U', 'neigh'], ['aus5', 5, '6 0 0-1,0-2,0-3,1-2,1-3,2-3,2-4,4-5', 'U', 'head'],
];
for (const [key, k, graph, letter, colourName] of hiraoka) {
  const plays = {};
  for (const via of ['rule', 'template']) {
    const what = `${key} on ${graph} via ${via}`;
    setup(via === 'rule' ? { k, def: key, graph } : { k, def: 'none', graph, algoSrc: P.ALGO_TEMPLATES[key] });
    same(P.paperMode(), true, `${what}: the paper model`);
    P.render(); run(400);
    const p = P.state.play;
    same([p.done && p.done.kind, P.playPaperStatus(p).outcome], ['stopped', 'explores'], `${what}: stops on the start with every vertex visited`);
    check(p.steps.length > 0 && p.steps.every((s) => Number.isInteger(s.rule)), `${what}: every step carries the paper's rule number`);
    P.render();
    const ledger = String(element('#ledger tbody').innerHTML), legend = String(element('#legend').innerHTML);
    check(ledger.includes(`· ${letter}`) && !ledger.includes('· r'), `${what}: the ledger tags the rules ${letter}n`);
    check(legend.includes(`</span>${colourName}</span>`), `${what}: the legend names the colours (${colourName})`);
    plays[via] = p.steps.map((s) => [s.cur, s.row, s.paint, s.target, s.next, s.rule]);
  }
  same(plays.template, plays.rule, `${key} on ${graph}: the template and the formula play identically`);
}
// the panel's sentence uses the right article: A_TC3 starts by painting l0 and moving to an init neighbour
setup({ k: 3, def: 'atc3', graph: '3 0 0-1,1-2' });
check(panel().includes('moves to an <b>init</b> neighbour'), 'the panel says "an init neighbour", not "a init neighbour"');
// more colours than the algorithm needs are unused
setup({ k: 5, def: 'atc3', graph: '3 0 0-1,1-2' });
same([P.cname(1), P.cname(2), P.cname(3), P.cname(4)], ['l0', 'l1', 'unused', 'unused'], 'A_TC3 with five colours leaves two unused');
same(hint(), { text: 'A_TC3 needs 3 colours (the other 2 unused)', warn: false }, 'and the hint says so without a warning');
setup({ k: 2, def: 'aus5', graph: '3 0 0-1,1-2' });
same(hint(), { text: 'A_US5 needs 5 colours (now 2)', warn: true }, 'too few colours is a warning');
// the engine refuses too few colours, and the page shows its message instead of a play
check(String(P.engine(P.requestText('step', { colours: '0 0 0', cur: 0, vis: '0' })).message).includes('aus5 needs 5 colours'), 'the engine says aus5 needs five colours');
// a table row still wins over the algorithm, and then carries no rule number
setup({ k: 3, def: 'atc3', graph: '3 0 0-1,1-2', table: [['0.100', { paint: 1, target: 0 }]] });
check(P.state.play.pending.source === 'table' && !P.state.play.pending.rule, 'a row of the table wins over A_TC3 and has no rule number');

// 12. the play loop runs on the clock of a worker and does the steps that are due, so it keeps its speed in a tab nobody is
//     looking at: a late tick (a browser may slow a hidden tab) catches up, and a hidden tab draws nothing until it is shown
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
element('#speed').value = '5'; // 1300 / 5 = 260 ms a step
fakeNow = 1000; const workersBefore = workers.length;
P.togglePlay();
const clock = workers[workers.length - 1];
same([P.state.playing, workers.length - workersBefore, clock.tickMs, String(element('#b-play').textContent)], [true, 1, 260, '❚❚ Pause'], 'Play starts the clock of a worker at the speed of the slider');
fakeNow += 260; clock.onmessage({ data: 0 });
same(P.state.play.steps.length, 1, 'a tick on time does one step');
fakeNow += 260 * 10.5; clock.onmessage({ data: 0 });
same(P.state.play.steps.length, 11, 'a tick that comes 10.5 steps late does the 10 steps that are due');
fakeNow += 260 * 0.5; clock.onmessage({ data: 0 });
same(P.state.play.steps.length, 12, 'and the half step that was left over counts towards the next');
// hidden: the steps are done, nothing is drawn
element('#playstatus').innerHTML = ''; document.hidden = true;
fakeNow += 260 * 3; clock.onmessage({ data: 0 });
same([P.state.play.steps.length, String(element('#playstatus').innerHTML), P.state.stale], [15, '', true], 'in a hidden tab the steps are done but nothing is drawn');
document.hidden = false; docListeners.visibilitychange.forEach((fn) => fn());
check(String(element('#playstatus').innerHTML).includes('Step 15') && P.state.stale === false, 'shown again, the tab draws where the play has got to');
// the play ends by itself at the stop, whatever the lateness, and the clock is stopped
fakeNow += 260 * 100000; clock.onmessage({ data: 0 });
same([P.state.playing, P.state.play.done && P.state.play.done.kind, P.state.play.steps.length, clock.tickMs, String(element('#b-play').textContent)], [false, 'stopped', 24, 0, '▶ Play'], 'the play ends at the stop, A_Gen6 having stopped on the start after 24 steps, and the clock stops');
// a tick that arrives after the play was stopped does nothing
const n24 = P.state.play.steps.length; fakeNow += 5000; clock.onmessage({ data: 0 });
same(P.state.play.steps.length, n24, 'a stray tick after the end does nothing');
// pausing stops the clock, and Play again carries on from where it was
setup({ k: 6, def: 'agen6', graph: '4 0 0-1,0-2,1-3' });
fakeNow = 0; P.togglePlay(); fakeNow += 260 * 4; clock.onmessage({ data: 0 });
P.togglePlay();
same([P.state.playing, clock.tickMs, P.state.play.steps.length], [false, 0, 4], 'Pause stops the clock');
fakeNow += 1e6; clock.onmessage({ data: 0 });
same(P.state.play.steps.length, 4, 'a paused play does not move');
P.togglePlay(); fakeNow += 260 * 2; clock.onmessage({ data: 0 });
same([P.state.playing, P.state.play.steps.length, workers.filter((w) => w === clock).length], [true, 6, 1], 'Play again carries on, with the same worker');
P.togglePlay();

// 13. the family choice, as the button drives it, against the real engine: every algorithm that is guaranteed for a family explores the
//     graphs of that family, whatever their size; and the algorithms with fewer colours do fail outside their families, so the choice
//     matters.  Math.random of the page is seeded here, so the graphs (and any failure) can be reproduced.
vm.runInContext('(() => { let s = 20261002; Math.random = () => { s = (s + 0x6D2B79F5) | 0; let t = Math.imul(s ^ (s >>> 15), 1 | s); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; }; })()', sandbox);
const colourCount = { atc3: 3, ac4: 4, aus5: 5, agen6: 6 };
const useRule = (key) => Object.assign(P.state, { k: colourCount[key], def: key, table: new Map(), algoSrc: '', algo: null, algoError: null });
const generate = (family, n) => { element('#rfam').value = family; element('#rn').value = String(n); alerts.length = 0; P.makeRandomGraph(); return alerts.length === 0; };
const guaranteed = { any: ['agen6'], ktf: ['aus5', 'agen6'], cb: ['ac4', 'aus5', 'agen6'], cactus: ['ac4', 'aus5', 'agen6'], tree: ['atc3', 'ac4', 'aus5', 'agen6'], cycle: ['atc3', 'ac4', 'aus5', 'agen6'] };
let familyRuns = 0;
for (const [family, algos] of Object.entries(guaranteed)) {
  for (const n of [3, 4, 5, 6, 12, 20, 32]) for (let rep = 0; rep < 2; rep++) {
    check(generate(family, n), `${family} n=${n}: generated without a complaint`);
    same(P.state.nodes.length, n, `${family} n=${n}: the canvas has ${n} vertices`);
    for (const key of algos) {
      useRule(key);
      const small = n <= 6, ans = P.engine(P.requestText(small ? 'exact' : 'walks', small ? { cap: 5000000 } : { walks: 24 }));
      same(ans.status, small ? 'explores' : 'unrefuted', `${family} n=${n} with ${key}: ${P.state.edges.map(([u, v]) => u + '-' + v).join(',')}`);
      familyRuns++;
    }
  }
}
check(familyRuns >= 180, `${familyRuns} runs of an algorithm on a graph of a family it is guaranteed for`);
// outside its family an algorithm may fail (the walks only ever find real failures)
const failures = (family, key, n, runs) => {
  let found = 0;
  for (let i = 0; i < runs; i++) { generate(family, n); useRule(key); if (P.engine(P.requestText('walks', { walks: 24 })).status === 'fails') found++; }
  return found;
};
const outside = [['any', 'aus5', 'A_US5 on graphs of no family (its guarantee is for clique / triangle-free blocks)'], ['ktf', 'ac4', 'A_C4 on graphs with clique blocks (its guarantee is for cycle / K(p,q) blocks)'], ['cb', 'atc3', 'A_TC3 on graphs with K(p,q) blocks (its guarantee is for trees and cycles)'], ['cactus', 'atc3', 'A_TC3 on cacti (its guarantee is for trees and cycles)']];
for (const [family, key, what] of outside) check(failures(family, key, 20, 30) > 0, `${what} fails on some graph`);

// 14. the random tree, as the button draws it: the start vertex is the root at the top and every vertex is below its parent
for (const n of [3, 5, 8, 10, 14]) for (let rep = 0; rep < 3; rep++) {
  check(generate('tree', n), `tree n=${n}: generated without a complaint`);
  const { nodes, edges } = P.state, parent = new Array(n).fill(-2), adj = Array.from({ length: n }, () => []);
  for (const [u, v] of edges) { adj[u].push(v); adj[v].push(u); }
  parent[0] = -1; const todo = [0];
  for (let i = 0; i < todo.length; i++) for (const y of adj[todo[i]]) if (parent[y] === -2) { parent[y] = todo[i]; todo.push(y); }
  check(edges.length === n - 1 && nodes.every((nd, v) => v === 0 || nd.y > nodes[0].y), `tree n=${n}: the root, vertex 0, is the highest vertex`);
  check(nodes.every((nd, v) => parent[v] < 0 || nd.y > nodes[parent[v]].y), `tree n=${n}: every vertex is below its parent`);
  check(nodes.every((nd) => nd.x >= 50 && nd.x <= 950 && nd.y >= 40 && nd.y <= 600), `tree n=${n}: on the canvas`);
}

// 15. two agents (A_2x5), as the buttons drive them: the agent selector brings the rule and five colours, the engine names the agent that
//     acts, the play ends when both have stopped on the start vertex, and the hand trace of the path is reproduced step by step
Object.assign(P.state, { k: 4, def: 'sigma', table: new Map(), algoSrc: '', algo: null, algoError: null });
P.loadGraphText('3 0 0-1,1-2'); P.applyAgents(2); P.save(); P.loadGraphText('3 0 0-1,1-2');
same([P.state.agents, P.state.k, P.state.def, P.paperMode(), P.cname(4)], [2, 5, 'a2c5', true, 'head'], 'choosing two agents brings five colours and the rule A_2x5, which names its colours');
check(P.requestText('step', {}).includes('agents 2\n') && P.requestText('step', {}).includes('default a2c5\n') && !P.requestText('step', {}).includes('table\n'), 'the request says two agents, the built-in rule, and sends no table');
P.render();
const svgStart = String(element('#svg').innerHTML);
check(svgStart.includes('>A</text>') && svgStart.includes('>B</text>'), 'both agents are drawn on the start vertex, named A and B');
check(String(element('#legend').innerHTML).includes('agent A') && String(element('#legend').innerHTML).includes('agent B'), 'the legend names both agents');
same(String(element('#khint').textContent), 'A_2x5 needs 5 colours', "the colour hint is the rule's");
same(String(element('#ahint').textContent), 'two agents see each other', 'and the agents hint says what two agents are');
check(element('#rules-one').hidden === true && element('#rules-two').hidden === false && String(element('#two-rules tbody').innerHTML).split('<tr>').length - 1 === 21, 'the Rules tab shows the 21 rules instead of the one-agent editor');
{
  const p = P.state.play;
  same([p.pending.agent, p.pending.rule, p.pending.row], [0, 2, '0.10000@h'], 'the first step: agent A, rule 2, reading its row with its partner on the vertex');
  r = run(100);
  same([p.done.kind, r.steps, P.playPaperStatus(p).outcome], ['stopped', 17, 'explores'], 'the path 0-1-2 ends after the 17 steps of the hand trace, with both agents stopped on the start');
  same(p.steps.map((s) => s.rule), [2, 14, 17, 5, 13, 4, 17, 6, 10, 18, 20, 6, 10, 18, 20, 8, 11], 'the rule numbers of the hand trace');
  same(p.steps.map((s) => s.agent), [0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1], 'and the agent that acts at each step (A works, B follows)');
  same([p.cur, p.cur2, p.term], [0, 0, [true, true]], 'both stopped on vertex 0');
  const shown = panel(), text = shown.replace(/<[^>]+>/g, '');
  check(shown.includes('Explored in this play (paper model)') && text.includes('both agents stopped on the start vertex 0'), 'the banner says that both agents stopped on the start');
  check(['coverage: 3 of 3 visited', 'return: both stopped on the start vertex', 'termination: both stopped'].every((t) => text.includes(t)), `the three indicators for two agents: ${text.slice(0, 200)}`);
  P.render();
  const ledger = String(element('#ledger tbody').innerHTML);
  check(ledger.includes('<b>B</b> <b>1</b>') && ledger.includes('· T17') && ledger.includes('→ partner') && ledger.includes('■ stop'), 'the ledger names the agent, tags the rules T17, and shows partner moves and stops');
  check(String(element('#svg').innerHTML).includes('A■') && String(element('#svg').innerHTML).includes('B■'), 'a stopped agent is marked on the graph');
  P.undo();
  check(p.done === null && p.steps.length === 16 && p.term[1] === false && p.pending && p.pending.agent === 1, 'undo after the second stop brings agent B back, about to stop');
  P.stepOnce(true);
  same([p.done && p.done.kind, p.steps.length], ['stopped', 17], 'and stepping again stops again');
}
// the exact search of the engine, then its longest obstruction replayed in the page
setup({ k: 5, def: 'a2c5', graph: '4 2 0-1,0-2,0-3,1-2,1-3' }); // setup() leaves the agents as they are: two
{
  const found = P.engine(P.requestText('exact', { cap: 1000000 }));
  same([found.status, found.agents, found.positions, found.trace.stopped_at], ['explores', 2, 78, 2], 'the diamond: the engine explores it with two agents against every adversary');
  P.loadReplay(found.trace); r = run(300);
  const pl = P.state.play;
  same([pl.done.kind, P.playPaperStatus(pl).outcome, pl.steps.map((s) => s.rule)], ['stopped', 'explores', found.trace.steps.map((s) => s.rule)], "the replay follows the engine's execution rule by rule and ends in the same place");
  same(pl.steps.map((s) => s.agent), found.trace.steps.map((s) => s.agent), 'with the same agent acting at each step');
}
// a destination the adversary may choose is chosen by the user, as with one agent: Step waits
setup({ k: 5, def: 'a2c5', graph: '4 2 0-1,0-2,0-3,1-2,1-3' });
{
  const p = P.state.play;
  same(p.pending.options, [0, 1], 'the first step from the degree-2 start 2: the adversary may serve 0 or 1');
  P.stepOnce(false); // two options and no click: the play waits for the adversary
  same(p.steps.length, 0, 'Step waits for your choice as the adversary');
  P.stepOnce(true);
  same(p.steps.length, 1, 'Auto step chooses for it');
}
// random graphs of every size and family: two agents explore them in the page (the engine's `step` names the agent each time)
{
  const generate2 = (family, n) => { element('#rfam').value = family; element('#rn').value = String(n); alerts.length = 0; P.makeRandomGraph(); return alerts.length === 0; };
  Object.assign(P.state, { k: 5, def: 'a2c5' });
  let plays = 0;
  for (const family of ['any', 'ktf', 'tree', 'cycle']) for (const n of [3, 4, 5, 6, 9, 12, 20]) {
    check(generate2(family, n), `${family} n=${n}: generated`);
    const ex = P.engine(P.requestText(n <= 6 ? 'exact' : 'play', n <= 6 ? { cap: 5000000 } : { budget: 100000 }));
    same(ex.status, 'explores', `${family} n=${n}: the engine says two agents explore ${P.state.edges.map(([u, v]) => u + '-' + v).join(',')}`);
    run(5000);
    same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], `${family} n=${n}: the page's own play with two agents explores`);
    plays++;
  }
  check(plays >= 25, `${plays} random graphs played with two agents`);
}
// back to one agent: the colours, the rule and the code of before come back, the table was never touched, and the walks are back
Object.assign(P.state, { k: 4, def: 'sigma', agents: 1, back: null });
P.applyAgents(2); same([P.state.agents, P.state.k, P.state.def], [2, 5, 'a2c5'], 'two agents again');
P.state.table = new Map([['0.10', { paint: 1, target: 0 }]]);
P.applyAgents(1); P.loadGraphText('4 0 0-1,0-2,1-3'); P.save();
same([P.state.agents, P.state.k, P.state.def, P.state.table.size], [1, 4, 'sigma', 1], 'one agent again: the colours and the rule of before are back, and the table was never touched');
P.render();
same([element('#rules-one').hidden, element('#rules-two').hidden, element('#b-walks').disabled], [false, true, false], 'the one-agent Rules tab and the walks are back');
// the engine refuses what the page never sends, with a message
check(String(P.engine('cmd walks\nagents 2\nk 5\ngraph 3 0 0-1,1-2\ndefault a2c5\n').message).includes('walks are not offered for two agents'), 'the engine refuses the walks for two agents');

// 16. A_2x4, two agents that act together: the rule chooser brings the rule and four colours, one rule fires per step and BOTH agents act
//     in it (the ledger has two rows per step), the hand trace of the path has 16 steps, and the engine's exact search is replayed
Object.assign(P.state, { k: 4, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map(), algoSrc: '', algo: null, algoError: null });
P.loadGraphText('3 0 0-1,1-2'); P.applyAgents(2); P.setTwoRule('a2c4'); P.save(); P.loadGraphText('3 0 0-1,1-2');
same([P.state.agents, P.state.k, P.state.def, P.paperMode(), P.cname(1), P.cname(3)], [2, 4, 'a2c4', true, 'head', 'fin'], 'choosing the rule A_2x4 brings four colours, which it names');
check(P.requestText('step', {}).includes('agents 2\n') && P.requestText('step', {}).includes('default a2c4\n') && !P.requestText('step', {}).includes('table\n'), 'the request says two agents and the rule A_2x4, and sends no table');
P.render();
same(String(element('#khint').textContent), 'A_2x4 needs 4 colours', "the colour hint is the rule's");
same(String(element('#ahint').textContent), 'two agents act together (communicating)', 'and the agents hint says that they act together and communicate');
check(String(element('#legend').innerHTML).includes('both act in every step'), 'the legend says that both agents act in every step');
check(element('#rules-two').hidden === false && String(element('#two-rules tbody').innerHTML).split('<tr>').length - 1 === 19 && String(element('#two-rules tbody').innerHTML).includes('R4c') && String(element('#two-rules-h').textContent).includes('11 rules'), 'the Rules tab shows the 19 cases of the 11 rules, tagged as on the sheet');
{
  const p = P.state.play;
  same([p.pending.joint, p.pending.rule, p.pending.row, p.pending.acts.length, p.pending.options], [true, 1, '0.1000@h', 2, [1]], 'the first step: rule R1 for the pair, reading its row, one init neighbour to serve');
  r = run(100);
  same([p.done.kind, r.steps, P.playPaperStatus(p).outcome], ['stopped', 16, 'explores'], 'the path 0-1-2 ends after the 16 steps of the hand trace, with both agents stopped on the start');
  same(p.steps.map((s) => s.rule), [1, 2, 3, 8, 4, 2, 3, 6, 14, 15, 17, 5, 10, 14, 15, 19], 'the case numbers of the hand trace (R1 R2 R3a R4c R3b R2 R3a R4a R7 R8 R9b R3c R5b R7 R8 R11)');
  check(p.steps.every((s) => s.second && s.second.agent !== s.agent), 'every step has two roles, played by two different agents');
  same([p.cur, p.cur2, p.term, p.colours], [0, 0, [true, true], [3, 3, 3]], 'both stopped on vertex 0, every vertex fin');
  const shown = panel(), text = shown.replace(/<[^>]+>/g, '');
  check(shown.includes('Explored in this play (paper model)') && text.includes('both agents stopped on the start vertex 0') && !text.includes('which agent is activated'), 'the banner says that both agents stopped on the start');
  P.render();
  const ledger = String(element('#ledger tbody').innerHTML);
  check(ledger.split('<tr').length - 1 === 32 && ledger.includes('· R4c') && ledger.includes('→ partner') && ledger.includes('■ stop'), 'the ledger has two rows for each of the 16 steps, tags the cases and shows partner moves and stops');
  P.undo();
  check(p.done === null && p.steps.length === 15 && p.term[0] === false && p.term[1] === false && p.pending && p.pending.rule === 19, 'undo after the last step brings both agents back, about to stop together');
  P.stepOnce(true);
  same([p.done && p.done.kind, p.steps.length], ['stopped', 16], 'and stepping again stops again');
}
// a move the adversary chooses: in the diamond from the tip 2 the first step may serve 0 or 1, and it is the second role (agent B) that goes
setup({ k: 4, def: 'a2c4', graph: '4 2 0-1,0-2,0-3,1-2,1-3' });
{
  const p = P.state.play;
  same(p.pending.options, [0, 1], 'the first step from the degree-2 start 2: the adversary may serve 0 or 1');
  P.stepOnce(false);
  same(p.steps.length, 0, 'Step waits for your choice as the adversary');
  P.applyChoice(0); // the adversary's click on vertex 0
  same([p.steps.length, p.cur, p.cur2, p.steps[0].second.next, p.steps[0].next], [1, 2, 0, 0, null], 'the vertex served goes to the role that moves to a colour (agent B), while agent A stays');
  same([p.colours[2], p.colours[0], p.pending.rule], [1, 0, 2], 'the start became head, and the next case is R2');
  P.undo();
  same([p.steps.length, p.cur, p.cur2], [0, 2, 2], 'undo takes both agents back');
  P.stepOnce(true);
  same(p.steps.length, 1, 'Auto step chooses for it');
}
setup({ k: 4, def: 'a2c4', graph: '4 2 0-1,0-2,0-3,1-2,1-3' });
{
  const p = P.state.play;
  const found = P.engine(P.requestText('exact', { cap: 1000000 }));
  same([found.status, found.agents, found.positions, found.trace.stopped_at], ['explores', 2, 81, 2], 'the diamond from a tip: the engine explores it against every adversary');
  P.loadReplay(found.trace); r = run(300);
  const pl = P.state.play;
  same([pl.done.kind, P.playPaperStatus(pl).outcome, pl.steps.map((s) => s.rule)], ['stopped', 'explores', found.trace.steps.map((s) => s.rule)], "the replay follows the engine's execution case by case and ends in the same place");
  same(pl.steps.map((s) => s.second.next), found.trace.steps.map((s) => s.second.next), 'with the same vertices served to the second role');
}
// random graphs of every size and family: two agents running A_2x4 explore them in the page
{
  const generate2 = (family, n) => { element('#rfam').value = family; element('#rn').value = String(n); alerts.length = 0; P.makeRandomGraph(); return alerts.length === 0; };
  Object.assign(P.state, { k: 4, def: 'a2c4' });
  let plays = 0;
  for (const family of ['any', 'ktf', 'tree', 'cycle']) for (const n of [3, 4, 5, 6, 9, 12, 20]) {
    check(generate2(family, n), `${family} n=${n}: generated`);
    const ex = P.engine(P.requestText(n <= 6 ? 'exact' : 'play', n <= 6 ? { cap: 5000000 } : { budget: 100000 }));
    same(ex.status, 'explores', `${family} n=${n}: the engine says A_2x4 explores ${P.state.edges.map(([u, v]) => u + '-' + v).join(',')}`);
    run(5000);
    same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], `${family} n=${n}: the page's own play with A_2x4 explores`);
    plays++;
  }
  check(plays >= 25, `${plays} random graphs played with A_2x4`);
}
// 17. the nine graphs of a figure, (a) to (i), tried through the page with A_2x4: for each the engine's exact search (every adversary) explores
//     it from every start vertex and stops on the start, and the page's own play from the start the figure marks ends with both agents stopped
//     on it and every vertex visited.  (c) is Sketch II, loaded as the preset: the two agents stay.
{
  const FIG = {
    a: '9 2 0-4,1-4,1-5,2-5,2-6,3-7,3-8,4-5,6-7,6-8,7-8',
    b: '13 0 0-1,0-6,0-12,1-2,1-7,2-3,2-8,3-4,3-9,4-5,4-10,5-11,6-7,7-8,8-9,9-10,10-11',
    c: null,
    d: '7 0 0-1,0-5,1-2,1-5,2-3,2-5,3-4,3-5,4-5,4-6',
    e: '8 0 0-1,0-5,0-7,1-2,1-5,2-3,2-5,3-4,3-5,4-5,4-6',
    f: '10 0 0-1,0-4,0-8,1-2,1-5,2-3,2-6,3-7,4-5,5-6,6-7,7-9',
    g: '6 2 0-2,1-3,1-5,2-4,2-5,3-4,3-5,4-5',
    h: '6 0 0-4,1-5,2-4,2-5,3-4,3-5',
    i: '7 0 0-1,0-2,0-3,1-2,1-3,1-4,1-5,2-3,2-6',
  };
  Object.assign(P.state, { k: 4, def: 'a2c4', agents: 2, twoRule: 'a2c4' });
  let starts = 0;
  for (const [name, text] of Object.entries(FIG)) {
    if (text === null) P.applyPreset('sketch2'); else P.loadGraphText(text);
    same([P.state.agents, P.state.def], [2, 'a2c4'], `figure (${name}): two agents and A_2x4 stay`);
    const n = P.state.nodes.length, s0 = P.state.start;
    for (let s = 0; s < n; s++) {
      P.state.start = s; P.resetPlay();
      const ex = P.engine(P.requestText('exact', { cap: 12000000 }));
      same([ex.status, ex.trace.stopped_at], ['explores', s], `figure (${name}) from vertex ${s}: the engine explores it against every adversary`);
      starts++;
    }
    P.state.start = s0; P.resetPlay();
    run(5000);
    const p = P.state.play;
    same([p.done && p.done.kind, P.playPaperStatus(p).outcome, p.cur, p.cur2, p.vis.size, p.colours.every((c) => c === 3)], ['stopped', 'explores', s0, s0, n, true], `figure (${name}): the page's own play stops both agents on the start with every vertex visited and finished`);
  }
  check(starts >= 70, `${starts} (graph, start) pairs explored`);
}
// colours follow A_Gen6 by name: A_2x4's path (colour 2) is yellow like A_Gen6's path, its fin (3) cyan, its head pink
const legendColours = () => [...String(element('#legend').innerHTML).matchAll(/background:var\(--c(\d)\)/g)].map((m) => +m[1]);
{
  setup({ k: 4, def: 'a2c4', graph: '3 0 0-1,1-2' });
  const p = P.state.play;
  let guard = 0; while (!p.colours.includes(2) && !p.done && guard++ < 50) P.stepOnce(true);
  P.render();
  check(String(element('#svg').innerHTML).includes('fill:var(--c1)'), 'A_2x4: a path vertex is drawn yellow, as A_Gen6 draws path');
  same(legendColours(), [0, 3, 1, 2], 'A_2x4: the legend draws init, head, path and fin as A_Gen6 draws init, head1, path and fin');
  run(200); P.render();
  check(String(element('#svg').innerHTML).includes('fill:var(--c2)') && !String(element('#svg').innerHTML).includes('fill:var(--c1)'), 'A_2x4: at the end every vertex is fin, drawn cyan');
  P.setTwoRule('a2c5'); P.render();
  same(legendColours(), [0, 1, 5, 2, 3], 'A_2x5: init, path, neigh, fin and head drawn as A_Gen6 draws init, path, neigh, fin and head1');
}
// every algorithm of the papers draws a colour with one of A_Gen6's names as A_Gen6 does (a lone head as head1); A_C4's
// front is pink like a head, A_TC3's l0 and l1 and the rules without names keep their numbers
{
  P.applyAgents(1);
  for (const [def, k, want] of [['agen6', 6, [0, 1, 2, 3, 4, 5]], ['atc3', 3, [0, 1, 2]], ['ac4', 4, [0, 2, 3, 1]], ['aus5', 5, [0, 1, 5, 2, 3]], ['sigma', 5, [0, 1, 2, 3, 4]]]) {
    setup({ k, def, graph: '3 0 0-1,1-2' }); P.render();
    same(legendColours(), want, `${def}: the colours of the legend`);
  }
}
// a preset graph never changes the number of agents: with two agents it loads its graph and the agents, their rule and the colours stay
{
  Object.assign(P.state, { k: 4, def: 'a2c4', agents: 2, twoRule: 'a2c4' });
  P.applyPreset('sketch2');
  same([P.state.agents, P.state.def, P.state.k, P.state.nodes.length, P.state.play.cur, P.state.play.cur2], [2, 'a2c4', 4, 14, 0, 0], 'Sketch II with two agents: the graph is loaded, the agents, the rule A_2x4 and its four colours stay');
  calls.length = 0;
  P.applyPreset('agen6path');
  same([P.state.agents, P.state.def, P.state.k, P.state.nodes.length], [2, 'a2c4', 4, 3], 'an algorithm preset with two agents: only its graph is loaded, the rule of one agent is not applied');
  check(calls.includes('insertAdjacentHTML'), 'and a note says so');
  P.setTwoRule('a2c5'); P.applyPreset('sketch1');
  same([P.state.agents, P.state.def, P.state.k], [2, 'a2c5', 5], 'the same with A_2x5: it stays');
  run(5000);
  same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], 'and the page plays the preset graph with the two agents');
  // a preset made for two agents brings them (and its rule) when one agent is chosen; one agent with a graph preset stays one
  Object.assign(P.state, { agents: 1, def: 'sigma', k: 4, back: null });
  P.applyPreset('sketch2');
  same([P.state.agents, P.state.def, P.state.k], [1, 'sigma', 5], 'one agent chosen: a graph preset leaves it at one agent');
  P.applyPreset('a4path');
  same([P.state.agents, P.state.def, P.state.k], [2, 'a2c4', 4], 'and a preset named for two agents brings them with their rule');
}
// back to the rule A_2x5 for two agents (the rule chooser), and the choice is kept in the saved state
P.setTwoRule('a2c5');
same([P.state.def, P.state.k, P.state.twoRule], ['a2c5', 5, 'a2c5'], 'the rule chooser brings A_2x5 and its five colours back');

// 17. two agents: the colour picker chooses the rule.  Five colours bring A_2x5, four bring A_2x4, another number leaves the rule; the
//     one-agent table is not touched while two agents are chosen (with one agent, rows beyond the palette are still removed).
Object.assign(P.state, { k: 5, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map([['0.10000', { paint: 4, target: 0 }], ['0.0100', { paint: 1, target: 0 }]]), algoSrc: '', algo: null, algoError: null });
P.loadGraphText('3 0 0-1,1-2'); P.applyAgents(2);
same([P.state.agents, P.state.k, P.state.def], [2, 5, 'a2c5'], 'two agents start with five colours and A_2x5');
const hintText = () => (P.render(), String(element('#khint').textContent));
same([P.chooseColours(4), P.state.k, P.state.def, P.state.twoRule, String(element('#k').value)], [0, 4, 'a2c4', 'a2c4', '4'], 'choosing four colours with two agents brings A_2x4');
same([hintText(), P.cname(1), P.paperMode()], ['A_2x4 needs 4 colours', 'head', true], 'and the hint, the colour names and the paper model are those of A_2x4');
check(P.requestText('step', {}).includes('agents 2\n') && P.requestText('step', {}).includes('k 4\n') && P.requestText('step', {}).includes('default a2c4\n'), 'the request says two agents, four colours and A_2x4');
same([P.chooseColours(5), P.state.k, P.state.def, P.state.twoRule, String(element('#k').value)], [0, 5, 'a2c5', 'a2c5', '5'], 'choosing five colours brings A_2x5 back');
same([hintText(), P.cname(4)], ['A_2x5 needs 5 colours', 'head'], 'with its hint and its colour names');
// another number leaves the rule as it is
P.chooseColours(4); P.chooseColours(6);
same([P.state.k, P.state.def, hintText()], [6, 'a2c4', 'A_2x4 needs 4 colours (the other 2 unused)'], 'six colours leave A_2x4 in use, two of them unused');
P.chooseColours(3);
same([P.state.k, P.state.def, hintText()], [3, 'a2c4', 'A_2x4 needs 4 colours (now 3)'], 'three colours leave A_2x4 in use, with the warning that it has too few');
P.chooseColours(5); P.chooseColours(2);
same([P.state.k, P.state.def, P.state.twoRule], [2, 'a2c5', 'a2c5'], 'two colours leave A_2x5 in use');
// the one-agent table is for one agent: it is not touched, whatever the number of colours
P.chooseColours(4); P.chooseColours(2);
same([P.state.table.size, P.state.agents], [2, 2], 'with two agents the table of one agent keeps both its rows, even those that use colour 4');
// and each rule plays correctly after the colour picker brought it
for (const [colours, rule] of [[4, 'a2c4'], [5, 'a2c5']]) {
  P.chooseColours(colours); P.loadGraphText('4 0 0-1,0-2,1-3'); P.render();
  same([P.state.def, P.state.k], [rule, colours], `${rule}: chosen by ${colours} colours`);
  const ex = P.engine(P.requestText('exact', { cap: 1000000 }));
  same([ex.status, ex.agents], ['explores', 2], `${rule}: the engine explores the tree with two agents`);
  run(400);
  same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], `${rule}: the page's own play ends with both agents stopped on the start`);
}
// one agent again: the colours go back, and now rows that use colours beyond the palette are removed, as before
P.applyAgents(1);
same([P.state.agents, P.state.def, P.state.k], [1, 'sigma', 5], 'one agent again: the rule and the colours of before');
same([P.chooseColours(4), P.state.table.size, P.state.def, [...P.state.table.keys()]], [1, 1, 'sigma', ['0.0100']], 'with one agent, choosing four colours removes the row that used colour 4 and leaves the rule as it is');
same([P.chooseColours(5), P.state.def], [0, 'sigma'], 'and five colours leave the rule alone');

// 18. A_2x4n, two agents that do not communicate: the rule chooser brings it with four colours and labels it, the adversary activates one agent per
//     step (Agent 1 = A, Agent 2 = B, one ledger row per step), the hand trace of the path has 16 steps, the triangle fires all 13 rules, the
//     presets bring it, the colour picker keeps it at four colours, and the engine's exact search is replayed.
check(html.includes('<option value="a2c4">A_2x4 · act together · four colours · communicating</option>') && html.includes('<option value="a2c4n">A_2x4n · separate rules · four colours · non communicating</option>'), 'the rule chooser labels A_2x4 as communicating and A_2x4n as non communicating');
Object.assign(P.state, { k: 4, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map(), algoSrc: '', algo: null, algoError: null });
P.loadGraphText('3 0 0-1,1-2'); P.applyAgents(2); P.setTwoRule('a2c4n'); P.save(); P.loadGraphText('3 0 0-1,1-2');
same([P.state.agents, P.state.k, P.state.def, P.paperMode(), P.cname(1), P.cname(3)], [2, 4, 'a2c4n', true, 'head', 'fin'], 'choosing the rule A_2x4n brings four colours, which it names');
check(P.requestText('step', {}).includes('agents 2\n') && P.requestText('step', {}).includes('default a2c4n\n') && !P.requestText('step', {}).includes('table\n'), 'the request says two agents and the rule A_2x4n, and sends no table');
P.render();
same(String(element('#khint').textContent), 'A_2x4n needs 4 colours', "the colour hint is the rule's");
same(String(element('#ahint').textContent), 'two agents, separate rules (non communicating)', 'and the agents hint says that they run separate rules and do not communicate');
check(String(element('#legend').innerHTML).includes('Agent 1 (follows)') && String(element('#legend').innerHTML).includes('Agent 2 (leads)'), 'the legend names the two agents');
check(element('#rules-two').hidden === false && String(element('#two-rules tbody').innerHTML).split('<tr>').length - 1 === 13 && String(element('#two-rules tbody').innerHTML).includes('A2·H.iii') && String(element('#two-rules-h').textContent).includes('13 rules') && String(element('#two-intro').innerHTML).includes('non communicating'), 'the Rules tab shows the 13 rules, tagged as on the sheet, and says non communicating');
{
  const p = P.state.play;
  same([p.pending.joint, p.pending.agent, p.pending.rule, p.pending.row, p.pending.options], [undefined, 1, 5, '0.1000@h', [1]], 'the first step: Agent 2 (agent B) applies its start rule; Agent 1 has nothing to do');
  r = run(100);
  same([p.done.kind, r.steps, P.playPaperStatus(p).outcome], ['stopped', 16, 'explores'], 'the path 0-1-2 ends after the 16 steps of the hand trace, with both agents stopped on the start');
  same(p.steps.map((s) => s.rule), [5, 6, 1, 8, 6, 1, 2, 3, 9, 13, 2, 3, 9, 13, 4, 10], 'the rule numbers of the hand trace');
  same(p.steps.map((s) => s.agent), [1, 1, 0, 1, 1, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 1], 'Agent 2 leads and Agent 1 follows: who acts at each step');
  check(p.steps.every((s) => !s.second), 'one agent acts per step');
  same([p.cur, p.cur2, p.term, p.colours], [0, 0, [true, true], [3, 3, 3]], 'both stopped on vertex 0, every vertex fin');
  const shown = panel(), text = shown.replace(/<[^>]+>/g, '');
  check(shown.includes('Explored in this play (paper model)') && text.includes('both agents stopped on the start vertex 0') && text.includes('including which agent is activated'), 'the banner says that both agents stopped on the start');
  P.render();
  const ledger = String(element('#ledger tbody').innerHTML);
  check(ledger.split('<tr').length - 1 === 16 && ledger.includes('· A2·H.iii') && ledger.includes('→ partner') && ledger.includes('■ stop'), 'the ledger has one row for each of the 16 steps, tags the rules and shows partner moves and stops');
  P.undo();
  check(p.done === null && p.steps.length === 15 && p.term[0] === true && p.term[1] === false && p.pending && p.pending.rule === 10, 'undo after the last step brings Agent 2 back, about to stop (Agent 1 stopped one step earlier)');
  P.stepOnce(true);
  same([p.done && p.done.kind, p.steps.length], ['stopped', 16], 'and stepping again stops again');
}
// the triangle: the smallest graph on which every rule fires (the probed vertex touches the path twice, is marked head, and the mark is cleaned up)
setup({ k: 4, def: 'a2c4n', graph: '3 0 0-1,1-2,0-2' });
{
  const p = P.state.play;
  run(300);
  same([p.done.kind, P.playPaperStatus(p).outcome], ['stopped', 'explores'], 'the triangle is explored');
  same([...new Set(p.steps.map((s) => s.rule))].sort((x, y) => x - y), [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13], 'all 13 rules fire on the triangle');
}
// a move the adversary chooses: in the diamond from the tip 2 the first step may serve 0 or 1, and Agent 2 (agent B) is the one that moves
setup({ k: 4, def: 'a2c4n', graph: '4 2 0-1,0-2,0-3,1-2,1-3' });
{
  const p = P.state.play;
  same(p.pending.options, [0, 1], 'the first step from the degree-2 start 2: the adversary may serve 0 or 1');
  P.stepOnce(false);
  same(p.steps.length, 0, 'Step waits for your choice as the adversary');
  P.applyChoice(0);
  same([p.steps.length, p.cur, p.cur2, p.steps[0].next, p.colours[2]], [1, 2, 0, 0, 2], 'the vertex served goes to Agent 2 (B) while Agent 1 (A) stays, and the start became path');
  P.undo();
  same([p.steps.length, p.cur, p.cur2], [0, 2, 2], 'undo takes the agent back');
  P.stepOnce(true);
  same(p.steps.length, 1, 'Auto step chooses for it');
  const found = P.engine(P.requestText('exact', { cap: 1000000 }));
  same([found.status, found.agents, found.positions, found.trace.stopped_at], ['explores', 2, 67, 2], 'the diamond from a tip: the engine explores it against every adversary (67 positions, as the independent checker counts)');
  setup({ k: 4, def: 'a2c4n', graph: '4 2 0-1,0-2,0-3,1-2,1-3' });
  P.loadReplay(found.trace); r = run(300);
  const pl = P.state.play;
  same([pl.done.kind, P.playPaperStatus(pl).outcome, pl.steps.map((s) => s.rule)], ['stopped', 'explores', found.trace.steps.map((s) => s.rule)], "the replay follows the engine's execution rule by rule and ends in the same place");
}
// the presets bring two agents, the rule and four colours, and each explores in the page
for (const name of ['a4npath', 'a4ntri', 'a4ntail', 'a4ndiamond', 'a4nwheel']) {
  Object.assign(P.state, { k: 5, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map(), algoSrc: '', algo: null, algoError: null });
  P.applyPreset(name); P.resetPlay(); P.render();
  same([P.state.agents, P.state.def, P.state.k], [2, 'a2c4n', 4], `preset ${name}: two agents, the rule A_2x4n and four colours`);
  run(5000);
  same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], `preset ${name}: the page's own play explores`);
}
// the colour picker keeps the rule at four colours, and five colours bring A_2x5 (the other four-colour rule would not come back by itself: A_2x4 is the first to fit)
P.setTwoRule('a2c4n');
same([P.chooseColours(4), P.state.k, P.state.def, P.state.twoRule], [0, 4, 'a2c4n', 'a2c4n'], 'choosing four colours leaves A_2x4n in use');
same([P.chooseColours(5), P.state.def], [0, 'a2c5'], 'five colours bring A_2x5');
P.setTwoRule('a2c4n'); P.chooseColours(6);
same([P.state.k, P.state.def, hintText()], [6, 'a2c4n', 'A_2x4n needs 4 colours (the other 2 unused)'], 'six colours leave A_2x4n in use, two of them unused');
P.chooseColours(3);
same([P.state.k, P.state.def, hintText()], [3, 'a2c4n', 'A_2x4n needs 4 colours (now 3)'], 'three colours leave A_2x4n in use, with the warning that it has too few');
// random graphs of every size and family: two agents running A_2x4n explore them in the page
{
  const generate2 = (family, n) => { element('#rfam').value = family; element('#rn').value = String(n); alerts.length = 0; P.makeRandomGraph(); return alerts.length === 0; };
  Object.assign(P.state, { k: 4, def: 'a2c4n', agents: 2, twoRule: 'a2c4n' });
  let plays = 0;
  for (const family of ['any', 'ktf', 'tree', 'cycle']) for (const n of [3, 4, 5, 6, 9, 12, 20]) {
    check(generate2(family, n), `${family} n=${n}: generated`);
    const ex = P.engine(P.requestText(n <= 6 ? 'exact' : 'play', n <= 6 ? { cap: 5000000 } : { budget: 100000 }));
    same(ex.status, 'explores', `${family} n=${n}: the engine says A_2x4n explores ${P.state.edges.map(([u, v]) => u + '-' + v).join(',')}`);
    run(5000);
    same([P.state.play.done && P.state.play.done.kind, P.playPaperStatus(P.state.play).outcome], ['stopped', 'explores'], `${family} n=${n}: the page's own play with A_2x4n explores`);
    plays++;
  }
  check(plays >= 25, `${plays} random graphs played with A_2x4n`);
}
// one agent again: the colours and the rule of before come back (the page must not take A_2x4n for a one-agent rule)
Object.assign(P.state, { k: 5, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map(), algoSrc: '', algo: null, algoError: null });
P.applyAgents(2); P.setTwoRule('a2c4n'); P.applyAgents(1);
same([P.state.agents, P.state.def, P.state.k], [1, 'sigma', 5], 'one agent again after A_2x4n: the rule and the colours of before');
// two agents again: the rule they ran last comes back with exactly its colours, whatever one agent had (here five, then six, then two)
P.applyAgents(2);
same([P.state.agents, P.state.def, P.state.k, hintText()], [2, 'a2c4n', 4, 'A_2x4n needs 4 colours'], 'two agents again after one agent with five colours: A_2x4n and its four colours, none unused');
for (const [rule, k1] of [['a2c5', 6], ['a2c4', 6], ['a2c4n', 2], ['a2c5', 2]]) {
  const need = { a2c5: 5, a2c4: 4, a2c4n: 4 }[rule];
  P.setTwoRule(rule); P.applyAgents(1); P.chooseColours(k1); P.applyAgents(2);
  same([P.state.def, P.state.k], [rule, need], `${rule} after one agent with ${k1} colours: its own ${need} colours`);
  P.applyAgents(1);
  same(P.state.k, k1, `and one agent gets its ${k1} colours back`);
  P.applyAgents(2);
}
// the embedding API (setRule, and the rule/agents URL parameters) takes every two-agent rule, A_2x4n too
for (const rule of ['a2c5', 'a2c4', 'a2c4n']) {
  Object.assign(P.state, { k: 6, def: 'sigma', agents: 1, back: null, twoRule: 'a2c5', table: new Map(), algoSrc: '', algo: null, algoError: null });
  P.frameRule(rule, undefined, undefined, 2);
  same([P.state.agents, P.state.def, P.state.twoRule, P.state.k], [2, rule, rule, rule === 'a2c5' ? 5 : 4], `setRule ${rule} with two agents: the rule and its colours`);
}
{
  let refused = ''; try { P.frameRule('agen6', undefined, undefined, 2); } catch (err) { refused = err.message; }
  same(refused, 'two agents run a2c5, a2c4 or a2c4n', 'setRule refuses a one-agent rule for two agents and names the three it takes');
}
// setRule's k with two agents goes through the colours box: five colours are A_2x5, four A_2x4 (or A_2x4n in use), another number
// leaves the rule; a k that would choose another rule than the one asked for is refused, and then nothing changes
{
  const two = (rule) => Object.assign(P.state, { k: COLOUR_NEED_N[rule], def: rule, agents: 2, twoRule: rule, back: null });
  const COLOUR_NEED_N = { a2c5: 5, a2c4: 4, a2c4n: 4 };
  two('a2c4'); P.frameRule(undefined, 5);
  same([P.state.def, P.state.k], ['a2c5', 5], 'setRule k 5 with A_2x4 in use: A_2x5, as the colours box does');
  two('a2c5'); P.frameRule(undefined, 4);
  same([P.state.def, P.state.k], ['a2c4', 4], 'setRule k 4 with A_2x5 in use: A_2x4');
  two('a2c4n'); P.frameRule(undefined, 4);
  same([P.state.def, P.state.k], ['a2c4n', 4], 'setRule k 4 with A_2x4n in use: A_2x4n stays');
  two('a2c4'); P.frameRule('a2c4', 6, undefined, 2);
  same([P.state.def, P.state.k], ['a2c4', 6], 'setRule a2c4 with k 6: allowed, two colours unused, as in the colours box');
  two('a2c4n'); P.frameRule('a2c4', 4, undefined, 2);
  same([P.state.def, P.state.k], ['a2c4', 4], 'setRule a2c4 with k 4 from A_2x4n');
  two('a2c4n'); let refused = '';
  try { P.frameRule('a2c4', 5, undefined, 2); } catch (err) { refused = err.message; }
  same([refused, P.state.def, P.state.k], ['with two agents, k 5 goes with a2c5, not a2c4', 'a2c4n', 4], 'setRule a2c4 with k 5 is refused and changes nothing');
  Object.assign(P.state, { k: 6, def: 'sigma', agents: 1, back: null, twoRule: 'a2c4n' }); refused = '';
  try { P.frameRule('a2c5', 4, undefined, 2); } catch (err) { refused = err.message; }
  same([refused, P.state.agents, P.state.k], ['with two agents, k 4 goes with a2c4, not a2c5', 1, 6], 'from one agent, a refused setRule leaves one agent and its colours');
}
// a state saved before two agents brought exactly their colours (A_2x4n with five) is brought into line when it is restored
{
  P.loadGraphText('3 0 0-1,1-2');
  Object.assign(P.state, { k: 5, def: 'a2c4n', agents: 2, twoRule: 'a2c4n', back: { k: 5, def: 'sigma', algoSrc: '' } });
  P.save(); P.state.k = 3;
  same([P.restore(), P.state.agents, P.state.def, P.state.k], [true, 2, 'a2c4n', 4], 'restoring two agents with A_2x4n and five colours gives four');
  Object.assign(P.state, { k: 6, def: 'a2c4', agents: 2, twoRule: 'a2c4' }); P.save(); P.state.k = 3;
  same([P.restore(), P.state.def, P.state.k], [true, 'a2c4', 6], 'six colours with A_2x4 (two unused, as the colours box allows) stay');
}

// A manual step still works with exact/play-only assumptions selected.
{
  P.loadGraphText('3 0 0-1,1-2');
  Object.assign(P.state, { k: 5, def: 'a2c5', agents: 2, timing: 'sync', faults: 'crash:1:3', whiteboard: 16 });
  check(P.requestText('exact').includes('timing sync\n'), 'sync is sent explicitly for exact search');
  check(!/^(timing|faults|whiteboard) /m.test(P.requestText('step')), 'manual two-agent steps omit run assumptions');
  P.resetPlay();
  P.stepOnce(true);
  same(P.state.play.steps.length, 1, 'manual two-agent step advances with run assumptions selected');
}

console.log(bad === 0 ? 'page play ok (the real page script, the real engine)' : `${bad} problem(s)`);
process.exitCode = bad === 0 ? 0 : 1; // not process.exit(): it can cut off piped output (and trips a libuv assertion on Windows)
