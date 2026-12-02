// Every colour on the pages is a design token (site/kit/tokens.css):
//  - in the sources: no colour is written out (#hex, rgb(), hsl(), …) in a page's script, markup or
//    stylesheet outside site/kit/tokens.css; every `var(--name)` and every token a script reads is declared;
//    the two dark blocks of tokens.css say the same; the tokens every simulator shares are there;
//  - on the pages (headless Chrome): in light, in dark and with a dark system, each token's computed value is
//    the one in tokens.css across index, dma, workbench and treasure.
//
//   node scripts/tokens-check.mjs            sources, then the pages (CHROME=… where Chrome is not on PATH)
//   node scripts/tokens-check.mjs --static   sources only (no browser)
import { execSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const TOKENS = "site/kit/tokens.css";
const PAGE_PALETTES = ["site/docs.css"];
const args = process.argv.slice(2);
const staticOnly = args.includes("--static");

const results = [];
const check = (name, ok, detail = "") => { results.push({ name, ok: Boolean(ok), detail }); };
const read = (path) => readFileSync(join(ROOT, path), "utf8");

const CANDIDATES = [
  "site/index.html",
  "site/embed.js",
  "site/docs.css",
  "site/docs.js",
  "site/kit/chrome.css",
  "site/kit/icons.js",
  "site/kit/link-kit.js",
  "site/kit/settings-kit.js",
  "site/kit/shell.js",
  "dma/site/index.html",
  "workbench/site/index.html",
  "treasure/site/index.html",
];
const FILES = CANDIDATES.filter((f) => existsSync(join(ROOT, f)));

const LITERAL = /(?<![&\w])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?![\w-])|\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color)\(\s*[\d.+-]/g;
const inCustomProperty = (before) => /^\s*--[\w-]+\s*:/.test(before.slice(Math.max(before.lastIndexOf(";"), before.lastIndexOf("{"), before.lastIndexOf("}")) + 1));

const literals = [];
for (const file of FILES) {
  const text = read(file);
  const palette = PAGE_PALETTES.includes(file);
  const lineStarts = [0];
  for (let i = 0; i < text.length; i++) if (text[i] === "\n") lineStarts.push(i + 1);
  for (const m of text.matchAll(LITERAL)) {
    const line = lineStarts.findLastIndex((s) => s <= m.index);
    const lineText = text.slice(lineStarts[line], lineStarts[line + 1] ?? text.length);
    if (/tokens-check:\s*allow/.test(lineText)) continue;
    if (palette && inCustomProperty(text.slice(0, m.index))) continue;
    literals.push(`${file}:${line + 1} ${text.slice(m.index, m.index + 24).split(/[;\n"'`]/)[0]}`);
  }
}
check(`sources: no colour is written out outside ${TOKENS} (${FILES.length} files)`, literals.length === 0,
  literals.slice(0, 12).join(" · ") + (literals.length > 12 ? ` · and ${literals.length - 12} more` : ""));

function declarations(css, open) {
  let depth = 0, end = open;
  for (let i = open; i < css.length; i++) {
    if (css[i] === "{") depth++;
    else if (css[i] === "}" && --depth === 0) { end = i; break; }
  }
  const body = css.slice(open + 1, end).replace(/\/\*[\s\S]*?\*\//g, "");
  const map = {}, repeated = [];
  for (const m of body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)) {
    if (m[1] in map) repeated.push(m[1]);
    map[m[1]] = m[2].trim();
  }
  return { map, repeated };
}
const css = read(TOKENS);
const at = (pattern) => { const m = css.match(pattern); return m ? m.index + m[0].length - 1 : -1; };
const lightAt = at(/(?:^|\n):root\s*\{/);
const mediaAt = at(/@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root:not\(\[data-theme="light"\]\)\s*\{/);
const darkAt = at(/(?:^|\n):root\[data-theme="dark"\]\s*\{/);
const blocksFound = lightAt >= 0 && mediaAt >= 0 && darkAt >= 0;
check("tokens.css: has its three blocks (light, dark by the system, dark by choice)", blocksFound);
const light = lightAt >= 0 ? declarations(css, lightAt) : { map: {}, repeated: [] };
const media = mediaAt >= 0 ? declarations(css, mediaAt) : { map: {}, repeated: [] };
const dark = darkAt >= 0 ? declarations(css, darkAt) : { map: {}, repeated: [] };
const differ = [...new Set([...Object.keys(media.map), ...Object.keys(dark.map)])].filter((k) => media.map[k] !== dark.map[k]);
check(`tokens.css: the two dark blocks say the same (${Object.keys(dark.map).length} tokens)`, differ.length === 0, differ.join(", "));
const darkOnly = Object.keys(dark.map).filter((k) => !(k in light.map));
check("tokens.css: every dark token has a light value", darkOnly.length === 0, darkOnly.join(", "));
const repeated = [...light.repeated, ...media.repeated, ...dark.repeated];
check("tokens.css: no token is declared twice in a block", repeated.length === 0, repeated.join(", "));
check("tokens.css: nothing is fetched (no @import, no url())", !/@import|url\(/.test(css.replace(/\/\*[\s\S]*?\*\//g, "")));

const SHARED = ["--canvas", "--surface", "--surface-solid", "--border", "--text", "--text-2", "--text-3", "--accent", "--accent-text", "--accent-weak", "--danger", "--shadow",
  "--s-idle", "--s-moving", "--s-held", "--s-done", "--f-crash", "--f-byzantine", "--f-omission", "--f-delay",
  "--e-neutral", "--e-safe", "--e-danger", "--e-suspect", "--e-active", "--n-hole", "--n-home", "--n-pebble", "--m-multiplicity", "--m-view", "--m-circle",
  ...Array.from({ length: 8 }, (_, i) => `--light-${i + 1}`)];
const missing = SHARED.filter((k) => !(k in light.map));
check(`tokens.css: the shared tokens are there (${SHARED.length})`, missing.length === 0, missing.join(", "));
const norm = (v) => String(v ?? "").replace(/\s+/g, "").toLowerCase();
check("tokens.css: the accent is LCM's blue, light and dark", norm(light.map["--accent"]) === "#2f5bea" && norm(dark.map["--accent"]) === "#7090ff",
  `${light.map["--accent"]} / ${dark.map["--accent"]}`);

// Tokens used and declared
const declared = new Set(Object.keys(light.map));
const used = new Map();
for (const file of [TOKENS, ...FILES]) {
  const text = read(file);
  if (file !== TOKENS) {
    for (const m of text.matchAll(/(?:^|[;{\s"'`])(--[a-zA-Z][\w-]*)\s*:/g)) declared.add(m[1]);
    for (const m of text.matchAll(/setProperty\(\s*["'`](--[\w-]+)["'`]/g)) declared.add(m[1]);
  }
  const uses = [...text.matchAll(/var\(\s*(--[\w-]+)/g)];
  if (extname(file) !== ".css") uses.push(...text.matchAll(/["'`](--[a-z][\w-]*)["'`]/g));
  for (const m of uses) {
    if (m[1] === "--i" || m[1] === "--kind" || m[1] === "--start") continue;
    if (!used.has(m[1])) used.set(m[1], file);
  }
}
const undeclared = [...used].filter(([name]) => !declared.has(name)).map(([name, file]) => `${name} (${file})`);
check(`sources: every token used is declared (${used.size} in use)`, undeclared.length === 0, undeclared.join(", "));

function report() {
  let failed = 0;
  for (const r of results) { if (!r.ok) failed++; console.log(`${r.ok ? "ok  " : "FAIL"} ${r.name}${r.detail ? `  (${r.detail})` : ""}`); }
  console.log(`\n${results.length - failed} / ${results.length} checks passed`);
  process.exit(failed ? 1 : 0);
}
const haveChrome = Boolean(process.env.CHROME) || ["google-chrome", "chromium", "chromium-browser"].some((b) => {
  try { execSync(`command -v ${b}`, { stdio: "ignore" }); return true; } catch { return false; }
});
if (staticOnly) report();
if (!haveChrome) {
  if (process.env.CI) check("page: Chrome is there to check the computed tokens", false, "no Chrome found");
  else console.log("note: no Chrome found (set CHROME=/path/to/chrome): computed tokens were not checked\n");
  report();
}

function resolved(name, theme, depth = 0) {
  const raw = (theme === "dark" ? dark.map[name] : undefined) ?? light.map[name] ?? "";
  if (depth > 8) return raw;
  return raw.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, inner) => resolved(inner, theme, depth + 1));
}
const names = Object.keys(light.map);
const { openBrowser } = await import("./lib/browser.mjs");
const OUT = args.find((a) => !a.startsWith("--")) ?? join(tmpdir(), "ma-tokens");
const page = await openBrowser(OUT);
const { base, send, js, until, shot } = page;
await send("Page.enable");
await send("Runtime.enable");
await send("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
const system = (scheme) => send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: scheme }] });

const PAGES = [
  ["index", "/docs/", null],
  ["dma", "/docs/dma/", "window.dma"],
  ["workbench", "/docs/workbench/", "window.cew"],
  ["treasure", "/docs/treasure/", "window.th"],
];

for (const [label, path, handle] of PAGES) {
  await system("light");
  await send("Page.navigate", { url: `${base}${path}` });
  if (handle) {
    await until(`!!${handle}`, 15000);
    await js(`${handle}.ready`);
  } else {
    await until(`document.readyState === "complete"`, 10000);
  }
  const computed = () => js(`(() => { const css = getComputedStyle(document.documentElement);
    return Object.fromEntries(${JSON.stringify(names)}.map((n) => [n, css.getPropertyValue(n).trim()])); })()`);

  for (const [tlabel, set, theme] of [
    ["light", `document.documentElement.dataset.theme = "light"`, "light"],
    ["dark", `document.documentElement.dataset.theme = "dark"`, "dark"],
  ]) {
    await js(`${set}; true`);
    const got = await computed();
    const wrong = names.filter((n) => norm(got[n]) !== norm(resolved(n, theme)));
    check(`${label}, ${tlabel}: every token computes to tokens.css (${names.length})`, wrong.length === 0,
      wrong.slice(0, 6).map((n) => `${n}: ${got[n]} ≠ ${resolved(n, theme)}`).join(" · "));
  }
  await js(`delete document.documentElement.dataset.theme; true`);
  for (const scheme of ["dark", "light"]) {
    await system(scheme);
    const got = await computed();
    const wrong = names.filter((n) => norm(got[n]) !== norm(resolved(n, scheme)));
    check(`${label}, system ${scheme}: ${scheme} values apply`, wrong.length === 0,
      wrong.slice(0, 6).map((n) => `${n}: ${got[n]} ≠ ${resolved(n, scheme)}`).join(" · "));
  }
  await shot(`tokens-${label}`);
}

check("pages: no console errors", page.consoleErrors.length === 0, page.consoleErrors.join(" | "));
for (const r of results) page.check(r.name, r.ok, r.detail);
await page.finish();
