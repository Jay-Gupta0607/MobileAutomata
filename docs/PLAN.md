# MobileAutomata Feature, Assumption & Visual Plan

*Centralized master plan: `/Users/debasish/Research/lean-hub/builds/simulator-master-plan.md` · Visual design plan (Fable): `/Users/debasish/Research/lean-hub/builds/simulator-visual-design-plan.md`.*

## Current Status & Open PR Alignment
- **Local vs `origin/main`:** Up to date (`47b9e07`), plus local native CLI `dma/dma-wasm/src/bin/dma_cli.rs` ready to commit.
- **Open PRs:**
  - **#4 (`treasure-hunt`, MERGEABLE):** Aligned with Ta-Shma & Zwick doubling exploration sequences on port-labelled graphs (reproduces Mobility Matters atlas figure bit-for-bit; documents stand-in `N²`/`N³` UXS sequences honestly). **Merge PR #4**, then add native `treasure_cli`, wire `ma_treasure` into `lean-hub/simulators.py`, and align its page onto `site/kit/` (**M8**).
  - **#1 (`Updated Version`, CONFLICTING, June 2026):** Obsolete legacy JS edit to deleted `js/dma.js`; superseded by Rust `dma/dma-wasm`. **Close as superseded.**

## Target Structure Alignment
- Keep the single Cargo workspace and single-file self-contained `docs/` HTML output (inlined via `build.sh`).
- Standardize every sub-engine (`workbench/game-wasm`, `dma/dma-wasm`, `treasure/treasure-wasm`) to ship BOTH a native CLI (`explore`, `dma_cli`, `treasure_cli`) and `wasm32` bindings, plus `docs/core-schema.md` and vendored `site/kit/` inlined by `build.sh`.

## Missing Mobility Matters Assumptions (`mobile-agents-on-graphs` & `search-in-geometric-domains`)
Tracked as MCP `sim_tasks` (`simulator="ma_workbench"` / `"ma_dma"`):
1. **`ma_workbench` — `topology:directed` & large-graph CLI mode:** Lift the 32-vertex / deg-15 limit for native CLI runs and support directed edges.
2. **`ma_workbench` — `timing:async` & `faults:crash,byzantine`:** Asynchronous adversarial interleaving and crash/Byzantine faults for 2-agent colour exploration (`a2c5`/`a2c4`).
3. **`ma_workbench` — `node-memory:whiteboard`:** Optional per-node bounded whiteboard mode alongside vertex-colouring.
4. **`ma_dma` — `dynamics:temporal` & `direction:directed`:** Temporal edge availability schedules and directed port graphs in `dma-wasm`.
5. **`ma_dma` — `count:multi-agent`:** Multi-agent pebble automata (co-located F2F or pebble-mediated coordination).
6. **`treasure` (post-PR #4) — `treasure_cli`, delayed/moving treasure & `search-in-geometric-domains`:** Add native `treasure_cli` for MCP, delayed/moving treasure (hub #1364), and geometric domain search (line/plane with `f2f`/`sr`/`wireless`, distinct speeds, crash/Byzantine faults).

## Visual Plan (Fable Tasks M1–M8, aligned to LCMmodel)
- **M1:** Add `/*@kit:<file>*/` inlining in `build.sh`, vendor `site/kit/` from `LCMmodel`, replace private purple tokens across `dma`, `workbench`, and `site/index.html`, add `system / light / dark` theme cycle.
- **M2–M5:** Full-bleed SVG stages (preserving DMA's 720-config parity), LCM top toolbar + speed/per-turn beats + HUD + collapsible side panels (`Φ` table, Play/Rules/Analysis) + `#inspector` with highlighted active rule row.
- **M6–M8:** Headless Chrome page checks + `mm:*` alongside `ma:*` in `site/embed.js`; generated `docs/how-it-works.html` flowcharts; `treasure` page built on `site/kit/` with competitive-ratio (`cost / D`) sparkline.
