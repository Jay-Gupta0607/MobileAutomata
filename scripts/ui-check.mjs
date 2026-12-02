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

check("all pages: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
