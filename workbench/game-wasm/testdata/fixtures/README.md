# Shared fixtures

Each `NAME.req` is a request of the engine's line protocol (see `workbench/README.md`) and `NAME.json` is the
answer it must give. They are checked from two sides:

- natively, by `cargo test --test fixtures` (runs the engine on every request and compares byte for byte);
- in WebAssembly, by `node testdata/check_wasm_parity.mjs` (sends the same requests to `site/game.wasm`).

The `two_*` fixtures (and `error_agents_three`) are for two agents: the diamond explored by every adversary, the 17-step hand trace of the path, three `step` answers whose rows and rules were derived by hand, an overflow, and the refusals.
The `joint_*` fixtures are for the rule a2c4 (two agents acting together): the diamond explored by every adversary, the 16-step
play of the path, three `step` answers (the start, an accepted and a rejected candidate, and the terminating rule 11) derived by
hand, and the refusals.

The `nbr_*` fixtures are for the rule a2c4n (two agents that do not communicate): the diamond and the triangle with a pendant vertex
explored by every adversary (67 and 62 positions, the counts of the independent checker), the 16-step play of the path, four `step`
answers derived by hand (the start rule of Agent 2, Agent 1 following, a probed vertex that touches the path twice and is marked head,
and Agent 1 stopping), and the refusals (`answer`, a table, too few colours).

The answers were produced by the native tool and reviewed by hand. The two large ones reproduce the numbers of
the engine's own tests (sigma* explores Sketch I in 1,601,969 positions; flipsweep5d fails it in 1,291,525).

To regenerate after an intended change (review the diff before committing), from `game-wasm/`:

    for f in testdata/fixtures/*.req; do cargo run -q --release -p game-cli --bin explore -- --request-file "$f" > "${f%.req}.json"; done

The exit status of the tool is non-zero for `fails`, `undefined` and so on; that is expected here.
