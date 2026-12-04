// Headless Chrome UI check across all MobileAutomata pages:
//   docs/index.html, docs/dma/index.html, docs/workbench/index.html, docs/treasure/index.html
// Checks ready handles, console errors, transport buttons, settings dirty badge,
// 6-group inspector contract, side panels, shortcuts (H, T, ?), new S#20-S#25 controls,
// and light/dark screenshots.
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openBrowser } from "./lib/browser.mjs";

const OUT = process.argv[2] ?? join(tmpdir(), "ma-ui-check");
const page = await openBrowser(OUT);
const { base, send, js, sleep, shot, key, click, until, check, finish } = page;

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });

const GROUPS = ["identity", "position", "view", "memory", "next", "why"];

// 1. Index page
await send("Page.navigate", { url: `${base}/docs/` });
await until(`document.readyState === "complete" && document.querySelectorAll(".card").length === 3`, 10000);
check("index: 3 simulator cards rendered", await js(`document.querySelectorAll(".card").length === 3`));
check("index: theme button present with inline SVG", await js(`!!document.querySelector("#theme svg")`));
await shot("index-light");

// 2. DMA page
await send("Page.navigate", { url: `${base}/docs/dma/` });
await until(`!!window.dma`, 15000);
await js(`window.dma.ready`);
check("dma: ready & graph SVG rendered", await js(`!!document.querySelector("#canvas svg.dma-graph")`));
await shot("dma-light");

// Transport: step, ×10, reset
const s0 = await js(`window.dma.stats.steps`);
await click("#step_event");
const s1 = await js(`window.dma.stats.steps`);
check("dma: Step advances 1 transition", s1 === s0 + 1, `${s0} -> ${s1}`);
await click("#step_time");
const s2 = await js(`window.dma.stats.steps`);
check("dma: ×10 advances transitions", s2 > s1, `${s1} -> ${s2}`);
await click("#reset");
check("dma: Reset returns to step 0", await js(`window.dma.stats.steps === 0`));

// The timeline: going back past a change of the preset of Φ shows the preset of then (menu, settings, URL), and on again
const choose = (strategy) => js(`(() => { const a = document.getElementById("algorithm"); a.value = "${strategy}"; a.dispatchEvent(new Event("change")); return true; })()`);
const scrub = (to) => js(`(() => {
  const r = document.getElementById("tl_range"); r.value = "${to}"; r.dispatchEvent(new Event("input"));
  const menu = document.getElementById("algorithm").value;
  return { steps: window.dma.stats.steps, menu, preset: window.dma.settings.values.strategy, url: new URLSearchParams(location.search).get("strategy") };
})()`);
await choose("basicPebble");
await click("#reset");
for (let i = 0; i < 3; i++) await click("#step_event");
await choose("priority");
for (let i = 0; i < 2; i++) await click("#step_event");
const early = await scrub(1), late = await scrub(5);
check("dma: going back past a change of the preset shows the preset of then, and stepping on the later one",
  early.steps === 1 && early.menu === "basicPebble" && early.preset === "basicPebble" && early.url === "basicPebble" &&
  late.steps === 5 && late.menu === "priority" && late.preset === "priority" && late.url === "priority", JSON.stringify({ early, late }));
await choose("basicPebble");
await click("#reset");

// Φ panel toggle
await click("#toggle_phi");
check("dma: Φ side panel opens with table rows", await js(`!document.getElementById("phi_panel").hidden && document.querySelectorAll("#phi tr").length > 3`));
await click("#toggle_phi");

// Settings dirty badge ("Reset to apply")
await js(`window.dma.settings.set("agents", 2); true`);
check("dma: settings change shows Reset to apply badge", await js(`!document.getElementById("dirty").hidden`));
await click("#reset");
check("dma: Reset applies multi-agent setting & clears badge", await js(`document.getElementById("dirty").hidden && document.getElementById("hud_team_row").hidden === false`));

