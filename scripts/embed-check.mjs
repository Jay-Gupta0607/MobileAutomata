// Embed & link check for DMA, Workbench, and Treasure Hunt:
//  - query string restores algorithm, settings and speed;
//  - ?theme=dark does not overwrite reader's saved localStorage theme;
//  - ?embed&controls=play,reset shows only chosen controls + Open link;
//  - mm:* postMessage API (mm:call, mm:step, mm:reset, mm:state, mm:ready) AND
//    legacy ma:* API + docs/embed.js wrapper work on all 3 simulators.
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openBrowser } from "./lib/browser.mjs";

const OUT = process.argv[2] ?? join(tmpdir(), "ma-embed-check");
const page = await openBrowser(OUT);
const { base, send, js, until, check, finish } = page;

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });

// 1. Link restoration & theme non-overwrite on DMA
await send("Page.navigate", { url: `${base}/docs/dma/` });
await until(`!!window.dma`, 15000);
await js(`localStorage.setItem("dma-theme", "light"); true`);
await send("Page.navigate", { url: `${base}/docs/dma/?graph=cycle&graph.n=8&budget=inf&speed=20&theme=dark` });
await until(`!!window.dma`, 15000);
await js(`window.dma.ready`);
const dmaLink = await js(`({
  n: window.dma.stats.n,
  speed: document.getElementById("playback").value,
  domTheme: document.documentElement.dataset.theme,
  savedTheme: localStorage.getItem("dma-theme"),
})`);
check("dma link: restores graph=cycle n=8, speed=20", dmaLink.n === 8 && dmaLink.speed === "20", JSON.stringify(dmaLink));
check("dma link: ?theme=dark applies without overwriting saved light theme", dmaLink.domTheme === "dark" && dmaLink.savedTheme === "light", JSON.stringify(dmaLink));

// 2. Link restoration on Workbench & Treasure
await send("Page.navigate", { url: `${base}/docs/workbench/?preset=agen6triangle` });
await until(`!!window.cew`, 15000);
await js(`window.cew.ready`);
check("workbench link: restores preset agen6triangle (3 nodes, 6 colours)", await js(`window.cew.stats.n === 3 && window.cew.stats.k === 6`));

await send("Page.navigate", { url: `${base}/docs/treasure/?graph=example&treasure=d` });
await until(`!!window.th`, 15000);
await js(`window.th.ready`);
check("treasure link: restores graph=example & treasure=d", await js(`window.th.stats.n === 8 && window.th.stats.d >= 1`));

// 2b. Geometric search through the link, and directly as an embedded page (?embed=1)
await send("Page.navigate", { url: `${base}/docs/treasure/?mode=geometric&domain=plane&treasure=3,-2&speeds=1,2&communication=range&radius=2&faults=crash:1:2&treasure_delay=1&treasure_move=3:forward&ticks=6&speed=20` });
await until(`!!window.th`, 15000);
await js(`window.th.ready`);
const geoLink = await js(`({ stats: window.th.stats, speed: document.getElementById("playback").value, crashed: document.querySelectorAll("#canvas svg .geo-agent.crashed").length, rings: document.querySelectorAll("#canvas svg .geo-range").length, motion: window.th.settings.values.treasure_move + ":" + window.th.settings.values.treasure_period })`);
check("treasure geometric link: restores plane, speeds, range radius, crash, delay, motion, tick and speed", geoLink.stats.domain === "plane" && geoLink.stats.ticks === 6 && geoLink.stats.agents === 2 && geoLink.stats.communication === "range" && geoLink.crashed === 1 && geoLink.rings === 1 && geoLink.motion === "forward:3" && geoLink.speed === "20", JSON.stringify(geoLink));
await send("Page.navigate", { url: `${base}/docs/treasure/?embed=1&mode=geometric&domain=line&treasure=12&speeds=1,3&communication=wireless&controls=play,reset` });
await until(`!!window.th`, 15000);
await js(`window.th.ready`);
const geoEmbedded = await js(`({ embed: document.body.classList.contains("embed"), line: !!document.querySelector("#canvas svg .geo-origin"), stats: window.th.stats, stepHidden: getComputedStyle(document.getElementById("step_event")).display === "none", playVisible: getComputedStyle(document.getElementById("play")).display !== "none", timeline: getComputedStyle(document.getElementById("timeline")).display })`);
check("treasure ?embed=1 geometric: canvas-first embed shows the line search and only play and reset", geoEmbedded.embed && geoEmbedded.line && geoEmbedded.stats.domain === "line" && geoEmbedded.stats.agents === 2 && geoEmbedded.stepHidden && geoEmbedded.playVisible && geoEmbedded.timeline === "none", JSON.stringify(geoEmbedded));

