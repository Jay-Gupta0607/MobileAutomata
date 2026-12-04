// Responsive layout check across the 7 standard viewport sizes (Section 1.6 E) and a narrow window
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
  [650, 674, false, "narrow-window"],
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
  // the geometric search of the treasure page: a plane with radio diamonds, and a line with a sender
  ["treasure geometric plane", "/docs/treasure/?mode=geometric&domain=plane&treasure=3,-2&speeds=1,2,1&communication=range&radius=3&faults=byzantine:2:7&ticks=14", "window.th"],
  ["treasure geometric line", "/docs/treasure/?mode=geometric&domain=line&treasure=40&speeds=1,2,4&communication=sr&sender=1&ticks=30", "window.th"],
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
      const tb = box("toolbar"), hud = box("hud"), tools = box("tools"), legend = box("legend");
      return {
        overflow: ov,
        scrollWidth: document.documentElement.scrollWidth,
        innerWidth: window.innerWidth,
        tbHudOverlap: overlaps(tb, hud),
        hudToolsOverlap: overlaps(hud, tools),
        tbInBounds: !tb || (tb.left >= -1 && tb.right <= window.innerWidth + 2),
        legendInBounds: !legend || (legend.left >= -1 && legend.right <= window.innerWidth + 2 && legend.bottom <= window.innerHeight + 2),
        legendClear: !overlaps(legend, tb) && !overlaps(legend, tools),
      };
    })()`);

    check(`${name} @ ${w}×${h} (${label}): no sideways scroll`, !metrics.overflow, `${metrics.scrollWidth} / ${metrics.innerWidth}`);
    check(`${name} @ ${w}×${h} (${label}): toolbar in viewport & clear of HUD`, metrics.tbInBounds && !metrics.tbHudOverlap, JSON.stringify(metrics));

    if (name.startsWith("treasure geometric")) {
      check(`${name} @ ${w}×${h} (${label}): legend in viewport and clear of toolbar and tools`, metrics.legendInBounds && metrics.legendClear, JSON.stringify(metrics));
    }

    // What a person can reach: the readings of the HUD apart, every toolbar button as wide as its label, and where there
    // is a timeline the legend off it and its step back and scrubber on top where they are drawn.  With the settings
    // closed, and where they are a side panel (not a bottom sheet or a short screen) open, with the page's own side panel
    // open too (DMA's Φ table, the workbench's drawer), which stays clear of the settings.
    const reach = (open) => js(`(async () => {
      const toggle = (id, on) => { const b = document.getElementById(id); if (b && (b.getAttribute("aria-pressed") === "true") !== on) b.click(); };
      toggle("toggle_settings", ${open});
      toggle("toggle_phi", ${open});
      await new Promise((r) => setTimeout(r, 80));
      const box = (id) => {
        const el = document.getElementById(id);
        if (!el || el.hidden || getComputedStyle(el).display === "none") return null;
        const r = el.getBoundingClientRect();
        return r.width > 0 && r.height > 0 ? r : null;
      };
      const overlaps = (a, b) => !!(a && b && a.left < b.right - 2 && a.right > b.left + 2 && a.top < b.bottom - 2 && a.bottom > b.top + 2);
      const onTop = (id) => {
        const r = box(id);
        const e = r && document.elementFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        return !r || (!!e && document.getElementById(id).contains(e));
      };
      const rows = [...document.querySelectorAll("#hud > .hud-row")].filter((e) => e.offsetParent).map((e) => e.getBoundingClientRect());
      const side = box("phi_panel") || box("side_drawer");
      return {
        hudRowsApart: rows.every((a, i) => rows.every((b, j) => j <= i || !overlaps(a, b))),
        tight: [...document.querySelectorAll("#toolbar .btn")].filter((e) => e.offsetParent && e.scrollWidth > e.clientWidth + 2).map((e) => e.id || e.title),
        timeline: !!box("timeline"),
        legendOffTimeline: !overlaps(box("legend"), box("timeline")),
        timelineOffTools: !overlaps(box("timeline"), box("tools")),
        stepBackOnTop: onTop("step_back"),
        scrubberOnTop: onTop("tl_range"),
        sideClearOfSettings: !overlaps(side, box("settings")),
      };
    })()`);
    const usable = (r) => !r.timeline || (r.legendOffTimeline && r.timelineOffTools && r.stepBackOnTop && r.scrubberOnTop);
    const closed = await reach(false);
    check(`${name} @ ${w}×${h} (${label}): HUD readings apart, toolbar buttons as wide as their labels`, closed.hudRowsApart && closed.tight.length === 0, JSON.stringify(closed));
    check(`${name} @ ${w}×${h} (${label}): legend and tools off the timeline, step back and scrubber on top`, usable(closed), JSON.stringify(closed));
    if (w > 760 && h > 520) {
      const open = await reach(true);
      check(`${name} @ ${w}×${h} (${label}), settings open: side panel clear of them, legend and tools off the timeline, step back and scrubber on top`, open.sideClearOfSettings && usable(open), JSON.stringify(open));
      await reach(false);
    }

    if (label === "phone-portrait") {
      // Open settings and verify bottom sheet positioning
      await js(`(() => { const s = document.getElementById("settings"); if (s.hidden) document.getElementById("toggle_settings").click(); })()`);
      await sleep(40);
      const sheet = await js(`(() => {
        const s = document.getElementById("settings"), r = s.getBoundingClientRect();
        return { open: !s.hidden, atBottom: Math.abs(r.bottom - window.innerHeight) <= 4, fullWidth: r.width >= window.innerWidth - 4 };
      })()`);
      check(`${name} @ ${w}×${h}: settings opens as bottom sheet`, sheet.open && sheet.atBottom && sheet.fullWidth, JSON.stringify(sheet));
      await shot(`${name.replace(/ /g, "-")}-phone`);
      await js(`(() => { const s = document.getElementById("settings"); if (!s.hidden) document.getElementById("toggle_settings").click(); })()`);
    }
  }
}

check("responsive: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
