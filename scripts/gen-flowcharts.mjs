#!/usr/bin/env node
/* Generate MobileAutomata flowcharts from one set of chart definitions:
 *
 *   docs/flowcharts.md   Mermaid charts, each followed by the Rust source of every named function
 *   site/docs.html       Interactive themed SVG flowchart page (copied to docs/docs.html & docs/how-it-works.html)
 *
 *   node scripts/gen-flowcharts.mjs           # write both files
 *   node scripts/gen-flowcharts.mjs --check   # fail if either is out of date
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const REPO_URL = "https://github.com/drdebmath/MobileAutomata/blob/main";

const DMA_SIM = "dma/dma-wasm/src/sim.rs";
const DMA_PHI = "dma/dma-wasm/src/phi.rs";
const DMA_TEMP = "dma/dma-wasm/src/temporal.rs";
const WB_LIB = "workbench/game-wasm/src/lib.rs";
const TH_HUNT = "treasure/treasure-wasm/src/hunt.rs";
const TH_GEO = "treasure/treasure-wasm/src/geometric.rs";

const len = (s) => [...s].length;
function esc(s, quote = true) {
  s = s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  return quote ? s.replaceAll('"', "&quot;").replaceAll("'", "&#x27;") : s;
}
function fmt(x, d = 1) {
  const k = d === 0 ? 2 : 4;
  if (Number.isInteger(x * k) && !Number.isInteger((x * k) / 2)) {
    const t = x * 10 ** d;
    const lo = Math.floor(t);
    return ((lo % 2 === 0 ? lo : lo + 1) / 10 ** d).toFixed(d);
  }
  return x.toFixed(d);
}

const node = (id, title, col, row, kind = "step", func = null, sub = null, desc = "") =>
  ({ id, title, col, row, kind, func, sub, desc });
const edge = (from, to, label = null, route = "auto") => ({ from, to, label, route });

const CHARTS = [
  {
    id: "dma-step",
    title: "DMA step function",
    short: "How a memoryless pebble automaton executes one transition",
    blurb: "Each call to Sim::step() selects the next live agent in round-robin order, reads (entry port, degree, pebble), looks up Φ, checks temporal edge availability, updates pebbles, and tests halting conditions.",
    notes: [
      "Multi-agent teams share vertex pebbles and visited marks while maintaining independent entry ports and pebble budgets.",
      "If a temporal schedule marks the chosen edge unavailable in this round, the activation is consumed and the agent stays put.",
      "Invalid exit ports or unmet termination rules retire the agent cleanly via Sim::retire().",
    ],
    lanes: ["rows", [["Select & read", 0, 2], ["Apply Φ & check link", 3, 5], ["Move & terminate", 6, 7]]],
    nodes: [
      node("d_start", "Activate next agent", 1, 0, "entry", [DMA_SIM, "step"], "Sim::step()",
        "Advances round-robin to the next non-halted agent in the team and dispatches to step_inner()."),
      node("d_term", "Already halted?", 1, 1, "decision", null, "terminated",
        "If every agent has halted (or the global termination rule already fired), returns immediately."),
      node("d_done0", "Return halted snapshot", 2, 1, "end", null, "no-op",
        "No state changes once the run has terminated."),
      node("d_read", "Read (p, d, b) & lookup Φ", 1, 2, "step", [DMA_SIM, "step_inner"], "step_inner()",
        "At the start uses Φ.start; otherwise looks up (degree, entry port, vertex pebble bit) in Φ.trans."),
      node("d_avail", "Exit edge available?", 1, 3, "decision", [DMA_TEMP, "available"], "Dynamics::available()",
        "Checks static, 1-interval, or custom temporal schedule for the outgoing port in the current round-robin sweep."),
      node("d_wait", "Blocked by temporal schedule", 0, 3, "out", null, "stay put",
        "Consumes one activation while leaving position, entry port, and pebbles unchanged."),
      node("d_peb", "Apply drop / pick / abstain", 1, 4, "step", null, "update pebble budget",
        "Drops a pebble if carrying one on an empty vertex; picks up if vertex holds a pebble; otherwise abstains."),
      node("d_port", "Valid outgoing port?", 1, 5, "decision", null, "directed & label check",
        "Verifies the chosen exit port exists on the current vertex and respects directed edge orientation."),
      node("d_retire", "Retire agent", 2, 5, "out", [DMA_SIM, "retire"], "Sim::retire()",
        "Halts this agent with an invalid-port message without terminating active peers."),
      node("d_move", "Traverse edge & mark visited", 1, 6, "step", null, "update cur & entry",
        "Moves the agent across the port-labelled edge, sets its new entry port, and records the visit."),
      node("d_halt", "Termination rule met?", 1, 7, "end", null, "all-pebbled · return · exhausted",
        "Checks the active termination condition and returns StepResult."),
    ],
    edges: [
      edge("d_start", "d_term"),
      edge("d_term", "d_done0", "yes"),
      edge("d_term", "d_read", "no"),
      edge("d_read", "d_avail"),
      edge("d_avail", "d_wait", "no"),
      edge("d_avail", "d_peb", "yes"),
      edge("d_peb", "d_port"),
      edge("d_port", "d_retire", "no"),
      edge("d_port", "d_move", "yes"),
      edge("d_move", "d_halt"),
    ],
  },
  {
    id: "dma-phi",
    title: "DMA Φ table construction",
    short: "How basic and priority walks build transition tables",
    blurb: "Phi::build() constructs the deterministic transition map Φ(d, p, b) → (exit port, action) for every vertex degree present in the graph, supporting basic rotor walks and priority walks σ(δ, p, q).",
    notes: [
      "Basic walk cycles exit ports as (p + 1) mod d.",
      "Priority walk σ(δ, p, q) reorders ports at degree δ so that port q is visited last in the cyclic order starting from p.",
      "Individual entries can then be overridden interactively or via `set` commands.",
    ],
    lanes: ["rows", [["Dispatch", 0, 1], ["Strategy builders", 2, 4]]],
    nodes: [
      node("p_in", "Build Φ from strategy", 1, 0, "entry", [DMA_PHI, "build"], "phi::build()",
        "Receives the strategy name, the set of degrees in the graph, and strategy parameters."),
      node("p_kind", "Basic or priority walk?", 1, 1, "decision", null, "strategy key",
        "Dispatches between basic / basicPebble and priority / priorityPebble."),
      node("p_basic", "Build basic rotor table", 0, 2, "step", [DMA_PHI, "basic_walk"], "basic_walk()",
        "Maps each (d, p, b) to exit port (p + 1) mod d, dropping a pebble on empty vertices when pebbles are enabled."),
      node("p_prio", "Build priority walk σ(δ,p,q)", 2, 2, "step", [DMA_PHI, "priority_walk"], "priority_walk()",
        "Uses basic_walk() for other degrees and installs the priority cycle on degree δ."),
      node("p_cyc", "Compute priority cycle", 2, 3, "step", [DMA_PHI, "priority_cycle"], "priority_cycle()",
        "Constructs the permutation of 0..d−1 that visits q last after entering from p."),
      node("p_out", "Return Phi map", 1, 4, "end", null, "Phi { start, trans }",
        "The resulting table drives Sim::step() and populates the editable Φ panel."),
    ],
    edges: [
      edge("p_in", "p_kind"),
      edge("p_kind", "p_basic", "basic"),
      edge("p_kind", "p_prio", "priority"),
      edge("p_prio", "p_cyc"),
      edge("p_basic", "p_out", null, "elbow"),
      edge("p_cyc", "p_out", null, "elbow"),
    ],
  },
  {
    id: "wb-step",
    title: "Workbench round & adversary",
    short: "How a colour-exploration step reads, paints, and lets the adversary choose",
    blurb: "In Colour Exploration, the agent observes its own vertex colour and the multiset of neighbour colours via row_at(), looks up an action (table, compiled code, or built-in paper formula), and lets the adversary pick among tied target-colour neighbours.",
    notes: [
      "Hand-defined table rows always take precedence over compiled JavaScript code and built-in formulas.",
      "When optional vertex whiteboards are enabled, guarded rows own.bag@read match exact whiteboard values before unguarded fallbacks.",
      "Directed edges restrict outgoing neighbours in options() while preserving the underlying connected graph.",
    ],
    lanes: ["rows", [["Observe", 0, 1], ["Decide rule", 2, 3], ["Adversary choice", 4, 5]]],
    nodes: [
      node("w_row", "Read local colour bag", 1, 0, "entry", [WB_LIB, "row_at"], "row_at()",
        "Reads own vertex colour and counts neighbours of each colour 0..k−1 into a compact Row."),
      node("w_ans", "Look up rule action", 1, 1, "step", [WB_LIB, "answer"], "Rule::answer()",
        "Checks table entries first, then built-in formula (A_Gen6, A_TC3, A_C4, A_US5, sweep, etc.)."),
      node("w_def", "Action defined?", 1, 2, "decision", null, "Answer::Action",
        "If undefined, interactive play pauses and prompts the user to define the row."),
      node("w_undef", "Prompt user to define row", 0, 2, "out", null, "undefined row",
        "Lets rules be constructed incrementally while stepping."),
      node("w_opts", "Find candidate neighbours", 1, 3, "step", [WB_LIB, "options"], "options()",
        "Lists all outgoing neighbours currently carrying the rule's target colour."),
      node("w_auto", "Adversary selects destination", 1, 4, "step", [WB_LIB, "auto_choice"], "auto_choice()",
        "Manual click or heuristic adversary (pushing away from unvisited frontier via frontier_distances())."),
      node("w_done", "Paint vertex & move", 1, 5, "end", [WB_LIB, "paint"], "paint() · step complete",
        "Updates vertex colour (and whiteboard if active), moves the agent, and checks coverage/return/stop."),
    ],
    edges: [
      edge("w_row", "w_ans"),
      edge("w_ans", "w_def"),
      edge("w_def", "w_undef", "no"),
      edge("w_def", "w_opts", "yes"),
      edge("w_opts", "w_auto"),
      edge("w_auto", "w_done"),
    ],
  },
  {
    id: "wb-exact",
    title: "Workbench exact adversarial search",
    short: "Exhaustive game-graph exploration over every adversarial choice",
    blurb: "exact_game() enumerates every reachable configuration (colouring, agent position, visited set, and optional whiteboard) up to a position cap, proving either that the rule explores against EVERY adversary or producing a concrete trapping execution.",
    notes: [
      "Under the paper model (Definition 1), exploration requires coverage (all vertices visited), return (stopping on start), and termination (explicit stop).",
      "Under two-agent async timing, exact search branches over which enabled agent activates as well as over tied neighbour choices.",
      "Any winning adversary strategy (or longest obstruction when exploring) is returned as a replayable Trace.",
    ],
    lanes: ["rows", [["Build game graph", 0, 2], ["Backward induction", 3, 4]]],
    nodes: [
      node("e_in", "Start exact game", 1, 0, "entry", [WB_LIB, "exact_game"], "exact_game()",
        "Initialises BFS from the all-white start configuration with a position limit (cap)."),
      node("e_succ", "Expand adversarial successors", 1, 1, "step", [WB_LIB, "successors"], "successors()",
        "Generates one successor position for every valid adversary tie-break choice."),
      node("e_cap", "Cap or undefined hit?", 1, 2, "decision", null, "positions > cap",
        "Stops cleanly with Overflow or Undefined (plus path to the missing row)."),
      node("e_abort", "Return overflow / undefined", 2, 2, "out", null, "partial verdict",
        "Allows raising the cap, switching to random walks, or defining the missing row."),
      node("e_win", "Check winning / losing positions", 1, 3, "step", [WB_LIB, "won"], "Rule::won()",
        "Marks terminal winning positions and propagates backward; any cycle or bad stop is a win for the adversary."),
      node("e_res", "Return verdict & trace", 1, 4, "end", [WB_LIB, "walks"], "Explores / Fails + Trace",
        "Returns either a proof of universal exploration (with longest obstruction) or a counterexample trace."),
    ],
    edges: [
      edge("e_in", "e_succ"),
      edge("e_succ", "e_cap"),
      edge("e_cap", "e_abort", "yes"),
      edge("e_cap", "e_win", "no"),
      edge("e_win", "e_res"),
    ],
  },
  {
    id: "th-step",
    title: "Treasure Hunt (graph & geometric)",
    short: "Doubling exploration sequences on graphs and multi-agent geometric search",
    blurb: "On port-labelled graphs, Run::step() follows doubling-size exploration sequences (N = 1, 2, 4, …) leaving via port (p + x) mod d, with optional delayed/moving treasure. In geometric mode, geometric::run() simulates multi-agent cow-path line and square-spiral plane search with communication and faults.",
    notes: [
      "Delayed treasure becomes discoverable only once moves / ticks ≥ treasure_delay.",
      "Moving treasure relocates periodically via forward, bounce, or seeded random moves before checking for a meeting.",
      "Geometric search tracks honest physical discovery separately from confirmed and unverified claims under face-to-face, range, sender/receiver, or wireless communication.",
    ],
    lanes: ["rows", [["Graph sequence step", 0, 3], ["Geometric tick loop", 4, 6]]],
    nodes: [
      node("t_start", "Graph step", 1, 0, "entry", [TH_HUNT, "step"], "Run::step()",
        "Reads the next term x from the current phase N exploration sequence."),
      node("t_port", "Compute exit port", 1, 1, "step", [TH_HUNT, "term"], "(p + x) mod deg",
        "Leaves the current vertex by port (entry + term) mod degree and records arrival port."),
      node("t_move", "Relocate treasure if due", 1, 2, "step", [TH_HUNT, "move_treasure"], "Run::move_treasure()",
        "After treasure_delay, moves the treasure every period moves before checking capture."),
      node("t_hit", "Found treasure or double N", 1, 3, "end", null, "N ← 2N at phase end",
        "Halts on capture; otherwise advances the phase to 2N when the current sequence ends."),
      node("t_geo", "Geometric search run", 1, 4, "entry", [TH_GEO, "run"], "geometric::run()",
        "Simulates up to 16 agents with distinct speeds on the 1D line or 2D plane."),
      node("t_adv", "Advance agents & target", 1, 5, "step", [TH_GEO, "advance"], "Agent::advance()",
        "Executes simultaneous unit substeps along cow-path or square-spiral routes (or seeded Byzantine walk)."),
      node("t_obs", "Observe & communicate", 1, 6, "end", [TH_GEO, "observe"], "Search::observe()",
        "Checks physical discovery and delivers sightings under face-to-face, range, sender/receiver, or wireless communication."),
    ],
    edges: [
      edge("t_start", "t_port"),
      edge("t_port", "t_move"),
      edge("t_move", "t_hit"),
      edge("t_geo", "t_adv"),
      edge("t_adv", "t_obs"),
    ],
  },
];

// -------------------------------------------------------- source extraction --
const reEscape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
const lstrip = (s) => s.replace(/^\s+/, "");

function extract(file, name) {
  const lines = fs.readFileSync(path.join(ROOT, file), "utf-8").split(/\r?\n/);
  const start = new RegExp(`^\\s*(pub(\\([a-z]+\\))? )?(const )?fn ${reEscape(name)}\\b`);
  for (let i = 0; i < lines.length; i++) {
    if (!start.test(lines[i])) continue;
    const indent = lines[i].slice(0, lines[i].length - lstrip(lines[i]).length);
    let first = i;
    while (first > 0 && /^\s*(\/\/\/|#\[)/.test(lines[first - 1])) first--;
    for (let j = i; j < lines.length; j++) {
      if (lines[j] === indent + "}") {
        const body = lines.slice(first, j + 1).map((l) => (l.startsWith(indent) ? l.slice(indent.length) : l));
        return [first + 1, body.join("\n")];
      }
    }
    break;
  }
  console.error(`gen-flowcharts: function \`${name}\` not found in ${file}`);
  process.exit(1);
}

// ------------------------------------------------------ syntax highlighting --
const KEYWORDS = new Set(("as break const continue crate dyn else enum fn for if impl in let loop match mod move mut pub " +
  "ref return self Self static struct super trait type unsafe use where while true false Some None Ok Err").split(" "));
const TOKEN = new RegExp([
  String.raw`(?<comment>//[^\n]*|/\*[\s\S]*?\*/)`,
  String.raw`(?<string>"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])')`,
  String.raw`(?<attr>#\[[^\]\n]*\])`,
  String.raw`(?<number>\b\d[\d_]*(?:\.\d[\d_]*)?(?:[eE][+-]?\d+)?(?:f64|f32|u8|u16|u32|u64|usize|i32|i64)?\b)`,
  String.raw`(?<macro>\b[a-z_][a-z0-9_]*!)`,
  String.raw`(?<ident>\b[A-Za-z_][A-Za-z0-9_]*\b)`,
].join("|"), "g");
const TOKEN_CLASS = { comment: "com", string: "str", attr: "attr", number: "num", macro: "fn" };