// Inspector 6 groups
await js(`window.dma.select(0); true`);
const dmaInspGroups = await js(`[...document.querySelectorAll("#inspector [data-group]")].map(e => e.dataset.group)`);
check("dma: inspector open with 6 standard groups", !await js(`document.getElementById("inspector").hidden`) && JSON.stringify(dmaInspGroups) === JSON.stringify(GROUPS), JSON.stringify(dmaInspGroups));
await key("Escape", "Escape", 27);
check("dma: Escape closes inspector", await js(`document.getElementById("inspector").hidden`));

// Shortcuts: H (clean), T (theme), ? (help)
await key("h", "KeyH", 72);
check("dma: H enables clean view", await js(`document.body.classList.contains("clean")`));
await key("h", "KeyH", 72);
await key("?", "Slash", 191, true);
check("dma: ? opens shortcuts overlay", await js(`!document.getElementById("shortcuts").hidden`));
await key("Escape", "Escape", 27);
check("dma: Escape closes shortcuts", await js(`document.getElementById("shortcuts").hidden`));
await js(`document.documentElement.dataset.theme = "dark"; window.dma.renderer.readTheme(); true`);
await shot("dma-dark");
await js(`delete document.documentElement.dataset.theme; true`);

// 3. Workbench page
await send("Page.navigate", { url: `${base}/docs/workbench/` });
await until(`!!window.cew`, 15000);
await js(`window.cew.ready`);
check("workbench: ready & SVG rendered", await js(`document.querySelectorAll("#svg .node").length > 0`));
await shot("workbench-light");

await click("#step_time");
check("workbench: Auto step advances step count", await js(`window.cew.stats.steps === 1`));
await click("#reset");
check("workbench: Reset restores step 0", await js(`window.cew.stats.steps === 0`));

// Side panel toggles (Rules / Analysis / Play)
await click("#toggle_rules");
check("workbench: Rules side panel activates", await js(`document.getElementById("panel-rules").classList.contains("active")`));
await click("#toggle_analysis");
check("workbench: Analysis side panel activates", await js(`document.getElementById("panel-analysis").classList.contains("active")`));
await click("#toggle_play");
check("workbench: Play side panel activates", await js(`document.getElementById("panel-play").classList.contains("active")`));

// New assumption controls (directed, whiteboard, timing, faults)
check("workbench: directed, whiteboard, timing & fault controls present", await js(`!!(document.getElementById("opt-directed") && document.getElementById("opt-whiteboard") && document.getElementById("opt-timing") && document.getElementById("opt-fault-kind"))`));

// Inspector 6 groups
await js(`window.cew.select(0); true`);
const wbInspGroups = await js(`[...document.querySelectorAll("#inspector [data-group]")].map(e => e.dataset.group)`);
check("workbench: inspector open with 6 standard groups", !await js(`document.getElementById("inspector").hidden`) && JSON.stringify(wbInspGroups) === JSON.stringify(GROUPS), JSON.stringify(wbInspGroups));
await key("Escape", "Escape", 27);

await key("h", "KeyH", 72);
check("workbench: H enables clean view", await js(`document.body.classList.contains("clean")`));
await key("h", "KeyH", 72);
await key("?", "Slash", 191, true);
check("workbench: ? opens shortcuts overlay", await js(`!document.getElementById("shortcuts").hidden`));
await key("Escape", "Escape", 27);
await js(`document.documentElement.dataset.theme = "dark"; window.cew.renderer.readTheme(); true`);
await shot("workbench-dark");
await js(`delete document.documentElement.dataset.theme; true`);

// 4. Treasure Hunt page
await send("Page.navigate", { url: `${base}/docs/treasure/` });
await until(`!!window.th`, 15000);
await js(`window.th.ready`);
check("treasure: ready & graph SVG rendered", await js(`!!document.querySelector("#canvas svg.th-graph")`));
check("treasure: competitive ratio sparkline canvas present", await js(`document.getElementById("ratio_spark").width > 0`));
await shot("treasure-light");

