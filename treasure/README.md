# Treasure Hunt (browser)

One deterministic agent starts at a vertex `s` of a port-labelled graph it does not know and must reach a treasure at an
unknown vertex `v*`; it recognises the treasure only when it stands on it.  At each vertex the edges carry ports
`0 … d−1`, and the two ends of an edge need not agree.  The agent runs **treasure hunt by exploration sequences of
doubling size** (Ta-Shma and Zwick, *Deterministic rendezvous, treasure hunts, and strongly universal exploration
sequences*, ACM TALG 2014): in the phases `N = 1, 2, 4, 8, …` it follows the exploration sequence for size `N` from where
it stands.  Having entered its vertex by port `p`, with term `x` it leaves by port `(p + x) mod d`.  At the start it
has entered by no port and acts as if it had entered by port 0.

Once `N ≥ n`, a universal exploration sequence visits every vertex, so the treasure is found in that phase at the
latest; the algorithm never uses the distance `d` to the treasure.  Real universal exploration sequences (Reingold) are
far too long to run, so the simulator offers stand-ins:

* **The simple example's sequences** `(2)`, `(1, 2)`, `(1, 1, 2, 0)`, `(1, 2, 1, 1, 1, 1, 2, 2)` for `N ≤ 8`, as in the
  figure of the Mobility Matters atlas (illustrative, not universal), then random sequences of length `N³`.
* **Random sequences** of length `N³` or `N²`: every term drawn from `0 … N−1` by a seeded hash, so a seed always gives
  the same sequence.  They are not guaranteed to be universal; when phase `N ≥ n` misses the treasure the page says so.

The simple example on its default ports reproduces the atlas figure exactly: the path `s a c b s a d a s a c e f t`, 13
moves, found in phase `N = 8`.  The terms of the random sequences are the same as those of the atlas simulator's
JavaScript engine (the Rust tests check both).

* `treasure-wasm/`: the engine, in Rust with no dependencies: the graph families, custom edge lists, port shuffling
  and layout (`graph.rs`), the sequences and the run (`hunt.rs`), and the SVG picture (`render.rs`).  It exports the
  same C ABI as the other engines: `alloc`, `dealloc`, `run` and `free_result`.
* `site/index.html`: the page.  It builds its forms from the engine's catalog, puts the engine's SVG on screen, and
  handles zoom and pan, clicking a vertex to place the treasure or the start, the play timer and the frame API.
  `sh build.sh` (at the repository root) writes `site/treasure.wasm` and `../docs/treasure/index.html`, the page with
  the engine inlined.

## Geometric search (line and plane)

Besides the graph hunt, the page runs the engine's standalone **geometric search** (`treasure-wasm/src/geometric.rs`,
`cmd geometric`): agents start at the origin of the integer line or plane with their own speeds, follow the doubling
cow path (line) or the square spiral (plane), and the treasure is found when an honest agent stands on it.  Choose
**Geometric · 1D Line** or **Geometric · 2D Plane** in the toolbar (the graph hunt is the other group of that list).
The settings hold the treasure coordinate (`x` or `x,y`), the speeds (`1,2,1`), the communication (`f2f` meet or
cross, `sr` one sender, `range` with a Manhattan radius, `wireless`), the faults (crash, Byzantine, silent
Byzantine) and the treasure's delay and motion.  The picture shows each agent's trajectory (on the line, its turning
points), the radio ranges, the sender, **meetings** (agents on one point after a tick), **crossings** (agents that
swapped or, on the line, passed each other within a tick: the point is interpolated), the treasure's dotted path, the
first confirmed **claim** and what a Byzantine agent claims.  Step, Phase (+5 ticks), the scrubber, Step back, Play
and Reset all work; every tick is a call of `cmd geometric` with `count <ticks>`, so the picture is exactly the
engine's answer.  A case is a link: `?mode=geometric&domain=plane&treasure=3,-2&speeds=1,2,1&communication=range&radius=3&faults=byzantine:2:7&ticks=14`
(also `sender`, `treasure_delay`, `treasure_move=<period>:<mode>`), and `?embed=1` shows it canvas-first.
`scripts/parity-check.mjs` holds the native `treasure_cli` and this build to the same answers for the whole matrix.

## Protocol

`run` takes one `key value` per line and answers JSON (`status: "ok"` or `"error"` with `message`).  The run lives in
the WebAssembly instance between calls.

    cmd catalog                    graph families and sequences, with parameters and ranges
    cmd build                      a new run
      graph <type>                   example | path | cycle | grid | tree | random | custom
      graph.<param> <int>            n, rows, cols, seed (clamped to the catalog range)
      edges <text>                   custom graphs: u-v,u-v,... (ports in the order of the list) or u.pu-v.pv,...
                                     (explicit ports on every edge, exactly 0 … d−1 at each vertex), either one
                                     optionally after "n start" (the workbench's import format: 32 0 0-1,0-2,...);
                                     edges are separated by commas, semicolons or spaces, and spaces around the
                                     dash or the dot are allowed (0 - 1 is 0-1)
      start <vertex>                 the start s (default: the family's; the example's names s, a, b, … work too)
      treasure <vertex>              the treasure v* (default: the example's t unless it is the start, else a
                                     vertex farthest from s)
      sequence <key>                 example | n3 | n2 (default example)
      seed <int>                     of the random sequences, 1 … 4294967295 (default 1)
      portseed <int>                 0 keeps the family's ports, otherwise they are shuffled (seeded), up to 4294967295
                                     (a seed out of range is taken to the nearest end, as graph parameters are)
    cmd place                      start and/or treasure; the run restarts
    cmd sequence                   sequence and/or seed; the run restarts
    cmd ports                      portseed; the run restarts with the start and treasure kept
    cmd reset                      back to the start, a new timeline
    cmd step                       count <n> moves (default 1)
    cmd phase                      to the end of the current phase, or the treasure
    cmd run                        until the treasure, at most max <n> moves (default 5 000 000)
    cmd back                       count <n> moves back (default 1)
    cmd goto                       to <move>: any move from 0 to state.reached
    cmd state                      graph, state, last move and picture
    svg 0                          (any command) leaves the SVG out of the answer

The answer has `state`: `n`, `m`, `start`, `treasure`, `cur`, `entry` (null before the first move), `N` (the phase),
`term` and `length` (the position in the phase's sequence), `next` (the next term), `window` (`from` and nearby
`terms`), `illustrative`, `sequence`, `seed`, `moves`, `found`, `stopped`, `foundPhase`, `guaranteedPhase` (the first
`N ≥ n`), `d`, `ed` (the edges with an endpoint at distance less than `d` from `s`), `phases` (`N`, `length`,
`moves` of each phase so far) and `reached` (the furthest move of the run's timeline: `back` and `goto` replay from
copies of the run the engine keeps every few moves, see `treasure-wasm/src/timeline.rs`; `place`, `sequence`,
`ports` and `reset` start a new timeline).  It has `last`, the move just made: `from`, `to`, `p`, `x`, `degree`, `exit`, `arrive`,
`N`, `term` and `phaseEnded`.  It has `svg`.  `build` and `state` also give `graph` (`kind`, `n`, `m`, `names`,
`degrees`, `edges` as `[u, v, port_u, port_v]`, `positions` and `portseed`), and so does any command with a
`portseed` line (`ports`, `place` or `sequence`), since the ports change.

Graphs have at most 200 vertices and must be simple and connected (the engine says which vertices cannot be reached).
A run stops after 5 000 000 moves.
