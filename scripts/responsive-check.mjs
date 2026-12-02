// Responsive layout check across all 7 standard viewport sizes (Section 1.6 E)
// for DMA, Workbench, and Treasure Hunt.
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openBrowser } from "./lib/browser.mjs";

const OUT = process.argv[2] ?? join(tmpdir(), "ma-responsive-check");
const page = await openBrowser(OUT);
const { base, send, js, sleep, shot, until, check, finish } = page;

await send("Page.enable");
await send("Runtime.enable");

const SIZES = [
  [375, 812, true, "phone-portrait"],
  [812, 375, true, "phone-landscape"],
  [768, 1024, false, "tablet-portrait"],
  [1280, 720, false, "laptop"],
  [1100, 560, false, "compact-laptop"],
  [1366, 820, false, "desktop-1366"],
  [1920, 1080, false, "desktop-1080p"],
];

const PAGES = [
  ["dma", "/docs/dma/", "window.dma"],
  ["workbench", "/docs/workbench/", "window.cew"],
  ["treasure", "/docs/treasure/", "window.th"],
];

for (const [name, urlPath, handle] of PAGES) {
  await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 720, deviceScaleFactor: 1, mobile: false });
  await send("Page.navigate", { url: `${base}${urlPath}` });
  await until(`!!${handle}`, 15000);
  await js(`${handle}.ready`);

  for (const [w, h, mobile, label] of SIZES) {
    await send("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile });
    await js(`window.dispatchEvent(new Event("resize")); true`);
    await sleep(60);

    const metrics = await js(`(() => {
      const ov = document.documentElement.scrollWidth > window.innerWidth + 2;
      const box = (id) => {
        const el = document.getElementById(id);
        if (!el || el.hidden || getComputedStyle(el).display === "none") return null;
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0 ? { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height } : null;
      };
      const overlaps = (a, b) => a && b && a.left < b.right - 2 && a.right > b.left + 2 && a.top < b.bottom - 2 && a.bottom > b.top + 2;
      const tb = box("toolbar"), hud = box("hud"), tools = box("tools");
      return {
        overflow: ov,
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
        tbHudOverlap: overlaps(tb, hud),
        hudToolsOverlap: overlaps(hud, tools),
        tbInBounds: !tb || (tb.left >= -1 && tb.right <= window.innerWidth + 2),
      };
    })()`);

    check(`${name} @ ${w}×${h} (${label}): no sideways scroll`, !metrics.overflow, `${metrics.scrollWidth} / ${metrics.innerWidth}`);
    check(`${name} @ ${w}×${h} (${label}): toolbar in viewport & clear of HUD`, metrics.tbInBounds && !metrics.tbHudOverlap, JSON.stringify(metrics));

    if (label === "phone-portrait") {
      // Open settings and verify bottom sheet positioning
      await js(`(() => { const s = document.getElementById("settings"); if (s.hidden) document.getElementById("toggle_settings").click(); })()`);
      await sleep(40);
      const sheet = await js(`(() => {
        const s = document.getElementById("settings"), r = s.getBoundingClientRect();
        return { open: !s.hidden, atBottom: Math.abs(r.bottom - window.innerHeight) <= 4, fullWidth: r.width >= window.innerWidth - 4 };
      })()`);
      check(`${name} @ ${w}×${h}: settings opens as bottom sheet`, sheet.open && sheet.atBottom && sheet.fullWidth, JSON.stringify(sheet));
      await shot(`${name}-phone`);
      await js(`(() => { const s = document.getElementById("settings"); if (!s.hidden) document.getElementById("toggle_settings").click(); })()`);
    }
  }
}

check("responsive: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