await click("#step_event");
check("treasure: Step advances 1 move", await js(`window.th.stats.moves === 1`));
await click("#step_time");
check("treasure: Phase advances moves", await js(`window.th.stats.moves > 1`));
await click("#reset");
check("treasure: Reset restores 0 moves", await js(`window.th.stats.moves === 0`));

// Inspector 6 groups
await js(`window.th.select(0); true`);
const thInspGroups = await js(`[...document.querySelectorAll("#inspector [data-group]")].map(e => e.dataset.group)`);
check("treasure: inspector open with 6 standard groups", !await js(`document.getElementById("inspector").hidden`) && JSON.stringify(thInspGroups) === JSON.stringify(GROUPS), JSON.stringify(thInspGroups));
await key("Escape", "Escape", 27);

// Geometric domain mode (line & plane)
await js(`const sel = document.getElementById("algorithm"); sel.value = "geo:plane"; sel.dispatchEvent(new Event("change")); true`);
await sleep(80);
check("treasure: geometric plane mode renders coordinate canvas", await js(`!!document.querySelector("#canvas svg .geo-origin")`));
await click("#step_event");
check("treasure: geometric Step advances ticks", await js(`window.th.stats.ticks === 1`));

await key("?", "Slash", 191, true);
check("treasure: ? opens shortcuts overlay", await js(`!document.getElementById("shortcuts").hidden`));
await key("Escape", "Escape", 27);
await js(`document.documentElement.dataset.theme = "dark"; window.th.renderer.readTheme(); true`);
await shot("treasure-dark");

