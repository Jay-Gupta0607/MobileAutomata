// Headless Chrome check for the generated flowchart page (docs/docs.html).
import { tmpdir } from "node:os";
import { join } from "node:path";
import { openBrowser } from "./lib/browser.mjs";

const OUT = process.argv[2] ?? join(tmpdir(), "ma-docs-check");
const page = await openBrowser(OUT);
const { base, send, js, shot, until, check, finish } = page;

await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 820, deviceScaleFactor: 1, mobile: false });

await send("Page.navigate", { url: `${base}/docs/docs.html` });
await until(`!!window.docs`, 10000);

const chartIds = await js(`Object.keys(window.docs.DATA.charts)`);
check("docs: 5 charts loaded", chartIds.length === 5, chartIds.join(", "));

for (const id of chartIds) {
  await js(`window.docs.showChart(${JSON.stringify(id)}); true`);
  const codeNode = await js(`(() => {
    const ch = window.docs.DATA.charts[${JSON.stringify(id)}];
    const hit = ch.order.find(k => ch.nodes[k].code);
    if (hit) window.docs.showDetail(hit);
    return { hit, open: document.body.classList.contains("has-detail"), lines: document.querySelectorAll("#d_src .line").length };
  })()`);
  check(`docs chart ${id}: code step opens detail with Rust source`, Boolean(codeNode.hit && codeNode.open && codeNode.lines > 2), JSON.stringify(codeNode));
}

// Deep link check
await send("Page.navigate", { url: `${base}/docs/docs.html#wb-exact/e_in` });
await until(`window.docs && window.docs.chart === "wb-exact" && window.docs.selected === "e_in"`, 10000);
check("docs: deep link #wb-exact/e_in selects chart & step", await js(`window.docs.chart === "wb-exact" && window.docs.selected === "e_in"`));
await shot("docs-light");

await js(`document.getElementById("theme").click(); true`);
await shot("docs-theme-toggled");

check("docs: zero console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
await finish();
