# MobileAutomata

Simulators for mobile automata that explore graphs.  The site is served at <https://drdebmath.github.io/MobileAutomata/>
from [`docs/`](docs/).  Every simulator is a Rust crate with no dependencies, used by two front ends: a command-line
tool and a web page (the same crate compiled to WebAssembly).  The pages are plain HTML with no libraries, and each
system can be embedded in another page and controlled from it.

| system | page | simulator | what it is |
|---|---|---|---|
| **Index** | [`docs/index.html`](docs/index.html) (from [`site/`](site/)) | — | the systems, a live embedding demo and the API reference |
| **Colour Exploration Workbench** | [`docs/workbench/`](docs/workbench/) | [`workbench/game-core`](workbench/game-core) | one deterministic agent with `k` colours, or two agents with one of three built-in rules; rows `own.bag`, actions `paint>target`, an adversary choosing among same-coloured neighbours; draw a graph, write a rule, play the adversary, or search **every** adversarial execution with the exact game. See [`workbench/README.md`](workbench/README.md). |
| **DMA Graph Exploration** | [`docs/dma/`](docs/dma/) | [`dma/dma-core`](dma/dma-core) | a deterministic memoryless automaton with pebbles on a port-labelled graph: the paper's graph families, basic and priority walks σ(δ,p,q), an editable Φ, pebble budgets and termination conditions. See [`dma/README.md`](dma/README.md). |
| **Treasure Hunt** | [`docs/treasure/`](docs/treasure/) | [`treasure/treasure-core`](treasure/treasure-core) | one agent looks for a treasure at an unknown vertex of a port-labelled graph by exploration sequences of doubling size (Ta-Shma and Zwick): the simple example of the Mobility Matters atlas, graph families or your own edge list, the example's sequences or seeded random ones, shuffled ports. See [`treasure/README.md`](treasure/README.md). |