function highlight(src) {
  const tokens = [];
  let pos = 0;
  for (const m of src.matchAll(TOKEN)) {
    if (m.index > pos) tokens.push([null, src.slice(pos, m.index)]);
    const text = m[0];
    const kind = Object.keys(m.groups).find((k) => m.groups[k] !== undefined);
    let cls = TOKEN_CLASS[kind] ?? null;
    const end = m.index + text.length;
    if (kind === "ident") {
      if (KEYWORDS.has(text)) cls = "kw";
      else if (/[A-Z]/.test(text[0])) cls = "ty";
      else if (src.slice(end, end + 1) === "(") cls = "fn";
    }
    tokens.push([cls, text]);
    pos = end;
  }
  tokens.push([null, src.slice(pos)]);
  const lines = [];
  let current = [];
  for (const [cls, text] of tokens) {
    text.split("\n").forEach((part, k) => {
      if (k) { lines.push(current.join("")); current = []; }
      if (part) { const e = esc(part, false); current.push(cls ? `<span class="${cls}">${e}</span>` : e); }
    });
  }
  lines.push(current.join(""));
  return lines;
}

// ---------------------------------------------------------------- layout ----
const COL = 280, ROW = 94, CARD_MIN = 176, CARD_MAX = 252, TOP_PAD = 30, CHAR = 6.9, SUB_CHAR = 6.6;
let LEFT_PAD = 0.78;