// 3. Embed chrome & mm:* / ma:* / embed.js protocol inside an iframe on /__blank
await send("Page.navigate", { url: `${base}/__blank` });
await until(`document.readyState === "complete"`, 5000);
await js(`new Promise((res, rej) => { const s = document.createElement("script"); s.src = "/docs/embed.js"; s.onload = res; s.onerror = rej; document.head.append(s); })`);
check("embed.js loads with protocol mm", await js(`window.MobileAutomata && window.MobileAutomata.protocol === "mm"`));

for (const [sys, params, checkCall] of [
  ["dma", { graph: "cycle", "graph.n": 6, budget: "inf", controls: "play,reset" }, ["step", { count: 2 }]],
  ["workbench", { preset: "agen6triangle", controls: "play,reset" }, ["step", { count: 2 }]],
  ["treasure", { graph: "example", controls: "play,reset" }, ["step", { count: 2 }]],
]) {
  const res = await js(`(async () => {
    const host = document.createElement("div");
    host.style.cssText = "width:640px;height:420px";
    document.body.append(host);
    const sim = MobileAutomata.embed(host, { system: ${JSON.stringify(sys)}, params: ${JSON.stringify(params)}, base: location.origin + "/docs/" });
    const ready = await sim.ready;
    const stepRes = await sim.call(${JSON.stringify(checkCall[0])}, ${JSON.stringify(checkCall[1])});
    const resetRes = await sim.call("reset");

    // Verify embed button filtering inside the iframe
    const doc = sim.iframe.contentDocument;
    const vis = (sel) => { const el = doc.querySelector(sel); return el ? getComputedStyle(el).display !== "none" : false; };
    const chrome = {
      embedClass: doc.body.classList.contains("embed"),
      playVis: vis("#play"),
      resetVis: vis("#reset"),
      stepHidden: !vis("#step_event"),
      openLink: !!doc.getElementById("embed_open"),
    };

    // Also verify direct mm:state message and legacy ma:call message
    const mmReply = await new Promise((resolve) => {
      const h = (e) => { if (e.data && e.data.type === "mm:state" && e.data.id === "ping1") { window.removeEventListener("message", h); resolve(e.data); } };
      window.addEventListener("message", h);
      sim.iframe.contentWindow.postMessage({ type: "mm:state", id: "ping1" }, location.origin);
    });
    const maReply = await new Promise((resolve) => {
      const h = (e) => { if (e.data && e.data.type === "ma:result" && e.data.id === "leg1") { window.removeEventListener("message", h); resolve(e.data); } };
      window.addEventListener("message", h);
      sim.iframe.contentWindow.postMessage({ type: "ma:call", id: "leg1", method: "state", params: {} }, location.origin);
    });

    sim.destroy(); host.remove();
    return { readyMethods: (ready.methods || []).length, hasStep: !!stepRes, hasReset: !!resetRes, chrome, mmOk: mmReply.event === "reply" && !!mmReply.state, maOk: maReply.ok === true && !!maReply.result };
  })()`);

  check(`embed ${sys}: mm:call (ready, step, reset) works`, res.readyMethods >= 5 && res.hasStep && res.hasReset, JSON.stringify(res));
  check(`embed ${sys}: ?embed&controls=play,reset shows only play+reset and Open link`, res.chrome.embedClass && res.chrome.playVis && res.chrome.resetVis && res.chrome.stepHidden && res.chrome.openLink, JSON.stringify(res.chrome));
  check(`embed ${sys}: direct mm:state and legacy ma:call both answer`, res.mmOk && res.maOk, JSON.stringify({ mmOk: res.mmOk, maOk: res.maOk }));
}

