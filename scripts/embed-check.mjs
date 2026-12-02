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

check("embed: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
