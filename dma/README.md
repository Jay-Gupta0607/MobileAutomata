# DMA Graph Exploration (browser)

A *deterministic memoryless automaton* (DMA) walks a port-labelled graph.  At each vertex it reads `(p, d, b)`: the
port it entered by, the degree, and whether the vertex is empty (`e`) or holds a pebble (`f`).  It answers `(p′, a)`:
the port to leave by, and an action on the vertex, `abstain`, `drop` or `pick`.  The agent counts the pebbles it
carries, but Φ cannot read that count.  The first input, `(⊥, ξ)`, is answered by the `start` entry.

* `dma-core/`: the simulator, in Rust with no dependencies.  It has the graph families (`graph.rs`), Φ and the
  strategy presets (`phi.rs`), the step function and the termination conditions (`sim.rs`), the layout and SVG picture
  (`draw.rs`), and the line protocol below (`protocol.rs`, an `Engine` that keeps one run between requests).  The
  simulation modules do not use the picture or the protocol.
* `dma-cli/`: the command-line tool `dma` (`cargo run -p dma-cli --bin dma -- --help`): `run` builds a run the way the
  page does and steps it to the end (`--trace` prints every step, `--json` the page's answer, `--svg FILE` the
  picture), `catalog`, and `request` (protocol requests from `--file` or standard input, one JSON answer each).  Exit
  status 0 when the run halted, 1 when it is still running after `--max` steps, 64 for an error.
* `dma-wasm/`: the web build: the same C ABI as the other engines (`alloc`, `dealloc`, `run` and `free_result`), with
  the page's one run in a `dma_core::Engine`.
* `site/index.html`: the page.  It builds its forms from the engine's catalog, puts the engine's SVG on screen, and
  handles zoom and pan, the Φ editor, the play timer and the frame API.  `sh build.sh` (at the repository root)
  writes `site/dma.wasm` and `../docs/dma/index.html`, the page with the engine inlined.

## Protocol

`run` takes one `key value` per line and answers JSON (`status: "ok"` or `"error"` with `message`).  The run lives in
the WebAssembly instance between calls.

    cmd catalog                    graph families, strategies, terminations, with parameters and ranges
    cmd build                      a new run
      graph <type>                   path | cycle | tree | classD | classCI | ladder | triangle | custom
      graph.<param> <int>            e.g. graph.n 12, graph.seed 7 (clamped to the catalog range)
      edges u-v,u-v,...              custom graphs (or u.pu-v.pv,... with explicit ports on every edge)
      start <vertex>                 the root (default: the family's)
      strategy <key>                 basic | basicPebble | priority | priorityPebble (default basicPebble)
      strategy.<param> <int>         delta, p, q for the priority walks
      budget <int> | inf             pebbles carried at the start (default 1)
      termination <key>              never | all-pebbled | return-to-start | exhausted (default all-pebbled)
      set ...                        Φ entries applied after the preset (as for cmd phi)
    cmd strategy                   replace Φ by a preset; the run is not reset
    cmd phi                        set start <action> <port>  |  set <d> <p> <e|f> <action> <port>   (repeatable)
    cmd config                     termination (applies now), budget (applies from the next reset)
    cmd reset                      back to the start, a new timeline (budget and termination may be given)
    cmd step                       count <n> (default 1)
    cmd run                        until the run halts, at most max <n> steps (default 100000)
    cmd back                       count <n> steps back (default 1)
    cmd goto                       to <step>: any step from 0 to state.reached
    cmd state                      graph, Φ, state, last step and picture
    svg 0                          (any command) leaves the SVG out of the answer

The answer has `state`: `cur`, `start`, `entry` (null before the first move), `carried` and `budget` (null when
infinite), `placed`, `pebbles`, `visited`, `steps`, `moves`, `terminated`, `halt`, `termination` and `reached` (the furthest
step of the run's timeline).  It has `last`,
the step just taken: `input`, `status`, `action`, `exit`, `terminated` and `halt`.  It has `svg`.  `build`, `state`,
`phi` and `strategy` also give `graph` (`n`, `root`, `degrees`, `edges` as `[u, v, port_u, port_v]`, `positions` and
`warnings`) and `phi` (`start`, `rows`); `step`, `run`, `back` and `goto` give `phi` too when moving along the
timeline brought another Φ back.

The engine keeps the run's timeline (`dma-core/src/timeline.rs`): a copy of the run every few steps and at every
change of Φ, of the termination or of the budget, so `back` and `goto` replay from the nearest copy.  Stepping on from
an earlier step replays the steps the run made, with each change where it was made; a change made at an earlier step
forgets the steps after it, and `reset` starts a new timeline.

## Notes on the port

The semantics are those of the original page (`dma-simulator/js`, in the git history), checked step by step against
it.  Three things differ:

* **A missing port halts the run.**  When Φ names a port that the vertex lacks, the run halts with "Invalid port"
  where the old page threw an exception and stopped responding.
* **The finite ladder (Fig. 1) has no port 0 at v_3 and v_4.**  As transcribed it has no edge v_3–v_4, so both
  vertices have degree 2 with ports {1, 2}.  The engine reports this in `graph.warnings` and the page shows it.  The
  construction was not changed, because the intended edge needs checking against the paper.
* **The triangle gadget's tail leaves have positions now.**  The old page drew them all on one spot.