// embed.js moves DMA and Treasure Hunt along the engine's timeline: back and goto, and goto without a step is an error
const timeline = await js(`(async () => {
  const out = {};
  for (const [system, params, unit, word] of [["dma", { graph: "cycle", "graph.n": 6, budget: "inf" }, "steps", "step"], ["treasure", { graph: "example" }, "moves", "move"]]) {
    const host = document.createElement("div");
    host.style.cssText = "width:640px;height:420px";
    document.body.append(host);
    const sim = MobileAutomata.embed(host, { system, params, base: location.origin + "/docs/" });
    await sim.ready;
    const at = (r) => [r.state[unit], r.state.reached];
    const stepped = at(await sim.call("step", { count: 6 }));
    const back = at(await sim.call("back", { count: 2 }));
    const jumped = at(await sim.call("goto", { [word]: 1 }));
    const bad = await sim.call("goto").then(() => "no error", (e) => String(e.message ?? e));
    sim.destroy(); host.remove();
    out[system] = { stepped, back, jumped, bad };
  }
  return out;
})()`);
for (const [sys, word] of [["dma", "step"], ["treasure", "move"]]) {
  const { stepped: [n, reached], back, jumped, bad } = timeline[sys];
  check(`embed ${sys}: back and goto move along the engine's timeline, keeping how far the run reached`,
    n >= 3 && reached === n && back[0] === n - 2 && back[1] === n && jumped[0] === 1 && jumped[1] === n, JSON.stringify(timeline[sys]));
  check(`embed ${sys}: goto without a ${word} is reported as an error`, new RegExp(`goto: give the ${word}`).test(bad), bad);
}

// embed.js drives the geometric mode of the treasure page: open it by params, then geometric / step / run / reset by call
await send("Page.navigate", { url: `${base}/__blank` });
await until(`document.readyState === "complete"`, 5000);
await js(`new Promise((res, rej) => { const s = document.createElement("script"); s.src = "/docs/embed.js"; s.onload = res; s.onerror = rej; document.head.append(s); })`);
const geo = await js(`(async () => {
  const host = document.createElement("div");
  host.style.cssText = "width:640px;height:420px";
  document.body.append(host);
  const sim = MobileAutomata.embed(host, { system: "treasure", params: { mode: "geometric", domain: "plane", treasure: "3,-2", speeds: "1,2", communication: "range", radius: 2, controls: "play,reset" }, base: location.origin + "/docs/" });
  await sim.ready;
  const opened = await sim.call("state");
  const stepped = await sim.call("step", { count: 3 });
  const line = await sim.call("geometric", { domain: "line", treasure: "10", speeds: "1,2", communication: "sr", sender: 1, faults: "crash:0:3", count: 40 });
  const moved = await sim.call("geometric", { domain: "line", treasure: "5", speeds: "1,2", communication: "f2f", treasure_delay: 2, treasure_move: "2:bounce", count: 6 });
  const ran = await sim.call("run", { max: 60 });
  const reset = await sim.call("reset");
  const bad = await sim.call("geometric", { domain: "plane", treasure: "oops" }).then(() => "no error", (e) => String(e.message ?? e));
  sim.destroy(); host.remove();
  return { openedMode: opened.mode, openedDomain: opened.geometric.domain, stepped: stepped.ticks, line: { found: line.found, communication: line.communication, sender: line.sender, crashed: line.agents[0].crashed }, moved: { ticks: moved.ticks, active: moved.treasureActive }, ran: ran.ticks, reset: reset.ticks, bad };
})()`);
check("embed treasure geometric: opens in plane mode by params, steps 3 ticks", geo.openedMode === "geometric" && geo.openedDomain === "plane" && geo.stepped === 3, JSON.stringify(geo));
check("embed treasure geometric: geometric call runs sender/receiver with a crash on the line", geo.line.found === true && geo.line.communication === "sr" && geo.line.sender === 1 && geo.line.crashed === true, JSON.stringify(geo.line));
check("embed treasure geometric: delayed moving treasure, run and reset", geo.moved.ticks === 6 && geo.ran >= 6 && geo.reset === 0, JSON.stringify(geo));
check("embed treasure geometric: a malformed treasure is reported as an error", /treasure/.test(geo.bad), geo.bad);

check("embed: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