function wrap(text, limit) {
  const words = text.split(/\s+/).filter(Boolean), lines = [];
  let cur = "";
  for (const w of words) {
    if (cur && len(cur) + 1 + len(w) > limit) { lines.push(cur); cur = w; }
    else cur = `${cur} ${w}`.trim();
  }
  if (cur) lines.push(cur);
  return lines;
}
const xcol = (col) => 40 + (col + LEFT_PAD) * COL;
const yrow = (row, top) => top + row * ROW + ROW / 2;
const isBus = (e) => Array.isArray(e.route);
function leftPad(chart) {
  const buses = chart.edges.filter((e) => isBus(e) && e.route[1] < 0).map((e) => e.route[1]);
  return buses.length ? -Math.min(...buses) + 0.5 : 0.56;
}
function place(chart) {
  LEFT_PAD = leftPad(chart);
  const top = chart.lanes[0] === "cols" ? TOP_PAD : 12;
  const placed = {};
  for (const n of chart.nodes) {
    const title = wrap(n.title, 26);
    const sub = n.sub !== null ? n.sub : n.func ? `${n.func[1]}()` : null;
    const textW = Math.max(...title.map((t) => len(t) * CHAR), ...(sub ? [len(sub) * SUB_CHAR] : []));
    const w = Math.min(CARD_MAX + (n.func ? 28 : 0), Math.max(CARD_MIN, textW + 58 + (n.func ? 30 : 0)));
    const h = 22 + 17 * title.length + (sub ? 17 : 0);
    placed[n.id] = { ...n, sub, lines: title, cx: xcol(n.col), cy: yrow(n.row, top), hw: w / 2, hh: Math.max(26, h / 2) };
  }
  return [placed, top];
}
function rounded(points, r = 10) {
  const f = (x, y) => `${fmt(x)},${fmt(y)}`;
  if (points.length < 3) return "M" + points.map(([x, y]) => f(x, y)).join(" L");
  const d = [`M${f(...points[0])}`];
  for (let i = 0; i + 2 < points.length; i++) {
    const [x0, y0] = points[i], [x1, y1] = points[i + 1], [x2, y2] = points[i + 2];
    const l1 = Math.max(1e-6, Math.abs(x1 - x0) + Math.abs(y1 - y0));
    const l2 = Math.max(1e-6, Math.abs(x2 - x1) + Math.abs(y2 - y1));
    const rr = Math.min(r, l1 / 2, l2 / 2);
    const ax = x1 - (x1 - x0) / l1 * rr, ay = y1 - (y1 - y0) / l1 * rr;
    const bx = x1 + (x2 - x1) / l2 * rr, by = y1 + (y2 - y1) / l2 * rr;
    d.push(`L${f(ax, ay)} Q${f(x1, y1)} ${f(bx, by)}`);
  }
  d.push(`L${f(...points[points.length - 1])}`);
  return d.join(" ");
}
function route(a, b, how) {
  if (how === "elbow") {
    const x1 = a.cx, y1 = a.cy + a.hh, x2 = b.cx + (a.cx > b.cx ? b.hw : -b.hw);
    return [[[x1, y1], [x1, b.cy], [x2, b.cy]], [x1, (y1 + b.cy) / 2]];
  }
  if (Array.isArray(how)) {
    const bx = xcol(how[1]), s = bx > a.cx ? 1 : -1;
    return [[[a.cx + s * a.hw, a.cy], [bx, a.cy], [bx, b.cy], [b.cx + s * b.hw, b.cy]], [bx, (a.cy + b.cy) / 2]];
  }
  if (Math.abs(a.cx - b.cx) < 1) {
    const s = b.cy > a.cy ? 1 : -1;
    return [[[a.cx, a.cy + s * a.hh], [b.cx, b.cy - s * b.hh]], [a.cx, (a.cy + b.cy) / 2]];
  }
  if (Math.abs(a.cy - b.cy) < 1) {
    const s = b.cx > a.cx ? 1 : -1;
    return [[[a.cx + s * a.hw, a.cy], [b.cx - s * b.hw, b.cy]], [(a.cx + b.cx) / 2, a.cy]];
  }
  const s = b.cx > a.cx ? 1 : -1, v = b.cy > a.cy ? 1 : -1;
  const x1 = a.cx + s * a.hw, y2 = b.cy - v * b.hh;
  return [[[x1, a.cy], [b.cx, a.cy], [b.cx, y2]], [(x1 + b.cx) / 2, a.cy]];
}
function tone(label) {
  if (!label) return "plain";
  const head = label.split(/\s+/).filter(Boolean)[0].toLowerCase();
  return head === "yes" ? "yes" : head === "no" ? "no" : "plain";
}