The workbench's second mode, **two agents** (the *agents* box), runs one of three built-in rules for two agents that see
each other: A_2x5, five colours, the agents take turns (the five colours that one agent manages only on restricted
classes); A_2x4, four colours, the agents act together, so **communicating** (a colleague's eleven-rule sheet); or
A_2x4n, four colours, **non communicating**: the two agents run separate rule lists (Agent 1, Agent 2) and each acts
alone on what it sees, including the other agent on a neighbouring vertex (a handwritten sheet).  A_2x5 and A_2x4 have
been checked on every connected graph of up to eight vertices, A_2x4n on every one of up to nine; none is proved for all
graphs (see [`workbench/README.md`](workbench/README.md), "Two agents", for the models, their assumptions and what is
checked).

The DMA simulator was a JavaScript and cytoscape page (`dma-simulator/`, in the git history).  It is now a Rust crate
that does the graphs, Φ, the step function, the layout and the SVG picture.  The port was checked against the old
JavaScript step for step on 720 configurations (9 graphs × 5 strategies × 4 budgets × 4 terminations, up to 400 steps
each), with no differences.  The one exception is a graph where the old page crashed (see the ladder below).

## Simulator, command line and web

Each system is three crates:

| crate | what it is | depends on |
|---|---|---|
| `<system>-core` (`workbench/game-core`, `dma/dma-core`, `treasure/treasure-core`) | the simulator: graphs, the automaton or the rule, the step function, the layout and the SVG picture, and the line protocol (`protocol.rs`) that both front ends speak | nothing |
| `<system>-cli` (`workbench/game-cli`, `dma/dma-cli`, `treasure/treasure-cli`) | the command-line tool: `explore`, `dma` and `treasure`; runs, traces, summaries, and the protocol's JSON | the core |
| `<system>-wasm` (`workbench/game-wasm`, `dma/dma-wasm`, `treasure/treasure-wasm`) | the web build: four C-ABI functions (`alloc`, `dealloc`, `run`, `free_result`) that hand a request to the core; `sh build.sh` inlines it into the page | the core |

The simulation code (graphs, step function, search) knows nothing of the picture or of the protocol, and the core knows
nothing of the terminal or the browser.  The command line and the page get the same answer for the same request: each
tool has `--json` (the page's answer at the end of a run) and `request` (raw protocol requests from a file or standard
input, one JSON answer per request), and the tests compare them with the core's own answer.

    cargo run -q -p treasure-cli --bin treasure -- run --graph example --trace
    cargo run -q -p treasure-cli --bin treasure -- batch --graph random --n 40 --sequence n3 --seeds 1..50
    cargo run -q -p dma-cli --bin dma -- run --graph cycle --param n=8 --budget inf
    cargo run -q -p game-cli --bin explore -- exact --graph "4 0 0-1,0-2,1-3" --rule agen6 --summary

Each tool has `--help`.

## Quick start

**Just use it.**  Open [`docs/index.html`](docs/index.html), [`docs/workbench/index.html`](docs/workbench/index.html),
[`docs/dma/index.html`](docs/dma/index.html) or [`docs/treasure/index.html`](docs/treasure/index.html) in a browser.
Each simulator page is a single file with its engine inlined, so it opens straight from disk.

**Build and test**

| To | Needs | Run (from the repository root) |
|---|---|---|
| rebuild the engines and all of `docs/` | Rust 1.78+, `rustup target add wasm32-unknown-unknown`, `sh`, `python3` | `sh build.sh` (it also copies the shared look, `site/ui.css` and `site/ui.js`, into every page) |
| run the Rust tests of the simulators and the tools | Rust | `cargo test` |
| run the page and WebAssembly checks | Node 18+ | `node dma/dma-wasm/testdata/check_dma_wasm.mjs`, `node treasure/treasure-wasm/testdata/check_treasure_wasm.mjs`, and from `workbench/game-wasm`: `node testdata/check_page_play.mjs`, `check_page_logic.mjs`, `check_wasm_parity.mjs`, `check_paper_templates.mjs` |
| run a simulator from the command line | Rust | `cargo run -p treasure-cli --bin treasure -- --help`, `cargo run -p dma-cli --bin dma -- --help`, `cargo run -p game-cli --bin explore -- --help` |
| serve the source pages | Python 3 | `python -m http.server 8000 --directory workbench/site` (or `dma/site`, `treasure/site`) |

The repository is one Cargo workspace (`Cargo.toml`) of the nine crates above, with one `Cargo.lock` and one
`target/`.

The four pages share one look: the colours (light and dark), the top bar with the switcher between the simulators,
the help (the `?` button or key: the keys and the mouse of each simulator) and the theme button, the buttons, fields
and banners, the run bar under the graph with its timeline (in DMA and Treasure Hunt, a slider over every step the run
has reached, with ◀ or `←` for a step back), and the live status card on the graph.  It is written once, in
[`site/ui.css`](site/ui.css) and [`site/ui.js`](site/ui.js); `sh build.sh` copies it into the `<style data-ui>` and
`<script data-ui>` blocks of `site/index.html` and of each `<system>/site/index.html`, so every page stays one file.
Edit those two files, not the blocks.

## Embedding

Include `embed.js` and give it an element:

```html
<script src="https://drdebmath.github.io/MobileAutomata/embed.js"></script>
<div id="sim" style="height:520px"></div>
<script>
  const sim = MobileAutomata.embed('#sim', { system: 'dma', params: { graph: 'cycle', 'graph.n': 8, budget: 'inf' } });
  sim.on('update', (u) => console.log(u.state.cur));
  sim.ready.then(async () => {
    await sim.call('step', { count: 3 });
    console.log((await sim.call('run', { max: 1000 })).state.halt);   // "All nodes pebbled"
  });
</script>
```

`MobileAutomata.embed(target, { system, params, width, height, base })` returns `{ iframe, ready, call(method,
params), on(event, fn), destroy() }`.  `MobileAutomata.url(system, params)` gives the iframe URL alone.

**Without the script.** Point an iframe at `…/dma/?embed=1&…`, `…/workbench/?embed=1&…` or `…/treasure/?embed=1&…`
and use `postMessage`:

    host → frame   { type: 'ma:call', id, method, params }
    frame → host   { type: 'ma:result', id, ok, result | error }
                   { type: 'ma:event', system, event: 'ready' | 'update', data }

A page in an iframe is embedded by default; `embed=0` turns that off.  An embedded workbench neither reads nor writes
the visitor's saved workbench (`localStorage`).  `origin=<host origin>` limits both directions to that origin.
`embed.js` sets it to your page's origin, so messages go only there.

| system | method | params | does |
|---|---|---|---|
| all | `state` | | the configuration and the run |
| all | `engine` | `{request}` | sends a raw request in the engine's line protocol and returns its JSON |
| all | `step` | `{count}` (workbench also `{choice}`) | steps (the workbench's automatic adversary chooses) |
| all | `play` / `pause` | `{speed}` 1–10 | starts and stops the animation |
| all | `reset` | DMA: `{budget, termination}` | back to the start |
| DMA, Treasure | `back` / `goto` | `{count}` / DMA `{step}`, Treasure `{move}` | steps back, or jumps to any step the run has reached (`state.reached`) |
| DMA | `catalog` | | graph families, strategies and terminations with their parameters |
| DMA | `build` | `{graph, params, edges, start, strategy, strategyParams, budget, termination, set}` | a new graph and run |
| DMA | `run` | `{max}` | steps until the run halts |
| DMA | `strategy` | `{strategy, params}` | replaces Φ with a preset |
| DMA | `setPhi` | `{set: ['start drop 0', '3 0 f abstain 2']}` | changes entries of Φ |
| Workbench | `loadGraph` | `{text: 'n start u-v,…', coords?}` | loads a new graph |
| Workbench | `preset` / `presets` | `{name}` | loads a preset graph with its rule, or lists the presets |
| Workbench | `setRule` | `{rule, k, table, agents}` | sets the rule, the colours, table rows (`row paint>target;…`) and the number of agents |
| Workbench | `analyse` | `{kind: 'exact' \| 'walks', cap, walks}` | the exact game or random walks; returns the engine's verdict |
| Workbench | `tab` | `{name}` | shows the play, rules or analysis panel |
| Treasure | `catalog` | | graph families and sequences with their parameters |
| Treasure | `build` | `{graph, params, edges, start, treasure, sequence, seed, portseed}` | a new graph and run |
| Treasure | `place` | `{start, treasure}` | moves the start or the treasure; the run restarts |
| Treasure | `sequence` / `ports` | `{sequence, seed}` / `{portseed}` | other sequences, or shuffled ports (0: the default ones); the run restarts |
| Treasure | `phase` / `run` | — / `{max}` | moves to the end of the phase, or until the treasure |

URL parameters:

* **All:** `theme=light` or `theme=dark` (otherwise the visitor's choice, or the system's; an embedded page follows
  only `theme` and the system).
* **DMA:** `graph`, `graph.<param>`, `edges`, `start`, `strategy`, `strategy.<param>`, `budget` (a number or `inf`),
  `termination`, `set` (repeatable), `panel=1` (keeps the side panel), `controls=0` (hides the run bar),
  `autoplay=1` and `speed`.
* **Workbench:** `preset`, `graph`, `k`, `rule`, `agents`, `table`, `tab`, `panel=0` (hides the side panel), `tools=0`
  (hides the tools under the top bar), `autoplay=1` and `speed`.
* **Treasure:** `graph`, `graph.<param>`, `edges`, `start`, `treasure`, `sequence`, `seed`, `portseed`, `panel=1`,
  `controls=0` (hides the run bar), `autoplay=1` and `speed`.

## Hosting

GitHub Pages serves the `docs/` folder of `main` (Settings → Pages → Deploy from a branch → `main` / `docs`).
`sh build.sh` writes everything in it.  The workbench moved from `docs/index.html` to `docs/workbench/`, and the
index page now links to it.