// Geometric search in depth: line and plane, communication, faults, markers, links, and the graph mode afterwards
const geoLink = async (q) => { await send("Page.navigate", { url: `${base}/docs/treasure/?${q}` }); await until(`!!window.th`, 15000); await js(`window.th.ready`); };
const count = (sel) => js(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
await geoLink("mode=geometric&domain=line&treasure=40&speeds=1,2&communication=f2f&ticks=30");
const gLine = await js(`window.th.stats`);
check("treasure geometric line: link restores domain, speeds, communication and tick", gLine.domain === "line" && gLine.agents === 2 && gLine.communication === "f2f" && gLine.ticks === 30, JSON.stringify(gLine));
check("treasure geometric line: trajectories and turning points are drawn", await count("#canvas svg path.geo-trail") === 2 && await count("#canvas svg .geo-turn") >= 1);
check("treasure geometric line: meeting and crossing markers match the inspector counts", gLine.meetings >= 1 && gLine.crossings >= 1 && await count("#canvas svg .geo-mark[data-kind=meet]") === gLine.meetings && await count("#canvas svg .geo-mark[data-kind=cross]") === gLine.crossings, JSON.stringify(gLine));
check("treasure geometric line: no radio ring in face-to-face mode, legend lists meetings", gLine.rings === 0 && !await js(`document.querySelector("#legend .geo-only").hidden`));
check("treasure geometric line: URL keeps the whole case", await js(`/mode=geometric/.test(location.search) && /domain=line/.test(location.search) && /ticks=30/.test(location.search) && /speeds=1,2/.test(location.search)`), await js(`location.search`));
await js(`window.th.select(1); true`);
const gInsp = await js(`[...document.querySelectorAll("#inspector [data-group]")].map(e => e.dataset.group)`);
check("treasure geometric: inspector keeps the 6 standard groups and lists meetings", JSON.stringify(gInsp) === JSON.stringify(GROUPS) && /Meetings/.test(await js(`document.getElementById("inspector").textContent`)), JSON.stringify(gInsp));
await key("Escape", "Escape", 27);

// transport in geometric mode: Step, scrubber, Step back, Play, Reset
await click("#step_event");
check("treasure geometric: Step adds a tick and the link follows", await js(`window.th.stats.ticks === 31 && /ticks=31/.test(location.search)`));
await js(`const r = document.getElementById("tl_range"); r.value = "12"; r.dispatchEvent(new Event("input")); true`);
check("treasure geometric: the scrubber replays an earlier tick", await js(`window.th.stats.ticks === 12`));
await click("#step_back");
check("treasure geometric: Step back goes one tick back", await js(`window.th.stats.ticks === 11`));
await click("#play");
await sleep(700);
await click("#play");
check("treasure geometric: Play advances ticks and Pause stops", await js(`window.th.stats.ticks > 12`), await js(`window.th.stats.ticks`));
await click("#reset");
check("treasure geometric: Reset returns to tick 0 with no markers", await js(`window.th.stats.ticks === 0 && window.th.stats.meetings === 0 && !document.querySelector("#canvas svg .geo-mark")`));

await geoLink("mode=geometric&domain=plane&treasure=3,-2&speeds=1,2,1&communication=range&radius=3&faults=byzantine:2:7&ticks=14");
const gPlane = await js(`window.th.stats`);
check("treasure geometric plane: link restores range, radius and the Byzantine fault", gPlane.domain === "plane" && gPlane.agents === 3 && gPlane.communication === "range" && gPlane.ticks === 14, JSON.stringify(gPlane));
check("treasure geometric plane: a radio diamond per agent", gPlane.rings === 3 && await count("#canvas svg polygon.geo-range") === 3);
check("treasure geometric plane: the Byzantine agent is marked and its false claim shown", await count("#canvas svg .geo-agent.byz") === 1 && await count("#canvas svg .geo-mark[data-kind=false-claim]") === 1);
await js(`window.th.select(2); true`);
check("treasure geometric plane: inspector names the Byzantine agent", /Byzantine/.test(await js(`document.getElementById("inspector").textContent`)));
await key("Escape", "Escape", 27);
check("treasure geometric plane: settings panel has the domain, speeds, communication and fault controls", await js(`(() => { const t = document.getElementById("settings_body").textContent; return ["Geometric space", "Agent speeds", "Communication", "Radio radius", "Agent faults", "Treasure coords"].every((x) => t.includes(x)); })()`));
await shot("treasure-geometric-plane");

await geoLink("mode=geometric&domain=line&treasure=10&speeds=1,2&communication=sr&sender=1&faults=crash:0:3&ticks=40");
const gSr = await js(`window.th.stats`);
check("treasure geometric line: sender/receiver shows the sender, the crash and the confirmed claim", gSr.found && gSr.rings === 1 && await count("#canvas svg .geo-sender") === 1 && await count("#canvas svg .geo-agent.crashed") === 1 && await count("#canvas svg .geo-mark[data-kind=claim]") === 1, JSON.stringify(gSr));
check("treasure geometric: a found treasure disables Step", await js(`document.getElementById("step_event").disabled`));
await shot("treasure-geometric-line");

// the same case, copied as a link and opened again, is the same run
const shared = await js(`new URL(window.th.caseLink()).search`);
await geoLink(shared.slice(1));
const again = await js(`window.th.stats`);
check("treasure geometric: a copied link reopens the same run", again.ticks === gSr.ticks && again.found === gSr.found && again.rings === gSr.rings && again.claims === gSr.claims, `${shared} -> ${JSON.stringify(again)}`);

// delayed and moving treasure through the link
await geoLink("mode=geometric&domain=plane&treasure=3,-2&speeds=1,2&communication=wireless&treasure_delay=6&treasure_move=2:bounce&ticks=10");
check("treasure geometric: delayed, moving treasure leaves its dotted path", await js(`window.th.stats.ticks === 10`) && await count("#canvas svg path.geo-tpath") === 1 && /treasure_move=2:bounce/.test(await js(`location.search`)));

// the graph hunt is untouched: switch back to it, with no geometric legend left over
await js(`const sel = document.getElementById("algorithm"); sel.value = "graph:example"; sel.dispatchEvent(new Event("change")); true`);
await sleep(80);
check("treasure: switching back to the graph hunt restores the graph picture", await count("#canvas svg.th-graph") === 1 && await js(`window.th.stats.n === 8`) && await js(`[...document.querySelectorAll("#legend .geo-only")].every((e) => e.hidden)`));
await click("#step_event");
check("treasure: graph Step still advances one move after geometric mode", await js(`window.th.stats.moves === 1`));

check("all pages: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