const OVAL = '<rect x="-7.5" y="-4.5" width="15" height="9" rx="4.5" class="ic-bg"/>';
const ICONS = {
  entry: OVAL,
  step: '<rect x="-7" y="-4.8" width="14" height="9.6" rx="1" class="ic-bg"/>',
  decision: '<path d="M0,-7.2 L7.2,0 L0,7.2 L-7.2,0 Z" class="ic-bg"/>',
  end: OVAL,
  out: '<path d="M-4.3,-4.8 H8 L4.3,4.8 H-8 Z" class="ic-bg"/>',
};

function svgChart(chart) {
  const [P, top] = place(chart);
  const maxCol = Math.max(...chart.nodes.map((n) => n.col));
  const maxRow = Math.max(...chart.nodes.map((n) => n.row));
  const rightBus = Math.max(...chart.edges.filter(isBus).map((e) => e.route[1]), maxCol);
  const width = Math.trunc(xcol(Math.max(maxCol, rightBus) + 0.5) + 40);
  const height = Math.trunc(top + (maxRow + 1) * ROW + 24);
  const out = [`<svg viewBox="0 0 ${width} ${height}" data-width="${width}" data-height="${height}" role="img" aria-label="${esc(chart.title)} flowchart">`];
  out.push("<defs>" + ["plain", "yes", "no", "hot"].map((t) =>
    `<marker id="ah-${chart.id}-${t}" viewBox="0 0 10 10" refX="8.5" refY="5" markerWidth="6.5" markerHeight="6.5" orient="auto-start-reverse"><path d="M1,1 L9,5 L1,9 Z" class="ah ah-${t}"/></marker>`).join("") + "</defs>");
  const [axis, bands] = chart.lanes;
  out.push('<g class="lanes">');
  bands.forEach(([label, a, b], k) => {
    const alt = k % 2 ? " alt" : "";
    const y0 = top + a * ROW + 4, y1 = top + (b + 1) * ROW - 4;
    out.push(`<rect class="lane${alt}" x="12" y="${y0}" width="${width - 24}" height="${y1 - y0}" rx="14"/>`);
    out.push(`<text class="lane-label" x="28" y="${y0 + 20}">${esc(label.toUpperCase())}</text>`);
  });
  out.push("</g>");
  out.push('<g class="edges">');
  const chips = [];
  for (const e of chart.edges) {
    const a = P[e.from], b = P[e.to];
    const [pts, [lx, ly]] = route(a, b, e.route);
    const t = tone(e.label);
    out.push(`<path class="edge e-${t}" data-from="${e.from}" data-to="${e.to}" d="${rounded(pts)}" marker-end="url(#ah-${chart.id}-${t})" data-tone="${t}"/>`);
    if (e.label) {
      const w = 7 * len(e.label) + 16;
      chips.push(`<g class="chip c-${t}" data-from="${e.from}" data-to="${e.to}"><rect x="${fmt(lx - w / 2)}" y="${fmt(ly - 10)}" width="${w}" height="20" rx="10"/><text x="${fmt(lx)}" y="${fmt(ly + 0.5)}" dominant-baseline="middle">${esc(e.label)}</text></g>`);
    }
  }
  out.push("</g><g class=\"nodes\">");
  chart.nodes.forEach((node0, i) => {
    const step = i + 1, p = P[node0.id], { cx: x, cy: y, hw, hh } = p;
    const label = p.lines.join(" ");
    out.push(`<g class="node k-${p.kind}${p.func ? " has-code" : ""}" data-id="${p.id}" tabindex="0" role="button" aria-label="Step ${step}: ${esc(label)}">`);
    out.push(`<rect class="card" x="${fmt(x - hw)}" y="${fmt(y - hh)}" width="${fmt(2 * hw)}" height="${fmt(2 * hh)}" rx="12"/>`);
    out.push(`<rect class="bar" x="${fmt(x - hw)}" y="${fmt(y - hh + 10)}" width="4" height="${fmt(2 * hh - 20)}" rx="2"/>`);
    out.push(`<g class="icon" transform="translate(${fmt(x - hw + 22)},${fmt(y)})">${ICONS[p.kind]}</g>`);
    const tx = x - hw + 40, lines = p.lines.length + (p.sub ? 1 : 0), ty = y - (lines - 1) * 8.5;
    p.lines.forEach((line, k) => out.push(`<text class="title" x="${fmt(tx)}" y="${fmt(ty + 17 * k)}" dominant-baseline="middle">${esc(line)}</text>`));
    if (p.sub) out.push(`<text class="sub" x="${fmt(tx)}" y="${fmt(ty + 17 * p.lines.length)}" dominant-baseline="middle">${esc(p.sub)}</text>`);
    if (p.func) out.push(`<g class="code-tag" transform="translate(${fmt(x + hw - 18)},${fmt(y - hh + 13)})"><rect x="-12" y="-8" width="24" height="16" rx="5"/><text x="0" y="0.5" dominant-baseline="middle">&lt;/&gt;</text></g>`);
    out.push("</g>");
  });
  out.push('</g><g class="chips">' + chips.join("") + "</g></svg>");
  return out.join("\n");
}

function functionsOf(chart) {
  const seen = new Set(), out = [];
  for (const n of chart.nodes) {
    if (n.func && !seen.has(n.func.join("\0"))) { seen.add(n.func.join("\0")); out.push(n.func); }
  }
  return out;
}
const mermaidText = (text) => text.replaceAll('"', "#quot;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

function mermaid(chart) {
  const [P] = place(chart);
  const shapes = { entry: ["([", "])"], end: ["([", "])"], out: ["[/", "/]"], step: ["[", "]"], decision: ["{", "}"] };
  const out = ["```mermaid", "flowchart TD"];
  const [, bands] = chart.lanes;
  bands.forEach(([label, a, b], k) => {
    const members = chart.nodes.filter((n) => a <= n.row && n.row <= b);
    if (!members.length) return;
    out.push(`    subgraph lane${k}["${mermaidText(label)}"]`);
    for (const n of members) {
      const [s, e] = shapes[n.kind], sub = P[n.id].sub;
      out.push(`        ${n.id}${s}"${mermaidText(n.title)}${sub ? `<br/><small>${mermaidText(sub)}</small>` : ""}"${e}`);
    }
    out.push("    end");
  });
  for (const e of chart.edges) {
    const arrow = e.label ? ` -- "${mermaidText(e.label)}" --> ` : " --> ";
    out.push(`    ${e.from}${arrow}${e.to}`);
  }
  out.push("```");
  return out.join("\n");
}

function markdown() {
  const out = [
    "# MobileAutomata Flowcharts",
    "",
    "How the MobileAutomata Rust engines run (DMA pebble automata, Colour Exploration Workbench, and Treasure Hunt), as flowcharts followed by the exact Rust source of every named function.",
    "The interactive version is [`site/docs.html`](../site/docs.html) (served as [`docs/docs.html`](docs.html)).",
    "",
    "> Generated by [`scripts/gen-flowcharts.mjs`](../scripts/gen-flowcharts.mjs). Do not edit by hand.",
    "",
    "## Contents",
    "",
  ];
  CHARTS.forEach((c, i) => {
    const anchor = `${i + 1}. ${c.title}`.toLowerCase().replace(/[^a-z0-9 -]/g, "").replaceAll(" ", "-");
    out.push(`${i + 1}. [${c.title}](#${anchor}) — ${c.short}`);
  });
  CHARTS.forEach((c, i) => {
    out.push("", "---", "", `## ${i + 1}. ${c.title}`, "", c.blurb, "", mermaid(c), "");
    out.push(...c.notes.map((note) => `- ${note}`));
    const described = c.nodes.filter((n) => n.desc);
    if (described.length) {
      out.push("", "| Step | What happens |", "| --- | --- |");
      out.push(...described.map((n) => `| ${n.title} | ${n.desc} |`));
    }
    for (const [file, name] of functionsOf(c)) {
      const [line, src] = extract(file, name);
      out.push("", `\`${name}\` — [\`${file}:${line}\`](../${file}#L${line})`, "", "```rust", src, "```");
    }
  });
  return out.join("\n") + "\n";
}

const PAGE = `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>How it works · Mobile Automata</title>
  <meta name="description" content="Interactive flowcharts of the MobileAutomata Rust engines, with the source of every step.">
  <!-- Generated by scripts/gen-flowcharts.mjs; edits here are overwritten. -->
  <script data-theme-init>
    (() => {
      let t = "system";
      try { t = localStorage.getItem("ma-theme") || "system"; } catch {}
      if (t !== "system") document.documentElement.dataset.theme = t;
    })();
  </script>
  <link rel="stylesheet" href="kit/tokens.css">
  <link rel="stylesheet" href="kit/chrome.css">
  <link rel="stylesheet" href="docs.css">
</head>
<body class="docs">
  <header class="docs-bar">
    <a class="btn" href="./" title="All Mobile Automata simulators"><span data-icon="logo" data-size="20"></span><span class="brand-name">Mobile Automata</span></a>
    <span class="crumb">How it works</span>
    <span class="spacer"></span>
    <button id="theme" class="btn" title="Theme" aria-label="Theme"><span data-icon="moon"></span></button>
    <a class="btn outline open-sim" href="./"><span data-icon="play" data-size="14"></span>Simulators</a>
  </header>
  <div class="docs-main">
    <nav class="docs-nav" aria-label="Charts">
      <a class="sim-card" href="./">
        <span class="sim-card-icon" data-icon="play" data-size="16"></span>
        <span><span class="sim-card-title">Open the simulators</span><span class="sim-card-sub">DMA · Workbench · Treasure Hunt</span></span>
      </a>
      <div class="nav-title">Flowcharts</div>
      __NAV__
      <div class="nav-title">Legend</div>
      <ul class="legend-list">
        <li><svg width="18" height="18" viewBox="-9 -9 18 18" class="k-entry">__IC_ENTRY__</svg>Oval: where the chart starts</li>
        <li><svg width="18" height="18" viewBox="-9 -9 18 18" class="k-step">__IC_STEP__</svg>Rectangle: a step</li>
        <li><svg width="18" height="18" viewBox="-9 -9 18 18" class="k-decision">__IC_DECISION__</svg>Diamond: a question with branches</li>
        <li><svg width="18" height="18" viewBox="-9 -9 18 18" class="k-end">__IC_END__</svg>Oval: the run or step finishes</li>
        <li><svg width="18" height="18" viewBox="-9 -9 18 18" class="k-out">__IC_OUT__</svg>Slanted box: early exit</li>
        <li><span class="tag">&lt;/&gt;</span>Opens the Rust source</li>
      </ul>
      <p class="nav-foot">Generated directly from the Rust engines: the code shown is the code that runs.</p>
    </nav>
    <main class="docs-content">
__CHARTS__
    </main>
    <aside id="detail" class="docs-detail" aria-live="polite">
      <div class="detail-empty">
        <div class="detail-empty-title">Click any step</div>
        <p>to see what it does and, for steps marked <span class="tag">&lt;/&gt;</span>, the Rust code behind it. Or take the guided tour.</p>
      </div>
      <div class="detail-body" hidden>
        <div class="detail-head">
          <span id="d_kind" class="kind-chip"></span>
          <span class="spacer"></span>
          <div class="tour-ctl">
            <button id="d_prev" class="btn small" title="Previous step (←)" aria-label="Previous step"><span data-icon="chevron" data-size="14" class="flip"></span></button>
            <span id="d_pos" class="num"></span>
            <button id="d_next" class="btn small" title="Next step (→)" aria-label="Next step"><span data-icon="chevron" data-size="14"></span></button>
          </div>
          <button id="d_close" class="btn small" title="Close (Esc)" aria-label="Close"><span data-icon="close" data-size="14"></span></button>
        </div>
        <h2 id="d_title"></h2>
        <div id="d_sub" class="detail-sub"></div>
        <p id="d_desc"></p>
        <div id="d_links" class="detail-links"></div>
        <section id="d_code" hidden>
          <div class="code-head"><span id="d_file"></span><span class="spacer"></span>
            <button id="d_copy" class="btn small outline">Copy</button>
            <a id="d_github" class="btn small outline" target="_blank" rel="noopener">GitHub</a></div>
          <pre class="code"><code id="d_src"></code></pre>
        </section>
      </div>
    </aside>
  </div>
  <script id="doc-data" type="application/json">__DATA__</script>
  <script type="module" src="docs.js"></script>
</body>
</html>
`;

function page() {
  const nav = [], sections = [], data = { repo: REPO_URL, charts: {} };
  CHARTS.forEach((c, i) => {
    const k = i + 1;
    nav.push(`<a class="nav-item" href="#${c.id}" data-chart="${c.id}"><span class="nav-num">${k}</span><span><span class="nav-name">${esc(c.title)}</span><span class="nav-short">${esc(c.short)}</span></span></a>`);
    const notes = c.notes.map((n) => `<li>${esc(n)}</li>`).join("");
    sections.push(
      `<section class="chart" data-chart="${c.id}" hidden>` +
      `<div class="chart-head"><div><div class="eyebrow">Chart ${k} of ${CHARTS.length}</div><h1>${esc(c.title)}</h1>` +
      `<p class="blurb">${esc(c.blurb)}</p></div></div>` +
      `<div class="stage-wrap"><div class="stage" tabindex="0" aria-label="Chart canvas">${svgChart(c)}</div>` +
      `<div class="stage-tools">` +
      `<button class="btn primary small tour-start"><span data-icon="play" data-size="13"></span>Guided tour</button>` +
      `<span class="stage-hint">Click a step for details · drag or scroll to move · Ctrl + scroll to zoom</span>` +
      `<button class="btn small" data-zoom="out" title="Zoom out (−)" aria-label="Zoom out"><span data-icon="minus" data-size="15"></span></button>` +
      `<span class="zoom-level num">100%</span>` +
      `<button class="btn small" data-zoom="in" title="Zoom in (+)" aria-label="Zoom in"><span data-icon="plus" data-size="15"></span></button>` +
      `<button class="btn small" data-zoom="fit" title="Fit (F)" aria-label="Fit"><span data-icon="fit" data-size="15"></span></button>` +
      `</div></div>` +
      `<details class="notes" open><summary>Notes</summary><ul>${notes}</ul></details></section>`
    );
    const [P] = place(c);
    const chart = { title: c.title, order: c.nodes.map((n) => n.id), nodes: {} };
    for (const n of c.nodes) {
      const labels = {};
      for (const e of c.edges) if (e.from === n.id && e.label) labels[e.to] = e.label;
      const entry = {
        title: n.title, sub: P[n.id].sub, kind: n.kind, desc: n.desc,
        out: c.edges.filter((e) => e.from === n.id).map((e) => e.to),
        in: c.edges.filter((e) => e.to === n.id).map((e) => e.from),
        labels,
      };
      if (n.func) {
        const [file, name] = n.func;
        const [line, src] = extract(file, name);
        entry.code = { name, path: file, line, source: src, html: highlight(src) };
      }
      chart.nodes[n.id] = entry;
    }
    data.charts[c.id] = chart;
  });
  let text = PAGE;
  for (const k of Object.keys(ICONS)) text = text.replaceAll(`__IC_${k.toUpperCase()}__`, () => ICONS[k]);
  const json = JSON.stringify(data).replaceAll("</", "<\\/");
  return text.replace("__NAV__", () => nav.join("\n      ")).replace("__CHARTS__", () => sections.join("\n")).replace("__DATA__", () => json);
}

function main() {
  const outputs = { "docs/flowcharts.md": markdown(), "site/docs.html": page() };
  const check = process.argv.includes("--check");
  const stale = [];
  for (const [file, text] of Object.entries(outputs)) {
    const full = path.join(ROOT, file);
    const current = fs.existsSync(full) ? fs.readFileSync(full, "utf-8").replace(/\r\n/g, "\n") : null;
    if (check) {
      if (current !== text) stale.push(file);
    } else {
      fs.writeFileSync(full, text);
      console.log(`wrote ${file}`);
    }
  }
  if (stale.length) {
    console.log("out of date: " + stale.join(", ") + " (run node scripts/gen-flowcharts.mjs)");
    process.exit(1);
  }
  if (check) console.log("flowcharts are up to date");
}
main();
